//! Processor and memory each running server uses.

use crate::CoreError;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// At one sample every two seconds, the last four minutes.
const SAMPLES: usize = 120;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSample {
    /// Seconds since 1970.
    pub at: i64,
    /// Share of the cores the server was given, from 0 to 100.
    pub cpu: f32,
    pub memory_mb: u64,
}

struct Inner {
    /// Absent where the system does not let it be measured.
    system: Option<System>,
    /// The process each history belongs to: a new start begins a new one.
    history: HashMap<i64, (u32, VecDeque<UsageSample>)>,
    /// Processor time of those that run in a Linux of their own on this Mac.
    #[cfg(target_os = "macos")]
    inside: HashMap<u32, (std::time::Instant, u64)>,
}

/// The same as sysinfo says of the others: share of a core, and bytes.
#[cfg(target_os = "macos")]
fn inside_linux(
    known: &mut HashMap<u32, (std::time::Instant, u64)>,
    process: u32,
) -> Option<(f32, u64)> {
    let (memory_mb, spent) = fogat_linux::usage_of(process)?;
    let now = std::time::Instant::now();
    let before = known.insert(process, (now, spent));
    let cpu = before.map_or(0.0, |(at, had)| {
        let passed = now.duration_since(at).as_millis().max(1);
        spent.saturating_sub(had) as f32 * 100.0 / passed as f32
    });
    Some((cpu, memory_mb * 1024 * 1024))
}

pub struct UsageMonitor {
    inner: Mutex<Inner>,
    cores: f32,
}

impl Default for UsageMonitor {
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                system: System::new().ok(),
                history: HashMap::new(),
                #[cfg(target_os = "macos")]
                inside: HashMap::new(),
            }),
            cores: std::thread::available_parallelism().map_or(1.0, |n| n.get() as f32),
        }
    }
}

impl UsageMonitor {
    /// Measures the servers given as (id, process, cores it may use). Does
    /// nothing without any.
    pub fn sample(&self, servers: &[(i64, u32, Option<u16>)]) -> Result<(), CoreError> {
        if servers.is_empty() {
            return Ok(());
        }
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| CoreError::message("The process manager is locked.".to_string()))?;
        let inner = &mut *guard;
        let Some(system) = inner.system.as_mut() else {
            return Ok(());
        };
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cpu().with_memory(),
        );
        let parents: Vec<(u32, u32)> = system
            .processes()
            .iter()
            .filter_map(|(pid, p)| p.parent().map(|parent| (pid.as_u32(), parent.as_u32())))
            .collect();
        for &(id, root, given) in servers {
            // Forge and NeoForge run the game in a second Java.
            let family = family_of(root, &parents);
            let (mut cpu, mut memory) = (0.0, 0);
            for process in family
                .iter()
                .filter_map(|pid| system.process(Pid::from_u32(*pid)))
            {
                cpu += process.cpu_usage();
                memory += process.memory();
            }
            #[cfg(target_os = "macos")]
            if let Some(used) = inside_linux(&mut inner.inside, root) {
                (cpu, memory) = used;
            }
            // Processor use compares two readings: the first one says nothing.
            if inner.history.get(&id).is_none_or(|(pid, _)| *pid != root) {
                inner.history.insert(id, (root, VecDeque::new()));
                continue;
            }
            let Some(entry) = inner.history.get_mut(&id) else {
                continue;
            };
            entry.1.push_back(UsageSample {
                at: crate::backups::epoch_now(),
                cpu: share(cpu, given, self.cores),
                memory_mb: memory / 1024 / 1024,
            });
            if entry.1.len() > SAMPLES {
                entry.1.pop_front();
            }
        }
        Ok(())
    }

    /// Oldest first; empty if that process was never measured.
    pub fn history(&self, id: i64, process: u32) -> Vec<UsageSample> {
        self.inner
            .lock()
            .ok()
            .and_then(|inner| {
                inner
                    .history
                    .get(&id)
                    .filter(|(root, _)| *root == process)
                    .map(|(_, samples)| samples.iter().cloned().collect())
            })
            .unwrap_or_default()
    }
}

/// `used` is 100 for each core kept busy. Java treats its cores as a guide, so
/// it can go over them for a moment.
fn share(used: f32, given: Option<u16>, all: f32) -> f32 {
    let cores = given.map_or(all, |cores| f32::from(cores).clamp(1.0, all.max(1.0)));
    (used / cores).clamp(0.0, 100.0)
}

fn family_of(root: u32, parents: &[(u32, u32)]) -> HashSet<u32> {
    let mut family = HashSet::from([root]);
    loop {
        let before = family.len();
        for (pid, parent) in parents {
            if family.contains(parent) {
                family.insert(*pid);
            }
        }
        if family.len() == before {
            return family;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_the_children_and_nobody_else() {
        let parents = [(3, 2), (2, 1), (9, 8), (4, 3)];
        assert_eq!(family_of(2, &parents), HashSet::from([2, 3, 4]));
    }

    #[test]
    fn full_is_the_cores_it_was_given() {
        assert_eq!(share(200.0, Some(2), 8.0), 100.0);
        assert_eq!(share(100.0, Some(2), 8.0), 50.0);
        assert_eq!(share(200.0, None, 8.0), 25.0);
        assert_eq!(share(230.0, Some(2), 8.0), 100.0, "a little over");
        assert_eq!(share(400.0, Some(16), 8.0), 50.0, "more than there are");
    }

    #[test]
    fn measures_a_real_process() {
        let monitor = UsageMonitor::default();
        let me = std::process::id();
        for _ in 0..3 {
            monitor.sample(&[(1, me, None)]).unwrap();
        }
        let samples = monitor.history(1, me);
        assert_eq!(samples.len(), 2, "the first reading is not one");
        assert!(samples[1].memory_mb > 0 && samples[1].cpu <= 100.0);
        assert!(monitor.history(1, me + 1).is_empty(), "another start");
    }
}

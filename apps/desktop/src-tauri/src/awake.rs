//! Asks the system not to slow Fogat down while servers run: players go
//! through it, even with its window hidden. With someone playing, the computer
//! does not fall asleep by itself either.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Need {
    Nothing,
    /// Servers on: at full speed.
    Running,
    /// Someone inside: also awake.
    Playing,
}

fn need_of(state: &AppState) -> Need {
    // Installing takes minutes with the screen off, and one asleep has to hear
    // whoever joins: a phone would close the app in both cases.
    #[cfg(mobile)]
    if phone::is_away() || phone::Coming::any() {
        return Need::Running;
    }
    #[cfg(mobile)]
    if state.busy.lock().is_ok_and(|busy| !busy.is_empty()) || !state.sleepers.ids().is_empty() {
        return Need::Running;
    }
    let running = state.processes.running_ids();
    let playing = |id: &i64| !state.processes.status(*id).players.is_empty();
    if running.iter().any(playing) {
        Need::Playing
    } else if running.is_empty() {
        Need::Nothing
    } else {
        Need::Running
    }
}

pub fn begin(app: &AppHandle) {
    let app = app.clone();
    // Always the same thread: Windows ties the request to it.
    std::thread::spawn(move || {
        let mut now = Need::Nothing;
        let mut held = None;
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let Some(state) = app.try_state::<AppState>() else {
                continue;
            };
            // Before looking at the need, or it could let go of what was just asked.
            #[cfg(mobile)]
            let asked = phone::was_asked();
            #[cfg(desktop)]
            let asked = false;
            let need = need_of(&state);
            if need != now || asked {
                // The new one first, so that there is never a gap between them.
                #[cfg(mobile)]
                phone::hold(&app, need != Need::Nothing);
                let fresh = system::ask(need);
                let _ = std::mem::replace(&mut held, fresh);
                now = need;
            }
        }
    });
}

#[cfg(target_os = "macos")]
mod system {
    use super::Need;
    use objc2::rc::Retained;
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2_foundation::{ns_string, NSActivityOptions, NSProcessInfo};

    pub struct Held(Retained<ProtocolObject<dyn NSObjectProtocol>>);

    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: it is the one `beginActivityWithOptions` gave, ended once.
            unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
        }
    }

    pub fn ask(need: Need) -> Option<Held> {
        let mut options = NSActivityOptions::UserInitiatedAllowingIdleSystemSleep
            | NSActivityOptions::LatencyCritical;
        match need {
            Need::Nothing => return None,
            Need::Running => {}
            Need::Playing => options |= NSActivityOptions::IdleSystemSleepDisabled,
        }
        let why = ns_string!("net.xerohost.fogat.servers");
        Some(Held(
            NSProcessInfo::processInfo().beginActivityWithOptions_reason(options, why),
        ))
    }
}

#[cfg(windows)]
mod system {
    use super::Need;
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
    };

    /// Each request replaces the previous one, so there is nothing to let go of.
    pub fn ask(need: Need) -> Option<()> {
        let never = PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
        let throttling = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            // Without a mask, Windows decides again.
            ControlMask: if need == Need::Nothing { 0 } else { never },
            StateMask: 0,
        };
        let awake = if need == Need::Playing {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        // SAFETY: the structure lives through the call and its size is its own.
        // Old versions of Windows refuse it, and nothing is lost.
        unsafe {
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                std::ptr::from_ref(&throttling).cast(),
                size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            );
            SetThreadExecutionState(awake);
        }
        None
    }
}

/// Linux does not slow down programs without a window.
#[cfg(not(any(target_os = "macos", windows)))]
mod system {
    pub fn ask(_: super::Need) -> Option<()> {
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "asks the system itself"]
    fn the_mac_stays_awake_only_while_someone_plays() {
        let awake = || {
            let mut pmset = std::process::Command::new("pmset");
            let out = pmset.args(["-g", "assertions"]).output().unwrap();
            String::from_utf8_lossy(&out.stdout).contains("net.xerohost.fogat.servers")
        };
        let playing = system::ask(Need::Playing);
        assert!(awake());
        drop(playing);
        assert!(!awake());
        let _running = system::ask(Need::Running);
        assert!(!awake());
    }
}

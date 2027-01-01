//! What Fogat does without being asked each time: start servers when it opens,
//! start again the ones that crash, and the scheduled tasks and backups.

use super::*;
use fogat_core::discord::Happening;
use fogat_remote::messages::NoticeKind;

/// More than this many crashes in `RECOVERY_WINDOW` seconds and it stays off:
/// something is broken and starting it again would not fix it.
const MAX_RECOVERIES: usize = 3;
const RECOVERY_WINDOW: i64 = 600;
const RECOVERY_WAIT: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Notice {
    Crashed,
    Restarting,
    GaveUp,
    AutoStartFailed,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NoticeEvent {
    server_id: i64,
    notice: Notice,
    error: Option<String>,
}

fn tell(app: &AppHandle, server_id: i64, notice: Notice, error: Option<String>) {
    let kind = match notice {
        Notice::Crashed => NoticeKind::Crashed,
        Notice::Restarting => NoticeKind::Restarting,
        Notice::GaveUp | Notice::AutoStartFailed => NoticeKind::GaveUp,
    };
    remote::notify(app, Some(server_id), kind);
    match notice {
        Notice::Crashed => discord::tell(app, server_id, Happening::Crashed),
        Notice::Restarting => discord::tell(app, server_id, Happening::Restarting),
        Notice::GaveUp => discord::tell(app, server_id, Happening::GaveUp),
        // It never came on, so it did not crash.
        Notice::AutoStartFailed => {}
    }
    let event = NoticeEvent {
        server_id,
        notice,
        error,
    };
    let _ = app.emit("server-notice", event);
}

pub fn could_not_start(app: &AppHandle, server_id: i64, error: String) {
    tell(app, server_id, Notice::AutoStartFailed, Some(error));
}

/// Each job has its own thread: a long backup must not delay the rest.
pub fn begin(app: &AppHandle) {
    every(app, Duration::from_secs(2), |app, state| {
        let running: Vec<(i64, u32, Option<u16>)> = state
            .processes
            .running_ids()
            .into_iter()
            .filter_map(|id| {
                let process = state.processes.process_info(id)?;
                Some((id, process.pid, process.cores))
            })
            .collect();
        if let Err(err) = state.usage.sample(&running) {
            logs::error(&err.to_string());
        }
        metrics::collect(state, &running);
        for id in state.processes.new_crashes() {
            on_crash(app, state, id);
        }
        // On a PC they were lost with the PC itself, and are not for Fogat to start.
        let lost = state.processes.take_lost();
        if cfg!(mobile) {
            lost.into_iter().for_each(|lost| on_lost(app, state, lost));
        }
    });
    every(app, Duration::from_secs(20), run_due_schedules);
    every(app, Duration::from_secs(20), |_, state| {
        let found = state.processes.find_silent().len();
        if found > 0 {
            logs::info(&format!("{found} servers answered again"));
        }
    });
    every(app, Duration::from_secs(60), run_scheduled_backups);
    // Its own thread: one folder at a time, and never in anyone's way.
    every(app, Duration::from_secs(1), metrics::measure_next);
    every(app, Duration::from_secs(3600), |_, state| {
        metrics::prune(state)
    });
    every(app, Duration::from_secs(30), |_, state| {
        people::lift_ended_bans(state)
    });
    every(app, Duration::from_secs(1800), |_, state| {
        empty_old_trash(state)
    });
    let app = app.clone();
    std::thread::spawn(move || {
        if let Some(state) = app.try_state::<AppState>() {
            // Before any server starts: its files may have to move.
            tidy_own_files(&state);
            trying::resume(&app, &state);
            empty_old_trash(&state);
            metrics::prune(&state);
            start_with_fogat(&app, &state);
        }
    });
}

/// Older versions left Fogat's files loose in each server.
fn tidy_own_files(state: &AppState) {
    each_idle_server(state, |dir, _| {
        fogat_core::own::tidy(dir).map_err(|err| err.to_string())
    });
}

pub fn empty_old_trash(state: &AppState) {
    let now = backups::epoch_now();
    each_idle_server(state, |dir, settings| {
        bin::delete_old(dir, settings.trash_days, now).map_err(|err| err.to_string())
    });
}

/// Skips the ones in the middle of something: there will be another round.
fn each_idle_server(state: &AppState, work: impl Fn(&Path, &Settings) -> Result<(), String>) {
    let Ok(settings) = with_db(state, |db| db.get_settings()) else {
        return;
    };
    for record in with_db(state, |db| db.list_servers()).unwrap_or_default() {
        let Ok(_guard) = reserve(state, record.id) else {
            continue;
        };
        let dir = dir_of(&record, &settings);
        if !dir.is_dir() {
            continue;
        }
        if let Err(err) = work(&dir, &settings) {
            logs::error(&err);
        }
    }
}

pub fn every(
    app: &AppHandle,
    pause: Duration,
    work: impl Fn(&AppHandle, &AppState) + Send + 'static,
) {
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(pause);
        if let Some(state) = app.try_state::<AppState>() {
            work(&app, &state);
        }
    });
}

pub fn launch_now(app: &AppHandle, state: &AppState, server_id: i64) -> Result<(), String> {
    let _guard = reserve(state, server_id)?;
    if state.processes.is_running(server_id) {
        return Ok(());
    }
    let record = record_of(state, server_id)?;
    tauri::async_runtime::block_on(launch(app, state, &record))
}

fn start_with_fogat(app: &AppHandle, state: &AppState) {
    for record in with_db(state, |db| db.list_servers()).unwrap_or_default() {
        let wanted = with_db(state, |db| db.startup(record.id)).is_ok_and(|s| s.auto_start);
        if !wanted || !record.installed {
            continue;
        }
        if let Err(err) = launch_now(app, state, record.id) {
            logs::error(&err);
            // The interface is still loading: give it time to listen.
            std::thread::sleep(Duration::from_secs(3));
            tell(app, record.id, Notice::AutoStartFailed, Some(err));
        }
    }
}

fn on_crash(app: &AppHandle, state: &AppState, server_id: i64) {
    // It was opened to see whether it would: what follows is decided there.
    if state
        .trials
        .explains(server_id, state.processes.status(server_id).crashed_at)
    {
        return;
    }
    let by_system = state.processes.was_closed_by_system(server_id);
    logs::error(if by_system {
        "The system closed a server, which usually means that it ran out of memory."
    } else {
        "A server closed by itself."
    });
    if state.closing.load(Ordering::SeqCst) {
        return;
    }
    let wanted = with_db(state, |db| db.startup(server_id)).is_ok_and(|s| s.restart_on_crash);
    // A phone closes what it wants: nobody decided that the server had to end.
    if !wanted && !(cfg!(mobile) && by_system) {
        return tell(app, server_id, Notice::Crashed, None);
    }
    recover(app, state, server_id, || {});
}

/// It vanished with its keeper: Android closed both, or the whole app.
#[cfg_attr(desktop, allow(unused_variables))]
fn on_lost(app: &AppHandle, state: &AppState, lost: Lost) {
    #[cfg(mobile)]
    {
        if !phone::may_bring_back(&state.app_data, &lost) {
            return tell(app, lost.id, Notice::Crashed, None);
        }
        logs::error("The system closed a server together with what kept it on.");
        recover(app, state, lost.id, move || phone::finish_alone(lost.pid));
    }
}

/// Starts it again in a moment, unless it keeps falling. `before` has the time
/// it needs, just before that.
fn recover(
    app: &AppHandle,
    state: &AppState,
    server_id: i64,
    before: impl FnOnce() + Send + 'static,
) {
    let now = backups::epoch_now();
    let allowed = state.recoveries.lock().is_ok_and(|mut all| {
        let times = all.entry(server_id).or_default();
        times.retain(|at| now - at < RECOVERY_WINDOW);
        let allowed = times.len() < MAX_RECOVERIES;
        if allowed {
            times.push(now);
        }
        allowed
    });
    if !allowed {
        return tell(app, server_id, Notice::GaveUp, None);
    }
    tell(app, server_id, Notice::Restarting, None);
    let app = app.clone();
    #[cfg(mobile)]
    let coming = phone::Coming::begin();
    std::thread::spawn(move || {
        #[cfg(mobile)]
        let _coming = coming;
        std::thread::sleep(RECOVERY_WAIT);
        before();
        if let Some(state) = app.try_state::<AppState>() {
            if let Err(err) = launch_now(&app, &state, server_id) {
                logs::error(&err);
                tell(&app, server_id, Notice::GaveUp, Some(err));
            }
        }
    });
}

fn run_due_schedules(app: &AppHandle, state: &AppState) {
    let now = Moment::now();
    for schedule in with_db(state, |db| db.schedules(None)).unwrap_or_default() {
        if !schedule.is_due(now) || state.closing.load(Ordering::SeqCst) {
            continue;
        }
        // Marked before its thread begins: the next round must not repeat it.
        let _ = with_db(state, |db| db.mark_schedule_run(schedule.id, now.epoch));
        let app = app.clone();
        std::thread::spawn(move || {
            if let Some(state) = app.try_state::<AppState>() {
                // Its error stays next to the task, in the interface.
                let _ = run(&app, &state, &schedule);
            }
        });
    }
}

pub fn run(app: &AppHandle, state: &AppState, schedule: &Schedule) -> Result<(), String> {
    with_db(state, |db| {
        db.mark_schedule_run(schedule.id, backups::epoch_now())
    })?;
    let result = act(app, state, schedule);
    if let Err(err) = &result {
        logs::error(err);
        let _ = with_db(state, |db| db.set_schedule_error(schedule.id, err));
    }
    result
}

fn act(app: &AppHandle, state: &AppState, schedule: &Schedule) -> Result<(), String> {
    let id = schedule.server_id;
    let status = state.processes.status(id);
    match schedule.plan.action {
        Action::Start => launch_now(app, state, id),
        // Already as wanted.
        Action::Stop if !status.running => {
            // Asleep, anyone could turn it on again.
            state.sleepers.rouse(id);
            Ok(())
        }
        Action::Command | Action::Restart if !status.running => {
            Err("The server was off, so there was nothing to do.".to_string())
        }
        Action::Command => state
            .processes
            .send_command(id, schedule.plan.command.trim().trim_start_matches('/'))
            .map_err(report),
        Action::Stop | Action::Restart => {
            warn_players(state, id, schedule.plan.warning.trim(), &status);
            let _guard = reserve(state, id)?;
            if state.processes.status(id).started_at != status.started_at {
                return Ok(());
            }
            stop_politely(&state.processes, id)?;
            if schedule.plan.action == Action::Stop {
                return Ok(());
            }
            let record = record_of(state, id)?;
            tauri::async_runtime::block_on(launch(app, state, &record))
        }
        Action::Backup => {
            let _guard = reserve(state, id)?;
            if let Err(err) = metrics::require_storage(state, id, 0) {
                metrics::backup_skipped(app, state, id);
                return Err(err);
            }
            metrics::backup_fits(state, id);
            let settings = with_db(state, |db| db.get_settings())?;
            let dir = dir_of(&record_of(state, id)?, &settings);
            let manifest = with_db(state, |db| db.manifest(id))?;
            make_backup(
                &state.processes,
                id,
                &manifest,
                &dir,
                "scheduled",
                Some(settings.backup_limits()),
                &mut |_| {},
            )
            .map(|_| ())
            .map_err(report)
        }
    }
}

/// One minute for whoever is playing. Nobody inside, nothing to wait for.
fn warn_players(state: &AppState, id: i64, warning: &str, status: &LiveStatus) {
    if warning.is_empty() || status.players.is_empty() {
        return;
    }
    let _ = state.processes.send_command(id, &format!("say {warning}"));
    for _ in 0..60 {
        std::thread::sleep(Duration::from_secs(1));
        if state.processes.status(id).started_at != status.started_at {
            return;
        }
    }
}

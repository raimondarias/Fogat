//! Moving a server to XeroHost with the person's own key, which stays in the
//! secure storage of the system.

use super::*;
use fogat_core::hosting::{Contents, Existing, HostedServer, Move, Moved, Panel};
use fogat_core::soulshale;
use fogat_tunnel::{KeyStore, SystemKeyStore};

const KEY: SystemKeyStore = SystemKeyStore("xerohost-panel");
/// The uploads of now, to be able to cancel them.
static UPLOADS: Mutex<Vec<(i64, Arc<AtomicBool>)>> = Mutex::new(Vec::new());

/// Taken off the list however it ends.
struct Upload(i64);

impl Upload {
    fn begin(server_id: i64) -> (Self, Arc<AtomicBool>) {
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut uploads) = UPLOADS.lock() {
            uploads.push((server_id, Arc::clone(&cancel)));
        }
        (Self(server_id), cancel)
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        if let Ok(mut uploads) = UPLOADS.lock() {
            uploads.retain(|(id, _)| *id != self.0);
        }
    }
}

/// All of them when Fogat closes, which would wait for hours otherwise.
pub fn cancel(server_id: Option<i64>) {
    if let Ok(uploads) = UPLOADS.lock() {
        for (id, cancel) in uploads.iter() {
            if server_id.is_none_or(|wanted| wanted == *id) {
                cancel.store(true, Ordering::SeqCst);
            }
        }
    }
}

fn panel() -> Result<Option<Panel>, String> {
    KEY.load()
        .map_err(report)?
        .map(|key| Panel::new(&key).map_err(report))
        .transpose()
}

/// The servers of the account, or nothing when no key was given yet.
#[tauri::command]
pub async fn hosting_servers(app: AppHandle) -> Result<Option<Vec<HostedServer>>, String> {
    blocking(app, |_| {
        panel()?
            .map(|panel| panel.servers().map_err(report))
            .transpose()
    })
    .await
}

/// Keeps the key only if the panel accepts it.
#[tauri::command]
pub async fn hosting_connect(app: AppHandle, key: String) -> Result<Vec<HostedServer>, String> {
    blocking(app, move |_| {
        let servers = Panel::new(&key)
            .and_then(|panel| panel.servers())
            .map_err(report)?;
        KEY.save(key.trim()).map_err(report)?;
        Ok(servers)
    })
    .await
}

#[tauri::command]
pub async fn hosting_disconnect(app: AppHandle) -> Result<(), String> {
    blocking(app, |_| KEY.clear().map_err(report)).await
}

/// What the chosen server has, before deciding what to do with it.
#[tauri::command]
pub async fn hosting_contents(app: AppHandle, target: String) -> Result<Contents, String> {
    blocking(app, move |_| {
        let panel = panel()?.ok_or("Connect your XeroHost account first.")?;
        panel.contents(&target).map_err(report)
    })
    .await
}

#[tauri::command]
pub fn hosting_cancel(server_id: i64) {
    cancel(Some(server_id));
}

/// Stops the server here, copies it there and starts that one.
#[tauri::command]
pub async fn hosting_move(
    app: AppHandle,
    server_id: i64,
    target: String,
    existing: Existing,
) -> Result<Moved, String> {
    let state = app.state::<AppState>();
    let _guard = reserve(&state, server_id)?;
    let (_upload, cancel) = Upload::begin(server_id);
    let mut progress = progress_for(app.clone(), server_id);
    blocking(app.clone(), move |state| {
        let record = record_of(state, server_id)?;
        let dir = server_dir(state, server_id)?;
        if record.kind == "Bedrock" {
            return Err("Only Java servers can be moved to XeroHost for now.".to_string());
        }
        if record.kind == soulshale::KIND {
            return Err(
                "Soulshale servers cannot be moved to XeroHost yet: change the software first."
                    .to_string(),
            );
        }
        if properties::eula_accepted(&dir) != Some(true) {
            return Err("Accept the Minecraft EULA before starting the server.".to_string());
        }
        let panel = panel()?.ok_or("Connect your XeroHost account first.")?;
        state.sleepers.rouse(server_id);
        if state.processes.is_running(server_id) {
            progress("Saving the world…".to_string());
            stop_politely(&state.processes, server_id)?;
        }
        let what = Move {
            dir: &dir,
            kind: &record.kind,
            version: &record.version,
            now: backups::epoch_now(),
            existing,
        };
        panel
            .receive(&target, &what, &cancel, &mut progress)
            .map_err(report)
    })
    .await
}

//! Tauri-side networking plumbing.
//!
//! The probe itself lives in [`tsuki_core::network`] so the TUI can share it;
//! this module only adds the Tauri command, the background watcher and the
//! reconnect resume.

use tauri::{AppHandle, Manager};

use crate::commands::downloads;
use crate::events;
use crate::state::AppState;

pub use tsuki_core::network::{
    Transition, WATCHER_INTERVAL, begin_resume, check_now, end_resume, is_online, last_known,
    transition,
};

/// Frontend seed for the connectivity banner. The cache makes this cheap.
#[tauri::command]
pub async fn network_status() -> bool {
    is_online().await
}

/// Requeue queued rows once connectivity returns. Only one resume runs at a
/// time; `resume_queued` re-checks the live queue, so running and paused jobs
/// are never restarted by this path.
fn resume_after_reconnect(app: &AppHandle) {
    if !begin_resume() {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Some(state) = handle.try_state::<AppState>() {
            match downloads::resume_queued(&state).await {
                Ok(count) if count > 0 => {
                    log::info!("resumed {count} queued download(s) after reconnecting")
                }
                Ok(_) => {}
                Err(error) => log::warn!(
                    "could not resume downloads after reconnecting: {}",
                    error.message()
                ),
            }
        }
        end_resume();
    });
}

/// Background watcher: poll every ~30 s and emit only on actual changes.
pub fn spawn_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(WATCHER_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // `interval` ticks immediately; the startup probe already set the baseline.
        let _ = ticker.tick().await;

        loop {
            ticker.tick().await;
            let previous = last_known();
            let current = check_now().await.online;
            match transition(previous, current) {
                Transition::Unchanged(_) | Transition::Initial(_) => continue,
                Transition::WentOffline => {
                    events::network_offline(&app);
                    events::network_status(&app, false);
                }
                Transition::WentOnline => {
                    events::network_online(&app);
                    events::network_status(&app, true);
                    resume_after_reconnect(&app);
                }
            }
        }
    });
}

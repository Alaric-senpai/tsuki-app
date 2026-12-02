//! App-wide events the frontend listens to.
//!
//! Progress-style streams have their own namespaces (`download://…`). This
//! module holds the coarse "something changed, re-read it" signals so the UI
//! can stay in sync without polling.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::downloader;
use crate::downloader::DownloadSnapshot;
use crate::downloader::events::DownloadEvents;
use crate::downloader::queue::ConsoleLine;

/// Emitted whenever the catalog changed in a way the UI should re-read.
pub const LIBRARY_CHANGED: &str = "library://changed";

/// Emitted on startup (when automatic checks are enabled) and after a manual
/// check finds a newer public release. Carries an `AppRelease` payload.
pub const UPDATE_AVAILABLE: &str = "update://available";

/// Fired on every connectivity change, and once at startup with the seed value.
pub const NETWORK_STATUS: &str = "network://status";
/// Fired at startup / on a watcher transition when connectivity was lost.
pub const NETWORK_OFFLINE: &str = "network://offline";
/// Fired at startup / on a watcher transition when connectivity returned.
pub const NETWORK_ONLINE: &str = "network://online";

/// Payload shared by all three `network://…` events.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkStatus {
    pub online: bool,
}

pub fn library_changed(app: &AppHandle) {
    if let Err(error) = app.emit(LIBRARY_CHANGED, ()) {
        log::warn!("could not emit {LIBRARY_CHANGED}: {error}");
    }
}

fn network_event(app: &AppHandle, name: &str, online: bool) {
    if let Err(error) = app.emit(name, NetworkStatus { online }) {
        log::warn!("could not emit {name}: {error}");
    }
}

pub fn network_status(app: &AppHandle, online: bool) {
    network_event(app, NETWORK_STATUS, online);
}

pub fn network_offline(app: &AppHandle) {
    network_event(app, NETWORK_OFFLINE, false);
}

pub fn network_online(app: &AppHandle) {
    network_event(app, NETWORK_ONLINE, true);
}

/// Emitted after a background source-replacement pass. Carries a
/// `replacement::RepairReport` payload.
pub const REPLACEMENT_COMPLETE: &str = "replacement://complete";

pub fn replacement_complete(app: &AppHandle, report: &impl Serialize) {
    if let Err(error) = app.emit(REPLACEMENT_COMPLETE, report) {
        log::warn!("could not emit {REPLACEMENT_COMPLETE}: {error}");
    }
}

/// Bridges the shared download queue to the webview, the tray and the OS.
///
/// `tsuki-core` owns the queue but must not depend on Tauri, so it reports
/// through [`DownloadEvents`]; this adapter is the only place where a queue
/// event becomes a Tauri event.
pub struct TauriEvents {
    app: AppHandle,
}

impl TauriEvents {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl DownloadEvents for TauriEvents {
    fn state(&self, snapshot: DownloadSnapshot) {
        if let Err(error) = self.app.emit(downloader::queue::EVENT_STATE, snapshot) {
            log::warn!("could not emit {}: {error}", downloader::queue::EVENT_STATE);
        }
    }

    fn console(&self, line: ConsoleLine) {
        if let Err(error) = self.app.emit(downloader::queue::EVENT_CONSOLE, line) {
            log::warn!(
                "could not emit {}: {error}",
                downloader::queue::EVENT_CONSOLE
            );
        }
    }

    fn removed(&self, episode_id: i64) {
        if let Err(error) = self.app.emit(downloader::queue::EVENT_REMOVED, episode_id) {
            log::warn!(
                "could not emit {}: {error}",
                downloader::queue::EVENT_REMOVED
            );
        }
    }

    fn library_changed(&self) {
        library_changed(&self.app);
    }

    fn notify(&self, title: &str, body: &str) {
        use tauri_plugin_notification::NotificationExt;
        if let Err(error) = self
            .app
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show()
        {
            log::warn!("could not show a notification: {error}");
        }
    }

    fn queue_depth(&self, active: usize, speed_bps: f64) {
        refresh_tray(&self.app, active, speed_bps);
    }
}

/// Push the current queue depth and speed into the tray tooltip.
fn refresh_tray(app: &AppHandle, count: usize, speed_bps: f64) {
    let Some(tray) = app.tray_by_id(downloader::TRAY_ID) else {
        return;
    };
    let tooltip = if count == 0 {
        "Tsuki — idle".to_string()
    } else {
        format!(
            "Tsuki — {count} downloading · {:.1} MB/s",
            speed_bps / (1024.0 * 1024.0)
        )
    };
    let _ = tray.set_tooltip(Some(tooltip));
    let _ = tray.set_title(if count == 0 {
        None
    } else {
        Some(count.to_string())
    });
}

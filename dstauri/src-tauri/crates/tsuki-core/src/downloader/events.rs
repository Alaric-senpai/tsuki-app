//! Event sink for the download queue.
//!
//! The queue lives in `tsuki-core`, which must not know about Tauri, a webview
//! or a terminal. Everything the outside world needs to observe goes through
//! [`DownloadEvents`]:
//!
//! * the desktop app emits `download://state` / `download://console` events,
//!   updates the tray and shows desktop notifications;
//! * `tsuki-cli` forwards the same values into its own channel;
//! * tests use [`NoopEvents`].

use super::queue::{ConsoleLine, DownloadSnapshot};

/// Receives queue activity. Implementations must be cheap and non-blocking:
/// every method is called from a download worker.
pub trait DownloadEvents: Send + Sync + 'static {
    /// A job's state changed (queued, resolving, downloading, done, failed…).
    fn state(&self, snapshot: DownloadSnapshot);
    /// One line of yt-dlp output (already trimmed).
    fn console(&self, line: ConsoleLine);
    /// A queue row was dropped; listeners must not resurrect it.
    fn removed(&self, episode_id: i64);
    /// Catalog rows changed and should be re-read.
    fn library_changed(&self);
    /// Optional user-facing notification (opted in via `background_downloads`).
    fn notify(&self, _title: &str, _body: &str) {}
    /// Optional queue-depth hook; the desktop app renders it in the tray.
    fn queue_depth(&self, _active: usize, _speed_bps: f64) {}
}

/// Discards everything. Used by tests and by headless queue runs.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopEvents;

impl DownloadEvents for NoopEvents {
    fn state(&self, _snapshot: DownloadSnapshot) {}
    fn console(&self, _line: ConsoleLine) {}
    fn removed(&self, _episode_id: i64) {}
    fn library_changed(&self) {}
}

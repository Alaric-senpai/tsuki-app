//! Task spawning without a Tauri dependency.
//!
//! The desktop app runs on Tauri's global Tokio runtime; the TUI runs on the
//! `#[tokio::main]` runtime. Neither gives us a spawn point that works from a
//! synchronous constructor, so this module resolves one, in order:
//!
//! 1. a handle installed by the host process ([`set_handle`]),
//! 2. the current thread's runtime (`Handle::try_current`),
//! 3. a lazily built fallback runtime owned by this crate.
//!
//! The fallback exists so a unit test or an embedded tool can construct a
//! [`crate::downloader::DownloadManager`] without ceremony.

use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::{Builder, Handle, Runtime};

static INSTALLED: OnceLock<Handle> = OnceLock::new();
static FALLBACK: OnceLock<Result<Runtime, String>> = OnceLock::new();

/// Let the host provide its runtime. Later calls are ignored, so this is safe
/// to call from more than one startup path.
pub fn set_handle(handle: Handle) {
    let _ = INSTALLED.set(handle);
}

fn handle() -> Option<Handle> {
    INSTALLED
        .get()
        .cloned()
        .or_else(|| Handle::try_current().ok())
}

/// Spawn a background task on whichever runtime is available.
pub fn spawn<F>(future: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    if let Some(handle) = handle() {
        handle.spawn(future);
        return;
    }
    match FALLBACK.get_or_init(|| {
        Builder::new_multi_thread()
            .enable_all()
            .thread_name("tsuki-core")
            .build()
            .map_err(|error| error.to_string())
    }) {
        Ok(runtime) => {
            runtime.spawn(future);
        }
        Err(error) => {
            log::error!("could not start the Tsuki background runtime: {error}");
        }
    }
}

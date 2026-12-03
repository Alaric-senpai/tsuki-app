//! Tsuki TUI — a terminal front end for the same catalog, sources and
//! download queue as the desktop app.
//!
//! No GTK, WebKit or Node runtime: this binary links only `tsuki-core` plus
//! ratatui/crossterm, so it builds and runs in Termux and is handy for testing
//! sources without launching the desktop app.

mod app;
mod events;
mod format;
mod layout;
mod paths;
mod screens;
mod theme;
mod widgets;

use std::sync::Arc;

use clap_like::Options;
use tsuki_core::config::ConfigStore;
use tsuki_core::db::Db;
use tsuki_core::downloader::events::DownloadEvents;
use tsuki_core::downloader::{DownloadManager, clamp_concurrency};
use tsuki_core::state::AppState;

use crate::events::EventLoop;
use crate::paths::Paths;

/// Tiny hand-rolled flag parser: keeps the CLI dependency surface small for
/// Termux builds.
mod clap_like {
    #[derive(Debug, Default)]
    pub struct Options {
        pub config_dir: Option<std::path::PathBuf>,
        pub data_dir: Option<std::path::PathBuf>,
        pub no_resume: bool,
        pub help: bool,
    }

    pub fn parse(args: impl IntoIterator<Item = String>) -> Options {
        let mut options = Options::default();
        let mut iter = args.into_iter().skip(1);
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--config-dir" => {
                    if let Some(value) = iter.next() {
                        options.config_dir = Some(value.into());
                    }
                }
                "--data-dir" => {
                    if let Some(value) = iter.next() {
                        options.data_dir = Some(value.into());
                    }
                }
                "--no-resume" => options.no_resume = true,
                "-h" | "--help" => options.help = true,
                other => eprintln!("tsuki-cli: unknown argument {other:?} (try --help)"),
            }
        }
        options
    }

    pub fn usage() -> &'static str {
        "\
tsuki-cli — terminal front end for Tsuki

USAGE:
  tsuki-cli [OPTIONS]

OPTIONS:
  --config-dir <DIR>   Override the config directory
  --data-dir <DIR>     Override the app-data directory (database, cache, binaries)
  --no-resume          Do not requeue downloads left pending by the last session
  -h, --help           Show this help

ENV:
  TSUKI_CONFIG_DIR, TSUKI_DATA_DIR   Same overrides as the flags
  XDG_CONFIG_HOME, XDG_DATA_HOME     Platform roots
  NO_COLOR                           Disable colour (meaning stays in the text)
  TSUKI_ASCII                        ASCII borders, bars and symbols

KEYS:
  ?            help / key map
  ↑ ↓ / j k    move selection (Space marks on multi-select screens)
  PgUp / PgDn  jump ten rows (Ctrl+D / Ctrl+U also work)
  Enter        open / confirm / edit
  /            search Explore, or filter Library / Series
  Esc          dismiss a message, clear a filter, then go back
  q            back one level; quit at the top level
  Ctrl+C       quit from anywhere
  1–6 / Tab    jump between screens (clicking the rail is the main path)

MOUSE:
  click nav    switch screen
  click row    select · click again to open
  wheel        scroll the focused list (console on the Console screen)
  right click  back one level (same as Esc)
"
    }
}

#[tokio::main]
async fn main() {
    let options = clap_like::parse(std::env::args());
    if options.help {
        print!("{}", clap_like::usage());
        return;
    }

    theme::init();
    if let Err(error) = run(options).await {
        eprintln!("tsuki-cli: {error}");
        std::process::exit(1);
    }
}

async fn run(options: Options) -> Result<(), String> {
    let paths = Paths::detect(options.config_dir, options.data_dir);
    for dir in [
        &paths.config_dir,
        &paths.data_dir,
        &paths.explore_cache(),
        &paths.bin_dir(),
    ] {
        std::fs::create_dir_all(dir)
            .map_err(|err| format!("could not create {}: {err}", dir.display()))?;
    }

    let store = ConfigStore::new(paths.config_dir.clone());
    let mut config = store
        .load_or_create()
        .map_err(|error| format!("{} ({})", error.message(), error.detail()))?;

    let db = Db::connect(&paths.database())
        .await
        .map_err(|error| format!("{} ({})", error.message(), error.detail()))?;

    // The TUI must see the same caches as the desktop app.
    tsuki_core::sources::set_app_data_dir(paths.data_dir.clone());
    tsuki_core::sources::cache::init(paths.explore_cache());

    if let Some(summary) =
        tsuki_core::migrate::run_pending_migration(db.pool(), &store, &mut config, &paths.data_dir)
            .await
            .map_err(|error| format!("{} ({})", error.message(), error.detail()))?
    {
        eprintln!(
            "imported legacy catalog: {} series, {} episodes",
            summary.series_created, summary.episodes_added
        );
    }

    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let events: Arc<dyn DownloadEvents> = Arc::new(TerminalEvents::new(tx.clone()));
    let concurrency = config
        .settings
        .get("concurrent_downloads")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(3);
    let downloads = DownloadManager::new(
        db.pool().clone(),
        events,
        paths.data_dir.clone(),
        clamp_concurrency(concurrency),
    );
    let background = config
        .settings
        .get("background_downloads")
        .is_some_and(|value| value == "1");
    downloads.set_background_notifications(background);

    let roots = vec![tsuki_core::db::queries::expand_dir(
        config
            .settings
            .get("global_save_dir")
            .map(String::as_str)
            .unwrap_or("~/Videos"),
    )];
    let state = Arc::new(AppState::new(
        store,
        config,
        db,
        paths.data_dir.clone(),
        downloads,
        roots,
    ));

    if !options.no_resume {
        match tsuki_core::actions::resume_queued(&state).await {
            Ok(count) if count > 0 => {
                eprintln!("resumed {count} queued download(s)");
            }
            Ok(_) => {}
            Err(error) => eprintln!("could not resume downloads: {}", error.message()),
        }
    }

    let mut terminal = ratatui::init();
    // Mouse is an accelerator, never the only way to reach anything; the key
    // map in `?` stays complete. Capture is released before the screen is
    // restored — and by a panic hook — so the user's terminal is left exactly
    // as we found it.
    let _ = ratatui::crossterm::execute!(
        std::io::stdout(),
        ratatui::crossterm::event::EnableMouseCapture
    );
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = ratatui::crossterm::execute!(
            std::io::stdout(),
            ratatui::crossterm::event::DisableMouseCapture
        );
        previous_hook(info);
    }));
    let result = EventLoop::new(state, tx, rx).run(&mut terminal).await;
    let _ = ratatui::crossterm::execute!(
        std::io::stdout(),
        ratatui::crossterm::event::DisableMouseCapture
    );
    ratatui::restore();

    result
}

/// Queue events forwarded into the TUI event loop.
struct TerminalEvents {
    tx: tokio::sync::mpsc::UnboundedSender<events::Event>,
}

impl TerminalEvents {
    fn new(tx: tokio::sync::mpsc::UnboundedSender<events::Event>) -> Self {
        Self { tx }
    }
}

impl DownloadEvents for TerminalEvents {
    fn state(&self, snapshot: tsuki_core::downloader::DownloadSnapshot) {
        let _ = self
            .tx
            .send(events::Event::Message(events::Msg::QueueOne(snapshot)));
    }

    fn console(&self, line: tsuki_core::downloader::queue::ConsoleLine) {
        let _ = self
            .tx
            .send(events::Event::Message(events::Msg::Console(line)));
    }

    fn removed(&self, episode_id: i64) {
        let _ = self
            .tx
            .send(events::Event::Message(events::Msg::Removed(episode_id)));
    }

    fn library_changed(&self) {
        let _ = self
            .tx
            .send(events::Event::Message(events::Msg::LibraryDirty));
    }

    fn notify(&self, title: &str, body: &str) {
        let _ = self.tx.send(events::Event::Message(events::Msg::Toast(
            events::Level::Info,
            format!("{title}: {body}"),
        )));
    }
}

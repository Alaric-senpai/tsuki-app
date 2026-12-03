//! Input, tick and background-message plumbing for the TUI.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crossterm::event::{self, Event as TermEvent, KeyEvent, KeyEventKind, MouseEvent};
use tokio::sync::mpsc;

use tsuki_core::config::Config;
use tsuki_core::db::models::{Episode, LibraryStats, SeriesSummary};
use tsuki_core::downloader::DownloadSnapshot;
use tsuki_core::downloader::queue::ConsoleLine;
use tsuki_core::explore::SourceImportResult;
use tsuki_core::sources::browse::{CatalogFilters, CatalogPage, SourceSeries};
use tsuki_core::state::AppState;

use crate::app::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warn,
    Error,
}

/// Values produced by background work and queue events.
#[derive(Debug)]
pub enum Msg {
    Library(Vec<SeriesSummary>),
    Episodes(i64, Vec<Episode>),
    Stats(LibraryStats),
    Explore(CatalogPage),
    Filters(CatalogFilters),
    Remote(SourceSeries),
    Imported(SourceImportResult),
    SeriesCreated(i64),
    Queue(Vec<DownloadSnapshot>),
    QueueOne(DownloadSnapshot),
    Console(ConsoleLine),
    Removed(i64),
    LibraryDirty,
    Settings(Config),
    Toast(Level, String),
    Busy(bool),
    Error(String),
}

/// One loop iteration.
///
/// `Msg` is large (it carries catalog pages); the enum lives on an unbounded
/// channel that is drained once per frame, so boxing it would only add
/// indirection to the hot path of the UI loop.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum Event {
    Input(KeyEvent),
    Mouse(MouseEvent),
    Tick,
    Message(Msg),
}

/// Reads keys on a dedicated OS thread so the async loop never blocks on a
/// terminal read.
pub struct InputTask {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl InputTask {
    pub fn spawn(tx: mpsc::UnboundedSender<Event>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                match event::poll(Duration::from_millis(120)) {
                    Ok(true) => match event::read() {
                        Ok(TermEvent::Key(key)) if key.kind == KeyEventKind::Press => {
                            let _ = tx.send(Event::Input(key));
                        }
                        Ok(TermEvent::Mouse(mouse)) => {
                            let _ = tx.send(Event::Mouse(mouse));
                        }
                        Ok(_) => {}
                        Err(error) => {
                            let _ = tx.send(Event::Message(Msg::Error(format!(
                                "terminal input failed: {error}"
                            ))));
                            break;
                        }
                    },
                    Ok(false) => continue,
                    Err(error) => {
                        let _ = tx.send(Event::Message(Msg::Error(format!(
                            "terminal input failed: {error}"
                        ))));
                        break;
                    }
                }
            }
        });
        Self {
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for InputTask {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub struct EventLoop {
    app: App,
    rx: mpsc::UnboundedReceiver<Event>,
}

impl EventLoop {
    pub fn new(
        state: Arc<AppState>,
        tx: mpsc::UnboundedSender<Event>,
        rx: mpsc::UnboundedReceiver<Event>,
    ) -> Self {
        let app = App::new(state, tx);
        Self { app, rx }
    }

    pub async fn run(mut self, terminal: &mut ratatui::DefaultTerminal) -> Result<(), String> {
        let input = InputTask::spawn(self.app.tx.clone());
        let tick_tx = self.app.tx.clone();
        let tick = tokio::spawn(async move {
            let mut timer = tokio::time::interval(Duration::from_millis(400));
            timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                timer.tick().await;
                if tick_tx.send(Event::Tick).is_err() {
                    break;
                }
            }
        });

        self.app.refresh();
        terminal
            .draw(|frame| self.app.render(frame))
            .map_err(|error| format!("could not draw the interface: {error}"))?;

        while self.app.running {
            let Some(event) = self.rx.recv().await else {
                break;
            };
            match event {
                Event::Input(key) => self.app.on_key(key),
                Event::Mouse(mouse) => {
                    let size = terminal
                        .size()
                        .map_err(|error| format!("could not read the terminal size: {error}"))?;
                    self.app.on_mouse(
                        mouse,
                        ratatui::layout::Rect::new(0, 0, size.width, size.height),
                    );
                }
                Event::Tick => self.app.on_tick(),
                Event::Message(message) => self.app.on_message(message),
            }
            self.app.expire_toast();
            terminal
                .draw(|frame| self.app.render(frame))
                .map_err(|error| format!("could not draw the interface: {error}"))?;
        }

        tick.abort();
        drop(input);
        Ok(())
    }
}

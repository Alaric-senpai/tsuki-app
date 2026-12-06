//! Application state and key handling for the Tsuki TUI.
//!
//! All data access goes through `tsuki-core`, exactly like the desktop app:
//! the TUI owns no SQL, no HTTP client and no yt-dlp process of its own.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use tokio::sync::mpsc;

use tsuki_core::config::Config;
use tsuki_core::db::models::{Episode, LibraryStats, SeriesSummary};
use tsuki_core::db::queries;
use tsuki_core::downloader::DownloadSnapshot;
use tsuki_core::downloader::queue::ConsoleLine;
use tsuki_core::explore;
use tsuki_core::sources::browse::{CatalogFilters, CatalogPage, FilterOption, SourceSeries};
use tsuki_core::sources::donghuastream::browse::{CatalogExtras, CatalogQuery};
use tsuki_core::state::AppState;

use crate::events::{Event, Level, Msg};
use crate::format;
use crate::layout::Geometry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Library,
    Series,
    Explore,
    Downloads,
    Settings,
    Console,
}

impl Screen {
    pub const ALL: [Self; 6] = [
        Self::Library,
        Self::Series,
        Self::Explore,
        Self::Downloads,
        Self::Settings,
        Self::Console,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Library => "Library",
            Self::Series => "Series",
            Self::Explore => "Explore",
            Self::Downloads => "Downloads",
            Self::Settings => "Settings",
            Self::Console => "Console",
        }
    }
}

/// A destructive action waiting for an explicit yes.
#[derive(Debug, Clone)]
pub enum Pending {
    DeleteSeries(i64),
    CancelEpisode(i64),
    RemoveQueue(i64),
    ClearQueue,
    UnqueueAll,
    CancelAll,
    Quit,
}

#[derive(Debug, Clone)]
pub struct Confirm {
    pub text: String,
    pub action: Pending,
}

/// A line editor for search boxes and setting values.
#[derive(Debug, Clone)]
pub struct InputPrompt {
    pub label: String,
    pub value: String,
    pub action: PromptAction,
}

#[derive(Debug, Clone)]
pub enum PromptAction {
    Search,
    SetExploreFilter,
    FilterLibrary,
    FilterSeries,
    SetSetting(String),
    NewSeries { download: bool },
    NewLibrarySeries,
    AddEpisode(i64),
}

/// One library series offered by the append chooser.
#[derive(Debug, Clone)]
pub struct ChooserItem {
    pub id: i64,
    pub name: String,
    pub episodes: i64,
    pub queued: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChooserAction {
    /// Append the marked (or all) remote episodes to a library series.
    Append { download: bool },
}

/// A right-hand list of choices. Used instead of a free-text id prompt: the
/// user sees every target, can click one, and cannot mistype an id.
#[derive(Debug, Clone)]
pub struct Chooser {
    pub title: String,
    /// What will be appended, e.g. `3 marked of 34 episodes`.
    pub note: String,
    pub items: Vec<ChooserItem>,
    pub sel: usize,
    pub action: ChooserAction,
}

impl Chooser {
    fn move_by(&mut self, delta: isize) {
        if self.items.is_empty() {
            return;
        }
        let last = self.items.len() - 1;
        self.sel = (self.sel as isize + delta).clamp(0, last as isize) as usize;
    }
}

pub struct App {
    pub state: Arc<AppState>,
    pub tx: mpsc::UnboundedSender<Event>,
    pub running: bool,
    pub screen: Screen,
    pub help: bool,
    pub confirm: Option<Confirm>,
    pub prompt: Option<InputPrompt>,
    pub chooser: Option<Chooser>,
    /// Hit regions recorded by the last frame; read by `on_mouse`.
    pub geometry: RefCell<Geometry>,
    pub toast: Option<(Level, String, Instant)>,
    pub busy: bool,
    pub dirty: bool,
    /// Animation tick, advanced every 400 ms. Drives the spinner only.
    pub ticks: u64,

    pub library: Vec<SeriesSummary>,
    /// Indices into `library` after the `/` filter is applied.
    pub library_view: Vec<usize>,
    pub library_sel: usize,
    pub library_filter: String,
    pub stats: Option<LibraryStats>,

    pub series_id: Option<i64>,
    pub episodes: Vec<Episode>,
    /// Indices into `episodes` after the `/` filter is applied.
    pub episode_view: Vec<usize>,
    pub episode_sel: usize,
    pub episode_filter: String,
    pub marked: HashSet<i64>,

    pub explore: Option<CatalogPage>,
    pub filter_catalog: Option<CatalogFilters>,
    pub explore_sel: usize,
    pub explore_query: String,
    pub explore_page: usize,
    pub explore_filters: CatalogQuery,
    pub explore_extras: CatalogExtras,
    /// Source key Explore talks to. Only verified sources are offered.
    pub explore_source: String,
    pub order_index: usize,
    pub remote: Option<SourceSeries>,
    pub remote_sel: usize,
    pub marked_remote: HashSet<String>,

    pub queue: BTreeMap<i64, DownloadSnapshot>,
    pub queue_sel: usize,
    pub console: VecDeque<ConsoleLine>,
    pub show_console: bool,
    /// Lines scrolled up from the bottom; `0` means follow live output.
    pub console_scroll: usize,

    pub settings: Vec<(String, String)>,
    pub settings_sel: usize,
}

impl App {
    pub fn new(state: Arc<AppState>, tx: mpsc::UnboundedSender<Event>) -> Self {
        Self {
            state,
            tx,
            running: true,
            screen: Screen::Library,
            help: false,
            confirm: None,
            prompt: None,
            chooser: None,
            geometry: RefCell::new(Geometry::default()),
            toast: None,
            busy: false,
            dirty: false,
            ticks: 0,
            library: Vec::new(),
            library_view: Vec::new(),
            library_sel: 0,
            library_filter: String::new(),
            stats: None,
            series_id: None,
            episodes: Vec::new(),
            episode_view: Vec::new(),
            episode_sel: 0,
            episode_filter: String::new(),
            marked: HashSet::new(),
            explore: None,
            filter_catalog: None,
            explore_sel: 0,
            explore_query: String::new(),
            explore_page: 1,
            explore_filters: CatalogQuery::default(),
            explore_extras: CatalogExtras::default(),
            explore_source: EXPLORE_SOURCES[0].0.to_string(),
            order_index: 0,
            remote: None,
            remote_sel: 0,
            marked_remote: HashSet::new(),
            queue: BTreeMap::new(),
            queue_sel: 0,
            console: VecDeque::with_capacity(400),
            show_console: false,
            console_scroll: 0,
            settings: Vec::new(),
            settings_sel: 0,
        }
    }

    pub fn render(&self, frame: &mut ratatui::Frame<'_>) {
        crate::screens::render(self, frame);
    }

    /// Recompute the filtered index views after data or filter changes.
    pub fn rebuild_views(&mut self) {
        let needle = self.library_filter.trim().to_lowercase();
        self.library_view = self
            .library
            .iter()
            .enumerate()
            .filter(|(_, series)| needle.is_empty() || series.name.to_lowercase().contains(&needle))
            .map(|(index, _)| index)
            .collect();
        self.library_sel = self
            .library_sel
            .min(self.library_view.len().saturating_sub(1));

        let needle = self.episode_filter.trim().to_lowercase();
        self.episode_view = self
            .episodes
            .iter()
            .enumerate()
            .filter(|(_, episode)| {
                if needle.is_empty() {
                    return true;
                }
                episode.title.to_lowercase().contains(&needle)
                    || episode
                        .episode_number
                        .map(|number| format!("episode {number}"))
                        .is_some_and(|label| label.contains(&needle))
            })
            .map(|(index, _)| index)
            .collect();
        self.episode_sel = self
            .episode_sel
            .min(self.episode_view.len().saturating_sub(1));
    }

    /// The library row under the cursor, honouring the `/` filter.
    pub fn selected_series(&self) -> Option<&SeriesSummary> {
        self.library_view
            .get(self.library_sel)
            .and_then(|index| self.library.get(*index))
    }

    /// Queue episode ids in display order. The queue itself is keyed by id, so
    /// every list view needs this projection.
    pub fn queue_ids(&self) -> Vec<i64> {
        self.queue.keys().copied().collect()
    }

    /// The episode row under the cursor, honouring the `/` filter.
    pub fn selected_episode(&self) -> Option<&Episode> {
        self.episode_view
            .get(self.episode_sel)
            .and_then(|index| self.episodes.get(*index))
    }

    fn send(&self, message: Msg) {
        let _ = self.tx.send(Event::Message(message));
    }

    fn error(&self, error: &tsuki_core::error::AppError) {
        self.send(Msg::Toast(
            Level::Error,
            format!("{} — {}", error.message(), error.detail()),
        ));
    }

    /// Kick off the initial loads. Every refresh is a tokio task; the terminal
    /// keeps drawing while the network or SQLite is busy.
    pub fn refresh(&mut self) {
        self.load_library();
        self.load_stats();
        self.load_queue();
        self.load_settings();
    }

    pub fn load_library(&self) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match queries::list_series(state.db().pool()).await {
                Ok(rows) => {
                    let _ = tx.send(Event::Message(Msg::Library(rows)));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
        });
    }

    pub fn load_stats(&self) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match queries::library_stats(state.db().pool()).await {
                Ok(stats) => {
                    let _ = tx.send(Event::Message(Msg::Stats(stats)));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
        });
    }

    pub fn load_queue(&self) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let rows = state.downloads().snapshots();
            let _ = tx.send(Event::Message(Msg::Queue(rows)));
        });
    }

    fn load_settings(&self) {
        match self.state.config() {
            Ok(config) => self.send(Msg::Settings(config)),
            Err(error) => self.error(&error),
        }
    }

    pub fn load_episodes(&self, series_id: i64) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match queries::list_episodes(state.db().pool(), series_id, None).await {
                Ok(rows) => {
                    let _ = tx.send(Event::Message(Msg::Episodes(series_id, rows)));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
        });
    }

    fn load_explore_filters(&self) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        let source = self.explore_source.clone();
        tokio::spawn(async move {
            match explore::filters(&state, &source, false).await {
                Ok(filters) => {
                    let _ = tx.send(Event::Message(Msg::Filters(filters)));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
        });
    }

    fn search(&self) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        let query = self.explore_query.clone();
        let page = self.explore_page;
        let filters = self.explore_filters.clone();
        let extras = self.explore_extras.clone();
        let order = ORDERS[self.order_index].0.to_string();
        let source = self.explore_source.clone();
        self.send(Msg::Busy(true));
        tokio::spawn(async move {
            let catalog = CatalogQuery {
                search: query,
                genre: filters.genre,
                order,
                status: filters.status,
                kind: filters.kind,
                page,
                limit: 24,
            };
            match explore::catalog_with(&state, &source, catalog, extras, false).await {
                Ok(result) => {
                    let _ = tx.send(Event::Message(Msg::Explore(result)));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
            let _ = tx.send(Event::Message(Msg::Busy(false)));
        });
    }

    /// Switch Explore to the next verified source and reload its catalog.
    fn cycle_explore_source(&mut self) {
        let index = EXPLORE_SOURCES
            .iter()
            .position(|(key, _)| *key == self.explore_source)
            .unwrap_or(0);
        let (key, label) = EXPLORE_SOURCES[(index + 1) % EXPLORE_SOURCES.len()];
        self.explore_source = key.to_string();
        self.explore = None;
        self.remote = None;
        self.explore_sel = 0;
        self.explore_page = 1;
        self.explore_filters = CatalogQuery::default();
        self.explore_extras = CatalogExtras::default();
        self.load_explore_filters();
        self.search();
        self.send(Msg::Toast(Level::Info, format!("source: {label}")));
    }

    fn open_remote(&self, id: String) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        let source = self.explore_source.clone();
        self.send(Msg::Busy(true));
        tokio::spawn(async move {
            match explore::series(&state, &source, &id, false).await {
                Ok(result) => {
                    let _ = tx.send(Event::Message(Msg::Remote(result)));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
            let _ = tx.send(Event::Message(Msg::Busy(false)));
        });
    }

    fn import(&self, series_name: String, download: bool, target_series_id: Option<i64>) {
        let (Some(remote), Some(card)) = (
            self.remote.as_ref(),
            self.explore
                .as_ref()
                .and_then(|page| page.cards.get(self.explore_sel)),
        ) else {
            self.send(Msg::Toast(
                Level::Warn,
                "Open a series from Explore before importing it.".to_string(),
            ));
            return;
        };
        let urls: Vec<String> = if self.marked_remote.is_empty() {
            remote.episodes.iter().map(|ep| ep.url.clone()).collect()
        } else {
            remote
                .episodes
                .iter()
                .filter(|ep| self.marked_remote.contains(&ep.url))
                .map(|ep| ep.url.clone())
                .collect()
        };
        let request = explore::ImportRequest {
            source: self.explore_source.clone(),
            id: card.id.clone(),
            episode_urls: urls,
            download,
            target_series_id,
            series_name: Some(series_name),
        };
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        self.send(Msg::Busy(true));
        tokio::spawn(async move {
            match explore::import_series(&state, request, None).await {
                Ok(result) => {
                    let _ = tx.send(Event::Message(Msg::Imported(result)));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
            let _ = tx.send(Event::Message(Msg::Busy(false)));
        });
    }

    pub fn on_tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        // A queue event already pushes individual rows; the periodic load is
        // only needed after a catalog mutation.
        if self.dirty {
            self.dirty = false;
            self.load_library();
            self.load_stats();
            if let Some(id) = self.series_id {
                self.load_episodes(id);
            }
        }
    }

    pub fn expire_toast(&mut self) {
        if let Some((level, _, at)) = &self.toast {
            // Errors stay until the user dismisses them; anything else fades.
            let budget = match level {
                Level::Error => return,
                Level::Warn => std::time::Duration::from_secs(8),
                Level::Info | Level::Success => std::time::Duration::from_secs(5),
            };
            if at.elapsed() > budget {
                self.toast = None;
            }
        }
    }

    pub fn on_message(&mut self, message: Msg) {
        match message {
            Msg::Library(rows) => {
                self.library = rows;
                self.rebuild_views();
            }
            Msg::Episodes(id, rows) => {
                if self.series_id == Some(id) {
                    self.episodes = rows;
                    self.rebuild_views();
                }
            }
            Msg::Stats(stats) => self.stats = Some(stats),
            Msg::Explore(page) => {
                self.explore = Some(page);
                self.explore_sel = 0;
                self.remote = None;
            }
            Msg::Filters(filters) => self.filter_catalog = Some(filters),
            Msg::Remote(series) => {
                self.remote = Some(series);
                self.remote_sel = 0;
                self.marked_remote.clear();
                self.screen = Screen::Explore;
            }
            Msg::SeriesCreated(id) => {
                self.series_id = Some(id);
                self.screen = Screen::Series;
                self.dirty = true;
                self.send(Msg::Toast(Level::Success, format!("created series {id}")));
            }
            Msg::Imported(result) => {
                let text = format!(
                    "added {} to library ({} new, {} updated){}",
                    result.series_name,
                    result.added,
                    result.updated,
                    if result.queued.is_empty() {
                        String::new()
                    } else {
                        format!(", queued {}", result.queued.len())
                    }
                );
                self.send(Msg::Toast(Level::Success, text));
                for warning in result.warnings {
                    self.send(Msg::Toast(Level::Warn, warning));
                }
                self.dirty = true;
                self.screen = Screen::Library;
            }
            Msg::Queue(rows) => {
                self.queue = rows.into_iter().map(|row| (row.episode_id, row)).collect();
            }
            Msg::QueueOne(snapshot) => {
                self.queue.insert(snapshot.episode_id, snapshot);
            }
            Msg::Removed(id) => {
                self.queue.remove(&id);
            }
            Msg::Console(line) => {
                if self.console.len() >= 400 {
                    self.console.pop_front();
                }
                self.console.push_back(line);
            }
            Msg::LibraryDirty => self.dirty = true,
            Msg::Settings(config) => self.apply_config(config),
            Msg::Toast(level, text) => {
                self.toast = Some((level, text, Instant::now()));
            }
            Msg::Busy(busy) => self.busy = busy,
            Msg::Error(text) => {
                self.busy = false;
                self.toast = Some((Level::Error, text, Instant::now()));
            }
        }
    }

    fn apply_config(&mut self, config: Config) {
        let mut settings: Vec<(String, String)> = config.settings.into_iter().collect();
        settings.sort_by(|a, b| a.0.cmp(&b.0));
        self.settings_sel = self.settings_sel.min(settings.len().saturating_sub(1));
        self.settings = settings;
    }

    fn save_setting(&self, key: String, value: String) {
        match self.state.update_setting(&key, &value) {
            Ok(config) => {
                self.send(Msg::Settings(config));
                self.send(Msg::Toast(Level::Success, format!("{key} = {value}")));
            }
            Err(error) => self.error(&error),
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        if self.running
            && key.code == KeyCode::Char('c')
            && key.modifiers.contains(KeyModifiers::CONTROL)
        {
            self.quit();
            return;
        }

        if let Some(prompt) = self.prompt.as_mut() {
            match key.code {
                KeyCode::Esc => self.prompt = None,
                KeyCode::Enter => {
                    if let Some(prompt) = self.prompt.take() {
                        self.submit_prompt(prompt);
                    }
                }
                KeyCode::Backspace => {
                    prompt.value.pop();
                }
                KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    prompt.value.clear();
                }
                KeyCode::Char(ch) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    prompt.value.push(ch);
                }
                _ => {}
            }
            return;
        }

        if let Some(confirm) = self.confirm.take() {
            if matches!(key.code, KeyCode::Char('y') | KeyCode::Enter) {
                self.run_pending(confirm.action);
            } else if !matches!(key.code, KeyCode::Esc | KeyCode::Char('n')) {
                self.confirm = Some(confirm);
            }
            return;
        }

        if self.chooser.is_some() {
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => self.chooser = None,
                KeyCode::Enter => self.chooser_confirm(),
                KeyCode::Up | KeyCode::Char('k') => self.chooser_move(-1),
                KeyCode::Down | KeyCode::Char('j') => self.chooser_move(1),
                KeyCode::PageUp => self.chooser_move(-10),
                KeyCode::PageDown => self.chooser_move(10),
                KeyCode::Home => self.chooser_select(0),
                KeyCode::End => self.chooser_select(usize::MAX),
                _ => {}
            }
            return;
        }

        if self.help {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('?') | KeyCode::Enter) {
                self.help = false;
            }
            return;
        }

        // The console is a read-only log with its own scroll model, so it never
        // goes through list selection.
        if self.screen == Screen::Console {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    self.scroll_console(1);
                    return;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.scroll_console(-1);
                    return;
                }
                KeyCode::PageUp => {
                    self.scroll_console(10);
                    return;
                }
                KeyCode::PageDown => {
                    self.scroll_console(-10);
                    return;
                }
                KeyCode::Home => {
                    self.console_scroll = self.console.len().saturating_sub(1);
                    return;
                }
                KeyCode::End | KeyCode::Char('G') => {
                    self.console_scroll = 0;
                    return;
                }
                _ => {}
            }
        }

        match key.code {
            KeyCode::Char('q') => self.quit_or_back(),
            KeyCode::Char('?') => self.help = true,
            KeyCode::Tab => {
                let index = (self.screen as usize + 1) % Screen::ALL.len();
                self.go_to(Screen::ALL[index]);
            }
            KeyCode::BackTab => {
                let len = Screen::ALL.len();
                let index = (self.screen as usize + len - 1) % len;
                self.go_to(Screen::ALL[index]);
            }
            // Numbered jumps survive as silent accelerators for keyboards and
            // Termux; the rail is the discoverable path.
            KeyCode::Char(digit @ '1'..='6') => {
                let index = digit as usize - '1' as usize;
                if let Some(screen) = Screen::ALL.get(index) {
                    self.go_to(*screen);
                }
            }
            KeyCode::Char('r') => self.refresh_screen(),
            KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.move_selection(10);
            }
            KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.move_selection(-10);
            }
            KeyCode::Up => self.move_selection(-1),
            KeyCode::Down => self.move_selection(1),
            KeyCode::PageUp => self.move_selection(-10),
            KeyCode::PageDown => self.move_selection(10),
            KeyCode::Home => self.select_first(),
            KeyCode::End => self.select_last(),
            KeyCode::Enter => self.activate(),
            KeyCode::Char(' ') => self.toggle_mark(),
            KeyCode::Esc => self.escape(),
            _ => self.on_screen_key(key),
        }
    }

    /// `q`: back out of a nested view, quit only at the root.
    fn quit_or_back(&mut self) {
        match self.screen {
            Screen::Series => self.screen = Screen::Library,
            Screen::Explore if self.remote.is_some() => self.remote = None,
            Screen::Console if self.show_console => {
                self.show_console = false;
                self.screen = Screen::Downloads;
            }
            _ => self.quit(),
        }
    }

    /// `Esc`: dismiss feedback, clear a filter, or go back — never quits.
    fn escape(&mut self) {
        if self
            .toast
            .as_ref()
            .is_some_and(|(level, _, _)| matches!(level, Level::Error | Level::Warn))
        {
            self.toast = None;
            return;
        }
        match self.screen {
            Screen::Library if !self.library_filter.is_empty() => {
                self.library_filter.clear();
                self.rebuild_views();
                self.library_sel = 0;
            }
            Screen::Series if !self.episode_filter.is_empty() => {
                self.episode_filter.clear();
                self.rebuild_views();
                self.episode_sel = 0;
            }
            Screen::Series => self.screen = Screen::Library,
            Screen::Explore if self.remote.is_some() => self.remote = None,
            Screen::Console => {
                self.show_console = false;
                self.screen = Screen::Downloads;
            }
            _ => {}
        }
    }

    fn scroll_console(&mut self, delta: isize) {
        let max = self.console.len().saturating_sub(1);
        let next = (self.console_scroll as isize + delta).clamp(0, max as isize) as usize;
        self.console_scroll = next;
    }

    fn quit(&mut self) {
        let active = self.queue.values().any(|row| {
            matches!(
                row.state.as_str(),
                "queued" | "paused" | "resolving" | "downloading" | "retrying"
            )
        });
        if active {
            self.confirm = Some(Confirm {
                text: "Downloads are active. Exit and interrupt this CLI session?".to_string(),
                action: Pending::Quit,
            });
        } else {
            self.running = false;
        }
    }

    fn on_screen_enter(&mut self) {
        if self.screen == Screen::Explore {
            if self.explore.is_none() {
                self.search();
            }
            if self.filter_catalog.is_none() {
                self.load_explore_filters();
            }
        }
        if self.screen == Screen::Downloads && self.queue.is_empty() {
            self.load_queue();
        }
    }

    fn cycle_filter(&mut self, field: &str) {
        let Some(filters) = self.filter_catalog.as_ref() else {
            self.load_explore_filters();
            self.send(Msg::Toast(
                Level::Info,
                "Loading filter choices…".to_string(),
            ));
            return;
        };
        let (options, current) = match field {
            "genre" => (
                filters
                    .genres
                    .iter()
                    .map(|genre| FilterOption {
                        value: genre.slug.clone(),
                        label: genre.label.clone(),
                    })
                    .collect::<Vec<_>>(),
                self.explore_filters.genre.clone(),
            ),
            "status" => (
                filters.statuses.clone(),
                self.explore_filters.status.clone(),
            ),
            "type" => (filters.kinds.clone(), self.explore_filters.kind.clone()),
            "season" => (filters.seasons.clone(), self.explore_extras.season.clone()),
            "studio" => (filters.studios.clone(), self.explore_extras.studio.clone()),
            "sub" => (filters.subs.clone(), self.explore_extras.sub.clone()),
            _ => return,
        };
        if options.is_empty() {
            self.send(Msg::Toast(
                Level::Warn,
                format!("No {field} choices are available."),
            ));
            return;
        }
        let next = next_filter_option(&options, &current);
        let (value, label) = next
            .map(|option| (option.value, option.label))
            .unwrap_or_default();
        match field {
            "genre" => self.explore_filters.genre = value.clone(),
            "status" => self.explore_filters.status = value.clone(),
            "type" => self.explore_filters.kind = value.clone(),
            "season" => self.explore_extras.season = value.clone(),
            "studio" => self.explore_extras.studio = value.clone(),
            "sub" => self.explore_extras.sub = value.clone(),
            _ => return,
        }
        self.explore_page = 1;
        self.search();
        self.send(Msg::Toast(
            Level::Info,
            if value.is_empty() {
                format!("{field} filter cleared")
            } else {
                format!("{field}: {label} ({value})")
            },
        ));
    }

    fn refresh_screen(&mut self) {
        match self.screen {
            Screen::Library => self.refresh(),
            Screen::Series => {
                if let Some(id) = self.series_id {
                    self.load_episodes(id);
                }
            }
            Screen::Explore => self.search(),
            Screen::Downloads => self.load_queue(),
            Screen::Settings => self.load_settings(),
            Screen::Console => self.console.clear(),
        }
    }

    fn len(&self) -> usize {
        match self.screen {
            Screen::Library => self.library_view.len(),
            Screen::Series => self.episode_view.len(),
            Screen::Explore => self.remote.as_ref().map_or_else(
                || self.explore.as_ref().map_or(0, |page| page.cards.len()),
                |series| series.episodes.len(),
            ),
            Screen::Downloads => self.queue.len(),
            Screen::Settings => self.settings.len(),
            Screen::Console => self.console.len(),
        }
    }

    fn move_selection(&mut self, delta: isize) {
        let len = self.len();
        if len == 0 {
            return;
        }
        let current = self.selected();
        let next = (current as isize + delta).clamp(0, len as isize - 1) as usize;
        self.set_selected(next);
    }

    fn select_first(&mut self) {
        self.set_selected(0);
    }

    fn select_last(&mut self) {
        self.set_selected(self.len().saturating_sub(1));
    }

    fn selected(&self) -> usize {
        match self.screen {
            Screen::Library => self.library_sel,
            Screen::Series => self.episode_sel,
            Screen::Explore => {
                if self.remote.is_some() {
                    self.remote_sel
                } else {
                    self.explore_sel
                }
            }
            Screen::Downloads => self.queue_sel,
            Screen::Settings => self.settings_sel,
            Screen::Console => 0,
        }
    }

    fn set_selected(&mut self, value: usize) {
        match self.screen {
            Screen::Library => self.library_sel = value,
            Screen::Series => self.episode_sel = value,
            Screen::Explore => {
                if self.remote.is_some() {
                    self.remote_sel = value;
                } else {
                    self.explore_sel = value;
                }
            }
            Screen::Downloads => self.queue_sel = value,
            Screen::Settings => self.settings_sel = value,
            Screen::Console => {}
        }
    }

    fn activate(&mut self) {
        match self.screen {
            Screen::Library => {
                if let Some(series) = self.selected_series().cloned() {
                    self.series_id = Some(series.id);
                    self.episodes.clear();
                    self.episode_view.clear();
                    self.episode_filter.clear();
                    self.marked.clear();
                    self.screen = Screen::Series;
                    self.load_episodes(series.id);
                }
            }
            Screen::Series => self.download_marked(),
            Screen::Explore => {
                if self.remote.is_some() {
                    self.send(Msg::Toast(
                        Level::Info,
                        "Press a to add this series, or d to add and queue downloads.".to_string(),
                    ));
                } else if let Some(card) = self
                    .explore
                    .as_ref()
                    .and_then(|page| page.cards.get(self.explore_sel))
                {
                    self.open_remote(card.id.clone());
                }
            }
            Screen::Downloads => self.toggle_console(),
            Screen::Settings => {
                if let Some((key, value)) = self.settings.get(self.settings_sel).cloned() {
                    self.prompt = Some(InputPrompt {
                        label: format!("{key} ="),
                        value,
                        action: PromptAction::SetSetting(key),
                    });
                }
            }
            Screen::Console => {}
        }
    }

    fn toggle_mark(&mut self) {
        match self.screen {
            Screen::Series => {
                if let Some(episode) = self.selected_episode() {
                    let id = episode.id;
                    if !self.marked.remove(&id) {
                        self.marked.insert(id);
                    }
                }
            }
            Screen::Explore => {
                if self.remote.is_some() {
                    if let Some(episode) = self
                        .remote
                        .as_ref()
                        .and_then(|s| s.episodes.get(self.remote_sel))
                    {
                        let url = episode.url.clone();
                        if !self.marked_remote.remove(&url) {
                            self.marked_remote.insert(url);
                        }
                    }
                } else {
                    self.send(Msg::Toast(
                        Level::Info,
                        "Open a series to mark individual episodes.".to_string(),
                    ));
                }
            }
            _ => {}
        }
    }

    fn on_screen_key(&mut self, key: KeyEvent) {
        let ch = match key.code {
            KeyCode::Char(ch) => ch,
            _ => return,
        };
        match self.screen {
            Screen::Library => match ch {
                '/' => {
                    self.prompt = Some(InputPrompt {
                        label: "filter library".to_string(),
                        value: self.library_filter.clone(),
                        action: PromptAction::FilterLibrary,
                    });
                }
                'a' => {
                    self.screen = Screen::Explore;
                    self.on_screen_enter();
                }
                'm' => {
                    self.prompt = Some(InputPrompt {
                        label: "new series name".to_string(),
                        value: String::new(),
                        action: PromptAction::NewLibrarySeries,
                    });
                }
                's' => self.sync_archives(),
                'd' => {
                    if let Some(series) = self.selected_series() {
                        self.confirm = Some(Confirm {
                            text: format!("Delete {} and all its episodes?", series.name),
                            action: Pending::DeleteSeries(series.id),
                        });
                    }
                }
                'u' => self.check_updates(),
                _ => {}
            },
            Screen::Series => match ch {
                '/' => {
                    self.prompt = Some(InputPrompt {
                        label: "filter episodes".to_string(),
                        value: self.episode_filter.clone(),
                        action: PromptAction::FilterSeries,
                    });
                }
                'd' => self.download_marked(),
                'a' => {
                    self.marked = self
                        .episode_view
                        .iter()
                        .filter_map(|index| self.episodes.get(*index))
                        .map(|episode| episode.id)
                        .collect();
                    self.send(Msg::Toast(
                        Level::Info,
                        format!("marked {} episodes", self.marked.len()),
                    ));
                }
                'n' => self.marked.clear(),
                'i' => {
                    if let Some(series_id) = self.series_id {
                        self.prompt = Some(InputPrompt {
                            label: "episode page URL".to_string(),
                            value: String::new(),
                            action: PromptAction::AddEpisode(series_id),
                        });
                    }
                }
                'r' => self.download_marked(),
                'p' => self.resolve_selected(),
                _ => {}
            },
            Screen::Explore => match ch {
                'S' => self.cycle_explore_source(),
                '/' => {
                    self.prompt = Some(InputPrompt {
                        label: "search".to_string(),
                        value: self.explore_query.clone(),
                        action: PromptAction::Search,
                    });
                }
                'f' => {
                    self.prompt = Some(InputPrompt {
                        label: "filter field=value (genre/status/type/season/studio/sub)"
                            .to_string(),
                        value: String::new(),
                        action: PromptAction::SetExploreFilter,
                    });
                }
                'g' => self.cycle_filter("genre"),
                's' => self.cycle_filter("status"),
                't' => self.cycle_filter("type"),
                'y' => self.cycle_filter("season"),
                'u' => self.cycle_filter("studio"),
                'v' => self.cycle_filter("sub"),
                'n' => {
                    self.explore_page += 1;
                    self.search();
                }
                'p' => {
                    self.explore_page = self.explore_page.saturating_sub(1).max(1);
                    self.search();
                }
                'o' => {
                    self.order_index = (self.order_index + 1) % ORDERS.len();
                    self.explore_page = 1;
                    self.search();
                    self.send(Msg::Toast(
                        Level::Info,
                        format!("order: {}", ORDERS[self.order_index].1),
                    ));
                }
                'a' => {
                    if self.remote.is_some() {
                        self.prompt = Some(InputPrompt {
                            label: "series name (empty = remote title)".to_string(),
                            value: String::new(),
                            action: PromptAction::NewSeries { download: false },
                        });
                    } else {
                        self.send(Msg::Toast(
                            Level::Warn,
                            "Open a series first, then press a to add it.".to_string(),
                        ));
                    }
                }
                'd' => {
                    if self.remote.is_some() {
                        self.prompt = Some(InputPrompt {
                            label: "series name (empty = remote title)".to_string(),
                            value: String::new(),
                            action: PromptAction::NewSeries { download: true },
                        });
                    }
                }
                'e' | 'E' => {
                    if self.remote.is_some() {
                        self.open_append_chooser(ch == 'E');
                    }
                }
                'b' => self.remote = None,
                _ => {}
            },
            Screen::Downloads => match ch {
                'l' => self.toggle_console(),
                ' ' => {
                    let paused = !self.state.downloads().is_paused();
                    self.state.downloads().pause_all(paused);
                    self.send(Msg::Toast(
                        Level::Info,
                        if paused {
                            "queue paused"
                        } else {
                            "queue resumed"
                        }
                        .to_string(),
                    ));
                }
                'c' => {
                    if let Some(id) = self.queue_key() {
                        self.confirm = Some(Confirm {
                            text: format!("Cancel the download for episode {id}?"),
                            action: Pending::CancelEpisode(id),
                        });
                    }
                }
                'x' => {
                    if let Some(id) = self.queue_key() {
                        self.confirm = Some(Confirm {
                            text: format!("Remove episode {id} from the queue?"),
                            action: Pending::RemoveQueue(id),
                        });
                    }
                }
                'C' => {
                    self.confirm = Some(Confirm {
                        text: "Clear all finished downloads from the queue?".to_string(),
                        action: Pending::ClearQueue,
                    });
                }
                'u' => {
                    self.confirm = Some(Confirm {
                        text: "Unqueue every download and reset statuses?".to_string(),
                        action: Pending::UnqueueAll,
                    });
                }
                'X' => {
                    self.confirm = Some(Confirm {
                        text: "Cancel every running download and clear the queue?".to_string(),
                        action: Pending::CancelAll,
                    });
                }
                '+' | '=' => self.change_concurrency(1),
                '-' => self.change_concurrency(-1),
                '[' => self.reorder(-1),
                ']' => self.reorder(1),
                'p' => {
                    if let Some(id) = self.queue_key() {
                        self.state.downloads().pause_job(id);
                        self.load_queue();
                    }
                }
                'r' => {
                    if let Some(id) = self.queue_key() {
                        self.state.downloads().resume_job(id);
                        self.load_queue();
                    }
                }
                'y' => self.update_ytdlp(),
                _ => {}
            },
            Screen::Settings | Screen::Console => {}
        }
    }

    fn submit_prompt(&mut self, prompt: InputPrompt) {
        match prompt.action {
            PromptAction::Search => {
                self.explore_query = prompt.value;
                self.explore_page = 1;
                self.screen = Screen::Explore;
                self.search();
            }
            PromptAction::FilterLibrary => {
                self.library_filter = prompt.value;
                self.library_sel = 0;
                self.rebuild_views();
                self.send(Msg::Toast(
                    Level::Info,
                    if self.library_filter.trim().is_empty() {
                        "library filter cleared".to_string()
                    } else {
                        format!(
                            "filter: {} ({} of {} series)",
                            self.library_filter,
                            self.library_view.len(),
                            self.library.len()
                        )
                    },
                ));
            }
            PromptAction::FilterSeries => {
                self.episode_filter = prompt.value;
                self.episode_sel = 0;
                self.rebuild_views();
                self.send(Msg::Toast(
                    Level::Info,
                    if self.episode_filter.trim().is_empty() {
                        "episode filter cleared".to_string()
                    } else {
                        format!(
                            "filter: {} ({} of {} episodes)",
                            self.episode_filter,
                            self.episode_view.len(),
                            self.episodes.len()
                        )
                    },
                ));
            }
            PromptAction::SetExploreFilter => {
                let Some((field, value)) = prompt.value.split_once('=') else {
                    self.send(Msg::Toast(
                        Level::Warn,
                        "Filter syntax: genre=slug, status=ongoing, or kind=tv".to_string(),
                    ));
                    return;
                };
                let field = field.trim().to_ascii_lowercase();
                let value = value.trim().to_string();
                match field.as_str() {
                    "genre" => self.explore_filters.genre = value,
                    "status" => self.explore_filters.status = value,
                    "kind" | "type" => self.explore_filters.kind = value,
                    "season" => self.explore_extras.season = value,
                    "studio" => self.explore_extras.studio = value,
                    "sub" => self.explore_extras.sub = value,
                    _ => {
                        self.send(Msg::Toast(
                            Level::Warn,
                            "Filters: genre, status, type, season, studio, sub (empty clears)"
                                .to_string(),
                        ));
                        return;
                    }
                }
                self.explore_page = 1;
                self.search();
            }
            PromptAction::SetSetting(key) => self.save_setting(key, prompt.value),
            PromptAction::NewSeries { download } => self.import(prompt.value, download, None),
            PromptAction::NewLibrarySeries => self.create_library_series(prompt.value),
            PromptAction::AddEpisode(series_id) => self.add_episode(series_id, prompt.value),
        }
    }

    /// Open the right-hand chooser for "append these episodes to a library
    /// series". Replaces the old free-text id prompt, which listed ids inline
    /// and could be mistyped.
    fn open_append_chooser(&mut self, download: bool) {
        let Some(remote) = self.remote.as_ref() else {
            return;
        };
        if self.library.is_empty() {
            self.send(Msg::Toast(
                Level::Warn,
                "No library series yet — add this one with a first.".to_string(),
            ));
            return;
        }
        let note = if self.marked_remote.is_empty() {
            format!("all {} episodes", remote.episodes.len())
        } else {
            format!(
                "{} marked of {} episodes",
                self.marked_remote.len(),
                remote.episodes.len()
            )
        };
        let items: Vec<ChooserItem> = self
            .library
            .iter()
            .map(|row| ChooserItem {
                id: row.id,
                name: row.name.clone(),
                episodes: row.total_episodes,
                queued: row.queued_episodes,
            })
            .collect();
        self.chooser = Some(Chooser {
            title: if download {
                "Append and download".to_string()
            } else {
                "Append to series".to_string()
            },
            note,
            items,
            sel: 0,
            action: ChooserAction::Append { download },
        });
    }

    fn chooser_move(&mut self, delta: isize) {
        if let Some(chooser) = self.chooser.as_mut() {
            chooser.move_by(delta);
        }
    }

    fn chooser_select(&mut self, index: usize) {
        if let Some(chooser) = self.chooser.as_mut()
            && !chooser.items.is_empty()
        {
            chooser.sel = index.min(chooser.items.len() - 1);
        }
    }

    fn chooser_confirm(&mut self) {
        let Some(chooser) = self.chooser.take() else {
            return;
        };
        let Some(item) = chooser.items.get(chooser.sel) else {
            self.send(Msg::Toast(Level::Warn, "No series selected.".to_string()));
            return;
        };
        match chooser.action {
            ChooserAction::Append { download } => {
                self.send(Msg::Toast(
                    Level::Info,
                    format!("appending to {} (#{})", item.name, item.id),
                ));
                self.import(String::new(), download, Some(item.id));
            }
        }
    }

    /// Pointer input. Geometry comes from the last painted frame, so clicks
    /// and rows cannot drift apart.
    pub fn on_mouse(&mut self, mouse: MouseEvent, size: Rect) {
        let geometry = self.geometry.borrow().clone();
        let (column, row) = (mouse.column, mouse.row);

        if column >= size.width || row >= size.height {
            return;
        }

        match mouse.kind {
            MouseEventKind::ScrollUp => {
                self.scroll_focused(-3);
                return;
            }
            MouseEventKind::ScrollDown => {
                self.scroll_focused(3);
                return;
            }
            MouseEventKind::Down(MouseButton::Right) => {
                self.mouse_back();
                return;
            }
            MouseEventKind::Down(MouseButton::Left) => {}
            _ => return,
        }

        if self.help {
            self.help = false;
            return;
        }

        if self.confirm.is_some() {
            for (confirm, rect) in &geometry.confirm {
                if crate::layout::contains(*rect, column, row) {
                    if *confirm {
                        if let Some(confirm) = self.confirm.take() {
                            self.run_pending(confirm.action);
                        }
                    } else {
                        self.confirm = None;
                    }
                    return;
                }
            }
            return;
        }

        // Text entry stays keyboard-only; a stray click must not submit it.
        if self.prompt.is_some() {
            return;
        }

        if let Some(chooser) = geometry.chooser {
            if let Some(index) = chooser.index_at(column, row) {
                if self.chooser.as_ref().is_some_and(|open| open.sel == index) {
                    self.chooser_confirm();
                } else {
                    self.chooser_select(index);
                }
                return;
            }
            self.chooser = None;
            return;
        }

        for (screen, rect) in &geometry.nav {
            if crate::layout::contains(*rect, column, row) {
                self.go_to(*screen);
                return;
            }
        }

        if let Some(rows) = geometry.rows
            && let Some(index) = rows.index_at(column, row)
        {
            if self.selected() == index {
                self.activate();
            } else {
                self.set_selected(index);
            }
        }
    }

    /// Rail / tab-strip click, and the numbered accelerators.
    fn go_to(&mut self, screen: Screen) {
        self.screen = screen;
        self.on_screen_enter();
    }

    /// Wheel: scroll the console when it owns the screen, otherwise move the
    /// focused list by three rows.
    fn scroll_focused(&mut self, delta: isize) {
        if let Some(chooser) = self.chooser.as_mut() {
            chooser.move_by(delta);
            return;
        }
        if self.screen == Screen::Console {
            self.scroll_console(delta);
            return;
        }
        self.move_selection(delta);
    }

    /// Right click mirrors Esc: dismiss the chooser, then feedback, then back
    /// out one level.
    fn mouse_back(&mut self) {
        if self.chooser.take().is_some() {
            return;
        }
        self.escape();
    }

    fn create_library_series(&self, name: String) {
        if name.trim().is_empty() {
            self.send(Msg::Toast(
                Level::Warn,
                "Series name cannot be empty.".to_string(),
            ));
            return;
        }
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match queries::create_series(state.db().pool(), name.trim(), None, "").await {
                Ok(series) => {
                    state.add_download_root(std::path::PathBuf::from(series.save_dir));
                    let _ = tx.send(Event::Message(Msg::SeriesCreated(series.id)));
                    let _ = tx.send(Event::Message(Msg::LibraryDirty));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
        });
    }

    fn add_episode(&self, series_id: i64, url: String) {
        if url.trim().is_empty() {
            self.send(Msg::Toast(
                Level::Warn,
                "Episode page URL cannot be empty.".to_string(),
            ));
            return;
        }
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match queries::add_episode(state.db().pool(), series_id, &url, "", None).await {
                Ok(Some(episode)) => {
                    let _ = tx.send(Event::Message(Msg::Toast(
                        Level::Success,
                        format!("added {}", episode.url),
                    )));
                    let _ = tx.send(Event::Message(Msg::LibraryDirty));
                }
                Ok(None) => {
                    let _ = tx.send(Event::Message(Msg::Error(
                        "That URL could not be added as an episode.".to_string(),
                    )));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
        });
    }

    fn run_pending(&mut self, action: Pending) {
        match action {
            Pending::DeleteSeries(id) => {
                let state = Arc::clone(&self.state);
                let tx = self.tx.clone();
                tokio::spawn(async move {
                    match queries::delete_series(state.db().pool(), id).await {
                        Ok(true) => {
                            let _ = tx.send(Event::Message(Msg::LibraryDirty));
                            let _ = tx.send(Event::Message(Msg::Toast(
                                Level::Success,
                                format!("deleted series {id}"),
                            )));
                        }
                        Ok(false) => {
                            let _ = tx.send(Event::Message(Msg::Toast(
                                Level::Warn,
                                "that series no longer exists".to_string(),
                            )));
                        }
                        Err(error) => {
                            let _ =
                                tx.send(Event::Message(Msg::Error(error.message().to_string())));
                        }
                    }
                });
            }
            Pending::CancelEpisode(id) => {
                self.state.downloads().cancel(id);
                self.load_queue();
            }
            Pending::RemoveQueue(id) => {
                self.state.downloads().remove(id);
                self.load_queue();
            }
            Pending::ClearQueue => {
                self.state.downloads().clear_finished();
                self.load_queue();
            }
            Pending::UnqueueAll => {
                let state = Arc::clone(&self.state);
                tokio::spawn(async move {
                    let removed = state.downloads().unqueue_all();
                    if !removed.is_empty()
                        && let Err(error) = queries::reset_queued_episodes_to_not_started(
                            state.db().pool(),
                            &removed,
                        )
                        .await
                    {
                        log::warn!("could not reset queued episodes: {error}");
                    }
                });
                self.dirty = true;
            }
            Pending::CancelAll => {
                let state = Arc::clone(&self.state);
                tokio::spawn(async move {
                    state.downloads().cancel_all();
                    let removed = state.downloads().unqueue_all();
                    if !removed.is_empty()
                        && let Err(error) = queries::reset_queued_episodes_to_not_started(
                            state.db().pool(),
                            &removed,
                        )
                        .await
                    {
                        log::warn!("could not reset queued episodes: {error}");
                    }
                });
                self.load_queue();
                self.dirty = true;
            }
            Pending::Quit => self.running = false,
        }
    }

    fn sync_archives(&self) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        self.send(Msg::Busy(true));
        tokio::spawn(async move {
            match queries::sync_all_archives(state.db().pool()).await {
                Ok(count) => {
                    let _ = tx.send(Event::Message(Msg::Toast(
                        Level::Success,
                        format!("archive sync updated {count} episode(s)"),
                    )));
                    let _ = tx.send(Event::Message(Msg::LibraryDirty));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
            let _ = tx.send(Event::Message(Msg::Busy(false)));
        });
    }

    fn check_updates(&self) {
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            match tsuki_core::updates::check_series_updates(&state).await {
                Ok(results) => {
                    let series_checked = results.len();
                    let new_episodes: i64 = results.iter().map(|row| row.new_episodes).sum();
                    let _ = tx.send(Event::Message(Msg::Toast(
                        Level::Info,
                        format!(
                            "update check: {series_checked} series, {new_episodes} new episode(s)"
                        ),
                    )));
                    let _ = tx.send(Event::Message(Msg::LibraryDirty));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
        });
    }

    fn download_marked(&self) {
        let ids: Vec<i64> = if self.marked.is_empty() {
            self.selected_episode()
                .map(|episode| vec![episode.id])
                .unwrap_or_default()
        } else {
            self.episodes
                .iter()
                .filter(|episode| self.marked.contains(&episode.id))
                .map(|episode| episode.id)
                .collect()
        };
        if ids.is_empty() {
            self.send(Msg::Toast(
                Level::Warn,
                "No episodes to download here.".to_string(),
            ));
            return;
        }
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let mut queued = 0usize;
            for id in ids {
                match tsuki_core::actions::enqueue_episode(&state, id).await {
                    Ok(_) => queued += 1,
                    Err(error) => {
                        let _ = tx.send(Event::Message(Msg::Toast(
                            Level::Warn,
                            format!("episode {id}: {}", error.message()),
                        )));
                    }
                }
            }
            let _ = tx.send(Event::Message(Msg::Toast(
                Level::Success,
                format!("queued {queued} episode(s)"),
            )));
            let _ = tx.send(Event::Message(Msg::LibraryDirty));
        });
    }

    fn resolve_selected(&self) {
        let Some(episode) = self.selected_episode() else {
            return;
        };
        let url = episode.url.clone();
        let tx = self.tx.clone();
        self.send(Msg::Busy(true));
        tokio::spawn(async move {
            match tsuki_core::sources::resolve_for_download(&url).await {
                Ok(Some(media)) => {
                    let _ = tx.send(Event::Message(Msg::Toast(
                        Level::Success,
                        format!("resolved: {}", format::truncate(&media.url, 90)),
                    )));
                    let _ = tx.send(Event::Message(Msg::Console(ConsoleLine {
                        episode_id: -1,
                        line: format!("resolved {url} -> {}", media.url),
                    })));
                }
                Ok(None) => {
                    let _ = tx.send(Event::Message(Msg::Toast(
                        Level::Warn,
                        "no direct media was found for this episode".to_string(),
                    )));
                }
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
            let _ = tx.send(Event::Message(Msg::Busy(false)));
        });
    }

    fn toggle_console(&mut self) {
        self.show_console = !self.show_console;
        self.screen = if self.show_console {
            Screen::Console
        } else {
            Screen::Downloads
        };
    }

    fn queue_key(&self) -> Option<i64> {
        let ids: Vec<i64> = self.queue.keys().copied().collect();
        ids.get(self.queue_sel).copied()
    }

    /// The queue row under the cursor, for the inspector.
    pub fn selected_queue_row(&self) -> Option<&DownloadSnapshot> {
        self.queue_key().and_then(|id| self.queue.get(&id))
    }

    fn change_concurrency(&self, delta: isize) {
        let current = self
            .state
            .config()
            .ok()
            .and_then(|config| {
                config
                    .settings
                    .get("concurrent_downloads")
                    .and_then(|v| v.parse::<usize>().ok())
            })
            .unwrap_or(3);
        let next = (current as isize + delta).clamp(1, 16) as usize;
        self.save_setting("concurrent_downloads".to_string(), next.to_string());
        self.state.downloads().set_concurrency(next);
    }

    fn reorder(&self, direction: isize) {
        if let Some(id) = self.queue_key() {
            self.state.downloads().reorder(id, direction as i8);
            self.load_queue();
        }
    }

    fn update_ytdlp(&self) {
        if self.state.downloads().busy() {
            self.send(Msg::Toast(
                Level::Warn,
                "Wait for the current downloads to finish before updating yt-dlp.".to_string(),
            ));
            return;
        }
        let state = Arc::clone(&self.state);
        let tx = self.tx.clone();
        self.send(Msg::Busy(true));
        tokio::spawn(async move {
            match tsuki_core::downloader::updater::update_ytdlp(state.data_dir()).await {
                Ok(version) => match state.update_setting("ytdlp_version", &version) {
                    Ok(_) => {
                        let _ = tx.send(Event::Message(Msg::Toast(
                            Level::Success,
                            format!("yt-dlp updated to {version}"),
                        )));
                    }
                    Err(error) => {
                        let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                    }
                },
                Err(error) => {
                    let _ = tx.send(Event::Message(Msg::Error(error.message().to_string())));
                }
            }
            let _ = tx.send(Event::Message(Msg::Busy(false)));
        });
    }
}

fn next_filter_option(options: &[FilterOption], current: &str) -> Option<FilterOption> {
    let next_index = match options.iter().position(|option| option.value == current) {
        Some(index) if index + 1 < options.len() => index + 1,
        Some(_) => return None,
        None => 0,
    };
    options.get(next_index).cloned()
}

/// Explore sort options, in the order `o` cycles through them.
pub const ORDERS: [(&str, &str); 6] = [
    ("", "default"),
    ("latest", "latest"),
    ("update", "recently updated"),
    ("popular", "popular"),
    ("title", "title"),
    ("titlereverse", "title reverse"),
];
/// Sources Explore offers, in cycle order. Mirrors
/// `tsuki_core::explore::SOURCE_KEYS`; the CLI cannot depend on the Tauri app,
/// so the list is repeated here with the display labels.
pub const EXPLORE_SOURCES: [(&str, &str); 3] = [
    ("donghuastream", "DonghuaStream"),
    ("animecube_live", "AnimeCube"),
    ("animekhor", "AnimeKhor"),
];

#[cfg(test)]
mod tests {
    use super::next_filter_option;
    use tsuki_core::sources::browse::FilterOption;

    #[test]
    fn filter_cycle_starts_advances_and_clears_after_last() {
        let options = vec![
            FilterOption {
                value: "action".to_string(),
                label: "Action".to_string(),
            },
            FilterOption {
                value: "comedy".to_string(),
                label: "Comedy".to_string(),
            },
        ];
        assert_eq!(
            next_filter_option(&options, "").map(|item| item.value),
            Some("action".to_string())
        );
        assert_eq!(
            next_filter_option(&options, "action").map(|item| item.value),
            Some("comedy".to_string())
        );
        assert!(next_filter_option(&options, "comedy").is_none());
        assert_eq!(
            next_filter_option(&options, "unknown").map(|item| item.value),
            Some("action".to_string())
        );
    }
}

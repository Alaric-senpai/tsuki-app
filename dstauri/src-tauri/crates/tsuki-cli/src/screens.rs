//! Screen rendering for `tsuki-cli`.
//!
//! One shell for every screen: brand and rule, a navigation rail (a tab strip
//! when the terminal is narrow), the working pane, a contextual inspector, a
//! status line, and width-aware key hints. Screens fill the working pane and
//! never draw their own chrome.
//!
//! Every frame records its clickable regions into [`Geometry`]; pointer input
//! reads that record, so pixels and hit-testing cannot drift apart.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Cell, Clear, List, ListItem, Paragraph, Row, Table, Wrap};

use tsuki_core::db::models::{Episode, SeriesSummary};
use tsuki_core::sources::browse::{SourceCard, SourceEpisode, SourceSeries};

use crate::app::{App, Screen};
use crate::events::Level;
use crate::format;
use crate::layout::{self, Geometry, Shell};
use crate::theme::{self, Theme};
use crate::widgets;

pub fn render(app: &App, frame: &mut Frame<'_>) {
    let area = frame.area();
    if area.width < layout::MIN_WIDTH || area.height < layout::MIN_HEIGHT {
        app.geometry.replace(Geometry::default());
        render_too_small(area, frame);
        return;
    }

    let shell = layout::shell(area);
    let mut geometry = Geometry {
        nav: shell.nav_items.clone(),
        ..Geometry::default()
    };

    render_brand(app, frame, shell.brand);
    render_rule(frame, shell.rule);
    render_nav(app, frame, &shell);

    match app.screen {
        Screen::Library => render_library(app, frame, shell.body, &mut geometry),
        Screen::Series => render_series(app, frame, shell.body, &mut geometry),
        Screen::Explore => render_explore(app, frame, shell.body, &mut geometry),
        Screen::Downloads => render_downloads(app, frame, shell.body, &mut geometry),
        Screen::Settings => render_settings(app, frame, shell.body, &mut geometry),
        Screen::Console => render_console(app, frame, shell.body),
    }

    if let Some(rect) = shell.inspector {
        render_inspector(app, frame, rect, &mut geometry);
    } else if app.chooser.is_some() {
        let height = app
            .chooser
            .as_ref()
            .map_or(16, |chooser| (chooser.items.len() as u16 + 6).min(24));
        let rect = centered(area, 48, height);
        frame.render_widget(Clear, rect);
        render_chooser(app, frame, rect, &mut geometry);
    }

    render_status(app, frame, shell.status);
    render_footer(app, frame, shell.footer);

    if app.help {
        let rect = centered(area, 94, 28);
        geometry.help = Some(rect);
        render_help(frame, rect);
    }
    if let Some(confirm) = &app.confirm {
        render_confirm(frame, centered(area, 64, 7), &confirm.text, &mut geometry);
    }
    if let Some(prompt) = &app.prompt {
        render_prompt(frame, centered(area, 64, 6), &prompt.label, &prompt.value);
    }

    app.geometry.replace(geometry);
}

fn render_too_small(area: Rect, frame: &mut Frame<'_>) {
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled("Terminal too small", Theme::warn())),
        Line::from(""),
        Line::from(format!(
            "Tsuki needs at least {} × {} cells.",
            layout::MIN_WIDTH,
            layout::MIN_HEIGHT
        )),
        Line::from(Span::styled("Resize the window — q quits.", Theme::muted())),
    ];
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        area,
    );
}

// ── Shell chrome ─────────────────────────────────────────────────────────────

fn render_brand(app: &App, frame: &mut Frame<'_>, area: Rect) {
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" Tsuki", Theme::title()),
            Span::styled(format!("  v{}", env!("CARGO_PKG_VERSION")), Theme::muted()),
        ])),
        area,
    );

    let mut right = String::new();
    if area.width >= 104
        && let Some(stats) = &app.stats
    {
        right = format!(
            "{} series · {} episodes · {} downloaded",
            format::count(stats.series_count),
            format::count(stats.episode_count),
            format::count(stats.downloaded_count),
        );
    }
    let pill = queue_pill(app);
    if !pill.is_empty() {
        if !right.is_empty() {
            right.push_str("   ");
        }
        right.push_str(&pill);
    }
    if !right.is_empty() {
        frame.render_widget(
            Paragraph::new(
                Line::from(Span::styled(format!("{right} "), Theme::muted()))
                    .alignment(Alignment::Right),
            ),
            area,
        );
    }
}

fn render_rule(frame: &mut Frame<'_>, area: Rect) {
    let glyph = if theme::ascii() { "-" } else { "─" };
    let line = glyph.repeat(area.width as usize);
    frame.render_widget(Paragraph::new(Span::styled(line, Theme::border())), area);
}

fn render_nav(app: &App, frame: &mut Frame<'_>, shell: &Shell) {
    if shell.rail {
        frame.render_widget(
            Block::new()
                .borders(Borders::RIGHT)
                .border_type(widgets::border_type())
                .border_style(Theme::border()),
            shell.nav,
        );
        for (screen, rect) in &shell.nav_items {
            let active = *screen == app.screen;
            let width = rect.width.saturating_sub(1) as usize;
            let count = nav_count(app, *screen);
            let count_width = count.as_ref().map_or(0, |text| text.chars().count() + 1);
            let mut spans = vec![Span::styled(
                format::pad(
                    &format!(" {}", screen.label()),
                    width.saturating_sub(count_width),
                ),
                if active {
                    Theme::selected()
                } else {
                    Theme::text()
                },
            )];
            if let Some(count) = count {
                spans.push(Span::styled(
                    format!("{count} "),
                    if active {
                        Theme::selected()
                    } else {
                        Theme::muted()
                    },
                ));
            }
            frame.render_widget(Paragraph::new(Line::from(spans)), *rect);
        }
        return;
    }

    let mut spans: Vec<Span<'static>> = Vec::new();
    for (screen, rect) in &shell.nav_items {
        let active = *screen == app.screen;
        let width = rect.width as usize;
        let label = format::truncate(screen.label(), width.saturating_sub(1));
        spans.push(Span::styled(
            format::pad(&format!(" {label}"), width),
            if active {
                Theme::selected()
            } else {
                Theme::muted()
            },
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), shell.nav);
}

fn nav_count(app: &App, screen: Screen) -> Option<String> {
    match screen {
        Screen::Library if !app.library.is_empty() => Some(format::count(app.library.len() as i64)),
        Screen::Series if app.series_id.is_some() => Some(format::count(app.episodes.len() as i64)),
        Screen::Downloads if !app.queue.is_empty() => Some(format::count(app.queue.len() as i64)),
        _ => None,
    }
}

/// Live queue telemetry shown in the brand row, so it is visible everywhere.
fn queue_pill(app: &App) -> String {
    let active = app
        .queue
        .values()
        .filter(|row| matches!(row.state.as_str(), "downloading" | "resolving" | "retrying"))
        .count();
    let speed: f64 = app.queue.values().map(|row| row.speed_bps).sum();
    match (active, speed > 0.5) {
        (0, _) => String::new(),
        (count, true) => format!("{count} active · {}", format::speed(speed)),
        (count, false) => format!("{count} active"),
    }
}

fn render_status(app: &App, frame: &mut Frame<'_>, area: Rect) {
    if let Some((level, message, _)) = &app.toast {
        let mut line = widgets::message(*level, message);
        if matches!(level, Level::Error | Level::Warn) {
            line.spans
                .push(Span::styled("  ·  Esc dismiss", Theme::muted()));
        }
        frame.render_widget(Paragraph::new(line), area);
        return;
    }
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(idle_status(app), Theme::muted()))),
        area,
    );
}

fn idle_status(app: &App) -> String {
    if app.busy {
        return format!(" {} working…", widgets::spinner(app.ticks));
    }
    match app.screen {
        Screen::Library => {
            if app.library_filter.is_empty() {
                " Ready · Enter opens · click a row".to_string()
            } else {
                format!(
                    " filter “{}” · {} of {} series · Esc clears",
                    app.library_filter,
                    app.library_view.len(),
                    app.library.len()
                )
            }
        }
        Screen::Series => {
            let done = app
                .episodes
                .iter()
                .filter(|episode| episode.status == "downloaded")
                .count();
            format!(
                " {done} of {} downloaded · {} marked{}",
                app.episodes.len(),
                app.marked.len(),
                if app.episode_filter.is_empty() {
                    String::new()
                } else {
                    format!(" · filter “{}”", app.episode_filter)
                }
            )
        }
        Screen::Explore => {
            if app.remote.is_some() {
                " Space marks · a adds · e appends to a library series".to_string()
            } else if let Some(page) = &app.explore {
                format!(
                    " page {} · {} results{}",
                    page.page,
                    page.total,
                    if page.cached {
                        format!(" · cached {}s", page.age_seconds)
                    } else {
                        String::new()
                    }
                )
            } else {
                " Loading the DonghuaStream catalog…".to_string()
            }
        }
        Screen::Downloads => {
            if app.queue.is_empty() {
                " Queue is idle · d queues episodes from a series · l opens the console".to_string()
            } else {
                " [ / ] reorders the focused job · l opens the console · +/- changes workers"
                    .to_string()
            }
        }
        Screen::Settings => app
            .settings
            .get(app.settings_sel)
            .map(|(key, _)| {
                format!(
                    " {key} — {}",
                    setting_help(key).unwrap_or("Enter edits this value · r reloads config.json")
                )
            })
            .unwrap_or_else(|| " Changes save to config.json immediately".to_string()),
        Screen::Console => {
            if app.console_scroll == 0 {
                " Following live output · ↑ scrolls back".to_string()
            } else {
                format!(
                    " {app} lines back · End resumes following",
                    app = app.console_scroll
                )
            }
        }
    }
}

fn render_footer(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let hints: &[(&str, &str)] = match app.screen {
        Screen::Library => &[
            ("Enter", "open"),
            ("/", "filter"),
            ("a", "explore"),
            ("m", "new"),
            ("?", "keys"),
        ],
        Screen::Series => &[
            ("Space", "mark"),
            ("d", "download"),
            ("i", "add URL"),
            ("/", "filter"),
            ("?", "keys"),
        ],
        Screen::Explore if app.remote.is_some() => &[
            ("Space", "mark"),
            ("a", "add"),
            ("e", "append"),
            ("Esc", "back"),
            ("?", "keys"),
        ],
        Screen::Explore => &[
            ("Enter", "open"),
            ("/", "search"),
            ("S", "source"),
            ("g", "genre"),
            ("o", "sort"),
            ("n", "page"),
            ("?", "keys"),
        ],
        Screen::Downloads => &[
            ("Space", "pause"),
            ("l", "console"),
            ("c", "cancel"),
            ("+/-", "workers"),
            ("?", "keys"),
        ],
        Screen::Settings => &[("Enter", "edit"), ("r", "reload"), ("?", "keys")],
        Screen::Console => &[
            ("↑↓", "scroll"),
            ("End", "follow"),
            ("Esc", "back"),
            ("?", "keys"),
        ],
    };
    widgets::hints(hints, area, frame);
}

// ── Library ──────────────────────────────────────────────────────────────────

fn render_library(app: &App, frame: &mut Frame<'_>, area: Rect, geometry: &mut Geometry) {
    let title = if app.library_filter.trim().is_empty() {
        "Library".to_string()
    } else {
        format!("Library · filter “{}”", app.library_filter)
    };
    let block = widgets::panel_counted(
        title,
        format!("{} of {}", app.library_view.len(), app.library.len()),
        true,
    );

    if app.library_view.is_empty() {
        let (headline, hint) = if app.library.is_empty() {
            (
                "No series in the library yet.",
                "a explores DonghuaStream · m creates a series by hand",
            )
        } else {
            (
                "Nothing matches this filter.",
                "Esc clears the filter · / edits it",
            )
        };
        frame.render_widget(empty_state(headline, hint, block), area);
        return;
    }

    let inner_height = area.height.saturating_sub(3) as usize;
    let (start, end) = widgets::window(app.library_sel, app.library_view.len(), inner_height);
    let narrow = area.width < 56;
    let mut rows = Vec::with_capacity(end - start);
    for (offset, view_index) in (start..end).enumerate() {
        let Some(series) = app
            .library_view
            .get(view_index)
            .and_then(|index| app.library.get(*index))
        else {
            continue;
        };
        rows.push(library_row(
            series,
            start + offset == app.library_sel,
            narrow,
        ));
    }

    let mut widths = vec![Constraint::Fill(1), Constraint::Length(9)];
    let mut header = vec![
        header_cell("Series", Alignment::Left),
        header_cell("Episodes", Alignment::Right),
    ];
    if !narrow {
        widths.push(Constraint::Length(7));
        widths.push(Constraint::Length(7));
        header.push(header_cell("Queued", Alignment::Right));
        header.push(header_cell("Failed", Alignment::Right));
    }

    geometry.rows = Some(layout::table_rows(
        &block,
        area,
        start,
        app.library_view.len(),
    ));
    let table = Table::new(rows, widths)
        .header(Row::new(header))
        .column_spacing(2)
        .block(block);
    frame.render_widget(table, area);
}

fn library_row(series: &SeriesSummary, selected: bool, narrow: bool) -> Row<'static> {
    let mut cells = vec![
        Cell::from(Span::styled(series.name.clone(), Theme::text())),
        Cell::from(
            Text::from(format!(
                "{}/{}",
                series.downloaded_episodes, series.total_episodes
            ))
            .alignment(Alignment::Right),
        ),
    ];
    if !narrow {
        cells.push(Cell::from(
            Text::from(format::count(series.queued_episodes)).alignment(Alignment::Right),
        ));
        cells.push(Cell::from(
            Text::from(if series.failed_episodes > 0 {
                format::count(series.failed_episodes)
            } else {
                String::new()
            })
            .alignment(Alignment::Right),
        ));
    }
    Row::new(cells).style(if selected {
        Theme::selected()
    } else {
        Theme::text()
    })
}

// ── Series ───────────────────────────────────────────────────────────────────

fn render_series(app: &App, frame: &mut Frame<'_>, area: Rect, geometry: &mut Geometry) {
    let series = app.library.iter().find(|row| Some(row.id) == app.series_id);
    let title = series
        .map(|row| format!("Series · {}", row.name))
        .unwrap_or_else(|| "Series".to_string());
    let block = widgets::panel_counted(
        title,
        if app.episode_filter.trim().is_empty() {
            format!("{} episodes", app.episodes.len())
        } else {
            format!(
                "{} of {} episodes",
                app.episode_view.len(),
                app.episodes.len()
            )
        },
        true,
    );

    if app.episode_view.is_empty() {
        let (headline, hint) = if app.episodes.is_empty() {
            (
                "No episodes here yet.",
                "i adds an episode page URL · Esc returns to Library",
            )
        } else {
            (
                "No episode matches this filter.",
                "Esc clears the filter · / edits it",
            )
        };
        frame.render_widget(empty_state(headline, hint, block), area);
        return;
    }

    let inner_height = area.height.saturating_sub(3) as usize;
    let (start, end) = widgets::window(app.episode_sel, app.episode_view.len(), inner_height);
    let show_status = area.width >= 64;
    let mut rows = Vec::with_capacity(end - start);
    for (offset, view_index) in (start..end).enumerate() {
        let Some(episode) = app
            .episode_view
            .get(view_index)
            .and_then(|index| app.episodes.get(*index))
        else {
            continue;
        };
        rows.push(episode_row(
            episode,
            start + offset == app.episode_sel,
            app.marked.contains(&episode.id),
            show_status,
        ));
    }

    let mut widths = vec![
        Constraint::Length(3),
        Constraint::Length(8),
        Constraint::Fill(1),
    ];
    let mut header = vec![
        header_cell("", Alignment::Left),
        header_cell("Episode", Alignment::Right),
        header_cell("Title", Alignment::Left),
    ];
    if show_status {
        widths.push(Constraint::Length(11));
        header.push(header_cell("Status", Alignment::Left));
    }

    geometry.rows = Some(layout::table_rows(
        &block,
        area,
        start,
        app.episode_view.len(),
    ));
    let table = Table::new(rows, widths)
        .header(Row::new(header))
        .column_spacing(2)
        .block(block);
    frame.render_widget(table, area);
}

fn episode_row(episode: &Episode, selected: bool, marked: bool, show_status: bool) -> Row<'static> {
    let number = episode
        .episode_number
        .map_or_else(|| "—".to_string(), |number| number.to_string());
    let mut cells = vec![
        Cell::from(Span::styled(
            if marked { "[x]" } else { "   " },
            Theme::good(),
        )),
        Cell::from(Text::from(number).alignment(Alignment::Right)),
        Cell::from(Span::styled(episode.title.clone(), Theme::text())),
    ];
    if show_status {
        cells.push(Cell::from(Span::styled(
            widgets::display_state(&episode.status),
            Theme::state(&episode.status),
        )));
    }
    Row::new(cells).style(if selected {
        Theme::selected()
    } else {
        Theme::text()
    })
}

// ── Explore ──────────────────────────────────────────────────────────────────

fn render_explore(app: &App, frame: &mut Frame<'_>, area: Rect, geometry: &mut Geometry) {
    if let Some(remote) = &app.remote {
        render_remote_series(app, frame, area, geometry, remote);
        return;
    }

    let chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(4)]).split(area);
    frame.render_widget(Paragraph::new(filter_strip(app)), chunks[0]);

    let page = app.explore.as_ref();
    let source_label = crate::app::EXPLORE_SOURCES
        .iter()
        .find(|(key, _)| *key == app.explore_source)
        .map_or("Explore", |(_, label)| *label);
    let block = widgets::panel_counted(
        &format!("Explore · {source_label}"),
        page.map_or_else(String::new, |page| {
            format!("page {} · {} results", page.page, page.total)
        }),
        true,
    );
    let Some(page) = page else {
        frame.render_widget(
            empty_state(
                if app.busy {
                    "Loading the catalog…"
                } else {
                    "No catalog yet."
                },
                "/ searches · r retries · a filters by genre",
                block,
            ),
            chunks[1],
        );
        return;
    };
    if page.cards.is_empty() {
        frame.render_widget(
            empty_state(
                "No series match this search.",
                "/ changes the search · Esc clears it · o changes the sort",
                block,
            ),
            chunks[1],
        );
        return;
    }

    let inner_height = chunks[1].height.saturating_sub(3) as usize;
    let (start, end) = widgets::window(app.explore_sel, page.cards.len(), inner_height);
    let show_type = chunks[1].width >= 64;
    let mut rows = Vec::with_capacity(end - start);
    for (offset, card) in page.cards[start..end].iter().enumerate() {
        rows.push(card_row(card, start + offset == app.explore_sel, show_type));
    }

    let mut widths = vec![Constraint::Fill(1), Constraint::Length(12)];
    let mut header = vec![
        header_cell("Series", Alignment::Left),
        header_cell("Status", Alignment::Left),
    ];
    if show_type {
        widths.push(Constraint::Length(12));
        header.push(header_cell("Type", Alignment::Left));
    }

    geometry.rows = Some(layout::table_rows(
        &block,
        chunks[1],
        start,
        page.cards.len(),
    ));
    let table = Table::new(rows, widths)
        .header(Row::new(header))
        .column_spacing(2)
        .block(block);
    frame.render_widget(table, chunks[1]);
}

fn filter_strip(app: &App) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    let mut push = |label: &str, value: &str| {
        if value.is_empty() {
            return;
        }
        if !spans.is_empty() {
            spans.push(Span::styled(" · ", Theme::muted()));
        }
        spans.push(Span::styled(format!("{label} "), Theme::muted()));
        spans.push(Span::styled(widgets::display_state(value), Theme::accent()));
    };
    push("genre", &app.explore_filters.genre);
    push("status", &app.explore_filters.status);
    push("type", &app.explore_filters.kind);
    // Season/studio/subtitle and sort are DonghuaStream-only; other sources
    // ignore them, so showing them would be a lie.
    if app.explore_source == "donghuastream" {
        push("season", &app.explore_extras.season);
        push("studio", &app.explore_extras.studio);
        push("subs", &app.explore_extras.sub);
        push("sort", crate::app::ORDERS[app.order_index].0);
    }
    if !app.explore_query.trim().is_empty() {
        push("search", &app.explore_query);
    }
    if spans.is_empty() {
        spans.push(Span::styled(" All series · / searches", Theme::muted()));
    }
    Line::from(spans)
}

fn card_row(card: &SourceCard, selected: bool, show_type: bool) -> Row<'static> {
    let mut cells = vec![
        Cell::from(Span::styled(card.title.clone(), Theme::text())),
        Cell::from(Span::styled(
            widgets::display_state(&card.status),
            Theme::state(&card.status),
        )),
    ];
    if show_type {
        cells.push(Cell::from(Span::styled(
            widgets::display_state(&card.kind),
            Theme::muted(),
        )));
    }
    Row::new(cells).style(if selected {
        Theme::selected()
    } else {
        Theme::text()
    })
}

fn render_remote_series(
    app: &App,
    frame: &mut Frame<'_>,
    area: Rect,
    geometry: &mut Geometry,
    remote: &SourceSeries,
) {
    let block = widgets::panel_counted(
        format!("Episodes · {}", remote.title),
        format!(
            "{} episodes · {} marked",
            remote.episodes.len(),
            app.marked_remote.len()
        ),
        true,
    );
    if remote.episodes.is_empty() {
        frame.render_widget(
            empty_state(
                "This series page exposes no episodes.",
                "Esc goes back to the catalog",
                block,
            ),
            area,
        );
        return;
    }

    let inner_height = area.height.saturating_sub(3) as usize;
    let (start, end) = widgets::window(app.remote_sel, remote.episodes.len(), inner_height);
    let show_date = area.width >= 68;
    let mut rows = Vec::with_capacity(end - start);
    for (offset, episode) in remote.episodes[start..end].iter().enumerate() {
        rows.push(remote_episode_row(
            episode,
            start + offset == app.remote_sel,
            app.marked_remote.contains(&episode.url),
            show_date,
        ));
    }

    let mut widths = vec![
        Constraint::Length(3),
        Constraint::Length(10),
        Constraint::Fill(1),
    ];
    let mut header = vec![
        header_cell("", Alignment::Left),
        header_cell("Episode", Alignment::Right),
        header_cell("Title", Alignment::Left),
    ];
    if show_date {
        widths.push(Constraint::Length(11));
        header.push(header_cell("Published", Alignment::Left));
    }

    geometry.rows = Some(layout::table_rows(
        &block,
        area,
        start,
        remote.episodes.len(),
    ));
    let table = Table::new(rows, widths)
        .header(Row::new(header))
        .column_spacing(2)
        .block(block);
    frame.render_widget(table, area);
}

fn remote_episode_row(
    episode: &SourceEpisode,
    selected: bool,
    marked: bool,
    show_date: bool,
) -> Row<'static> {
    let number = if episode.number_text.trim().is_empty() {
        format::episode_label(episode.episode_number)
    } else {
        episode.number_text.clone()
    };
    let mut cells = vec![
        Cell::from(Span::styled(
            if marked { "[x]" } else { "   " },
            Theme::good(),
        )),
        Cell::from(Text::from(format::truncate(&number, 10)).alignment(Alignment::Right)),
        Cell::from(Span::styled(episode.title.clone(), Theme::text())),
    ];
    if show_date {
        cells.push(Cell::from(Span::styled(
            format::truncate(&episode.date, 11),
            Theme::muted(),
        )));
    }
    Row::new(cells).style(if selected {
        Theme::selected()
    } else {
        Theme::text()
    })
}

// ── Downloads ────────────────────────────────────────────────────────────────

fn render_downloads(app: &App, frame: &mut Frame<'_>, area: Rect, geometry: &mut Geometry) {
    let chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(4)]).split(area);

    let paused = app.state.downloads().is_paused();
    let concurrency = app
        .state
        .config()
        .ok()
        .and_then(|config| {
            config
                .settings
                .get("concurrent_downloads")
                .and_then(|value| value.parse::<usize>().ok())
        })
        .unwrap_or(3);
    let active = app
        .queue
        .values()
        .filter(|row| matches!(row.state.as_str(), "downloading" | "resolving" | "retrying"))
        .count();
    let failed = app
        .queue
        .values()
        .filter(|row| row.state == "failed")
        .count();
    let speed: f64 = app.queue.values().map(|row| row.speed_bps).sum();
    let mut spans = vec![
        Span::styled(
            if paused { " PAUSED " } else { " RUNNING " },
            if paused {
                Theme::warn().add_modifier(Modifier::BOLD)
            } else {
                Theme::good().add_modifier(Modifier::BOLD)
            },
        ),
        Span::styled(format!("  {active} active"), Theme::text()),
        Span::styled(format!(" · {} queued", app.queue.len()), Theme::text()),
        Span::styled(format!(" · {concurrency} workers"), Theme::muted()),
    ];
    if failed > 0 {
        spans.push(Span::styled(format!(" · {failed} failed"), Theme::bad()));
    }
    if speed > 0.5 {
        spans.push(Span::styled(
            format!(" · {}", format::speed(speed)),
            Theme::accent(),
        ));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), chunks[0]);

    let block =
        widgets::panel_counted("Download queue", format!("{} items", app.queue.len()), true);
    let ids = app.queue_ids();
    if ids.is_empty() {
        frame.render_widget(
            empty_state(
                "Nothing is downloading.",
                "Queue episodes from a series (d) or Explore (d adds and queues)",
                block,
            ),
            chunks[1],
        );
        return;
    }

    let inner_height = chunks[1].height.saturating_sub(2) as usize;
    let (start, end) = widgets::window(app.queue_sel, ids.len(), inner_height);
    let rows: Vec<ListItem<'static>> = ids[start..end]
        .iter()
        .enumerate()
        .filter_map(|(offset, id)| {
            let row = app.queue.get(id)?;
            let selected = start + offset == app.queue_sel;
            let line = widgets::download_columns(row, chunks[1].width as usize);
            Some(ListItem::new(with_marker(line, selected)))
        })
        .collect();

    geometry.rows = Some(layout::list_rows(&block, chunks[1], start, ids.len()));
    frame.render_widget(List::new(rows).block(block), chunks[1]);
}

fn with_marker(line: Line<'static>, selected: bool) -> Line<'static> {
    if selected {
        Line::from(line.spans).style(Theme::selected())
    } else {
        line
    }
}

// ── Settings ─────────────────────────────────────────────────────────────────

fn render_settings(app: &App, frame: &mut Frame<'_>, area: Rect, geometry: &mut Geometry) {
    let block = widgets::panel_counted(
        "Settings",
        format!("{} keys · saved immediately", app.settings.len()),
        true,
    );
    if app.settings.is_empty() {
        frame.render_widget(
            empty_state("No settings loaded.", "r reloads config.json", block),
            area,
        );
        return;
    }

    let inner_height = area.height.saturating_sub(3) as usize;
    let (start, end) = widgets::window(app.settings_sel, app.settings.len(), inner_height);
    let value_width = area.width.saturating_sub(32) as usize;
    let rows: Vec<Row<'static>> = app.settings[start..end]
        .iter()
        .enumerate()
        .map(|(offset, (key, value))| {
            let selected = start + offset == app.settings_sel;
            Row::new(vec![
                Cell::from(Span::styled(key.clone(), Theme::muted())),
                Cell::from(Span::styled(
                    format::truncate(value, value_width),
                    Theme::text(),
                )),
            ])
            .style(if selected {
                Theme::selected()
            } else {
                Theme::text()
            })
        })
        .collect();

    geometry.rows = Some(layout::table_rows(&block, area, start, app.settings.len()));
    let table = Table::new(rows, [Constraint::Length(30), Constraint::Fill(1)])
        .header(Row::new(vec![
            header_cell("Key", Alignment::Left),
            header_cell("Value", Alignment::Left),
        ]))
        .column_spacing(2)
        .block(block);
    frame.render_widget(table, area);
}

// ── Console ──────────────────────────────────────────────────────────────────

fn render_console(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel_counted(
        "Console · yt-dlp output",
        if app.console_scroll == 0 {
            format!("{} lines · following", app.console.len())
        } else {
            format!("{} lines · {} back", app.console.len(), app.console_scroll)
        },
        true,
    );
    if app.console.is_empty() {
        frame.render_widget(
            empty_state(
                "No yt-dlp output yet.",
                "Start a download to see live diagnostics here",
                block,
            ),
            area,
        );
        return;
    }
    let inner_height = area.height.saturating_sub(2) as usize;
    let end = app.console.len().saturating_sub(app.console_scroll);
    let start = end.saturating_sub(inner_height);
    let lines: Vec<Line<'static>> = app
        .console
        .iter()
        .skip(start)
        .take(end - start)
        .map(|line| {
            let clean = format::console_line(&line.line);
            let style = if clean.contains("ERROR") {
                Theme::bad()
            } else if clean.contains("WARNING") {
                Theme::warn()
            } else {
                Theme::text()
            };
            Line::from(vec![
                Span::styled(
                    if line.episode_id > 0 {
                        format!("[{:>4}] ", line.episode_id)
                    } else {
                        "     ".to_string()
                    },
                    Theme::muted(),
                ),
                Span::styled(clean, style),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

// ── Inspector ────────────────────────────────────────────────────────────────

/// The right-hand pane: details for the focused row, or the append chooser.
fn render_inspector(app: &App, frame: &mut Frame<'_>, area: Rect, geometry: &mut Geometry) {
    if app.chooser.is_some() {
        render_chooser(app, frame, area, geometry);
        return;
    }
    match app.screen {
        Screen::Library => inspector_series(app, frame, area),
        Screen::Series => inspector_episode(app, frame, area),
        Screen::Explore if app.remote.is_some() => inspector_remote(app, frame, area),
        Screen::Explore => inspector_card(app, frame, area),
        Screen::Downloads => inspector_download(app, frame, area),
        Screen::Settings => inspector_setting(app, frame, area),
        Screen::Console => inspector_console(app, frame, area),
    }
}

fn inspector_series(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel("Details", false);
    let Some(series) = app.selected_series() else {
        frame.render_widget(
            Paragraph::new(Span::styled("Nothing selected", Theme::muted())).block(block),
            area,
        );
        return;
    };
    let mut lines = vec![
        Line::from(Span::styled(series.name.clone(), Theme::title())),
        Line::from(""),
        kv(
            "Downloaded",
            &format!("{} / {}", series.downloaded_episodes, series.total_episodes),
        ),
        kv("Queued", &format::count(series.queued_episodes)),
        kv(
            "Failed",
            &if series.failed_episodes > 0 {
                format::count(series.failed_episodes)
            } else {
                "none".to_string()
            },
        ),
        kv(
            "Source",
            if series.source_key.is_empty() {
                "manual"
            } else {
                &series.source_key
            },
        ),
        Line::from(""),
        kv(
            "Folder",
            &format::truncate(&series.save_dir, (area.width as usize).saturating_sub(10)),
        ),
    ];
    if series.update_count > 0 {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("{} new episode(s) available", series.update_count),
            Theme::good(),
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter opens the episode list",
        Theme::muted(),
    )));
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn inspector_episode(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel("Details", false);
    let Some(episode) = app.selected_episode() else {
        frame.render_widget(
            Paragraph::new(Span::styled("Nothing selected", Theme::muted())).block(block),
            area,
        );
        return;
    };
    let mut lines = vec![
        Line::from(Span::styled(episode.title.clone(), Theme::title())),
        Line::from(""),
        kv(
            "Episode",
            &episode
                .episode_number
                .map_or_else(|| "—".to_string(), |number| number.to_string()),
        ),
        kv("Status", &widgets::display_state(&episode.status)),
    ];
    if let Some(downloaded) = &episode.downloaded_at {
        lines.push(kv("Downloaded", downloaded));
    }
    lines.push(kv("Video id", &format::truncate(&episode.video_id, 34)));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format::truncate(&episode.url, (area.width as usize).saturating_sub(8)),
        Theme::muted(),
    )));
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn inspector_card(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel("Details", false);
    let Some(card) = app
        .explore
        .as_ref()
        .and_then(|page| page.cards.get(app.explore_sel))
    else {
        frame.render_widget(
            Paragraph::new(Span::styled("Nothing selected", Theme::muted())).block(block),
            area,
        );
        return;
    };
    let lines = vec![
        Line::from(Span::styled(card.title.clone(), Theme::title())),
        Line::from(""),
        kv("Status", &widgets::display_state(&card.status)),
        kv("Type", &widgets::display_state(&card.kind)),
        kv("Episodes", &card.episode_text),
        kv("Source", &card.source),
        Line::from(""),
        kv("Id", &format::truncate(&card.id, 30)),
        Line::from(""),
        Line::from(Span::styled("Enter opens the series", Theme::muted())),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn inspector_remote(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let marked = app.marked_remote.len();
    let block = widgets::panel_counted(
        "Details",
        if marked > 0 {
            format!("{marked} marked")
        } else {
            String::new()
        },
        false,
    );
    let Some(remote) = &app.remote else {
        frame.render_widget(Paragraph::new("").block(block), area);
        return;
    };
    let mut facts = vec![
        widgets::display_state(&remote.status),
        widgets::display_state(&remote.kind),
        format!("{} episodes", remote.episode_count),
    ];
    if !remote.studio.trim().is_empty() {
        facts.push(remote.studio.clone());
    }
    if !remote.season.trim().is_empty() {
        facts.push(format!("Season {}", remote.season));
    }
    if !remote.genres.is_empty() {
        facts.push(remote.genres.join(", "));
    }
    let description = format::truncate(
        &remote.description.replace(['\n', '\r'], " "),
        (area.width as usize).saturating_sub(6) * 3,
    );
    let lines = vec![
        Line::from(Span::styled(remote.title.clone(), Theme::title())),
        Line::from(Span::styled(facts.join(" · "), Theme::muted())),
        Line::from(""),
        Line::from(description),
        Line::from(""),
        Line::from(Span::styled(
            "e appends these episodes to a library series",
            Theme::muted(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn inspector_download(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel("Job", false);
    let Some(row) = app.selected_queue_row() else {
        frame.render_widget(
            Paragraph::new(Span::styled("Nothing selected", Theme::muted())).block(block),
            area,
        );
        return;
    };
    let mut lines = vec![
        Line::from(Span::styled(row.title.clone(), Theme::title())),
        Line::from(""),
        kv("Episode", &row.episode_id.to_string()),
        kv("State", &widgets::display_state(&row.state)),
        kv(
            "Attempt",
            &format!("{} of {}", row.attempt + 1, row.max_retries.max(1)),
        ),
        kv(
            "Progress",
            &match format::percent(row.downloaded_bytes, row.total_bytes) {
                Some(percent) => format!("{percent:.0}%"),
                None => "unknown".to_string(),
            },
        ),
        kv(
            "Size",
            &format!(
                "{} of {}",
                format::bytes(row.downloaded_bytes),
                if row.total_bytes > 0 {
                    format::bytes(row.total_bytes)
                } else {
                    "?".to_string()
                }
            ),
        ),
        kv("Speed", &format::speed(row.speed_bps)),
        kv("ETA", &format::eta(row.eta_sec)),
    ];
    if !row.current_format.trim().is_empty() {
        lines.push(kv("Format", &row.current_format));
    }
    if let Some(error) = &row.error {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format::truncate(error, (area.width as usize).saturating_sub(6) * 2),
            Theme::bad(),
        )));
    }
    if let Some(path) = &row.file_path {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format::truncate(path, (area.width as usize).saturating_sub(6) * 2),
            Theme::muted(),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn inspector_setting(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel("Setting", false);
    let Some((key, value)) = app.settings.get(app.settings_sel) else {
        frame.render_widget(
            Paragraph::new(Span::styled("Nothing selected", Theme::muted())).block(block),
            area,
        );
        return;
    };
    let lines = vec![
        Line::from(Span::styled(key.clone(), Theme::title())),
        Line::from(""),
        Line::from(Span::styled(
            setting_help(key).unwrap_or("No description for this key."),
            Theme::muted(),
        )),
        Line::from(""),
        kv(
            "Value",
            &format::truncate(value, (area.width as usize).saturating_sub(10)),
        ),
        Line::from(""),
        Line::from(Span::styled("Enter edits this value", Theme::muted())),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

fn inspector_console(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel("Output", false);
    let lines = vec![
        Line::from(Span::styled(
            format!("{} lines buffered", app.console.len()),
            Theme::text(),
        )),
        Line::from(""),
        kv(
            "Mode",
            if app.console_scroll == 0 {
                "following"
            } else {
                "scrolled back"
            },
        ),
        kv("Back", &format!("{} lines", app.console_scroll)),
        Line::from(""),
        Line::from(Span::styled(
            "End resumes following · Esc returns to Downloads",
            Theme::muted(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: true }),
        area,
    );
}

/// The append chooser: every library series, one row each.
fn render_chooser(app: &App, frame: &mut Frame<'_>, area: Rect, geometry: &mut Geometry) {
    let Some(chooser) = &app.chooser else {
        return;
    };
    let block = widgets::panel_counted(
        chooser.title.clone(),
        format!("{} series", chooser.items.len()),
        true,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let note_area = Rect::new(inner.x, inner.y, inner.width, 1);
    let list_area = Rect {
        x: inner.x,
        y: inner.y.saturating_add(1),
        width: inner.width,
        height: inner.height.saturating_sub(2),
    };
    let hint_area = Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1);

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("append ", Theme::muted()),
            Span::styled(chooser.note.clone(), Theme::accent()),
        ])),
        note_area,
    );

    if chooser.items.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled("No library series.", Theme::muted())),
            list_area,
        );
    } else {
        let height = list_area.height as usize;
        let (start, end) = widgets::window(chooser.sel, chooser.items.len(), height);
        let width = list_area.width as usize;
        let mut items = Vec::with_capacity(end - start);
        for (offset, item) in chooser.items[start..end].iter().enumerate() {
            let selected = start + offset == chooser.sel;
            let meta = if item.queued > 0 {
                format!("{:>5} eps · {:>3} queued", item.episodes, item.queued)
            } else {
                format!("{:>5} eps", item.episodes)
            };
            let id = format!("#{:<4}", item.id);
            let name_width = width
                .saturating_sub(meta.chars().count() + id.chars().count() + 1)
                .max(6);
            let line = Line::from(vec![
                Span::styled(id, Theme::muted()),
                Span::styled(
                    format::pad(&item.name, name_width),
                    if selected {
                        Theme::selected()
                    } else {
                        Theme::text()
                    },
                ),
                Span::styled(meta, Theme::muted()),
            ]);
            items.push(ListItem::new(line).style(if selected {
                Theme::selected()
            } else {
                Theme::text()
            }));
        }
        geometry.chooser = Some(layout::Rows::new(list_area, start, chooser.items.len()));
        frame.render_widget(List::new(items), list_area);
    }

    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " Enter adds · Esc cancels · click again to pick",
            Theme::muted(),
        ))),
        hint_area,
    );
}

// ── Overlays ─────────────────────────────────────────────────────────────────

/// One-line explanation for the focused setting. Keys mirror
/// `tsuki_core::config`; unknown keys simply fall back to the generic hint.
fn setting_help(key: &str) -> Option<&'static str> {
    Some(match key {
        "auto_check_app_updates" => "look for new Tsuki releases on launch",
        "auto_download_app_updates" => "download a found release without asking",
        "background_downloads" => "keep downloading when the window is hidden",
        "browser_cookies" => "import cookies from this browser (none disables it)",
        "concurrent_downloads" => "how many episodes download at once (1–16)",
        "default_container" => "remux downloaded streams into mkv, mp4 or webm",
        "default_quality" => "preferred video height, or best available",
        "global_save_dir" => "root folder; per-series subfolders nest inside it",
        "max_retries" => "attempts per episode before the failure is reported",
        "per_series_subfolder" => "give every series its own folder under the root",
        "rate_limit_mb" => "cap the download rate in MB/s (0 is unlimited)",
        "sub_langs" => "comma-separated subtitle languages to fetch",
        _ => return None,
    })
}

fn render_help(frame: &mut Frame<'_>, area: Rect) {
    let sections: [(&str, &[(&str, &str)]); 6] = [
        (
            "Navigate",
            &[
                ("click", "a rail item or row"),
                ("↑ ↓ / j k", "move · PgUp/PgDn · Home/End"),
                ("Enter", "open / confirm / edit"),
                ("Esc", "dismiss, clear filter, go back"),
                ("q / Ctrl+C", "back one level / quit"),
                ("wheel", "scroll · right click goes back"),
            ],
        ),
        (
            "Library",
            &[
                ("/", "filter series by name"),
                ("a", "open Explore"),
                ("m", "create a series by hand"),
                ("s", "sync downloaded.txt archives"),
                ("u", "check sources for new episodes"),
                ("d", "delete the selected series"),
            ],
        ),
        (
            "Series",
            &[
                ("Space", "mark / unmark an episode"),
                ("a / n", "mark all / clear marks"),
                ("d", "queue marked or focused"),
                ("i", "add an episode page URL"),
                ("p", "resolve the focused episode"),
                ("/", "filter episodes"),
            ],
        ),
        (
            "Explore",
            &[
                ("/", "search the active source"),
                ("S", "cycle source (DonghuaStream, AnimeCube, AnimeKhor)"),
                ("n / p", "next / previous page"),
                ("o", "cycle the sort order"),
                ("g s t", "genre, status, type"),
                ("y u v", "season, studio, subtitles (DonghuaStream)"),
                ("e / E", "append to a series (E queues)"),
            ],
        ),
        (
            "Downloads",
            &[
                ("Space", "pause / resume the queue"),
                ("p / r", "pause / resume one job"),
                ("c / x", "cancel / remove"),
                ("[ / ]", "move the focused job"),
                ("+ / -", "change workers"),
                ("y", "update yt-dlp"),
            ],
        ),
        (
            "Settings & Console",
            &[
                ("Enter", "edit a setting"),
                ("r", "reload config.json"),
                ("PgUp / PgDn", "scroll the console"),
                ("End", "follow live output"),
                ("l", "open / close the console"),
            ],
        ),
    ];

    // Two columns so the whole map fits an 80×24 terminal; the panel title
    // carries the close hint, so clipping never hides how to get out.
    // The full map needs room for two 44-column columns and 24 rows; below
    // that a short essentials card is shown instead of a clipped, wrapping
    // mess. `tsuki-cli --help` always has the complete list.
    let split = area.width >= 88 && area.height >= 28;
    let block = widgets::panel("Help · Esc or ? closes", true);
    frame.render_widget(Clear, area);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if !split {
        render_help_essentials(inner, frame);
        return;
    }

    let columns: Vec<Rect> = Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)])
        .split(inner)
        .to_vec();

    let (left, right) = sections.split_at(3);
    for (rect, group) in columns.iter().zip([left, right]) {
        let action_width = (rect.width as usize).saturating_sub(14);
        let mut lines: Vec<Line<'static>> = Vec::new();
        for (title, items) in group.iter() {
            if !lines.is_empty() {
                lines.push(Line::from(""));
            }
            lines.push(Line::from(Span::styled(
                (*title).to_string(),
                Theme::title(),
            )));
            for (key, action) in items.iter() {
                lines.push(Line::from(vec![
                    Span::styled(format!(" {}", format::pad(key, 12)), Theme::accent()),
                    Span::styled(format::truncate(action, action_width), Theme::text()),
                ]));
            }
        }
        frame.render_widget(Paragraph::new(lines), *rect);
    }
}

/// The key map that fits any terminal: the six things a new user needs, one
/// line each, no wrapping.
fn render_help_essentials(area: Rect, frame: &mut Frame<'_>) {
    let entries: [(&str, &str); 12] = [
        ("click", "select a row, click again to open"),
        ("↑ ↓ / j k", "move the selection"),
        ("Enter", "open · confirm · edit"),
        ("Esc", "back · dismiss · clear a filter"),
        ("q / Ctrl+C", "back one level / quit"),
        ("wheel", "scroll · right click goes back"),
        ("/", "search Explore or filter a list"),
        ("Space", "mark an episode"),
        ("d", "download marked episodes"),
        ("e / E", "append to a library series"),
        ("l", "open the download console"),
        ("?", "close this help"),
    ];
    let width = area.width as usize;
    // Title, a blank, the entries, a blank and the pointer to `--help`; take
    // as many entries as the height allows rather than clipping one in half.
    let room = (area.height as usize).saturating_sub(4);
    let shown = entries.len().min(room.max(3));
    let mut lines = vec![
        Line::from(Span::styled("Navigate", Theme::title())),
        Line::from(""),
    ];
    for (key, action) in entries.iter().take(shown) {
        lines.push(Line::from(vec![
            Span::styled(format!(" {}", format::pad(key, 12)), Theme::accent()),
            Span::styled(
                format::truncate(action, width.saturating_sub(14)),
                Theme::text(),
            ),
        ]));
    }
    if shown == entries.len() {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            " tsuki-cli --help lists every key",
            Theme::muted(),
        )));
    }
    frame.render_widget(Paragraph::new(lines), area);
}

fn render_confirm(frame: &mut Frame<'_>, area: Rect, message: &str, geometry: &mut Geometry) {
    frame.render_widget(Clear, area);
    let block = widgets::panel("Confirm", true);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let text_area = Rect {
        x: inner.x,
        y: inner.y,
        width: inner.width,
        height: inner.height.saturating_sub(2),
    };
    frame.render_widget(
        Paragraph::new(message.to_string()).wrap(Wrap { trim: true }),
        text_area,
    );

    let width = inner.width.min(16);
    let row = inner.bottom().saturating_sub(1);
    let yes = Rect::new(inner.x, row, width, 1);
    let no = Rect::new(
        inner.x.saturating_add(width).saturating_add(2),
        row,
        width,
        1,
    );
    frame.render_widget(
        Paragraph::new(Span::styled(
            format::pad(" y  Confirm", width as usize),
            Theme::selected(),
        )),
        yes,
    );
    if no.right() <= inner.right() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                format::pad(" n  Cancel", width as usize),
                Theme::text(),
            )),
            no,
        );
        geometry.confirm = vec![(true, yes), (false, no)];
    } else {
        geometry.confirm = vec![(true, yes)];
    }
}

fn render_prompt(frame: &mut Frame<'_>, area: Rect, label: &str, value: &str) {
    frame.render_widget(Clear, area);
    let block = widgets::panel("Input", true);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let width = inner.width as usize;
    let shown = format::truncate(value, width.saturating_sub(1));
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(label.to_string(), Theme::muted())),
            Line::from(Span::styled(shown.clone(), Theme::text())),
            Line::from(""),
            Line::from(Span::styled(
                "Enter submits  ·  Esc cancels",
                Theme::muted(),
            )),
        ])
        .wrap(Wrap { trim: false }),
        inner,
    );

    let x = inner.x + shown.chars().count() as u16;
    frame.set_cursor_position((
        x.min(inner.right().saturating_sub(1)),
        inner.y.saturating_add(1),
    ));
}

// ── Small helpers ────────────────────────────────────────────────────────────

fn empty_state(headline: &str, hint: &str, block: Block<'static>) -> Paragraph<'static> {
    Paragraph::new(vec![
        Line::from(""),
        Line::from(Span::styled(headline.to_string(), Theme::text())),
        Line::from(Span::styled(hint.to_string(), Theme::muted())),
    ])
    .block(block)
    .wrap(Wrap { trim: true })
}

fn header_cell(text: &str, alignment: Alignment) -> Cell<'static> {
    Cell::from(Text::from(Span::styled(text.to_string(), Theme::muted())).alignment(alignment))
}

fn kv(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<11}"), Theme::muted()),
        Span::styled(value.to_string(), Theme::text()),
    ])
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width.saturating_sub(4)).max(30);
    let height = height.min(area.height.saturating_sub(2));
    let horizontal = Layout::horizontal([
        Constraint::Fill(1),
        Constraint::Length(width),
        Constraint::Fill(1),
    ])
    .split(area);
    let vertical = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(height),
        Constraint::Fill(1),
    ])
    .split(horizontal[1]);
    vertical[1]
}

//! Screen rendering for `tsuki-cli`.
//!
//! One frame, four bands: identity + tabs, the working pane, a status line, and
//! width-aware key hints. Every screen uses the same primitives from
//! [`crate::widgets`], so the UI reads as one product rather than six tools.
//! Panes never nest borders; selection is always reverse video.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Cell, Clear, List, ListItem, Paragraph, Row, Table, Wrap};

use tsuki_core::db::models::{Episode, SeriesSummary};
use tsuki_core::sources::browse::{SourceCard, SourceEpisode, SourceSeries};

use crate::app::{App, Screen};
use crate::events::Level;
use crate::format;
use crate::theme::Theme;
use crate::widgets;

/// Below this the layout cannot stay truthful, so we say so instead of drawing
/// a broken frame.
const MIN_WIDTH: u16 = 60;
const MIN_HEIGHT: u16 = 16;

pub fn render(app: &App, frame: &mut Frame<'_>) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        render_too_small(area, frame);
        return;
    }
    let chunks = Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(6),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .split(area);

    render_header(app, frame, chunks[0]);
    match app.screen {
        Screen::Library => render_library(app, frame, chunks[1]),
        Screen::Series => render_series(app, frame, chunks[1]),
        Screen::Explore => render_explore(app, frame, chunks[1]),
        Screen::Downloads => render_downloads(app, frame, chunks[1]),
        Screen::Settings => render_settings(app, frame, chunks[1]),
        Screen::Console => render_console(app, frame, chunks[1]),
    }
    render_status(app, frame, chunks[2]);
    render_footer(app, frame, chunks[3]);

    if app.help {
        render_help(frame, centered(area, 92, 26));
    }
    if let Some(confirm) = &app.confirm {
        render_confirm(frame, centered(area, 64, 6), &confirm.text);
    }
    if let Some(prompt) = &app.prompt {
        render_prompt(frame, centered(area, 64, 6), &prompt.label, &prompt.value);
    }
}

fn render_too_small(area: Rect, frame: &mut Frame<'_>) {
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled("Terminal too small", Theme::warn())),
        Line::from(""),
        Line::from(format!(
            "Tsuki needs at least {MIN_WIDTH} × {MIN_HEIGHT} cells."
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

fn render_header(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = ratatui::widgets::Block::new()
        .borders(ratatui::widgets::Borders::BOTTOM)
        .border_type(widgets::border_type())
        .border_style(Theme::border());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).split(inner);

    let mut right = format!("v{}", env!("CARGO_PKG_VERSION"));
    if let Some(stats) = &app.stats {
        right = format!(
            "{} series · {} episodes · {} downloaded   {right}",
            format::count(stats.series_count),
            format::count(stats.episode_count),
            format::count(stats.downloaded_count),
        );
    }
    let right_width = if area.width >= 104 {
        (right.chars().count() as u16).min(area.width / 2) + 1
    } else {
        0
    };
    let top =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(right_width)]).split(rows[0]);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" Tsuki", Theme::title()),
            Span::styled("  Donghua stream & downloads", Theme::muted()),
        ])),
        top[0],
    );
    if right_width > 0 {
        frame.render_widget(
            Paragraph::new(
                Line::from(Span::styled(right, Theme::muted())).alignment(Alignment::Right),
            ),
            top[1],
        );
    }

    let tabs: Vec<Span<'static>> = Screen::ALL
        .iter()
        .enumerate()
        .map(|(index, screen)| {
            let label = format!(" {} {} ", index + 1, screen.label());
            if *screen == app.screen {
                Span::styled(
                    label,
                    Theme::title()
                        .add_modifier(Modifier::UNDERLINED)
                        .add_modifier(Modifier::REVERSED),
                )
            } else {
                Span::styled(label, Theme::muted())
            }
        })
        .collect();
    let queue_right = queue_pill(app);
    let queue_width = if queue_right.is_empty() || area.width < 92 {
        0
    } else {
        queue_right.chars().count() as u16 + 1
    };
    let bottom =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(queue_width)]).split(rows[1]);
    let mut tab_spans = vec![Span::raw(" ")];
    tab_spans.extend(tabs);
    frame.render_widget(Paragraph::new(Line::from(tab_spans)), bottom[0]);
    if queue_width > 0 {
        frame.render_widget(
            Paragraph::new(
                Line::from(Span::styled(queue_right, Theme::muted())).alignment(Alignment::Right),
            ),
            bottom[1],
        );
    }
}

/// Live queue telemetry shown in the header, so it is visible on every screen.
fn queue_pill(app: &App) -> String {
    let active = app
        .queue
        .values()
        .filter(|row| matches!(row.state.as_str(), "downloading" | "resolving" | "retrying"))
        .count();
    let speed: f64 = app.queue.values().map(|row| row.speed_bps).sum();
    match (active, speed > 0.5) {
        (0, _) => String::new(),
        (count, true) => format!("{count} active · {} ", format::speed(speed)),
        (count, false) => format!("{count} active "),
    }
}

fn render_status(app: &App, frame: &mut Frame<'_>, area: Rect) {
    if let Some((level, message, _)) = &app.toast {
        let mut spans = vec![widgets::message(*level, message)];
        if matches!(level, Level::Error | Level::Warn) {
            spans[0]
                .spans
                .push(Span::styled("  ·  Esc dismiss", Theme::muted()));
        }
        frame.render_widget(Paragraph::new(spans), area);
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
                " Ready · Enter opens a series · / filters".to_string()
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
                " Space marks episodes · a adds the series · Esc goes back".to_string()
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
            ("m", "new series"),
            ("s", "sync"),
            ("u", "updates"),
            ("d", "delete"),
            ("?", "help"),
        ],
        Screen::Series => &[
            ("Space", "mark"),
            ("d", "download"),
            ("a", "mark all"),
            ("n", "clear"),
            ("/", "filter"),
            ("i", "add URL"),
            ("p", "resolve"),
            ("Esc", "back"),
            ("?", "help"),
        ],
        Screen::Explore if app.remote.is_some() => &[
            ("Space", "mark"),
            ("a", "add series"),
            ("d", "add + download"),
            ("e", "append"),
            ("E", "append + download"),
            ("Esc", "back"),
            ("?", "help"),
        ],
        Screen::Explore => &[
            ("/", "search"),
            ("Enter", "open"),
            ("n/p", "page"),
            ("o", "sort"),
            ("g", "genre"),
            ("s", "status"),
            ("t", "type"),
            ("y", "season"),
            ("u", "studio"),
            ("v", "subtitles"),
            ("?", "help"),
        ],
        Screen::Downloads => &[
            ("Space", "pause/resume"),
            ("l", "console"),
            ("p/r", "one job"),
            ("c/x", "cancel/remove"),
            ("[ ]", "reorder"),
            ("+/-", "workers"),
            ("?", "help"),
        ],
        Screen::Settings => &[("Enter", "edit"), ("r", "reload"), ("?", "help")],
        Screen::Console => &[
            ("↑↓", "scroll"),
            ("PgUp/PgDn", "page"),
            ("End", "follow"),
            ("Esc", "downloads"),
            ("?", "help"),
        ],
    };
    widgets::hints(hints, area, frame);
}

// ── Library ──────────────────────────────────────────────────────────────────

fn render_library(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let split = area.width >= 112;
    let panes = if split {
        Layout::horizontal([Constraint::Fill(3), Constraint::Length(40)]).split(area)
    } else {
        Layout::horizontal([Constraint::Fill(1)]).split(area)
    };
    let list_area = panes[0];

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
        frame.render_widget(empty_state(headline, hint, block), list_area);
    } else {
        let inner_height = list_area.height.saturating_sub(3) as usize;
        let (start, end) = widgets::window(app.library_sel, app.library_view.len(), inner_height);
        let narrow = area.width < 84;
        let mut rows = Vec::with_capacity(end - start);
        for (offset, view_index) in (start..end).enumerate() {
            let Some(series) = app
                .library_view
                .get(view_index)
                .and_then(|index| app.library.get(*index))
            else {
                continue;
            };
            let selected = start + offset == app.library_sel;
            rows.push(library_row(series, selected, narrow));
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
        let table = Table::new(rows, widths)
            .header(Row::new(header))
            .column_spacing(2)
            .block(block);
        frame.render_widget(table, list_area);
    }

    if split {
        render_library_preview(app, frame, panes[1]);
    }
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
    let row = Row::new(cells);
    row.style(if selected {
        Theme::selected()
    } else {
        Theme::text()
    })
}

fn render_library_preview(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel("Selected series", false);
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

// ── Series ───────────────────────────────────────────────────────────────────

fn render_series(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let split = area.width >= 120;
    let panes = if split {
        Layout::horizontal([Constraint::Fill(3), Constraint::Length(38)]).split(area)
    } else {
        Layout::horizontal([Constraint::Fill(1)]).split(area)
    };
    let list_area = panes[0];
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
        frame.render_widget(empty_state(headline, hint, block), list_area);
        return;
    }

    let inner_height = list_area.height.saturating_sub(3) as usize;
    let (start, end) = widgets::window(app.episode_sel, app.episode_view.len(), inner_height);
    let show_date = area.width >= 96;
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
            show_date,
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
    if show_date {
        widths.push(Constraint::Length(11));
        header.push(header_cell("Status", Alignment::Left));
    }
    let table = Table::new(rows, widths)
        .header(Row::new(header))
        .column_spacing(2)
        .block(block);
    frame.render_widget(table, list_area);

    if split {
        render_episode_preview(app, frame, panes[1]);
    }
}

fn episode_row(episode: &Episode, selected: bool, marked: bool, show_date: bool) -> Row<'static> {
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
    if show_date {
        cells.push(Cell::from(Span::styled(
            widgets::display_state(&episode.status),
            Theme::state(&episode.status),
        )));
    }
    let row = Row::new(cells);
    row.style(if selected {
        Theme::selected()
    } else {
        Theme::text()
    })
}

fn render_episode_preview(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let block = widgets::panel("Selected episode", false);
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

// ── Explore ──────────────────────────────────────────────────────────────────

fn render_explore(app: &App, frame: &mut Frame<'_>, area: Rect) {
    if let Some(remote) = &app.remote {
        render_remote_series(app, frame, area, remote);
        return;
    }
    let chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(4)]).split(area);
    frame.render_widget(Paragraph::new(filter_strip(app)), chunks[0]);

    let page = app.explore.as_ref();
    let block = widgets::panel_counted(
        "Explore · DonghuaStream",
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
    let show_type = chunks[1].width >= 84;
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
    push("season", &app.explore_extras.season);
    push("studio", &app.explore_extras.studio);
    push("subs", &app.explore_extras.sub);
    push("sort", crate::app::ORDERS[app.order_index].0);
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
    let row = Row::new(cells);
    row.style(if selected {
        Theme::selected()
    } else {
        Theme::text()
    })
}

fn render_remote_series(app: &App, frame: &mut Frame<'_>, area: Rect, remote: &SourceSeries) {
    let chunks = Layout::vertical([Constraint::Length(6), Constraint::Min(4)]).split(area);
    frame.render_widget(remote_summary(remote, chunks[0]), chunks[0]);

    let block = widgets::panel_counted(
        "Episodes",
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
            chunks[1],
        );
        return;
    }
    let inner_height = chunks[1].height.saturating_sub(3) as usize;
    let (start, end) = widgets::window(app.remote_sel, remote.episodes.len(), inner_height);
    let show_date = area.width >= 96;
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
    let table = Table::new(rows, widths)
        .header(Row::new(header))
        .column_spacing(2)
        .block(block);
    frame.render_widget(table, chunks[1]);
}

fn remote_summary(remote: &SourceSeries, area: Rect) -> Paragraph<'static> {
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
        (area.width as usize).saturating_sub(6) * 2,
    );
    let lines = vec![
        Line::from(Span::styled(remote.title.clone(), Theme::title())),
        Line::from(Span::styled(facts.join(" · "), Theme::muted())),
        Line::from(""),
        Line::from(description),
    ];
    Paragraph::new(lines)
        .block(widgets::panel_counted(
            "Selected from Explore",
            remote.id.clone(),
            false,
        ))
        .wrap(Wrap { trim: true })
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
    let row = Row::new(cells);
    row.style(if selected {
        Theme::selected()
    } else {
        Theme::text()
    })
}

// ── Downloads ────────────────────────────────────────────────────────────────

fn render_downloads(app: &App, frame: &mut Frame<'_>, area: Rect) {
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

fn render_settings(app: &App, frame: &mut Frame<'_>, area: Rect) {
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
            let row = Row::new(vec![
                Cell::from(Span::styled(key.clone(), Theme::muted())),
                Cell::from(Span::styled(
                    format::truncate(value, value_width),
                    Theme::text(),
                )),
            ]);
            row.style(if selected {
                Theme::selected()
            } else {
                Theme::text()
            })
        })
        .collect();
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
                ("1–6", "jump to a screen"),
                ("Tab / S-Tab", "next / previous screen"),
                ("↑ ↓ / j k", "move · PgUp/PgDn · Home/End"),
                ("Enter", "open / confirm / edit"),
                ("Esc", "dismiss, clear filter, go back"),
                ("q / Ctrl+C", "back one level / quit"),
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
                ("/", "search DonghuaStream"),
                ("n / p", "next / previous page"),
                ("o", "cycle the sort order"),
                ("g s t", "genre, status, type"),
                ("y u v", "season, studio, subtitles"),
                ("Space", "mark an episode"),
                ("a / d", "add series (d also queues)"),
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
                ("l", "open the console"),
            ],
        ),
        (
            "Settings & Console",
            &[
                ("Enter", "edit a setting"),
                ("r", "reload config.json"),
                ("PgUp / PgDn", "scroll the console"),
                ("End", "follow live output"),
            ],
        ),
    ];

    // Two columns so the whole map fits an 80×24 terminal; the panel title
    // carries the close hint, so clipping never hides how to get out.
    let split = area.width >= 74;
    let block = widgets::panel("Help · Esc or ? closes", true);
    frame.render_widget(Clear, area);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let columns: Vec<Rect> = if split {
        Layout::horizontal([Constraint::Fill(1), Constraint::Fill(1)])
            .split(inner)
            .to_vec()
    } else {
        vec![inner]
    };

    let (left, right) = if split {
        sections.split_at(3)
    } else {
        (&sections[..], &sections[..0])
    };
    for (rect, group) in columns.iter().zip([left, right]) {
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
                    Span::styled((*action).to_string(), Theme::text()),
                ]));
            }
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), *rect);
    }
}

fn render_confirm(frame: &mut Frame<'_>, area: Rect, message: &str) {
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(message.to_string()),
            Line::from(""),
            Line::from(Span::styled(
                "y / Enter confirms  ·  n / Esc cancels",
                Theme::muted(),
            )),
        ])
        .block(widgets::panel("Confirm", true))
        .wrap(Wrap { trim: true }),
        area,
    );
}

fn render_prompt(frame: &mut Frame<'_>, area: Rect, label: &str, value: &str) {
    let width = area.width.saturating_sub(6) as usize;
    frame.render_widget(Clear, area);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from(Span::styled(label.to_string(), Theme::muted())),
            Line::from(vec![
                Span::styled(format::truncate(value, width), Theme::text()),
                Span::styled("▏", Theme::accent()),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "Enter submits  ·  Esc cancels",
                Theme::muted(),
            )),
        ])
        .block(widgets::panel("Input", true))
        .wrap(Wrap { trim: false }),
        area,
    );
}

// ── Small helpers ────────────────────────────────────────────────────────────

fn empty_state(
    headline: &str,
    hint: &str,
    block: ratatui::widgets::Block<'static>,
) -> Paragraph<'static> {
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

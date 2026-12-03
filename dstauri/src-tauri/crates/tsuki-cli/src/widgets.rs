//! Reusable presentation primitives.
//!
//! Screens compose these instead of drawing their own borders and hints, so
//! the visual language stays identical across every view: one border per pane,
//! reverse-video selection, a dim title for unfocused panes, and a footer whose
//! hints drop gracefully as the terminal narrows.

use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Padding};

use crate::events::Level;
use crate::format;
use crate::theme::{self, Theme};

/// Unicode borders by default; plain ASCII when `TSUKI_ASCII` is set.
pub fn border_type() -> BorderType {
    if theme::ascii() {
        BorderType::Plain
    } else {
        BorderType::Rounded
    }
}

/// A single pane. One border, no nesting, one cell of horizontal padding.
pub fn panel(title: impl Into<String>, focused: bool) -> Block<'static> {
    let title = title.into();
    let style = if focused {
        Theme::title()
    } else {
        Theme::muted()
    };
    Block::new()
        .borders(Borders::ALL)
        .border_type(border_type())
        .border_style(if focused {
            Theme::focused_border()
        } else {
            Theme::border()
        })
        .padding(Padding::horizontal(1))
        .title_top(Line::from(Span::styled(title, style)))
}

/// A pane whose title bar carries a right-aligned count or telemetry.
pub fn panel_counted(
    title: impl Into<String>,
    right: impl Into<String>,
    focused: bool,
) -> Block<'static> {
    let right = right.into();
    let block = panel(title, focused);
    if right.is_empty() {
        return block;
    }
    // One trailing cell so the count never touches the corner glyph.
    block.title_top(
        Line::from(Span::styled(format!("{right} "), Theme::muted())).alignment(Alignment::Right),
    )
}

fn key_span(key: &str) -> Span<'static> {
    Span::styled(format!(" {key} "), Theme::accent())
}

fn label_span(label: &str) -> Span<'static> {
    Span::styled(label.to_string(), Theme::muted())
}

fn hint_width(hints: &[(&str, &str)]) -> usize {
    hints
        .iter()
        .map(|(key, label)| key.chars().count() + label.chars().count() + 3)
        .sum::<usize>()
        + hints.len().saturating_sub(1) * 3
}

/// Footer hint strip: `key action · key action · …`.
///
/// Hints are ordered most-useful first with `?` last. When the terminal is too
/// narrow, middle hints are dropped before the help key, so the full keymap is
/// always one keypress away.
pub fn hints(hints: &[(&str, &str)], area: Rect, frame: &mut Frame<'_>) {
    let mut visible: Vec<(&str, &str)> = hints.to_vec();
    let width = area.width as usize;
    while hint_width(&visible) > width && visible.len() > 2 {
        visible.remove(visible.len() - 2);
    }
    let separator = if theme::ascii() { " |" } else { " ·" };
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (index, (key, label)) in visible.iter().enumerate() {
        if index > 0 {
            spans.push(Span::styled(separator, Theme::muted()));
        }
        spans.push(key_span(key));
        spans.push(label_span(label));
    }
    frame.render_widget(Line::from(spans), area);
}

/// `✓ Saved`, `! Offline`, `✗ Resolve failed` — the kind survives `NO_COLOR`.
pub fn message(level: Level, text: &str) -> Line<'static> {
    let symbol = match level {
        Level::Info => "›",
        Level::Success => "✓",
        Level::Warn => "!",
        Level::Error => "✗",
    };
    let symbol = if theme::ascii() {
        match level {
            Level::Info => ">",
            Level::Success => "+",
            Level::Warn => "!",
            Level::Error => "x",
        }
    } else {
        symbol
    };
    Line::from(vec![
        Span::styled(format!(" {symbol} "), Theme::level(level)),
        Span::styled(text.to_string(), Theme::level(level)),
    ])
}

/// Visible slice `[start, end)` that keeps `selected` in view.
pub fn window(selected: usize, len: usize, height: usize) -> (usize, usize) {
    if len == 0 || height == 0 {
        return (0, 0);
    }
    let height = height.min(len);
    if len <= height {
        return (0, len);
    }
    let third = height / 3;
    let start = selected.saturating_sub(third).min(len - height);
    (start, start + height)
}

const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const ASCII_SPINNER: [&str; 4] = ["|", "/", "-", "\\"];

/// Braille spinner frame for indeterminate work; ASCII when requested.
pub fn spinner(tick: u64) -> &'static str {
    if theme::ascii() {
        ASCII_SPINNER[(tick as usize / 2) % ASCII_SPINNER.len()]
    } else {
        SPINNER[(tick as usize / 2) % SPINNER.len()]
    }
}

/// Fill bar sized to `width` cells, with an ASCII fallback and sub-cell steps.
pub fn bar(percent: Option<f64>, width: usize) -> String {
    let width = width.max(1);
    let Some(percent) = percent else {
        return if theme::ascii() {
            "-".repeat(width)
        } else {
            "░".repeat(width)
        };
    };
    let filled = ((percent / 100.0) * width as f64).round() as usize;
    let filled = filled.min(width);
    if theme::ascii() {
        format!("{}{}", "#".repeat(filled), "-".repeat(width - filled))
    } else {
        format!("{}{}", "█".repeat(filled), "░".repeat(width - filled))
    }
}

/// Download row columns, width-aware.
pub fn download_columns(
    row: &tsuki_core::downloader::DownloadSnapshot,
    width: usize,
) -> Line<'static> {
    let percent = format::percent(row.downloaded_bytes, row.total_bytes);
    let bar_width = if width >= 100 {
        18
    } else if width >= 80 {
        12
    } else {
        8
    };
    let eta = format::eta(row.eta_sec);
    let speed = format::speed(row.speed_bps);
    let title_width = width.saturating_sub(bar_width + 46).max(12);
    let mut spans = vec![
        Span::styled(format!("{:>4} ", row.episode_id), Theme::muted()),
        Span::styled(
            format::pad(&format::truncate(&row.title, title_width), title_width),
            Theme::text(),
        ),
        Span::raw(" "),
        Span::styled(bar(percent, bar_width), Theme::state(&row.state)),
        Span::raw(" "),
        Span::styled(
            percent.map_or_else(|| "  ?%".to_string(), |value| format!("{value:>3.0}%")),
            Theme::text(),
        ),
        Span::raw("  "),
        Span::styled(
            format::pad(&display_state(&row.state), 11),
            Theme::state(&row.state),
        ),
        Span::styled(format!("{:>10}", speed), Theme::muted()),
        Span::styled(format!("{:>9}", eta), Theme::muted()),
    ];
    if width < 72 {
        // Narrow: keep the two things a user acts on, drop the rest.
        spans = vec![
            Span::styled(format!("{:>4} ", row.episode_id), Theme::muted()),
            Span::styled(
                format::pad(&format::truncate(&row.title, title_width), title_width),
                Theme::text(),
            ),
            Span::raw(" "),
            Span::styled(bar(percent, 8), Theme::state(&row.state)),
            Span::styled(
                format!(" {}", display_state(&row.state)),
                Theme::state(&row.state),
            ),
        ];
    }
    Line::from(spans)
}

/// Title-case a state token for display.
pub fn display_state(state: &str) -> String {
    match state {
        "not_started" => "Not started".to_string(),
        "downloading" => "Downloading".to_string(),
        "resolving" => "Resolving".to_string(),
        "retrying" => "Retrying".to_string(),
        "queued" => "Queued".to_string(),
        "paused" => "Paused".to_string(),
        "done" => "Done".to_string(),
        "failed" => "Failed".to_string(),
        "cancelled" => "Cancelled".to_string(),
        "ready" => "Ready".to_string(),
        "downloaded" => "Downloaded".to_string(),
        "ongoing" => "Ongoing".to_string(),
        "completed" => "Completed".to_string(),
        "upcoming" => "Upcoming".to_string(),
        "hiatus" => "Hiatus".to_string(),
        other => other.replace('_', " "),
    }
}

//! Semantic styles for the terminal UI.
//!
//! Every screen names a *role* (`title`, `muted`, `state`, …), never a colour.
//! The palette resolves those roles to the user's 16 ANSI colours, so the app
//! follows the terminal theme instead of fighting it. `NO_COLOR` and
//! `TSUKI_ASCII` are honoured globally: meaning is always carried by words and
//! modifiers (bold, reverse, dim) first, colour only reinforces it.

use std::sync::OnceLock;

use ratatui::style::{Color, Modifier, Style};

struct Flags {
    color: bool,
    ascii: bool,
}

static FLAGS: OnceLock<Flags> = OnceLock::new();

fn env_set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

fn flags() -> &'static Flags {
    FLAGS.get_or_init(|| Flags {
        color: !env_set("NO_COLOR") && std::env::var("TERM").map_or(true, |term| term != "dumb"),
        ascii: env_set("TSUKI_ASCII"),
    })
}

/// Resolve the environment once, before the first frame.
pub fn init() {
    let _ = flags();
}

/// True when Unicode borders and block characters should be replaced.
pub fn ascii() -> bool {
    flags().ascii
}

fn color() -> bool {
    flags().color
}

fn fg(colour: Color) -> Style {
    if color() {
        Style::new().fg(colour)
    } else {
        Style::new()
    }
}

pub struct Theme;

impl Theme {
    pub const ACCENT: Color = Color::Cyan;
    pub const GOOD: Color = Color::Green;
    pub const BAD: Color = Color::Red;
    pub const WARN: Color = Color::Yellow;
    pub const INFO: Color = Color::Blue;
    pub const MUTED: Color = Color::DarkGray;

    /// Brand / focused headings.
    pub fn title() -> Style {
        fg(Self::ACCENT).add_modifier(Modifier::BOLD)
    }

    /// Primary text. `Reset` keeps the user's own foreground colour.
    pub fn text() -> Style {
        if color() {
            Style::new().fg(Color::Reset)
        } else {
            Style::new()
        }
    }

    /// Secondary text: metadata, timestamps, inactive tabs.
    pub fn muted() -> Style {
        fg(Self::MUTED).add_modifier(Modifier::DIM)
    }

    pub fn accent() -> Style {
        fg(Self::ACCENT)
    }

    pub fn info() -> Style {
        fg(Self::INFO)
    }

    pub fn good() -> Style {
        fg(Self::GOOD)
    }

    pub fn warn() -> Style {
        fg(Self::WARN)
    }

    pub fn bad() -> Style {
        fg(Self::BAD)
    }

    /// The current row. Reverse video is the canonical selection signal and
    /// survives monochrome terminals, so it is never colour-only.
    pub fn selected() -> Style {
        Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
    }

    pub fn border() -> Style {
        Style::new().add_modifier(Modifier::DIM)
    }

    pub fn focused_border() -> Style {
        if color() {
            Style::new().fg(Self::ACCENT)
        } else {
            Style::new().add_modifier(Modifier::BOLD)
        }
    }

    /// Colour for an episode / download state string. Callers always render the
    /// state word next to it, so the colour is reinforcement, not the meaning.
    pub fn state(state: &str) -> Style {
        match state {
            "downloaded" | "done" => Self::good(),
            "failed" | "error" | "cancelled" => Self::bad(),
            "queued" | "paused" | "retrying" | "resolving" | "not_started" => Self::warn(),
            "downloading" | "ready" => Self::accent(),
            _ => Self::muted(),
        }
    }

    /// Colour for a toast kind; `Level` lives in `events`.
    pub fn level(level: crate::events::Level) -> Style {
        match level {
            crate::events::Level::Info => Self::info(),
            crate::events::Level::Success => Self::good(),
            crate::events::Level::Warn => Self::warn(),
            crate::events::Level::Error => Self::bad(),
        }
    }
}

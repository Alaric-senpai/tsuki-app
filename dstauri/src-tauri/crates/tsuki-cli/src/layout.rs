//! One source of truth for where things are on screen.
//!
//! Rendering and mouse hit-testing both read the rects computed here, so a
//! click can never land somewhere the frame did not draw. Screens record the
//! rows they actually painted into [`Geometry`]; the event loop only ever
//! consults that record.

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::widgets::Block;

use crate::app::Screen;

/// Left navigation rail. Wide enough for the longest label plus a count.
pub const RAIL_WIDTH: u16 = 20;
/// Contextual inspector (details, or the append chooser).
pub const INSPECTOR_WIDTH: u16 = 34;
/// Below this the inspector would squeeze the list past usefulness.
pub const INSPECTOR_MIN_WIDTH: u16 = 120;
/// Below this the rail collapses into a one-row tab strip.
pub const RAIL_MIN_WIDTH: u16 = 96;
/// The honest floor: below this we say so instead of drawing a broken frame.
pub const MIN_WIDTH: u16 = 60;
pub const MIN_HEIGHT: u16 = 16;

/// Where the shell put its pieces this frame.
#[derive(Debug, Clone)]
pub struct Shell {
    pub brand: Rect,
    pub rule: Rect,
    /// Rail (vertical) or tab strip (horizontal).
    pub nav: Rect,
    /// One clickable rect per screen, in `Screen::ALL` order.
    pub nav_items: Vec<(Screen, Rect)>,
    pub rail: bool,
    /// Main content; the inspector is carved out of it when there is room.
    pub body: Rect,
    pub inspector: Option<Rect>,
    pub status: Rect,
    pub footer: Rect,
}

pub fn shell(area: Rect) -> Shell {
    let [brand, rule, rest] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
    ])
    .areas(area);

    let [middle, status, footer] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(rest);

    let rail = area.width >= RAIL_MIN_WIDTH;
    let (nav, mut body) = if rail {
        let [nav, body] =
            Layout::horizontal([Constraint::Length(RAIL_WIDTH), Constraint::Fill(1)]).areas(middle);
        (nav, body)
    } else {
        let [nav, body] =
            Layout::vertical([Constraint::Length(1), Constraint::Fill(1)]).areas(middle);
        (nav, body)
    };

    let inspector = if area.width >= INSPECTOR_MIN_WIDTH {
        let [content, inspector] =
            Layout::horizontal([Constraint::Fill(1), Constraint::Length(INSPECTOR_WIDTH)])
                .areas(body);
        body = content;
        Some(inspector)
    } else {
        None
    };

    let nav_items = nav_items(nav, rail);

    Shell {
        brand,
        rule,
        nav,
        nav_items,
        rail,
        body,
        inspector,
        status,
        footer,
    }
}

/// Split the navigation strip into per-screen rects.
///
/// Rail mode is one row per screen, top-aligned. Strip mode divides the width
/// evenly so every screen keeps a target even at the 60-column floor.
fn nav_items(nav: Rect, rail: bool) -> Vec<(Screen, Rect)> {
    let mut items = Vec::with_capacity(Screen::ALL.len());
    if rail {
        for (index, screen) in Screen::ALL.iter().enumerate() {
            let y = nav.y + index as u16;
            if y >= nav.bottom() {
                break;
            }
            items.push((*screen, Rect::new(nav.x, y, nav.width, 1)));
        }
        return items;
    }

    let count = Screen::ALL.len() as u16;
    if count == 0 {
        return items;
    }
    let base = nav.width / count;
    let extra = nav.width % count;
    let mut x = nav.x;
    for (index, screen) in Screen::ALL.iter().enumerate() {
        let width = base + u16::from((index as u16) < extra);
        if width == 0 || x >= nav.right() {
            break;
        }
        let width = width.min(nav.right().saturating_sub(x));
        items.push((*screen, Rect::new(x, nav.y, width, 1)));
        x += width;
    }
    items
}

/// A vertical run of clickable rows, as painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rows {
    pub area: Rect,
    /// Index of the first visible row (the scroll window start).
    pub offset: usize,
    /// Total rows in the underlying list, not just the visible slice.
    pub len: usize,
}

impl Rows {
    pub fn new(area: Rect, offset: usize, len: usize) -> Self {
        Self { area, offset, len }
    }

    pub fn contains(&self, column: u16, row: u16) -> bool {
        column >= self.area.x
            && column < self.area.right()
            && row >= self.area.y
            && row < self.area.bottom()
    }

    /// The list index under a click, or `None` on empty space.
    pub fn index_at(&self, column: u16, row: u16) -> Option<usize> {
        if self.len == 0 || !self.contains(column, row) {
            return None;
        }
        let index = self.offset + usize::from(row - self.area.y);
        (index < self.len).then_some(index)
    }
}

/// Row area of a bordered panel whose first inner row is a column header.
pub fn table_rows(block: &Block<'_>, area: Rect, offset: usize, len: usize) -> Rows {
    let inner = block.inner(area);
    let area = Rect {
        x: inner.x,
        y: inner.y.saturating_add(1),
        width: inner.width,
        height: inner.height.saturating_sub(1),
    };
    Rows::new(area, offset, len)
}

/// Row area of a bordered panel with no header row.
pub fn list_rows(block: &Block<'_>, area: Rect, offset: usize, len: usize) -> Rows {
    Rows::new(block.inner(area), offset, len)
}

/// Everything the pointer may hit this frame. Recorded by the renderer.
#[derive(Debug, Clone, Default)]
pub struct Geometry {
    pub nav: Vec<(Screen, Rect)>,
    /// The focused list's rows.
    pub rows: Option<Rows>,
    /// The append chooser's rows, when it is open.
    pub chooser: Option<Rows>,
    /// `(is_confirm, rect)` for the two confirm buttons.
    pub confirm: Vec<(bool, Rect)>,
    pub help: Option<Rect>,
}

pub fn contains(rect: Rect, column: u16, row: u16) -> bool {
    column >= rect.x && column < rect.right() && row >= rect.y && row < rect.bottom()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_map_clicks_to_visible_items() {
        let rows = Rows::new(Rect::new(2, 5, 10, 3), 7, 20);
        assert_eq!(rows.index_at(3, 5), Some(7));
        assert_eq!(rows.index_at(3, 7), Some(9));
        assert_eq!(rows.index_at(3, 8), None);
        assert_eq!(rows.index_at(1, 5), None);
        assert_eq!(rows.index_at(12, 5), None);
    }

    #[test]
    fn rows_never_return_past_the_end() {
        let rows = Rows::new(Rect::new(0, 0, 10, 4), 18, 20);
        assert_eq!(rows.index_at(0, 0), Some(18));
        assert_eq!(rows.index_at(0, 1), Some(19));
        assert_eq!(rows.index_at(0, 2), None);
    }

    #[test]
    fn shell_uses_rail_when_wide_and_tabs_when_narrow() {
        let wide = shell(Rect::new(0, 0, 140, 40));
        assert!(wide.rail);
        assert_eq!(wide.nav.width, RAIL_WIDTH);
        assert_eq!(wide.inspector.map(|rect| rect.width), Some(INSPECTOR_WIDTH));

        let medium = shell(Rect::new(0, 0, 100, 40));
        assert!(medium.rail);
        assert!(medium.inspector.is_none());

        let narrow = shell(Rect::new(0, 0, 80, 24));
        assert!(!narrow.rail);
        assert_eq!(narrow.nav.height, 1);
        assert!(narrow.inspector.is_none());
    }

    #[test]
    fn every_screen_keeps_a_target_at_the_floor() {
        let narrow = shell(Rect::new(0, 0, MIN_WIDTH, MIN_HEIGHT));
        assert_eq!(narrow.nav_items.len(), Screen::ALL.len());
        for (_, rect) in &narrow.nav_items {
            assert!(rect.right() <= narrow.nav.right());
            assert_eq!(rect.y, narrow.nav.y);
            assert!(rect.width > 0);
        }
    }

    #[test]
    fn shell_bands_do_not_overlap() {
        let shell = shell(Rect::new(0, 0, 140, 40));
        assert!(shell.brand.bottom() <= shell.rule.y);
        assert!(shell.rule.bottom() <= shell.nav.y);
        assert!(shell.nav.bottom() <= shell.status.y);
        assert!(shell.status.bottom() <= shell.footer.y);
        assert_eq!(shell.footer.height, 1);
    }
}

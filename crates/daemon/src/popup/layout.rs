//! Popup geometry in device-independent pixels, plus screen placement.

use super::model::Remember;

pub const WIDTH: f32 = 340.0;
pub const PADDING: f32 = 6.0;
pub const HEADER: f32 = 52.0;
pub const ROW: f32 = 40.0;
pub const FOOTER: f32 = 42.0;
pub const MAX_ROWS: usize = 9;
const CHIP_GAP: f32 = 6.0;
const CHIP_INSET: f32 = 8.0;
/// Room for "Always for" in front of the first chip.
const FOOTER_LABEL: f32 = 74.0;
const SITE_CHIP: f32 = 62.0;
const APP_CHIP: f32 = 62.0;
const PRIVATE_CHIP: f32 = 62.0;
const COPY_CHIP: f32 = 70.0;
const CURSOR_GAP: i32 = 14;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn inset(&self, dx: f32, dy: f32) -> Self {
        Self {
            left: self.left + dx,
            top: self.top + dy,
            right: self.right - dx,
            bottom: self.bottom - dy,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Row(usize),
    Remember(Remember),
    Private,
    Copy,
    Nothing,
}

/// Sized from the unfiltered list so it does not jump while filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    slots: usize,
}

impl Layout {
    pub fn new(items: usize) -> Self {
        Self {
            slots: items.clamp(1, MAX_ROWS),
        }
    }

    pub fn height(self) -> f32 {
        HEADER + self.slots as f32 * ROW + PADDING + FOOTER
    }

    /// First row shown so that `selected` stays visible.
    pub fn scroll(self, selected: usize) -> usize {
        (selected + 1).saturating_sub(self.slots)
    }

    pub fn slots(self) -> usize {
        self.slots
    }

    pub fn slot(self, slot: usize) -> Rect {
        let top = HEADER + slot as f32 * ROW;
        Rect {
            left: PADDING,
            top,
            right: WIDTH - PADDING,
            bottom: top + ROW,
        }
    }

    pub fn footer(self) -> Rect {
        Rect {
            left: 0.0,
            top: self.height() - FOOTER,
            right: WIDTH,
            bottom: self.height(),
        }
    }

    pub fn footer_label(self) -> Rect {
        let f = self.footer();
        Rect {
            left: 16.0,
            right: CHIP_INSET + FOOTER_LABEL,
            ..f
        }
    }

    pub fn chip(self, which: Remember) -> Rect {
        let f = self.footer().inset(CHIP_INSET, CHIP_INSET);
        let site = f.left + FOOTER_LABEL;
        let (left, width) = match which {
            Remember::App => (site + SITE_CHIP + CHIP_GAP, APP_CHIP),
            _ => (site, SITE_CHIP),
        };
        Rect {
            left,
            right: left + width,
            ..f
        }
    }

    pub fn private_chip(self) -> Rect {
        let f = self.footer().inset(CHIP_INSET, CHIP_INSET);
        Rect {
            left: f.right - PRIVATE_CHIP,
            ..f
        }
    }

    pub fn copy_chip(self) -> Rect {
        Rect {
            left: WIDTH - PADDING - 4.0 - COPY_CHIP,
            top: 14.0,
            right: WIDTH - PADDING - 4.0,
            bottom: 38.0,
        }
    }

    pub fn hit(self, x: f32, y: f32, selected: usize, rows: usize) -> Hit {
        for which in [Remember::Domain, Remember::App] {
            if self.chip(which).contains(x, y) {
                return Hit::Remember(which);
            }
        }
        if self.private_chip().contains(x, y) {
            return Hit::Private;
        }
        if self.copy_chip().contains(x, y) {
            return Hit::Copy;
        }
        let first = self.scroll(selected);
        (0..self.slots)
            .find(|&s| self.slot(s).contains(x, y))
            .map(|s| first + s)
            .filter(|&row| row < rows)
            .map_or(Hit::Nothing, Hit::Row)
    }
}

/// Work area of a monitor in pixels.
#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Centred below the cursor, above it if there is no room, always on screen.
pub fn place(cursor: (i32, i32), size: (i32, i32), area: Area) -> (i32, i32) {
    let x = cursor.0 - size.0 / 2;
    let below = cursor.1 + CURSOR_GAP;
    let above = cursor.1 - CURSOR_GAP - size.1;
    let y = if below + size.1 <= area.bottom || above < area.top {
        below
    } else {
        above
    };
    // `max` last: on a screen smaller than the popup its top left stays visible.
    (
        x.min(area.right - size.0).max(area.left),
        y.min(area.bottom - size.1).max(area.top),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Area = Area {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1032,
    };
    const ABOVE: Area = Area {
        left: -315,
        top: -1080,
        right: 2245,
        bottom: -48,
    };

    #[test]
    fn placement() {
        let size = (340, 400);
        assert_eq!(place((960, 300), size, MAIN), (790, 314));
        assert_eq!(place((960, 900), size, MAIN), (790, 486));
        assert_eq!(place((0, 0), size, MAIN), (0, 14));
        assert_eq!(place((1919, 1079), size, MAIN), (1580, 632));
        assert_eq!(place((-315, -1080), size, ABOVE), (-315, -1066));
        assert_eq!(place((2240, -60), size, ABOVE), (1905, -474));
    }

    #[test]
    fn placement_never_leaves_the_work_area() {
        for area in [MAIN, ABOVE] {
            for x in (area.left..area.right).step_by(97) {
                for y in (area.top..area.bottom + 48).step_by(61) {
                    let (px, py) = place((x, y), (340, 458), area);
                    assert!(px >= area.left && px + 340 <= area.right);
                    assert!(py >= area.top && py + 458 <= area.bottom);
                }
            }
        }
    }

    #[test]
    fn hits_follow_scrolling() {
        let l = Layout::new(12);
        let y = HEADER + 1.0;
        assert_eq!(l.hit(50.0, y, 0, 12), Hit::Row(0));
        assert_eq!(l.hit(50.0, y, 11, 12), Hit::Row(3));
        assert_eq!(l.hit(50.0, y + ROW, 0, 1), Hit::Nothing);
        assert_eq!(l.hit(50.0, 5.0, 0, 12), Hit::Nothing);
        let foot = l.height() - FOOTER / 2.0;
        assert_eq!(l.hit(20.0, foot, 0, 12), Hit::Nothing);
        assert_eq!(l.hit(90.0, foot, 0, 12), Hit::Remember(Remember::Domain));
        assert_eq!(l.hit(170.0, foot, 0, 12), Hit::Remember(Remember::App));
        assert_eq!(l.hit(300.0, foot, 0, 12), Hit::Private);
        assert_eq!(l.hit(300.0, 26.0, 0, 12), Hit::Copy);
    }
}

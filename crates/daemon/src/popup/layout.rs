//! Popup geometry in device-independent pixels, plus screen placement.

use betterlink_core::i18n::tr;

use super::model::{Button, Face, Model, Remember};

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
const CODE_CHIP: f32 = 34.0;
const BUTTON: f32 = 62.0;
/// At the size of the chips, rounded up. Measuring would need the fonts here.
const LETTER: f32 = 6.7;
const WIDE_LETTER: f32 = 12.0;
const CHIP_PADDING: f32 = 14.0;
/// Chinese and Japanese begin here.
const FIRST_WIDE: char = '\u{2e80}';
/// Side of the white square with the QR code.
const CODE: f32 = 248.0;
const CAPTION: f32 = 32.0;
const CURSOR_GAP: i32 = 14;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Room for a text on one chip, and never less than English gets.
fn room(text: &str, least: f32) -> f32 {
    let width = |c| if c < FIRST_WIDE { LETTER } else { WIDE_LETTER };
    least.max(text.chars().map(width).sum::<f32>() + CHIP_PADDING)
}

fn footer_label_width() -> f32 {
    room(tr("Always for"), FOOTER_LABEL)
}

fn button_width() -> f32 {
    room(Button::Close.label(), BUTTON).max(room(Button::Back.label(), BUTTON))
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
    Code,
    /// Index into `Model::buttons`.
    Button(usize),
    Nothing,
}

/// Sized from the unfiltered list so it does not jump while filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    slots: usize,
    face: Face,
    buttons: usize,
}

impl Layout {
    fn new(items: usize) -> Self {
        Self {
            slots: items.clamp(1, MAX_ROWS),
            face: Face::List,
            buttons: 0,
        }
    }

    pub fn of(model: &Model) -> Self {
        Self::new(model.len()).fitted_to(model)
    }

    /// For what the popup shows now, with as many rows as before.
    pub fn fitted_to(self, model: &Model) -> Self {
        Self {
            face: model.face(),
            buttons: model.buttons().len(),
            ..self
        }
    }

    pub fn height(self) -> f32 {
        let body = match self.face {
            Face::List => self.slots as f32 * ROW + PADDING,
            // Its only button is beside the text.
            Face::Note if self.buttons < 2 => return HEADER,
            Face::Note => self.buttons as f32 * ROW + PADDING,
            Face::Code => CODE + CAPTION,
        };
        HEADER + body + FOOTER
    }

    pub fn code(self) -> Rect {
        let left = (WIDTH - CODE) / 2.0;
        Rect {
            left,
            top: HEADER,
            right: left + CODE,
            bottom: HEADER + CODE,
        }
    }

    pub fn caption(self) -> Rect {
        Rect {
            left: PADDING,
            top: HEADER + CODE,
            right: WIDTH - PADDING,
            bottom: HEADER + CODE + CAPTION,
        }
    }

    /// Below a code the first one is on the right. A message has rows like the
    /// list, or a single chip.
    pub fn button(self, index: usize) -> Rect {
        if self.face == Face::Note {
            return if self.buttons < 2 {
                self.copy_chip()
            } else {
                self.slot(index)
            };
        }
        let f = self.footer().inset(CHIP_INSET, CHIP_INSET);
        let width = button_width();
        let right = f.right - index as f32 * (width + CHIP_GAP);
        Rect {
            left: right - width,
            right,
            ..f
        }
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
            right: CHIP_INSET + footer_label_width(),
            ..f
        }
    }

    pub fn chip(self, which: Remember) -> Rect {
        let f = self.footer().inset(CHIP_INSET, CHIP_INSET);
        let site = f.left + footer_label_width();
        let site_width = room(tr("this site"), SITE_CHIP);
        let (left, width) = match which {
            Remember::App => (site + site_width + CHIP_GAP, room(tr("this app"), APP_CHIP)),
            _ => (site, site_width),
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
            left: f.right - room(tr("Private"), PRIVATE_CHIP),
            ..f
        }
    }

    pub fn copy_chip(self) -> Rect {
        let width = room(tr("Copy link"), COPY_CHIP).max(room(tr("Copied"), COPY_CHIP));
        Rect {
            left: WIDTH - PADDING - 4.0 - width,
            top: 14.0,
            right: WIDTH - PADDING - 4.0,
            bottom: 38.0,
        }
    }

    pub fn code_chip(self) -> Rect {
        let copy = self.copy_chip();
        Rect {
            left: copy.left - CHIP_GAP - CODE_CHIP,
            right: copy.left - CHIP_GAP,
            ..copy
        }
    }

    pub fn hit(self, x: f32, y: f32, selected: usize, rows: usize) -> Hit {
        let button = (0..self.buttons).find(|&i| self.button(i).contains(x, y));
        if let Some(i) = button {
            return Hit::Button(i);
        }
        if self.face == Face::Note {
            return Hit::Nothing;
        }
        if self.copy_chip().contains(x, y) {
            return Hit::Copy;
        }
        if self.code_chip().contains(x, y) {
            return Hit::Code;
        }
        if self.face == Face::Code {
            return Hit::Nothing;
        }
        for which in [Remember::Domain, Remember::App] {
            if self.chip(which).contains(x, y) {
                return Hit::Remember(which);
            }
        }
        if self.private_chip().contains(x, y) {
            return Hit::Private;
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
    keep_inside((x, y), size, area)
}

/// The nearest place to `corner` where all of it is on screen.
pub fn keep_inside(corner: (i32, i32), size: (i32, i32), area: Area) -> (i32, i32) {
    // `max` last: on a screen smaller than the popup its top left stays visible.
    (
        corner.0.min(area.right - size.0).max(area.left),
        corner.1.min(area.bottom - size.1).max(area.top),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use betterlink_core::i18n;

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

    /// Everything in the footer, in every language.
    #[test]
    fn the_footer_has_room_for_every_language() {
        let l = Layout::new(3);
        for code in i18n::codes() {
            i18n::in_language(code, || {
                let (app, private) = (l.chip(Remember::App), l.private_chip());
                let is_free = l.footer_label().right <= l.chip(Remember::Domain).left;
                assert!(
                    is_free && app.right < private.left,
                    "{code}: {app:?} {private:?}"
                );
                // The other half is for the address.
                assert!(l.code_chip().left > WIDTH / 2.0, "{code}");
            });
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
        assert_eq!(l.hit(240.0, 26.0, 0, 12), Hit::Code);
    }

    #[test]
    fn a_message_has_rows_or_a_single_chip() {
        let with = |buttons| Layout {
            face: Face::Note,
            buttons,
            ..Layout::new(3)
        };
        // As tall as a list with two browsers.
        let l = with(2);
        assert_eq!(l.height(), Layout::new(2).height());
        assert_eq!(l.hit(50.0, HEADER + 1.0, 0, 3), Hit::Button(0));
        assert_eq!(l.hit(50.0, HEADER + ROW + 1.0, 0, 3), Hit::Button(1));
        assert_eq!(l.hit(300.0, 26.0, 0, 3), Hit::Nothing);
        assert_eq!(l.hit(300.0, l.height() - 9.0, 0, 3), Hit::Nothing);
        let l = with(1);
        assert_eq!(l.height(), HEADER);
        assert_eq!(l.hit(300.0, 26.0, 0, 3), Hit::Button(0));
        assert_eq!(l.hit(50.0, 26.0, 0, 3), Hit::Nothing);
    }

    #[test]
    fn other_faces_have_buttons_instead_of_the_list() {
        let with = |face| Layout {
            face,
            buttons: 2,
            ..Layout::new(3)
        };
        let l = with(Face::Code);
        let foot = l.height() - FOOTER / 2.0;
        assert_eq!(l.hit(300.0, foot, 0, 3), Hit::Button(0));
        assert_eq!(l.hit(240.0, foot, 0, 3), Hit::Button(1));
        assert_eq!(l.hit(90.0, foot, 0, 3), Hit::Nothing);
        assert_eq!(l.hit(50.0, HEADER + 1.0, 0, 3), Hit::Nothing);
        assert_eq!(l.hit(300.0, 26.0, 0, 3), Hit::Copy);
        // A code at the bottom of the screen moves up as far as it has to.
        let size = (340, with(Face::Code).height() as i32);
        assert_eq!(keep_inside((5, 900), size, MAIN), (5, 1032 - size.1));
        assert_eq!(keep_inside((5, 100), size, MAIN), (5, 100));
    }
}

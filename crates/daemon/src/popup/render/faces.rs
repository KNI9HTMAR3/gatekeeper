//! What the popup shows instead of its list: a QR code or a short message.

use betterlink_core::i18n::tr;
use windows::Win32::Graphics::Gdi::{PatBlt, BLACKNESS, HDC};

use super::{to_px, Line, Palette, Rect, Renderer, Result, View};
use super::{EDGE, HEADER, ICON, ROW_RADIUS, WIDTH};
use crate::{app::Cause, popup::model::Button};

const PAPER: u32 = 0xffffff;
/// Light squares that must surround a code, on both sides together.
const MARGIN: usize = 8;
/// Beside the name of a space that was turned on.
const SPACE_SIGN: Rect = Rect {
    left: 12.0,
    top: 11.0,
    right: 42.0,
    bottom: 41.0,
};

impl Renderer {
    pub(super) fn draw_code_face(&self, view: &View) -> Result<()> {
        let (model, layout, colors) = (view.model, view.layout, view.colors);
        let caption = if model.code.is_some() {
            // Also on dark: many cameras cannot read light on dark.
            self.fill(layout.code(), ROW_RADIUS, PAPER);
            tr("Scan it with your phone's camera")
        } else {
            let area = layout.code();
            let text = tr("This link is too long for a QR code.");
            self.text(text, &self.fonts.centered, area, colors.muted)?;
            ""
        };
        self.text(caption, &self.fonts.key, layout.caption(), colors.muted)?;
        self.draw_buttons(view)
    }

    /// The dark squares, each a whole number of pixels, so that none is blurred.
    pub(super) fn draw_code(&self, dc: HDC, view: &View) {
        let Some(code) = &view.model.code else {
            return;
        };
        let paper = view.layout.code();
        let px = |dip| to_px(dip, view.dpi);
        let room = px(paper.right) - px(paper.left);
        let square = room / (code.side() + MARGIN) as i32;
        let inset = (room - square * code.side() as i32) / 2;
        let (left, top) = (px(paper.left) + inset, px(paper.top) + inset);
        for (row, start, length) in code.runs() {
            let (x, y) = (left + start as i32 * square, top + row as i32 * square);
            // SAFETY: a valid device context. A failure would only leave a gap.
            let _ = unsafe { PatBlt(dc, x, y, length as i32 * square, square, BLACKNESS) };
        }
    }

    /// Marks a blocked link, or closes a message without choices. Returns where
    /// the text beside it begins and ends.
    pub(super) fn draw_note_sign(&self, view: &View) -> Result<(f32, f32)> {
        let (layout, colors) = (view.layout, view.colors);
        if view.model.cause == Cause::Blocked {
            self.no_entry(EDGE, HEADER / 2.0, colors);
            return Ok((EDGE + ICON + 10.0, WIDTH - EDGE));
        }
        if view.model.cause == Cause::Switched {
            self.draw_badge(view, SPACE_SIGN)?;
            return Ok((SPACE_SIGN.right + 12.0, WIDTH - EDGE));
        }
        let chip = layout.button(0);
        self.chip(tr("Close"), chip, false, true, colors)?;
        Ok((EDGE, chip.left - 10.0))
    }

    /// The choices look like the rows of the list.
    pub(super) fn draw_note_face(&self, view: &View) -> Result<()> {
        let (model, layout, colors) = (view.model, view.layout, view.colors);
        if model.buttons().len() < 2 {
            return Ok(());
        }
        for (i, button) in model.buttons().iter().enumerate() {
            let is_close = *button == Button::Close;
            let line = Line {
                sign: Some(if is_close { "×" } else { "→" }),
                label: button.label(),
                key: is_close.then_some("Esc"),
                is_selected: i == model.button,
            };
            self.draw_line(&line, layout.button(i), colors)?;
        }
        self.fill(layout.footer(), 0.0, colors.footer);
        let area = layout.footer().inset(EDGE, 0.0);
        self.text(&model.note, &self.fonts.small, area, colors.muted)
    }

    /// The icon of the space on its colour.
    fn draw_badge(&self, view: &View, at: Rect) -> Result<()> {
        let space = &view.model.space;
        self.fill(at, ROW_RADIUS, space.color);
        let glyph = space.glyph.to_string();
        self.text(&glyph, &self.fonts.symbol, at, view.colors.on_accent)
    }

    fn no_entry(&self, left: f32, middle: f32, colors: &Palette) {
        let sign = Rect {
            left,
            top: middle - ICON / 2.0,
            right: left + ICON,
            bottom: middle + ICON / 2.0,
        };
        self.fill(sign, ICON / 2.0, colors.danger);
        self.fill(sign.inset(4.5, 8.5), 1.0, colors.background);
    }

    fn draw_buttons(&self, view: &View) -> Result<()> {
        let (model, layout, colors) = (view.model, view.layout, view.colors);
        self.fill(layout.footer(), 0.0, colors.footer);
        for (i, button) in model.buttons().iter().enumerate() {
            let at = layout.button(i);
            if i == model.button {
                self.fill(at, ROW_RADIUS, colors.selected);
            }
            self.chip(button.label(), at, false, true, colors)?;
        }
        Ok(())
    }
}

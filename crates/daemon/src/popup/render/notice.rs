//! How the notice after a rule opened a link looks.

use betterlink_core::i18n::tr;
use windows::Win32::{
    Graphics::Gdi::HDC,
    UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL},
};

use super::{to_px, Rect, Renderer, Result, ICON, ROW_RADIUS, WIDTH};
use crate::popup::notice::{footer, icon_corner, line, Choice, Sight, HEIGHT};

impl Renderer {
    pub fn paint_notice(&mut self, window_dc: Option<HDC>, sight: &Sight) -> Result<()> {
        let size = (WIDTH, HEIGHT);
        self.compose(
            window_dc,
            size,
            sight.dpi,
            sight.colors,
            |this| this.draw_notice(sight),
            |this, dc| this.draw_notice_icon(dc, sight),
        )
    }

    fn draw_notice(&self, sight: &Sight) -> Result<()> {
        let colors = sight.colors;
        let (left, top) = icon_corner();
        if self.icon(sight.icon, sight.dpi).is_none() {
            let tile = Rect {
                left,
                top,
                right: left + ICON,
                bottom: top + ICON,
            };
            self.fill(tile, 5.0, colors.line);
            let letter = sight.initial.to_uppercase().to_string();
            self.text(&letter, &self.fonts.key, tile, colors.text)?;
        }
        let title = line(9.0, 30.0);
        self.text(sight.title, &self.fonts.title, title, colors.text)?;
        let detail = line(30.0, 47.0);
        self.text(sight.detail, &self.fonts.small, detail, colors.muted)?;
        self.fill(footer(), 0.0, colors.footer);
        for choice in Choice::ALL {
            let at = choice.area();
            let is_pointed = sight.pointed == Some(choice);
            if is_pointed {
                self.fill(at, ROW_RADIUS, colors.selected);
            }
            let (label, tint) = match choice {
                Choice::Elsewhere => (tr("Open elsewhere"), colors.text),
                Choice::EditRule => (tr("Edit rule"), colors.text),
                Choice::Close if is_pointed => ("×", colors.text),
                Choice::Close => ("×", colors.muted),
            };
            if choice == Choice::Close {
                self.text(label, &self.fonts.centered, at, tint)?;
            } else {
                self.outline(at, ROW_RADIUS, colors.line);
                self.text(label, &self.fonts.key, at, tint)?;
            }
        }
        Ok(())
    }

    fn draw_notice_icon(&self, dc: HDC, sight: &Sight) {
        let (left, top) = icon_corner();
        let px = |dip| to_px(dip, sight.dpi);
        let size = px(ICON);
        if let Some(icon) = self.icon(sight.icon, sight.dpi) {
            // SAFETY: both handles are valid. A missing icon is cosmetic.
            let _ =
                unsafe { DrawIconEx(dc, px(left), px(top), icon, size, size, 0, None, DI_NORMAL) };
        }
    }
}

//! Popup drawing with Direct2D and DirectWrite into a GDI bitmap. Software
//! rendering: at this size it is fast and keeps the GPU driver out of memory.

use std::collections::HashMap;

use gatekeeper_core::{
    config::{LinkApp, Theme},
    icon,
};
use windows::{
    core::{w, Owned, Result, BOOL, PCWSTR},
    Win32::{
        Foundation::{D2DERR_RECREATE_TARGET, RECT},
        Graphics::{
            Direct2D::{
                Common::{D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F},
                D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
                D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT,
                D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE,
            },
            DirectWrite::{
                DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
                DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
                DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
                DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
                DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                DWRITE_WORD_WRAPPING_NO_WRAP,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{
                BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, SelectObject, BITMAPINFO,
                BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP, HDC, SRCCOPY,
            },
        },
        UI::WindowsAndMessaging::{DrawIconEx, DI_NORMAL, HICON},
    },
};
use windows_numerics::Vector2;

use super::{
    layout::{Layout, Rect, HEADER, WIDTH},
    model::{IconSource, Item, Model, Remember},
};

const BASE_DPI: f32 = 96.0;
const ICON: f32 = 20.0;
const ROW_RADIUS: f32 = 6.0;

/// Whose icon, and its size in pixels.
pub type IconKey = (IconSource, i32);

pub struct LoadedIcons(Vec<(IconKey, Option<Owned<HICON>>)>);

// SAFETY: icon handles belong to the process, not to a thread, and are only
// ever used by whoever holds this.
unsafe impl Send for LoadedIcons {}

/// Everything that decides what the popup looks like.
pub struct View<'a> {
    pub model: &'a Model,
    pub layout: Layout,
    pub colors: &'a Palette,
    pub dpi: u32,
    pub is_copied: bool,
}

pub struct Palette {
    background: u32,
    footer: u32,
    selected: u32,
    line: u32,
    text: u32,
    muted: u32,
    accent: u32,
    on_accent: u32,
}

const DARK: Palette = Palette {
    background: 0x14171c,
    footer: 0x0e1013,
    selected: 0x262b34,
    line: 0x282b30,
    text: 0xe8eaed,
    muted: 0x959ca8,
    accent: 0x4cc38a,
    on_accent: 0x08130d,
};
const LIGHT: Palette = Palette {
    background: 0xffffff,
    footer: 0xf3f4f6,
    selected: 0xe6e9ee,
    line: 0xdcdfe4,
    text: 0x16181d,
    muted: 0x5d6470,
    accent: 0x147a4b,
    on_accent: 0xffffff,
};

pub fn palette(theme: Theme) -> &'static Palette {
    match theme {
        Theme::Dark => &DARK,
        Theme::Light => &LIGHT,
    }
}

impl Palette {
    /// Border colour in the `0x00BBGGRR` form that DWM expects.
    pub fn border_colorref(&self) -> u32 {
        self.line.swap_bytes() >> 8
    }
}

fn color(rgb: u32) -> D2D1_COLOR_F {
    let channel = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    D2D1_COLOR_F {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    }
}

fn rect_f(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

/// Off-screen bitmap the popup is drawn into before being copied to the window.
struct Canvas {
    dc: HDC,
    _bitmap: Owned<HBITMAP>,
    size: (i32, i32),
}

impl Canvas {
    fn new(size: (i32, i32)) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.0,
                biHeight: -size.1,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `info` describes a valid 32-bit bitmap; both objects are
        // released in the right order by Drop.
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let bitmap = Owned::new(bitmap);
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, (*bitmap).into());
            Ok(Self {
                dc,
                _bitmap: bitmap,
                size,
            })
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: we own the DC. Deleting it first deselects the bitmap.
        unsafe {
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Fonts {
    factory: IDWriteFactory,
    title: IDWriteTextFormat,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    key: IDWriteTextFormat,
}

impl Fonts {
    fn new() -> Result<Self> {
        // SAFETY: COM calls with valid arguments.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let family = system_font(&factory)?;
            let make = |size, weight, align| text_format(&factory, family, size, weight, align);
            let (left, center) = (DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_CENTER);
            Ok(Self {
                title: make(15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, left)?,
                body: make(14.0, DWRITE_FONT_WEIGHT_NORMAL, left)?,
                small: make(12.0, DWRITE_FONT_WEIGHT_NORMAL, left)?,
                key: make(12.0, DWRITE_FONT_WEIGHT_NORMAL, center)?,
                factory,
            })
        }
    }
}

/// The font Windows itself uses. Windows 10 has only the older one.
fn system_font(factory: &IDWriteFactory) -> Result<PCWSTR> {
    let mut fonts = None;
    let (mut index, mut exists) = (0, BOOL::default());
    let wanted = w!("Segoe UI Variable Text");
    // SAFETY: COM calls with valid out pointers.
    unsafe {
        factory.GetSystemFontCollection(&mut fonts, false)?;
        if let Some(fonts) = &fonts {
            fonts.FindFamilyName(wanted, &mut index, &mut exists)?;
        }
    }
    Ok(if exists.as_bool() {
        wanted
    } else {
        w!("Segoe UI")
    })
}

fn text_format(
    factory: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    align: DWRITE_TEXT_ALIGNMENT,
) -> Result<IDWriteTextFormat> {
    // SAFETY: COM calls with valid arguments; `family` is 'static.
    unsafe {
        let format = factory.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("en-us"),
        )?;
        format.SetTextAlignment(align)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            ..Default::default()
        };
        let sign = factory.CreateEllipsisTrimmingSign(&format)?;
        format.SetTrimming(&trimming, &sign)?;
        Ok(format)
    }
}

impl Fonts {
    fn width(&self, text: &str, format: &IDWriteTextFormat) -> Result<f32> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: the layout copies the string; `metrics` is a valid out pointer.
        unsafe {
            self.factory
                .CreateTextLayout(&wide, format, f32::MAX, f32::MAX)?
                .GetMetrics(&mut metrics)?;
        }
        Ok(metrics.width)
    }
}

/// Shorten a host from the left. Its end says who owns it, so cutting that off
/// would let `accounts.google.com.evil.example` pass for Google.
fn keep_end(host: &str, fits: impl Fn(&str) -> Result<bool>) -> Result<String> {
    if fits(host)? {
        return Ok(host.to_owned());
    }
    let starts: Vec<usize> = host.char_indices().map(|(i, _)| i).skip(1).collect();
    // Invariant: everything before `low` is too wide.
    let (mut low, mut high) = (0, starts.len());
    while low < high {
        let mid = (low + high) / 2;
        if fits(&format!("…{}", &host[starts[mid]..]))? {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    Ok(starts
        .get(low)
        .map_or_else(|| "…".to_owned(), |&i| format!("…{}", &host[i..])))
}

fn create_target() -> Result<(ID2D1DCRenderTarget, ID2D1SolidColorBrush)> {
    let properties = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        ..Default::default()
    };
    // SAFETY: COM calls with valid arguments, used from this thread only.
    unsafe {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = factory.CreateDCRenderTarget(&properties)?;
        target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_CLEARTYPE);
        let brush = target.CreateSolidColorBrush(&color(0), None)?;
        Ok((target, brush))
    }
}

pub struct Renderer {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    fonts: Fonts,
    canvas: Option<Canvas>,
    icons: HashMap<IconKey, Option<Owned<HICON>>>,
}

impl Renderer {
    pub fn new() -> Result<Self> {
        let (target, brush) = create_target()?;
        Ok(Self {
            target,
            brush,
            fonts: Fonts::new()?,
            canvas: None,
            icons: HashMap::new(),
        })
    }

    /// Icons nobody has asked for yet. Until they are added, a letter is shown.
    pub fn missing_icons(
        &mut self,
        sources: impl Iterator<Item = IconSource>,
        dpi: u32,
    ) -> Vec<IconKey> {
        let size = to_px(ICON, dpi);
        let mut missing = Vec::new();
        for key in sources.map(|s| (s, size)) {
            self.icons.entry(key).or_insert_with_key(|key| {
                missing.push(key.clone());
                None
            });
        }
        missing
    }

    pub fn add_icons(&mut self, loaded: LoadedIcons) {
        self.icons.extend(loaded.0);
    }

    fn icon(&self, source: &IconSource, dpi: u32) -> Option<HICON> {
        let key = (source.clone(), to_px(ICON, dpi));
        self.icons.get(&key)?.as_deref().copied()
    }

    /// Draw everything and copy it to `window_dc`, if given.
    pub fn paint(&mut self, window_dc: Option<HDC>, view: &View) -> Result<()> {
        match self.try_paint(window_dc, view) {
            Err(e) if e.code() == D2DERR_RECREATE_TARGET => {
                (self.target, self.brush) = create_target()?;
                self.try_paint(window_dc, view)
            }
            result => result,
        }
    }

    fn try_paint(&mut self, window_dc: Option<HDC>, view: &View) -> Result<()> {
        let dpi = view.dpi;
        let size = (to_px(WIDTH, dpi), to_px(view.layout.height(), dpi));
        if self.canvas.as_ref().is_none_or(|c| c.size != size) {
            self.canvas = Some(Canvas::new(size)?);
        }
        let Some(dc) = self.canvas.as_ref().map(|c| c.dc) else {
            return Ok(());
        };
        let bounds = RECT {
            left: 0,
            top: 0,
            right: size.0,
            bottom: size.1,
        };
        // SAFETY: `dc` stays valid until after BitBlt; drawing happens strictly
        // between BeginDraw and EndDraw.
        unsafe {
            self.target.BindDC(dc, &bounds)?;
            self.target.SetDpi(dpi as f32, dpi as f32);
            self.target.BeginDraw();
            self.target.Clear(Some(&color(view.colors.background)));
            let drawn = self.draw(view);
            // Always needed, or the target refuses all later drawing.
            self.target.EndDraw(None, None)?;
            drawn?;
            self.draw_icons(dc, view);
            match window_dc {
                Some(to) => BitBlt(to, 0, 0, size.0, size.1, Some(dc), 0, 0, SRCCOPY),
                None => Ok(()),
            }
        }
    }

    fn draw(&self, view: &View) -> Result<()> {
        let View {
            model,
            layout,
            colors,
            ..
        } = *view;
        self.draw_header(view)?;
        let first = layout.scroll(model.selected);
        for (slot, item) in model.visible().skip(first).take(layout.slots()).enumerate() {
            let is_selected = first + slot == model.selected;
            self.draw_row(item, layout.slot(slot), is_selected, view)?;
        }
        if model.len() == 0 {
            let text = if model.filter.is_some() {
                "No match"
            } else {
                "No browsers yet. Add some in Settings › Popup."
            };
            let area = layout.slot(0).inset(10.0, 0.0);
            self.text(text, &self.fonts.body, area, colors.muted)?;
        }
        self.draw_footer(model, layout, colors)
    }

    fn draw_header(&self, view: &View) -> Result<()> {
        let (model, colors) = (view.model, view.colors);
        let copy = view.layout.copy_chip();
        let (text, is_on) = if view.is_copied {
            ("Copied", true)
        } else {
            ("Copy link", false)
        };
        self.chip(text, copy, is_on, true, colors)?;
        let line = |top, bottom| Rect {
            left: 16.0,
            top,
            right: copy.left - 10.0,
            bottom,
        };
        if let Some(filter) = &model.filter {
            let (text, tint) = if filter.is_empty() {
                ("Type to filter…".to_owned(), colors.muted)
            } else {
                (format!("{filter}│"), colors.text)
            };
            return self.text(&text, &self.fonts.title, line(8.0, HEADER - 4.0), tint);
        }
        let area = line(8.0, 28.0);
        let title = if model.host.is_empty() {
            "Open link".to_owned()
        } else {
            let width = area.right - area.left;
            keep_end(&model.host, |s| {
                Ok(self.fonts.width(s, &self.fonts.title)? <= width)
            })?
        };
        self.text(&title, &self.fonts.title, area, colors.text)?;
        let detail = match model.queued {
            0 => model.rest.clone(),
            n => format!("{n} more waiting  {}", model.rest),
        };
        self.text(&detail, &self.fonts.small, line(28.0, 44.0), colors.muted)
    }

    fn draw_row(&self, item: &Item, row: Rect, is_selected: bool, view: &View) -> Result<()> {
        let colors = view.colors;
        if is_selected {
            self.fill(row.inset(0.0, 1.0), ROW_RADIUS, colors.selected);
        }
        if self.icon(&item.icon, view.dpi).is_none() {
            // Programs without an icon get their first letter instead.
            let mid = (row.top + row.bottom) / 2.0;
            let tile = Rect {
                left: row.left + 10.0,
                top: mid - ICON / 2.0,
                right: row.left + 10.0 + ICON,
                bottom: mid + ICON / 2.0,
            };
            let first = item.initial.to_uppercase();
            self.fill(tile, 5.0, colors.line);
            self.text(&first.to_string(), &self.fonts.key, tile, colors.text)?;
        }
        let label = Rect {
            left: row.left + 10.0 + ICON + 10.0,
            right: row.right - 44.0,
            ..row
        };
        self.text(&item.label, &self.fonts.body, label, colors.text)?;
        if let Some(key) = item.shortcut {
            let mid = (row.top + row.bottom) / 2.0;
            let cap = Rect {
                left: row.right - 32.0,
                top: mid - 11.0,
                right: row.right - 10.0,
                bottom: mid + 11.0,
            };
            self.outline(cap, 4.0, colors.line);
            self.text(&key.to_string(), &self.fonts.key, cap, colors.muted)?;
        }
        Ok(())
    }

    fn draw_footer(&self, model: &Model, layout: Layout, colors: &Palette) -> Result<()> {
        self.fill(layout.footer(), 0.0, colors.footer);
        let label = layout.footer_label();
        self.text("Always for", &self.fonts.small, label, colors.muted)?;
        for (which, text) in [(Remember::Domain, "this site"), (Remember::App, "this app")] {
            let is_on = model.remember == which;
            let can = model.can_remember(which);
            self.chip(text, layout.chip(which), is_on, can, colors)?;
        }
        let private = layout.private_chip();
        self.chip(
            "Private",
            private,
            model.is_private,
            model.has_private(),
            colors,
        )
    }

    fn chip(&self, text: &str, at: Rect, is_on: bool, can: bool, colors: &Palette) -> Result<()> {
        let tint = if is_on {
            self.fill(at, ROW_RADIUS, colors.accent);
            colors.on_accent
        } else if can {
            self.outline(at, ROW_RADIUS, colors.line);
            colors.text
        } else {
            colors.line
        };
        self.text(text, &self.fonts.key, at, tint)
    }

    fn draw_icons(&self, dc: HDC, view: &View) {
        let (model, layout, dpi) = (view.model, view.layout, view.dpi);
        let first = layout.scroll(model.selected);
        let size = to_px(ICON, dpi);
        for (slot, item) in model.visible().skip(first).take(layout.slots()).enumerate() {
            let row = layout.slot(slot);
            let left = to_px(row.left + 10.0, dpi);
            let top = to_px((row.top + row.bottom - ICON) / 2.0, dpi);
            if let Some(icon) = self.icon(&item.icon, dpi) {
                // SAFETY: both handles are valid. A missing icon is cosmetic.
                let _ = unsafe { DrawIconEx(dc, left, top, icon, size, size, 0, None, DI_NORMAL) };
            }
        }
    }

    fn fill(&self, r: Rect, radius: f32, rgb: u32) {
        let shape = D2D1_ROUNDED_RECT {
            rect: rect_f(r),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: called between BeginDraw and EndDraw with a live brush.
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.target.FillRoundedRectangle(&shape, &self.brush);
        }
    }

    fn outline(&self, r: Rect, radius: f32, rgb: u32) {
        let shape = D2D1_ROUNDED_RECT {
            rect: rect_f(r.inset(0.5, 0.5)),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: as in `fill`.
        unsafe {
            self.brush.SetColor(&color(rgb));
            self.target
                .DrawRoundedRectangle(&shape, &self.brush, 1.0, None);
        }
    }

    fn text(&self, text: &str, format: &IDWriteTextFormat, area: Rect, rgb: u32) -> Result<()> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        // SAFETY: as in `fill`; the layout copies the string.
        unsafe {
            let layout = self
                .fonts
                .factory
                .CreateTextLayout(&wide, format, width, height)?;
            self.brush.SetColor(&color(rgb));
            self.target.DrawTextLayout(
                Vector2::new(area.left, area.top),
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }
}

pub fn to_px(dip: f32, dpi: u32) -> i32 {
    (dip * dpi as f32 / BASE_DPI).round() as i32
}

/// Slow, and may run a message loop of its own: not for the UI thread.
pub fn load_icons(keys: Vec<IconKey>) -> LoadedIcons {
    let load = |(source, size): IconKey| {
        let icon = load_icon(&source, size);
        ((source, size), icon)
    };
    LoadedIcons(keys.into_iter().map(load).collect())
}

fn load_icon(source: &IconSource, size: i32) -> Option<Owned<HICON>> {
    match source {
        IconSource::Program(path) => icon::of_program(path, size),
        IconSource::Link(link) => {
            let app = LinkApp {
                link: link.clone(),
                ..LinkApp::default()
            };
            icon::of_app(&app, size)
        }
        IconSource::WebApp(command, args) => {
            let app = LinkApp {
                command: command.clone(),
                args: args.clone(),
                ..LinkApp::default()
            };
            icon::of_app(&app, size)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_hosts_keep_the_end_that_names_the_owner() {
        let fits = |max| move |s: &str| Ok(s.chars().count() <= max);
        assert_eq!(keep_end("evil.example", fits(12)).unwrap(), "evil.example");
        let host = "accounts.google.com.evil.example";
        assert_eq!(keep_end(host, fits(13)).unwrap(), "…evil.example");
        assert_eq!(keep_end(host, fits(2)).unwrap(), "…e");
        assert_eq!(keep_end(host, fits(0)).unwrap(), "…");
    }
}

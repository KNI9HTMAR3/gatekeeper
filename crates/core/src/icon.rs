//! Icons of programs and of the apps registered for a kind of link.

use std::{
    fs::OpenOptions,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
};

use windows::{
    core::{w, Owned, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{HANDLE, SIZE},
        Graphics::Gdi::{
            CreateBitmap, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
            BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP,
        },
        Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT},
        System::{
            Com::{
                CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            },
            IO::DeviceIoControl,
        },
        UI::{
            Shell::{
                AssocQueryStringW, IShellItemImageFactory, SHCreateItemFromParsingName,
                ASSOCF_IS_PROTOCOL, ASSOCSTR, ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE, SIIGBF_ICONONLY,
            },
            WindowsAndMessaging::{
                CreateIconIndirect, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO,
            },
        },
    },
};

use crate::{config::LinkApp, webapps, weburl};

const MAX_ICON_PATH: usize = 260;
const MAX_ANSWER: usize = 1024;
/// The largest reparse point Windows allows.
const MAX_REPARSE_DATA: usize = 16 * 1024;
const FSCTL_GET_REPARSE_POINT: u32 = 0x0009_00A8;
const IO_REPARSE_TAG_APPEXECLINK: u32 = 0x8000_001B;

/// Straight RGBA pixels, top row first.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn of_program(path: &str, size: i32) -> Option<Owned<HICON>> {
    // Store apps are started through an empty file that has no icon.
    from_file(path, size).or_else(|| of_store_app(&alias_target(path)?, size))
}

fn from_file(path: &str, size: i32) -> Option<Owned<HICON>> {
    let mut buffer = [0u16; MAX_ICON_PATH];
    let wide: Vec<u16> = path.encode_utf16().collect();
    // One element is left as the terminator.
    buffer
        .get_mut(..wide.len())
        .filter(|p| p.len() < MAX_ICON_PATH)?
        .copy_from_slice(&wide);
    let mut icons = [HICON::default()];
    // SAFETY: the path is terminated; at most one icon is written.
    let count = unsafe { PrivateExtractIconsW(&buffer, 0, size, size, Some(&mut icons), None, 0) };
    // SAFETY: a returned icon belongs to the caller.
    (count == 1 && !icons[0].is_invalid()).then(|| unsafe { Owned::new(icons[0]) })
}

/// The id of the Store app that an alias in `WindowsApps` starts.
fn alias_target(path: &str) -> Option<String> {
    let file = OpenOptions::new()
        .access_mode(0)
        .custom_flags((FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS).0)
        .open(path)
        .ok()?;
    let mut data = vec![0u8; MAX_REPARSE_DATA];
    let mut len = 0;
    // SAFETY: the handle is open, and the sizes are those of the buffer.
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            FSCTL_GET_REPARSE_POINT,
            None,
            0,
            Some(data.as_mut_ptr().cast()),
            data.len() as u32,
            Some(&mut len),
            None,
        )
        .ok()?;
    }
    app_id_in(data.get(..len as usize)?)
}

/// Tag, length and version, then texts: the package, the app's id, its program.
fn app_id_in(data: &[u8]) -> Option<String> {
    const TEXTS: usize = 12;
    let tag = u32::from_le_bytes(data.get(..4)?.try_into().ok()?);
    if tag != IO_REPARSE_TAG_APPEXECLINK {
        return None;
    }
    let wide: Vec<u16> = data
        .get(TEXTS..)?
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let id = String::from_utf16(wide.split(|c| *c == 0).nth(1)?).ok()?;
    id.contains('!').then_some(id)
}

pub fn of_app(app: &LinkApp, size: i32) -> Option<Owned<HICON>> {
    let own = webapps::icon_file(app).and_then(|file| from_file(file.to_str()?, size));
    if own.is_some() {
        return own;
    }
    if !app.command.is_empty() {
        return of_program(&app.command, size);
    }
    let scheme = weburl::scheme(&app.link)?;
    // Store apps have no program of their own to take an icon from.
    ask_windows(&scheme, ASSOCSTR_EXECUTABLE)
        .and_then(|program| of_program(&program, size))
        .or_else(|| of_store_app(&ask_windows(&scheme, ASSOCSTR_APPID)?, size))
}

/// What Windows knows about the program that handles a kind of link.
fn ask_windows(scheme: &str, what: ASSOCSTR) -> Option<String> {
    let mut buffer = [0u16; MAX_ANSWER];
    let mut len = MAX_ANSWER as u32;
    // SAFETY: `len` is the capacity of `buffer`; the answer is terminated.
    unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            what,
            &HSTRING::from(scheme),
            w!("open"),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut len,
        )
        .ok()
        .ok()?;
        PCWSTR(buffer.as_ptr()).to_string().ok()
    }
}

fn of_store_app(id: &str, size: i32) -> Option<Owned<HICON>> {
    let path = HSTRING::from(format!(r"shell:AppsFolder\{id}"));
    // SAFETY: COM is balanced and every object is released before it ends.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let icon = (|| {
            let item: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
            let size = SIZE { cx: size, cy: size };
            let color = Owned::new(item.GetImage(size, SIIGBF_ICONONLY).ok()?);
            icon_from(*color, size)
        })();
        if com.is_ok() {
            CoUninitialize();
        }
        icon
    }
}

/// # Safety
/// `color` must be a valid bitmap.
unsafe fn icon_from(color: HBITMAP, size: SIZE) -> Option<Owned<HICON>> {
    // SAFETY: the bitmaps outlive the call, which copies them.
    unsafe {
        let mask = Owned::new(CreateBitmap(size.cx, size.cy, 1, 1, None));
        let info = ICONINFO {
            fIcon: true.into(),
            hbmColor: color,
            hbmMask: *mask,
            ..Default::default()
        };
        CreateIconIndirect(&info).ok().map(|i| Owned::new(i))
    }
}

/// Read an icon back, to hand it to something that is not a Windows control.
pub fn pixels(icon: HICON) -> Option<Pixels> {
    let mut info = ICONINFO::default();
    let mut shape = BITMAP::default();
    // SAFETY: valid out pointers. The two bitmaps are ours to free, and `bytes`
    // has room for every row of a 32-bit image of this size.
    unsafe {
        GetIconInfo(icon, &mut info).ok()?;
        let (_mask, color) = (Owned::new(info.hbmMask), Owned::new(info.hbmColor));
        let shape_size = size_of::<BITMAP>() as i32;
        if GetObjectW(
            (*color).into(),
            shape_size,
            Some(std::ptr::from_mut(&mut shape).cast()),
        ) == 0
        {
            return None;
        }
        let (width, height) = (shape.bmWidth, shape.bmHeight);
        let mut bytes = vec![0u8; usize::try_from(width * height * 4).ok()?];
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = GetDC(None);
        let rows = GetDIBits(
            dc,
            *color,
            0,
            height as u32,
            Some(bytes.as_mut_ptr().cast()),
            &mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        (rows == height).then(|| Pixels {
            width: width as u32,
            height: height as u32,
            rgba: to_rgba(bytes),
        })
    }
}

/// The icon with a dot of this colour, `0xRRGGBB`, in its lower right corner.
pub fn with_dot(icon: HICON, rgb: u32) -> Option<Owned<HICON>> {
    let mut image = pixels(icon)?;
    draw_dot(&mut image, rgb);
    let (width, height) = (image.width as i32, image.height as i32);
    let bgra: Vec<u8> = image
        .rgba
        .chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0], p[3]])
        .collect();
    // SAFETY: `bgra` holds every row of a 32-bit bitmap of this size, and the
    // bitmap lives until the icon has its copy.
    unsafe {
        let color = CreateBitmap(width, height, 1, 32, Some(bgra.as_ptr().cast()));
        if color.is_invalid() {
            return None;
        }
        let color = Owned::new(color);
        let size = SIZE {
            cx: width,
            cy: height,
        };
        icon_from(*color, size)
    }
}

/// With a transparent ring, so that it stands out from what is below.
fn draw_dot(image: &mut Pixels, rgb: u32) {
    const RADIUS: f32 = 0.23;
    const RING: f32 = 0.08;
    let side = image.width as f32;
    let (radius, center) = (side * RADIUS, side * (1.0 - RADIUS));
    let [_, red, green, blue] = rgb.to_be_bytes();
    let width = image.width as usize;
    for (i, pixel) in image.rgba.chunks_exact_mut(4).enumerate() {
        let at = |n: usize| n as f32 + 0.5 - center;
        let distance = at(i % width).hypot(at(i / width));
        // How much of the pixel is inside a circle.
        let inside = |radius: f32| (radius + 0.5 - distance).clamp(0.0, 1.0);
        let (dot, ring) = (inside(radius), inside(radius + side * RING));
        if dot > 0.0 {
            let alpha = (dot * 255.0).round() as u8;
            pixel.copy_from_slice(&[red, green, blue, alpha]);
        } else {
            pixel[3] = (f32::from(pixel[3]) * (1.0 - ring)).round() as u8;
        }
    }
}

fn to_rgba(bgra: Vec<u8>) -> Vec<u8> {
    // Very old icons carry no transparency, which reads as fully transparent.
    let is_opaque = bgra.chunks_exact(4).all(|p| p[3] == 0);
    bgra.chunks_exact(4)
        .flat_map(|p| [p[2], p[1], p[0], if is_opaque { u8::MAX } else { p[3] }])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_icon_of_a_program() {
        let explorer = format!(r"{}\explorer.exe", std::env::var("WINDIR").unwrap());
        let icon = of_program(&explorer, 32).unwrap();
        let p = pixels(*icon).unwrap();
        assert_eq!((p.width, p.height, p.rgba.len()), (32, 32, 32 * 32 * 4));
        assert!(p.rgba.chunks_exact(4).any(|c| c[3] == u8::MAX));
        assert!(of_program(r"C:\gone.exe", 32).is_none());
    }

    #[test]
    fn a_dot_covers_only_its_corner() {
        let explorer = format!(r"{}\explorer.exe", std::env::var("WINDIR").unwrap());
        let icon = of_program(&explorer, 32).unwrap();
        let (before, after) = (
            pixels(*icon).unwrap(),
            pixels(*with_dot(*icon, 0x12_34_56).unwrap()).unwrap(),
        );
        let at = |p: &Pixels, x: usize, y: usize| p.rgba[(y * 32 + x) * 4..][..4].to_vec();
        assert_eq!(at(&after, 24, 24), [0x12, 0x34, 0x56, 0xff]);
        assert_eq!(at(&after, 8, 16), at(&before, 8, 16));
        assert_eq!(at(&after, 31, 31)[3], 0);
    }

    #[test]
    fn finds_the_store_app_behind_an_alias() {
        let mut data = vec![0u8; 12];
        data[..4].copy_from_slice(&IO_REPARSE_TAG_APPEXECLINK.to_le_bytes());
        for text in ["Arc_1", "Arc_1!Arc", r"C:\Arc.exe", "0"] {
            data.extend(text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
        assert_eq!(app_id_in(&data).as_deref(), Some("Arc_1!Arc"));
        assert_eq!(app_id_in(&data[..20]), None);
        assert_eq!(app_id_in(&data[..3]), None);
        data[0] ^= 1;
        assert_eq!(app_id_in(&data), None);
    }

    #[test]
    fn reads_the_icon_of_an_alias() {
        let folder = std::env::var("LOCALAPPDATA").unwrap() + r"\Microsoft\WindowsApps";
        let aliases: Vec<_> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().to_string_lossy().into_owned())
            .filter(|p| alias_target(p).is_some())
            .collect();
        // Some hidden parts of Windows have no icon, and some computers no alias.
        let has_icon = |p: &String| of_program(p, 32).is_some_and(|i| pixels(*i).is_some());
        assert!(aliases.is_empty() || aliases.iter().any(has_icon));
        assert!(alias_target(r"C:\gone.exe").is_none());
    }

    #[test]
    fn reads_the_icon_of_a_store_app() {
        // Part of Windows; missing only on trimmed-down installations.
        let app = LinkApp {
            link: "ms-settings:x".into(),
            ..LinkApp::default()
        };
        if ask_windows("ms-settings", ASSOCSTR_APPID).is_some() {
            assert!(pixels(*of_app(&app, 32).unwrap()).is_some());
        }
        let none = LinkApp {
            link: "gatekeeper-none:x".into(),
            ..LinkApp::default()
        };
        assert!(of_app(&none, 32).is_none());
    }
}

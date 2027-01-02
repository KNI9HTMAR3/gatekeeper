//! Small safe wrappers over the Win32 calls used around a click.

use std::{
    collections::BTreeMap,
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
};

use windows::{
    core::{w, Owned, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            SetHandleInformation, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT, HLOCAL, HWND, LPARAM,
            POINT,
        },
        Security::{
            Authorization::ConvertSidToStringSidW,
            Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE},
            GetTokenInformation, TokenUser, PSID, TOKEN_QUERY, TOKEN_USER,
        },
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        System::SystemInformation::GetLocalTime,
        System::Threading::{
            GetCurrentProcess, OpenMutexW, OpenProcess, OpenProcessToken,
            QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, SYNCHRONIZATION_SYNCHRONIZE,
        },
        UI::{
            HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
            },
            WindowsAndMessaging::{
                EnumWindows, GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongW,
                GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
                MessageBoxW, GWL_EXSTYLE, GW_OWNER, MB_ICONERROR, MB_SETFOREGROUND,
                WS_EX_TOOLWINDOW,
            },
        },
    },
};
use windows_registry::CURRENT_USER;

use crate::{
    log, paths,
    route::{Modifiers, Request},
    schedule::{date_of, Moment},
};

const MAX_IMAGE_PATH: usize = 1024;
/// Longer titles are cut off.
const MAX_TITLE: usize = 512;
/// The right to wait for a process.
const SYNCHRONIZE: u32 = 0x0010_0000;
const END_TIMEOUT_MS: u32 = 2000;
const THEME_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
/// Parts of Windows whose windows are not something to click a link in.
const NOT_APPS: [&str; 6] = [
    "applicationframehost.exe",
    "explorer.exe",
    "betterlink-settings.exe",
    "shellexperiencehost.exe",
    "systemsettings.exe",
    "textinputhost.exe",
];

/// Keep programs started from here from holding on to our standard input and
/// output. Whoever is at the other end would not notice when we are gone.
pub fn keep_pipes_private() {
    let pipes = [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ];
    for pipe in pipes.into_iter().filter(|p| !p.is_null()) {
        // SAFETY: standard handles stay open for as long as we run.
        let done =
            unsafe { SetHandleInformation(HANDLE(pipe), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) };
        if let Err(e) = done {
            log::write(&format!("a pipe may outlive this program: {e}"));
        }
    }
}

/// Report real pixels instead of scaled ones, so that the cursor position means
/// the same thing in every process.
pub fn make_dpi_aware() {
    // SAFETY: no pointers. Fails only if already set, which is fine.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn local_moment() -> Moment {
    // SAFETY: no pointers.
    let now = unsafe { GetLocalTime() };
    Moment {
        // Windows never reports a day that does not exist.
        date: date_of(now.wYear, now.wMonth, now.wDay).unwrap_or_default(),
        minute: now.wHour * 60 + now.wMinute,
    }
}

/// Capture who clicked, where, and with which keys held. Call this first:
/// focus and key state change quickly.
pub fn capture(url: String) -> Request {
    Request {
        url,
        source_app: foreground_app(),
        source_title: foreground_title(),
        modifiers: modifiers(),
        cursor: cursor(),
        wish: None,
    }
}

/// File name of the executable that owns the foreground window.
pub fn foreground_app() -> Option<String> {
    // SAFETY: no pointers.
    owner_of(unsafe { GetForegroundWindow() })
}

/// Title of the foreground window.
pub fn foreground_title() -> Option<String> {
    // SAFETY: no pointers.
    title_of(unsafe { GetForegroundWindow() })
}

/// Windows answers this itself, so a program that hangs does not hold us up.
fn title_of(window: HWND) -> Option<String> {
    let mut buffer = [0u16; MAX_TITLE];
    // SAFETY: the buffer is passed with its length. Without a window it fails.
    let length = unsafe { GetWindowTextW(window, &mut buffer) };
    let length = usize::try_from(length).ok().filter(|n| *n > 0)?;
    Some(String::from_utf16_lossy(&buffer[..length]))
}

fn owner_of(window: HWND) -> Option<String> {
    if window.is_invalid() {
        return None;
    }
    // SAFETY: plain queries; `pid` is a valid out pointer and the process
    // handle is owned, so it is closed on every path.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        image_name(*process)
    }
}

/// Windows that the taskbar would show, more or less.
fn app_windows() -> Vec<HWND> {
    extern "system" fn collect(window: HWND, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the vector below, which outlives the enumeration and
        // is not used elsewhere while that runs.
        let windows = unsafe { &mut *(out.0 as *mut Vec<HWND>) };
        windows.push(window);
        true.into()
    }
    let mut windows: Vec<HWND> = Vec::new();
    // SAFETY: the callback only gets the pointer during this call.
    if let Err(e) = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) } {
        log::write(&format!("open programs not listed: {e}"));
    }
    windows.retain(|w| is_app_window(*w));
    windows
}

/// Titles of the windows that a program, such as `Slack.exe`, has open now.
pub fn open_titles(app: &str) -> Vec<String> {
    let is_its = |w: &HWND| owner_of(*w).is_some_and(|name| name.eq_ignore_ascii_case(app));
    app_windows()
        .into_iter()
        .filter(is_its)
        .filter_map(title_of)
        .collect()
}

/// Programs that have a window open now, such as `Slack.exe`, by name.
pub fn open_apps() -> Vec<String> {
    let names = app_windows()
        .into_iter()
        .filter_map(owner_of)
        .map(|name| (name.to_lowercase(), name))
        .filter(|(lower, _)| !NOT_APPS.contains(&lower.as_str()));
    names.collect::<BTreeMap<_, _>>().into_values().collect()
}

/// Whether the taskbar would show it, more or less.
fn is_app_window(window: HWND) -> bool {
    // SAFETY: plain queries, which fail harmlessly if the window is gone.
    unsafe {
        IsWindowVisible(window).as_bool()
            && GetWindowTextLengthW(window) > 0
            && GetWindow(window, GW_OWNER).is_err()
            && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
    }
}

/// Windows has one setting for the taskbar and another one for apps.
pub fn is_taskbar_light() -> bool {
    CURRENT_USER
        .open(THEME_KEY)
        .and_then(|key| key.get_u32("SystemUsesLightTheme"))
        .is_ok_and(|value| value != 0)
}

/// Id, parent id and file name of every running program.
fn processes() -> Vec<(u32, u32, String)> {
    let mut all = Vec::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: `entry` is a valid out pointer that states its size, and the
    // snapshot is closed by `Owned`.
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map(|h| Owned::new(h))
        else {
            return all;
        };
        let mut found = Process32FirstW(*list, &mut entry);
        while found.is_ok() {
            let name = String::from_utf16_lossy(&entry.szExeFile);
            let name = name.trim_end_matches('\0').to_owned();
            all.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
            found = Process32NextW(*list, &mut entry);
        }
    }
    all
}

fn program_of(pid: u32, access: u32) -> Option<(Owned<HANDLE>, PathBuf)> {
    // SAFETY: the handle is closed by `Owned`.
    unsafe {
        let access = PROCESS_QUERY_LIMITED_INFORMATION.0 | access;
        let process = OpenProcess(
            windows::Win32::System::Threading::PROCESS_ACCESS_RIGHTS(access),
            false,
            pid,
        );
        let process = Owned::new(process.ok()?);
        let path = image_path(*process)?;
        Some((process, path))
    }
}

/// The program that started this one. Some browsers use a command prompt for
/// that, which does not count.
pub fn starter() -> Option<PathBuf> {
    let all = processes();
    let parent = |id: u32| all.iter().find(|p| p.0 == id).map(|p| p.1);
    let mut id = parent(std::process::id())?;
    if all
        .iter()
        .any(|p| p.0 == id && p.2.eq_ignore_ascii_case("cmd.exe"))
    {
        id = parent(id)?;
    }
    program_of(id, 0).map(|(_, path)| path)
}

/// End every running copy of exactly this program. Only for one that can be
/// stopped at any time.
pub fn end_all(program: &Path) {
    let Some(name) = program.file_name().map(|n| n.to_string_lossy()) else {
        return;
    };
    let copies = processes()
        .into_iter()
        .filter(|p| p.2.eq_ignore_ascii_case(&name));
    for (id, ..) in copies {
        let Some((process, path)) = program_of(id, PROCESS_TERMINATE.0 | SYNCHRONIZE) else {
            continue;
        };
        if path.as_os_str().eq_ignore_ascii_case(program.as_os_str()) {
            // SAFETY: a valid handle with the rights for both.
            unsafe {
                if let Err(e) = TerminateProcess(*process, 0) {
                    log::write(&format!("{name} not stopped: {e}"));
                }
                // Its file is in use until it is gone.
                WaitForSingleObject(*process, END_TIMEOUT_MS);
            }
        }
    }
}

fn image_name(process: HANDLE) -> Option<String> {
    let path = image_path(process)?;
    Some(path.file_name()?.to_string_lossy().into_owned())
}

fn image_path(process: HANDLE) -> Option<PathBuf> {
    let mut buffer = [0u16; MAX_IMAGE_PATH];
    let mut len = MAX_IMAGE_PATH as u32;
    // SAFETY: `len` is the capacity of `buffer` on input and the length on output.
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..len as usize]).into())
}

pub fn modifiers() -> Modifiers {
    Modifiers {
        shift: is_down(VK_SHIFT),
        ctrl: is_down(VK_CONTROL),
        alt: is_down(VK_MENU),
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: no pointers. The sign bit means "currently down".
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

pub fn cursor() -> (i32, i32) {
    let mut point = POINT::default();
    // SAFETY: valid out pointer; on failure the default (0, 0) is still usable.
    let _ = unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

/// Tell the user about a failure they would otherwise only see as "nothing
/// happened". Blocks until dismissed.
pub fn alert(message: &str) {
    // SAFETY: both strings outlive the call.
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("Betterlink"),
            MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

/// String SID of the current user.
pub fn user_sid() -> windows::core::Result<String> {
    // SAFETY: the buffer is u64-aligned as TOKEN_USER requires and its size is
    // passed along; the SID pointer is only used while the buffer is alive.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let token = Owned::new(token);
        let mut buffer = [0u64; 32];
        let mut len = 0;
        GetTokenInformation(
            *token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut len,
        )?;
        sid_to_string((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

/// # Safety
/// `sid` must point to a valid SID.
pub(crate) unsafe fn sid_to_string(sid: PSID) -> windows::core::Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: the caller guarantees `sid`; the returned string is LocalAlloc'd
    // and released by `_free` after it has been copied.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text)?;
        let _free = Owned::new(HLOCAL(text.0.cast()));
        Ok(text.to_string().unwrap_or_default())
    }
}

/// The settings window holds this for as long as it is open.
const SETTINGS_MUTEX: PCWSTR = w!("app.betterlink.settings-sim");
const TEST_SETTINGS_MUTEX: PCWSTR = w!("app.betterlink.settings.isolated-sim");

pub fn is_settings_open() -> bool {
    let name = if paths::has_own_data_dir() {
        TEST_SETTINGS_MUTEX
    } else {
        SETTINGS_MUTEX
    };
    // SAFETY: a 'static name; the handle is closed by `Owned`.
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name).map(|h| Owned::new(h)) }.is_ok()
}

pub(crate) fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut hash = [0; 32];
    // SAFETY: the buffers are passed with their lengths, and the handle is a
    // constant that Windows provides.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }
        .is_ok()
        .then_some(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_apps_are_listed_once_and_without_parts_of_windows() {
        let apps: Vec<_> = open_apps().iter().map(|a| a.to_lowercase()).collect();
        let mut unique = apps.clone();
        unique.dedup();
        assert_eq!(apps, unique);
        assert!(apps
            .iter()
            .all(|a| !a.contains('\\') && !NOT_APPS.contains(&a.as_str())));
    }

    #[test]
    fn reads_own_sid_and_image() {
        assert!(user_sid().unwrap().starts_with("S-1-"));
        // SAFETY: pseudo handle, never closed.
        let name = image_name(unsafe { GetCurrentProcess() }).unwrap();
        assert!(name.starts_with("betterlink_core") && name.ends_with(".exe"));
    }
}

//! Text on the clipboard.

use windows::{
    core::{w, Result},
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
            },
            Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE},
            Ole::CF_UNICODETEXT,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
        },
    },
};

const ATTEMPTS: u32 = 5;
const RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(10);

/// Characters to read. Somewhere after this there is hardly a single link.
const MAX_READ: usize = 64 * 1024;

struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: only created after OpenClipboard succeeded.
        let _ = unsafe { CloseClipboard() };
    }
}

fn open(window: HWND) -> Result<Open> {
    let mut attempt = 1;
    loop {
        // SAFETY: our own window.
        match unsafe { OpenClipboard(Some(window)) } {
            Ok(()) => return Ok(Open),
            // Another program is using it, normally for a moment only.
            Err(_) if attempt < ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(RETRY_DELAY);
            }
            Err(e) => return Err(e),
        }
    }
}

/// Windows only takes data from a program that has a window.
struct Owner(HWND);

impl Owner {
    fn new() -> Result<Self> {
        // SAFETY: a class of Windows itself, and a window that is never shown.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                None,
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        };
        window.map(Self)
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: made by this thread, which also ends it. What was copied stays.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// For a program without a window of its own.
pub fn copy(text: &str) -> Result<()> {
    set_text(Owner::new()?.0, text)
}

/// What was copied, if it is text.
pub fn text(window: HWND) -> Result<String> {
    let _open = open(window)?;
    // SAFETY: the block belongs to the clipboard, which stays open meanwhile. No
    // more is read than it holds.
    unsafe {
        let block = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0.into())?.0);
        let from = GlobalLock(block);
        if from.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        let length = (GlobalSize(block) / size_of::<u16>()).min(MAX_READ);
        let wide = std::slice::from_raw_parts(from.cast::<u16>(), length);
        let end = wide.iter().position(|c| *c == 0).unwrap_or(length);
        let text = String::from_utf16_lossy(&wide[..end]);
        // Reports an error when nothing is locked any more, which is the goal.
        let _ = GlobalUnlock(block);
        Ok(text)
    }
}

pub fn set_text(window: HWND, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let _open = open(window)?;
    // SAFETY: the block is large enough for `wide`. After SetClipboardData
    // succeeded it belongs to Windows; until then it is freed on every path.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, size_of_val(wide.as_slice()))?;
        let to = GlobalLock(block);
        if to.is_null() {
            let error = windows::core::Error::from_thread();
            let _ = GlobalFree(Some(block));
            return Err(error);
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), to.cast(), wide.len());
        // Reports an error when nothing is locked any more, which is the goal.
        let _ = GlobalUnlock(block);
        let result = EmptyClipboard()
            .and_then(|()| SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(block.0))));
        if let Err(e) = result {
            let _ = GlobalFree(Some(block));
            return Err(e);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only opens it: what the user copied is not for tests to replace.
    #[test]
    fn a_program_without_a_window_can_use_it() {
        let owner = Owner::new().unwrap();
        drop(open(owner.0).unwrap());
    }
}

//! Answers for whoever typed a command.

use std::io::Write;

use betterlink_core::sys;
use windows::Win32::System::Console::{
    AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
};

/// Say it where the command was typed. A program without a console, such as a
/// launcher, has no such place, so then it takes a message.
pub fn tell(text: &str) {
    if !has_output() || writeln!(std::io::stderr(), "\n{text}").is_err() {
        sys::alert(text);
    }
}

fn has_output() -> bool {
    // SAFETY: no pointers. Attaching fails if the parent has no console.
    unsafe {
        let given = GetStdHandle(STD_ERROR_HANDLE);
        given.is_ok_and(|h| !h.is_invalid() && !h.0.is_null())
            || AttachConsole(ATTACH_PARENT_PROCESS).is_ok()
    }
}

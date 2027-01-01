//! Started by a browser for Betterlink's extension, which it answers over
//! standard input and output. Links go on to the daemon like any other click.
#![windows_subsystem = "windows"]
#![cfg_attr(test, allow(clippy::unwrap_used))]

mod answer;
mod website;
mod wire;

use std::{io, process::ExitCode};

use answer::Bridge;
use betterlink_core::{bridge, log, sys};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if !bridge::is_from_extension(&args) {
        return ExitCode::FAILURE;
    }
    sys::keep_pipes_private();
    sys::make_dpi_aware();
    let mut bridge = Bridge::new(sys::starter());
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    loop {
        let result = match wire::read(&mut input) {
            Ok(Some(message)) => wire::write(&mut output, &bridge.answer(&message)),
            // The browser closed, or the extension has no more to ask.
            Ok(None) => return ExitCode::SUCCESS,
            Err(e) => Err(e),
        };
        if let Err(e) = result {
            log::write(&format!("the browser extension was cut off: {e}"));
            return ExitCode::FAILURE;
        }
    }
}

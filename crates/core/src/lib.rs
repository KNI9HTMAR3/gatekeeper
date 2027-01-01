//! Shared logic for the Betterlink shim, daemon and settings UI.
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod apps;
pub mod bridge;
pub mod clipboard;
pub mod config;
pub mod detect;
pub mod diagnostics;
pub mod former;
pub mod handoff;
#[cfg(feature = "history")]
pub mod history;
pub mod hotkey;
pub mod icon;
pub mod ipc;
pub mod launch;
pub mod log;
pub mod paths;
pub mod registry;
pub mod route;
pub mod rules;
pub mod schedule;
pub mod spaces;
pub mod spool;
pub mod suggest;
pub mod sys;
pub mod transfer;
#[cfg(feature = "update")]
pub mod update;
pub mod webapps;
pub mod weburl;

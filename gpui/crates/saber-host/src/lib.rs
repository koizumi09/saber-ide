//! Headless host services extracted from `src-tauri/src`: workspace file
//! operations, compiler process invocation, app config persistence, and
//! (later) OpenCode integration. Nothing in this crate depends on Tauri or GPUI.

pub mod config;
pub mod opencode;
pub mod terminal;
pub mod workspace;

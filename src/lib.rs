pub mod audio;
pub mod bench;
pub mod cli;
pub mod config;
pub mod connect;
pub mod control;
pub mod daemon;
pub mod desktop;
pub mod diagnostics;
pub mod frame;
pub mod host;
pub mod i18n;
pub mod mcp;
pub mod mcp_http;
pub mod models;
pub mod observe;
pub mod overlay;
pub mod recording;
#[cfg(target_os = "linux")]
pub mod session;
pub mod telemetry;
pub mod tray;
pub mod tui;
#[rustfmt::skip]
pub mod ui_copy;
pub mod window_capture;
#[cfg(all(test, target_os = "linux"))]
#[path = "../tests/fixtures/xvfb.rs"]
mod xvfb;

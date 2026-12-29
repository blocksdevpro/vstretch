//! Everything vstretch does, without its tray or window.
//!
//! [`engine`] is the way in: it runs on its own thread, owns the display, the
//! hotkey, game detection and the settings file, and tells the rest of the app
//! what is true through [`engine::Snapshot`].

#[cfg(not(windows))]
compile_error!("vstretch is Windows-only (uses Win32 display APIs)");

pub mod analytics;
mod autostretch;
pub mod config;
pub mod display;
pub mod engine;
pub mod game;
mod https;
mod last_error;
pub mod platform;
mod recovery;
mod startup;
mod update;
mod wake;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

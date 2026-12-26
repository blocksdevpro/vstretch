//! The part of vstretch that is always running.
//!
//! One thread owns the display, the hotkey, game detection, updates and the
//! settings file. The tray and the window never touch any of those. They send a
//! [`Command`] and draw the latest [`Snapshot`], so both always agree and
//! nothing slow can hold up the window.

mod logic;
mod report;
mod runner;
mod snapshot;

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context, Result};

pub use snapshot::{HotkeyProblem, Notice, Snapshot, Target, Trial, Update};

use crate::{
    config::Config,
    display::{self, Size},
    recovery,
};

/// Where a person flips the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// The Stretch switch.
    Window,
    Tray,
    Hotkey,
}

/// Something a person asked for in the tray or the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Stretch, or go native when already stretched. Ignored while switching.
    ///
    /// The snapshot says [`Snapshot::switching`] at once; the display changes
    /// after `delay`, which gives the window's switch time to move first.
    Flip {
        delay: Duration,
        by: Control,
    },
    /// Picks the size to stretch to, and switches to it when stretched now.
    /// A size the monitor refuses leaves the old one saved and on screen.
    Preset(Size),
    /// Remembers a custom size, then picks it like [`Command::Preset`].
    Custom(Size),
    /// Tries a size the monitor doesn't offer. [`Snapshot::trial`] says once it
    /// is on screen, and [`Command::KeepSize`] answers it.
    AddSize(Size),
    /// Adds the size on trial to the graphics driver and picks it, or goes back.
    KeepSize(bool),
    /// Takes a size out of the graphics driver that vstretch added.
    RemoveSize(Size),
    /// What native means. `None` follows the monitor.
    NativeSize(Option<Size>),
    /// Only used with a size set by hand. `None` follows the monitor.
    NativeRefresh(Option<u32>),
    /// `None` follows the native refresh rate.
    StretchRefresh(Option<u32>),
    StretchForGames(bool),
    NativeOnAltTab(bool),
    UseHotkey(bool),
    /// Text such as `Ctrl+Alt+S`. Keys another app holds keep the old hotkey
    /// and set [`Snapshot::hotkey_problem`].
    Hotkey(String),
    /// Releases the hotkey while the window listens for new keys.
    RecordHotkey(bool),
    StartWithWindows(bool),
    /// Anonymous usage data. Turning it off also deletes what was collected.
    ShareUsage(bool),
    CheckForUpdates,
    /// Installs the update in [`Update::Ready`], then asks to restart.
    InstallUpdate,
    /// The window opened: read again anything that may have changed outside.
    Refresh,
    /// Goes native if stretched, then sends [`Event::Exit`].
    Quit,
}

/// Something the rest of the app has to act on.
#[derive(Debug, Clone)]
pub enum Event {
    /// Sent only when something in the snapshot is different.
    Changed(Arc<Snapshot>),
    /// vstretch was opened again while it was already running.
    OpenWindow,
    /// The engine has let go of the display and the instance lock. Quit now,
    /// and start `Restart::executable` last if there is one.
    Exit(Option<Restart>),
}

/// The updated app to start once this one has gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restart {
    pub executable: PathBuf,
    /// True when the person pressed the button in the window, so it reopens.
    pub show_window: bool,
}

/// Sends commands to the engine from any thread. Cheap to clone.
#[derive(Clone)]
pub struct Handle(Arc<dyn Fn(Command) + Send + Sync>);

impl Handle {
    /// Wraps any receiver, so previews and tests can run without an engine.
    pub fn new(send: impl Fn(Command) + Send + Sync + 'static) -> Self {
        Self(Arc::new(send))
    }

    /// Never blocks. Does nothing once the engine has stopped.
    pub fn send(&self, command: Command) {
        (self.0)(command);
    }
}

/// How this launch turned out.
pub enum Start {
    /// This process now owns the display. Draw the snapshot, then follow the
    /// events given to [`start`].
    Running(Handle, Arc<Snapshot>),
    /// Another vstretch already runs with these settings. It was told to open
    /// its window unless this launch was quiet.
    AlreadyRunning,
}

/// Recovers an interrupted session, starts the engine thread, and waits for its
/// first snapshot. `quiet` launches never bring up another copy's window.
///
/// `on_event` runs on the engine thread and must return quickly.
pub fn start(quiet: bool, on_event: impl Fn(Event) + Send + 'static) -> Result<Start> {
    runner::start(quiet, on_event)
}

/// Switches the display once and exits, for `vstretch --auto`. Returns a line
/// for the console, such as `Stretch [1440x1080]`.
pub fn flip_once() -> Result<String> {
    let recovered = recovery::recover().context("recover interrupted display session")?;
    let config = Config::load().context("load settings for the display switch")?;
    // Recovering just went native. Flipping now would stretch right back.
    let mode = match recovered {
        Some(mode) => mode,
        None => display::toggle(&config.stretch, config.native.as_ref())?,
    };
    recovery::finish().context("finish display session")?;
    let name = if mode.size() == config.stretch.size() {
        "Stretch"
    } else {
        "Native"
    };
    Ok(format!("{name} [{}x{}]", mode.width, mode.height))
}

/// GPU and display details to paste in a bug report. Takes up to a second, so
/// call it off the UI thread. Never includes the Windows user name.
pub fn report(snapshot: Option<&Snapshot>) -> String {
    report::write(snapshot)
}

//! What the tray and the window draw.

use std::{sync::Arc, time::Instant};

use crate::{
    config::Config,
    display::{GpuVendor, Mode, Size},
    game::Game,
};

/// Everything that is true right now. The tray and the window show this and
/// nothing else, so they never disagree with the screen or with each other.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    /// The saved settings.
    pub config: Config,
    /// What the screen shows. `None` when Windows can't say.
    pub current: Option<Mode>,
    /// What the screen goes back to: set by hand, or the monitor's own.
    pub native: Option<Mode>,
    /// The monitor's own mode, for the Automatic labels.
    pub panel: Option<Mode>,
    /// Every mode the monitor can be switched to. Empty when unknown.
    pub modes: Arc<[Mode]>,
    pub vendor: GpuVendor,
    /// True only once Windows confirms that the screen is stretched.
    pub stretched: bool,
    /// Set while the display is changing.
    pub switching: Option<Target>,
    /// Native now, and the next game to open will stretch the screen.
    pub waiting: bool,
    /// The game this stretch is for.
    pub stretched_for: Option<&'static Game>,
    /// Supported games that are open.
    pub running: Vec<&'static Game>,
    /// A new size is on screen, and someone has to say whether to keep it.
    pub trial: Option<Trial>,
    /// Sizes the graphics driver didn't take.
    pub refused: Vec<Size>,
    /// Something just went wrong. Clears by itself after five seconds.
    pub notice: Option<Notice>,
    pub hotkey_problem: Option<HotkeyProblem>,
    /// What Windows has registered, not only what was asked for.
    pub starts_with_windows: bool,
    /// Whether anonymous usage data is shared. `None` in builds that can't.
    pub shares_usage: Option<bool>,
    pub update: Update,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Stretch,
    Native,
}

/// A size the monitor doesn't offer, while it is tried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trial {
    pub size: Size,
    /// Without an answer the screen goes back then.
    pub ends: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// The monitor or its driver refused this size. The old one is kept.
    CantUse(Size),
    /// The size is on screen, but the driver left black bars around it.
    CantFill,
    /// The graphics driver didn't take a size the monitor doesn't offer.
    CantAdd(Size),
    CantRemove(Size),
    CantGoNative,
    /// Windows didn't say what native is, so there is no way back.
    NativeUnknown,
    CantSave,
    CantChangeStartup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyProblem {
    Taken,
    /// The text in the settings file isn't a hotkey.
    Invalid,
}

/// Versions are plain, such as `2.1.0`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Update {
    /// Nobody has looked yet, or a quiet check failed.
    #[default]
    Unknown,
    Checking,
    Latest,
    Ready(String),
    Installing(String),
    /// Quit was asked while installing; exits once the install finishes.
    Finishing(String),
    /// Only after the person asked for a check.
    CheckFailed,
    InstallFailed(String),
}

impl Snapshot {
    /// The size picked for stretching.
    pub fn stretch_size(&self) -> Size {
        self.config.stretch.size()
    }

    /// Whether vstretch can add sizes to this graphics card's driver at all.
    pub fn adds_sizes(&self) -> bool {
        self.vendor == GpuVendor::Nvidia && self.panel.is_some() && !self.modes.is_empty()
    }

    /// Whether [`Command::AddSize`](super::Command::AddSize) would try this size
    /// now. The screen never changes for that while a game is open, and
    /// vstretch can't start a second time while an update replaces it.
    pub fn can_add(&self, size: Size) -> bool {
        self.adds_sizes()
            && self.running.is_empty()
            && !self.is_installing()
            && !self.refused.contains(&size)
            && !self.modes.iter().any(|mode| mode.size() == size)
    }

    /// Whether vstretch added this size and can take it out again now. The same
    /// goes for this as for adding.
    pub fn can_remove(&self, size: Size) -> bool {
        self.config.added.iter().any(|added| added.size() == size)
            && self.modes.iter().any(|mode| mode.size() == size)
            && self.running.is_empty()
            && !self.is_installing()
    }

    fn is_installing(&self) -> bool {
        matches!(self.update, Update::Installing(_) | Update::Finishing(_))
    }

    /// The line under the Stretch switch, also used by the tray's tooltip. While
    /// the display is changing it still says what was there before.
    pub fn status(&self) -> String {
        if let Some(notice) = self.notice {
            return notice.text();
        }
        if let Some(trial) = self.trial {
            return format!("Trying {}", trial.size);
        }
        let Some(current) = self.current else {
            return "Can’t read your screen".into();
        };
        if self.stretched {
            return match self.stretched_for {
                Some(game) => format!("{} in {}", current.size(), game.short_name),
                None => current.size().to_string(),
            };
        }
        let is_native = self
            .native
            .is_some_and(|native| native.size() == current.size());
        match (is_native, self.waiting) {
            (true, true) => "Native until a game opens".into(),
            (true, false) => format!("Native, {}", current.size()),
            // Someone picked another size in Windows itself.
            (false, _) => current.size().to_string(),
        }
    }
}

impl Notice {
    fn text(self) -> String {
        match self {
            Self::CantUse(size) => format!("Can’t use {size}"),
            Self::CantFill => "Can’t fill the screen".into(),
            Self::CantAdd(size) => format!("Can’t add {size}"),
            Self::CantRemove(size) => format!("Can’t remove {size}"),
            Self::CantGoNative => "Can’t go native".into(),
            Self::NativeUnknown => "Can’t tell what native is".into(),
            Self::CantSave => "Can’t save settings".into(),
            Self::CantChangeStartup => "Can’t change startup".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GAMES;

    const NATIVE: Mode = Mode {
        width: 2560,
        height: 1440,
        refresh: 180,
    };
    const STRETCHED: Mode = Mode {
        width: 1920,
        height: 1440,
        refresh: 180,
    };

    fn native() -> Snapshot {
        Snapshot {
            config: Config::default(),
            current: Some(NATIVE),
            native: Some(NATIVE),
            panel: Some(NATIVE),
            modes: Arc::new([NATIVE, STRETCHED]),
            vendor: GpuVendor::Nvidia,
            stretched: false,
            switching: None,
            waiting: true,
            stretched_for: None,
            running: Vec::new(),
            trial: None,
            refused: Vec::new(),
            notice: None,
            hotkey_problem: None,
            starts_with_windows: true,
            shares_usage: Some(true),
            update: Update::Latest,
        }
    }

    #[test]
    fn status_says_what_the_screen_shows() {
        let mut now = native();
        assert_eq!(now.status(), "Native until a game opens");
        now.waiting = false;
        assert_eq!(now.status(), "Native, 2560\u{a0}×\u{a0}1440");
        now.current = Some(STRETCHED);
        now.stretched = true;
        assert_eq!(now.status(), "1920\u{a0}×\u{a0}1440");
        now.stretched_for = Some(&GAMES[1]);
        assert_eq!(now.status(), "1920\u{a0}×\u{a0}1440 in CS2");
        now.switching = Some(Target::Native);
        assert_eq!(now.status(), "1920\u{a0}×\u{a0}1440 in CS2");
        now.notice = Some(Notice::CantUse(Size::new(1440, 1080)));
        assert_eq!(now.status(), "Can’t use 1440\u{a0}×\u{a0}1080");
    }

    #[test]
    fn status_never_calls_another_size_native() {
        let mut now = native();
        now.current = Some(Mode {
            width: 1280,
            height: 720,
            refresh: 60,
        });
        assert_eq!(now.status(), "1280\u{a0}×\u{a0}720");
        now.current = None;
        assert_eq!(now.status(), "Can’t read your screen");
    }
}

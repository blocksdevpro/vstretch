//! What the tray and the window draw.

use std::sync::Arc;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    /// The monitor or its driver refused this size. The old one is kept.
    CantUse(Size),
    /// The size is on screen, but the driver left black bars around it.
    CantFill,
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
    /// Only after the person asked for a check.
    CheckFailed,
    InstallFailed(String),
}

impl Snapshot {
    /// The size picked for stretching.
    pub fn stretch_size(&self) -> Size {
        self.config.stretch.size()
    }

    /// The line under the Stretch switch, also used by the tray's tooltip. While
    /// the display is changing it still says what was there before.
    pub fn status(&self) -> String {
        if let Some(notice) = self.notice {
            return notice.text();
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

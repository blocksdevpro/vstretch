//! Everything vstretch can report. What isn't here is never sent.
//!
//! Names are `category:object_action` and properties `object_adjective`, which
//! is what PostHog suggests. Values are sizes, times, switches and fixed words:
//! never a name, a path, a hotkey or the text of an error. README.md tells
//! people the same, so change both together.

use std::time::Duration;

use serde_json::{Value, json};

use super::crash::Crash;
use crate::{
    config::{Config, Profile, hotkey::DEFAULT_HOTKEY},
    display::Size,
    engine::{Control, Notice},
    game::Game,
};

/// Why the screen changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cause {
    By(Control),
    Game,
    GameClosed,
    AltTab,
    /// Stretching for games was turned off during a game.
    Option,
    Quit,
    Update,
    /// Not vstretch: Windows, a game or the person.
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Event {
    /// The first start on this PC.
    Installed,
    /// The first start of another version.
    Updated {
        from: String,
    },
    /// Once a day while vstretch runs, with the settings of that moment.
    Day(Box<Config>),
    Crashed(Crash),
    UpdateFailed {
        to: String,
    },
    /// The person was told that something didn't work.
    Problem(Notice),
    Stretched {
        by: Cause,
        size: Size,
        refresh: u32,
        game: Option<&'static Game>,
        /// How long Windows took to switch.
        took: Duration,
    },
    WentNative {
        by: Cause,
        /// How long it was stretched, unless that began before vstretch did.
        after: Option<Duration>,
    },
    GameOpened(&'static Game),
    GameClosed {
        game: &'static Game,
        after: Duration,
        /// The screen was stretched at some time during the game.
        stretched: bool,
    },
    WindowOpened,
    OptionChanged {
        name: &'static str,
        value: String,
    },
}

impl Event {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Self::Installed => "app:install",
            Self::Updated { .. } => "app:update",
            Self::Day(_) => "app:day_start",
            // PostHog's own name, so crashes show up under Error tracking.
            Self::Crashed(_) => "$exception",
            Self::UpdateFailed { .. } => "app:update_fail",
            Self::Problem(_) => "app:problem_show",
            Self::Stretched { .. } => "display:stretch_start",
            Self::WentNative { .. } => "display:stretch_end",
            Self::GameOpened(_) => "game:session_start",
            Self::GameClosed { .. } => "game:session_end",
            Self::WindowOpened => "settings:window_open",
            Self::OptionChanged { .. } => "settings:option_change",
        }
    }

    pub(super) fn properties(&self) -> Value {
        match self {
            Self::Installed | Self::WindowOpened => json!({}),
            Self::Updated { from } => json!({ "previous_version": from }),
            Self::Day(config) => json!({
                "stretch_size": plain(config.stretch.size()),
                "stretch_refresh_rate": rate(&config.stretch),
                "is_native_automatic": config.native.is_none(),
                "is_game_stretch_on": config.auto_stretch,
                "is_alt_tab_native_on": config.restore_on_alt_tab,
                "is_hotkey_on": config.hotkey_enabled,
                "is_hotkey_default": config.hotkey == DEFAULT_HOTKEY,
                "is_startup_on": config.start_with_windows == Some(true),
            }),
            Self::Crashed(crash) => crash.properties(),
            Self::UpdateFailed { to } => json!({ "target_version": to }),
            Self::Problem(notice) => match notice {
                Notice::CantUse(size) => {
                    json!({ "problem_name": "size_refused", "stretch_size": plain(*size) })
                }
                Notice::CantAdd(size) => {
                    json!({ "problem_name": "size_not_added", "stretch_size": plain(*size) })
                }
                Notice::CantRemove(size) => {
                    json!({ "problem_name": "size_not_removed", "stretch_size": plain(*size) })
                }
                Notice::CantFill => json!({ "problem_name": "black_bars" }),
                Notice::CantGoNative => json!({ "problem_name": "native_refused" }),
                Notice::NativeUnknown => json!({ "problem_name": "native_unknown" }),
                Notice::CantSave => json!({ "problem_name": "settings_not_saved" }),
                Notice::CantChangeStartup => json!({ "problem_name": "startup_not_changed" }),
            },
            Self::Stretched {
                by,
                size,
                refresh,
                game,
                took,
            } => json!({
                "trigger_name": by.name(),
                "stretch_size": plain(*size),
                "stretch_refresh_rate": refresh.to_string(),
                "game_name": game.map(|game| game.short_name),
                "switch_duration_ms": took.as_millis() as u64,
            }),
            Self::WentNative { by, after } => json!({
                "trigger_name": by.name(),
                "stretch_duration_seconds": after.map(|after| after.as_secs()),
            }),
            Self::GameOpened(game) => json!({ "game_name": game.short_name }),
            Self::GameClosed {
                game,
                after,
                stretched,
            } => json!({
                "game_name": game.short_name,
                "session_duration_seconds": after.as_secs(),
                "has_stretched": stretched,
            }),
            Self::OptionChanged { name, value } => {
                json!({ "option_name": name, "option_value": value })
            }
        }
    }

    /// One event for every option a person just changed.
    pub(crate) fn changes(old: &Config, new: &Config) -> Vec<Self> {
        let mut events = Vec::new();
        let mut changed = |name, is_different: bool, value: String| {
            if is_different {
                events.push(Self::OptionChanged { name, value });
            }
        };
        let on = |on| if on { "on" } else { "off" }.to_owned();

        let size = new.stretch.size();
        let is_other_size = old.stretch.size() != size;
        changed("stretch_size", is_other_size, plain(size));
        // Another size starts with an automatic rate. Nobody chose that.
        let is_other_rate = !is_other_size && old.stretch.refresh != new.stretch.refresh;
        changed("stretch_refresh_rate", is_other_rate, rate(&new.stretch));

        let native = |config: &Config| config.native.as_ref().map(Profile::size);
        let is_other_native = native(old) != native(new);
        let size = native(new).map_or("automatic".into(), plain);
        changed("native_size", is_other_native, size);
        if let (false, Some(before), Some(now)) = (is_other_native, &old.native, &new.native) {
            let is_other_rate = before.refresh != now.refresh;
            changed("native_refresh_rate", is_other_rate, rate(now));
        }

        let is_default = new.hotkey == DEFAULT_HOTKEY;
        let keys = if is_default { "default" } else { "custom" }.to_owned();
        changed("hotkey", old.hotkey != new.hotkey, keys);
        for (name, before, now) in [
            ("game_stretch", old.auto_stretch, new.auto_stretch),
            (
                "alt_tab_native",
                old.restore_on_alt_tab,
                new.restore_on_alt_tab,
            ),
            ("hotkey_use", old.hotkey_enabled, new.hotkey_enabled),
            (
                "startup",
                old.start_with_windows == Some(true),
                new.start_with_windows == Some(true),
            ),
        ] {
            changed(name, before != now, on(now));
        }
        events
    }
}

impl Cause {
    fn name(self) -> &'static str {
        match self {
            Self::By(Control::Window) => "window",
            Self::By(Control::Tray) => "tray",
            Self::By(Control::Hotkey) => "hotkey",
            Self::Game => "game",
            Self::GameClosed => "game_close",
            Self::AltTab => "alt_tab",
            Self::Option => "option",
            Self::Quit => "quit",
            Self::Update => "update",
            Self::Other => "other",
        }
    }
}

/// `1920x1440`, which is easier to filter by than the way people see it.
pub(super) fn plain(size: Size) -> String {
    format!("{}x{}", size.width, size.height)
}

/// Always text, because a property should keep one type.
fn rate(profile: &Profile) -> String {
    profile
        .refresh
        .map_or("automatic".into(), |rate| rate.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(name: &'static str, value: &str) -> Event {
        Event::OptionChanged {
            name,
            value: value.into(),
        }
    }

    #[test]
    fn only_options_a_person_changed_are_reported() {
        let old = Config {
            stretch: Profile {
                refresh: Some(144),
                ..Profile::new(1440, 1080)
            },
            start_with_windows: None,
            ..Config::default()
        };
        assert_eq!(Event::changes(&old, &old), []);
        // The rate went back to automatic on its own, and startup stays off.
        let new = Config {
            stretch: Profile::new(1920, 1440),
            start_with_windows: Some(false),
            ..old.clone()
        };
        assert_eq!(
            Event::changes(&old, &new),
            [changed("stretch_size", "1920x1440")]
        );
        let new = Config {
            native: Some(Profile::new(2560, 1440)),
            auto_stretch: false,
            start_with_windows: Some(true),
            ..old.clone()
        };
        assert_eq!(
            Event::changes(&old, &new),
            [
                changed("native_size", "2560x1440"),
                changed("game_stretch", "off"),
                changed("startup", "on"),
            ]
        );
    }

    #[test]
    fn a_hotkey_is_never_spelled_out() {
        let old = Config::default();
        let new = Config {
            hotkey: "Ctrl+Shift+Q".into(),
            ..old.clone()
        };
        let events = Event::changes(&old, &new);
        assert_eq!(events, [changed("hotkey", "custom")]);
        assert_eq!(
            Event::changes(&new, &old),
            [changed("hotkey", "default")],
            "going back is a change too"
        );
        let day = Event::Day(Box::new(new)).properties().to_string();
        assert!(!day.contains("Shift"), "{day}");
    }
}

//! Settings that don't touch the display: they show at once and save after.

use super::{Engine, HotkeyProblem, Notice, System};
use crate::{
    autostretch::AutoStretch,
    config::{Config, hotkey},
    last_error,
};

impl<S: System> Engine<S> {
    /// Uses `next` at once, then saves it. Goes back if saving fails.
    pub(super) fn store(&mut self, next: Config) -> bool {
        let old = std::mem::replace(&mut self.config, next);
        self.publish();
        match self.system.save(&self.config) {
            Ok(()) => true,
            Err(error) => {
                self.config = old;
                self.fail(Notice::CantSave, format!("{error:#}"));
                false
            }
        }
    }

    pub(super) fn set_stretch_for_games(&mut self, on: bool) {
        let next = Config {
            auto_stretch: on,
            ..self.config.clone()
        };
        if next == self.config || !self.store(next) {
            return;
        }
        // Turning it on during a game means this game too, even after the
        // person went native by hand.
        if on && self.auto == AutoStretch::PausedUntilSessionEnds {
            self.auto = AutoStretch::Ready;
        }
        self.follow_games();
    }

    pub(super) fn set_native_on_alt_tab(&mut self, on: bool) {
        let next = Config {
            restore_on_alt_tab: on,
            ..self.config.clone()
        };
        if next != self.config && self.store(next) {
            self.follow_games();
        }
    }

    pub(super) fn set_start_with_windows(&mut self, on: bool) {
        let was = self.starts_with_windows;
        if let Err(error) = self.system.set_starts_with_windows(on) {
            self.starts_with_windows = self.system.starts_with_windows();
            self.fail(Notice::CantChangeStartup, format!("{error:#}"));
            return;
        }
        self.starts_with_windows = self.system.starts_with_windows();
        let next = Config {
            start_with_windows: Some(on),
            ..self.config.clone()
        };
        if next != self.config && !self.store(next) {
            // The file still says the old thing, so Windows should too.
            if let Err(error) = self.system.set_starts_with_windows(was) {
                last_error::record(&format!("{error:#}"));
            }
            self.starts_with_windows = self.system.starts_with_windows();
        }
    }

    pub(super) fn use_hotkey(&mut self, on: bool) {
        let next = Config {
            hotkey_enabled: on,
            ..self.config.clone()
        };
        if next != self.config {
            self.store(next);
        }
        self.recording = false;
        self.hotkey_problem = self.register_hotkey();
    }

    /// Tries the new keys, and goes back to the old ones if they are taken.
    pub(super) fn set_hotkey(&mut self, text: &str) {
        self.recording = false;
        let problem = match hotkey::canonical(text) {
            Ok(text) => {
                let next = Config {
                    hotkey: text,
                    ..self.config.clone()
                };
                let old = std::mem::replace(&mut self.config, next.clone());
                let problem = self.register_hotkey();
                self.config = old;
                if problem.is_none() && (next == self.config || self.store(next)) {
                    self.hotkey_problem = None;
                    return;
                }
                problem
            }
            Err(error) => {
                last_error::record(&format!("{error:#}"));
                Some(HotkeyProblem::Invalid)
            }
        };
        let old_problem = self.register_hotkey();
        self.hotkey_problem = problem.or(old_problem);
    }

    pub(super) fn record_hotkey(&mut self, on: bool) {
        // The window may say it stopped listening after sending new keys. That
        // must not hide what went wrong with them.
        if on != self.recording {
            self.recording = on;
            self.hotkey_problem = self.register_hotkey();
        }
    }

    /// Holds exactly the hotkey the settings ask for right now.
    pub(super) fn register_hotkey(&mut self) -> Option<HotkeyProblem> {
        let text = self.config.hotkey.trim();
        let wanted = self.config.hotkey_enabled && !self.recording && !text.is_empty();
        let keys = wanted.then(|| hotkey::parse(text)).transpose();
        let (problem, error) = match keys {
            Ok(keys) => (HotkeyProblem::Taken, self.system.set_hotkey(keys).err()?),
            Err(error) => {
                // Letting go of the old one can't be refused.
                let _ = self.system.set_hotkey(None);
                (HotkeyProblem::Invalid, error)
            }
        };
        last_error::record(&format!("hotkey: {error:#}"));
        Some(problem)
    }

    /// The settings file was changed by someone else, and is valid.
    pub(in crate::engine) fn settings_edited(&mut self, config: Config) {
        if config == self.config || self.leaving.is_some() {
            return;
        }
        let old = std::mem::replace(&mut self.config, config);
        if (&old.hotkey, old.hotkey_enabled) != (&self.config.hotkey, self.config.hotkey_enabled) {
            self.hotkey_problem = self.register_hotkey();
        }
        if old.native != self.config.native {
            self.go_back_to_new_native();
        }
        self.follow_games();
        self.settle();
    }

    /// Reads again what may have changed without Windows saying so.
    pub(super) fn refresh(&mut self) {
        self.read_screen();
        self.starts_with_windows = self.system.starts_with_windows();
        // The other app may have let go of the keys by now.
        if self.hotkey_problem == Some(HotkeyProblem::Taken) && !self.recording {
            self.hotkey_problem = self.register_hotkey();
        }
        self.follow_games();
    }
}

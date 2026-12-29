//! Adds sizes to the graphics driver that the monitor doesn't offer, and takes
//! them out again.
//!
//! A new size is on screen for a moment before it counts: someone has to say
//! that it looks right. Whatever else happens meanwhile is a no. The settings
//! remember which sizes vstretch added, because only those may be removed.

use std::time::Duration;

use anyhow::ensure;

use super::{Engine, Notice, System, Target};
use crate::{
    config::{Config, Profile, presets},
    display::{Mode, Size},
    engine::{Command, Trial},
    last_error,
};

/// How long a new size waits for a yes.
pub(super) const TRIAL_TIME: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy)]
pub(super) struct OnTrial {
    pub(super) shown: Trial,
    /// What the screen goes back to.
    before: Option<Mode>,
    /// The screen was stretched until the trial, and will be again.
    pub(super) was_stretched: bool,
}

impl<S: System> Engine<S> {
    /// Tries a size on screen. [`Engine::end_trial`] follows.
    pub(super) fn add_size(&mut self, size: Size) {
        if !self.snapshot().can_add(size) {
            return;
        }
        self.stop_waking();
        let was_stretched = self.is_stretched();
        if was_stretched && let Err(error) = self.show_native() {
            self.fail(Notice::CantGoNative, format!("{error:#}"));
            return;
        }
        let before = self.screen.current;
        match self.change(Target::Stretch, |system| system.try_size(size)) {
            Ok(()) => {
                self.shown = Some(size);
                let ends = self.system.now() + TRIAL_TIME;
                self.trial = Some(OnTrial {
                    shown: Trial { size, ends },
                    before,
                    was_stretched,
                });
            }
            Err(error) => {
                self.go_back_to(before);
                self.refuse(size, format!("{error:#}"));
                self.stretch_as_before(was_stretched);
            }
        }
    }

    /// What is left to do for a command that arrives during a trial. Switching
    /// by hotkey or from the tray says no to the size, and nothing else changes
    /// the display before there is an answer.
    pub(super) fn answer_trial(&mut self, command: Command) -> Option<Command> {
        if self.trial.is_none() {
            return Some(command);
        }
        match command {
            Command::KeepSize(keep) => self.end_trial(keep),
            Command::Flip { .. } => self.end_trial(false),
            Command::Quit => {
                self.drop_trial();
                return Some(command);
            }
            Command::Preset(_)
            | Command::Custom(_)
            | Command::AddSize(_)
            | Command::RemoveSize(_)
            | Command::NativeSize(_)
            | Command::NativeRefresh(_)
            | Command::StretchRefresh(_)
            | Command::InstallUpdate { .. } => {}
            _ => return Some(command),
        }
        None
    }

    /// Goes back to what was there before the trial. `keep` adds the size and
    /// picks it, as if it had been in the list all along.
    pub(super) fn end_trial(&mut self, keep: bool) {
        let Some(trial) = self.trial.take() else {
            return;
        };
        let size = trial.shown.size;
        if keep {
            let kept = self.change(Target::Native, S::keep_size);
            if let Ok(kept) = &kept
                && let Err(error) = &kept.restored
            {
                last_error::record(&format!("going back after adding {size}: {error:#}"));
            }
            self.go_back_to(trial.before);
            match kept {
                Ok(kept) => self.remember_added(kept.mode),
                Err(error) => self.refuse(size, format!("{error:#}")),
            }
        } else {
            let undone = self.change(Target::Native, S::undo_size);
            self.go_back_to(trial.before);
            if let Err(error) = undone {
                last_error::record(&format!("{error:#}"));
            }
        }
        self.stretch_as_before(trial.was_stretched);
    }

    /// Ends the trial when vstretch is about to leave. It stays native then.
    pub(super) fn drop_trial(&mut self) {
        if let Some(trial) = &mut self.trial {
            trial.was_stretched = false;
        }
        self.end_trial(false);
    }

    /// The driver has done this already, unless something went wrong with it.
    fn go_back_to(&mut self, before: Option<Mode>) {
        let current = self.screen.current;
        let is_back = |before: &Mode| current.is_some_and(|now| now.matches_approx(*before));
        let Some(before) = before.filter(|before| !is_back(before)) else {
            return;
        };
        let result = if Some(before) == self.native() {
            self.show_native()
        } else {
            self.change(Target::Native, |system| system.give_back(before))
        };
        let result = result.and_then(|applied| {
            ensure!(
                applied.matches_approx(before),
                "Windows applied {} instead of {}",
                applied.label(),
                before.label()
            );
            Ok(())
        });
        if let Err(error) = result {
            self.fail(Notice::CantGoNative, format!("{error:#}"));
        }
    }

    /// `mode` is what the driver saved. Unless it is remembered here, it has to
    /// go again: nobody could ever remove it.
    fn remember_added(&mut self, mode: Mode) {
        let size = mode.size();
        let added = Profile {
            refresh: Some(mode.refresh),
            ..Profile::new(size.width, size.height)
        };
        self.read_screen();
        if self.screen.panel.is_none() || !self.offers(size, None) {
            self.take_out(&added);
            self.refuse(size, "the driver kept it, but Windows doesn't list it");
            return;
        }
        let mut next = Config {
            stretch: Profile::new(size.width, size.height),
            ..self.config.clone()
        };
        next.added.retain(|old| old.size() != size);
        next.added.push(added.clone());
        if !self.store(next) {
            self.take_out(&added);
        }
    }

    pub(super) fn remove_size(&mut self, size: Size) {
        let added = self.config.added.iter().find(|added| added.size() == size);
        let Some(added) = added.cloned() else {
            return;
        };
        if !self.games.running.is_empty() || self.updates.is_installing() {
            return;
        }
        // The stretch to bring back could be the size that goes away.
        self.stop_waking();
        if self.config.native.as_ref().map(Profile::size) == Some(size) {
            self.set_native_size(None);
        }
        if self.screen.current.map(Mode::size) == Some(size)
            && let Err(error) = self.show_native()
        {
            self.fail(Notice::CantGoNative, format!("{error:#}"));
            return;
        }
        if self.screen.current.map(Mode::size) == Some(size) || !self.take_out(&added) {
            return;
        }
        let mut next = self.config.clone();
        next.added.retain(|added| added.size() != size);
        if !self.offers(size, None) {
            if next.stretch.size() == size {
                next.stretch = presets::best_default_stretch(&self.screen.modes, self.screen.panel);
            }
            next.custom = next.custom.filter(|custom| custom.size() != size);
        }
        self.store(next);
    }

    fn take_out(&mut self, added: &Profile) -> bool {
        let mode = Mode {
            width: added.width,
            height: added.height,
            refresh: added.refresh.unwrap_or_default(),
        };
        let removed = self.system.remove_size(mode);
        self.read_screen();
        if let Err(error) = &removed {
            self.fail(Notice::CantRemove(added.size()), format!("{error:#}"));
        }
        removed.is_ok()
    }

    fn refuse(&mut self, size: Size, cause: impl std::fmt::Display) {
        if !self.refused.contains(&size) {
            self.refused.push(size);
        }
        self.fail(Notice::CantAdd(size), cause);
    }

    /// Brings back the stretch from before a trial, with the size picked now.
    fn stretch_as_before(&mut self, was_stretched: bool) {
        if !was_stretched || !self.is_native() {
            return;
        }
        // Whatever went wrong before this is still what people should read.
        let notice = self.notice;
        let before = self.screen.current;
        let profile = self.config.stretch.clone();
        match self.show_stretch(&profile) {
            Ok(_) => self.notice = notice.or(self.notice),
            Err(error) => {
                self.put_back(before, Target::Native);
                self.fail(Notice::CantUse(profile.size()), format!("{error:#}"));
            }
        }
    }
}

//! Looks for a new version, installs it, and restarts into it.

use std::time::{Duration, Instant};

use anyhow::Result;

use super::{Engine, Leave, System, Target, Update};
use crate::{
    analytics::{Cause, Event},
    last_error,
    update::Release,
};

/// How often to look without being asked.
const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);

pub(super) struct Updates {
    /// What the window says. Checks nobody asked for don't show up here until
    /// they have found something.
    pub(super) shown: Update,
    /// The newer version that was found.
    release: Option<Release>,
    next_check: Instant,
    checking: bool,
    /// The person pressed the button and waits for an answer.
    asked: bool,
    /// The update was installed from the window, so that comes back with it.
    show_window: bool,
    /// The person quit while an update was being installed.
    pub(super) quitting: bool,
}

impl Updates {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            shown: Update::Unknown,
            release: None,
            next_check: now,
            checking: false,
            asked: false,
            show_window: false,
            quitting: false,
        }
    }

    pub(super) fn is_installing(&self) -> bool {
        matches!(self.shown, Update::Installing(_) | Update::Finishing(_))
    }

    /// Leaves once the installation is over.
    pub(super) fn finish(&mut self) {
        self.quitting = true;
        if let Update::Installing(version) = &mut self.shown {
            self.shown = Update::Finishing(std::mem::take(version));
        }
    }

    pub(super) fn next_check(&self) -> Option<Instant> {
        (!self.checking && !self.is_installing()).then_some(self.next_check)
    }
}

impl<S: System> Engine<S> {
    pub(super) fn check_for_updates(&mut self) {
        if !self.updates.is_installing() {
            self.updates.asked = true;
            self.updates.shown = Update::Checking;
            self.check_quietly();
        }
    }

    pub(super) fn check_quietly(&mut self) {
        // A check that is already on its way answers this question too.
        if !std::mem::replace(&mut self.updates.checking, true) {
            self.updates.next_check = self.system.now() + CHECK_EVERY;
            self.system.check_for_update();
        }
    }

    pub(in crate::engine) fn update_checked(&mut self, found: Result<Option<Release>>) {
        self.updates.checking = false;
        let asked = std::mem::take(&mut self.updates.asked);
        if self.updates.is_installing() {
            return;
        }
        match found {
            Ok(release) => {
                self.updates.shown = match &release {
                    Some(release) => Update::Ready(release.version.to_string()),
                    None => Update::Latest,
                };
                self.updates.release = release;
            }
            Err(error) => {
                last_error::record(&format!("update check: {error:#}"));
                if asked {
                    self.updates.shown = Update::CheckFailed;
                } else if self.updates.shown == Update::Latest {
                    self.updates.shown = Update::Unknown;
                }
            }
        }
        self.settle();
    }

    pub(super) fn install_update(&mut self, show_window: bool) {
        if self.updates.is_installing() {
            return;
        }
        if let Some(release) = self.updates.release.clone() {
            self.updates.shown = Update::Installing(release.version.to_string());
            self.updates.show_window = show_window;
            self.publish();
            self.system.install_update(release);
        }
    }

    pub(in crate::engine) fn update_installed(&mut self, result: Result<()>) {
        let (Update::Installing(version) | Update::Finishing(version)) = &self.updates.shown else {
            return;
        };
        let version = version.clone();
        if let Err(error) = &result {
            last_error::record(&format!("installing {version}: {error:#}"));
            self.note(Event::UpdateFailed {
                to: version.clone(),
            });
        }
        if self.updates.quitting {
            self.leaving = Some(Leave::Quit);
        } else if result.is_ok() {
            self.restart(self.updates.show_window);
        } else {
            self.updates.shown = Update::InstallFailed(version);
            self.settle();
        }
    }

    /// Someone else put another version in this one's place. Answers whether
    /// the engine leaves for it: not while it installs an update itself, and not
    /// when it leaves anyway.
    pub(in crate::engine) fn executable_replaced(&mut self) -> bool {
        if self.updates.is_installing() || self.updates.quitting || self.leaving.is_some() {
            return false;
        }
        self.restart(false);
        true
    }

    /// Gives back only what a game's session changed. A stretch made by hand
    /// stays, because the new version finds it a moment later.
    fn restart(&mut self, show_window: bool) {
        self.drop_trial();
        self.stop_waking();
        self.flip_at = None;
        self.switching = None;
        self.read_current();
        let desktop = self
            .screen
            .current
            .and_then(|current| self.auto.restore_on_exit(current));
        if let Some(desktop) = desktop
            && let Err(error) = self.change(Target::Native, |system| system.give_back(desktop))
        {
            last_error::record(&format!("going native before a restart: {error:#}"));
        }
        self.usage.cause = Some(Cause::Update);
        self.leaving = Some(Leave::Restart { show_window });
        self.note_screen();
    }
}

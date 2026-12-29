//! Changes the display because a person asked for it.
//!
//! One rule runs through all of it: a size or a rate is saved only after the
//! screen showed it. When Windows refuses, the old one stays saved and comes
//! back on screen.

use std::time::Duration;

use anyhow::{Context, Result, ensure};

use super::{Engine, Leave, Notice, System, Target};
use crate::{
    analytics::Cause,
    config::{Config, Profile},
    display::{self, Mode, Size},
    last_error,
};

impl<S: System> Engine<S> {
    /// Says where the screen is going now, and goes there after `delay`.
    pub(super) fn flip(&mut self, delay: Duration, by: Cause) {
        // Neither way works without knowing the way back.
        if self.native().is_none() {
            self.fail(Notice::NativeUnknown, "Windows didn't report a native mode");
            return;
        }
        let target = if self.is_stretched() {
            Target::Native
        } else {
            Target::Stretch
        };
        // An explicit choice outranks anything remembered from before sleep.
        self.stop_waking();
        self.usage.flipped_by = Some(by);
        self.switching = Some(target);
        self.flip_at = Some(self.system.now() + delay);
        self.publish();
        if delay.is_zero() {
            self.finish_flip();
        }
    }

    /// Carries out the flip that [`Engine::flip`] announced.
    pub(super) fn finish_flip(&mut self) {
        self.flip_at = None;
        self.usage.cause = self.usage.flipped_by.take();
        let before = self.screen.current;
        match self.switching {
            Some(Target::Stretch) => {
                let profile = self.config.stretch.clone();
                match self.show_stretch(&profile) {
                    Ok(_) => self.auto.manual_choice(),
                    Err(error) => {
                        self.put_back(before, Target::Native);
                        self.fail(Notice::CantUse(profile.size()), format!("{error:#}"));
                    }
                }
            }
            Some(Target::Native) => match self.show_native() {
                Ok(_) => self.auto.manual_choice(),
                Err(error) => self.fail(Notice::CantGoNative, format!("{error:#}")),
            },
            None => {}
        }
        // Native can become unknown during the delay. Then nothing changed, and
        // nothing else would end this.
        self.switching = None;
        self.follow_games();
    }

    pub(super) fn pick(&mut self, size: Size) {
        self.pick_on_top_of(self.config.clone(), size);
    }

    pub(super) fn pick_custom(&mut self, size: Size) {
        let next = Config {
            custom: Some(Profile::new(size.width, size.height)),
            ..self.config.clone()
        };
        self.pick_on_top_of(next, size);
    }

    fn pick_on_top_of(&mut self, mut next: Config, size: Size) {
        if next.stretch.size() != size {
            // The old rate was chosen for the old size.
            next.stretch = Profile::new(size.width, size.height);
        }
        let on_screen = self.screen.current.map(Mode::size) == Some(size);
        if self.is_stretched() && !(on_screen && next.stretch == self.config.stretch) {
            self.show_and_store(next);
        } else if next != self.config {
            self.store(next);
        }
    }

    pub(super) fn set_stretch_rate(&mut self, rate: Option<u32>) {
        let mut next = self.config.clone();
        next.stretch.refresh = rate;
        if next == self.config {
            return;
        }
        let size = next.stretch.size();
        if rate.is_some() && !self.offers(size, rate) {
            self.fail(
                Notice::CantUse(size),
                format!("the monitor doesn't offer {size} at {rate:?} Hz"),
            );
        } else if self.is_stretched() {
            self.show_and_store(next);
        } else {
            self.store(next);
        }
    }

    /// Shows the stretch in `next`, and saves it only if the display took it.
    /// A game's session keeps the mode it goes back to.
    fn show_and_store(&mut self, next: Config) {
        self.stop_waking();
        let before = self.screen.current;
        let profile = next.stretch.clone();
        let shown = self.show_stretch(&profile).and_then(|applied| {
            // Windows can say yes and still pick another rate.
            ensure!(
                profile
                    .refresh
                    .is_none_or(|rate| rate.abs_diff(applied.refresh) <= 1),
                "Windows applied {} instead of {:?} Hz",
                applied.label(),
                profile.refresh
            );
            Ok(applied)
        });
        match shown {
            Ok(applied) => {
                self.auto.reapplied(applied);
                if !self.store(next) {
                    self.put_back(before, Target::Stretch);
                }
            }
            Err(error) => {
                self.put_back(before, Target::Stretch);
                self.fail(Notice::CantUse(profile.size()), format!("{error:#}"));
            }
        }
        self.follow_games();
    }

    pub(super) fn set_native_size(&mut self, size: Option<Size>) {
        let native = size.map(|size| {
            let rate = self.config.native.as_ref().and_then(|old| old.refresh);
            Profile {
                refresh: rate.filter(|_| self.offers(size, rate)),
                ..Profile::new(size.width, size.height)
            }
        });
        self.set_native(native);
    }

    pub(super) fn set_native_rate(&mut self, rate: Option<u32>) {
        // An automatic native has no rate of its own to change.
        if let Some(native) = &self.config.native {
            self.set_native(Some(Profile {
                refresh: rate,
                ..native.clone()
            }));
        }
    }

    /// Uses a new native at once when the screen is native now, and goes back
    /// to it later when it isn't.
    fn set_native(&mut self, native: Option<Profile>) {
        if native == self.config.native {
            return;
        }
        if let Some(native) = &native
            && !self.offers(native.size(), native.refresh)
        {
            self.fail(
                Notice::CantGoNative,
                format!("the monitor doesn't offer {native:?}"),
            );
            return;
        }
        let next = Config {
            native,
            ..self.config.clone()
        };
        let before = self.screen.current;
        // Right after waking the screen can be native only for a moment.
        let is_native = self.is_native() && !self.wake.is_pending();
        let change_to = self
            .screen
            .native(next.native.as_ref())
            .filter(|target| is_native && before != Some(*target));
        if let Some(target) = change_to {
            let stretch = next.stretch.clone();
            match self.change(Target::Native, |system| system.go_native(target, &stretch)) {
                Ok(_) => {
                    if !self.store(next) {
                        self.put_back(before, Target::Native);
                    }
                }
                Err(error) => {
                    self.put_back(before, Target::Native);
                    self.fail(Notice::CantGoNative, format!("{error:#}"));
                }
            }
        } else if self.store(next) {
            self.go_back_to_new_native();
        }
        self.follow_games();
    }

    /// Points everything that remembers a way back at what native is now.
    pub(super) fn go_back_to_new_native(&mut self) {
        let Some(native) = self.native() else {
            return;
        };
        self.auto.retarget(native);
        // Also when the screen looks native: right after waking that may be only
        // for a moment.
        if let Err(error) = self.system.set_restore_target(native) {
            last_error::record(&format!("{error:#}"));
        }
    }

    /// Whether the monitor lists this size, at this rate if there is one. When
    /// it lists nothing at all, only trying can tell.
    pub(super) fn offers(&self, size: Size, rate: Option<u32>) -> bool {
        let rates = display::rates(&self.screen.modes, size);
        self.screen.modes.is_empty()
            || match rate {
                Some(rate) => rates.iter().any(|offered| offered.abs_diff(rate) <= 1),
                None => !rates.is_empty(),
            }
    }

    /// Goes native, then leaves. If Windows refuses, the first try stays and
    /// says so; the second leaves the screen as it is.
    pub(super) fn quit(&mut self) {
        self.flip_at = None;
        self.switching = None;
        self.stop_waking();
        self.read_current();
        self.usage.cause = Some(Cause::Quit);
        if let Err(error) = self.leave_native() {
            self.fail(Notice::CantGoNative, format!("{error:#}"));
            if !std::mem::replace(&mut self.quit_refused, true) {
                return;
            }
        }
        if self.updates.is_installing() {
            // Ending now could leave half an update behind.
            self.updates.finish();
        } else {
            self.leaving = Some(Leave::Quit);
        }
    }

    /// Shows whatever was on screen before the game, or else native.
    fn leave_native(&mut self) -> Result<()> {
        let stretch = self.config.stretch.size();
        let desktop = self
            .screen
            .current
            .and_then(|current| self.auto.restore_on_exit(current))
            .filter(|desktop| desktop.size() != stretch);
        if let Some(desktop) = desktop {
            self.change(Target::Native, |system| system.give_back(desktop))?;
        } else if self.is_stretched() {
            self.show_native()?;
        }
        Ok(())
    }

    /// Stretches to `profile` and makes sure the screen really shows it. Black
    /// bars around it are only worth a notice: the size itself is right.
    pub(super) fn show_stretch(&mut self, profile: &Profile) -> Result<Mode> {
        let mode = self.stretch_mode(profile);
        let mut bars = false;
        let applied = self.change(Target::Stretch, |system| {
            let stretched = system.stretch(mode)?;
            bars = stretched.bars;
            Ok(stretched.mode)
        })?;
        ensure!(
            applied.size_eq(mode),
            "Windows applied {} instead of {}",
            applied.label(),
            mode.label()
        );
        self.shown = Some(applied.size());
        self.notice = None;
        if bars {
            let hint = self.screen.vendor.unsupported_mode_hint();
            self.fail(
                Notice::CantFill,
                format!("black bars around {}: {hint}", applied.label()),
            );
        }
        Ok(applied)
    }

    pub(super) fn show_native(&mut self) -> Result<Mode> {
        let native = self
            .native()
            .context("Windows didn't report a native mode")?;
        let stretch = self.config.stretch.clone();
        self.change(Target::Native, |system| system.go_native(native, &stretch))
    }

    /// A refused change can still have moved the screen. Puts back `before`,
    /// which was `kind`.
    pub(super) fn put_back(&mut self, before: Option<Mode>, kind: Target) {
        let Some(before) = before else { return };
        if self.screen.current == Some(before) {
            return;
        }
        let result = self.change(kind, |system| match kind {
            Target::Stretch => Ok(system.stretch(before)?.mode),
            Target::Native => system.give_back(before),
        });
        match result {
            Ok(applied) if kind == Target::Stretch => {
                self.shown = Some(applied.size());
                self.auto.reapplied(applied);
            }
            Ok(_) => {}
            Err(error) => last_error::record(&format!("{error:#}")),
        }
    }

    /// Every change of the display goes through here: say so first, change it,
    /// then read back what Windows did.
    pub(super) fn change<T>(
        &mut self,
        target: Target,
        change: impl FnOnce(&mut S) -> Result<T>,
    ) -> Result<T> {
        self.switching = Some(target);
        self.publish();
        let began = self.system.now();
        let result = change(&mut self.system);
        self.usage.switch_time = self.system.now().saturating_duration_since(began);
        self.read_current();
        self.switching = None;
        self.switched_at = Some(self.system.now());
        result
    }

    pub(super) fn stop_waking(&mut self) {
        self.wake.cancel();
        self.wake_look = None;
        self.wake_problem = None;
    }
}

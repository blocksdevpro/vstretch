//! Stretches for games, and brings a stretch back after sleep.

use std::time::Duration;

use super::{Engine, Notice, System, Target};
use crate::{
    analytics::Cause,
    autostretch::{Action, GameActivity},
    display::Mode,
    game::Game,
    wake::{self, PowerEvents, WakePlan},
};

/// The supported games that are open, and the one in front.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(in crate::engine) struct Games {
    pub(in crate::engine) running: Vec<&'static Game>,
    pub(in crate::engine) in_front: Option<&'static Game>,
}

/// How long after a switch a message about it can still arrive.
const ECHO: Duration = Duration::from_secs(2);

impl Games {
    fn activity(&self) -> GameActivity {
        if self.in_front.is_some() {
            GameActivity::Focused
        } else if self.running.is_empty() {
            GameActivity::Stopped
        } else {
            GameActivity::Background
        }
    }
}

impl<S: System> Engine<S> {
    /// A game opened, closed, or gained or lost the keyboard.
    ///
    /// A stretch belongs to the game that was in front last, however the
    /// stretch came about, until that game closes. A game that is open but was
    /// never in front isn't in use, so it isn't named.
    pub(in crate::engine) fn games_changed(&mut self, games: Games) {
        self.note_games(&games.running);
        self.last_game = games
            .in_front
            .or(self.last_game.filter(|last| games.running.contains(last)));
        self.games = games;
        if !self.games.running.is_empty() {
            self.end_trial(false);
        }
        self.follow_games();
        self.settle();
    }

    /// Windows says the display changed. It may have been vstretch, a game or
    /// the person: the state machine keeps its hands off what isn't its own.
    pub(in crate::engine) fn display_changed(&mut self) {
        // Windows also reports vstretch's own changes. The monitor is the same
        // then, so there is nothing to read that isn't known.
        let now = self.system.now();
        let is_echo = self.switched_at.is_some_and(|end| now < end + ECHO)
            && self.screen.current.is_some()
            && self.screen.current == self.system.current();
        if !is_echo {
            self.read_screen();
        }
        // Someone else changed the screen, so there is nothing left to judge.
        if self
            .trial
            .is_some_and(|trial| self.screen.current.map(Mode::size) != Some(trial.shown.size))
        {
            self.end_trial(false);
        }
        self.follow_games();
        self.settle();
    }

    pub(in crate::engine) fn power_changed(&mut self, events: PowerEvents) {
        self.note_power(events);
        self.end_trial(false);
        // Windows can report one wake twice. The second must not count as a
        // look, or the display gets less time to settle.
        if self.wake.is_pending() && !events.suspended {
            return;
        }
        self.look_after_waking(events);
        self.settle();
    }

    /// Windows can reset the display while sleeping. Puts the stretch back,
    /// keeping whatever a game's session goes back to later.
    pub(super) fn look_after_waking(&mut self, events: PowerEvents) {
        self.read_screen();
        self.wake_look = None;
        let known = self.screen.current.is_some();
        let plan = self.wake.observe(events, self.is_stretched(), known);
        if plan != WakePlan::Idle {
            let policy = self.config.auto_policy();
            let activity = self.games.activity();
            if self.auto.allows_stretch_after_wake(policy, activity) {
                if plan == WakePlan::Reapply {
                    self.stretch_again();
                }
                self.wake_look = Some(self.system.now() + wake::TICK);
                return;
            }
            self.wake.cancel();
        }
        self.follow_games();
    }

    fn stretch_again(&mut self) {
        let profile = self.config.stretch.clone();
        match self.show_stretch(&profile) {
            Ok(applied) => self.auto.reapplied(applied),
            Err(error) => self.fail(
                Notice::CantUse(profile.size()),
                format!("stretching again after waking: {error:#}"),
            ),
        }
    }

    /// Lets the state machine act on what is true now.
    pub(super) fn follow_games(&mut self) {
        // About to flip, asleep, or in the middle of a reset by Windows. None of
        // that may look like someone else's change.
        if self.flip_at.is_some() || self.wake.is_pending() || self.wake.is_asleep() {
            return;
        }
        if self.leaving.is_some() || self.updates.quitting || self.trial.is_some() {
            return;
        }
        let Some(current) = self.screen.current else {
            return;
        };
        let policy = self.config.auto_policy();
        let activity = self.games.activity();
        match self.auto.observe(policy, activity, current) {
            Some(Action::Stretch { desktop }) => {
                if self.native().is_none() {
                    self.fail(Notice::NativeUnknown, "Windows didn't report a native mode");
                    return;
                }
                self.usage.cause = Some(Cause::Game);
                let profile = self.config.stretch.clone();
                match self.show_stretch(&profile) {
                    Ok(applied) => self.auto.applied(desktop, applied),
                    Err(error) => {
                        self.put_back(Some(desktop), Target::Native);
                        self.fail(
                            Notice::CantUse(profile.size()),
                            format!("stretching for a game: {error:#}"),
                        );
                    }
                }
            }
            Some(Action::Restore { desktop }) => {
                self.usage.cause = Some(match activity {
                    _ if !policy.enabled => Cause::Option,
                    GameActivity::Stopped => Cause::GameClosed,
                    _ => Cause::AltTab,
                });
                match self.change(Target::Native, |system| system.give_back(desktop)) {
                    Ok(_) => {
                        self.auto.restored(policy, activity);
                        self.notice = None;
                    }
                    Err(error) => self.fail(
                        Notice::CantGoNative,
                        format!("going native after a game: {error:#}"),
                    ),
                }
            }
            None => {}
        }
    }

    /// Native now, and nothing keeps the next game from stretching.
    pub(super) fn is_waiting(&self) -> bool {
        self.config.auto_stretch && self.is_native() && self.games.running.is_empty()
    }
}

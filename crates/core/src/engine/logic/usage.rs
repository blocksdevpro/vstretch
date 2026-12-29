//! Notices what is worth reporting, so that the rules don't have to.
//!
//! Most of it is found by comparing now with a moment ago, whatever led there.
//! `analytics::Event` says what can be reported at all.

use std::time::{Duration, Instant};

use super::{Engine, System};
use crate::{
    analytics::{Cause, Event, Monitor},
    config::Config,
    game::Game,
    wake::PowerEvents,
};

#[derive(Default)]
pub(super) struct Usage {
    events: Vec<Event>,
    /// Why the screen is about to change. Only counts until it did or didn't.
    pub(super) cause: Option<Cause>,
    /// Who asked for the flip that is on its way.
    pub(super) flipped_by: Option<Cause>,
    pub(super) switch_time: Duration,
    is_stretched: bool,
    /// `None` when it was stretched before vstretch started.
    stretched_since: Option<Instant>,
    sessions: Vec<Session>,
    asleep_since: Option<Instant>,
}

/// A game while it is open.
struct Session {
    game: &'static Game,
    since: Instant,
    has_stretched: bool,
}

impl Usage {
    pub(super) fn new(is_stretched: bool) -> Self {
        Self {
            is_stretched,
            ..Self::default()
        }
    }

    /// Time asleep is no time played.
    fn skip(&mut self, time: Duration) {
        let sessions = self.sessions.iter_mut().map(|session| &mut session.since);
        for since in sessions.chain(&mut self.stretched_since) {
            *since += time;
        }
    }
}

impl<S: System> Engine<S> {
    /// What happened since the last time. Empty while sharing is off.
    pub(in crate::engine) fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.usage.events)
    }

    pub(in crate::engine) fn shares_usage(&self) -> bool {
        self.config.share_usage
    }

    pub(in crate::engine) fn monitor(&self) -> Monitor {
        Monitor {
            vendor: self.screen.vendor,
            native: self.native(),
        }
    }

    pub(in crate::engine) fn note(&mut self, event: Event) {
        if self.config.share_usage {
            self.usage.events.push(event);
        }
    }

    pub(in crate::engine) fn note_day(&mut self) {
        self.note(Event::Day(Box::new(self.config.clone())));
    }

    pub(super) fn set_share_usage(&mut self, on: bool) {
        let next = Config {
            share_usage: on,
            ..self.config.clone()
        };
        if next != self.config {
            self.store(next);
        }
        if !self.config.share_usage {
            self.usage.events.clear();
        }
    }

    pub(super) fn note_changes(&mut self, before: &Config) {
        for event in Event::changes(before, &self.config) {
            self.note(event);
        }
    }

    /// Reports that the screen was stretched or went native, once it is done.
    pub(super) fn note_screen(&mut self) {
        // Windows may reset the screen while it sleeps. If the stretch comes
        // back, nothing happened.
        // Trying a size out isn't using it either.
        if self.wake.is_pending() || self.wake.is_asleep() || self.trial.is_some() {
            return;
        }
        // A screen that can't be read hasn't gone native. Nobody asks again after
        // leaving, though.
        if self.screen.current.is_none() && self.leaving.is_none() {
            return;
        }
        let cause = self.usage.cause.take().unwrap_or(Cause::Other);
        let is_stretched = self.is_stretched();
        if is_stretched {
            for session in &mut self.usage.sessions {
                session.has_stretched = true;
            }
        }
        if is_stretched == self.usage.is_stretched {
            return;
        }
        self.usage.is_stretched = is_stretched;
        let now = self.system.now();
        match self.screen.current {
            Some(current) if is_stretched => {
                self.usage.stretched_since = Some(now);
                self.note(Event::Stretched {
                    by: cause,
                    size: current.size(),
                    refresh: current.refresh,
                    game: self.last_game,
                    took: match cause {
                        Cause::Other => Duration::ZERO,
                        _ => self.usage.switch_time,
                    },
                });
            }
            _ => {
                let since = self.usage.stretched_since.take();
                self.note(Event::WentNative {
                    by: cause,
                    after: since.map(|since| now.saturating_duration_since(since)),
                });
            }
        }
    }

    /// Call before acting on the new list, or a stretch that ends with its game
    /// no longer counts for it.
    pub(super) fn note_games(&mut self, running: &[&'static Game]) {
        let now = self.system.now();
        let sessions = std::mem::take(&mut self.usage.sessions);
        let (open, closed): (Vec<_>, Vec<_>) = sessions
            .into_iter()
            .partition(|session| running.contains(&session.game));
        self.usage.sessions = open;
        for session in closed {
            self.note(Event::GameClosed {
                game: session.game,
                after: now.saturating_duration_since(session.since),
                stretched: session.has_stretched,
            });
        }
        for &game in running {
            if !self.usage.sessions.iter().any(|open| open.game == game) {
                self.note(Event::GameOpened(game));
                self.usage.sessions.push(Session {
                    game,
                    since: now,
                    has_stretched: self.usage.is_stretched,
                });
            }
        }
    }

    pub(super) fn note_power(&mut self, events: PowerEvents) {
        let now = self.system.now();
        if events.suspended {
            self.usage.asleep_since.get_or_insert(now);
        }
        if events.woke
            && let Some(since) = self.usage.asleep_since.take()
        {
            self.usage.skip(now.saturating_duration_since(since));
        }
    }
}

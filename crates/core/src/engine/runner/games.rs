//! Knows which supported games are open and which one is in front, without
//! asking all the time.
//!
//! A game is noticed when its window comes to the front, and its process handle
//! says when it closes. The whole process list is read only at the start, when a
//! person does something, and while a game won't give out a handle.

use std::time::{Duration, Instant};

use windows::Win32::{
    Foundation::HANDLE,
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};

use crate::{
    engine::logic::Games,
    game::{self, GAMES, Game, Program},
    platform::OwnedHandle,
};

/// Focus jumps around while switching windows and while a display changes.
/// Look once it has settled, so the screen doesn't follow every jump.
const SETTLE: Duration = Duration::from_millis(250);
/// How often to look for a game that can't be waited for.
const LIST_EVERY: Duration = Duration::from_secs(1);
/// More copies of the same games than anyone opens. Windows can wait for 64
/// things at once.
const MOST: usize = 16;

struct Open {
    process_id: u32,
    game: &'static Game,
    /// Anti-cheats may refuse this. The process list has to do then.
    process: Option<OwnedHandle>,
}

#[derive(Default)]
pub(super) struct GameWatch {
    open: Vec<Open>,
    /// The process in front, and the game it is.
    front: Option<u32>,
    in_front: Option<&'static Game>,
    look_at: Option<Instant>,
    list_at: Option<Instant>,
    reported: Games,
}

impl GameWatch {
    /// Things to wait for: each is set once its game has closed.
    pub(super) fn handles(&self) -> impl Iterator<Item = HANDLE> {
        self.open
            .iter()
            .filter_map(|open| open.process.as_ref())
            .map(|process| process.0)
    }

    pub(super) fn next_due(&self) -> Option<Instant> {
        self.look_at.into_iter().chain(self.list_at).min()
    }

    /// Another window came to the front.
    pub(super) fn foreground_changed(&mut self, now: Instant) {
        self.look_at = Some(now + SETTLE);
    }

    /// Catches a change that Windows didn't report. Costs next to nothing when
    /// there was none.
    pub(super) fn check_front(&mut self, now: Instant) {
        if self.look_at.is_none() && game::foreground_process().is_some_and(|id| !self.is_front(id))
        {
            self.look_at = Some(now);
        }
    }

    fn is_front(&self, process_id: u32) -> bool {
        self.front == Some(process_id)
    }

    /// Reads the whole process list, now or as soon as [`GameWatch::update`] runs.
    pub(super) fn list_now(&mut self) {
        self.list_at = Some(Instant::now());
    }

    /// Does what is due, and returns the games if anything is different.
    pub(super) fn update(&mut self, now: Instant) -> Option<Games> {
        self.drop_closed();
        if self.list_at.is_some_and(|at| at <= now) {
            self.read_list();
        }
        if self.look_at.is_some_and(|at| at <= now) {
            self.look_at = None;
            self.look();
        }
        let needs_list = self.open.iter().any(|open| open.process.is_none());
        self.list_at = needs_list.then(|| {
            self.list_at
                .filter(|&at| at > now)
                .unwrap_or(now + LIST_EVERY)
        });
        let games = Games {
            running: GAMES
                .iter()
                .filter(|game| self.open.iter().any(|open| open.game == *game))
                .collect(),
            in_front: self.in_front,
        };
        (games != self.reported).then(|| {
            self.reported = games.clone();
            games
        })
    }

    fn look(&mut self) {
        // Nothing is in front while focus moves. Another change follows then.
        let Some(process_id) = game::foreground_process() else {
            return;
        };
        if self.is_front(process_id) {
            return;
        }
        self.see(process_id, game::program(process_id));
    }

    fn see(&mut self, process_id: u32, program: Program) {
        match program {
            Program::Game(game) => {
                self.front = Some(process_id);
                self.in_front = Some(game);
                self.add(process_id, game);
            }
            Program::Other => {
                self.front = Some(process_id);
                self.in_front = None;
            }
            // Not in front as far as anyone knows, so the next check asks again.
            Program::Unknown => {}
        }
    }

    fn read_list(&mut self) {
        // A list that can't be read says nothing about what closed.
        let Some(games) = game::open_games() else {
            return;
        };
        self.keep(|open| games.contains(&(open.process_id, open.game)));
        for (process_id, game) in games {
            self.add(process_id, game);
        }
    }

    fn drop_closed(&mut self) {
        self.keep(|open| {
            open.process.as_ref().is_none_or(|process| {
                // SAFETY: the handle is open, and a wait of zero never blocks.
                let wait = unsafe { WaitForSingleObject(process.0, 0) };
                wait != windows::Win32::Foundation::WAIT_OBJECT_0
            })
        });
    }

    fn keep(&mut self, is_open: impl Fn(&Open) -> bool) {
        let front = self.front;
        let mut front_closed = false;
        self.open.retain(|open| {
            let keep = is_open(open);
            front_closed |= !keep && front == Some(open.process_id);
            keep
        });
        if front_closed {
            // Whatever comes to the front next is worth a look, even if it gets
            // the same process ID.
            self.front = None;
            self.in_front = None;
        }
    }

    fn add(&mut self, process_id: u32, game: &'static Game) {
        let known = |open: &Open| open.process_id == process_id && open.game == game;
        if self.open.len() < MOST && !self.open.iter().any(known) {
            // SAFETY: Windows validates the ID and returns a handle owned here.
            let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, process_id) };
            self.open.push(Open {
                process_id,
                game,
                process: process.ok().map(OwnedHandle),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_windows_says_nothing_about_is_asked_for_again() {
        let mut watch = GameWatch::default();
        // This process is open for as long as the test runs.
        let id = std::process::id();
        watch.see(id, Program::Unknown);
        assert!(!watch.is_front(id));
        watch.see(id, Program::Game(&GAMES[0]));
        assert!(watch.is_front(id));
        assert_eq!(watch.in_front, Some(&GAMES[0]));
        // The game stays the one in front until something else is known to be.
        let other = id + 1;
        watch.see(other, Program::Unknown);
        assert!(watch.is_front(id) && !watch.is_front(other));
        assert_eq!(watch.in_front, Some(&GAMES[0]));
        watch.see(other, Program::Other);
        assert!(watch.is_front(other));
        assert_eq!(watch.in_front, None);
    }
}

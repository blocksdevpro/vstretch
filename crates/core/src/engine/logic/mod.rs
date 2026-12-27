//! Every decision the engine makes, without a single Windows call.
//!
//! [`Engine`] owns the state. The thread in `runner` tells it what happened and
//! when to look at the clock again; [`System`] carries out what it decides.
//!
//! - [`switching`]: everything that changes the display because a person asked.
//! - [`adding`]: adding sizes to the graphics driver, and removing them.
//! - [`automatic`]: games opening and closing, and coming back from sleep.
//! - [`settings`]: the settings file, the hotkey and starting with Windows.
//! - [`updates`]: looking for a new version and restarting into it.
//! - [`usage`]: noticing what goes into the anonymous usage data.

mod adding;
mod automatic;
mod settings;
mod switching;
mod system;
#[cfg(test)]
mod tests;
mod updates;
mod usage;

use std::{
    fmt::Display,
    sync::Arc,
    time::{Duration, Instant},
};

use super::{Command, Control, HotkeyProblem, Notice, Snapshot, Target, Update};
use crate::{
    analytics::{Cause, Event},
    autostretch::AutoStretch,
    config::{Config, Profile},
    display::{Mode, Screen, Size},
    game::Game,
    last_error,
    wake::{PowerEvents, WakeRestore},
};
use adding::OnTrial;
pub(super) use automatic::Games;
pub(super) use system::{Keys, System};
use updates::Updates;
use usage::Usage;

/// How long a problem stays in the status line.
const NOTICE_TIME: Duration = Duration::from_secs(5);

/// Why the engine is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Leave {
    Quit,
    Restart { show_window: bool },
}

pub(super) struct Engine<S> {
    system: S,
    config: Config,
    screen: Screen,
    /// The monitor that `screen` is about.
    monitor: Option<String>,
    /// The size vstretch put on screen itself. It counts as stretched even if
    /// the settings file names another size meanwhile.
    shown: Option<Size>,

    games: Games,
    /// The open game that was in front last. See [`Engine::games_changed`].
    last_game: Option<&'static Game>,
    auto: AutoStretch,
    wake: WakeRestore,
    /// Next look at a display that is waking up.
    wake_look: Option<Instant>,
    /// Why the stretch from before sleep isn't back yet. Only worth a notice once
    /// there is no time left for it.
    wake_problem: Option<(Notice, String)>,

    switching: Option<Target>,
    /// When the flip a person asked for reaches the display.
    flip_at: Option<Instant>,
    /// When the display last stopped changing.
    switched_at: Option<Instant>,
    notice: Option<(Notice, Instant)>,

    /// A size that is on screen until someone says yes, or doesn't.
    trial: Option<OnTrial>,
    /// Sizes the graphics driver didn't take. Asking again wouldn't help.
    refused: Vec<Size>,

    /// The window is listening for new keys, so the hotkey is released.
    recording: bool,
    hotkey_problem: Option<HotkeyProblem>,
    starts_with_windows: bool,
    updates: Updates,
    usage: Usage,

    leaving: Option<Leave>,
    /// The last Quit could not go native. The next one leaves anyway.
    quit_refused: bool,
    published: Option<Arc<Snapshot>>,
}

impl<S: System> Engine<S> {
    /// Reads the current state and takes the hotkey. Changes nothing on screen.
    pub(super) fn new(mut system: S, config: Config) -> Self {
        let monitor = system.monitor();
        let screen = system.screen();
        let starts_with_windows = system.starts_with_windows();
        let updates = Updates::new(system.now());
        let mut engine = Self {
            system,
            config,
            screen,
            monitor,
            shown: None,
            games: Games::default(),
            last_game: None,
            auto: AutoStretch::default(),
            wake: WakeRestore::default(),
            wake_look: None,
            wake_problem: None,
            switching: None,
            flip_at: None,
            switched_at: None,
            notice: None,
            trial: None,
            refused: Vec::new(),
            recording: false,
            hotkey_problem: None,
            starts_with_windows,
            updates,
            usage: Usage::default(),
            leaving: None,
            quit_refused: false,
            published: None,
        };
        engine.usage = Usage::new(engine.is_stretched());
        engine.hotkey_problem = engine.register_hotkey();
        engine.remember_for_sleep();
        engine
    }

    /// What is true now, for the first drawing. Later changes are published.
    pub(super) fn first_snapshot(&mut self) -> Arc<Snapshot> {
        let snapshot = Arc::new(self.snapshot());
        self.published = Some(snapshot.clone());
        snapshot
    }

    /// Set once the engine is done. Nothing changes the display after this.
    pub(super) fn leaving(&self) -> Option<Leave> {
        self.leaving
    }

    /// Carries out what a person asked for at `sent`.
    pub(super) fn command(&mut self, command: Command, sent: Instant) {
        // Once a Quit only waits for an installation, nothing else counts.
        if self.leaving.is_some() || self.updates.quitting {
            return;
        }
        // Too late: the trial is over, and whatever it said still counts.
        if matches!(command, Command::KeepSize(_)) && self.trial.is_none() {
            return;
        }
        let switches = matches!(
            command,
            Command::Flip { .. }
                | Command::Preset(_)
                | Command::Custom(_)
                | Command::AddSize(_)
                | Command::RemoveSize(_)
        );
        // Clicks made while the screen was still changing must not add up.
        let too_early = self.switched_at.is_some_and(|end| sent < end);
        if switches && (self.switching.is_some() || too_early) {
            return;
        }
        let before = self.config.clone();
        let Some(command) = self.answer_trial(command) else {
            self.note_changes(&before);
            self.settle();
            return;
        };
        // These read or change the display too, so an announced flip goes first.
        if self.flip_at.is_some()
            && matches!(
                command,
                Command::NativeSize(_) | Command::NativeRefresh(_) | Command::StretchRefresh(_)
            )
        {
            self.finish_flip();
        }
        // Opening the window is no reason to take away what it came to show.
        if command != Command::Refresh {
            self.notice = None;
        }
        if command != Command::Quit {
            self.quit_refused = false;
        }
        match command {
            Command::Flip { delay, by } => self.flip(delay, Cause::By(by)),
            Command::Preset(size) => self.pick(size),
            Command::Custom(size) => self.pick_custom(size),
            Command::AddSize(size) => self.add_size(size),
            // Answered before it got here.
            Command::KeepSize(_) => {}
            Command::RemoveSize(size) => self.remove_size(size),
            Command::NativeSize(size) => self.set_native_size(size),
            Command::NativeRefresh(rate) => self.set_native_rate(rate),
            Command::StretchRefresh(rate) => self.set_stretch_rate(rate),
            Command::StretchForGames(on) => self.set_stretch_for_games(on),
            Command::NativeOnAltTab(on) => self.set_native_on_alt_tab(on),
            Command::UseHotkey(on) => self.use_hotkey(on),
            Command::Hotkey(text) => self.set_hotkey(&text),
            Command::RecordHotkey(on) => self.record_hotkey(on),
            Command::StartWithWindows(on) => self.set_start_with_windows(on),
            Command::ShareUsage(on) => self.set_share_usage(on),
            Command::CheckForUpdates => self.check_for_updates(),
            Command::InstallUpdate { show_window } => self.install_update(show_window),
            Command::Refresh => {
                self.note(Event::WindowOpened);
                self.refresh();
            }
            Command::Quit => self.quit(),
        }
        self.note_changes(&before);
        self.settle();
    }

    /// The person pressed the hotkey at `sent`.
    pub(super) fn hotkey_pressed(&mut self, sent: Instant) {
        // A press can still be on its way when the window starts listening.
        if self.recording || !self.config.hotkey_enabled {
            return;
        }
        let flip = Command::Flip {
            delay: Duration::ZERO,
            by: Control::Hotkey,
        };
        self.command(flip, sent);
    }

    /// When [`Engine::run_due`] has something to do.
    pub(super) fn next_due(&self) -> Option<Instant> {
        [
            self.flip_at,
            self.wake_look,
            self.notice.map(|(_, end)| end),
            self.trial.map(|trial| trial.shown.ends),
            self.updates.next_check(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub(super) fn run_due(&mut self) {
        if self.leaving.is_some() {
            return;
        }
        let now = self.system.now();
        let is_due = |due: Option<Instant>| due.is_some_and(|due| due <= now);
        if is_due(self.notice.map(|(_, end)| end)) {
            self.notice = None;
        }
        if is_due(self.trial.map(|trial| trial.shown.ends)) {
            self.end_trial(false);
        }
        if is_due(self.flip_at) {
            self.finish_flip();
        }
        if is_due(self.wake_look) {
            self.look_after_waking(PowerEvents::default());
        }
        if is_due(self.updates.next_check()) {
            self.check_quietly();
        }
        self.settle();
    }

    /// Ends every change: remembers what is on screen in case the PC sleeps
    /// next, then tells the tray and the window.
    fn settle(&mut self) {
        self.remember_for_sleep();
        self.note_screen();
        self.publish();
    }

    fn remember_for_sleep(&mut self) {
        // While waking, every look counts against a limit. Those have a timer.
        if !self.wake.is_pending() {
            let known = self.screen.current.is_some();
            // A size on trial goes away by itself, but what was there before it
            // comes back.
            let stretched = match &self.trial {
                Some(trial) => trial.was_stretched,
                None => self.is_stretched(),
            };
            self.wake.observe(PowerEvents::default(), stretched, known);
        }
    }

    fn publish(&mut self) {
        let snapshot = self.snapshot();
        if self.published.as_deref() != Some(&snapshot) {
            let snapshot = Arc::new(snapshot);
            self.published = Some(snapshot.clone());
            self.system.publish(snapshot);
        }
    }

    fn snapshot(&self) -> Snapshot {
        let stretched = self.is_stretched();
        Snapshot {
            config: self.config.clone(),
            current: self.screen.current,
            native: self.native(),
            panel: self.screen.panel,
            modes: self.screen.modes.clone(),
            vendor: self.screen.vendor,
            stretched,
            switching: self.switching,
            waiting: self.is_waiting(),
            stretched_for: self.last_game.filter(|_| stretched),
            running: self.games.running.clone(),
            trial: self.trial.map(|trial| trial.shown),
            refused: self.refused.clone(),
            notice: self.notice.map(|(notice, _)| notice),
            hotkey_problem: self.hotkey_problem,
            starts_with_windows: self.starts_with_windows,
            shares_usage: self
                .system
                .can_share_usage()
                .then_some(self.config.share_usage),
            update: self.updates.shown.clone(),
        }
    }

    /// Shows a problem for a while, and keeps its cause for the bug report.
    pub(super) fn fail(&mut self, notice: Notice, cause: impl Display) {
        last_error::record(&cause);
        self.note(Event::Problem(notice));
        self.notice = Some((notice, self.system.now() + NOTICE_TIME));
    }

    fn native(&self) -> Option<Mode> {
        self.screen.native(self.config.native.as_ref())
    }

    /// What to ask Windows for when stretching to `profile`.
    fn stretch_mode(&self, profile: &Profile) -> Mode {
        self.screen.stretch(profile, self.config.native.as_ref())
    }

    /// The desktop has its native size. Its rate can still be another one.
    fn is_native(&self) -> bool {
        self.screen.is_native(self.config.native.as_ref())
    }

    /// Windows shows the picked size now, or another one that vstretch put there.
    fn is_stretched(&self) -> bool {
        let native = self.config.native.as_ref();
        [Some(self.config.stretch.size()), self.shown]
            .into_iter()
            .flatten()
            .any(|size| self.screen.is_stretched(size, native))
    }

    fn read_screen(&mut self) {
        // In this order: another monitor in between is noticed the next time.
        let monitor = self.system.monitor();
        let screen = self.system.screen();
        // What one monitor or driver refused, another may take.
        if monitor != self.monitor
            || screen.panel != self.screen.panel
            || screen.vendor != self.screen.vendor
        {
            self.refused.clear();
        }
        self.monitor = monitor;
        self.screen = screen;
        self.see_current(self.screen.current);
    }

    /// Enough after vstretch's own changes: the monitor is still the same one,
    /// and Windows says that the display changed a moment later anyway.
    fn read_current(&mut self) {
        let current = self.system.current();
        self.see_current(current);
    }

    fn see_current(&mut self, current: Option<Mode>) {
        self.screen.current = current;
        if self.shown != current.map(Mode::size) {
            self.shown = None;
        }
    }
}

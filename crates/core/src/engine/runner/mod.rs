//! The engine thread: sleeps until something happens, then tells the rules.
//!
//! Everything it waits for wakes it: commands, the hotkey, a changed display,
//! another window in front, a game that closed, power, edited files, a second
//! launch, and answers from the update threads. Nothing is asked again and
//! again, apart from one cheap check every few seconds in [`window`].

mod files;
mod games;
mod hotkey;
mod system;
mod window;

use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Instant,
};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Foundation::{HANDLE, WAIT_FAILED},
        System::Threading::INFINITE,
        UI::WindowsAndMessaging::{MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, QS_ALLINPUT},
    },
    core::Error as WinError,
};

use super::{
    Command, Event, Handle, Notice, Restart, Start,
    logic::{Engine, Leave},
};
use crate::{
    analytics::{self, Analytics},
    config::Config,
    last_error,
    platform::{self, OwnedHandle, Signal},
    recovery, startup,
    update::Release,
    wake::PowerWatcher,
};
use files::{ExecutableFile, SettingsFile};
use games::GameWatch;
use hotkey::Hotkey;
use system::{Background, Windows};
use window::Window;

/// What other threads send to the engine.
pub(super) enum Mail {
    /// A command, and when it was given.
    Command(Command, Instant),
    Checked(Result<Option<Release>>),
    Installed(Result<()>),
    /// What PostHog said to the last request.
    Reported(Result<analytics::Answer>),
}

pub(super) fn start(quiet: bool, on_event: impl Fn(Event) + Send + 'static) -> Result<Start> {
    let (ready, started) = mpsc::channel();
    thread::Builder::new()
        .name("vstretch-engine".into())
        .spawn(move || run(quiet, Rc::new(on_event), &ready))
        .context("start the engine thread")?;
    started
        .recv()
        .context("the engine stopped while starting")?
}

fn run(quiet: bool, on_event: Rc<dyn Fn(Event)>, ready: &Sender<Result<Start>>) {
    let mut runner = match Runner::open(quiet, on_event.clone()) {
        Ok(Some((runner, start))) => {
            let _ = ready.send(Ok(start));
            runner
        }
        Ok(None) => {
            let _ = ready.send(Ok(Start::AlreadyRunning));
            return;
        }
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let restart = runner.run();
    // The next version takes all of this over, so let go of it first.
    drop(runner);
    on_event(Event::Exit(restart));
}

/// Dropped from top to bottom: the hotkey before its window, the lock last.
struct Runner {
    engine: Engine<Windows>,
    analytics: Analytics,
    background: Background,
    games: GameWatch,
    power: PowerWatcher,
    settings: SettingsFile,
    executable: Option<ExecutableFile>,
    window: Window,
    mail: Receiver<Mail>,
    signal: Arc<Signal>,
    /// Set by a second launch.
    opened_again: OwnedHandle,
    on_event: Rc<dyn Fn(Event)>,
    executable_path: PathBuf,
    _session: DisplaySession,
    _instance: OwnedHandle,
}

/// Ends the recovery record when the engine goes away in good order, so the
/// next launch doesn't undo a stretch that was left on screen on purpose.
struct DisplaySession;

impl Drop for DisplaySession {
    fn drop(&mut self) {
        if let Err(error) = recovery::finish() {
            last_error::record(&format!("finish display session: {error:#}"));
        }
    }
}

impl Runner {
    /// Returns `None` when these settings already have a running vstretch.
    fn open(quiet: bool, on_event: Rc<dyn Fn(Event)>) -> Result<Option<(Self, Start)>> {
        let path = Config::config_path()?;
        let Some(instance) = platform::tray_instance(&path)? else {
            if !quiet {
                platform::signal_running_tray(&path);
            }
            return Ok(None);
        };
        // From here on a second launch finds something to signal.
        let opened_again = platform::tray_activation_event(&path)?;
        // Windows renames a running executable to replace it, so ask now.
        let executable_path = std::env::current_exe().context("locate vstretch.exe")?;
        // Whatever is wrong with it, people need the app to do something about it.
        let recovered = recovery::recover();
        let had_settings = path.exists();
        let mut config = Config::load_or_init()?;
        let startup = startup::initialize(&mut config);

        let signal = Arc::new(Signal::new()?);
        let (sender, mail) = mpsc::channel();
        let window = Window::open()?;
        let background = Background {
            mail: sender.clone(),
            signal: signal.clone(),
        };
        let system = Windows {
            hotkey: Hotkey::new(window.handle()),
            on_event: on_event.clone(),
            background: background.clone(),
            executable: executable_path.clone(),
            trial: None,
        };
        let (analytics, news) = Analytics::open(
            analytics::KEY,
            path.parent().context("no folder for the settings")?,
            config.share_usage,
            had_settings,
            Instant::now(),
        );
        let mut games = GameWatch::default();
        games.list_now();
        games.foreground_changed(Instant::now());
        let mut runner = Self {
            engine: Engine::new(system, config),
            analytics,
            background,
            games,
            power: PowerWatcher::new(signal.clone()),
            settings: SettingsFile::watch(path, Instant::now()),
            executable: None,
            window,
            mail,
            signal: signal.clone(),
            opened_again,
            on_event,
            executable_path,
            _session: DisplaySession,
            _instance: instance,
        };
        for event in news {
            runner.engine.note(event);
        }
        if let Err(error) = startup {
            let cause = format!("start with Windows: {error:#}");
            runner.engine.fail(Notice::CantChangeStartup, cause);
        }
        if let Err(error) = recovered {
            let cause = format!("recover interrupted display session: {error:#}");
            runner.engine.fail(Notice::CantGoNative, cause);
        }
        let handle = Handle::new(move |command| {
            // Fails only after the engine has stopped, when nobody listens.
            let _ = sender.send(Mail::Command(command, Instant::now()));
            signal.set();
        });
        let start = Start::Running(handle, runner.engine.first_snapshot());
        Ok(Some((runner, start)))
    }

    /// Runs until the engine is done, and says what to start next, if anything.
    fn run(&mut self) -> Option<Restart> {
        self.executable = ExecutableFile::watch(&self.executable_path, Instant::now());
        loop {
            self.catch_up();
            if let Some(leave) = self.engine.leaving() {
                return match leave {
                    Leave::Quit => None,
                    Leave::Restart { show_window } => Some(Restart {
                        executable: self.executable_path.clone(),
                        show_window,
                    }),
                };
            }
            if let Err(error) = self.wait() {
                // Every handle is owned here, so this can't happen. If it does,
                // leaving beats spinning.
                last_error::record(&format!("the engine can't wait: {error}"));
                self.engine.command(Command::Quit, Instant::now());
                self.engine.command(Command::Quit, Instant::now());
            }
        }
    }

    /// Sleeps until something happens or is due.
    fn wait(&mut self) -> windows::core::Result<()> {
        let mut handles = vec![self.signal.handle(), self.opened_again.0];
        let settings = self.settings.handle();
        let executable = self.executable.as_ref().and_then(ExecutableFile::handle);
        handles.extend(settings.into_iter().chain(executable));
        handles.extend(self.games.handles());

        let due = [
            self.engine.next_due(),
            self.analytics.next_due(),
            self.games.next_due(),
            self.settings.next_due(),
            self.executable.as_ref().and_then(ExecutableFile::next_due),
        ];
        let timeout = due.into_iter().flatten().min().map_or(INFINITE, |due| {
            let left = due.saturating_duration_since(Instant::now()).as_micros();
            // Rounded up: waking just before it is due would only spin.
            left.div_ceil(1000).min(u128::from(INFINITE - 1)) as u32
        });
        // SAFETY: every handle stays open until the wait is over, because self
        // owns them all and is borrowed here.
        let wait = unsafe {
            MsgWaitForMultipleObjectsEx(Some(&handles), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if wait == WAIT_FAILED {
            return Err(WinError::from_thread());
        }
        // The rest looks at its own state each time round. These three would
        // forget that they were set, or stay set.
        let was_set = |handle: Option<HANDLE>| {
            handle.is_some() && handles.get(wait.0 as usize).copied() == handle
        };
        let now = Instant::now();
        if was_set(Some(self.opened_again.0)) {
            (self.on_event)(Event::OpenWindow);
        }
        if was_set(settings) {
            self.settings.notified(now);
        }
        if was_set(executable)
            && let Some(file) = &mut self.executable
        {
            file.notified(now);
        }
        Ok(())
    }

    /// Tells the rules everything that happened, in the order that makes sense:
    /// power first, because it explains why the display changed.
    fn catch_up(&mut self) {
        let received = self.window.receive();
        let power = self.power.poll();
        if power.suspended || power.woke {
            self.engine.power_changed(power);
        }
        if received.display_changed {
            self.engine.display_changed();
        }
        let now = Instant::now();
        if let Some(config) = self.settings.update(now) {
            self.engine.settings_edited(config);
        }
        if received.foreground_changed {
            self.games.foreground_changed(now);
        }
        if received.check {
            self.games.check_front(now);
        }
        self.update_games();
        while let Ok(mail) = self.mail.try_recv() {
            match mail {
                Mail::Command(command, sent) => {
                    self.prepare(&command);
                    self.engine.command(command, sent);
                }
                Mail::Checked(found) => self.engine.update_checked(found),
                Mail::Installed(result) => self.engine.update_installed(result),
                Mail::Reported(answer) => self.analytics.answered(answer, Instant::now()),
            }
        }
        // After the mail: the window may have started listening for new keys, and
        // then the press is meant for it.
        if let Some(pressed) = received.hotkey {
            self.look_at_games();
            self.engine.hotkey_pressed(pressed);
        }
        self.engine.run_due();
        let now = Instant::now();
        // Someone who quits doesn't want the new version to start instead.
        if self.engine.leaving().is_none()
            && let Some(file) = &mut self.executable
            && file.is_replaced(now)
            && !self.engine.executable_replaced()
        {
            file.look_again(now);
        }
        self.report();
    }

    /// Hands over what the rules noticed. Comes last, so that it never holds up
    /// the screen.
    fn report(&mut self) {
        let now = Instant::now();
        self.analytics.allow(self.engine.shares_usage(), now);
        if self.analytics.is_new_day(now) {
            self.engine.note_day();
        }
        let monitor = self.engine.monitor();
        for event in self.engine.take_events() {
            self.analytics.collect(&event, monitor, now);
        }
        if self.engine.leaving().is_some() {
            // Nobody would hear the answer. The next start sends it.
            self.analytics.save(now);
        } else if let Some(request) = self.analytics.save_and_send(now) {
            self.background.run(move || request.send(), Mail::Reported);
        }
    }

    /// Some commands depend on things that Windows doesn't report.
    fn prepare(&mut self, command: &Command) {
        match command {
            Command::Refresh => {
                self.settings.check_now(Instant::now());
                self.look_at_games();
            }
            Command::Flip { .. }
            | Command::StretchForGames(_)
            | Command::AddSize(_)
            | Command::RemoveSize(_) => self.look_at_games(),
            _ => {}
        }
    }

    /// Finds games that are open but were never in front.
    fn look_at_games(&mut self) {
        self.games.list_now();
        self.update_games();
    }

    fn update_games(&mut self) {
        if let Some(games) = self.games.update(Instant::now()) {
            self.engine.games_changed(games);
        }
    }
}

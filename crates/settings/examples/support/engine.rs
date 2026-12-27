//! Does to a made-up snapshot what the real engine does to the screen, about as
//! fast.

use std::{
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    thread,
    time::{Duration, Instant},
};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use vstretch_core::{
    config::{Profile, hotkey},
    display::{Mode, Size, native_mode, stretch_mode},
    engine::{Command, Handle, HotkeyProblem, Notice, Snapshot, Target, Trial, Update},
};

/// How long a monitor takes to change.
const SCREEN: Duration = Duration::from_millis(400);
/// Saving the settings file.
const DISK: Duration = Duration::from_millis(15);
const SERVER: Duration = Duration::from_millis(900);
const NOTICE: Duration = Duration::from_secs(5);
const TRIAL: Duration = Duration::from_secs(15);
/// Pretends to belong to another app, to see what that looks like.
const TAKEN_HOTKEY: &str = "Ctrl+Alt+T";

/// Runs until the window is gone. `refuses` makes every stretch fail.
pub fn start(snapshot: Snapshot, refuses: bool) -> (Handle, UnboundedReceiver<Arc<Snapshot>>) {
    let (sender, commands) = channel();
    let (changes, receiver) = unbounded();
    let engine = Engine {
        now: snapshot,
        refuses,
        changes,
        notice_ends: None,
        switched_at: None,
    };
    thread::spawn(move || engine.run(commands));
    let handle = Handle::new(move |command| {
        println!("{command:?}");
        // The thread only stops with the window.
        let _ = sender.send((command, Instant::now()));
    });
    (handle, receiver)
}

struct Engine {
    now: Snapshot,
    refuses: bool,
    changes: UnboundedSender<Arc<Snapshot>>,
    /// `None` keeps the notice the preview started with until something is
    /// clicked, so there is time to look at it.
    notice_ends: Option<Instant>,
    switched_at: Option<Instant>,
}

impl Engine {
    fn run(mut self, commands: Receiver<(Command, Instant)>) {
        loop {
            let trial_ends = self.now.trial.map(|trial| trial.ends);
            let command = match trial_ends.or(self.notice_ends) {
                Some(end) => commands.recv_timeout(end.saturating_duration_since(Instant::now())),
                None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match command {
                Ok((command, sent)) => self.carry_out(command, sent),
                Err(RecvTimeoutError::Timeout) if trial_ends.is_some() => self.end_trial(false),
                Err(RecvTimeoutError::Timeout) => self.clear_notice(),
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.publish();
        }
    }

    fn publish(&self) {
        let _ = self.changes.unbounded_send(Arc::new(self.now.clone()));
    }

    fn carry_out(&mut self, command: Command, sent: Instant) {
        // Clicks made while the screen was still changing don't add up.
        let too_early = self.switched_at.is_some_and(|end| sent < end);
        let switches = matches!(
            command,
            Command::Flip { .. } | Command::Preset(_) | Command::Custom(_)
        );
        if switches && too_early {
            return;
        }
        if command != Command::Refresh {
            self.clear_notice();
        }
        match command {
            Command::Flip { delay, .. } if self.now.stretched => self.go_native(delay),
            Command::Flip { delay, .. } => {
                let size = self.now.stretch_size();
                self.stretch(size, delay);
            }
            Command::Preset(size) => self.pick(size),
            Command::Custom(size) => {
                self.now.config.custom = Some(Profile::new(size.width, size.height));
                self.pick(size);
            }
            Command::AddSize(size) => {
                if self.now.stretched {
                    self.go_native(Duration::ZERO);
                }
                self.switch(Target::Stretch, Duration::ZERO);
                if self.refuses {
                    self.now.refused.push(size);
                    self.now.notice = Some(Notice::CantAdd(size));
                    self.notice_ends = Some(Instant::now() + NOTICE);
                } else {
                    let ends = Instant::now() + TRIAL;
                    self.now.trial = Some(Trial { size, ends });
                    self.now.stretched = true;
                }
            }
            Command::KeepSize(keep) => self.end_trial(keep),
            Command::RemoveSize(size) => {
                thread::sleep(SCREEN);
                let now = &mut self.now;
                now.config.added.retain(|added| added.size() != size);
                let modes = now.modes.iter().copied();
                now.modes = modes.filter(|mode| mode.size() != size).collect();
                if now.stretch_size() == size {
                    now.config.stretch = Profile::new(1920, 1440);
                }
            }
            Command::NativeSize(size) => {
                self.now.config.native = size.map(|size| Profile::new(size.width, size.height));
                self.native_changed();
            }
            Command::NativeRefresh(refresh) => {
                if let Some(native) = &mut self.now.config.native {
                    native.refresh = refresh;
                }
                self.native_changed();
            }
            Command::StretchRefresh(refresh) => {
                self.now.config.stretch.refresh = refresh;
                if self.now.stretched {
                    let size = self.now.stretch_size();
                    self.stretch(size, Duration::ZERO);
                }
            }
            Command::StretchForGames(on) => {
                self.now.config.auto_stretch = on;
                self.now.waiting = on && !self.now.stretched;
            }
            Command::NativeOnAltTab(on) => self.now.config.restore_on_alt_tab = on,
            Command::UseHotkey(on) => {
                self.now.config.hotkey_enabled = on;
                self.now.hotkey_problem = None;
            }
            Command::Hotkey(keys) => {
                thread::sleep(DISK);
                let taken = keys == TAKEN_HOTKEY;
                self.now.hotkey_problem = taken.then_some(HotkeyProblem::Taken);
                if !taken && hotkey::parse(&keys).is_ok() {
                    self.now.config.hotkey = keys;
                }
            }
            Command::StartWithWindows(on) => self.now.starts_with_windows = on,
            Command::ShareUsage(on) => self.now.shares_usage = Some(on),
            Command::CheckForUpdates => {
                self.now.update = Update::Checking;
                self.publish();
                thread::sleep(SERVER);
                self.now.update = Update::Ready("2.1.0".into());
            }
            Command::InstallUpdate { .. } => {
                self.now.update = Update::Installing("2.1.0".into());
                self.publish();
                thread::sleep(SERVER);
                self.now.update = Update::InstallFailed("2.1.0".into());
            }
            Command::RecordHotkey(_) | Command::Refresh | Command::Quit => {}
        }
    }

    fn end_trial(&mut self, keep: bool) {
        let Some(Trial { size, .. }) = self.now.trial.take() else {
            return;
        };
        self.go_native(Duration::ZERO);
        if keep {
            let profile = Profile::new(size.width, size.height);
            let mode = Mode {
                width: size.width,
                height: size.height,
                refresh: self.now.panel.map_or(60, |panel| panel.refresh),
            };
            let modes = self.now.modes.iter().copied();
            self.now.modes = modes.chain([mode]).collect();
            self.now.config.added.push(profile.clone());
            self.now.config.stretch = profile;
        }
    }

    fn pick(&mut self, size: Size) {
        if self.now.stretched {
            self.stretch(size, Duration::ZERO);
        } else {
            thread::sleep(DISK);
            self.now.config.stretch = Profile::new(size.width, size.height);
        }
    }

    fn stretch(&mut self, size: Size, delay: Duration) {
        self.switch(Target::Stretch, delay);
        if self.refuses {
            self.now.notice = Some(Notice::CantUse(size));
            self.notice_ends = Some(Instant::now() + NOTICE);
            return;
        }
        let now = &mut self.now;
        if now.stretch_size() != size {
            now.config.stretch = Profile::new(size.width, size.height);
        }
        let native = now.config.native.as_ref();
        now.current = Some(stretch_mode(
            &now.config.stretch,
            native,
            now.panel,
            &now.modes,
        ));
        now.stretched = true;
        now.waiting = false;
    }

    fn go_native(&mut self, delay: Duration) {
        self.switch(Target::Native, delay);
        self.now.current = self.now.native;
        self.now.stretched = false;
        self.now.stretched_for = None;
        self.now.waiting = self.now.config.auto_stretch && self.now.running.is_empty();
    }

    fn switch(&mut self, target: Target, delay: Duration) {
        self.now.switching = Some(target);
        self.publish();
        thread::sleep(delay + SCREEN);
        self.switched_at = Some(Instant::now());
        self.now.switching = None;
    }

    fn native_changed(&mut self) {
        let now = &mut self.now;
        now.native = native_mode(now.config.native.as_ref(), now.panel, &now.modes);
        if !now.stretched {
            self.go_native(Duration::ZERO);
        }
    }

    fn clear_notice(&mut self) {
        self.now.notice = None;
        self.notice_ends = None;
    }
}

//! Carries out what the rules decide, on the real display.

use std::{
    rc::Rc,
    sync::{Arc, mpsc::Sender},
    thread,
    time::Instant,
};

use anyhow::{Result, anyhow};

use super::{Mail, hotkey::Hotkey};
use crate::{
    config::{Config, Profile},
    display::{self, Mode, Screen},
    engine::{
        Event, Snapshot, last_error,
        logic::{Keys, System},
    },
    platform::Signal,
    recovery, startup,
    update::{self, Release},
};

pub(super) struct Windows {
    pub(super) hotkey: Hotkey,
    pub(super) on_event: Rc<dyn Fn(Event)>,
    pub(super) mail: Sender<Mail>,
    /// Tells the engine thread that there is mail.
    pub(super) signal: Arc<Signal>,
}

impl Windows {
    /// Runs something slow on a thread of its own and mails back the result.
    fn in_background<T: 'static>(
        &self,
        work: impl FnOnce() -> Result<T> + Send + 'static,
        reply: fn(Result<T>) -> Mail,
    ) {
        let (mail, signal) = (self.mail.clone(), self.signal.clone());
        let started = thread::Builder::new()
            .name("vstretch-update".into())
            .spawn(move || {
                // Without an answer the window would wait for one forever.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                    .unwrap_or_else(|_| Err(anyhow!("stopped unexpectedly")));
                let _ = mail.send(reply(result));
                signal.set();
            });
        if let Err(error) = started {
            let _ = self.mail.send(reply(Err(error.into())));
            self.signal.set();
        }
    }
}

impl System for Windows {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn screen(&mut self) -> Screen {
        Screen::read()
    }

    fn current(&mut self) -> Option<Mode> {
        display::current_mode().ok()
    }

    fn stretch(&mut self, mode: Mode) -> Result<Mode> {
        display::stretch(mode)
    }

    fn go_native(&mut self, native: Mode, stretch: &Profile) -> Result<Mode> {
        display::restore_native(native, stretch)
    }

    fn give_back(&mut self, mode: Mode) -> Result<Mode> {
        display::change_mode(mode)
    }

    fn set_restore_target(&mut self, native: Mode) -> Result<()> {
        recovery::retarget(native)
    }

    fn save(&mut self, config: &Config) -> Result<()> {
        config.save_default_path()
    }

    fn set_hotkey(&mut self, keys: Option<Keys>) -> Result<()> {
        self.hotkey.set(keys)
    }

    fn starts_with_windows(&mut self) -> bool {
        startup::enabled()
            .inspect_err(|error| last_error::record(&format!("{error:#}")))
            .unwrap_or(false)
    }

    fn set_starts_with_windows(&mut self, on: bool) -> Result<()> {
        startup::set_enabled(on)
    }

    fn check_for_update(&mut self) {
        self.in_background(update::check, Mail::Checked);
    }

    fn install_update(&mut self, release: Release) {
        self.in_background(move || update::install(&release), Mail::Installed);
    }

    fn publish(&mut self, snapshot: Arc<Snapshot>) {
        (self.on_event)(Event::Changed(snapshot));
    }
}

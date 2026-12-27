//! Carries out what the rules decide, on the real display.

use std::{
    path::PathBuf,
    rc::Rc,
    sync::{Arc, mpsc::Sender},
    thread,
    time::Instant,
};

use anyhow::{Context, Result};

use super::{Mail, hotkey::Hotkey};
use crate::{
    analytics,
    config::{Config, Profile},
    display::{
        self, Mode, Screen, Size, Stretched,
        driver::{self, Kept, Trial},
    },
    engine::{
        Event, Snapshot,
        logic::{Keys, System},
    },
    last_error,
    platform::Signal,
    recovery, startup,
    update::{self, Release},
};

pub(super) struct Windows {
    pub(super) hotkey: Hotkey,
    pub(super) on_event: Rc<dyn Fn(Event)>,
    pub(super) background: Background,
    /// Where vstretch was started from. An update moves the running one away.
    pub(super) executable: PathBuf,
    /// The second vstretch that shows a new size.
    pub(super) trial: Option<Trial>,
}

/// Runs slow things on threads of their own and mails back what came out.
#[derive(Clone)]
pub(super) struct Background {
    pub(super) mail: Sender<Mail>,
    /// Tells the engine thread that there is mail.
    pub(super) signal: Arc<Signal>,
}

impl Background {
    /// A panic in `work` ends the whole app like any other, and the app starts
    /// again.
    pub(super) fn run<T: 'static>(
        &self,
        work: impl FnOnce() -> Result<T> + Send + 'static,
        reply: fn(Result<T>) -> Mail,
    ) {
        let (mail, signal) = (self.mail.clone(), self.signal.clone());
        let started = thread::Builder::new()
            .name("vstretch-network".into())
            .spawn(move || {
                let _ = mail.send(reply(work()));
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

    fn monitor(&mut self) -> Option<String> {
        display::display_identity()
    }

    fn current(&mut self) -> Option<Mode> {
        display::current_mode().ok()
    }

    fn stretch(&mut self, mode: Mode) -> Result<Stretched> {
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

    fn try_size(&mut self, size: Size) -> Result<()> {
        self.trial = Some(Trial::start(&self.executable, size)?);
        Ok(())
    }

    fn keep_size(&mut self) -> Result<Kept> {
        self.trial.take().context("nothing is on trial")?.keep()
    }

    fn undo_size(&mut self) -> Result<()> {
        self.trial.take().context("nothing is on trial")?.undo()
    }

    fn remove_size(&mut self, mode: Mode) -> Result<()> {
        driver::remove(&self.executable, mode)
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

    fn can_share_usage(&self) -> bool {
        analytics::KEY.is_some()
    }

    fn check_for_update(&mut self) {
        self.background.run(update::check, Mail::Checked);
    }

    fn install_update(&mut self, release: Release) {
        self.background
            .run(move || update::install(&release), Mail::Installed);
    }

    fn publish(&mut self, snapshot: Arc<Snapshot>) {
        (self.on_event)(Event::Changed(snapshot));
    }
}

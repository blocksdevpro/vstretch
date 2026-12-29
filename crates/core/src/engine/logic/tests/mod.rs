//! The rules, on a PC that doesn't exist.

mod adding;
mod display;
mod games;
mod hotkey;
mod settings;
mod updates;
mod usage;

use std::{
    cell::{Ref, RefCell, RefMut},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow, ensure};

use super::{Engine, Games, Keys, System};
use crate::{
    config::{Config, Profile},
    display::{GpuVendor, Mode, Screen, Size, Stretched, driver::Kept},
    engine::{Command, Control, Notice, Snapshot, Target},
    game::{GAMES, Game},
    update::Release,
};

const NATIVE: Mode = mode(2560, 1440, 180);
const WIDE: Mode = mode(1920, 1440, 180);
const SMALL: Mode = mode(1440, 1080, 180);
const FULL_HD: Mode = mode(1920, 1080, 180);
/// Picked by nobody, only by someone outside.
const OTHER: Mode = mode(1280, 720, 60);

const VALORANT: &Game = &GAMES[0];
const CS2: &Game = &GAMES[1];

const NOW: Duration = Duration::ZERO;
/// How long the fake display stays black.
const SWITCH_TIME: Duration = Duration::from_millis(500);

const fn mode(width: u32, height: u32, refresh: u32) -> Mode {
    Mode {
        width,
        height,
        refresh,
    }
}

/// What reached Windows, in order.
#[derive(Debug, Clone, PartialEq)]
enum Did {
    Publish(Arc<Snapshot>),
    Stretch(Mode),
    GoNative(Mode),
    GiveBack(Mode),
    Target(Mode),
    Try(Size),
    EndTrial(bool),
    Remove(Mode),
    Save(Config),
    Check,
    Install(String),
}

struct World {
    now: Instant,
    current: Option<Mode>,
    panel: Option<Mode>,
    monitor: Option<String>,
    /// Sizes and rates the driver refuses.
    refused: Vec<Mode>,
    /// What a refused change leaves on screen, if not what was there.
    leaves: Option<Mode>,
    /// The driver keeps the shape of the picture.
    bars: bool,
    vendor: GpuVendor,
    /// In the graphics driver, on top of what the monitor offers.
    added: Vec<Mode>,
    /// The size on trial, and the screen before it.
    trial: Option<(Mode, Option<Mode>)>,
    /// Ending the trial leaves the screen as it is.
    trial_is_stuck: bool,
    adding_fails: bool,
    /// The driver saves another rate than the monitor's.
    saved_rate: u32,
    /// Windows doesn't list what the driver saved.
    is_unlisted: bool,
    /// How often everything about the display was read.
    looks: usize,
    saving_fails: bool,
    /// Keys another app holds.
    taken: Vec<Keys>,
    held: Option<Keys>,
    startup: bool,
    startup_fails: bool,
    did: Vec<Did>,
}

impl World {
    fn show(&mut self, mode: Mode) -> Result<Mode> {
        self.now += SWITCH_TIME;
        if self.refused.contains(&mode) {
            if let Some(leaves) = self.leaves.take() {
                self.current = Some(leaves);
            }
            anyhow::bail!("the driver refused {}", mode.label());
        }
        self.current = Some(mode);
        Ok(mode)
    }
}

struct Fake(Rc<RefCell<World>>);

impl System for Fake {
    fn now(&self) -> Instant {
        self.0.borrow().now
    }

    fn screen(&mut self) -> Screen {
        let mut world = self.0.borrow_mut();
        world.looks += 1;
        Screen {
            current: world.current,
            panel: world.panel,
            modes: [NATIVE, WIDE, SMALL, FULL_HD]
                .into_iter()
                .flat_map(|mode| [180, 144, 60].map(|refresh| Mode { refresh, ..mode }))
                .chain(world.added.iter().copied().filter(|_| !world.is_unlisted))
                .collect(),
            vendor: world.vendor,
        }
    }

    fn monitor(&mut self) -> Option<String> {
        self.0.borrow().monitor.clone()
    }

    fn current(&mut self) -> Option<Mode> {
        self.0.borrow().current
    }

    fn stretch(&mut self, mode: Mode) -> Result<Stretched> {
        let mut world = self.0.borrow_mut();
        world.did.push(Did::Stretch(mode));
        Ok(Stretched {
            mode: world.show(mode)?,
            bars: world.bars,
        })
    }

    fn go_native(&mut self, native: Mode, _stretch: &Profile) -> Result<Mode> {
        let mut world = self.0.borrow_mut();
        world.did.push(Did::GoNative(native));
        world.show(native)
    }

    fn give_back(&mut self, mode: Mode) -> Result<Mode> {
        let mut world = self.0.borrow_mut();
        world.did.push(Did::GiveBack(mode));
        world.show(mode)
    }

    fn set_restore_target(&mut self, native: Mode) -> Result<()> {
        self.0.borrow_mut().did.push(Did::Target(native));
        Ok(())
    }

    fn try_size(&mut self, size: Size) -> Result<()> {
        let mut world = self.0.borrow_mut();
        world.did.push(Did::Try(size));
        let before = world.current;
        let mode = mode(size.width, size.height, 180);
        world.show(mode)?;
        world.trial = Some((mode, before));
        Ok(())
    }

    fn keep_size(&mut self) -> Result<Kept> {
        let mut world = self.0.borrow_mut();
        world.did.push(Did::EndTrial(true));
        world.now += SWITCH_TIME;
        let (mode, before) = world.trial.take().expect("nothing is on trial");
        let restored = if world.trial_is_stuck {
            Err(anyhow!("the screen didn't come back"))
        } else {
            world.current = before;
            Ok(())
        };
        ensure!(!world.adding_fails, "the driver kept nothing");
        let refresh = world.saved_rate;
        let mode = Mode { refresh, ..mode };
        world.added.push(mode);
        Ok(Kept { mode, restored })
    }

    fn undo_size(&mut self) -> Result<()> {
        let mut world = self.0.borrow_mut();
        world.did.push(Did::EndTrial(false));
        world.now += SWITCH_TIME;
        let (_, before) = world.trial.take().expect("nothing is on trial");
        ensure!(!world.trial_is_stuck, "the second vstretch has stopped");
        world.current = before;
        Ok(())
    }

    fn remove_size(&mut self, mode: Mode) -> Result<()> {
        let mut world = self.0.borrow_mut();
        world.did.push(Did::Remove(mode));
        assert_ne!(world.current, Some(mode), "it is on screen");
        ensure!(!world.adding_fails, "the driver removed nothing");
        world.added.retain(|added| *added != mode);
        Ok(())
    }

    fn save(&mut self, config: &Config) -> Result<()> {
        let mut world = self.0.borrow_mut();
        ensure!(!world.saving_fails, "the disk is full");
        world.did.push(Did::Save(config.clone()));
        Ok(())
    }

    fn set_hotkey(&mut self, keys: Option<Keys>) -> Result<()> {
        let mut world = self.0.borrow_mut();
        world.held = None;
        ensure!(
            keys.is_none_or(|keys| !world.taken.contains(&keys)),
            "already registered"
        );
        world.held = keys;
        Ok(())
    }

    fn starts_with_windows(&mut self) -> bool {
        self.0.borrow().startup
    }

    fn set_starts_with_windows(&mut self, on: bool) -> Result<()> {
        let mut world = self.0.borrow_mut();
        ensure!(!world.startup_fails, "access denied");
        world.startup = on;
        Ok(())
    }

    fn can_share_usage(&self) -> bool {
        true
    }

    fn check_for_update(&mut self) {
        self.0.borrow_mut().did.push(Did::Check);
    }

    fn install_update(&mut self, release: Release) {
        let version = release.version.to_string();
        self.0.borrow_mut().did.push(Did::Install(version));
    }

    fn publish(&mut self, snapshot: Arc<Snapshot>) {
        self.0.borrow_mut().did.push(Did::Publish(snapshot));
    }
}

/// A PC with vstretch running and a 2560 × 1440 monitor. 1920 × 1440 is picked.
struct Pc {
    world: Rc<RefCell<World>>,
    engine: Engine<Fake>,
    latest: Arc<Snapshot>,
}

impl Pc {
    fn new() -> Self {
        Self::with(|_, _| {})
    }

    fn with(prepare: impl FnOnce(&mut World, &mut Config)) -> Self {
        let mut world = World {
            now: Instant::now(),
            current: Some(NATIVE),
            panel: Some(NATIVE),
            monitor: Some("first".into()),
            refused: Vec::new(),
            leaves: None,
            bars: false,
            vendor: GpuVendor::Nvidia,
            added: Vec::new(),
            trial: None,
            trial_is_stuck: false,
            adding_fails: false,
            saved_rate: 180,
            is_unlisted: false,
            looks: 0,
            saving_fails: false,
            taken: Vec::new(),
            held: None,
            startup: false,
            startup_fails: false,
            did: Vec::new(),
        };
        let mut config = Config {
            stretch: Profile::new(WIDE.width, WIDE.height),
            start_with_windows: Some(false),
            ..Config::default()
        };
        prepare(&mut world, &mut config);
        let world = Rc::new(RefCell::new(world));
        let mut engine = Engine::new(Fake(world.clone()), config);
        let latest = engine.first_snapshot();
        Self {
            world,
            engine,
            latest,
        }
    }

    fn world(&self) -> RefMut<'_, World> {
        self.world.borrow_mut()
    }

    /// Gives a command now.
    fn say(&mut self, command: Command) {
        let now = self.world().now;
        self.say_at(command, now);
    }

    fn say_at(&mut self, command: Command, sent: Instant) {
        self.engine.command(command, sent);
        self.check();
    }

    fn flip(&mut self) {
        self.say(Command::Flip {
            delay: NOW,
            by: Control::Hotkey,
        });
    }

    fn preset(&mut self, mode: Mode) {
        self.say(Command::Preset(mode.size()));
    }

    /// Lets time go by, with the thread waking when something is due.
    fn pass(&mut self, time: Duration) {
        let end = self.world().now + time;
        while let Some(due) = self.engine.next_due().filter(|&due| due <= end) {
            let now = self.world().now;
            self.world().now = now.max(due);
            self.engine.run_due();
        }
        // A switch on the way may have taken longer than that.
        let now = self.world().now;
        self.world().now = now.max(end);
        self.check();
    }

    fn games(&mut self, running: &[&'static Game], in_front: Option<&'static Game>) {
        let running = running.to_vec();
        self.engine.games_changed(Games { running, in_front });
        self.check();
    }

    fn play(&mut self, game: &'static Game) {
        self.games(&[game], Some(game));
    }

    fn close_games(&mut self) {
        self.games(&[], None);
    }

    /// Someone else changes the display, and Windows says so.
    fn outside(&mut self, mode: Mode) {
        self.world().current = Some(mode);
        self.engine.display_changed();
        self.check();
    }

    /// The latest snapshot always says what is on screen.
    fn check(&mut self) {
        let published = self.did().iter().rev().find_map(|did| match did {
            Did::Publish(snapshot) => Some(snapshot.clone()),
            _ => None,
        });
        if let Some(snapshot) = published {
            self.latest = snapshot;
        }
        assert_eq!(self.latest.current, self.world.borrow().current);
    }

    fn did(&self) -> Ref<'_, Vec<Did>> {
        Ref::map(self.world.borrow(), |world| &world.did)
    }

    /// Everything but the snapshots, since the last time this was asked.
    fn did_to_windows(&self) -> Vec<Did> {
        let mut world = self.world();
        std::mem::take(&mut world.did)
            .into_iter()
            .filter(|did| !matches!(did, Did::Publish(_) | Did::Check))
            .collect()
    }

    /// The status line of every snapshot since [`Pc::did_to_windows`].
    fn statuses(&self) -> Vec<String> {
        let published = |did: &Did| match did {
            Did::Publish(snapshot) => Some(snapshot.status()),
            _ => None,
        };
        self.did().iter().filter_map(published).collect()
    }

    fn screen(&self) -> Option<Mode> {
        self.world.borrow().current
    }

    fn picked(&self) -> Size {
        self.latest.stretch_size()
    }

    fn notice(&self) -> Option<Notice> {
        self.latest.notice
    }

    /// `switching` was already published when Windows was asked for `change`.
    fn announced(&self, change: &Did, target: Target) -> bool {
        let did = self.did();
        let at = did.iter().position(|did| did == change);
        did[..at.expect("the change never happened")]
            .iter()
            .rev()
            .find_map(|did| match did {
                Did::Publish(snapshot) => Some(snapshot.switching == Some(target)),
                _ => None,
            })
            .unwrap_or(false)
    }
}

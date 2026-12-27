//! What the rules need from Windows, so tests can stand in for it.

use std::{sync::Arc, time::Instant};

use anyhow::Result;

use crate::{
    config::{Config, Profile},
    display::{Mode, Screen, Size, Stretched, driver::Kept},
    engine::Snapshot,
    update::Release,
};

/// Modifiers and a virtual-key code, as `config::hotkey::parse` returns them.
pub(in crate::engine) type Keys = (u32, u32);

pub(in crate::engine) trait System {
    fn now(&self) -> Instant;

    /// Everything about the display. Slow, so only when it may have changed.
    fn screen(&mut self) -> Screen;
    /// Which monitor is the primary one. `None` if Windows doesn't name it.
    fn monitor(&mut self) -> Option<String>;
    /// Only what is on screen now.
    fn current(&mut self) -> Option<Mode>;
    /// Fills the monitor with `mode` and returns what Windows really applied.
    fn stretch(&mut self, mode: Mode) -> Result<Stretched>;
    /// Goes native because a person said so, or changed what native is.
    /// `stretch` is the picked size, which old versions could leave behind as
    /// the Windows default.
    fn go_native(&mut self, native: Mode, stretch: &Profile) -> Result<Mode>;
    /// Gives back a mode that was on screen before.
    fn give_back(&mut self, mode: Mode) -> Result<Mode>;
    /// What a crash while stretched goes back to from now on.
    fn set_restore_target(&mut self, native: Mode) -> Result<()>;

    /// Shows a size the monitor doesn't offer, without adding it yet.
    fn try_size(&mut self, size: Size) -> Result<()>;
    /// Adds the size to the graphics driver, then goes back to the screen before
    /// [`System::try_size`]. Fails only if the driver has nothing new.
    fn keep_size(&mut self) -> Result<Kept>;
    /// Goes back to the screen before [`System::try_size`].
    fn undo_size(&mut self) -> Result<()>;
    /// Takes out a size that vstretch added. It isn't on screen now.
    fn remove_size(&mut self, mode: Mode) -> Result<()>;

    fn save(&mut self, config: &Config) -> Result<()>;

    /// Replaces the hotkey. `None` releases it. After an error none is held.
    fn set_hotkey(&mut self, keys: Option<Keys>) -> Result<()>;

    /// What Windows has registered.
    fn starts_with_windows(&mut self) -> bool;
    fn set_starts_with_windows(&mut self, on: bool) -> Result<()>;

    /// False in builds that have nowhere to send usage data.
    fn can_share_usage(&self) -> bool;

    /// Answers later through `Engine::update_checked`.
    fn check_for_update(&mut self);
    /// Answers later through `Engine::update_installed`.
    fn install_update(&mut self, release: Release);

    fn publish(&mut self, snapshot: Arc<Snapshot>);
}

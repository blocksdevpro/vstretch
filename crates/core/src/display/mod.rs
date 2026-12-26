//! Display modes, the rules that pick native and stretch targets, and the
//! journaled actions that change the primary display.
//!
//! The raw Windows calls live in [`win32`]. Changes go through `recovery`, which
//! journals them first and then calls back into [`win32::apply_mode`].

pub mod driver;
mod win32;

use std::{fmt, sync::Arc};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub use win32::{GpuVendor, available_modes, current_mode, diagnose, panel_mode, primary_adapter};
pub(crate) use win32::{apply_mode, desktop_snapshot, saved_mode};

use crate::config::Profile;

/// Last-resort Hz when CCD and the profile both omit refresh.
pub const FALLBACK_REFRESH_HZ: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh: u32,
}

/// Width and height, without a refresh rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

/// Written the way people read it: `1920 × 1440`, never split across lines.
impl fmt::Display for Size {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}\u{a0}×\u{a0}{}", self.width, self.height)
    }
}

impl Mode {
    pub const fn size(self) -> Size {
        Size::new(self.width, self.height)
    }

    pub fn label(self) -> String {
        format!("{}x{} @ {}Hz", self.width, self.height, self.refresh)
    }

    pub fn size_eq(self, other: Mode) -> bool {
        self.width == other.width && self.height == other.height
    }

    /// True when dimensions match and refresh is equal or within ±1 Hz
    /// (drivers commonly normalize 59↔60, 143↔144, 164↔165, 239↔240).
    pub fn matches_approx(self, other: Mode) -> bool {
        self.size_eq(other) && self.refresh.abs_diff(other.refresh) <= 1
    }

    pub fn matches_profile(self, p: &Profile) -> bool {
        self.width == p.width
            && self.height == p.height
            && p.refresh.is_none_or(|r| r == self.refresh)
    }
}

/// The monitor identity and settings needed to recover an interrupted session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesktopSnapshot {
    pub monitor: String,
    pub mode: Mode,
    pub scaling: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ccd_scaling: Option<u32>,
}

impl DesktopSnapshot {
    /// Unknown scaling cannot prove that an explicit scaling request is active.
    ///
    /// AMD drivers often omit GDI `DM_DISPLAYFIXEDOUTPUT` while reporting
    /// `DISPLAYCONFIG_SCALING_STRETCHED` through CCD, so either signal proves
    /// stretch scaling is already active.
    pub(crate) fn matches_settings(&self, mode: Mode, scaling: Option<u32>) -> bool {
        let scaling_matches = match scaling {
            None => true,
            Some(value) if value == win32::STRETCH_SCALING => {
                self.scaling == Some(value)
                    || self.ccd_scaling == Some(win32::CCD_SCALING_STRETCHED)
            }
            Some(value) => self.scaling == Some(value),
        };
        self.mode == mode && scaling_matches
    }
}

/// The primary display in one look. A field is `None` or empty when Windows
/// could not report it, so callers can keep running and show the gap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// The active desktop mode.
    pub current: Option<Mode>,
    /// The monitor's real output signal, even while stretched.
    pub panel: Option<Mode>,
    /// Every mode the monitor can be switched to.
    pub modes: Arc<[Mode]>,
    pub vendor: GpuVendor,
}

impl Screen {
    /// Takes tens of milliseconds. [`current_mode`] alone takes almost none.
    pub fn read() -> Self {
        let (panel, modes) = win32::panel_and_selectable_modes();
        Self {
            current: current_mode().ok(),
            panel,
            modes: modes.into(),
            vendor: primary_adapter().map_or(GpuVendor::Other, |adapter| adapter.vendor),
        }
    }

    /// What the screen goes back to: the size set by hand, or else the panel.
    pub fn native(&self, by_hand: Option<&Profile>) -> Option<Mode> {
        native_mode(by_hand, self.panel, &self.modes)
    }

    /// The desktop has its native size. Its rate can still be another one.
    pub fn is_native(&self, by_hand: Option<&Profile>) -> bool {
        match (self.current, self.native(by_hand)) {
            (Some(current), Some(native)) => current.size_eq(native),
            _ => false,
        }
    }

    /// Windows shows `stretch` now. Any other size that isn't native was picked
    /// elsewhere, and is neither.
    pub fn is_stretched(&self, stretch: Size, by_hand: Option<&Profile>) -> bool {
        !self.is_native(by_hand) && self.current.map(Mode::size) == Some(stretch)
    }

    /// The mode to ask for when stretching to `profile`.
    pub fn stretch(&self, profile: &Profile, native: Option<&Profile>) -> Mode {
        stretch_mode(profile, native, self.panel, &self.modes)
    }
}

/// Refresh rates the monitor offers at `size`, highest first.
pub fn rates(modes: &[Mode], size: Size) -> Vec<u32> {
    let mut rates: Vec<u32> = modes
        .iter()
        .filter(|mode| mode.size() == size)
        .map(|mode| mode.refresh)
        .collect();
    rates.sort_unstable_by(|a, b| b.cmp(a));
    rates.dedup();
    rates
}

/// What native means: the size set by hand, or else the panel itself.
pub fn native_mode(by_hand: Option<&Profile>, panel: Option<Mode>, modes: &[Mode]) -> Option<Mode> {
    let Some(profile) = by_hand else {
        return panel;
    };
    let refresh = panel.map_or(FALLBACK_REFRESH_HZ, |panel| panel.refresh);
    Some(resolve_mode(profile, refresh, modes))
}

/// The mode to ask for when stretching to `profile`.
///
/// Without a rate of its own it follows a native rate set by hand, as long as
/// this size offers that rate, and the monitor's own rate otherwise.
pub fn stretch_mode(
    profile: &Profile,
    native: Option<&Profile>,
    panel: Option<Mode>,
    modes: &[Mode],
) -> Mode {
    let native_rate = native.and_then(|native| native.refresh);
    let offered = native_rate.filter(|&hz| {
        rates(modes, profile.size())
            .iter()
            .any(|rate| rate.abs_diff(hz) <= 1)
    });
    let refresh = offered
        .or(panel.map(|panel| panel.refresh))
        .or(native_rate)
        .unwrap_or(FALLBACK_REFRESH_HZ);
    resolve_mode(profile, refresh, modes)
}

/// Picks the best driver-supported refresh rate for a profile.
///
/// AMD and Intel drivers frequently expose lower-than-panel refresh rates for
/// stretched resolutions (e.g. 120 Hz or 60 Hz on a 165 Hz laptop panel) or
/// differ by ±1 Hz from CCD `vSyncFreq` (143 vs 144, 59 vs 60).
fn resolve_mode(profile: &Profile, automatic_refresh: u32, modes: &[Mode]) -> Mode {
    let target_hz = profile.refresh.unwrap_or(automatic_refresh);
    let rates = rates(modes, profile.size());
    let near = |&hz: &u32| hz.abs_diff(target_hz) <= 1;

    let refresh = if rates.is_empty() || rates.contains(&target_hz) {
        target_hz
    } else if let Some(near) = rates.iter().copied().find(near) {
        near
    } else if profile.refresh.is_none() {
        // Highest first, so this is the fastest rate below the target.
        rates
            .iter()
            .copied()
            .find(|&hz| hz <= target_hz)
            .unwrap_or(rates[0])
    } else {
        target_hz
    };

    Mode {
        width: profile.width,
        height: profile.height,
        refresh,
    }
}

/// Changes the primary display, journaling the change for crash recovery.
pub fn change_mode(mode: Mode) -> Result<Mode> {
    crate::recovery::change(mode, None)
}

/// What Windows made of a stretch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stretched {
    pub mode: Mode,
    /// The driver kept the shape of the picture, so there are black bars.
    pub bars: bool,
}

/// Shows `mode` across the whole panel and returns what Windows really applied.
pub fn stretch(mode: Mode) -> Result<Stretched> {
    // A 4:3 resolution alone can preserve its aspect ratio and leave side bars.
    let mode = crate::recovery::change(mode, Some(win32::STRETCH_SCALING))?;
    Ok(Stretched {
        mode,
        bars: win32::has_bars(),
    })
}

/// Only an explicit Native choice repairs a stretch default saved by old versions.
pub fn restore_native(mode: Mode, stretch: &Profile) -> Result<Mode> {
    crate::recovery::restore_native(mode, stretch)
}

/// Goes native when stretched, and stretches from anything else, like the switch
/// in the window.
pub fn toggle(profile: &Profile, native_by_hand: Option<&Profile>) -> Result<Mode> {
    let screen = Screen::read();
    // Stretching without a way back would strand the desktop.
    let native = screen
        .native(native_by_hand)
        .context("could not detect native resolution")?;
    if screen.is_stretched(profile.size(), native_by_hand) {
        restore_native(native, profile)
    } else {
        Ok(stretch(screen.stretch(profile, native_by_hand))?.mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, refresh: u32) -> Mode {
        Mode {
            width,
            height,
            refresh,
        }
    }

    fn at(width: u32, height: u32, refresh: u32) -> Profile {
        Profile {
            refresh: Some(refresh),
            ..Profile::new(width, height)
        }
    }

    const PANEL: Mode = Mode {
        width: 2560,
        height: 1440,
        refresh: 180,
    };

    #[test]
    fn matches_profile_ignores_refresh_when_unset() {
        let p = Profile::new(1920, 1080);
        assert!(mode(1920, 1080, 60).matches_profile(&p));
        assert!(mode(1920, 1080, 180).matches_profile(&p));
        assert!(!mode(2560, 1440, 180).matches_profile(&p));
    }

    #[test]
    fn matches_profile_requires_refresh_when_set() {
        let p = at(1920, 1080, 180);
        assert!(mode(1920, 1080, 180).matches_profile(&p));
        assert!(!mode(1920, 1080, 60).matches_profile(&p));
    }

    #[test]
    fn native_is_the_panel_unless_set_by_hand() {
        assert_eq!(native_mode(None, Some(PANEL), &[]), Some(PANEL));
        assert_eq!(native_mode(None, None, &[]), None);
        assert_eq!(
            native_mode(Some(&at(1920, 1080, 60)), Some(PANEL), &[]),
            Some(mode(1920, 1080, 60))
        );
    }

    #[test]
    fn native_without_a_rate_uses_the_panel_rate_or_the_best_below_it() {
        let by_hand = Profile::new(1920, 1080);
        assert_eq!(
            native_mode(Some(&by_hand), Some(PANEL), &[]),
            Some(mode(1920, 1080, 180))
        );
        let modes = [mode(1920, 1080, 144), mode(1920, 1080, 60)];
        assert_eq!(
            native_mode(Some(&by_hand), Some(PANEL), &modes),
            Some(mode(1920, 1080, 144))
        );
        assert_eq!(
            native_mode(Some(&by_hand), None, &[]),
            Some(mode(1920, 1080, FALLBACK_REFRESH_HZ))
        );
    }

    #[test]
    fn a_size_picked_elsewhere_is_neither_native_nor_stretched() {
        let stretch = Size::new(1440, 1080);
        let showing = |current| {
            let screen = Screen {
                current,
                panel: Some(PANEL),
                modes: Arc::new([]),
                vendor: GpuVendor::Other,
            };
            (screen.is_native(None), screen.is_stretched(stretch, None))
        };
        assert_eq!(showing(Some(mode(2560, 1440, 60))), (true, false));
        assert_eq!(showing(Some(mode(1440, 1080, 60))), (false, true));
        assert_eq!(showing(Some(mode(1280, 720, 60))), (false, false));
        assert_eq!(showing(None), (false, false));
    }

    #[test]
    fn automatic_stretch_rate_follows_native() {
        let modes = [
            mode(1440, 1080, 180),
            mode(1440, 1080, 144),
            mode(1440, 1080, 60),
        ];
        let stretch = Profile::new(1440, 1080);
        assert_eq!(
            stretch_mode(&stretch, None, Some(PANEL), &modes),
            mode(1440, 1080, 180)
        );
        // A native rate set by hand wins where this size offers it.
        assert_eq!(
            stretch_mode(&stretch, Some(&at(2560, 1440, 144)), Some(PANEL), &modes),
            mode(1440, 1080, 144)
        );
        assert_eq!(
            stretch_mode(&stretch, Some(&at(2560, 1440, 100)), Some(PANEL), &modes),
            mode(1440, 1080, 180)
        );
        // Nothing known about the monitor.
        assert_eq!(
            stretch_mode(&stretch, None, None, &[]),
            mode(1440, 1080, FALLBACK_REFRESH_HZ)
        );
    }

    #[test]
    fn stretch_rate_adapts_to_amd_and_intel_drivers() {
        let automatic = |profile: &Profile, panel_hz, modes: &[Mode]| {
            stretch_mode(profile, None, Some(mode(1920, 1080, panel_hz)), modes)
        };
        // Intel 165Hz laptop panel whose 1280x960 only supports 120Hz and 60Hz.
        let intel_modes = [
            mode(1920, 1080, 165),
            mode(1280, 960, 120),
            mode(1280, 960, 60),
        ];
        assert_eq!(
            automatic(&Profile::new(1280, 960), 165, &intel_modes),
            mode(1280, 960, 120)
        );

        // AMD fractional ±1 Hz match: panel reports 143Hz while driver lists 144Hz.
        let amd_modes = [mode(1440, 1080, 144), mode(1440, 1080, 60)];
        assert_eq!(
            automatic(&Profile::new(1440, 1080), 143, &amd_modes),
            mode(1440, 1080, 144)
        );

        // Explicit refresh in config stays explicit (except ±1 Hz driver match).
        assert_eq!(
            automatic(&at(1280, 960, 144), 165, &intel_modes),
            mode(1280, 960, 144)
        );

        // Unlisted resolution keeps the target Hz so the driver error reports it.
        assert_eq!(
            automatic(&Profile::new(1728, 1080), 165, &intel_modes),
            mode(1728, 1080, 165)
        );
    }

    #[test]
    fn rates_are_for_one_size_and_highest_first() {
        let modes = [
            mode(1440, 1080, 60),
            mode(1920, 1080, 240),
            mode(1440, 1080, 144),
            mode(1440, 1080, 60),
        ];
        assert_eq!(rates(&modes, Size::new(1440, 1080)), [144, 60]);
        assert!(rates(&modes, Size::new(800, 600)).is_empty());
    }

    #[test]
    fn desktop_snapshot_accepts_ccd_stretched_when_gdi_omits_fixed_output() {
        let amd_stretched = DesktopSnapshot {
            monitor: "monitor-amd".into(),
            mode: mode(1440, 1080, 144),
            scaling: None,
            ccd_scaling: Some(win32::CCD_SCALING_STRETCHED),
        };
        assert!(
            amd_stretched.matches_settings(mode(1440, 1080, 144), Some(win32::STRETCH_SCALING))
        );

        let aspect_centered = DesktopSnapshot {
            ccd_scaling: Some(4),
            ..amd_stretched.clone()
        };
        assert!(
            !aspect_centered.matches_settings(mode(1440, 1080, 144), Some(win32::STRETCH_SCALING))
        );

        let unknown = DesktopSnapshot {
            ccd_scaling: None,
            ..amd_stretched
        };
        assert!(!unknown.matches_settings(mode(1440, 1080, 144), Some(win32::STRETCH_SCALING)));
    }
}

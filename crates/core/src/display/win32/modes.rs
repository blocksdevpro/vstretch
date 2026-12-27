//! The current mode, and every mode Windows lists for the primary display.

use std::{
    collections::BTreeSet,
    mem,
    sync::{Arc, Mutex, PoisonError},
};

use anyhow::{Result, bail};
use windows::{
    Win32::Graphics::Gdi::{
        DEVMODEW, DM_DISPLAYFIXEDOUTPUT, DM_DISPLAYORIENTATION, EDS_RAWMODE, ENUM_CURRENT_SETTINGS,
        ENUM_DISPLAY_SETTINGS_FLAGS, ENUM_DISPLAY_SETTINGS_MODE, ENUM_REGISTRY_SETTINGS,
        EnumDisplaySettingsExW, EnumDisplaySettingsW,
    },
    core::PCWSTR,
};

use super::{
    adapter::{monitor_ids, primary_display_name},
    ccd::primary_ccd_scaling,
    panel::panel_mode_among,
};
use crate::display::{DesktopSnapshot, Mode};

fn mode_from_devmode(devmode: &DEVMODEW) -> Mode {
    Mode {
        width: devmode.dmPelsWidth,
        height: devmode.dmPelsHeight,
        refresh: devmode.dmDisplayFrequency,
    }
}

pub(super) fn empty_devmode() -> DEVMODEW {
    DEVMODEW {
        dmSize: mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    }
}

pub(super) fn devmode_orientation(devmode: &DEVMODEW) -> Option<u32> {
    if devmode.dmFields.contains(DM_DISPLAYORIENTATION) {
        // SAFETY: DM_DISPLAYORIENTATION identifies this union member.
        Some(unsafe { devmode.Anonymous1.Anonymous2.dmDisplayOrientation }.0)
    } else {
        None
    }
}

pub(super) fn devmode_fixed_output(devmode: &DEVMODEW) -> Option<u32> {
    if devmode.dmFields.contains(DM_DISPLAYFIXEDOUTPUT) {
        // SAFETY: DM_DISPLAYFIXEDOUTPUT identifies this union member.
        Some(unsafe { devmode.Anonymous1.Anonymous2.dmDisplayFixedOutput }.0)
    } else {
        None
    }
}

/// Identifies the primary monitor and its exact settings for crash recovery.
pub fn desktop_snapshot() -> Result<DesktopSnapshot> {
    let name = primary_display_name()?;
    let monitors = monitor_ids(&name);
    anyhow::ensure!(
        !monitors.is_empty(),
        "could not identify the primary monitor for crash recovery"
    );
    let mut devmode = empty_devmode();
    // SAFETY: name and the correctly sized output buffer remain valid for the call.
    anyhow::ensure!(
        unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_CURRENT_SETTINGS, &mut devmode) }
            .as_bool(),
        "could not capture the desktop for crash recovery"
    );
    let scaling = devmode_fixed_output(&devmode).filter(|&value| value <= 2);
    let ccd_scaling = primary_ccd_scaling(&name);
    Ok(DesktopSnapshot {
        monitor: monitors.join("\n"),
        mode: mode_from_devmode(&devmode),
        scaling,
        ccd_scaling,
    })
}

/// The mode Windows restores at sign-in, from the registry.
pub fn saved_mode() -> Result<Mode> {
    let mut devmode = empty_devmode();
    // SAFETY: dmSize describes the writable output buffer.
    anyhow::ensure!(
        unsafe { EnumDisplaySettingsW(None, ENUM_REGISTRY_SETTINGS, &mut devmode) }.as_bool(),
        "could not read the saved Windows display mode"
    );
    let mode = mode_from_devmode(&devmode);
    if mode.width > 0 && mode.height > 0 && mode.refresh > 0 {
        return Ok(mode);
    }
    if let Ok(name) = primary_display_name() {
        let mut named = empty_devmode();
        // SAFETY: name is nul-terminated and dmSize describes the writable buffer.
        if unsafe {
            EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_REGISTRY_SETTINGS, &mut named)
        }
        .as_bool()
        {
            let named_mode = mode_from_devmode(&named);
            if named_mode.width > 0 && named_mode.height > 0 && named_mode.refresh > 0 {
                return Ok(named_mode);
            }
        }
    }
    Ok(mode)
}

pub(super) fn current_devmode() -> Result<DEVMODEW> {
    let mut devmode = empty_devmode();
    // SAFETY: dmSize describes the writable DEVMODEW passed to Windows.
    if !unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut devmode) }.as_bool() {
        bail!("Windows could not read the primary display's current resolution");
    }
    Ok(devmode)
}

/// The primary display's active desktop mode.
pub fn current_mode() -> Result<Mode> {
    Ok(mode_from_devmode(&current_devmode()?))
}

fn enumerate_devmodes(flags: ENUM_DISPLAY_SETTINGS_FLAGS) -> Vec<DEVMODEW> {
    let mut result = Vec::new();
    let mut i = 0u32;
    loop {
        let mut devmode = empty_devmode();
        // SAFETY: the buffer is initialized with its size before each query.
        let ok = unsafe {
            if flags.0 == 0 {
                EnumDisplaySettingsW(None, ENUM_DISPLAY_SETTINGS_MODE(i), &mut devmode)
            } else {
                EnumDisplaySettingsExW(None, ENUM_DISPLAY_SETTINGS_MODE(i), &mut devmode, flags)
            }
        };
        if !ok.as_bool() {
            break;
        }
        i += 1;
        if devmode.dmPelsWidth == 0 || devmode.dmPelsHeight == 0 || devmode.dmDisplayFrequency == 0
        {
            continue;
        }
        result.push(devmode);
    }
    result
}

/// Everything Windows lists for one display.
pub(super) struct Listed {
    /// The display this is for. `None` if Windows doesn't name its monitor.
    pub(super) display: Option<String>,
    pub(super) normal: Vec<DEVMODEW>,
    /// Also the modes that only `EDS_RAWMODE` reveals.
    pub(super) raw: Vec<DEVMODEW>,
}

/// Listing takes Windows tens of milliseconds, so the last list is kept for the
/// next switch.
static LISTED: Mutex<Option<Arc<Listed>>> = Mutex::new(None);

/// The monitors behind the primary display and which way it is turned. A list of
/// modes is good for as long as this stays the same.
pub fn display_identity() -> Option<String> {
    let monitors = monitor_ids(&primary_display_name().ok()?);
    let orientation = devmode_orientation(&current_devmode().ok()?);
    (!monitors.is_empty()).then(|| format!("{monitors:?} {orientation:?}"))
}

/// Asks Windows for the modes again.
pub(super) fn list_modes() -> Arc<Listed> {
    let listed = Arc::new(Listed {
        display: display_identity(),
        normal: enumerate_devmodes(ENUM_DISPLAY_SETTINGS_FLAGS(0)),
        raw: enumerate_devmodes(EDS_RAWMODE),
    });
    *LISTED.lock().unwrap_or_else(PoisonError::into_inner) = Some(listed.clone());
    listed
}

/// Forgets the last list, for when the driver has just learned a new size.
pub fn refresh_modes() {
    list_modes();
}

/// The last list, or a new one if another monitor is the primary one by now.
pub(super) fn listed_modes() -> Arc<Listed> {
    let last = LISTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    match last {
        Some(last) if last.display.is_some() && last.display == display_identity() => last,
        _ => list_modes(),
    }
}

/// Unique width×height@Hz modes Windows reports for the primary display.
///
/// Prefers modes matching the active color depth (typically 32-bit on Windows 10/11)
/// so legacy 8-bit/16-bit modes on some Intel/AMD drivers do not pollute pickers.
pub fn available_modes() -> Vec<Mode> {
    let devmodes = enumerate_devmodes(ENUM_DISPLAY_SETTINGS_FLAGS(0));
    unique_modes(devmodes.iter(), current_bpp())
}

/// The panel's native mode, and [`available_modes`] plus the adapter modes that
/// only `EDS_RAWMODE` reveals.
///
/// [`apply_mode`](super::apply_mode) falls back to raw modes when the standard
/// list hides a size, so these are the sizes a stretch preset can actually
/// switch to.
pub fn panel_and_selectable_modes() -> (Option<Mode>, Vec<Mode>) {
    let listed = list_modes();
    let current_bpp = current_bpp();
    let panel = panel_mode_among(&unique_modes(listed.normal.iter(), current_bpp)).ok();
    let selectable = unique_modes(listed.normal.iter().chain(&listed.raw), current_bpp);
    (panel, selectable)
}

fn current_bpp() -> u32 {
    current_devmode().map_or(0, |devmode| devmode.dmBitsPerPel)
}

pub(super) fn unique_modes<'a>(
    devmodes: impl Iterator<Item = &'a DEVMODEW> + Clone,
    preferred_bpp: u32,
) -> Vec<Mode> {
    let filter_by_bpp =
        preferred_bpp > 0 && devmodes.clone().any(|dm| dm.dmBitsPerPel == preferred_bpp);

    let mut seen = BTreeSet::new();
    for dm in devmodes {
        if filter_by_bpp && dm.dmBitsPerPel != preferred_bpp {
            continue;
        }
        seen.insert((dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency));
    }

    let mut modes: Vec<Mode> = seen
        .into_iter()
        .map(|(width, height, refresh)| Mode {
            width,
            height,
            refresh,
        })
        .collect();
    modes.sort_by(|a, b| {
        b.height
            .cmp(&a.height)
            .then(b.width.cmp(&a.width))
            .then(b.refresh.cmp(&a.refresh))
    });
    modes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_for_another_monitor_is_not_used() {
        let other = Arc::new(Listed {
            display: Some("another monitor".into()),
            normal: Vec::new(),
            raw: Vec::new(),
        });
        *LISTED.lock().unwrap() = Some(other.clone());
        assert!(!Arc::ptr_eq(&listed_modes(), &other));
    }
}

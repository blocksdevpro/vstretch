//! The signal on the cable and how the picture is scaled onto it, through CCD
//! (`QueryDisplayConfig` and `SetDisplayConfig`).

use std::mem;

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE, DISPLAYCONFIG_DEVICE_INFO_HEADER,
            DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
            DISPLAYCONFIG_MODE_INFO_TYPE_TARGET, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_ROTATION,
            DISPLAYCONFIG_ROTATION_ROTATE90, DISPLAYCONFIG_ROTATION_ROTATE270,
            DISPLAYCONFIG_SCALING, DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX,
            DISPLAYCONFIG_SCALING_CENTERED, DISPLAYCONFIG_SCALING_STRETCHED,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_PREFERRED_MODE,
            DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
            QueryDisplayConfig, SDC_ALLOW_CHANGES, SDC_APPLY, SDC_SAVE_TO_DATABASE,
            SDC_USE_SUPPLIED_DISPLAY_CONFIG, SetDisplayConfig,
        },
        Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, WIN32_ERROR},
        Graphics::Gdi::DISPLAYCONFIG_PATH_ACTIVE,
    },
    core::Error as WinError,
};

use super::{
    STRETCH_SCALING,
    adapter::primary_display_name,
    modes::{current_devmode, devmode_fixed_output},
};

pub(super) struct ActiveDisplayConfig {
    pub(super) paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    pub(super) modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

pub(super) fn query_active_display_config() -> Result<ActiveDisplayConfig> {
    // Topology changes during monitor wake or mode switch can grow the required
    // buffer between GetDisplayConfigBufferSizes and QueryDisplayConfig.
    for _ in 0..5 {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        // SAFETY: both count pointers refer to initialized, writable values.
        let status = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if status != ERROR_SUCCESS {
            return Err(WinError::from(status).into());
        }

        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];

        // SAFETY: the buffers have the capacities reported by Windows.
        let status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if status != ERROR_SUCCESS {
            return Err(WinError::from(status).into());
        }

        paths.truncate(path_count as usize);
        modes.truncate(mode_count as usize);
        return Ok(ActiveDisplayConfig { paths, modes });
    }
    Err(WinError::from(ERROR_INSUFFICIENT_BUFFER).into())
}

pub(super) fn path_matches_gdi_name(
    path: &DISPLAYCONFIG_PATH_INFO,
    target_name: &[u16; 32],
) -> bool {
    if path.flags & DISPLAYCONFIG_PATH_ACTIVE == 0 {
        return false;
    }
    let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: path.sourceInfo.adapterId,
            id: path.sourceInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: header is the first field of this repr(C) structure, and its
    // size and type tell Windows to fill a DISPLAYCONFIG_SOURCE_DEVICE_NAME.
    let status = WIN32_ERROR(unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } as u32);
    // On hybrid GPU / dock setups a secondary adapter path can fail; skip it
    // instead of aborting discovery of the primary display.
    status == ERROR_SUCCESS && source.viewGdiDeviceName == *target_name
}

pub(super) fn query_target_preferred_mode(
    path: &DISPLAYCONFIG_PATH_INFO,
) -> Option<((u32, u32), (u32, u32))> {
    let mut preferred = DISPLAYCONFIG_TARGET_PREFERRED_MODE {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE,
            size: mem::size_of::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>() as u32,
            adapterId: path.targetInfo.adapterId,
            id: path.targetInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: header is the first field of this repr(C) structure, and its
    // size and type tell Windows to fill a DISPLAYCONFIG_TARGET_PREFERRED_MODE.
    let status = WIN32_ERROR(unsafe { DisplayConfigGetDeviceInfo(&mut preferred.header) } as u32);
    if status != ERROR_SUCCESS || preferred.width == 0 || preferred.height == 0 {
        return None;
    }
    let freq = preferred.targetMode.targetVideoSignalInfo.vSyncFreq;
    Some((
        (preferred.width, preferred.height),
        (freq.Numerator, freq.Denominator),
    ))
}

pub(super) fn primary_ccd_scaling(primary_name: &[u16; 32]) -> Option<u32> {
    let config = query_active_display_config().ok()?;
    for path in &config.paths {
        if !path_matches_gdi_name(path, primary_name) {
            continue;
        }
        let scaling = path.targetInfo.scaling.0;
        if scaling > 0 {
            return Some(scaling as u32);
        }
    }
    None
}

pub(super) fn is_rotated_90_or_270(rotation: DISPLAYCONFIG_ROTATION) -> bool {
    rotation == DISPLAYCONFIG_ROTATION_ROTATE90 || rotation == DISPLAYCONFIG_ROTATION_ROTATE270
}

/// Width and height of the desktop, and of the signal the monitor gets. They
/// differ while the graphics card scales the picture.
type Sizes = ((u32, u32), (u32, u32));

fn desktop_and_signal(
    modes: &[DISPLAYCONFIG_MODE_INFO],
    path: &DISPLAYCONFIG_PATH_INFO,
) -> Option<Sizes> {
    // SAFETY: without QDC_VIRTUAL_MODE_AWARE, Windows uses modeInfoIdx.
    let source = modes.get(unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize)?;
    // SAFETY: as above.
    let target = modes.get(unsafe { path.targetInfo.Anonymous.modeInfoIdx } as usize)?;
    if source.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE
        || target.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_TARGET
    {
        return None;
    }
    // SAFETY: infoType was verified for both union reads.
    let (desktop, signal) = unsafe { (source.Anonymous.sourceMode, target.Anonymous.targetMode) };
    let signal = signal.targetVideoSignalInfo.activeSize;
    let signal = if is_rotated_90_or_270(path.targetInfo.rotation) {
        (signal.cy, signal.cx)
    } else {
        (signal.cx, signal.cy)
    };
    Some(((desktop.width, desktop.height), signal))
}

/// Asks for `scaling` on the primary display, on top of the GDI request.
///
/// Modern AMD and Intel WDDM drivers honor `DISPLAYCONFIG_SCALING_STRETCHED`
/// via `SetDisplayConfig` even when they ignore or reject legacy GDI
/// `DMDFO_STRETCH`. Omits `SDC_SAVE_TO_DATABASE` for temporary switches so the
/// saved Windows boot default stays untouched.
pub(super) fn apply_ccd_scaling(scaling: DISPLAYCONFIG_SCALING, save_default: bool) -> Result<()> {
    let primary_name = primary_display_name()?;
    let mut config = query_active_display_config().context("read the display scaling")?;
    let mut changed = false;
    for path in &mut config.paths {
        if path.targetInfo.scaling == scaling || !path_matches_gdi_name(path, &primary_name) {
            continue;
        }
        // Under Display Scaling, source and target resolutions are equal and
        // CCD scaling must remain IDENTITY; only request STRETCHED when the GPU
        // is actually scaling source != target.
        if scaling == DISPLAYCONFIG_SCALING_STRETCHED
            && desktop_and_signal(&config.modes, path)
                .is_some_and(|(desktop, signal)| desktop == signal)
        {
            continue;
        }
        path.targetInfo.scaling = scaling;
        changed = true;
    }
    if !changed {
        return Ok(());
    }
    let mut flags = SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES;
    if save_default {
        flags |= SDC_SAVE_TO_DATABASE;
    }
    // SAFETY: paths and modes came from QueryDisplayConfig and remain valid for this call.
    let status = unsafe { SetDisplayConfig(Some(&config.paths), Some(&config.modes), flags) };
    WIN32_ERROR(status as u32)
        .ok()
        .with_context(|| format!("the driver refused display scaling {}", scaling.0))
}

/// Whether the graphics card leaves black bars around the desktop now. `false`
/// if Windows can't tell, and if the monitor itself does the scaling.
pub fn has_bars() -> bool {
    let (Ok(primary_name), Ok(config)) = (primary_display_name(), query_active_display_config())
    else {
        return false;
    };
    // GDI knows about a full-screen request that CCD doesn't show.
    let fills = current_devmode()
        .is_ok_and(|devmode| devmode_fixed_output(&devmode) == Some(STRETCH_SCALING));
    // Several monitors can show the same desktop.
    !fills
        && config.paths.iter().any(|path| {
            path_matches_gdi_name(path, &primary_name)
                && desktop_and_signal(&config.modes, path)
                    .is_some_and(|sizes| leaves_bars(path.targetInfo.scaling, sizes))
        })
}

fn leaves_bars(scaling: DISPLAYCONFIG_SCALING, (desktop, signal): Sizes) -> bool {
    match scaling {
        DISPLAYCONFIG_SCALING_CENTERED => desktop != signal,
        // The picture keeps its shape, which only shows on a monitor with another.
        DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX => {
            let wide = u128::from(desktop.0) * u128::from(signal.1);
            let tall = u128::from(desktop.1) * u128::from(signal.0);
            // 1366 × 768 is a hair off 16:9, and nobody sees that.
            wide.abs_diff(tall) * 100 > wide.max(tall)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Devices::Display::DISPLAYCONFIG_SCALING_IDENTITY;

    #[test]
    fn bars_need_a_scaling_that_keeps_the_shape_and_another_shape() {
        const PANEL: (u32, u32) = (2560, 1440);
        let aspect = DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX;
        assert!(leaves_bars(aspect, ((1440, 1080), PANEL)));
        assert!(!leaves_bars(aspect, ((1920, 1080), PANEL)));
        assert!(!leaves_bars(aspect, ((1366, 768), PANEL)));
        let endless = (u32::MAX, 1);
        assert!(leaves_bars(aspect, (endless, (1, u32::MAX))));
        let centered = DISPLAYCONFIG_SCALING_CENTERED;
        assert!(leaves_bars(centered, ((1920, 1080), PANEL)));
        assert!(!leaves_bars(centered, (PANEL, PANEL)));
        for fills in [
            DISPLAYCONFIG_SCALING_STRETCHED,
            DISPLAYCONFIG_SCALING_IDENTITY,
        ] {
            assert!(!leaves_bars(fills, ((1440, 1080), PANEL)));
        }
    }
}

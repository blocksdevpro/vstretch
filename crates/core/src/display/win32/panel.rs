//! Works out the monitor's own size and rate, even while it shows a stretch.

use anyhow::Result;
use windows::{
    Win32::{Devices::Display::DISPLAYCONFIG_MODE_INFO_TYPE_TARGET, Foundation::ERROR_NOT_FOUND},
    core::Error as WinError,
};

use super::{
    adapter::primary_display_name,
    ccd::{
        is_rotated_90_or_270, path_matches_gdi_name, query_active_display_config,
        query_target_preferred_mode,
    },
    modes::{available_modes, current_mode, saved_mode},
};
use crate::display::{FALLBACK_REFRESH_HZ, Mode};

fn round_rational_hz(num: u32, den: u32) -> Option<u32> {
    if num == 0 || den == 0 {
        return None;
    }
    let num = u64::from(num);
    let den = u64::from(den);
    let rounded = (num + den / 2) / den;
    u32::try_from(rounded).ok().filter(|&hz| hz > 0)
}

fn floor_rational_hz(num: u32, den: u32) -> Option<u32> {
    num.checked_div(den).filter(|&hz| hz > 0)
}

fn match_hz_in_modes(
    width: u32,
    height: u32,
    num: u32,
    den: u32,
    available: &[Mode],
) -> Option<u32> {
    let rounded = round_rational_hz(num, den)?;
    let floored = floor_rational_hz(num, den).unwrap_or(rounded);
    let candidates: Vec<u32> = available
        .iter()
        .filter(|m| m.width == width && m.height == height)
        .map(|m| m.refresh)
        .collect();
    if candidates.contains(&rounded) {
        return Some(rounded);
    }
    if candidates.contains(&floored) {
        return Some(floored);
    }
    candidates
        .into_iter()
        .filter(|&hz| hz.abs_diff(rounded) <= 1 || hz.abs_diff(floored) <= 1)
        .max()
}

/// The signal on the cable, as CCD reports it. Rates are numerator and
/// denominator; sizes are the panel's own, before any rotation.
struct Signal {
    size: (u32, u32),
    vsync: (u32, u32),
    /// Size and rate the monitor itself asks for, from its EDID.
    preferred: Option<((u32, u32), (u32, u32))>,
    rotated_90_or_270: bool,
}

/// Resolves the true desktop-oriented native panel mode from CCD active and
/// preferred signals plus GDI mode observations.
///
/// Handles:
/// - AMD/Intel Display Scaling (active wire size shrinks while stretched, while
///   EDID preferred mode keeps the true native panel size)
/// - Fractional CCD `vSyncFreq` (e.g. `143998/1000` -> `144` or `164998/1000` -> `164`)
/// - Portrait-mounted panels rotated 90°/270° (AMD handhelds, Intel tablets)
/// - 4K TVs whose EDID preferred mode is smaller than the active native signal
fn resolve_panel_mode(
    signal: &Signal,
    current: Option<Mode>,
    saved: Option<Mode>,
    available: &[Mode],
) -> Mode {
    let orient = |(w, h): (u32, u32)| {
        if signal.rotated_90_or_270 {
            (h, w)
        } else {
            (w, h)
        }
    };
    let (vsync_num, vsync_den) = signal.vsync;
    let (active_w, active_h) = orient(signal.size);
    let pref = signal
        .preferred
        .map(|(size, _)| orient(size))
        .filter(|&(w, h)| w > 0 && h > 0);

    // Under AMD/Intel Display Scaling while stretched, the wire signal shrinks
    // below the panel's physical EDID preferred size. Only use preferred when
    // it is at least as large as the active signal so 4K TVs with 1080p EDID
    // DTD #1 keep their active 4K size.
    let display_scaled = pref.is_some_and(|(pw, ph)| {
        pw >= active_w && ph >= active_h && (pw > active_w || ph > active_h)
    });
    let (width, height) = pref
        .filter(|_| display_scaled)
        .unwrap_or((active_w, active_h));

    let active_rounded = round_rational_hz(vsync_num, vsync_den);
    let active_floored = floor_rational_hz(vsync_num, vsync_den);
    let matches_active_hz = |hz: u32| {
        active_rounded.is_some_and(|r| hz.abs_diff(r) <= 1)
            || active_floored.is_some_and(|f| hz.abs_diff(f) <= 1)
    };

    let refresh = if !display_scaled {
        // Active signal matches the panel's native dimensions (normal desktop
        // or GPU-scaled stretch). Prefer the exact integer Hz that Windows GDI
        // reports for this display so mode comparisons and switches align.
        //
        // While the GPU scales another size, the signal runs at the rate of that
        // size, which can be lower. The saved desktop still has native's rate.
        let scaled = current.is_some_and(|cur| (cur.width, cur.height) != (width, height));
        if let Some(cur) = current
            && cur.width == width
            && cur.height == height
            && matches_active_hz(cur.refresh)
        {
            cur.refresh
        } else if let Some(sav) = saved
            && sav.width == width
            && sav.height == height
            && (scaled || matches_active_hz(sav.refresh))
            && (available.is_empty() || available.contains(&sav))
        {
            sav.refresh
        } else if let Some(hz) = match_hz_in_modes(width, height, vsync_num, vsync_den, available) {
            hz
        } else {
            active_rounded
                .or(active_floored)
                .unwrap_or(FALLBACK_REFRESH_HZ)
        }
    } else {
        // Display Scaling is active on a lower-than-native stretch resolution.
        // Recover the user's native refresh from the untouched saved Windows
        // desktop mode, then from enumerated modes at native dimensions.
        if let Some(sav) = saved
            && sav.width == width
            && sav.height == height
            && (available.is_empty() || available.contains(&sav))
        {
            sav.refresh
        } else if let Some(hz) = match_hz_in_modes(width, height, vsync_num, vsync_den, available) {
            hz
        } else if let Some(max_hz) = available
            .iter()
            .filter(|m| m.width == width && m.height == height)
            .map(|m| m.refresh)
            .max()
        {
            max_hz
        } else if let Some((_, (pn, pd))) = signal.preferred {
            round_rational_hz(pn, pd)
                .or_else(|| floor_rational_hz(pn, pd))
                .unwrap_or(FALLBACK_REFRESH_HZ)
        } else {
            active_rounded
                .or(active_floored)
                .unwrap_or(FALLBACK_REFRESH_HZ)
        }
    };

    Mode {
        width,
        height,
        refresh,
    }
}

/// Reads the primary panel's native resolution rather than the scaled desktop size.
///
/// Works under both GPU Scaling (NVIDIA/AMD/Intel) and Display Scaling (AMD default),
/// handles fractional `vSyncFreq`, rotated panels, and hybrid multi-GPU topologies.
pub fn panel_mode() -> Result<Mode> {
    panel_mode_among(&available_modes())
}

pub(super) fn panel_mode_among(available: &[Mode]) -> Result<Mode> {
    let primary_name = primary_display_name()?;
    let config = query_active_display_config()?;
    let current = current_mode().ok();
    let saved = saved_mode().ok();

    for path in &config.paths {
        if !path_matches_gdi_name(path, &primary_name) {
            continue;
        }
        // SAFETY: without QDC_VIRTUAL_MODE_AWARE, Windows uses modeInfoIdx.
        let target_mode_idx = unsafe { path.targetInfo.Anonymous.modeInfoIdx } as usize;
        let Some(mode) = config.modes.get(target_mode_idx) else {
            continue;
        };
        if mode.infoType != DISPLAYCONFIG_MODE_INFO_TYPE_TARGET {
            continue;
        }

        // SAFETY: infoType was checked before reading the target-mode union.
        let target_mode = unsafe { mode.Anonymous.targetMode };
        let video = target_mode.targetVideoSignalInfo;
        // A monitor that is just waking up can have no signal yet.
        if video.activeSize.cx == 0 || video.activeSize.cy == 0 {
            continue;
        }
        let signal = Signal {
            size: (video.activeSize.cx, video.activeSize.cy),
            vsync: (video.vSyncFreq.Numerator, video.vSyncFreq.Denominator),
            preferred: query_target_preferred_mode(path),
            rotated_90_or_270: is_rotated_90_or_270(path.targetInfo.rotation),
        };
        return Ok(resolve_panel_mode(&signal, current, saved, available));
    }

    Err(WinError::from(ERROR_NOT_FOUND).into())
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

    fn signal(
        size: (u32, u32),
        vsync: (u32, u32),
        preferred: (u32, u32),
        preferred_vsync: (u32, u32),
    ) -> Signal {
        Signal {
            size,
            vsync,
            preferred: Some((preferred, preferred_vsync)),
            rotated_90_or_270: false,
        }
    }

    fn rotated(
        size: (u32, u32),
        vsync: (u32, u32),
        preferred: (u32, u32),
        preferred_vsync: (u32, u32),
    ) -> Signal {
        Signal {
            rotated_90_or_270: true,
            ..signal(size, vsync, preferred, preferred_vsync)
        }
    }

    #[test]
    fn resolve_panel_mode_handles_amd_display_scaling_while_stretched() {
        // AMD desktop with Display Scaling (GPU Scaling OFF): while stretched to
        // 1440x1080, CCD active wire size shrinks to 1440x1080, while EDID
        // preferred stays 1920x1080 and Windows' saved desktop mode is 1920x1080@144.
        let available = [
            mode(1920, 1080, 144),
            mode(1920, 1080, 120),
            mode(1920, 1080, 60),
            mode(1440, 1080, 144),
            mode(1440, 1080, 60),
        ];
        let panel = resolve_panel_mode(
            &signal((1440, 1080), (143998, 1000), (1920, 1080), (60000, 1000)),
            Some(mode(1440, 1080, 144)),
            Some(mode(1920, 1080, 144)),
            &available,
        );
        assert_eq!(panel, mode(1920, 1080, 144));
    }

    #[test]
    fn resolve_panel_mode_handles_fractional_vsync_without_truncating_to_unsupported_hz() {
        // CCD reports 143998/1000 (143.998Hz), which integer division truncated to 143.
        // AMD/Intel drivers list 144Hz in EnumDisplaySettingsW, not 143Hz.
        let available = [mode(2560, 1440, 144), mode(2560, 1440, 60)];
        let panel = resolve_panel_mode(
            &signal((2560, 1440), (143998, 1000), (2560, 1440), (60000, 1000)),
            Some(mode(1440, 1080, 144)),
            Some(mode(2560, 1440, 144)),
            &available,
        );
        assert_eq!(panel, mode(2560, 1440, 144));

        // When Windows itself reports 164Hz for a 164.998Hz monitor, keep 164Hz.
        let available_164 = [mode(1920, 1080, 164), mode(1920, 1080, 60)];
        let panel_164 = resolve_panel_mode(
            &signal((1920, 1080), (164998, 1000), (1920, 1080), (60000, 1000)),
            Some(mode(1920, 1080, 164)),
            Some(mode(1920, 1080, 164)),
            &available_164,
        );
        assert_eq!(panel_164, mode(1920, 1080, 164));
    }

    #[test]
    fn resolve_panel_mode_handles_rotated_handheld_panels_and_4k_tvs() {
        // AMD handheld (e.g. ROG Ally / Legion Go): portrait panel rotated 270 deg.
        let handheld_modes = [mode(1920, 1080, 120), mode(1920, 1080, 60)];
        let handheld = resolve_panel_mode(
            &rotated((1080, 1920), (120000, 1000), (1080, 1920), (120000, 1000)),
            Some(mode(1920, 1080, 120)),
            Some(mode(1920, 1080, 120)),
            &handheld_modes,
        );
        assert_eq!(handheld, mode(1920, 1080, 120));

        // 4K TV whose EDID preferred DTD #1 is 1080p must keep active 4K.
        let tv_modes = [mode(3840, 2160, 120), mode(1920, 1080, 60)];
        let tv = resolve_panel_mode(
            &signal((3840, 2160), (119880, 1000), (1920, 1080), (60000, 1000)),
            Some(mode(3840, 2160, 120)),
            Some(mode(3840, 2160, 120)),
            &tv_modes,
        );
        assert_eq!(tv, mode(3840, 2160, 120));
    }

    #[test]
    fn resolve_panel_mode_reads_59_94_hz_as_the_60_hz_the_driver_lists() {
        // Truncating to 59Hz made drivers refuse 1440x1080 with DISP_CHANGE -2.
        let avail_60 = [mode(1920, 1080, 60), mode(1440, 1080, 60)];
        assert_eq!(
            resolve_panel_mode(
                &signal((1920, 1080), (59940, 1000), (1920, 1080), (59940, 1000)),
                Some(mode(1920, 1080, 60)),
                Some(mode(1920, 1080, 60)),
                &avail_60,
            ),
            mode(1920, 1080, 60)
        );
        assert_eq!(
            resolve_panel_mode(
                &signal((1920, 1080), (60000, 1001), (1920, 1080), (60000, 1001)),
                None,
                None,
                &avail_60,
            ),
            mode(1920, 1080, 60)
        );
    }

    #[test]
    fn a_stretch_with_a_lower_rate_does_not_lower_the_native_rate() {
        // A 165 Hz panel shows 1280x960, which the driver only offers at 120 Hz.
        let available = [
            mode(1920, 1080, 165),
            mode(1920, 1080, 120),
            mode(1280, 960, 120),
        ];
        let slower = signal((1920, 1080), (120000, 1000), (1920, 1080), (60000, 1000));
        let stretched = Some(mode(1280, 960, 120));
        let saved = Some(mode(1920, 1080, 165));
        assert_eq!(
            resolve_panel_mode(&slower, stretched, saved, &available),
            mode(1920, 1080, 165)
        );
        // Without a saved desktop the signal is all there is.
        assert_eq!(
            resolve_panel_mode(&slower, stretched, None, &available),
            mode(1920, 1080, 120)
        );
        // Native on screen counts, even at a rate that isn't saved.
        let native = Some(mode(1920, 1080, 120));
        assert_eq!(
            resolve_panel_mode(&slower, native, saved, &available),
            mode(1920, 1080, 120)
        );
    }
}

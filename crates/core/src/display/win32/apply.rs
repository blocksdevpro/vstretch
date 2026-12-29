//! Changes the mode of the primary display, with what each driver needs to
//! accept it.

use std::sync::Arc;

use anyhow::{Result, bail};
use windows::Win32::{
    Devices::Display::{DISPLAYCONFIG_SCALING, DISPLAYCONFIG_SCALING_STRETCHED},
    Graphics::Gdi::{
        CDS_TYPE, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW, DEVMODE_DISPLAY_FIXED_OUTPUT,
        DEVMODE_DISPLAY_ORIENTATION, DEVMODEW, DISP_CHANGE, DISP_CHANGE_BADDUALVIEW,
        DISP_CHANGE_BADFLAGS, DISP_CHANGE_BADMODE, DISP_CHANGE_BADPARAM, DISP_CHANGE_FAILED,
        DISP_CHANGE_NOTUPDATED, DISP_CHANGE_RESTART, DISP_CHANGE_SUCCESSFUL, DM_BITSPERPEL,
        DM_DISPLAYFIXEDOUTPUT, DM_DISPLAYFREQUENCY, DM_DISPLAYORIENTATION, DM_INTERLACED,
        DM_PELSHEIGHT, DM_PELSWIDTH, DMDFO_DEFAULT,
    },
};

use super::{
    STRETCH_SCALING,
    adapter::{GpuVendor, primary_adapter},
    ccd::apply_ccd_scaling,
    modes::{
        Listed, current_devmode, devmode_fixed_output, devmode_orientation, empty_devmode,
        list_modes, listed_modes,
    },
};
use crate::{config::presets::POPULAR_STRETCH, display::Mode, last_error};

fn resolution_devmode(mode: Mode, scaling: Option<DEVMODE_DISPLAY_FIXED_OUTPUT>) -> DEVMODEW {
    let mut devmode = DEVMODEW {
        dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY,
        dmPelsWidth: mode.width,
        dmPelsHeight: mode.height,
        dmDisplayFrequency: mode.refresh,
        ..empty_devmode()
    };
    if let Some(scaling) = scaling {
        devmode.dmFields |= DM_DISPLAYFIXEDOUTPUT;
        devmode.Anonymous1.Anonymous2.dmDisplayFixedOutput = scaling;
    }
    devmode
}

/// Selects the best driver-enumerated `DEVMODEW` for `mode` and optional GDI scaling.
///
/// Intel drivers enumerate separate entries per `dmDisplayFixedOutput` (`DEFAULT`,
/// `STRETCH`, `CENTER`) and rotated panels require preserving `dmDisplayOrientation`.
pub(super) fn select_enumerated_devmode(
    devmodes: &[DEVMODEW],
    mode: Mode,
    scaling: Option<u32>,
    preferred_bpp: u32,
    preferred_orientation: Option<u32>,
) -> Option<DEVMODEW> {
    devmodes
        .iter()
        .filter(|dm| {
            dm.dmPelsWidth == mode.width
                && dm.dmPelsHeight == mode.height
                && dm.dmDisplayFrequency.abs_diff(mode.refresh) <= 1
        })
        .max_by_key(|dm| {
            let mut score = 0i32;
            if dm.dmDisplayFrequency == mode.refresh {
                score += 1000;
            } else {
                score += 500;
            }
            if preferred_bpp > 0 && dm.dmBitsPerPel == preferred_bpp {
                score += 200;
            } else if dm.dmBitsPerPel == 32 {
                score += 100;
            }
            // SAFETY: dmDisplayFlags is the standard display flags union member.
            if unsafe { dm.Anonymous2.dmDisplayFlags } & DM_INTERLACED.0 == 0 {
                score += 50;
            }
            if preferred_orientation.is_some() && devmode_orientation(dm) == preferred_orientation {
                score += 40;
            }
            if let Some(req_scaling) = scaling {
                if devmode_fixed_output(dm) == Some(req_scaling) {
                    score += 30;
                }
            } else if devmode_fixed_output(dm).is_none_or(|v| v == DMDFO_DEFAULT.0) {
                score += 10;
            }
            score
        })
        .copied()
}

pub(super) fn prepare_devmode_for_apply(
    base: Option<DEVMODEW>,
    mode: Mode,
    scaling: Option<DEVMODE_DISPLAY_FIXED_OUTPUT>,
    current_orientation: Option<u32>,
) -> DEVMODEW {
    // Always start from a clean DEVMODEW with dmDriverExtra = 0 so no stale
    // position or driver-extra metadata from EnumDisplaySettingsW leaks in.
    let mut devmode = empty_devmode();
    devmode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
    match base {
        Some(enumerated) => {
            devmode.dmPelsWidth = enumerated.dmPelsWidth;
            devmode.dmPelsHeight = enumerated.dmPelsHeight;
            devmode.dmDisplayFrequency = enumerated.dmDisplayFrequency;
            if enumerated.dmBitsPerPel > 0 {
                devmode.dmFields |= DM_BITSPERPEL;
                devmode.dmBitsPerPel = enumerated.dmBitsPerPel;
            }
            if let Some(orientation) = devmode_orientation(&enumerated).or(current_orientation)
                && orientation != 0
            {
                devmode.dmFields |= DM_DISPLAYORIENTATION;
                devmode.Anonymous1.Anonymous2.dmDisplayOrientation =
                    DEVMODE_DISPLAY_ORIENTATION(orientation);
            }
        }
        None => {
            devmode.dmPelsWidth = mode.width;
            devmode.dmPelsHeight = mode.height;
            devmode.dmDisplayFrequency = mode.refresh;
            if let Some(orientation) = current_orientation
                && orientation != 0
            {
                devmode.dmFields |= DM_DISPLAYORIENTATION;
                devmode.Anonymous1.Anonymous2.dmDisplayOrientation =
                    DEVMODE_DISPLAY_ORIENTATION(orientation);
            }
        }
    }
    if let Some(scaling) = scaling {
        devmode.dmFields |= DM_DISPLAYFIXEDOUTPUT;
        devmode.Anonymous1.Anonymous2.dmDisplayFixedOutput = scaling;
    }
    devmode
}

fn size_only_devmode(
    mode: Mode,
    scaling: Option<DEVMODE_DISPLAY_FIXED_OUTPUT>,
    current_orientation: Option<u32>,
) -> DEVMODEW {
    let mut devmode = empty_devmode();
    devmode.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
    devmode.dmPelsWidth = mode.width;
    devmode.dmPelsHeight = mode.height;
    if let Some(orientation) = current_orientation
        && orientation != 0
    {
        devmode.dmFields |= DM_DISPLAYORIENTATION;
        devmode.Anonymous1.Anonymous2.dmDisplayOrientation =
            DEVMODE_DISPLAY_ORIENTATION(orientation);
    }
    if let Some(scaling) = scaling {
        devmode.dmFields |= DM_DISPLAYFIXEDOUTPUT;
        devmode.Anonymous1.Anonymous2.dmDisplayFixedOutput = scaling;
    }
    devmode
}

fn is_scaling_rejection(result: DISP_CHANGE) -> bool {
    matches!(
        result,
        DISP_CHANGE_BADMODE | DISP_CHANGE_FAILED | DISP_CHANGE_BADPARAM
    )
}

fn check_display_change(result: DISP_CHANGE, mode: Mode) -> Result<()> {
    let reason = match result {
        DISP_CHANGE_SUCCESSFUL => return Ok(()),
        DISP_CHANGE_BADMODE => "resolution or refresh rate is not supported",
        DISP_CHANGE_FAILED => "display driver rejected the mode",
        DISP_CHANGE_RESTART => "restart required to apply the mode",
        DISP_CHANGE_NOTUPDATED => "Windows could not save the display settings",
        DISP_CHANGE_BADFLAGS => "invalid display change flags",
        DISP_CHANGE_BADPARAM => "invalid display change parameters",
        DISP_CHANGE_BADDUALVIEW => "mode is incompatible with DualView",
        _ => "unknown display change error",
    };
    bail!("{}: {reason} (DISP_CHANGE {})", mode.label(), result.0)
}

fn supported_stretch_preset_names(devmodes: &[DEVMODEW]) -> Vec<String> {
    POPULAR_STRETCH
        .iter()
        .filter(|p| {
            devmodes
                .iter()
                .any(|dm| dm.dmPelsWidth == p.width && dm.dmPelsHeight == p.height)
        })
        .map(|p| format!("{}x{}", p.width, p.height))
        .collect()
}

fn format_display_change_error(
    result: DISP_CHANGE,
    mode: Mode,
    vendor: Option<GpuVendor>,
    size_supported: bool,
    supported_presets: &[String],
) -> Result<()> {
    let Err(base) = check_display_change(result, mode) else {
        return Ok(());
    };
    if matches!(result, DISP_CHANGE_BADMODE | DISP_CHANGE_FAILED) && !size_supported {
        let mut details = format!(
            "{base}\n\n{}x{} is not listed by your display driver.",
            mode.width, mode.height
        );
        if !supported_presets.is_empty() {
            details.push_str("\nSupported stretch presets on this display: ");
            details.push_str(&supported_presets.join(", "));
            details.push('.');
        }
        if let Some(vendor) = vendor {
            details.push('\n');
            details.push_str(vendor.unsupported_mode_hint());
            details.push('.');
        }
        bail!("{details}");
    }
    Err(base)
}

/// What is known about the primary display before it changes.
struct Display<'a> {
    normal: &'a [DEVMODEW],
    raw: &'a [DEVMODEW],
    bpp: u32,
    orientation: Option<u32>,
    vendor: Option<GpuVendor>,
}

#[derive(Clone, Copy)]
struct Request {
    mode: Mode,
    /// GDI scaling, or `None` to leave it to the driver.
    scaling: Option<u32>,
    /// CCD scaling to bring back, for a mode that was on screen before.
    ccd_scaling: Option<u32>,
}

fn apply_mode_with(
    display: &Display,
    request: Request,
    mut change_display: impl FnMut(&DEVMODEW) -> DISP_CHANGE,
    mut set_ccd_scaling: impl FnMut(DISPLAYCONFIG_SCALING),
) -> Result<()> {
    let Request {
        mode,
        scaling,
        ccd_scaling,
    } = request;
    let current_orientation = display.orientation;
    let select = |devmodes| {
        select_enumerated_devmode(devmodes, mode, scaling, display.bpp, current_orientation)
    };
    let base = select(display.normal).or_else(|| select(display.raw));
    let gdi_scaling = scaling.map(DEVMODE_DISPLAY_FIXED_OUTPUT);

    let devmode = prepare_devmode_for_apply(base, mode, gdi_scaling, current_orientation);
    let mut result = change_display(&devmode);

    if is_scaling_rejection(result) && gdi_scaling.is_some() {
        // Many AMD and some Intel drivers reject DM_DISPLAYFIXEDOUTPUT in GDI
        // ChangeDisplaySettingsExW (especially with Display Scaling or on native
        // modes). Retry without DM_DISPLAYFIXEDOUTPUT and let CCD handle scaling.
        let without_scaling = prepare_devmode_for_apply(base, mode, None, current_orientation);
        result = change_display(&without_scaling);
    }

    if is_scaling_rejection(result) && base.is_some() {
        // Try a minimal DEVMODEW in case a driver rejects extra fields copied
        // from EnumDisplaySettingsW.
        let minimal = resolution_devmode(mode, None);
        result = change_display(&minimal);
    }

    if result == DISP_CHANGE_BADMODE {
        // If the requested refresh rate (e.g. 59 Hz on a 60 Hz display) is not
        // accepted for this resolution, let Windows/the driver pick a valid
        // refresh rate for width×height before failing.
        if gdi_scaling.is_some() {
            let size_with_scaling = size_only_devmode(mode, gdi_scaling, current_orientation);
            result = change_display(&size_with_scaling);
        }
        if is_scaling_rejection(result) {
            let size_plain = size_only_devmode(mode, None, current_orientation);
            result = change_display(&size_plain);
        }
    }

    if result != DISP_CHANGE_SUCCESSFUL {
        let size_supported = display
            .normal
            .iter()
            .chain(display.raw)
            .any(|dm| dm.dmPelsWidth == mode.width && dm.dmPelsHeight == mode.height);
        let supported_presets = supported_stretch_preset_names(display.normal);
        return format_display_change_error(
            result,
            mode,
            display.vendor,
            size_supported,
            &supported_presets,
        );
    }

    if scaling == Some(STRETCH_SCALING) {
        set_ccd_scaling(DISPLAYCONFIG_SCALING_STRETCHED);
    } else if let Some(target_ccd) = ccd_scaling
        && target_ccd > 0
    {
        set_ccd_scaling(DISPLAYCONFIG_SCALING(target_ccd as i32));
    }

    Ok(())
}

/// Applies a mode to the primary display. Callers go through `recovery` so the
/// change is journaled first.
///
/// Uses an enumerated driver `DEVMODEW` when available (falling back to raw
/// adapter modes via `EDS_RAWMODE` if standard EDID enumeration hides the size),
/// retries without GDI `DM_DISPLAYFIXEDOUTPUT` when AMD/Intel drivers reject it,
/// lets the driver select a supported refresh rate if the requested Hz is
/// rejected, and reinforces or restores scaling through CCD `SetDisplayConfig`
/// without persisting temporary changes.
pub fn apply_mode(
    mode: Mode,
    scaling: Option<u32>,
    ccd_scaling: Option<u32>,
    save_default: bool,
) -> Result<()> {
    let request = Request {
        mode,
        scaling,
        ccd_scaling,
    };
    with_modes(mode, listed_modes(), list_modes, |listed| {
        apply_listed(listed, request, save_default)
    })
}

/// Runs `apply` with the modes that are known. They can be out of date: a driver
/// may learn a size at any time. So it looks once more when they don't have this
/// one, or when they didn't work.
fn with_modes(
    mode: Mode,
    known: Arc<Listed>,
    list_again: impl FnOnce() -> Arc<Listed>,
    mut apply: impl FnMut(&Listed) -> Result<()>,
) -> Result<()> {
    let has_mode = [&known.normal, &known.raw]
        .into_iter()
        .any(|devmodes| select_enumerated_devmode(devmodes, mode, None, 0, None).is_some());
    if has_mode && apply(&known).is_ok() {
        return Ok(());
    }
    apply(&list_again())
}

fn apply_listed(listed: &Listed, request: Request, save_default: bool) -> Result<()> {
    let mode = request.mode;
    let has_standard_size = listed
        .normal
        .iter()
        .any(|dm| dm.dmPelsWidth == mode.width && dm.dmPelsHeight == mode.height);
    let current = current_devmode().ok();
    let display = Display {
        normal: &listed.normal,
        raw: if has_standard_size { &[] } else { &listed.raw },
        bpp: current.as_ref().map_or(0, |dm| dm.dmBitsPerPel),
        orientation: current.as_ref().and_then(devmode_orientation),
        vendor: primary_adapter().map(|adapter| adapter.vendor),
    };
    let flags = if save_default {
        CDS_UPDATEREGISTRY
    } else {
        CDS_TYPE(0)
    };

    apply_mode_with(
        &display,
        request,
        |devmode| {
            // SAFETY: dmSize and dmFields describe the initialized settings, and
            // Windows borrows the structure only for this call.
            unsafe { ChangeDisplaySettingsExW(None, Some(devmode), None, flags, None) }
        },
        |scaling| {
            // The size did change, so the switch itself worked. Whether bars are
            // left is asked afterwards, with `has_bars`.
            if let Err(error) = apply_ccd_scaling(scaling, save_default) {
                last_error::record(&format!("{error:#}"));
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{available_modes, current_mode, panel_mode};
    use windows::Win32::{
        Devices::Display::DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX,
        Graphics::Gdi::{CDS_TEST, DMDFO_STRETCH},
    };

    fn mode(width: u32, height: u32, refresh: u32) -> Mode {
        Mode {
            width,
            height,
            refresh,
        }
    }

    /// A 32-bit desktop that isn't turned.
    fn display<'a>(normal: &'a [DEVMODEW], raw: &'a [DEVMODEW], vendor: GpuVendor) -> Display<'a> {
        Display {
            normal,
            raw,
            bpp: 32,
            orientation: None,
            vendor: Some(vendor),
        }
    }

    fn stretch(mode: Mode) -> Request {
        Request {
            mode,
            scaling: Some(STRETCH_SCALING),
            ccd_scaling: None,
        }
    }

    #[test]
    #[ignore = "requires a local display supporting 1280x960; does not change display settings"]
    fn primary_stretch_mode_passes_driver_validation() -> Result<()> {
        let current = current_mode()?;
        let panel = panel_mode()?;
        let stretch = mode(1280, 960, panel.refresh);
        println!(
            "Current: {}; primary panel: {}",
            current.label(),
            panel.label()
        );
        assert!(available_modes().contains(&stretch));
        let devmode = resolution_devmode(stretch, Some(DMDFO_STRETCH));
        // SAFETY: `devmode` outlives the call, which only asks the driver.
        let result =
            unsafe { ChangeDisplaySettingsExW(None, Some(&devmode), None, CDS_TEST, None) };
        check_display_change(result, stretch)?;
        assert_eq!(current_mode()?, current);
        println!("Driver accepts {}", stretch.label());
        Ok(())
    }

    #[test]
    fn select_enumerated_devmode_prefers_intel_stretch_entry_bpp_and_progressive() {
        let make = |w, h, hz, bpp, interlaced, fixed_output: Option<u32>| {
            let mut dm = empty_devmode();
            dm.dmPelsWidth = w;
            dm.dmPelsHeight = h;
            dm.dmDisplayFrequency = hz;
            dm.dmBitsPerPel = bpp;
            dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;
            if interlaced {
                dm.Anonymous2.dmDisplayFlags = DM_INTERLACED.0;
            }
            if let Some(fo) = fixed_output {
                dm.dmFields |= DM_DISPLAYFIXEDOUTPUT;
                dm.Anonymous1.Anonymous2.dmDisplayFixedOutput = DEVMODE_DISPLAY_FIXED_OUTPUT(fo);
            }
            dm
        };

        // Intel driver enumerates DEFAULT, CENTER, STRETCH plus 16bpp/interlaced.
        let devmodes = [
            make(1280, 960, 120, 16, false, Some(1)),
            make(1280, 960, 120, 32, true, Some(1)),
            make(1280, 960, 120, 32, false, Some(0)),
            make(1280, 960, 120, 32, false, Some(2)),
            make(1280, 960, 120, 32, false, Some(1)),
        ];
        let picked = select_enumerated_devmode(
            &devmodes,
            mode(1280, 960, 120),
            Some(STRETCH_SCALING),
            32,
            None,
        )
        .unwrap();
        assert_eq!(picked.dmBitsPerPel, 32);
        // SAFETY: Every value of this union is a plain number.
        assert_eq!(
            unsafe { picked.Anonymous2.dmDisplayFlags } & DM_INTERLACED.0,
            0
        );
        assert_eq!(devmode_fixed_output(&picked), Some(STRETCH_SCALING));
    }

    #[test]
    fn modes_are_listed_again_once_when_the_known_ones_do_not_do() {
        let listed = |sizes: &[Mode]| {
            let devmodes = sizes.iter().map(|&mode| resolution_devmode(mode, None));
            Arc::new(Listed {
                display: None,
                normal: devmodes.collect(),
                raw: Vec::new(),
            })
        };
        let new = mode(1800, 1440, 180);
        let old = mode(1920, 1440, 180);
        // How often each list was used for a change that works with `works`.
        let run = |known: &[Mode], works: usize| {
            let mut used = Vec::new();
            let mut lists = 0;
            let result = with_modes(
                new,
                listed(known),
                || {
                    lists += 1;
                    listed(&[old, new])
                },
                |listed| {
                    used.push(listed.normal.len());
                    anyhow::ensure!(listed.normal.len() == works, "refused");
                    Ok(())
                },
            );
            (result.is_ok(), used, lists)
        };
        assert_eq!(run(&[new], 1), (true, vec![1], 0));
        assert_eq!(run(&[old], 2), (true, vec![2], 1), "added meanwhile");
        assert_eq!(run(&[new], 2), (true, vec![1, 2], 1), "out of date");
        assert_eq!(run(&[new], 9), (false, vec![1, 2], 1), "only once");
    }

    #[test]
    fn display_change_success_is_not_an_error() {
        assert!(check_display_change(DISP_CHANGE_SUCCESSFUL, mode(1280, 960, 180)).is_ok());
    }

    #[test]
    fn display_change_errors_use_return_code_and_requested_mode() {
        let requested = mode(1280, 960, 164);
        let cases = [
            (DISP_CHANGE_BADMODE, "not supported"),
            (DISP_CHANGE_FAILED, "driver rejected"),
            (DISP_CHANGE_RESTART, "restart required"),
            (DISP_CHANGE_NOTUPDATED, "could not save"),
            (DISP_CHANGE_BADFLAGS, "invalid display change flags"),
            (DISP_CHANGE_BADPARAM, "invalid display change parameters"),
            (DISP_CHANGE_BADDUALVIEW, "DualView"),
            (DISP_CHANGE(-99), "unknown display change error"),
        ];
        for (result, reason) in cases {
            let message = check_display_change(result, requested)
                .unwrap_err()
                .to_string();
            assert!(message.contains(&requested.label()), "{message}");
            assert!(message.contains(reason), "{message}");
            assert!(
                message.contains(&format!("DISP_CHANGE {}", result.0)),
                "{message}"
            );
            assert!(!message.contains("completed successfully"), "{message}");
        }
    }

    #[test]
    fn unsupported_mode_errors_include_vendor_specific_hint() {
        let requested = mode(1440, 1080, 144);
        let presets = vec!["1280x960".into(), "1024x768".into()];
        let amd_err = format_display_change_error(
            DISP_CHANGE_BADMODE,
            requested,
            Some(GpuVendor::Amd),
            false,
            &presets,
        )
        .unwrap_err()
        .to_string();
        assert!(amd_err.contains("Adrenalin"), "{amd_err}");
        assert!(amd_err.contains("Full Panel"), "{amd_err}");
        assert!(amd_err.contains("1280x960, 1024x768"), "{amd_err}");

        let intel_err = format_display_change_error(
            DISP_CHANGE_BADMODE,
            requested,
            Some(GpuVendor::Intel),
            false,
            &presets,
        )
        .unwrap_err()
        .to_string();
        assert!(intel_err.contains("Intel"), "{intel_err}");
        assert!(intel_err.contains("Stretched"), "{intel_err}");
        assert!(intel_err.contains("1280x960, 1024x768"), "{intel_err}");
    }

    #[test]
    fn simulated_amd_driver_rejects_dmdfo_stretch_then_succeeds_via_plain_and_ccd() -> Result<()> {
        let mut dm = empty_devmode();
        dm.dmPelsWidth = 1440;
        dm.dmPelsHeight = 1080;
        dm.dmDisplayFrequency = 144;
        dm.dmBitsPerPel = 32;
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;
        let devmodes = [dm];

        let mut gdi_attempts = Vec::new();
        let mut ccd_calls = Vec::new();
        apply_mode_with(
            &display(&devmodes, &[], GpuVendor::Amd),
            stretch(mode(1440, 1080, 144)),
            |req| {
                let has_fixed_output = req.dmFields.contains(DM_DISPLAYFIXEDOUTPUT);
                gdi_attempts.push((
                    req.dmPelsWidth,
                    req.dmPelsHeight,
                    req.dmDisplayFrequency,
                    has_fixed_output,
                ));
                // AMD Display Scaling rejects DM_DISPLAYFIXEDOUTPUT with BADMODE.
                if has_fixed_output {
                    DISP_CHANGE_BADMODE
                } else {
                    DISP_CHANGE_SUCCESSFUL
                }
            },
            |ccd| ccd_calls.push(ccd),
        )?;

        assert_eq!(
            gdi_attempts,
            vec![(1440, 1080, 144, true), (1440, 1080, 144, false)]
        );
        assert_eq!(ccd_calls, vec![DISPLAYCONFIG_SCALING_STRETCHED]);
        Ok(())
    }

    #[test]
    fn simulated_intel_driver_uses_stretch_devmode_and_restores_ccd_scaling() -> Result<()> {
        let make = |fo: u32| {
            let mut dm = empty_devmode();
            dm.dmPelsWidth = 1280;
            dm.dmPelsHeight = 960;
            dm.dmDisplayFrequency = 120;
            dm.dmBitsPerPel = 32;
            dm.dmFields = DM_PELSWIDTH
                | DM_PELSHEIGHT
                | DM_DISPLAYFREQUENCY
                | DM_BITSPERPEL
                | DM_DISPLAYFIXEDOUTPUT;
            dm.Anonymous1.Anonymous2.dmDisplayFixedOutput = DEVMODE_DISPLAY_FIXED_OUTPUT(fo);
            dm
        };
        let devmodes = [make(0), make(2), make(1)];

        let mut gdi_calls = 0;
        let mut ccd_calls = Vec::new();
        apply_mode_with(
            &display(&devmodes, &[], GpuVendor::Intel),
            stretch(mode(1280, 960, 120)),
            |req| {
                gdi_calls += 1;
                assert_eq!(req.dmDriverExtra, 0);
                assert_eq!(req.dmBitsPerPel, 32);
                assert_eq!(devmode_fixed_output(req), Some(STRETCH_SCALING));
                DISP_CHANGE_SUCCESSFUL
            },
            |ccd| ccd_calls.push(ccd),
        )?;
        assert_eq!(gdi_calls, 1);
        assert_eq!(ccd_calls, vec![DISPLAYCONFIG_SCALING_STRETCHED]);

        // Restoring desktop mode restores captured CCD scaling as well.
        ccd_calls.clear();
        apply_mode_with(
            &display(&devmodes, &[], GpuVendor::Intel),
            Request {
                mode: mode(1920, 1080, 144),
                scaling: None,
                ccd_scaling: Some(DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX.0 as u32),
            },
            |_| DISP_CHANGE_SUCCESSFUL,
            |ccd| ccd_calls.push(ccd),
        )?;
        assert_eq!(
            ccd_calls,
            vec![DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX]
        );
        Ok(())
    }

    #[test]
    fn simulated_amd_handheld_preserves_display_orientation_in_devmode() -> Result<()> {
        let mut dm = empty_devmode();
        dm.dmPelsWidth = 1280;
        dm.dmPelsHeight = 960;
        dm.dmDisplayFrequency = 120;
        dm.dmBitsPerPel = 32;
        dm.dmFields = DM_PELSWIDTH
            | DM_PELSHEIGHT
            | DM_DISPLAYFREQUENCY
            | DM_BITSPERPEL
            | DM_DISPLAYORIENTATION;
        // DMDO_270 == 3 (portrait panel mounted sideways in landscape handheld).
        dm.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(3);
        let devmodes = [dm];

        let mut seen_orientation = None;
        apply_mode_with(
            &Display {
                orientation: Some(3),
                ..display(&devmodes, &[], GpuVendor::Amd)
            },
            stretch(mode(1280, 960, 120)),
            |req| {
                seen_orientation = devmode_orientation(req);
                DISP_CHANGE_SUCCESSFUL
            },
            |_| {},
        )?;
        assert_eq!(seen_orientation, Some(3));
        Ok(())
    }

    #[test]
    fn simulated_59hz_badmode_falls_back_to_raw_mode_and_driver_chosen_refresh() -> Result<()> {
        // If a driver rejects explicit 59Hz with DISP_CHANGE_BADMODE but accepts
        // 1440x1080 when DM_DISPLAYFREQUENCY is omitted, apply_mode_with succeeds.
        let mut saw_size_only = false;
        apply_mode_with(
            &display(&[], &[], GpuVendor::Intel),
            stretch(mode(1440, 1080, 59)),
            |req| {
                if req.dmFields.contains(DM_DISPLAYFREQUENCY) {
                    DISP_CHANGE_BADMODE
                } else {
                    saw_size_only = true;
                    assert_eq!((req.dmPelsWidth, req.dmPelsHeight), (1440, 1080));
                    DISP_CHANGE_SUCCESSFUL
                }
            },
            |_| {},
        )?;
        assert!(saw_size_only);

        // If standard EnumDisplaySettingsW hides 1440x1080 but EDS_RAWMODE exposes
        // 1440x1080 @ 60Hz, apply_mode_with uses the raw mode entry.
        let mut raw_1440 = empty_devmode();
        raw_1440.dmPelsWidth = 1440;
        raw_1440.dmPelsHeight = 1080;
        raw_1440.dmDisplayFrequency = 60;
        raw_1440.dmBitsPerPel = 32;
        raw_1440.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;
        let mut applied_hz = 0;
        apply_mode_with(
            &display(&[], &[raw_1440], GpuVendor::Amd),
            stretch(mode(1440, 1080, 59)),
            |req| {
                applied_hz = req.dmDisplayFrequency;
                DISP_CHANGE_SUCCESSFUL
            },
            |_| {},
        )?;
        assert_eq!(applied_hz, 60);
        Ok(())
    }
}

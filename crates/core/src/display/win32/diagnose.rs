//! The display part of a bug report.

use std::fmt::Write;

use windows::Win32::{
    Devices::Display::{
        DISPLAYCONFIG_MODE_INFO_TYPE_TARGET, DISPLAYCONFIG_ROTATION,
        DISPLAYCONFIG_ROTATION_ROTATE90, DISPLAYCONFIG_ROTATION_ROTATE180,
        DISPLAYCONFIG_ROTATION_ROTATE270, DISPLAYCONFIG_SCALING,
        DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX, DISPLAYCONFIG_SCALING_CENTERED,
        DISPLAYCONFIG_SCALING_IDENTITY, DISPLAYCONFIG_SCALING_PREFERRED,
        DISPLAYCONFIG_SCALING_STRETCHED,
    },
    Graphics::Gdi::{
        CDS_TEST, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE, DISP_CHANGE_BADDUALVIEW,
        DISP_CHANGE_BADFLAGS, DISP_CHANGE_BADMODE, DISP_CHANGE_BADPARAM, DISP_CHANGE_FAILED,
        DISP_CHANGE_NOTUPDATED, DISP_CHANGE_RESTART, DISP_CHANGE_SUCCESSFUL, DMDFO_STRETCH,
    },
};

use super::{
    STRETCH_SCALING,
    adapter::{primary_adapter, primary_display_name},
    apply::{prepare_devmode_for_apply, select_enumerated_devmode},
    ccd::{path_matches_gdi_name, query_active_display_config, query_target_preferred_mode},
    modes::{
        current_devmode, current_mode, desktop_snapshot, devmode_orientation, list_modes,
        saved_mode, unique_modes,
    },
    panel::panel_mode_among,
};
use crate::{
    config::{Profile, presets::POPULAR_STRETCH},
    display::{Mode, native_mode, stretch_mode},
};

fn ccd_scaling_label(value: Option<u32>) -> &'static str {
    match value.map(|v| DISPLAYCONFIG_SCALING(v as i32)) {
        Some(DISPLAYCONFIG_SCALING_IDENTITY) => "Identity (1:1 / Display Scaling)",
        Some(DISPLAYCONFIG_SCALING_CENTERED) => "Centered (black bars)",
        Some(DISPLAYCONFIG_SCALING_STRETCHED) => "Stretched (Full Panel)",
        Some(DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX) => "Aspect-ratio centered (side bars)",
        Some(DISPLAYCONFIG_SCALING_PREFERRED) => "Driver default (Preferred)",
        Some(_) => "Other",
        None => "Unavailable",
    }
}

fn gdi_scaling_label(value: Option<u32>) -> &'static str {
    match value {
        Some(0) => "Default (0)",
        Some(1) => "Stretch (1)",
        Some(2) => "Center (2)",
        Some(_) => "Other",
        None => "Not reported",
    }
}

fn rotation_label(rotation: DISPLAYCONFIG_ROTATION) -> &'static str {
    match rotation {
        DISPLAYCONFIG_ROTATION_ROTATE90 => "90 deg",
        DISPLAYCONFIG_ROTATION_ROTATE180 => "180 deg",
        DISPLAYCONFIG_ROTATION_ROTATE270 => "270 deg",
        _ => "0 deg (Identity)",
    }
}

fn disp_change_short(result: DISP_CHANGE) -> String {
    match result {
        DISP_CHANGE_SUCCESSFUL => "ok".into(),
        DISP_CHANGE_BADMODE => "BADMODE".into(),
        DISP_CHANGE_FAILED => "FAILED".into(),
        DISP_CHANGE_BADPARAM => "BADPARAM".into(),
        DISP_CHANGE_BADFLAGS => "BADFLAGS".into(),
        DISP_CHANGE_BADDUALVIEW => "BADDUALVIEW".into(),
        DISP_CHANGE_RESTART => "RESTART".into(),
        DISP_CHANGE_NOTUPDATED => "NOTUPDATED".into(),
        other => format!("ERR({})", other.0),
    }
}

/// Non-destructive `CDS_TEST` probe for a stretch preset.
fn test_stretch_preset(
    devmodes: &[DEVMODEW],
    mode: Mode,
    current_bpp: u32,
    current_orientation: Option<u32>,
) -> (String, String) {
    let base = select_enumerated_devmode(
        devmodes,
        mode,
        Some(STRETCH_SCALING),
        current_bpp,
        current_orientation,
    );
    let with_scaling =
        prepare_devmode_for_apply(base, mode, Some(DMDFO_STRETCH), current_orientation);
    // SAFETY: CDS_TEST validates without modifying the active display.
    let res_stretch =
        unsafe { ChangeDisplaySettingsExW(None, Some(&with_scaling), None, CDS_TEST, None) };

    let without_scaling = prepare_devmode_for_apply(base, mode, None, current_orientation);
    // SAFETY: CDS_TEST validates without modifying the active display.
    let res_plain =
        unsafe { ChangeDisplaySettingsExW(None, Some(&without_scaling), None, CDS_TEST, None) };
    (disp_change_short(res_stretch), disp_change_short(res_plain))
}

/// Collects a non-destructive diagnostic report for troubleshooting NVIDIA, AMD,
/// and Intel GPU display switching without changing any display settings.
pub fn diagnose(stretch: &Profile, native_override: Option<&Profile>) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "vstretch v{} display diagnostics",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(out, "----------------------------------------");

    let adapter = primary_adapter();
    match &adapter {
        Some(info) => {
            let _ = writeln!(
                out,
                "Primary GPU      : {} [{}]",
                info.adapter_name, info.vendor
            );
            let _ = writeln!(out, "Adapter ID       : {}", info.device_id);
            let _ = writeln!(out, "Display device   : {}", info.device_name);
        }
        None => {
            let _ = writeln!(out, "Primary GPU      : Unavailable");
        }
    }

    let snapshot = desktop_snapshot().ok();
    let current = current_mode().ok();
    let saved = saved_mode().ok();
    let listed = list_modes();
    let desktop = current_devmode().ok();
    let current_bpp = desktop.as_ref().map_or(0, |dm| dm.dmBitsPerPel);
    let current_orientation = desktop.as_ref().and_then(devmode_orientation);
    let available = unique_modes(listed.normal.iter(), current_bpp);
    let panel = panel_mode_among(&available).ok();
    let native = native_mode(native_override, panel, &available);

    if let Some(snap) = &snapshot {
        let _ = writeln!(
            out,
            "Monitor ID       : {}",
            snap.monitor.replace('\n', ", ")
        );
        let _ = writeln!(out, "Current mode     : {}", snap.mode.label());
        let _ = writeln!(
            out,
            "GDI scaling      : {}",
            gdi_scaling_label(snap.scaling)
        );
        let _ = writeln!(
            out,
            "CCD scaling      : {}",
            ccd_scaling_label(snap.ccd_scaling)
        );
    } else if let Some(cur) = current {
        let _ = writeln!(out, "Current mode     : {}", cur.label());
    } else {
        let _ = writeln!(out, "Current mode     : Unavailable");
    }

    // Show CCD active signal vs EDID preferred mode so AMD/Intel GPU Scaling vs
    // Display Scaling is immediately obvious in bug reports.
    if let (Ok(primary_name), Ok(config)) = (primary_display_name(), query_active_display_config())
    {
        for path in &config.paths {
            if !path_matches_gdi_name(path, &primary_name) {
                continue;
            }
            let _ = writeln!(
                out,
                "Rotation         : {}",
                rotation_label(path.targetInfo.rotation)
            );
            // SAFETY: without QDC_VIRTUAL_MODE_AWARE, Windows uses modeInfoIdx.
            let target_idx = unsafe { path.targetInfo.Anonymous.modeInfoIdx } as usize;
            if let Some(mode) = config.modes.get(target_idx)
                && mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET
            {
                // SAFETY: infoType was verified before reading targetMode.
                let t = unsafe { mode.Anonymous.targetMode };
                let s = t.targetVideoSignalInfo.activeSize;
                let f = t.targetVideoSignalInfo.vSyncFreq;
                let hz = f.Numerator as f64 / f.Denominator.max(1) as f64;
                let _ = writeln!(
                    out,
                    "CCD wire signal  : {}x{} @ {:.3}Hz ({}/{})",
                    s.cx, s.cy, hz, f.Numerator, f.Denominator
                );
            }
            if let Some(((pw, ph), (pn, pd))) = query_target_preferred_mode(path) {
                let hz = pn as f64 / pd.max(1) as f64;
                let _ = writeln!(
                    out,
                    "EDID preferred   : {}x{} @ {:.3}Hz ({}/{})",
                    pw, ph, hz, pn, pd
                );
            }
            break;
        }
    }

    let _ = writeln!(
        out,
        "Panel native     : {}",
        panel
            .map(Mode::label)
            .unwrap_or_else(|| "Unavailable".into())
    );
    let _ = writeln!(
        out,
        "Saved default    : {}",
        saved
            .map(Mode::label)
            .unwrap_or_else(|| "Unavailable".into())
    );
    let _ = writeln!(
        out,
        "Effective native : {}",
        native
            .map(Mode::label)
            .unwrap_or_else(|| "Unavailable".into())
    );

    let resolved_stretch = stretch_mode(stretch, native_override, panel, &available);
    let stretch_supported = available
        .iter()
        .any(|m| m.width == stretch.width && m.height == stretch.height);
    let _ = writeln!(
        out,
        "Saved stretch    : {} -> {} ({})",
        stretch.name(),
        resolved_stretch.label(),
        if stretch_supported {
            "supported"
        } else {
            "NOT reported by driver"
        }
    );

    let _ = writeln!(out);
    let _ = writeln!(out, "Built-in stretch presets (non-destructive CDS_TEST):");
    for preset in POPULAR_STRETCH {
        let profile = Profile::new(preset.width, preset.height);
        let rates: Vec<u32> = available
            .iter()
            .filter(|m| m.width == preset.width && m.height == preset.height)
            .map(|m| m.refresh)
            .collect();
        if rates.is_empty() {
            let _ = writeln!(
                out,
                "  {:>4}x{:<4} ({:<5})  not reported by driver",
                preset.width, preset.height, preset.aspect
            );
        } else {
            let chosen = stretch_mode(&profile, native_override, panel, &available);
            let (with_dmdfo, plain) =
                test_stretch_preset(&listed.normal, chosen, current_bpp, current_orientation);
            let rates_text = rates
                .iter()
                .map(|r| format!("{r}Hz"))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                out,
                "  {:>4}x{:<4} ({:<5})  use {:>3}Hz  CDS_TEST[stretch={}, plain={}]  avail: [{}]",
                preset.width,
                preset.height,
                preset.aspect,
                chosen.refresh,
                with_dmdfo,
                plain,
                rates_text
            );
        }
    }

    if let Some(info) = &adapter
        && !stretch_supported
    {
        let _ = writeln!(out);
        let _ = writeln!(out, "Tip: {}", info.vendor.unsupported_mode_hint());
    }

    out
}

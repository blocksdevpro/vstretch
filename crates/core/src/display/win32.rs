//! Raw Windows calls that read and change the primary display.
//!
//! Everything here talks to GDI or CCD directly. Policy (which mode to apply,
//! crash recovery) lives in the parent module and in `recovery`.

use std::{fmt, mem};

use anyhow::{Result, bail};
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE, DISPLAYCONFIG_DEVICE_INFO_HEADER,
            DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE,
            DISPLAYCONFIG_MODE_INFO_TYPE_TARGET, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_ROTATION,
            DISPLAYCONFIG_ROTATION_ROTATE90, DISPLAYCONFIG_ROTATION_ROTATE180,
            DISPLAYCONFIG_ROTATION_ROTATE270, DISPLAYCONFIG_SCALING,
            DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX, DISPLAYCONFIG_SCALING_CENTERED,
            DISPLAYCONFIG_SCALING_IDENTITY, DISPLAYCONFIG_SCALING_PREFERRED,
            DISPLAYCONFIG_SCALING_STRETCHED, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
            DISPLAYCONFIG_TARGET_PREFERRED_MODE, DisplayConfigGetDeviceInfo,
            GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
            SDC_ALLOW_CHANGES, SDC_APPLY, SDC_SAVE_TO_DATABASE, SDC_USE_SUPPLIED_DISPLAY_CONFIG,
            SetDisplayConfig,
        },
        Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
        Graphics::Gdi::{
            CDS_TEST, CDS_TYPE, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW,
            DEVMODE_DISPLAY_FIXED_OUTPUT, DEVMODEW, DISP_CHANGE, DISP_CHANGE_BADDUALVIEW,
            DISP_CHANGE_BADFLAGS, DISP_CHANGE_BADMODE, DISP_CHANGE_BADPARAM, DISP_CHANGE_FAILED,
            DISP_CHANGE_NOTUPDATED, DISP_CHANGE_RESTART, DISP_CHANGE_SUCCESSFUL,
            DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP,
            DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, DISPLAYCONFIG_PATH_ACTIVE,
            DM_BITSPERPEL, DM_DISPLAYFIXEDOUTPUT, DM_DISPLAYFREQUENCY, DM_DISPLAYORIENTATION,
            DM_INTERLACED, DM_PELSHEIGHT, DM_PELSWIDTH, DMDFO_DEFAULT, DMDFO_STRETCH, EDS_RAWMODE,
            ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_FLAGS, ENUM_DISPLAY_SETTINGS_MODE,
            ENUM_REGISTRY_SETTINGS, EnumDisplayDevicesW, EnumDisplaySettingsExW,
            EnumDisplaySettingsW,
        },
        UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME,
    },
    core::{Error as WinError, PCWSTR},
};

use super::{DesktopSnapshot, FALLBACK_REFRESH_HZ, Mode};
use crate::config::{Profile, presets::POPULAR_STRETCH};

/// Full-screen scaling, so 4:3 modes fill a 16:9 panel instead of leaving bars.
pub(super) const STRETCH_SCALING: u32 = DMDFO_STRETCH.0;

/// CCD full-screen stretched scaling (`DISPLAYCONFIG_SCALING_STRETCHED`).
pub(super) const CCD_SCALING_STRETCHED: u32 = DISPLAYCONFIG_SCALING_STRETCHED.0 as u32;

/// Primary display GPU vendor detected from the active Windows display adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuVendor {
    Amd,
    Intel,
    Nvidia,
    Microsoft,
    Other,
}

impl GpuVendor {
    /// Detects the GPU vendor from PCI hardware IDs first, then the adapter name.
    pub fn detect(device_id: &str, device_string: &str) -> Self {
        let id = device_id.to_ascii_uppercase();
        if id.contains("VEN_1002") || id.contains("VEN_1022") {
            return Self::Amd;
        }
        if id.contains("VEN_8086") {
            return Self::Intel;
        }
        if id.contains("VEN_10DE") {
            return Self::Nvidia;
        }
        if id.contains("VEN_1414") {
            return Self::Microsoft;
        }

        let name = device_string.to_ascii_lowercase();
        if name.contains("amd") || name.contains("radeon") || name.contains("ati ") {
            Self::Amd
        } else if name.contains("intel") {
            Self::Intel
        } else if name.contains("nvidia")
            || name.contains("geforce")
            || name.contains("quadro")
            || name.contains("rtx")
        {
            Self::Nvidia
        } else if name.contains("microsoft basic") || name.contains("remote desktop") {
            Self::Microsoft
        } else {
            Self::Other
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Amd => "AMD",
            Self::Intel => "Intel",
            Self::Nvidia => "NVIDIA",
            Self::Microsoft => "Microsoft Basic",
            Self::Other => "Other",
        }
    }

    /// Actionable vendor guidance when a mode or stretch scaling is unsupported.
    pub fn unsupported_mode_hint(self) -> &'static str {
        match self {
            Self::Amd => {
                "AMD: enable GPU Scaling -> Full Panel or add a custom resolution in AMD Software: Adrenalin Edition, or choose a supported preset"
            }
            Self::Intel => {
                "Intel: choose a supported preset, or add a custom resolution (e.g. via CRU or Intel Graphics Software) and set Scaling to Stretched"
            }
            Self::Nvidia => {
                "NVIDIA: enable Full-screen scaling or add a custom resolution in NVIDIA Control Panel, or choose a supported preset"
            }
            Self::Microsoft => {
                "install your GPU driver; Microsoft Basic Display Adapter does not support custom stretched modes"
            }
            Self::Other => {
                "choose a supported stretch preset or add a custom resolution in your GPU driver"
            }
        }
    }
}

impl fmt::Display for GpuVendor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Information about the active display adapter driving the primary monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterInfo {
    pub device_name: String,
    pub adapter_name: String,
    pub device_id: String,
    pub vendor: GpuVendor,
}

fn utf16_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn mode_from_devmode(devmode: &DEVMODEW) -> Mode {
    Mode {
        width: devmode.dmPelsWidth,
        height: devmode.dmPelsHeight,
        refresh: devmode.dmDisplayFrequency,
    }
}

fn empty_devmode() -> DEVMODEW {
    DEVMODEW {
        dmSize: mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    }
}

fn primary_display_device() -> Result<DISPLAY_DEVICEW> {
    let mut index = 0;
    loop {
        let mut device = DISPLAY_DEVICEW {
            cb: mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: cb describes the writable DISPLAY_DEVICEW buffer.
        if !unsafe { EnumDisplayDevicesW(None, index, &mut device, 0) }.as_bool() {
            bail!("Windows did not report a primary display");
        }
        if device.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != Default::default() {
            return Ok(device);
        }
        index += 1;
    }
}

fn primary_display_name() -> Result<[u16; 32]> {
    Ok(primary_display_device()?.DeviceName)
}

/// Returns information about the GPU adapter driving the primary display.
///
/// On hybrid laptops (Intel/AMD iGPU + discrete GPU without a MUX switch),
/// this reports the iGPU that actually owns the internal panel.
pub fn primary_adapter() -> Option<AdapterInfo> {
    let device = primary_display_device().ok()?;
    let device_name = utf16_z_to_string(&device.DeviceName);
    let adapter_name = utf16_z_to_string(&device.DeviceString);
    let device_id = utf16_z_to_string(&device.DeviceID);
    let vendor = GpuVendor::detect(&device_id, &adapter_name);
    Some(AdapterInfo {
        device_name,
        adapter_name,
        device_id,
        vendor,
    })
}

fn collect_monitor_ids(name: &[u16; 32], flags: u32, require_active: bool) -> Vec<String> {
    let mut monitors = Vec::new();
    let mut index = 0;
    loop {
        let mut device = DISPLAY_DEVICEW {
            cb: mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        // SAFETY: name is nul-terminated; cb describes the writable device buffer.
        if !unsafe { EnumDisplayDevicesW(PCWSTR(name.as_ptr()), index, &mut device, flags) }
            .as_bool()
        {
            break;
        }
        let attached = if require_active {
            device.StateFlags & DISPLAY_DEVICE_ACTIVE != Default::default()
        } else {
            device.StateFlags & (DISPLAY_DEVICE_ACTIVE | DISPLAY_DEVICE_ATTACHED_TO_DESKTOP)
                != Default::default()
                || device.StateFlags == Default::default()
        };
        if attached {
            let id = utf16_z_to_string(&device.DeviceID);
            if !id.is_empty() {
                monitors.push(id);
            }
        }
        index += 1;
    }
    monitors
}

/// Identifies the primary monitor and its exact settings for crash recovery.
pub fn desktop_snapshot() -> Result<DesktopSnapshot> {
    let name = primary_display_name()?;
    let mut monitors = collect_monitor_ids(&name, EDD_GET_DEVICE_INTERFACE_NAME, true);
    if monitors.is_empty() {
        // Some Intel/AMD eDP, virtual, or Basic Display drivers omit interface
        // IDs or DISPLAY_DEVICE_ACTIVE on the monitor entry. Fall back to the
        // standard monitor device ID, then the primary GDI device name.
        monitors = collect_monitor_ids(&name, 0, false);
    }
    if monitors.is_empty() {
        let fallback = utf16_z_to_string(&name);
        if !fallback.is_empty() {
            monitors.push(fallback);
        }
    }
    anyhow::ensure!(
        !monitors.is_empty(),
        "could not identify the primary monitor for crash recovery"
    );
    // Clone displays can share a source; changing that set invalidates recovery.
    monitors.sort();
    let mut devmode = empty_devmode();
    // SAFETY: name and the correctly sized output buffer remain valid for the call.
    anyhow::ensure!(
        unsafe { EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_CURRENT_SETTINGS, &mut devmode) }
            .as_bool(),
        "could not capture the desktop for crash recovery"
    );
    let scaling = if devmode.dmFields.contains(DM_DISPLAYFIXEDOUTPUT) {
        // SAFETY: the display setting's field flag identifies this union member.
        let value = unsafe { devmode.Anonymous1.Anonymous2.dmDisplayFixedOutput }.0;
        (value <= 2).then_some(value)
    } else {
        None
    };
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

fn current_devmode() -> Result<DEVMODEW> {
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

fn enumerate_devmodes_with_flags(flags: ENUM_DISPLAY_SETTINGS_FLAGS) -> Vec<DEVMODEW> {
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

fn enumerate_devmodes() -> Vec<DEVMODEW> {
    enumerate_devmodes_with_flags(ENUM_DISPLAY_SETTINGS_FLAGS(0))
}

fn enumerate_raw_devmodes() -> Vec<DEVMODEW> {
    enumerate_devmodes_with_flags(EDS_RAWMODE)
}

/// Unique width×height@Hz modes Windows reports for the primary display.
///
/// Prefers modes matching the active color depth (typically 32-bit on Windows 10/11)
/// so legacy 8-bit/16-bit modes on some Intel/AMD drivers do not pollute pickers.
pub fn available_modes() -> Vec<Mode> {
    unique_modes_from_devmodes(&enumerate_devmodes(), current_bpp())
}

/// The panel's native mode, and [`available_modes`] plus the adapter modes that
/// only `EDS_RAWMODE` reveals.
///
/// [`apply_mode`] falls back to raw modes when the standard list hides a size,
/// so these are the sizes a stretch preset can actually switch to. Listing
/// modes takes Windows tens of milliseconds, so each list is read only once.
pub(super) fn panel_and_selectable_modes() -> (Option<Mode>, Vec<Mode>) {
    let current_bpp = current_bpp();
    let mut devmodes = enumerate_devmodes();
    let panel = panel_mode_among(&unique_modes_from_devmodes(&devmodes, current_bpp)).ok();
    devmodes.extend(enumerate_raw_devmodes());
    (panel, unique_modes_from_devmodes(&devmodes, current_bpp))
}

fn current_bpp() -> u32 {
    current_devmode().map_or(0, |devmode| devmode.dmBitsPerPel)
}

fn unique_modes_from_devmodes(devmodes: &[DEVMODEW], preferred_bpp: u32) -> Vec<Mode> {
    use std::collections::BTreeSet;

    let filter_by_bpp =
        preferred_bpp > 0 && devmodes.iter().any(|dm| dm.dmBitsPerPel == preferred_bpp);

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

struct ActiveDisplayConfig {
    paths: Vec<DISPLAYCONFIG_PATH_INFO>,
    modes: Vec<DISPLAYCONFIG_MODE_INFO>,
}

fn query_active_display_config() -> Result<ActiveDisplayConfig> {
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

fn path_matches_gdi_name(path: &DISPLAYCONFIG_PATH_INFO, target_name: &[u16; 32]) -> bool {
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

fn query_target_preferred_mode(path: &DISPLAYCONFIG_PATH_INFO) -> Option<((u32, u32), (u32, u32))> {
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

fn primary_ccd_scaling(primary_name: &[u16; 32]) -> Option<u32> {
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

fn is_rotated_90_or_270(rotation: DISPLAYCONFIG_ROTATION) -> bool {
    rotation == DISPLAYCONFIG_ROTATION_ROTATE90 || rotation == DISPLAYCONFIG_ROTATION_ROTATE270
}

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

/// Resolves the true desktop-oriented native panel mode from CCD active and
/// preferred signals plus GDI mode observations.
///
/// Handles:
/// - AMD/Intel Display Scaling (active wire size shrinks while stretched, while
///   EDID preferred mode keeps the true native panel size)
/// - Fractional CCD `vSyncFreq` (e.g. `143998/1000` -> `144` or `164998/1000` -> `164`)
/// - Portrait-mounted panels rotated 90°/270° (AMD handhelds, Intel tablets)
/// - 4K TVs whose EDID preferred mode is smaller than the active native signal
#[allow(clippy::too_many_arguments)]
fn resolve_panel_mode(
    active_size: (u32, u32),
    active_vsync: (u32, u32),
    preferred_size: Option<(u32, u32)>,
    preferred_vsync: Option<(u32, u32)>,
    rotated_90_or_270: bool,
    current: Option<Mode>,
    saved: Option<Mode>,
    available: &[Mode],
) -> Mode {
    let orient = |(w, h): (u32, u32)| if rotated_90_or_270 { (h, w) } else { (w, h) };
    let (active_w, active_h) = orient(active_size);
    let pref = preferred_size.filter(|&(w, h)| w > 0 && h > 0).map(orient);

    // Under AMD/Intel Display Scaling while stretched, the wire signal shrinks
    // below the panel's physical EDID preferred size. Only use preferred when
    // it is at least as large as the active signal so 4K TVs with 1080p EDID
    // DTD #1 keep their active 4K size.
    let display_scaled = pref.is_some_and(|(pw, ph)| {
        pw >= active_w && ph >= active_h && (pw > active_w || ph > active_h)
    });
    let (width, height) = if display_scaled {
        pref.unwrap()
    } else {
        (active_w, active_h)
    };

    let active_rounded = round_rational_hz(active_vsync.0, active_vsync.1);
    let active_floored = floor_rational_hz(active_vsync.0, active_vsync.1);
    let matches_active_hz = |hz: u32| {
        active_rounded.is_some_and(|r| hz.abs_diff(r) <= 1)
            || active_floored.is_some_and(|f| hz.abs_diff(f) <= 1)
    };

    let refresh = if !display_scaled {
        // Active signal matches the panel's native dimensions (normal desktop
        // or GPU-scaled stretch). Prefer the exact integer Hz that Windows GDI
        // reports for this display so mode comparisons and switches align.
        if let Some(cur) = current
            && cur.width == width
            && cur.height == height
            && matches_active_hz(cur.refresh)
        {
            cur.refresh
        } else if let Some(sav) = saved
            && sav.width == width
            && sav.height == height
            && matches_active_hz(sav.refresh)
            && (available.is_empty() || available.contains(&sav))
        {
            sav.refresh
        } else if let Some(hz) =
            match_hz_in_modes(width, height, active_vsync.0, active_vsync.1, available)
        {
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
        } else if let Some(hz) =
            match_hz_in_modes(width, height, active_vsync.0, active_vsync.1, available)
        {
            hz
        } else if let Some(max_hz) = available
            .iter()
            .filter(|m| m.width == width && m.height == height)
            .map(|m| m.refresh)
            .max()
        {
            max_hz
        } else if let Some((pn, pd)) = preferred_vsync {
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

fn panel_mode_among(available: &[Mode]) -> Result<Mode> {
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
        let active_size = (
            target_mode.targetVideoSignalInfo.activeSize.cx,
            target_mode.targetVideoSignalInfo.activeSize.cy,
        );
        let active_freq = target_mode.targetVideoSignalInfo.vSyncFreq;
        let preferred = query_target_preferred_mode(path);
        let rotated = is_rotated_90_or_270(path.targetInfo.rotation);

        return Ok(resolve_panel_mode(
            active_size,
            (active_freq.Numerator, active_freq.Denominator),
            preferred.map(|(size, _)| size),
            preferred.map(|(_, freq)| freq),
            rotated,
            current,
            saved,
            available,
        ));
    }

    Err(WinError::from(ERROR_NOT_FOUND).into())
}

fn resolution_devmode(mode: Mode, scaling: Option<DEVMODE_DISPLAY_FIXED_OUTPUT>) -> DEVMODEW {
    let mut devmode = DEVMODEW {
        dmSize: mem::size_of::<DEVMODEW>() as u16,
        dmFields: DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY,
        dmPelsWidth: mode.width,
        dmPelsHeight: mode.height,
        dmDisplayFrequency: mode.refresh,
        ..Default::default()
    };
    if let Some(scaling) = scaling {
        devmode.dmFields |= DM_DISPLAYFIXEDOUTPUT;
        devmode.Anonymous1.Anonymous2.dmDisplayFixedOutput = scaling;
    }
    devmode
}

fn devmode_orientation(devmode: &DEVMODEW) -> Option<u32> {
    if devmode.dmFields.contains(DM_DISPLAYORIENTATION) {
        // SAFETY: DM_DISPLAYORIENTATION identifies this union member.
        Some(unsafe { devmode.Anonymous1.Anonymous2.dmDisplayOrientation }.0)
    } else {
        None
    }
}

fn devmode_fixed_output(devmode: &DEVMODEW) -> Option<u32> {
    if devmode.dmFields.contains(DM_DISPLAYFIXEDOUTPUT) {
        // SAFETY: DM_DISPLAYFIXEDOUTPUT identifies this union member.
        Some(unsafe { devmode.Anonymous1.Anonymous2.dmDisplayFixedOutput }.0)
    } else {
        None
    }
}

/// Selects the best driver-enumerated `DEVMODEW` for `mode` and optional GDI scaling.
///
/// Intel drivers enumerate separate entries per `dmDisplayFixedOutput` (`DEFAULT`,
/// `STRETCH`, `CENTER`) and rotated panels require preserving `dmDisplayOrientation`.
fn select_enumerated_devmode(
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

fn prepare_devmode_for_apply(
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
                    windows::Win32::Graphics::Gdi::DEVMODE_DISPLAY_ORIENTATION(orientation);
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
                    windows::Win32::Graphics::Gdi::DEVMODE_DISPLAY_ORIENTATION(orientation);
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
            windows::Win32::Graphics::Gdi::DEVMODE_DISPLAY_ORIENTATION(orientation);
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

/// Best-effort CCD scaling update on the primary display path.
///
/// Modern AMD and Intel WDDM drivers honor `DISPLAYCONFIG_SCALING_STRETCHED`
/// via `SetDisplayConfig` even when they ignore or reject legacy GDI
/// `DMDFO_STRETCH`. Omits `SDC_SAVE_TO_DATABASE` for temporary switches so the
/// saved Windows boot default stays untouched.
fn apply_ccd_scaling(target_scaling: DISPLAYCONFIG_SCALING, save_default: bool) {
    let Ok(primary_name) = primary_display_name() else {
        return;
    };
    let Ok(mut config) = query_active_display_config() else {
        return;
    };
    let mut changed = false;
    for path in &mut config.paths {
        if !path_matches_gdi_name(path, &primary_name) {
            continue;
        }
        if path.targetInfo.scaling == target_scaling {
            continue;
        }
        // Under Display Scaling, source and target resolutions are equal and
        // CCD scaling must remain IDENTITY; only request STRETCHED when the GPU
        // is actually scaling source != target.
        if target_scaling == DISPLAYCONFIG_SCALING_STRETCHED {
            // SAFETY: without QDC_VIRTUAL_MODE_AWARE, Windows uses modeInfoIdx.
            let src_idx = unsafe { path.sourceInfo.Anonymous.modeInfoIdx } as usize;
            let dst_idx = unsafe { path.targetInfo.Anonymous.modeInfoIdx } as usize;
            if let (Some(src), Some(dst)) = (config.modes.get(src_idx), config.modes.get(dst_idx))
                && src.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE
                && dst.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET
            {
                // SAFETY: infoType was verified for both union reads.
                let src_mode = unsafe { src.Anonymous.sourceMode };
                let dst_mode = unsafe { dst.Anonymous.targetMode };
                let mut dst_w = dst_mode.targetVideoSignalInfo.activeSize.cx;
                let mut dst_h = dst_mode.targetVideoSignalInfo.activeSize.cy;
                if is_rotated_90_or_270(path.targetInfo.rotation) {
                    mem::swap(&mut dst_w, &mut dst_h);
                }
                if src_mode.width == dst_w && src_mode.height == dst_h {
                    continue;
                }
            }
        }
        path.targetInfo.scaling = target_scaling;
        changed = true;
    }
    if !changed {
        return;
    }
    let mut flags = SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES;
    if save_default {
        flags |= SDC_SAVE_TO_DATABASE;
    }
    // SAFETY: paths and modes came from QueryDisplayConfig and remain valid for this call.
    let _ = unsafe { SetDisplayConfig(Some(&config.paths), Some(&config.modes), flags) };
}

#[allow(clippy::too_many_arguments)]
fn apply_mode_with(
    devmodes: &[DEVMODEW],
    raw_devmodes: &[DEVMODEW],
    current_bpp: u32,
    current_orientation: Option<u32>,
    vendor: Option<GpuVendor>,
    mode: Mode,
    scaling: Option<u32>,
    ccd_scaling: Option<u32>,
    mut change_display: impl FnMut(&DEVMODEW) -> DISP_CHANGE,
    mut set_ccd_scaling: impl FnMut(DISPLAYCONFIG_SCALING),
) -> Result<()> {
    let base = select_enumerated_devmode(devmodes, mode, scaling, current_bpp, current_orientation)
        .or_else(|| {
            select_enumerated_devmode(
                raw_devmodes,
                mode,
                scaling,
                current_bpp,
                current_orientation,
            )
        });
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
        let size_supported = devmodes
            .iter()
            .chain(raw_devmodes.iter())
            .any(|dm| dm.dmPelsWidth == mode.width && dm.dmPelsHeight == mode.height);
        let supported_presets = supported_stretch_preset_names(devmodes);
        return format_display_change_error(
            result,
            mode,
            vendor,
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
    let devmodes = enumerate_devmodes();
    let has_standard_size = devmodes
        .iter()
        .any(|dm| dm.dmPelsWidth == mode.width && dm.dmPelsHeight == mode.height);
    let raw_devmodes = if has_standard_size {
        Vec::new()
    } else {
        enumerate_raw_devmodes()
    };
    let current = current_devmode().ok();
    let current_bpp = current.as_ref().map(|dm| dm.dmBitsPerPel).unwrap_or(0);
    let current_orientation = current.as_ref().and_then(devmode_orientation);
    let vendor = primary_adapter().map(|a| a.vendor);
    let flags = if save_default {
        CDS_UPDATEREGISTRY
    } else {
        CDS_TYPE(0)
    };

    apply_mode_with(
        &devmodes,
        &raw_devmodes,
        current_bpp,
        current_orientation,
        vendor,
        mode,
        scaling,
        ccd_scaling,
        |devmode| {
            // SAFETY: dmSize and dmFields describe the initialized settings, and
            // Windows borrows the structure only for this call.
            unsafe { ChangeDisplaySettingsExW(None, Some(devmode), None, flags, None) }
        },
        |target_ccd| apply_ccd_scaling(target_ccd, save_default),
    )
}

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
    use std::fmt::Write;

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
    let panel = panel_mode().ok();
    let available = available_modes();
    let native = super::native_mode(native_override, panel, &available);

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

    let resolved_stretch = super::stretch_mode(stretch, native_override, panel, &available);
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

    let devmodes = enumerate_devmodes();
    let cur_dm = current_devmode().ok();
    let current_bpp = cur_dm.as_ref().map(|dm| dm.dmBitsPerPel).unwrap_or(0);
    let current_orientation = cur_dm.as_ref().and_then(devmode_orientation);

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
            let chosen = super::stretch_mode(&profile, native_override, panel, &available);
            let (with_dmdfo, plain) =
                test_stretch_preset(&devmodes, chosen, current_bpp, current_orientation);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Profile, display};
    use anyhow::Context;

    #[test]
    fn recovery_snapshot_identifies_the_real_primary_monitor() -> Result<()> {
        let snapshot = desktop_snapshot()?;
        assert!(!snapshot.monitor.is_empty());
        assert_eq!(snapshot.mode, current_mode()?);
        assert!(snapshot.scaling.is_none_or(|value| value <= 2));
        let saved = saved_mode()?;
        // Windows can report 0x0@0 when no explicit registry mode is stored yet.
        assert!(
            (saved.width == 0 && saved.height == 0 && saved.refresh == 0)
                || (saved.width > 0 && saved.height > 0 && saved.refresh > 0)
        );
        Ok(())
    }

    #[test]
    fn primary_adapter_and_diagnose_run_non_destructively() {
        let before = current_mode().ok();
        let report = diagnose(&Profile::new(1440, 1080), None);
        assert!(report.contains("Primary GPU"));
        assert!(report.contains("Built-in stretch presets"));
        assert_eq!(current_mode().ok(), before);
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
    #[ignore = "tests 1280x960 and 1440x1080 full-screen scaling, restoring the original mode"]
    fn primary_stretch_toggle_round_trip() -> Result<()> {
        let original = current_mode()?;
        let native = Profile {
            refresh: Some(original.refresh),
            ..Profile::new(original.width, original.height)
        };
        let result = (|| -> Result<()> {
            for profile in [Profile::new(1280, 960), Profile::new(1440, 1080)] {
                let applied = display::toggle(&profile, Some(&native))?;
                anyhow::ensure!(
                    applied.matches_profile(&profile),
                    "toggle did not select stretch"
                );
                anyhow::ensure!(current_mode()? == applied, "stretch was not applied");
                let mut active = empty_devmode();
                // SAFETY: `active` has its size set and outlives the call.
                anyhow::ensure!(
                    unsafe { EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut active) }
                        .as_bool(),
                    "could not read active display scaling"
                );
                // SAFETY: Windows fills this part of the union for a display.
                anyhow::ensure!(
                    unsafe { active.Anonymous1.Anonymous2.dmDisplayFixedOutput } == DMDFO_STRETCH,
                    "driver did not apply full-screen stretch scaling"
                );
                println!("Applied {} with full-screen scaling", applied.label());
                let restored = display::toggle(&profile, Some(&native))?;
                anyhow::ensure!(restored == original, "toggle did not select native");
                anyhow::ensure!(current_mode()? == original, "native was not restored");
                println!("Restored {}", original.label());
            }
            Ok(())
        })();
        // Restore even if applying or verifying either half of the toggle fails.
        display::change_mode(original).context("restore original display after test")?;
        result
    }

    fn mode(width: u32, height: u32, refresh: u32) -> Mode {
        Mode {
            width,
            height,
            refresh,
        }
    }

    #[test]
    fn gpu_vendor_detects_amd_intel_nvidia_and_microsoft_by_pci_and_name() {
        assert_eq!(
            GpuVendor::detect("PCI\\VEN_1002&DEV_747E&SUBSYS_00000000", "Generic Adapter"),
            GpuVendor::Amd
        );
        assert_eq!(
            GpuVendor::detect("PCI\\VEN_8086&DEV_56A0&SUBSYS_00000000", "Generic Adapter"),
            GpuVendor::Intel
        );
        assert_eq!(
            GpuVendor::detect("PCI\\VEN_10DE&DEV_2489&SUBSYS_00000000", "Generic Adapter"),
            GpuVendor::Nvidia
        );
        assert_eq!(
            GpuVendor::detect("PCI\\VEN_1414&DEV_0000", "Display"),
            GpuVendor::Microsoft
        );
        assert_eq!(
            GpuVendor::detect("", "AMD Radeon RX 7800 XT"),
            GpuVendor::Amd
        );
        assert_eq!(
            GpuVendor::detect("", "Intel(R) Arc(TM) A770 Graphics"),
            GpuVendor::Intel
        );
        assert_eq!(
            GpuVendor::detect("", "Intel(R) Iris(R) Xe Graphics"),
            GpuVendor::Intel
        );
        assert_eq!(
            GpuVendor::detect("", "NVIDIA GeForce RTX 3060 Ti"),
            GpuVendor::Nvidia
        );
        assert_eq!(
            GpuVendor::detect("", "Microsoft Basic Display Adapter"),
            GpuVendor::Microsoft
        );
        assert_eq!(GpuVendor::detect("", "Virtual Display"), GpuVendor::Other);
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
            (1440, 1080),
            (143998, 1000),
            Some((1920, 1080)),
            Some((60000, 1000)),
            false,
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
            (2560, 1440),
            (143998, 1000),
            Some((2560, 1440)),
            Some((60000, 1000)),
            false,
            Some(mode(1440, 1080, 144)),
            Some(mode(2560, 1440, 144)),
            &available,
        );
        assert_eq!(panel, mode(2560, 1440, 144));

        // When Windows itself reports 164Hz for a 164.998Hz monitor, keep 164Hz.
        let available_164 = [mode(1920, 1080, 164), mode(1920, 1080, 60)];
        let panel_164 = resolve_panel_mode(
            (1920, 1080),
            (164998, 1000),
            Some((1920, 1080)),
            Some((60000, 1000)),
            false,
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
            (1080, 1920),
            (120000, 1000),
            Some((1080, 1920)),
            Some((120000, 1000)),
            true,
            Some(mode(1920, 1080, 120)),
            Some(mode(1920, 1080, 120)),
            &handheld_modes,
        );
        assert_eq!(handheld, mode(1920, 1080, 120));

        // 4K TV whose EDID preferred DTD #1 is 1080p must keep active 4K.
        let tv_modes = [mode(3840, 2160, 120), mode(1920, 1080, 60)];
        let tv = resolve_panel_mode(
            (3840, 2160),
            (119880, 1000),
            Some((1920, 1080)),
            Some((60000, 1000)),
            false,
            Some(mode(3840, 2160, 120)),
            Some(mode(3840, 2160, 120)),
            &tv_modes,
        );
        assert_eq!(tv, mode(3840, 2160, 120));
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
            &devmodes,
            &[],
            32,
            None,
            Some(GpuVendor::Amd),
            mode(1440, 1080, 144),
            Some(STRETCH_SCALING),
            None,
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
            &devmodes,
            &[],
            32,
            None,
            Some(GpuVendor::Intel),
            mode(1280, 960, 120),
            Some(STRETCH_SCALING),
            None,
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
            &devmodes,
            &[],
            32,
            None,
            Some(GpuVendor::Intel),
            mode(1920, 1080, 144),
            None,
            Some(DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX.0 as u32),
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
        dm.Anonymous1.Anonymous2.dmDisplayOrientation =
            windows::Win32::Graphics::Gdi::DEVMODE_DISPLAY_ORIENTATION(3);
        let devmodes = [dm];

        let mut seen_orientation = None;
        apply_mode_with(
            &devmodes,
            &[],
            32,
            Some(3),
            Some(GpuVendor::Amd),
            mode(1280, 960, 120),
            Some(STRETCH_SCALING),
            None,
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
        // Reproduces the 1440x1080 @ 59Hz DISP_CHANGE -2 failure on 59.94Hz 1080p displays:
        // 1) Panel CCD reports 59940/1000 or 60000/1001; resolve_panel_mode picks 60Hz when
        //    the driver lists 60Hz instead of truncating to unsupported 59Hz.
        let avail_60 = [mode(1920, 1080, 60), mode(1440, 1080, 60)];
        assert_eq!(
            resolve_panel_mode(
                (1920, 1080),
                (59940, 1000),
                Some((1920, 1080)),
                Some((59940, 1000)),
                false,
                Some(mode(1920, 1080, 60)),
                Some(mode(1920, 1080, 60)),
                &avail_60,
            ),
            mode(1920, 1080, 60)
        );
        assert_eq!(
            resolve_panel_mode(
                (1920, 1080),
                (60000, 1001),
                Some((1920, 1080)),
                Some((60000, 1001)),
                false,
                None,
                None,
                &avail_60,
            ),
            mode(1920, 1080, 60)
        );

        // 2) If a driver rejects explicit 59Hz with DISP_CHANGE_BADMODE but accepts
        //    1440x1080 when DM_DISPLAYFREQUENCY is omitted, apply_mode_with succeeds.
        let mut saw_size_only = false;
        apply_mode_with(
            &[],
            &[],
            32,
            None,
            Some(GpuVendor::Intel),
            mode(1440, 1080, 59),
            Some(STRETCH_SCALING),
            None,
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

        // 3) If standard EnumDisplaySettingsW hides 1440x1080 but EDS_RAWMODE exposes
        //    1440x1080 @ 60Hz, apply_mode_with uses the raw mode entry.
        let mut raw_1440 = empty_devmode();
        raw_1440.dmPelsWidth = 1440;
        raw_1440.dmPelsHeight = 1080;
        raw_1440.dmDisplayFrequency = 60;
        raw_1440.dmBitsPerPel = 32;
        raw_1440.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;
        let mut applied_hz = 0;
        apply_mode_with(
            &[],
            &[raw_1440],
            32,
            None,
            Some(GpuVendor::Amd),
            mode(1440, 1080, 59),
            Some(STRETCH_SCALING),
            None,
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

//! The graphics card and the monitors behind the primary display.

use std::{fmt, mem};

use anyhow::{Result, bail};
use windows::{
    Win32::{
        Graphics::Gdi::{
            DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP,
            DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, EnumDisplayDevicesW,
        },
        UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME,
    },
    core::PCWSTR,
};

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

pub(super) fn primary_display_name() -> Result<[u16; 32]> {
    let mut name = primary_display_device()?.DeviceName;
    // Callers hand it back to Windows, which reads up to the nul.
    name[31] = 0;
    Ok(name)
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

/// Every monitor that shows the primary display, always in the same order. Empty
/// if Windows doesn't name any.
pub(super) fn monitor_ids(name: &[u16; 32]) -> Vec<String> {
    let mut monitors = collect_monitor_ids(name, EDD_GET_DEVICE_INTERFACE_NAME, true);
    if monitors.is_empty() {
        // Some Intel/AMD eDP, virtual, or Basic Display drivers omit interface
        // IDs or DISPLAY_DEVICE_ACTIVE on the monitor entry. Fall back to the
        // standard monitor device ID, then the primary GDI device name.
        monitors = collect_monitor_ids(name, 0, false);
    }
    if monitors.is_empty() {
        let fallback = utf16_z_to_string(name);
        if !fallback.is_empty() {
            monitors.push(fallback);
        }
    }
    // Clone displays can share a source; changing that set invalidates recovery.
    monitors.sort();
    monitors
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

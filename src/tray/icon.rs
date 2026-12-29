//! Which v the tray shows: narrow and neutral while native, wide and orange
//! while stretched, drawn for the taskbar's color and scale.

use anyhow::Result;
use tray_icon::Icon as TrayPicture;
use windows::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::USER_DEFAULT_SCREEN_DPI,
    },
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

use crate::icons::{self, Icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Picture {
    icon: Icon,
    size: i32,
}

impl Picture {
    /// The right one for the taskbar as it is now.
    pub(super) fn now(stretched: bool) -> Self {
        Self {
            icon: match (stretched, taskbar_is_light()) {
                (false, false) => Icon::TrayNativeOnDark,
                (false, true) => Icon::TrayNativeOnLight,
                (true, false) => Icon::TrayStretchedOnDark,
                (true, true) => Icon::TrayStretchedOnLight,
            },
            size: icons::small_size(taskbar_dpi()),
        }
    }

    pub(super) fn load(self) -> Result<TrayPicture> {
        let handle = self.icon.load(self.size)?;
        // The tray icon owns the handle from here on and destroys it.
        Ok(TrayPicture::from_handle(handle.0 as isize))
    }
}

/// The taskbar has its own light/dark setting, apart from the one for apps.
fn taskbar_is_light() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("SystemUsesLightTheme"))
        // Windows versions without the setting have a dark taskbar.
        .is_ok_and(|light| light != 0)
}

/// Tray icons live on the primary monitor's taskbar.
fn taskbar_dpi() -> u32 {
    let (mut dpi, mut same) = (USER_DEFAULT_SCREEN_DPI, 0);
    // SAFETY: both outputs are writable for the call. If it fails, `dpi` keeps
    // the value for 100 %.
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    }
    dpi
}

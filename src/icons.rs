//! The icons inside the executable, at the exact size Windows asks for.

use anyhow::{Context, Result};
use windows::{
    Win32::{
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::LoadIconWithScaleDown,
            HiDpi::GetSystemMetricsForDpi,
            WindowsAndMessaging::{HICON, SM_CXICON, SM_CXSMICON},
        },
    },
    core::PCWSTR,
};

/// The numbers are the ones in `assets/vstretch.rc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// The orange tile, the only icon with color while the screen is native.
    App = 1,
    TrayNativeOnDark = 2,
    TrayNativeOnLight = 3,
    TrayStretchedOnDark = 4,
    TrayStretchedOnLight = 5,
    WindowOnDark = 6,
    WindowOnLight = 7,
}

impl Icon {
    /// Reads the icon from the executable. The caller owns the handle and has to
    /// destroy it.
    pub fn load(self, size: i32) -> Result<HICON> {
        // SAFETY: the module is this executable, which stays loaded, and a small
        // number is a valid resource name. A size that is missing comes from the
        // next larger one.
        unsafe {
            let module = GetModuleHandleW(None).context("find vstretch's own icons")?;
            LoadIconWithScaleDown(
                Some(module.into()),
                PCWSTR(self as usize as *const u16),
                size,
                size,
            )
        }
        .with_context(|| format!("load the {self:?} icon at {size} px"))
    }
}

/// The size of tray and title bar icons: 16 px at 96 DPI, 20 at 120, 24 at 144.
pub fn small_size(dpi: u32) -> i32 {
    // SAFETY: takes and returns plain numbers.
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) }
}

/// The size of taskbar icons: 32 px at 96 DPI.
pub fn large_size(dpi: u32) -> i32 {
    // SAFETY: takes and returns plain numbers.
    unsafe { GetSystemMetricsForDpi(SM_CXICON, dpi) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The width of every picture in an `.ico` file.
    fn widths(file: &[u8]) -> Vec<u32> {
        let count = u16::from_le_bytes([file[4], file[5]]);
        (0..usize::from(count))
            .map(|index| match file[6 + 16 * index] {
                0 => 256,
                width => width.into(),
            })
            .collect()
    }

    #[test]
    fn small_icons_have_every_size_windows_asks_for() {
        let files: [(&str, &[u8]); 6] = [
            (
                "tray native on dark",
                include_bytes!("../assets/tray-native-on-dark.ico"),
            ),
            (
                "tray native on light",
                include_bytes!("../assets/tray-native-on-light.ico"),
            ),
            (
                "tray stretched on dark",
                include_bytes!("../assets/tray-stretched-on-dark.ico"),
            ),
            (
                "tray stretched on light",
                include_bytes!("../assets/tray-stretched-on-light.ico"),
            ),
            (
                "window on dark",
                include_bytes!("../assets/window-on-dark.ico"),
            ),
            (
                "window on light",
                include_bytes!("../assets/window-on-light.ico"),
            ),
        ];
        for (name, file) in files {
            let widths = widths(file);
            // 100 % to 300 %. Anything else would be scaled and look soft.
            for dpi in [96, 120, 144, 168, 192, 216, 240, 288] {
                let size = small_size(dpi) as u32;
                assert!(widths.contains(&size), "{name} has no {size} px picture");
            }
        }
    }

    #[test]
    fn app_icon_has_the_sizes_of_explorer_and_the_taskbar() {
        let widths = widths(include_bytes!("../assets/app-icon.ico"));
        for size in [16, 20, 24, 32, 48, 64, 256] {
            assert!(widths.contains(&size), "app icon has no {size} px picture");
        }
    }
}

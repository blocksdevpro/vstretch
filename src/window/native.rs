//! The parts of the settings window that belong to Windows: its place and its
//! icons.
//!
//! Most calls here make Windows call back into GPUI at once. They are only safe
//! while GPUI isn't updating anything, so nothing that moves or shows the window
//! may run inside `cx.update`.

use std::mem::size_of;

use anyhow::{Result, bail};
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
        MonitorFromPoint, MonitorFromRect, MonitorFromWindow,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            DestroyIcon, GetWindowRect, HICON, ICON_BIG, ICON_SMALL, IsIconic, IsWindow,
            IsWindowVisible, IsZoomed, SM_CXBORDER, SM_CXPADDEDBORDER, SM_CXSIZEFRAME,
            SPI_GETCLIENTAREAANIMATION, SW_RESTORE, SW_SHOWMAXIMIZED, SW_SHOWNORMAL,
            SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetWindowPos,
            ShowWindow, SystemParametersInfoW, USER_DEFAULT_SCREEN_DPI, WM_SETICON,
        },
    },
};

use super::spot::{Area, Screen};
use crate::icons::{self, Icon};

#[derive(Clone, Copy)]
pub struct NativeWindow(HWND);

impl NativeWindow {
    pub fn of(window: &Window) -> Result<Self> {
        // GPUI has a method of the same name that returns something else.
        match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => Ok(Self(HWND(handle.hwnd.get() as *mut _))),
            _ => bail!("the settings window has no Windows handle"),
        }
    }

    pub fn screen(self) -> Option<Screen> {
        // SAFETY: a window that is gone gives the nearest monitor instead.
        screen(unsafe { MonitorFromWindow(self.0, MONITOR_DEFAULTTONEAREST) })
    }

    pub fn is_minimized(self) -> bool {
        // SAFETY: reads a window state. A window that is gone is not minimized.
        unsafe { IsIconic(self.0) }.as_bool()
    }

    pub fn is_maximized(self) -> bool {
        // SAFETY: reads a window state. A window that is gone is not maximized.
        unsafe { IsZoomed(self.0) }.as_bool()
    }

    /// The window's visible edges.
    pub fn area(self, screen: Screen) -> Option<Area> {
        let mut rect = RECT::default();
        // SAFETY: `rect` is writable for the call.
        unsafe { GetWindowRect(self.0, &mut rect) }.ok()?;
        let border = invisible_border(screen.dpi);
        Some(Area {
            left: rect.left + border,
            top: rect.top,
            width: rect.right - rect.left - 2 * border,
            height: rect.bottom - rect.top - border,
        })
    }

    pub fn place(self, area: Area, screen: Screen) {
        let border = invisible_border(screen.dpi);
        // Moving to a monitor with another scale makes Windows resize the window
        // on the way, so a second call may be needed.
        for _ in 0..2 {
            if self.area(screen) == Some(area) {
                return;
            }
            // SAFETY: moves this thread's own window. One that is gone is an error.
            let _ = unsafe {
                SetWindowPos(
                    self.0,
                    None,
                    area.left - border,
                    area.top,
                    area.width + 2 * border,
                    area.height + border,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
        }
    }

    /// Shows the window for the first time. GPUI draws its first frame before
    /// Windows puts the window on the screen, so nothing flashes.
    pub fn show(self, maximized: bool) {
        let command = if maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNORMAL
        };
        // SAFETY: shows this thread's own window.
        unsafe {
            let _ = ShowWindow(self.0, command);
            // Windows lets whoever started the process decide how its first
            // window opens, even hidden. The person who clicked wants to see it.
            if !IsWindowVisible(self.0).as_bool() || IsIconic(self.0).as_bool() {
                let _ = ShowWindow(self.0, SW_RESTORE);
            }
        }
        self.bring_to_front();
    }

    pub fn bring_to_front(self) {
        // GPUI's own way presses Alt to get past Windows' focus rules, which a
        // game would notice. A click on the tray or a second launch already gives
        // this process the right to come forward.
        // SAFETY: both act on this thread's own window.
        unsafe {
            if IsIconic(self.0).as_bool() {
                let _ = ShowWindow(self.0, SW_RESTORE);
            }
            let _ = SetForegroundWindow(self.0);
        }
    }

    fn set_icon(self, kind: u32, icon: &OwnedIcon) {
        // SAFETY: the window only borrows the icon, which its owner keeps until
        // the window has another one or is gone.
        unsafe {
            SendMessageW(
                self.0,
                WM_SETICON,
                Some(WPARAM(kind as usize)),
                Some(LPARAM(icon.0.0 as isize)),
            )
        };
    }

    /// Drops the borrowed icons before `WindowIcons` destroys them, in case
    /// Windows hasn't finished destroying the window yet.
    pub fn clear_icons(self) {
        // SAFETY: only clears icon pointers on a still-valid window on this thread.
        unsafe {
            if !IsWindow(Some(self.0)).as_bool() {
                return;
            }
            for kind in [ICON_SMALL, ICON_BIG] {
                SendMessageW(
                    self.0,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(0)),
                );
            }
        }
    }
}

/// Keeps the window's icons alive while it uses them.
pub struct WindowIcons {
    dark: bool,
    dpi: u32,
    _small: OwnedIcon,
    _large: OwnedIcon,
}

impl WindowIcons {
    /// The neutral v for the small places, such as the taskbar's preview, and the
    /// orange tile for the taskbar itself.
    pub fn set(window: NativeWindow, dark: bool, dpi: u32) -> Result<Self> {
        let small = if dark {
            Icon::WindowOnDark
        } else {
            Icon::WindowOnLight
        };
        let small = OwnedIcon(small.load(icons::small_size(dpi))?);
        let large = OwnedIcon(Icon::App.load(icons::large_size(dpi))?);
        window.set_icon(ICON_SMALL, &small);
        window.set_icon(ICON_BIG, &large);
        Ok(Self {
            dark,
            dpi,
            _small: small,
            _large: large,
        })
    }

    pub fn fit(&self, dark: bool, dpi: u32) -> bool {
        self.dark == dark && self.dpi == dpi
    }
}

struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        // SAFETY: `Icon::load` made the handle for this owner alone.
        let _ = unsafe { DestroyIcon(self.0) };
    }
}

/// The monitor that has the tray.
pub fn tray_screen() -> Option<Screen> {
    // SAFETY: plain values in and out.
    screen(unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) })
}

/// The monitor that has most of `area`, or the nearest one.
pub fn screen_with(area: Area) -> Option<Screen> {
    let rect = RECT {
        left: area.left,
        top: area.top,
        right: area.left + area.width,
        bottom: area.top + area.height,
    };
    // SAFETY: `rect` outlives the call.
    screen(unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) })
}

fn screen(monitor: HMONITOR) -> Option<Screen> {
    if monitor.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dpi, mut same) = (USER_DEFAULT_SCREEN_DPI, 0);
    // SAFETY: the outputs are writable for the calls, and cbSize is set.
    let ok = unsafe {
        let ok = GetMonitorInfoW(monitor, &mut info).as_bool();
        if ok {
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        }
        ok
    };
    if !ok {
        return None;
    }
    let work = info.rcWork;
    let (width, height) = (work.right - work.left, work.bottom - work.top);
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(Screen {
        monitor: monitor.0 as isize,
        work: Area {
            left: work.left,
            top: work.top,
            width,
            height,
        },
        dpi: if dpi == 0 {
            USER_DEFAULT_SCREEN_DPI
        } else {
            dpi
        },
    })
}

/// The visible size of a window with this much room for content.
pub fn outer_size((width, height): (f32, f32), dpi: u32) -> (i32, i32) {
    let scale = dpi as f32 / USER_DEFAULT_SCREEN_DPI as f32;
    // SAFETY: takes and returns plain numbers.
    let outline = unsafe { GetSystemMetricsForDpi(SM_CXBORDER, dpi) };
    // The title bar is part of the content, so there is no outline above it.
    (
        (width * scale).round() as i32 + 2 * outline,
        (height * scale).round() as i32 + outline,
    )
}

/// Windows counts a strip left, right and below as part of the window, for
/// resizing. Only one pixel of it, the outline, can be seen.
fn invisible_border(dpi: u32) -> i32 {
    // SAFETY: takes and returns plain numbers.
    unsafe {
        GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
            - GetSystemMetricsForDpi(SM_CXBORDER, dpi)
    }
}

/// Settings > Accessibility > Visual effects > Animation effects.
pub fn animations_enabled() -> bool {
    let mut enabled = windows::core::BOOL(1);
    // SAFETY: this setting is a BOOL, writable for the call. If reading fails,
    // `enabled` keeps Windows' default.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            Default::default(),
        )
    };
    enabled.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_outline_comes_on_top_of_the_content() {
        assert_eq!(outer_size((780., 492.), 96), (780 + 2, 492 + 1));
    }
}

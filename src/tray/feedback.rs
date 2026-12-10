//! Native Windows launch feedback: tray notifications and opening the tray menu.

use std::mem;

use tray_icon::{TrayIcon, menu::ContextMenu};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, WPARAM},
    UI::{
        Shell::{
            NIF_INFO, NIIF_INFO, NIIF_NOSOUND, NIM_MODIFY, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
            Shell_NotifyIconGetRect, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            GetCursorPos, HMENU, PostMessageW, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
            TPM_RIGHTBUTTON, TrackPopupMenu, WM_NULL,
        },
    },
};

use super::menu::TrayMenu;
use crate::config::{Config, hotkey};

/// Finds the Shell `uID` registered by `tray-icon` for `hwnd`.
fn tray_uid(hwnd: HWND) -> Option<u32> {
    for uid in 1..=16u32 {
        let identifier = NOTIFYICONIDENTIFIER {
            cbSize: mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: uid,
            ..Default::default()
        };
        // SAFETY: cbSize describes the initialized identifier; Shell writes the rect.
        if unsafe { Shell_NotifyIconGetRect(&identifier) }.is_ok() {
            return Some(uid);
        }
    }
    None
}

fn write_utf16_truncated<const N: usize>(target: &mut [u16; N], text: &str) {
    let mut i = 0;
    for unit in text.encode_utf16() {
        if i + 1 >= N {
            break;
        }
        target[i] = unit;
        i += 1;
    }
    target[i] = 0;
}

/// Shows a silent, non-blocking native Windows tray notification anchored to
/// Vstretch's own tray icon. Best-effort: ignored if Windows suppresses toasts.
pub(super) fn show_notification(icon: &TrayIcon, title: &str, body: &str) {
    let hwnd = HWND(icon.window_handle());
    let Some(uid) = tray_uid(hwnd) else {
        return;
    };
    let mut nid = NOTIFYICONDATAW {
        cbSize: mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: uid,
        uFlags: NIF_INFO,
        dwInfoFlags: NIIF_INFO | NIIF_NOSOUND,
        ..Default::default()
    };
    write_utf16_truncated(&mut nid.szInfoTitle, title);
    write_utf16_truncated(&mut nid.szInfo, body);
    // SAFETY: cbSize describes the initialized NOTIFYICONDATAW buffer.
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
}

/// Opens the native Vstretch tray menu at the tray icon (or cursor fallback),
/// so double-clicking `vstretch.exe` or its shortcut always gives visible feedback
/// even when Windows Do Not Disturb / Focus Assist hides notifications.
pub(super) fn show_menu(icon: &TrayIcon, menu: &TrayMenu) {
    let hwnd = HWND(icon.window_handle());
    let (x, y) = if let Some(rect) = icon.rect() {
        (rect.position.x as i32, rect.position.y as i32)
    } else {
        let mut cursor = POINT::default();
        // SAFETY: cursor points to a writable POINT.
        if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
            (cursor.x, cursor.y)
        } else {
            (0, 0)
        }
    };
    let hmenu = HMENU(menu.root.hpopupmenu() as _);
    // SAFETY: hwnd owns the tray window and hmenu is a valid popup menu owned by TrayMenu.
    unsafe {
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            hmenu,
            TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_RIGHTBUTTON,
            x,
            y,
            None,
            hwnd,
            None,
        );
        // Shell docs recommend posting a benign message after TrackPopupMenu so
        // focus/task switching finalizes cleanly.
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    }
}

/// Builds the startup notification body mentioning the active hotkey when enabled.
pub(super) fn launch_body(config: &Config) -> String {
    if config.hotkey_enabled
        && !config.hotkey.trim().is_empty()
        && let Ok(combo) = hotkey::canonical(&config.hotkey)
    {
        return format!(
            "Find Vstretch in your system tray (^ beside the clock), or press {combo} to toggle."
        );
    }
    "Find Vstretch in your system tray (^ beside the clock) to switch Native ↔ Stretch.".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_utf16_truncated_nul_terminates_and_respects_capacity() {
        let mut buf = [0xFFFFu16; 6];
        write_utf16_truncated(&mut buf, "Vstretch");
        assert_eq!(buf[5], 0);
        assert_eq!(String::from_utf16_lossy(&buf[..5]), "Vstre");

        let mut exact = [0xFFFFu16; 8];
        write_utf16_truncated(&mut exact, "Hi");
        assert_eq!(&exact[..3], &[b'H' as u16, b'i' as u16, 0]);
    }

    #[test]
    fn launch_body_mentions_configured_hotkey_when_enabled() {
        let default_cfg = Config::default();
        let body = launch_body(&default_cfg);
        assert!(body.contains("Ctrl+Alt+S"), "{body}");
        assert!(body.contains("system tray"), "{body}");

        let disabled = Config {
            hotkey_enabled: false,
            ..Config::default()
        };
        let body_disabled = launch_body(&disabled);
        assert!(!body_disabled.contains("Ctrl+Alt+S"), "{body_disabled}");
        assert!(body_disabled.contains("system tray"), "{body_disabled}");
    }
}

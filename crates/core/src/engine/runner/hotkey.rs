//! Holds the global hotkey for the engine's window.

use anyhow::{Context, Result};
use windows::Win32::{
    Foundation::HWND,
    UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    },
};

use crate::engine::logic::Keys;

/// The engine's window has only this one hotkey.
const HOTKEY_ID: i32 = 1;

pub(super) struct Hotkey {
    window: HWND,
    held: Option<Keys>,
}

impl Hotkey {
    /// Drop it before `window`, on the same thread.
    pub(super) fn new(window: HWND) -> Self {
        Self { window, held: None }
    }

    /// Holds `keys` instead of the old ones, or nothing after an error.
    pub(super) fn set(&mut self, keys: Option<Keys>) -> Result<()> {
        if keys == self.held {
            return Ok(());
        }
        self.release();
        let Some((modifiers, key)) = keys else {
            return Ok(());
        };
        // Holding the keys down must not flip the screen again and again.
        let modifiers = HOT_KEY_MODIFIERS(modifiers) | MOD_NOREPEAT;
        // SAFETY: the window belongs to this thread and outlives this value.
        unsafe { RegisterHotKey(Some(self.window), HOTKEY_ID, modifiers, key) }
            .context("Windows didn't give out the hotkey")?;
        self.held = keys;
        Ok(())
    }

    fn release(&mut self) {
        if self.held.take().is_some() {
            // SAFETY: paired with the registration above, on the same thread.
            let _ = unsafe { UnregisterHotKey(Some(self.window), HOTKEY_ID) };
        }
    }
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::super::window::Window;
    use super::*;
    use crate::config::hotkey;

    #[test]
    fn taken_keys_are_refused_and_free_once_released() {
        let window = Window::open().unwrap();
        let mut first = Hotkey::new(window.handle());
        // Nobody has this key, so the test can't get in anyone's way.
        let keys = hotkey::parse("Ctrl+Alt+Shift+F23").unwrap();
        first.set(Some(keys)).unwrap();
        first.set(Some(keys)).unwrap();

        let other = Window::open().unwrap();
        let mut second = Hotkey::new(other.handle());
        assert!(second.set(Some(keys)).is_err());
        assert_eq!(second.held, None);

        first.set(None).unwrap();
        second.set(Some(keys)).unwrap();
        drop(second);
        first.set(Some(keys)).unwrap();
    }
}

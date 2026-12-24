//! Listens for a new hotkey and turns the keys into the text the engine reads.
//!
//! The engine lets go of the current hotkey while this listens, so pressing it
//! arrives here instead of switching the screen. However listening ends, the
//! engine is told, or the hotkey would stay dead.

use std::{mem, time::Duration};

use gpui::{Context, Keystroke, Subscription, Task, Window};
use vstretch_core::{
    config::hotkey,
    engine::{Command, Handle},
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};

use crate::SettingsView;

/// How long new keys stay on the button before the snapshot has to agree. The
/// engine saves first, and the old keys would flash up in between.
const ANSWER_TIME: Duration = Duration::from_millis(500);

#[derive(Default)]
pub enum Recorder {
    #[default]
    Idle,
    Listening {
        needs_modifier: bool,
        _keys: Subscription,
    },
    /// Waits for the key to come up. Registering a hotkey that is still held
    /// down could switch the screen right away.
    Chosen { hotkey: String, _keys: Subscription },
    /// Sent to the engine, which hasn't answered yet.
    Asked { hotkey: String, _wait: Task<()> },
}

impl Recorder {
    pub fn is_listening(&self) -> bool {
        matches!(self, Self::Listening { .. })
    }

    pub fn needs_modifier(&self) -> bool {
        matches!(
            self,
            Self::Listening {
                needs_modifier: true,
                ..
            }
        )
    }

    /// New keys the snapshot doesn't know about yet.
    pub fn new_hotkey(&self) -> Option<&str> {
        match self {
            Self::Chosen { hotkey, .. } | Self::Asked { hotkey, .. } => Some(hotkey),
            Self::Idle | Self::Listening { .. } => None,
        }
    }

    /// Stops listening and tells the engine, whatever the reason. Returns the
    /// new keys if any were chosen.
    pub fn stop(&mut self, engine: &Handle) -> Option<String> {
        if !matches!(self, Self::Listening { .. } | Self::Chosen { .. }) {
            return None;
        }
        engine.send(Command::RecordHotkey(false));
        match mem::take(self) {
            Self::Chosen { hotkey, .. } => {
                engine.send(Command::Hotkey(hotkey.clone()));
                Some(hotkey)
            }
            _ => None,
        }
    }
}

impl SettingsView {
    /// Starts listening for a new hotkey, on the Hotkeys page.
    pub fn record_hotkey(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recorder.is_listening() {
            return;
        }
        self.stop_recording(cx);
        self.engine(cx).send(Command::RecordHotkey(true));
        let view = cx.weak_entity();
        let this_window = window.window_handle();
        // Ahead of every shortcut and every control, so Tab, Space, Enter, F10
        // and Alt+Space reach this and nothing else. Windows never sees them
        // either, which keeps the window's own menu shut.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() == this_window
                && view
                    .update(cx, |view, cx| view.record_key(&event.keystroke, cx))
                    .is_ok()
            {
                cx.stop_propagation();
            }
        });
        self.recorder = Recorder::Listening {
            needs_modifier: false,
            _keys: keys,
        };
        cx.notify();
    }

    fn record_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        // Once chosen, the same key may still repeat.
        let Recorder::Listening { needs_modifier, .. } = &mut self.recorder else {
            return;
        };
        match Press::read(keystroke, Held::now()) {
            Press::Ignored => return,
            Press::Cancel => self.stop_recording(cx),
            Press::NeedsModifier => *needs_modifier = true,
            Press::Hotkey(hotkey) => {
                if let Recorder::Listening { _keys, .. } = mem::take(&mut self.recorder) {
                    self.recorder = Recorder::Chosen { hotkey, _keys };
                }
            }
        }
        cx.notify();
    }

    /// A key came up anywhere in the window.
    pub(crate) fn key_released(&mut self, cx: &mut Context<Self>) {
        if matches!(self.recorder, Recorder::Chosen { .. }) {
            self.stop_recording(cx);
        }
    }

    pub(crate) fn stop_recording(&mut self, cx: &mut Context<Self>) {
        let engine = self.engine(cx);
        if let Some(hotkey) = self.recorder.stop(&engine) {
            let wait = cx.spawn(async move |view, cx| {
                cx.background_executor().timer(ANSWER_TIME).await;
                view.update(cx, |view, cx| {
                    view.recorder = Recorder::Idle;
                    cx.notify();
                })
                .ok();
            });
            self.recorder = Recorder::Asked {
                hotkey,
                _wait: wait,
            };
        }
        cx.notify();
    }
}

/// What one key press means while listening.
#[derive(Debug, PartialEq, Eq)]
enum Press {
    Cancel,
    /// A key vstretch can use, but not alone: it would be gone everywhere else.
    NeedsModifier,
    Hotkey(String),
    /// A modifier alone, or a key that can't be a hotkey.
    Ignored,
}

/// Number keys that are down. GPUI names a key by what it types, so Shift+1 is
/// "!" and the plain key on a French keyboard is "&", while the 1 on the number
/// pad is "1" too. Windows registers the key itself.
#[derive(Clone, Copy, Default)]
struct Held {
    digit: Option<char>,
    shift: bool,
}

impl Held {
    fn now() -> Self {
        let is_down = |key: u16| {
            // SAFETY: takes a key code and only reads this thread's keyboard state.
            unsafe { GetKeyState(i32::from(key)) < 0 }
        };
        Self {
            digit: ('0'..='9').find(|&digit| is_down(digit as u16)),
            shift: is_down(VK_SHIFT.0),
        }
    }
}

impl Press {
    fn read(keystroke: &Keystroke, held: Held) -> Self {
        let modifiers = keystroke.modifiers;
        let mut key = keystroke.key.clone();
        let mut shift = modifiers.shift;
        let mut letters = key.chars();
        if let (Some(typed), None) = (letters.next(), letters.next())
            && !typed.is_ascii_alphabetic()
        {
            let Some(digit) = held.digit else {
                return Self::Ignored;
            };
            key = digit.into();
            // GPUI has used Shift up to get from "1" to "!".
            shift |= held.shift;
        }

        let names: Vec<&str> = [
            (modifiers.control, "Ctrl"),
            (modifiers.alt, "Alt"),
            (shift, "Shift"),
            (modifiers.platform, "Win"),
        ]
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
        .collect();

        if key == "escape" && names.is_empty() {
            return Self::Cancel;
        }
        // The engine's own rules decide which keys there are.
        if hotkey::parse(&format!("Ctrl+{key}")).is_err() {
            return Self::Ignored;
        }
        if names.is_empty() {
            return Self::NeedsModifier;
        }
        match hotkey::canonical(&format!("{}+{key}", names.join("+"))) {
            Ok(hotkey) => Self::Hotkey(hotkey),
            Err(_) => Self::Ignored,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(keys: &'static str) -> Press {
        Press::read(&Keystroke::parse(keys).unwrap(), Held::default())
    }

    fn hotkey(text: &str) -> Press {
        Press::Hotkey(text.into())
    }

    #[test]
    fn keys_become_the_text_the_engine_reads() {
        for (keys, text) in [
            ("ctrl-alt-s", "Ctrl+Alt+S"),
            ("alt-space", "Alt+Space"),
            ("alt-f10", "Alt+F10"),
            ("shift-f10", "Shift+F10"),
            ("ctrl-shift-tab", "Ctrl+Shift+Tab"),
            ("ctrl-enter", "Ctrl+Enter"),
            ("ctrl-backspace", "Ctrl+Backspace"),
            ("alt-pageup", "Alt+PageUp"),
            ("ctrl-alt-escape", "Ctrl+Alt+Esc"),
            ("ctrl-alt-shift-win-f24", "Ctrl+Alt+Shift+Win+F24"),
        ] {
            assert_eq!(press(keys), hotkey(text), "{keys}");
        }
    }

    #[test]
    fn a_key_alone_asks_for_a_modifier() {
        for keys in ["s", "f10", "space", "enter", "tab", "up"] {
            assert_eq!(press(keys), Press::NeedsModifier, "{keys}");
        }
        assert_eq!(press("escape"), Press::Cancel);
    }

    #[test]
    fn everything_else_is_ignored() {
        for keys in [
            "shift",
            "alt",
            "control",
            "ctrl-;",
            "ctrl-é",
            "menu",
            "ctrl-back",
        ] {
            assert_eq!(press(keys), Press::Ignored, "{keys}");
        }
    }

    #[test]
    fn number_keys_count_as_the_key_and_not_what_they_type() {
        let read = |key: &str, digit, shift| {
            let keystroke = Keystroke {
                modifiers: gpui::Modifiers::control(),
                key: key.into(),
                key_char: None,
            };
            Press::read(&keystroke, Held { digit, shift })
        };
        assert_eq!(read("1", Some('1'), false), hotkey("Ctrl+1"));
        assert_eq!(read("!", Some('1'), true), hotkey("Ctrl+Shift+1"));
        // French: plain "&", and "1" with Shift.
        assert_eq!(read("&", Some('1'), false), hotkey("Ctrl+1"));
        assert_eq!(read("1", Some('1'), true), hotkey("Ctrl+Shift+1"));
        // The number pad has keys of its own, which can't be hotkeys.
        assert_eq!(read("1", None, false), Press::Ignored);
    }
}

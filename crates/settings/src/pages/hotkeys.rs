//! Hotkeys: the keys that stretch or go native from anywhere.

use gpui::{Context, div, prelude::*, px};
use vstretch_core::{
    config::hotkey::{self, DEFAULT_HOTKEY},
    engine::{Command, HotkeyProblem, Snapshot},
};
use vstretch_ui::{Button, Card, LinkButton, Page, PageHeader, Row, Switch};

use super::PageName;
use crate::{SettingsView, recorder::Recorder};

/// Wide enough that the button doesn't shrink when it starts to listen.
const LISTENING_WIDTH: f32 = 128.;

impl SettingsView {
    pub(super) fn hotkeys_page(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Page {
        let title = PageName::Hotkeys.title();
        let use_hotkey = "Use a hotkey";
        let on = snapshot.config.hotkey_enabled;
        Page::new(title).child(PageHeader::new(title)).child(
            Card::new()
                .child(
                    Row::new(use_hotkey)
                        .detail("Works everywhere, even in a game.")
                        .child(
                            Switch::new("use-hotkey", use_hotkey, on)
                                .on_change(self.sends(Command::UseHotkey, cx)),
                        ),
                )
                .child(self.keys_row(snapshot, on, cx)),
        )
    }

    fn keys_row(&self, snapshot: &Snapshot, on: bool, cx: &mut Context<Self>) -> Row {
        let listening = self.recorder.is_listening();
        let keys = self
            .recorder
            .new_hotkey()
            .map(str::to_owned)
            .or_else(|| hotkey::canonical(&snapshot.config.hotkey).ok());
        let is_default = keys.as_deref() == Some(DEFAULT_HOTKEY);
        // Empty or unreadable in the settings file.
        let keys = keys.unwrap_or("Not set".into());

        let mut button = if listening {
            Button::new("keys", "Press the keys…")
                .listening(true)
                .min_width(px(LISTENING_WIDTH))
        } else {
            let spoken = format!("Change hotkey, now {keys}");
            Button::new("keys", keys).aria_label(spoken)
        };
        if on {
            button = button.on_click(cx.listener(|view, _, window, cx| {
                if view.recorder.is_listening() {
                    view.stop_recording(cx);
                } else {
                    view.record_hotkey(window, cx);
                }
            }));
        }
        let mut row = Row::new("Stretch or go native")
            .detail(keys_detail(&self.recorder, snapshot.hotkey_problem))
            .dimmed(!on);
        if !is_default && !listening {
            let mut reset = LinkButton::new("reset-keys", "Reset");
            if on {
                reset = reset.on_click(cx.listener(|view, _, _, cx| {
                    view.recorder = Recorder::Idle;
                    view.engine(cx).send(Command::Hotkey(DEFAULT_HOTKEY.into()));
                    cx.notify();
                }));
            }
            row = row.child(reset);
        }
        row.child(
            div()
                .when(listening, |this| {
                    this.on_mouse_down_out(cx.listener(|view, _, _, cx| view.stop_recording(cx)))
                })
                .child(button),
        )
    }
}

fn keys_detail(recorder: &Recorder, problem: Option<HotkeyProblem>) -> &'static str {
    if recorder.needs_modifier() {
        "Add Ctrl, Alt, Shift or Win."
    } else if recorder.is_listening() {
        "Esc cancels."
    } else if problem == Some(HotkeyProblem::Taken) {
        "Another app already uses these keys."
    } else {
        "Click the keys to change them."
    }
}

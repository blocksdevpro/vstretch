//! The Stretch switch, and the line that says what the screen shows.

use std::time::Duration;

use gpui::{Context, FontWeight, IntoElement, Task, div, prelude::*, px};
use vstretch_core::engine::{Command, Control, Snapshot, Target};
use vstretch_ui::{ActiveTheme, FadeText, Hint, StretchSwitch, motion, theme::CAPTION};

use crate::SettingsView;

/// A change that takes longer than this says so, or the window looks stuck.
const SLOW: Duration = Duration::from_secs(1);

/// The screen is changing, and nobody knows yet how that goes.
pub struct Switching {
    /// What the line said before. It says so until the screen has changed.
    line: String,
    _slow: Task<()>,
}

/// Where the switch is: where the screen is going, or else where it is. A change
/// that is refused ends without `stretched` having moved, and so it goes back.
pub fn is_on(snapshot: &Snapshot) -> bool {
    match snapshot.switching {
        Some(target) => target == Target::Stretch,
        None => snapshot.stretched,
    }
}

pub fn status(
    snapshot: &Snapshot,
    line: String,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .p_2()
        .child(
            div()
                .h(px(20.))
                .flex()
                .items_center()
                .font_weight(FontWeight::MEDIUM)
                // The word belongs to the switch, as a label does to its field.
                .child(
                    div()
                        .id("stretch-label")
                        .flex_1()
                        .child("Stretch")
                        .on_click(cx.listener(|view, _, _, cx| view.flip(cx))),
                )
                .child(
                    StretchSwitch::new("stretch", is_on(snapshot))
                        .hint(hint(snapshot))
                        .on_click(cx.processor(|view, (), _, cx| view.flip(cx))),
                ),
        )
        .child(
            div()
                .mt(px(2.))
                .text_size(CAPTION.0)
                .line_height(CAPTION.1)
                .text_color(if snapshot.notice.is_some() {
                    theme.text
                } else {
                    theme.faint
                })
                .child(FadeText::new("status", line)),
        )
}

/// What the switch does next, and the hotkey for it if that works.
fn hint(snapshot: &Snapshot) -> Hint {
    let hint = if is_on(snapshot) {
        Hint::new("Go native")
    } else {
        Hint::new(format!("Stretch to {}", snapshot.stretch_size()))
    };
    let config = &snapshot.config;
    if config.hotkey_enabled
        && snapshot.hotkey_problem.is_none()
        && let Ok(keys) = vstretch_core::config::hotkey::canonical(&config.hotkey)
        && !keys.is_empty()
    {
        hint.keys(keys)
    } else {
        hint
    }
}

impl SettingsView {
    /// The line under the switch.
    pub(crate) fn status_line(&self, snapshot: &Snapshot) -> String {
        match &self.switching {
            Some(switching) => switching.line.clone(),
            None => snapshot.status(),
        }
    }

    /// Holds the line while the screen changes, so that it changes only once.
    pub(crate) fn follow_switching(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        if snapshot.switching.is_none() {
            self.switching = None;
        } else if self.switching.is_none() {
            let slow = cx.spawn(async move |view, cx| {
                cx.background_executor().timer(SLOW).await;
                view.update(cx, |view, cx| {
                    if let Some(switching) = &mut view.switching {
                        switching.line = "Switching…".into();
                        cx.notify();
                    }
                })
                .ok();
            });
            self.switching = Some(Switching {
                line: snapshot.status(),
                _slow: slow,
            });
        }
    }

    fn flip(&mut self, cx: &mut Context<Self>) {
        if self.snapshot(cx).switching.is_none() {
            self.engine(cx).send(Command::Flip {
                delay: motion::BEFORE_SCREEN_CHANGE,
                by: Control::Window,
            });
        }
    }
}

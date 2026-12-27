//! Asks whether a new size looks right, while it is on screen.

use std::time::Duration;

use gpui::{Context, Entity, SharedString, Task, div, prelude::*, px};
use vstretch_core::engine::{Command, Trial};
use vstretch_ui::{ActiveTheme, Button, Dialog, theme::CAPTION};

use crate::Model;

const SECOND: Duration = Duration::from_secs(1);

/// No answer is a no, and the engine takes care of that. This only counts down.
pub struct KeepDialog {
    model: Entity<Model>,
    pub trial: Trial,
    _countdown: Task<()>,
}

impl KeepDialog {
    pub fn new(model: Entity<Model>, trial: Trial, cx: &mut Context<Self>) -> Self {
        let countdown = cx.spawn(async move |dialog, cx| {
            loop {
                // Up to the moment when one second less is left.
                let left = trial
                    .ends
                    .saturating_duration_since(cx.background_executor().now());
                if left.is_zero() {
                    return;
                }
                let part = Duration::from_nanos(left.subsec_nanos().into());
                let next = if part.is_zero() { SECOND } else { part };
                cx.background_executor().timer(next).await;
                if dialog.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        Self {
            model,
            trial,
            _countdown: countdown,
        }
    }

    pub(crate) fn text(&self, cx: &Context<Self>) -> SharedString {
        let now = cx.background_executor().now();
        let left = self.trial.ends.saturating_duration_since(now);
        let seconds = left.as_nanos().div_ceil(1_000_000_000);
        if seconds == 0 {
            return "Keep it if the picture fills your screen. Going back…".into();
        }
        let unit = if seconds == 1 { "second" } else { "seconds" };
        format!("Keep it if the picture fills your screen. It goes back in {seconds} {unit}.")
            .into()
    }

    fn answer(&self, keep: bool, cx: &Context<Self>) {
        let engine = &self.model.read(cx).engine;
        engine.send(Command::KeepSize(keep));
    }
}

impl Render for KeepDialog {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        Dialog::new("keep-size", format!("Keep {}?", self.trial.size))
            .on_dismiss(cx.processor(|dialog, (), _, cx| dialog.answer(false, cx)))
            .child(
                div()
                    .mb(px(18.))
                    .min_h(px(36.))
                    .text_size(CAPTION.0)
                    .line_height(CAPTION.1)
                    .text_color(theme.muted)
                    .child(self.text(cx)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("go-back", "Go back")
                            .on_click(cx.listener(|dialog, _, _, cx| dialog.answer(false, cx))),
                    )
                    .child(
                        Button::new("keep", "Keep")
                            .primary()
                            .on_click(cx.listener(|dialog, _, _, cx| dialog.answer(true, cx))),
                    ),
            )
    }
}

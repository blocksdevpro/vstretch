//! The Stretch switch, and the line that says what the screen shows.

use gpui::{Context, FontWeight, IntoElement, div, prelude::*, px};
use vstretch_core::engine::{Command, Snapshot, Target};
use vstretch_ui::{ActiveTheme, FadeText, StretchSwitch, motion, theme::CAPTION};

use crate::SettingsView;

pub fn status(snapshot: &Snapshot, cx: &mut Context<SettingsView>) -> impl IntoElement {
    let theme = cx.theme();
    let asked = match snapshot.switching {
        Some(target) => target == Target::Stretch,
        None => snapshot.stretched,
    };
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
                    StretchSwitch::new("stretch", asked, snapshot.stretched)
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
                .child(FadeText::new("status", snapshot.status())),
        )
}

impl SettingsView {
    fn flip(&mut self, cx: &mut Context<Self>) {
        if self.snapshot(cx).switching.is_none() {
            self.engine(cx).send(Command::Flip {
                delay: motion::BEFORE_SCREEN_CHANGE,
            });
        }
    }
}

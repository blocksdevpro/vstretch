//! The dialog for typing a size that isn't in the list.

use gpui::{Context, Entity, EventEmitter, Focusable, Subscription, Window, div, prelude::*, px};
use vstretch_core::display::Size;
use vstretch_ui::{ActiveTheme, Button, Dialog, NumberInput, NumberInputEvent, theme::CAPTION};

use crate::{
    Model,
    custom_size::{Verdict, starting_size},
};

pub enum CustomDialogEvent {
    Use(Size),
    Cancel,
}

pub struct CustomDialog {
    model: Entity<Model>,
    width: Entity<NumberInput>,
    height: Entity<NumberInput>,
    _typing: [Subscription; 2],
}

impl EventEmitter<CustomDialogEvent> for CustomDialog {}

impl CustomDialog {
    /// Puts the focus in the first field with its number selected, so typing
    /// replaces it.
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let size = starting_size(&model.read(cx).snapshot);
        let width = cx.new(|cx| NumberInput::new("Width", size.width, cx));
        let height = cx.new(|cx| NumberInput::new("Height", size.height, cx));
        let typing = [&width, &height].map(|input| {
            cx.subscribe(input, |dialog, _, event, cx| match event {
                NumberInputEvent::Changed => cx.notify(),
                NumberInputEvent::Submitted => dialog.submit(cx),
            })
        });
        window.focus(&width.focus_handle(cx), cx);
        width.update(cx, |input, cx| input.select_all(cx));
        Self {
            model,
            width,
            height,
            _typing: typing,
        }
    }

    fn verdict(&self, cx: &Context<Self>) -> Verdict {
        Verdict::new(
            &self.model.read(cx).snapshot,
            self.width.read(cx).value(),
            self.height.read(cx).value(),
        )
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if let Some(size) = self.verdict(cx).size() {
            cx.emit(CustomDialogEvent::Use(size));
        }
    }
}

impl Render for CustomDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let verdict = self.verdict(cx);
        let action = match verdict {
            Verdict::Addable(..) => "Add",
            _ => "Use",
        };
        Dialog::new("custom-resolution", "Custom resolution")
            .on_dismiss(cx.processor(|_, (), _, cx| cx.emit(CustomDialogEvent::Cancel)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(self.width.clone())
                    .child(div().text_color(theme.faint).child("×"))
                    .child(self.height.clone()),
            )
            .child(
                // Room for two lines, so the buttons stay where they are.
                div()
                    .mt(px(10.))
                    .mb(px(18.))
                    .min_h(px(36.))
                    .text_size(CAPTION.0)
                    .line_height(CAPTION.1)
                    .text_color(theme.faint)
                    .child(verdict.text().to_owned()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cancel", "Cancel").on_click(
                            cx.listener(|_, _, _, cx| cx.emit(CustomDialogEvent::Cancel)),
                        ),
                    )
                    .child(
                        Button::new("use", action)
                            .primary()
                            .disabled(verdict.size().is_none())
                            .on_click(cx.listener(|dialog, _, _, cx| dialog.submit(cx))),
                    ),
            )
    }
}

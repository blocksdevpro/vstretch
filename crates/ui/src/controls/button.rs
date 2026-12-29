//! A plain button, and one that looks like text.

use gpui::{
    App, ClickEvent, ElementId, FontWeight, IntoElement, Pixels, RenderOnce, Role, SharedString,
    Window, div, prelude::*, px,
};

use super::press::Press;
use crate::{
    motion::Blend,
    paint::Ring,
    theme::{ActiveTheme, BODY, CAPTION, CONTROL_HEIGHT, RADIUS_CONTROL, RADIUS_INNER, TypeSize},
};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    label: SharedString,
    description: Option<SharedString>,
    primary: bool,
    listening: bool,
    disabled: bool,
    min_width: Option<Pixels>,
    on_click: Option<OnClick>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            primary: false,
            listening: false,
            disabled: false,
            min_width: None,
            on_click: None,
        }
    }

    /// The one button in a dialog that carries out what was asked.
    pub fn primary(mut self) -> Self {
        self.primary = true;
        self
    }

    /// Outlined and quieter, while it waits for keys to be pressed.
    pub fn listening(mut self, listening: bool) -> Self {
        self.listening = listening;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn min_width(mut self, width: Pixels) -> Self {
        self.min_width = Some(width);
        self
    }

    /// What a screen reader says, when the label alone isn't enough.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.description = Some(label.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let press = Press::new(
            &self.id,
            self.disabled || self.on_click.is_none(),
            window,
            cx,
        );
        let (resting, over, down) = if self.primary {
            (theme.accent, theme.accent_hover, theme.accent_hover)
        } else {
            (theme.track, theme.hover, theme.press)
        };
        let fill = press.fade("fill", resting, over, down, window, cx);
        let (fill, text) = match (self.primary, self.listening) {
            // 40 % of the whole button: its fill must not show through the text.
            (true, _) if self.disabled => (
                fill.opacity(0.4),
                Blend::blend(theme.popover, theme.on_accent, 0.4),
            ),
            _ if self.disabled => (fill.opacity(0.4), theme.text.opacity(0.4)),
            (true, _) => (fill, theme.on_accent),
            (false, true) => (fill, theme.muted),
            (false, false) => (fill, theme.text),
        };
        let element = press
            .element(
                Role::Button,
                self.description.unwrap_or_else(|| self.label.clone()),
            )
            .relative()
            .h(CONTROL_HEIGHT)
            .flex_none()
            // GPUI rounds the width of words up, by half a pixel on average. That
            // comes off the left side, where the words leave it empty.
            .pl(px(11.5))
            .pr_3()
            .text_right()
            .flex()
            .items_center()
            .justify_center()
            .rounded(RADIUS_CONTROL)
            .type_size(BODY)
            .whitespace_nowrap()
            .bg(fill)
            .text_color(text)
            .when(self.primary, |this| this.font_weight(FontWeight::MEDIUM))
            .when_some(self.min_width, |this, width| this.min_w(width))
            .when(self.listening, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(RADIUS_CONTROL)
                        .border_1()
                        .border_color(theme.accent),
                )
            })
            .child(self.label)
            .when_some(self.on_click.filter(|_| !self.disabled), |this, handler| {
                this.on_click(handler)
            });
        // Listening has an outline of its own.
        let ring = (!self.listening).then_some(Ring::Around(RADIUS_CONTROL));
        press.watch(ring, element)
    }
}

/// Caption-sized text that can be clicked, such as Reset.
#[derive(IntoElement)]
pub struct LinkButton {
    id: ElementId,
    label: SharedString,
    description: Option<SharedString>,
    on_click: Option<OnClick>,
}

impl LinkButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            on_click: None,
        }
    }

    /// What a screen reader says, when the label alone isn't enough.
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.description = Some(label.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for LinkButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let press = Press::new(&self.id, self.on_click.is_none(), window, cx);
        let color = press.fade("text", theme.muted, theme.text, theme.text, window, cx);
        let element = press
            .element(
                Role::Button,
                self.description.unwrap_or_else(|| self.label.clone()),
            )
            .flex_none()
            .px(px(4.))
            .type_size(CAPTION)
            .whitespace_nowrap()
            .text_color(color)
            .child(self.label)
            .when_some(self.on_click, |this, handler| this.on_click(handler));
        press.watch(Ring::Around(RADIUS_INNER), element)
    }
}

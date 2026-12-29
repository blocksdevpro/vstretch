//! A small dialog over the window, for the one thing that needs typing.

use std::{rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, ElementId, FocusHandle, FontWeight, IntoElement, MouseButton, ParentElement,
    Pixels, RenderOnce, Role, SharedString, Window, deferred, div, prelude::*, px, text,
};

use super::{
    OnChange,
    keys::{DIALOG, Dismiss, FocusNext, FocusPrevious},
};
use crate::{
    layout::title_bar::TITLE_BAR_HEIGHT,
    motion::{self, FAST, MOVE, Tween},
    paint::floating,
    theme::{ActiveTheme, BODY, DIALOG_TITLE, RADIUS_SURFACE, TypeSize},
};

/// Covers its parent with a scrim, centers the dialog on it, and keeps Tab
/// inside. Escape or a click on the scrim calls `on_dismiss`. A title bar above
/// the parent gets dark too, but still works.
#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    title: SharedString,
    width: Pixels,
    children: Vec<AnyElement>,
    on_dismiss: Option<OnChange<()>>,
}

impl Dialog {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            width: px(320.),
            children: Vec::new(),
            on_dismiss: None,
        }
    }

    pub fn width(mut self, width: Pixels) -> Self {
        self.width = width;
        self
    }

    pub fn on_dismiss(mut self, handler: impl Fn((), &mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Box::new(handler));
        self
    }
}

impl ParentElement for Dialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct State {
    /// Around everything in the dialog.
    focus: FocusHandle,
    scrim: Tween<f32>,
    panel: Tween<f32>,
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let now = cx.background_executor().now();
        let state = window.use_keyed_state((self.id.clone(), "dialog"), cx, |_, cx| {
            let mut state = State {
                focus: cx.focus_handle(),
                scrim: Tween::resting(0., now),
                panel: Tween::resting(0., now),
            };
            state.scrim.head_for(1., Duration::ZERO, FAST, now);
            state.panel.head_for(1., Duration::ZERO, MOVE, now);
            state
        });
        let (focus, scrim, panel) = state.update(cx, |state, cx| {
            if !motion::allowed(window, cx) {
                state.scrim.jump(1.);
                state.panel.jump(1.);
            }
            if state.scrim.is_moving(now) || state.panel.is_moving(now) {
                window.request_animation_frame();
            }
            (
                state.focus.clone(),
                state.scrim.at(now),
                state.panel.at(now),
            )
        });

        // Keys must come here even when the opener has not focused a field. What
        // has the focus is known only once this frame is drawn.
        window.defer(cx, {
            let focus = focus.clone();
            move |window, cx| {
                if focus.is_rendered(window) && !focus.contains_focused(window, cx) {
                    window.focus(&focus, cx);
                }
            }
        });

        let dismiss = self.on_dismiss.map(Rc::new);
        let title = div()
            .mb_4()
            .heading_size(DIALOG_TITLE)
            .font_weight(FontWeight::SEMIBOLD)
            .child(text!(id = "title", self.title.clone()));
        let panel = floating(RADIUS_SURFACE, 18., 44., 12., theme)
            .top(motion::rise(panel, window))
            .opacity(panel)
            .occlude()
            .w(self.width)
            .p(px(20.))
            .type_size(BODY)
            .text_color(theme.text)
            .child(title)
            .children(self.children);
        let (next, previous) = (focus.clone(), focus.clone());
        let above = div()
            .absolute()
            .bottom_full()
            .left_0()
            .right_0()
            .h(px(TITLE_BAR_HEIGHT))
            .bg(theme.scrim.opacity(scrim));
        let around = div()
            .id(self.id)
            .role(Role::Dialog)
            .aria_label(self.title)
            .track_focus(&focus)
            .key_context(DIALOG)
            .on_action(move |_: &FocusNext, window, cx| {
                move_inside(&next, Window::focus_next, window, cx);
            })
            .on_action(move |_: &FocusPrevious, window, cx| {
                move_inside(&previous, Window::focus_prev, window, cx);
            })
            .when_some(dismiss, |this, dismiss| {
                let on_scrim = dismiss.clone();
                this.on_action(move |_: &Dismiss, window, cx| dismiss((), window, cx))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        // The focus stays, for the app to give back.
                        window.prevent_default();
                        on_scrim((), window, cx);
                    })
            })
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.scrim.opacity(scrim))
            .child(above)
            .child(panel);
        deferred(around).with_priority(1)
    }
}

/// Moves the focus until it is in the dialog again, past everything behind it.
fn move_inside(
    dialog: &FocusHandle,
    step: fn(&mut Window, &mut App),
    window: &mut Window,
    cx: &mut App,
) {
    step(window, cx);
    let first = window.focused(cx);
    while !dialog.contains_focused(window, cx) {
        step(window, cx);
        if window.focused(cx) == first {
            // Nothing in the dialog takes the focus.
            return window.focus(dialog, cx);
        }
    }
}

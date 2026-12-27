//! What every clickable thing shares: hover, press, keyboard focus and its ring.
//!
//! GPUI turns clicks and Enter or Space into `on_click`. This adds what its
//! hover and focus styles can't do: fills that fade, a press that lets go when
//! the pointer slides off, and a ring that only the keyboard brings up.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, Div, Element, ElementId, Entity, FocusHandle,
    GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, InteractiveElement,
    IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Role,
    SharedString, Stateful, StatefulInteractiveElement, Window, div, prelude::FluentBuilder,
};

use super::hint::{Hint, REST, Side};
use crate::{
    motion::{self, FAST},
    paint::{Ring, focus_ring},
    theme::ActiveTheme,
};

struct State {
    focus: FocusHandle,
    over: bool,
    down: bool,
    focused: bool,
    /// Whether the keyboard brought the focus here. A click takes the focus
    /// too, but shows no ring.
    by_keyboard: bool,
    /// Where the control is, for its hint.
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

/// A control as it is this frame.
pub(crate) struct Press {
    id: ElementId,
    state: Entity<State>,
    pub focus: FocusHandle,
    pub over: bool,
    pub down: bool,
    disabled: bool,
    ring: bool,
    /// The keyboard has just moved here, so a page scrolls it into view.
    arrived: bool,
}

impl Press {
    pub fn new(id: &ElementId, disabled: bool, window: &mut Window, cx: &mut App) -> Self {
        let state = window.use_keyed_state((id.clone(), "press"), cx, |_, cx| State {
            focus: cx.focus_handle().tab_stop(true),
            over: false,
            down: false,
            focused: false,
            by_keyboard: false,
            bounds: Rc::default(),
        });
        let mut arrived = false;
        state.update(cx, |state, _| {
            if disabled {
                state.over = false;
                state.down = false;
            }
            let focused = state.focus.is_focused(window);
            if focused != state.focused {
                state.focused = focused;
                state.by_keyboard = focused && window.last_input_was_keyboard();
                arrived = state.by_keyboard;
            }
        });
        let now = state.read(cx);
        Self {
            id: id.clone(),
            focus: now.focus.clone(),
            over: now.over && !disabled,
            down: now.over && now.down && !disabled,
            ring: now.by_keyboard && !disabled && window.is_window_active(),
            state,
            disabled,
            arrived,
        }
    }

    /// The control's own box, named for screen readers. A disabled one can't be
    /// focused.
    pub fn element(&self, role: Role, label: impl Into<SharedString>) -> Stateful<Div> {
        div()
            .id(self.id.clone())
            .role(role)
            .aria_label(label)
            .when(!self.disabled, |this| this.track_focus(&self.focus))
    }

    pub fn pick<T>(&self, resting: T, over: T, down: T) -> T {
        if self.down {
            down
        } else if self.over {
            over
        } else {
            resting
        }
    }

    /// The color for this moment, on its way there in 120 ms.
    pub fn fade(
        &self,
        name: &'static str,
        resting: Hsla,
        over: Hsla,
        down: Hsla,
        window: &mut Window,
        cx: &App,
    ) -> Hsla {
        let target = self.pick(resting, over, down);
        motion::follow_color((self.id.clone(), name), target, FAST, window, cx)
    }

    /// Shows `hint` beside `element`, this control, when the pointer rests on it.
    pub fn hint(
        &self,
        hint: Option<Hint>,
        side: Side,
        element: Stateful<Div>,
        cx: &App,
    ) -> Stateful<Div> {
        let Some(hint) = hint else {
            return element;
        };
        let bounds = self.state.read(cx).bounds.clone();
        element
            .tooltip(move |_, cx| hint.clone().show(side, bounds.clone(), cx))
            .tooltip_show_delay(REST)
    }

    /// Follows the pointer over `child` and draws the focus ring, if it has one.
    pub fn watch(self, ring: impl Into<Option<Ring>>, child: impl IntoElement) -> Pressable {
        Pressable {
            press: self,
            ring: ring.into(),
            child: child.into_any_element(),
        }
    }
}

pub(crate) struct Pressable {
    press: Press,
    ring: Option<Ring>,
    child: AnyElement,
}

impl Element for Pressable {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        self.press.state.read(cx).bounds.set(bounds);
        self.child.prepaint(window, cx);
        if self.press.arrived {
            window.request_autoscroll(bounds);
        }
        hitbox
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        if let Some(ring) = self.ring.filter(|_| self.press.ring) {
            focus_ring(bounds, ring, cx.theme().accent, window);
        }
        if !self.press.disabled {
            follow_pointer(&self.press.state, hitbox, window, cx);
        }
    }
}

fn is_over(hitbox: &Hitbox, window: &Window) -> bool {
    hitbox.is_hovered(window) && window.is_window_hovered()
}

fn follow_pointer(state: &Entity<State>, hitbox: &Hitbox, window: &mut Window, cx: &mut App) {
    // The page may have moved under a pointer that is standing still.
    let over = is_over(hitbox, window);
    if over != state.read(cx).over {
        let state = state.clone();
        window.defer(cx, move |_, cx| {
            state.update(cx, |state, cx| {
                state.over = over;
                cx.notify();
            });
        });
    }

    window.on_mouse_event({
        let (state, hitbox) = (state.clone(), hitbox.clone());
        move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            let over = is_over(&hitbox, window);
            // The button may have been let go where the window couldn't see it.
            let down = state.read(cx).down && event.pressed_button == Some(MouseButton::Left);
            change(&state, over, down, cx);
        }
    });
    window.on_mouse_event({
        let (state, hitbox) = (state.clone(), hitbox.clone());
        move |event: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture {
                // Whoever takes the mouse is done with the ring, wherever it is.
                if state.read(cx).by_keyboard {
                    state.update(cx, |state, cx| {
                        state.by_keyboard = false;
                        cx.notify();
                    });
                }
            } else if event.button == MouseButton::Left && is_over(&hitbox, window) {
                change(&state, true, true, cx);
            }
        }
    });
    window.on_mouse_event({
        let state = state.clone();
        move |event: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                let over = state.read(cx).over;
                change(&state, over, false, cx);
            }
        }
    });
}

fn change(state: &Entity<State>, over: bool, down: bool, cx: &mut App) {
    let now = state.read(cx);
    if (now.over, now.down) != (over, down) {
        state.update(cx, |state, cx| {
            state.over = over;
            state.down = down;
            cx.notify();
        });
    }
}

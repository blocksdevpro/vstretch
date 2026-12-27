//! A scrolling area. Its scroll bar lies over the content, so nothing moves
//! aside for it, and shows only while it is of use.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, Element, ElementId, Entity, FocusHandle,
    GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, IntoElement, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, RenderOnce,
    ScrollHandle, Task, Window, div, fill, point, prelude::*, px, size,
};

use super::page::answer_scroll_keys;
use crate::{
    motion::{self, FAST, Tween},
    theme::ActiveTheme,
};

/// The strip at the right edge where the pointer brings the bar up.
const STRIP: Pixels = px(14.);
const THICKNESS: Pixels = px(6.);
const SHORTEST: Pixels = px(32.);
/// How long the bar stays after the last movement.
const LINGER: Duration = Duration::from_millis(900);
/// Kept free around something that is scrolled into view.
const CLEAR: Pixels = px(12.);

struct State {
    shown: Tween<f32>,
    over: bool,
    /// Where on the bar it was grabbed.
    grabbed: Option<Pixels>,
    offset: Pixels,
    moved_at: Option<Instant>,
    /// Redraws once the bar has lingered long enough.
    _fade: Option<Task<()>>,
}

/// A self-contained scrolling box with the same overlay scroll bar and keyboard
/// scrolling (Page Up/Down, Home, End) as a page.
#[derive(IntoElement)]
pub struct ScrollArea {
    id: ElementId,
    max_height: Pixels,
    focus: Option<FocusHandle>,
    children: Vec<AnyElement>,
}

impl ScrollArea {
    pub fn new(id: impl Into<ElementId>, max_height: Pixels) -> Self {
        Self {
            id: id.into(),
            max_height,
            focus: None,
            children: Vec::new(),
        }
    }

    pub fn track_focus(mut self, focus: FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }
}

impl ParentElement for ScrollArea {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = window
            .use_keyed_state((self.id.clone(), "scroll"), cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let area = answer_scroll_keys(div().id(self.id.clone()), &scroll)
            .when_some(self.focus, |this, focus| this.track_focus(&focus))
            .max_h(self.max_height)
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .children(self.children);
        with_bar((self.id, "bar"), &scroll, px(2.), area, window, cx)
    }
}

/// Wraps an element that scrolls with `handle` and adds the bar, this far from
/// its edges.
pub(crate) fn with_bar(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    inset: Pixels,
    area: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Scrolling {
    let now = cx.background_executor().now();
    let state = window.use_keyed_state(id, cx, |_, _| State {
        shown: Tween::resting(0., now),
        over: false,
        grabbed: None,
        offset: handle.offset().y,
        moved_at: None,
        _fade: None,
    });
    Scrolling {
        area: area.into_any_element(),
        handle: handle.clone(),
        inset,
        state,
    }
}

pub(crate) struct Scrolling {
    area: AnyElement,
    handle: ScrollHandle,
    inset: Pixels,
    state: Entity<State>,
}

pub(crate) struct Bar {
    strip: Hitbox,
    thumb: Bounds<Pixels>,
    shown: f32,
}

impl Element for Scrolling {
    type RequestLayoutState = ();
    type PrepaintState = Option<Bar>;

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
        (self.area.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bar> {
        // Something outside may have asked before. It isn't ours to show.
        window.take_autoscroll();
        self.area.prepaint(window, cx);
        if let Some(target) = window.take_autoscroll() {
            self.bring_into_view(target, window);
        }

        let hidden = self.handle.max_offset().y;
        let track = bounds.size.height - self.inset * 2.;
        if hidden < px(1.) || track < px(1.) {
            self.state.update(cx, |state, _| {
                state.grabbed = None;
                state.over = false;
                state.moved_at = None;
                state._fade = None;
                state.shown.jump(0.);
                state.offset = self.handle.offset().y;
            });
            return None;
        }
        let shown = self.shown(window, cx);
        let thumb = thumb(track, hidden, -self.handle.offset().y);
        let left = bounds.right() - self.inset - THICKNESS;
        Some(Bar {
            strip: window.insert_hitbox(
                Bounds::new(
                    point(bounds.right() - STRIP, bounds.top()),
                    size(STRIP, bounds.size.height),
                ),
                HitboxBehavior::Normal,
            ),
            thumb: Bounds::from_corners(
                point(left, bounds.top() + self.inset + thumb.start),
                point(left + THICKNESS, bounds.top() + self.inset + thumb.end),
            ),
            shown,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        bar: &mut Option<Bar>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.area.paint(window, cx);
        let Some(bar) = bar.take() else {
            return;
        };
        if bar.shown > 0. {
            let state = self.state.read(cx);
            let strength = if state.over || state.grabbed.is_some() {
                0.3
            } else {
                0.18
            };
            let color = cx.theme().text.opacity(strength * bar.shown);
            window.paint_quad(fill(bar.thumb, color).corner_radii(THICKNESS / 2.));
        }
        self.follow_pointer(bounds, bar, window, cx);
    }
}

impl Scrolling {
    fn bring_into_view(&self, target: Bounds<Pixels>, window: &Window) {
        let view = self.handle.bounds();
        let offset = self.handle.offset();
        let by = shift(
            target.top()..target.bottom(),
            view.top() + CLEAR..view.bottom() - CLEAR,
        );
        let y = (offset.y + by).clamp(-self.handle.max_offset().y, px(0.));
        if y != offset.y {
            self.handle.set_offset(point(offset.x, y));
            // What scrolls has already been placed in this frame.
            window.request_animation_frame();
        }
    }

    /// How visible the bar is. Any movement brings it up, whatever caused it.
    fn shown(&self, window: &mut Window, cx: &mut App) -> f32 {
        let now = cx.background_executor().now();
        let offset = self.handle.offset().y;
        self.state.update(cx, |state, cx| {
            if state.offset != offset {
                state.offset = offset;
                state.moved_at = Some(now);
                let deadline = now + LINGER;
                state._fade = Some(cx.spawn(async move |this, cx| {
                    loop {
                        let delay =
                            deadline.saturating_duration_since(cx.background_executor().now());
                        if delay.is_zero() {
                            break;
                        }
                        cx.background_executor().timer(delay).await;
                    }
                    // Fails only when the area is gone.
                    this.update(cx, |_, cx| cx.notify()).ok();
                }));
            }
            let moving = state.moved_at.is_some_and(|at| now < at + LINGER);
            let wanted = moving || state.over || state.grabbed.is_some();
            let wanted = f32::from(u8::from(wanted));
            if motion::allowed(window, cx) {
                state.shown.head_for(wanted, Duration::ZERO, FAST, now);
            } else {
                state.shown.jump(wanted);
            }
            if state.shown.is_moving(now) {
                window.request_animation_frame();
            }
            state.shown.at(now)
        })
    }

    fn follow_pointer(&self, area: Bounds<Pixels>, bar: Bar, window: &mut Window, cx: &mut App) {
        let over = |strip: &Hitbox, window: &Window| {
            strip.is_hovered(window) && window.is_window_hovered()
        };
        let set_over = |state: &Entity<State>, over: bool, cx: &mut App| {
            if state.read(cx).over != over {
                state.update(cx, |state, cx| {
                    state.over = over;
                    cx.notify();
                });
            }
        };
        // The pointer may have left the window, which no event tells.
        if self.state.read(cx).over && !over(&bar.strip, window) {
            let state = self.state.clone();
            window.defer(cx, move |_, cx| set_over(&state, false, cx));
        }

        let Bar {
            strip,
            thumb,
            shown,
        } = bar;
        let visible = shown > 0.;
        let inset = self.inset;
        window.on_mouse_event({
            let (state, handle) = (self.state.clone(), self.handle.clone());
            let strip = strip.clone();
            move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                set_over(&state, over(&strip, window), cx);
                let Some(grabbed) = state.read(cx).grabbed else {
                    return;
                };
                let held = event.pressed_button == Some(MouseButton::Left);
                if held {
                    let track = area.size.height - inset * 2.;
                    let start = event.position.y - grabbed - area.top() - inset;
                    let y = -scrolled_to(start, track, handle.max_offset().y);
                    handle.set_offset(point(handle.offset().x, y));
                    cx.stop_propagation();
                }
                state.update(cx, |state, cx| {
                    state.grabbed = held.then_some(grabbed);
                    cx.notify();
                });
            }
        });
        window.on_mouse_event({
            let state = self.state.clone();
            move |event: &MouseDownEvent, phase, window, cx| {
                let on_bar = event.button == MouseButton::Left
                    && over(&strip, window)
                    && (thumb.top()..thumb.bottom()).contains(&event.position.y);
                if phase == DispatchPhase::Capture && on_bar && visible {
                    // Grabbing the bar moves no focus.
                    window.prevent_default();
                    cx.stop_propagation();
                    state.update(cx, |state, cx| {
                        state.grabbed = Some(event.position.y - thumb.top());
                        cx.notify();
                    });
                }
            }
        });
        window.on_mouse_event({
            let state = self.state.clone();
            move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && state.read(cx).grabbed.is_some() {
                    state.update(cx, |state, cx| {
                        state.grabbed = None;
                        cx.notify();
                    });
                }
            }
        });
    }
}

fn thumb_length(track: Pixels, hidden: Pixels) -> Pixels {
    (track * (track / (track + hidden)))
        .max(SHORTEST)
        .min(track)
}

/// The part of the track that the bar takes, `hidden` being how much of the
/// content doesn't fit and `scrolled` how much of it is above.
fn thumb(track: Pixels, hidden: Pixels, scrolled: Pixels) -> Range<Pixels> {
    let length = thumb_length(track, hidden);
    let start = (track - length) * (scrolled / hidden).clamp(0., 1.);
    start..start + length
}

/// The other way round: how far to scroll when the bar is dragged to `start`.
fn scrolled_to(start: Pixels, track: Pixels, hidden: Pixels) -> Pixels {
    let room = track - thumb_length(track, hidden);
    if room <= px(0.) {
        return px(0.);
    }
    hidden * (start / room).clamp(0., 1.)
}

/// How far the content has to move to show `target`. Its top matters most.
fn shift(target: Range<Pixels>, view: Range<Pixels>) -> Pixels {
    if target.start < view.start || target.end - target.start > view.end - view.start {
        view.start - target.start
    } else if target.end > view.end {
        view.end - target.end
    } else {
        px(0.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_shows_how_much_there_is_and_where() {
        assert_eq!(thumb(px(400.), px(400.), px(0.)), px(0.)..px(200.));
        assert_eq!(thumb(px(400.), px(400.), px(400.)), px(200.)..px(400.));
        // Never too short to grab, and never past the ends.
        assert_eq!(thumb(px(400.), px(99600.), px(0.)), px(0.)..SHORTEST);
        assert_eq!(thumb(px(400.), px(400.), px(900.)), px(200.)..px(400.));
    }

    #[test]
    fn dragging_the_bar_undoes_what_drew_it() {
        for scrolled in [0., 37., 200., 700.] {
            let bar = thumb(px(440.), px(700.), px(scrolled));
            let back = scrolled_to(bar.start, px(440.), px(700.));
            assert!((f32::from(back) - scrolled).abs() < 0.01);
        }
        assert_eq!(scrolled_to(px(-50.), px(440.), px(700.)), px(0.));
        assert_eq!(scrolled_to(px(900.), px(440.), px(700.)), px(700.));
        assert_eq!(scrolled_to(px(5.), px(20.), px(700.)), px(0.));
    }

    #[test]
    fn scrolls_only_as_far_as_needed() {
        let view = px(100.)..px(400.);
        assert_eq!(shift(px(150.)..px(190.), view.clone()), px(0.));
        assert_eq!(shift(px(60.)..px(100.), view.clone()), px(40.));
        assert_eq!(shift(px(380.)..px(420.), view.clone()), px(-20.));
        assert_eq!(shift(px(300.)..px(900.), view), px(-200.));
    }
}

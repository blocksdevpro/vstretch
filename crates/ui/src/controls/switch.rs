//! The ordinary switch, and the Stretch switch in the sidebar.

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ElementId, Hsla, IntoElement, RenderOnce, Role, SharedString, Toggled, Window,
    canvas, fill, point, prelude::*, px, size,
};

use super::{
    OnChange,
    hint::{Hint, Side},
    press::Press,
};
use crate::{
    motion::{self, Blend, MOVE, Tween},
    paint::{Ring, fill_between_pixels},
    theme::ActiveTheme,
};

const WIDTH: f32 = 34.;
const HEIGHT: f32 = 20.;

/// Where the knob is, in pixels from the switch's left and top.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Knob {
    left: f32,
    right: f32,
    top: f32,
}

impl Knob {
    /// Small and set back while off, filling the track while on.
    const OFF: Self = Self {
        left: 4.,
        right: 16.,
        top: 4.,
    };
    const ON: Self = Self {
        left: 16.,
        right: 32.,
        top: 2.,
    };

    fn resting(on: bool) -> Self {
        if on { Self::ON } else { Self::OFF }
    }

    fn between(t: f32) -> Self {
        let at = |off: f32, on: f32| off.blend(on, t);
        Self {
            left: at(Self::OFF.left, Self::ON.left),
            right: at(Self::OFF.right, Self::ON.right),
            top: at(Self::OFF.top, Self::ON.top),
        }
    }
}

/// The track with the knob on it.
fn draw(knob: Knob, track: Hsla, knob_color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_quad(fill(bounds, track).corner_radii(px(HEIGHT / 2.)));
            let height = HEIGHT - 2. * knob.top;
            let knob = Bounds::new(
                bounds.origin + point(px(knob.left), px(knob.top)),
                size(px(knob.right - knob.left), px(height)),
            );
            fill_between_pixels(knob, px(height / 2.), knob_color, window);
        },
    )
    .size_full()
}

#[derive(IntoElement)]
pub struct Switch {
    id: ElementId,
    label: SharedString,
    on: bool,
    disabled: bool,
    on_change: Option<OnChange<bool>>,
}

impl Switch {
    /// `label` is for screen readers; the row shows its own title.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, on: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on,
            disabled: false,
            on_change: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let on = self.on;
        let press = Press::new(&self.id, self.disabled, window, cx);
        let (track, knob) = match (on, press.over) {
            (true, true) => (theme.accent_hover, theme.on_accent),
            (true, false) => (theme.accent, theme.on_accent),
            (false, true) => (Blend::blend(theme.off, theme.text, 0.12), theme.muted),
            (false, false) => (theme.off, theme.muted),
        };

        let id = &self.id;
        let mut track = motion::follow_color((id.clone(), "track"), track, MOVE, window, cx);
        let mut knob = motion::follow_color((id.clone(), "knob"), knob, MOVE, window, cx);
        let along = f32::from(u8::from(on));
        let along = motion::follow((id.clone(), "along"), along, MOVE, window, cx);
        if self.disabled {
            // 40 % of the whole switch: the track must not show through the knob.
            track = track.opacity(0.4);
            knob = Blend::blend(theme.raised, knob, 0.4);
        }

        let toggled = if on { Toggled::True } else { Toggled::False };
        let element = press
            .element(Role::Switch, self.label)
            .aria_toggled(toggled)
            .flex_none()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .child(draw(Knob::between(along), track, knob))
            .when_some(
                self.on_change.filter(|_| !self.disabled),
                |this, handler| this.on_click(move |_, window, cx| handler(!on, window, cx)),
            );
        press.watch(Ring::Around(px(HEIGHT / 2.)), element)
    }
}

/// The one signature moment. The knob goes where it was asked at once, its front
/// edge ahead of its back, and orange comes with it. If the screen refuses, both
/// go back together.
#[derive(IntoElement)]
pub struct StretchSwitch {
    id: ElementId,
    on: bool,
    hint: Option<Hint>,
    on_click: Option<OnChange<()>>,
}

impl StretchSwitch {
    /// While the screen is changing, `on` is where it is going.
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self {
            id: id.into(),
            on,
            hint: None,
            on_click: None,
        }
    }

    /// What a click does, for a pointer that rests on the switch.
    pub fn hint(mut self, hint: Hint) -> Self {
        self.hint = Some(hint);
        self
    }

    pub fn on_click(mut self, handler: impl Fn((), &mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for StretchSwitch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let press = Press::new(&self.id, false, window, cx);
        let (track, knob) = match (self.on, press.over) {
            (true, true) => (Blend::blend(theme.signal, theme.text, 0.1), theme.on_signal),
            (true, false) => (theme.signal, theme.on_signal),
            (false, true) => (Blend::blend(theme.off, theme.text, 0.12), theme.muted),
            (false, false) => (theme.off, theme.muted),
        };

        let id = &self.id;
        let track = motion::follow_color((id.clone(), "track"), track, MOVE, window, cx);
        let knob = motion::follow_color((id.clone(), "knob"), knob, MOVE, window, cx);
        let at = Travel::follow((id.clone(), "travel").into(), self.on, window, cx);

        let toggled = if self.on {
            Toggled::True
        } else {
            Toggled::False
        };
        let element = press
            .element(Role::Switch, "Stretch")
            .aria_toggled(toggled)
            .flex_none()
            .w(px(WIDTH))
            .h(px(HEIGHT))
            .child(draw(at, track, knob))
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |_, window, cx| handler((), window, cx))
            });
        let element = press.hint(self.hint, Side::Above, element, cx);
        press.watch(Ring::Around(px(HEIGHT / 2.)), element)
    }
}

/// How the Stretch knob travels: the edge in front sets off first and the one
/// behind catches up, so for a moment the knob is itself stretched.
struct Travel {
    left: Tween<f32>,
    right: Tween<f32>,
    top: Tween<f32>,
}

impl Travel {
    const FRONT: Duration = Duration::from_millis(140);
    const BACK_WAITS: Duration = Duration::from_millis(30);
    const BACK: Duration = Duration::from_millis(170);

    fn resting(on: bool, now: Instant) -> Self {
        let knob = Knob::resting(on);
        Self {
            left: Tween::resting(knob.left, now),
            right: Tween::resting(knob.right, now),
            top: Tween::resting(knob.top, now),
        }
    }

    fn head_for(&mut self, on: bool, now: Instant) {
        let to = Knob::resting(on);
        let (front, front_to, back, back_to) = if on {
            (&mut self.right, to.right, &mut self.left, to.left)
        } else {
            (&mut self.left, to.left, &mut self.right, to.right)
        };
        front.head_for(front_to, Duration::ZERO, Self::FRONT, now);
        back.head_for(back_to, Self::BACK_WAITS, Self::BACK, now);
        self.top
            .head_for(to.top, Duration::ZERO, Self::BACK_WAITS + Self::BACK, now);
    }

    fn at(&self, now: Instant) -> Knob {
        Knob {
            left: self.left.at(now),
            right: self.right.at(now),
            top: self.top.at(now),
        }
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.left.is_moving(now) || self.right.is_moving(now) || self.top.is_moving(now)
    }

    /// Where the knob is this frame. The first time it is simply there.
    fn follow(key: ElementId, on: bool, window: &mut Window, cx: &App) -> Knob {
        let now = cx.background_executor().now();
        window.with_global_id(key, |id, window| {
            window.with_element_state(id, |travel: Option<Self>, window| {
                let mut travel = travel
                    .filter(|_| motion::allowed(window, cx))
                    .unwrap_or_else(|| Self::resting(on, now));
                travel.head_for(on, now);
                if travel.is_moving(now) {
                    window.request_animation_frame();
                }
                (travel.at(now), travel)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn width(knob: Knob) -> f32 {
        knob.right - knob.left
    }

    #[test]
    fn the_front_edge_leads_and_the_knob_stretches_on_the_way() {
        let start = Instant::now();
        for on in [true, false] {
            let mut travel = Travel::resting(!on, start);
            travel.head_for(on, start);
            let early = travel.at(start + ms(30));
            let from = Knob::resting(!on);
            if on {
                assert_eq!(early.left, from.left);
                assert!(early.right > from.right + 6.);
            } else {
                assert_eq!(early.right, from.right);
                assert!(early.left < from.left - 5.);
            }
            let widest = (0..200)
                .map(|at| width(travel.at(start + ms(at))))
                .fold(0., f32::max);
            assert!((19. ..23.).contains(&widest), "{widest}");
            assert_eq!(travel.at(start + ms(200)), Knob::resting(on));
            assert!(!travel.is_moving(start + ms(200)));
        }
    }

    #[test]
    fn a_refusal_half_way_turns_back_without_a_jump_or_a_fold() {
        let start = Instant::now();
        for turn in [10, 40, 90, 150, 190] {
            let mut travel = Travel::resting(false, start);
            travel.head_for(true, start);
            let turned = start + ms(turn);
            let before = travel.at(turned);
            travel.head_for(false, turned);
            assert_eq!(travel.at(turned), before);
            for at in 0..=200 {
                let knob = travel.at(turned + ms(at));
                assert!(width(knob) >= 10., "{knob:?}");
                assert!(knob.left >= 4. && knob.right <= 32., "{knob:?}");
            }
            assert_eq!(travel.at(turned + ms(200)), Knob::OFF);
        }
    }
}

//! How long things take and how they ease. Nothing overshoots, and nothing
//! moves while the window is in the background or Windows' animation effects
//! are off (the app tells GPUI with [`gpui::App::set_reduce_motion`]).

use std::time::{Duration, Instant};

use gpui::{App, ElementId, Hsla, Pixels, Rgba, SpringConfig, Window, px};

use crate::theme::ActiveTheme;

/// Hover fills, checks, menus opening.
pub const FAST: Duration = Duration::from_millis(120);
/// Menus closing.
pub const LEAVE: Duration = Duration::from_millis(80);
/// Pages, ordinary switches, orange coming and going.
pub const MOVE: Duration = Duration::from_millis(160);
/// How long the Stretch switch moves before the screen is asked to change.
pub const BEFORE_SCREEN_CHANGE: Duration = Duration::from_millis(120);

/// The sidebar pill: critically damped, settled in about 200 ms.
pub const PILL: SpringConfig = SpringConfig::new(987., 62.8, 1.);

/// How far below its place something still is that rises 4 px as it appears.
/// Whole pixels, so its text and its edges move together.
pub(crate) fn rise(shown: f32, window: &Window) -> Pixels {
    let scale = window.scale_factor();
    px(((1. - shown) * 4. * scale).round() / scale)
}

/// Starts fast and lands softly.
pub fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// Starts slowly and is gone at full speed, for words that leave.
pub(crate) fn ease_in(t: f32) -> f32 {
    t.powi(3)
}

pub(crate) fn allowed(window: &Window, cx: &App) -> bool {
    window.is_window_active() && !cx.reduce_motion()
}

/// A value that can be part of the way to another.
pub(crate) trait Blend: Copy + PartialEq + 'static {
    fn blend(self, to: Self, t: f32) -> Self;
}

impl Blend for f32 {
    fn blend(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

/// Through sRGB with the alpha multiplied in, the way browsers do it.
impl Blend for Hsla {
    fn blend(self, to: Self, t: f32) -> Self {
        let (from, to) = (Rgba::from(self), Rgba::from(to));
        let a = from.a.blend(to.a, t);
        if a <= 0. {
            return Rgba { a: 0., ..to }.into();
        }
        let channel = |x: f32, y: f32| (x * from.a).blend(y * to.a, t) / a;
        Rgba {
            r: channel(from.r, to.r),
            g: channel(from.g, to.g),
            b: channel(from.b, to.b),
            a,
        }
        .into()
    }
}

/// A value on its way to a target. A new target starts from wherever the value
/// is by then, so interrupting it half way never makes it jump.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tween<T> {
    from: T,
    to: T,
    start: Instant,
    duration: Duration,
    ease: fn(f32) -> f32,
}

impl<T: Blend> Tween<T> {
    pub fn resting(at: T, now: Instant) -> Self {
        Self {
            from: at,
            to: at,
            start: now,
            duration: Duration::ZERO,
            ease: ease_out,
        }
    }

    pub fn easing(mut self, ease: fn(f32) -> f32) -> Self {
        self.ease = ease;
        self
    }

    pub fn at(&self, now: Instant) -> T {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= self.duration {
            return self.to;
        }
        let t = elapsed.as_secs_f32() / self.duration.as_secs_f32();
        self.from.blend(self.to, (self.ease)(t))
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        now < self.start + self.duration
    }

    /// Heads for `to` after `delay`. Does nothing when it already does.
    pub fn head_for(&mut self, to: T, delay: Duration, duration: Duration, now: Instant) {
        if self.to != to {
            self.from = self.at(now);
            self.to = to;
            self.start = now + delay;
            self.duration = duration;
        }
    }

    pub fn jump(&mut self, to: T) {
        self.from = to;
        self.to = to;
        self.duration = Duration::ZERO;
    }
}

/// Where a value is now on its way to `target`. It is remembered under `key` for
/// as long as the control is on screen; the first time it is simply there.
pub(crate) fn follow(
    key: impl Into<ElementId>,
    target: f32,
    duration: Duration,
    window: &mut Window,
    cx: &App,
) -> f32 {
    follow_in((), key.into(), target, duration, window, cx)
}

/// The same for a color. The change between light and dark is never animated.
pub(crate) fn follow_color(
    key: impl Into<ElementId>,
    target: Hsla,
    duration: Duration,
    window: &mut Window,
    cx: &App,
) -> Hsla {
    follow_in(cx.theme().dark, key.into(), target, duration, window, cx)
}

/// Jumps to the target instead of moving when `scene` is not the same as before.
fn follow_in<T: Blend, S: PartialEq + 'static>(
    scene: S,
    key: ElementId,
    target: T,
    duration: Duration,
    window: &mut Window,
    cx: &App,
) -> T {
    let now = cx.background_executor().now();
    window.with_global_id(key, |id, window| {
        window.with_element_state(id, |state: Option<(Tween<T>, S)>, window| {
            let mut tween = match state {
                Some((tween, before)) if before == scene && allowed(window, cx) => tween,
                _ => Tween::resting(target, now),
            };
            tween.head_for(target, Duration::ZERO, duration, now);
            if tween.is_moving(now) {
                window.request_animation_frame();
            }
            (tween.at(now), (tween, scene))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_tween_starts_and_ends_exactly_on_its_values() {
        let now = Instant::now();
        let mut tween = Tween::resting(4., now);
        assert!(!tween.is_moving(now));
        tween.head_for(16., 30 * MS, 100 * MS, now);
        assert_eq!(tween.at(now + 30 * MS), 4.);
        assert!(tween.is_moving(now + 129 * MS));
        assert_eq!(tween.at(now + 130 * MS), 16.);
        assert!(!tween.is_moving(now + 130 * MS));
    }

    #[test]
    fn turning_back_half_way_does_not_jump() {
        let now = Instant::now();
        let mut tween = Tween::resting(0., now);
        tween.head_for(1., Duration::ZERO, 100 * MS, now);
        let half = now + 50 * MS;
        let before = tween.at(half);
        tween.head_for(0., Duration::ZERO, 100 * MS, half);
        assert_eq!(tween.at(half), before);
        assert_eq!(tween.at(half + 100 * MS), 0.);
    }

    #[test]
    fn colors_fade_without_darkening_when_one_is_transparent() {
        let white = gpui::white();
        let halfway = Rgba::from(Blend::blend(white.opacity(0.), white, 0.5));
        assert!((halfway.r - 1.).abs() < 0.001 && (halfway.a - 0.5).abs() < 0.001);
    }
}

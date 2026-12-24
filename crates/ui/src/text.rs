//! Text that changes in place.

use std::time::{Duration, Instant};

use gpui::{App, ElementId, IntoElement, RenderOnce, SharedString, Window, div, prelude::*, text};

use crate::motion::{self, LEAVE, Tween, ease_in};

/// One line that swaps its words: the old ones leave in 80 ms, the new ones
/// arrive in 140 after a 40 ms wait. Nothing slides. Cut with … when too long.
#[derive(IntoElement)]
pub struct FadeText {
    id: ElementId,
    text: SharedString,
}

impl FadeText {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
        }
    }
}

/// The words on screen and the ones before them.
struct Words {
    now: SharedString,
    arriving: Tween<f32>,
    before: SharedString,
    leaving: Tween<f32>,
}

impl Words {
    const ARRIVE_AFTER: Duration = Duration::from_millis(40);
    const ARRIVE: Duration = Duration::from_millis(140);

    fn resting(text: SharedString, at: Instant) -> Self {
        Self {
            now: text,
            arriving: Tween::resting(1., at),
            before: SharedString::default(),
            leaving: Tween::resting(0., at).easing(ease_in),
        }
    }

    fn change_to(&mut self, text: SharedString, at: Instant) {
        if self.now == text {
            return;
        }
        // Words that never got to show have nothing to leave. The ones before
        // them are still on their way out.
        let seen = self.arriving.at(at);
        let last = std::mem::replace(&mut self.now, text);
        if seen > 0. {
            self.before = last;
            self.leaving.jump(seen);
            self.leaving.head_for(0., Duration::ZERO, LEAVE, at);
        }
        self.arriving.jump(0.);
        self.arriving
            .head_for(1., Self::ARRIVE_AFTER, Self::ARRIVE, at);
    }

    fn is_moving(&self, at: Instant) -> bool {
        self.arriving.is_moving(at) || self.leaving.is_moving(at)
    }
}

impl RenderOnce for FadeText {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let at = cx.background_executor().now();
        let key = ElementId::from((self.id.clone(), "words"));
        let text = self.text.clone();
        let (arriving, before, leaving) = window.with_global_id(key, |id, window| {
            window.with_element_state(id, |words: Option<Words>, window| {
                let mut words = words
                    .filter(|_| motion::allowed(window, cx))
                    .unwrap_or_else(|| Words::resting(text.clone(), at));
                words.change_to(text, at);
                if words.is_moving(at) {
                    window.request_animation_frame();
                }
                let frame = (
                    words.arriving.at(at),
                    words.before.clone(),
                    words.leaving.at(at),
                );
                (frame, words)
            })
        });
        div()
            .id(self.id)
            .relative()
            .child(
                div()
                    .truncate()
                    .opacity(arriving)
                    .child(text!(id = "text", self.text)),
            )
            .when(leaving > 0., |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .truncate()
                        .opacity(leaving)
                        .child(before),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_change_twice_fade_from_what_was_seen() {
        let start = Instant::now();
        let ms = |ms| start + Duration::from_millis(ms);
        let mut words = Words::resting("Native".into(), start);
        words.change_to("Going native".into(), start);
        assert_eq!(
            (words.arriving.at(ms(40)), words.leaving.at(start)),
            (0., 1.)
        );

        // Before the new words show, the old ones just go on leaving.
        words.change_to("Refused".into(), ms(30));
        assert_eq!(words.before, "Native");
        assert!(words.leaving.at(ms(30)) < 1.);

        words.change_to("Native".into(), ms(120));
        assert_eq!(words.before, "Refused");
        let seen = words.leaving.at(ms(120));
        assert!(seen > 0. && seen < 1., "{seen}");
        assert_eq!(words.leaving.at(ms(200)), 0.);
        assert_eq!(words.arriving.at(ms(300)), 1.);
        assert!(!words.is_moving(ms(300)));
    }
}

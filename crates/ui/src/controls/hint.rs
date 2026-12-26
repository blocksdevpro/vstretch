//! The small label that names a control, or says which keys do the same, once
//! the pointer has rested on it.

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{
    Anchor, AnyView, App, AppContext, Bounds, Context, IntoElement, Pixels, Render, SharedString,
    Window, anchored, div, point, prelude::*, px,
};

use crate::{
    motion::{self, FAST, Tween},
    paint::floating,
    theme::{self, ActiveTheme, CAPTION, RADIUS_CONTROL, TypeSize},
};

/// Long enough that nobody sees one on the way to something else.
pub(crate) const REST: Duration = Duration::from_millis(600);
/// Between the control and its hint.
const GAP: Pixels = px(6.);
/// Between a hint and the window's edge.
const MARGIN: Pixels = px(8.);

/// Which side of the control has room for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Above,
    Below,
    Right,
}

#[derive(Debug, Clone)]
pub struct Hint {
    text: SharedString,
    keys: Option<SharedString>,
}

impl Hint {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            keys: None,
        }
    }

    /// The keys that do the same, such as `Ctrl+1`.
    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys = Some(keys.into());
        self
    }

    /// The hint next to `control`, wherever that is while it shows.
    pub(crate) fn show(
        self,
        side: Side,
        control: Rc<Cell<Bounds<Pixels>>>,
        cx: &mut App,
    ) -> AnyView {
        let now = cx.background_executor().now();
        let mut shown = Tween::resting(0., now);
        shown.head_for(1., Duration::ZERO, FAST, now);
        cx.new(|_| Shown {
            hint: self,
            side,
            control,
            shown,
        })
        .into()
    }
}

struct Shown {
    hint: Hint,
    side: Side,
    control: Rc<Cell<Bounds<Pixels>>>,
    shown: Tween<f32>,
}

impl Render for Shown {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let now = cx.background_executor().now();
        if !motion::allowed(window, cx) {
            self.shown.jump(1.);
        }
        if self.shown.is_moving(now) {
            window.request_animation_frame();
        }
        let (corner, anchor, offset) = match self.side {
            Side::Above => (Anchor::TopCenter, Anchor::BottomCenter, (px(0.), -GAP)),
            Side::Below => (Anchor::BottomCenter, Anchor::TopCenter, (px(0.), GAP)),
            Side::Right => (Anchor::RightCenter, Anchor::LeftCenter, (GAP, px(0.))),
        };
        // It is drawn apart from the page, so it needs the font again.
        let panel = floating(RADIUS_CONTROL, 6., 16., 4., theme)
            .opacity(self.shown.at(now))
            .flex()
            .gap_2()
            .px_2()
            .py(px(4.))
            .font_family(theme::FONT)
            .font_features(theme::font_features())
            .type_size(CAPTION)
            .text_color(theme.text)
            .whitespace_nowrap()
            .debug_selector(|| "hint".into())
            .child(self.hint.text.clone())
            .children(
                self.hint
                    .keys
                    .clone()
                    .map(|keys| div().text_color(theme.faint).child(keys)),
            );
        anchored()
            .attach(self.control.get(), corner)
            .anchor(anchor)
            .offset(point(offset.0, offset.1))
            .snap_to_window_with_margin(MARGIN)
            .child(panel)
    }
}

//! The list a select opens: where it goes, what is highlighted, and how it
//! appears and leaves.

use std::{
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Position, ScrollHandle, SharedString, Size,
    Style, Window, div, point, prelude::*, px, relative,
};

use crate::{
    motion::{self, FAST, LEAVE, Tween},
    paint::floating,
    theme::{ActiveTheme, BODY, RADIUS_SURFACE, TypeSize},
};

pub(super) const ITEM_HEIGHT: Pixels = px(28.);
const PADDING: Pixels = px(4.);
/// Between the button and its list.
const GAP: Pixels = px(4.);
/// Kept free around the list, at the window's edges.
const MARGIN: Pixels = px(8.);

/// Digits typed closer together than this belong to one number.
const TYPING: Duration = Duration::from_millis(800);

/// Whether a list is open and what is highlighted in it.
pub(super) struct Menu {
    open: bool,
    pub highlighted: Option<usize>,
    pub scroll: ScrollHandle,
    typed: String,
    typed_at: Instant,
    shown: Tween<f32>,
}

impl Menu {
    pub fn closed(now: Instant) -> Self {
        Self {
            open: false,
            highlighted: None,
            scroll: ScrollHandle::new(),
            typed: String::new(),
            typed_at: now,
            shown: Tween::resting(0., now),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens with the option in use in view. Only the keyboard needs something
    /// highlighted before it moves.
    pub fn open(&mut self, selected: usize, highlighted: Option<usize>, now: Instant) {
        self.open = true;
        self.highlighted = highlighted;
        self.typed.clear();
        self.scroll = ScrollHandle::new();
        self.scroll.scroll_to_item(highlighted.unwrap_or(selected));
        self.shown.head_for(1., Duration::ZERO, FAST, now);
    }

    pub fn close(&mut self, now: Instant) {
        self.open = false;
        self.shown.head_for(0., Duration::ZERO, LEAVE, now);
    }

    /// Moves the highlight and keeps it in view.
    pub fn highlight(&mut self, index: usize) {
        self.highlighted = Some(index);
        self.scroll.scroll_to_item(index);
    }

    /// Finds the option that starts with what has been typed.
    pub fn typed(&mut self, text: &str, options: &[SharedString], now: Instant) -> Option<usize> {
        if now.saturating_duration_since(self.typed_at) > TYPING {
            self.typed.clear();
        }
        self.typed_at = now;
        self.typed.push_str(text);
        let found = starting_with(&self.typed, options);
        if found.is_none() {
            // It may be the start of another one.
            self.typed = text.to_owned();
            return starting_with(text, options);
        }
        found
    }

    /// How much of the list is there, from 0 to 1.
    pub fn shown(&mut self, window: &Window, cx: &App) -> f32 {
        if !motion::allowed(window, cx) {
            self.shown.jump(f32::from(u8::from(self.open)));
        }
        let now = cx.background_executor().now();
        if self.shown.is_moving(now) {
            window.request_animation_frame();
        }
        self.shown.at(now)
    }
}

fn starting_with(typed: &str, options: &[SharedString]) -> Option<usize> {
    let typed = typed.to_lowercase();
    options
        .iter()
        .position(|option| option.to_lowercase().starts_with(&typed))
}

/// Where the list goes: under the button when it fits there, otherwise on the
/// side with more room, cut to that room. Its right edge meets the button's.
fn vertical(button: Range<Pixels>, height: Pixels, window: Pixels) -> Range<Pixels> {
    let below = (window - MARGIN - (button.end + GAP)).max(px(0.));
    let above = (button.start - GAP - MARGIN).max(px(0.));
    if height <= below || below >= above {
        let top = button.end + GAP;
        top..top + height.min(below)
    } else {
        let bottom = button.start - GAP;
        bottom - height.min(above)..bottom
    }
}

fn left(button_right: Pixels, width: Pixels, window: Pixels) -> Pixels {
    let furthest = window - MARGIN - width;
    (button_right - width).min(furthest).max(MARGIN)
}

type Close = Rc<dyn Fn(&mut App)>;

/// Hangs a list from the button it is a child of, over everything else.
pub(super) struct Popup {
    pub items: usize,
    /// Everything inside the frame. Taken when the list is laid out.
    pub list: Option<AnyElement>,
    pub shown: f32,
    /// Called for a click or a scroll anywhere else. `None` once it is leaving
    /// and no longer answers.
    pub on_close: Option<Close>,
}

impl Element for Popup {
    type RequestLayoutState = ();
    type PrepaintState = ();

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
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        style.inset.top = px(0.).into();
        style.inset.left = px(0.).into();
        style.size = Size {
            width: relative(1.).into(),
            height: relative(1.).into(),
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        button: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        /// Over dialogs, which can hold selects too.
        const LAYER: usize = 2;

        let Some(list) = self.list.take() else {
            return;
        };
        let theme = cx.theme();
        let room = window.viewport_size();
        let whole = ITEM_HEIGHT * self.items as f32 + PADDING * 2.;
        let rows = vertical(button.top()..button.bottom(), whole, room.height);

        let leaving = self.on_close.is_none();
        let mut panel = floating(RADIUS_SURFACE, 12., 28., 8., theme)
            .min_w(button.size.width)
            .max_w(room.width - MARGIN * 2.)
            .h(rows.end - rows.start)
            .p(PADDING)
            .type_size(BODY)
            .text_color(theme.text)
            .opacity(self.shown)
            .when(!leaving, |this| this.occlude())
            .child(list)
            .into_any_element();
        let size = panel.layout_as_root(AvailableSpace::min_size(), window, cx);

        if let Some(on_close) = self.on_close.take() {
            // Takes the click, so it can't press what lies under it. Scrolling
            // goes on to the page.
            let on_scroll = on_close.clone();
            let mut around = div()
                .size_full()
                .block_mouse_except_scroll()
                .on_any_mouse_down(move |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                    on_close(cx);
                })
                .on_scroll(move |_, _, cx| on_scroll(cx))
                .into_any_element();
            around.layout_as_root(room.map(AvailableSpace::Definite), window, cx);
            window.defer_draw(around, point(px(0.), px(0.)), LAYER, None);
        }

        let origin = point(
            left(button.right(), size.width, room.width),
            rows.start + motion::rise(self.shown, window),
        );
        window.defer_draw(panel, origin, LAYER, None);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Pixels = px(448.);

    #[test]
    fn opens_below_when_there_is_room() {
        assert_eq!(
            vertical(px(100.)..px(132.), px(92.), WINDOW),
            px(136.)..px(228.)
        );
    }

    #[test]
    fn opens_above_near_the_bottom() {
        assert_eq!(
            vertical(px(380.)..px(412.), px(92.), WINDOW),
            px(284.)..px(376.)
        );
    }

    #[test]
    fn a_long_list_is_cut_to_the_larger_side() {
        assert_eq!(
            vertical(px(100.)..px(132.), px(900.), WINDOW),
            px(136.)..px(440.)
        );
        assert_eq!(
            vertical(px(300.)..px(332.), px(900.), WINDOW),
            px(8.)..px(296.)
        );
    }

    #[test]
    fn a_window_with_no_room_gives_an_empty_list_rather_than_a_negative_one() {
        assert_eq!(
            vertical(px(4.)..px(36.), px(92.), px(40.)),
            px(40.)..px(40.)
        );
    }

    #[test]
    fn right_edges_meet_unless_that_leaves_the_window() {
        assert_eq!(left(px(700.), px(208.), px(780.)), px(492.));
        assert_eq!(left(px(120.), px(208.), px(780.)), px(8.));
        assert_eq!(left(px(790.), px(208.), px(780.)), px(564.));
    }

    #[test]
    fn typing_finds_sizes_by_their_first_digits() {
        let options: Vec<SharedString> = ["1024 × 768", "1280 × 960", "1440 × 1080", "720 × 480"]
            .into_iter()
            .map(SharedString::from)
            .collect();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut menu = Menu::closed(start);
        assert_eq!(menu.typed("1", &options, at(0)), Some(0));
        assert_eq!(menu.typed("4", &options, at(200)), Some(2));
        // Nothing starts with 147, so 7 starts afresh.
        assert_eq!(menu.typed("7", &options, at(400)), Some(3));
        // A pause does too.
        assert_eq!(menu.typed("1", &options, at(1500)), Some(0));
        assert_eq!(menu.typed("9", &options, at(1600)), None);
    }
}

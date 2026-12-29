//! The sheet a page sits on, its header, and the labels between cards.

use std::time::Duration;

use gpui::{
    AnyElement, App, Div, ElementId, FontWeight, IntoElement, ParentElement, Pixels, RenderOnce,
    Role, ScrollHandle, SharedString, Stateful, Window, div, point, prelude::*, px, text,
};

use super::scroll::with_bar;
use crate::{
    controls::keys::{First, Last, PAGE, PageDown, PageUp},
    motion::{self, MOVE, Tween},
    theme::{ActiveTheme, CAPTION, HEADING, RADIUS_SURFACE, TEXT_INSET, TypeSize},
};

/// The scrolling sheet beside the sidebar. A new `key` starts at the top, fades
/// in and rises 4 px; the old page goes at once.
#[derive(IntoElement)]
pub struct Page {
    key: ElementId,
    children: Vec<AnyElement>,
}

impl Page {
    pub fn new(key: impl Into<ElementId>) -> Self {
        Self {
            key: key.into(),
            children: Vec::new(),
        }
    }
}

impl ParentElement for Page {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

/// Lasts as long as the window shows any page, to tell a new one from the same.
struct State {
    key: ElementId,
    scroll: ScrollHandle,
    shown: Tween<f32>,
}

impl RenderOnce for Page {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let now = cx.background_executor().now();
        let state = window.use_keyed_state("page", cx, |_, _| State {
            key: self.key.clone(),
            scroll: ScrollHandle::new(),
            shown: Tween::resting(1., now),
        });
        let (scroll, shown) = state.update(cx, |state, cx| {
            if state.key != self.key {
                state.key = self.key.clone();
                state.scroll = ScrollHandle::new();
                state.shown.jump(0.);
                state.shown.head_for(1., Duration::ZERO, MOVE, now);
            }
            if !motion::allowed(window, cx) {
                state.shown.jump(1.);
            }
            if state.shown.is_moving(now) {
                window.request_animation_frame();
            }
            (state.scroll.clone(), state.shown.at(now))
        });

        let column = div()
            .relative()
            .top(motion::rise(shown, window))
            .opacity(shown)
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(716.))
            .mx_auto()
            .px(px(24.))
            .pt(px(24.))
            .pb(px(32.))
            .children(self.children);
        let bar = ElementId::from((self.key.clone(), "bar"));
        let area = answer_scroll_keys(div().id(self.key), &scroll)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .child(column);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(RADIUS_SURFACE)
            .bg(theme.page)
            .child(with_bar(bar, &scroll, px(4.), area, window, cx))
    }
}

/// Page Up, Page Down, Home and End scroll while the focus is on the page.
pub(super) fn answer_scroll_keys(area: Stateful<Div>, scroll: &ScrollHandle) -> Stateful<Div> {
    /// What stays in view of the last page after turning to the next.
    const OVERLAP: Pixels = px(40.);

    let scroll_to = |to: fn(&ScrollHandle) -> Pixels| {
        let scroll = scroll.clone();
        move |window: &mut Window| {
            let y = to(&scroll).clamp(-scroll.max_offset().y, px(0.));
            scroll.set_offset(point(px(0.), y));
            window.refresh();
        }
    };
    let up = scroll_to(|scroll| scroll.offset().y + scroll.bounds().size.height - OVERLAP);
    let down = scroll_to(|scroll| scroll.offset().y - scroll.bounds().size.height + OVERLAP);
    let first = scroll_to(|_| px(0.));
    let last = scroll_to(|scroll| -scroll.max_offset().y);
    area.key_context(PAGE)
        .on_action(move |_: &PageUp, window, _| up(window))
        .on_action(move |_: &PageDown, window, _| down(window))
        .on_action(move |_: &First, window, _| first(window))
        .on_action(move |_: &Last, window, _| last(window))
}

/// The page's name, with at most one button at its right.
#[derive(IntoElement)]
pub struct PageHeader {
    title: SharedString,
    action: Option<AnyElement>,
}

impl PageHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            action: None,
        }
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl RenderOnce for PageHeader {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .h(px(32.))
            .flex_none()
            .mb(px(12.))
            .px(TEXT_INSET)
            .flex()
            .items_center()
            .child(
                div()
                    .id("heading")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(self.title.clone())
                    .flex_1()
                    .heading_size(HEADING)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.title),
            )
            .children(self.action)
    }
}

/// Names the card below it.
#[derive(IntoElement)]
pub struct SectionLabel {
    text: SharedString,
    first: bool,
}

impl SectionLabel {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            first: false,
        }
    }

    /// Directly under the page header, so it needs no space above.
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }
}

impl RenderOnce for SectionLabel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .px(TEXT_INSET)
            .pb_2()
            .when(!self.first, |this| this.pt(px(26.)))
            .type_size(CAPTION)
            .font_weight(FontWeight::MEDIUM)
            .text_color(cx.theme().muted)
            .child(text!(id = self.text.clone(), self.text))
    }
}

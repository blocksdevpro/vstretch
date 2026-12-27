//! A button that opens a short list to choose from.

use std::rc::Rc;

use gpui::{
    App, Div, ElementId, Entity, IntoElement, KeyDownEvent, RenderOnce, Role, SharedString,
    Stateful, Window, div, prelude::*, px,
};

use super::{
    OnChange, OnChoose,
    keys::{Accept, Dismiss, Down, First, Last, PageDown, PageUp, SELECT, SELECT_OPEN, Up},
    menu::{ITEM_HEIGHT, Menu, Popup},
    press::Press,
};
use crate::{
    assets::{Icon, IconName},
    layout::scroll::with_bar,
    paint::Ring,
    theme::{ActiveTheme, BODY, CONTROL_HEIGHT, RADIUS_CONTROL, RADIUS_INNER, TypeSize},
};

/// Opens below its button, or above when there is no room. Closes on a choice,
/// Escape, a click elsewhere, or when the window loses focus. Arrow keys,
/// Home, End and Enter work.
#[derive(IntoElement)]
pub struct Select {
    id: ElementId,
    label: SharedString,
    options: Vec<SharedString>,
    selected: usize,
    disabled: bool,
    on_change: Option<OnChange<usize>>,
}

impl Select {
    /// `label` is for screen readers; the row shows its own title.
    pub fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        options: Vec<SharedString>,
        selected: usize,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            options,
            selected,
            disabled: false,
            on_change: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the option's index, only when it is a different one.
    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Select {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let press = Press::new(&self.id, self.disabled, window, cx);
        let now = cx.background_executor().now();
        let menu = window.use_keyed_state((self.id.clone(), "menu"), cx, |_, _| Menu::closed(now));
        let list = List {
            id: self.id.clone(),
            menu: menu.clone(),
            options: self.options.into(),
            selected: self.selected,
            on_change: self.on_change.map(Rc::from),
        };

        let (open, shown) = menu.update(cx, |menu, cx| {
            let attended = press.focus.is_focused(window) && window.is_window_active();
            if menu.is_open() && (self.disabled || !attended || list.options.is_empty()) {
                menu.close(now);
            }
            menu.highlighted = menu.highlighted.filter(|&index| index < list.options.len());
            (menu.is_open(), menu.shown(window, cx))
        });

        let resting = if open { theme.hover } else { theme.track };
        let fill = press.fade("fill", resting, theme.hover, theme.press, window, cx);
        let value = list.options.get(self.selected).cloned().unwrap_or_default();
        let focus = press.focus.clone();
        let element = press
            .element(Role::ComboBox, self.label)
            .aria_expanded(open)
            .aria_value(value.clone())
            .h(CONTROL_HEIGHT)
            .flex_none()
            .min_w(px(208.))
            .pl(px(10.))
            .pr(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .rounded(RADIUS_CONTROL)
            .type_size(BODY)
            .text_color(theme.text)
            .whitespace_nowrap()
            .bg(fill)
            .child(value)
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(14.))
                    .color(theme.muted),
            )
            .when(self.disabled, |this| this.opacity(0.4))
            .when(!self.disabled, |this| {
                let list = list.clone();
                list.clone().answer_keys(this, open).on_click({
                    move |event, window, cx| {
                        window.focus(&focus, cx);
                        let highlighted = event.is_keyboard().then_some(list.selected);
                        list.open(highlighted, cx);
                    }
                })
            })
            .when(shown > 0., |this| {
                this.child(Popup {
                    items: list.options.len(),
                    list: Some(list.element(window, cx).into_any_element()),
                    shown,
                    on_close: open.then(|| {
                        let menu = menu.clone();
                        Rc::new(move |cx: &mut App| close(&menu, cx)) as Rc<_>
                    }),
                })
            });
        // While the list is open, what is highlighted in it shows the focus.
        let ring = (!open).then_some(Ring::Around(RADIUS_CONTROL));
        press.watch(ring, element)
    }
}

fn close(menu: &Entity<Menu>, cx: &mut App) {
    let now = cx.background_executor().now();
    menu.update(cx, |menu, cx| {
        menu.close(now);
        cx.notify();
    });
}

/// The options and the state of their list, as every handler needs them.
#[derive(Clone)]
struct List {
    id: ElementId,
    menu: Entity<Menu>,
    options: Rc<[SharedString]>,
    selected: usize,
    on_change: Option<OnChoose>,
}

impl List {
    fn open(&self, highlighted: Option<usize>, cx: &mut App) {
        if self.options.is_empty() {
            return;
        }
        let now = cx.background_executor().now();
        self.menu.update(cx, |menu, cx| {
            menu.open(self.selected, highlighted, now);
            cx.notify();
        });
    }

    fn choose(&self, index: usize, window: &mut Window, cx: &mut App) {
        close(&self.menu, cx);
        if index < self.options.len()
            && index != self.selected
            && let Some(on_change) = &self.on_change
        {
            on_change(index, window, cx);
        }
    }

    /// Moves the highlight by this many options, stopping at the ends. Opens the
    /// list first when it is closed.
    fn step(&self, by: isize, cx: &mut App) {
        if self.options.is_empty() {
            return;
        }
        if !self.menu.read(cx).is_open() {
            return self.open(Some(self.selected), cx);
        }
        self.menu.update(cx, |menu, cx| {
            let from = menu.highlighted.unwrap_or(self.selected);
            let last = self.options.len().saturating_sub(1);
            menu.highlight(from.saturating_add_signed(by).min(last));
            cx.notify();
        });
    }

    /// How many options Page Up and Page Down move by.
    fn page(&self, cx: &App) -> isize {
        let height = self.menu.read(cx).scroll.bounds().size.height;
        ((height / ITEM_HEIGHT) as isize - 1).max(1)
    }

    fn answer_keys(self, button: Stateful<Div>, open: bool) -> Stateful<Div> {
        let step = |by: fn(&Self, &App) -> isize| {
            let list = self.clone();
            move |cx: &mut App| list.step(by(&list, cx), cx)
        };
        let (up, down) = (step(|_, _| -1), step(|_, _| 1));
        let (page_up, page_down) = (step(|list, cx| -list.page(cx)), step(Self::page));
        let (first, last) = (step(|_, _| isize::MIN), step(|_, _| isize::MAX));
        let menu = self.menu.clone();
        let accept = self.clone();
        button
            .key_context(if open { SELECT_OPEN } else { SELECT })
            .on_action(move |_: &Up, _, cx| up(cx))
            .on_action(move |_: &Down, _, cx| down(cx))
            .on_action(move |_: &PageUp, _, cx| page_up(cx))
            .on_action(move |_: &PageDown, _, cx| page_down(cx))
            .on_action(move |_: &First, _, cx| first(cx))
            .on_action(move |_: &Last, _, cx| last(cx))
            .on_action(move |_: &Dismiss, _, cx| close(&menu, cx))
            .on_action(move |_: &Accept, window, cx| {
                let highlighted = accept.menu.read(cx).highlighted;
                accept.choose(highlighted.unwrap_or(accept.selected), window, cx);
            })
            .on_key_down(move |event: &KeyDownEvent, _, cx| self.typed(event, cx))
    }

    /// Typing goes to the option that starts that way. It never chooses by
    /// itself, because a choice can change the screen.
    fn typed(&self, event: &KeyDownEvent, cx: &mut App) {
        let key = &event.keystroke;
        let Some(text) = key.key_char.as_deref() else {
            return;
        };
        let shortcut = key.modifiers.control || key.modifiers.alt || key.modifiers.platform;
        if shortcut || !text.chars().all(char::is_alphanumeric) {
            return;
        }
        cx.stop_propagation();
        if !self.menu.read(cx).is_open() {
            self.open(Some(self.selected), cx);
        }
        let now = cx.background_executor().now();
        self.menu.update(cx, |menu, cx| {
            if let Some(found) = menu.typed(text, &self.options, now) {
                menu.highlight(found);
                cx.notify();
            }
        });
    }

    fn element(&self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let menu = self.menu.read(cx);
        let (highlighted, scroll) = (menu.highlighted, menu.scroll.clone());
        let count = self.options.len();
        let list = div()
            .id("options")
            .role(Role::ListBox)
            .size_full()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .children(self.options.iter().enumerate().map(|(index, option)| {
                let list = self.clone();
                let menu = self.menu.clone();
                let lit = highlighted == Some(index);
                div()
                    .id(index)
                    .role(Role::ListBoxOption)
                    .aria_label(option.clone())
                    .aria_selected(index == self.selected)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
                    .when(lit, |this| this.aria_active_descendant().bg(theme.track))
                    .h(ITEM_HEIGHT)
                    .flex_none()
                    .pl(px(6.))
                    .pr(px(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .rounded(RADIUS_INNER)
                    .whitespace_nowrap()
                    .child(option.clone())
                    .when(index == self.selected, |this| {
                        this.child(Icon::new(IconName::Check).size(px(14.)))
                    })
                    .on_mouse_move(move |_, _, cx| {
                        if menu.read(cx).is_open() && menu.read(cx).highlighted != Some(index) {
                            menu.update(cx, |menu, cx| {
                                menu.highlighted = Some(index);
                                cx.notify();
                            });
                        }
                    })
                    .on_click(move |_, window, cx| {
                        if list.menu.read(cx).is_open() {
                            list.choose(index, window, cx);
                        }
                    })
            }));
        with_bar((self.id.clone(), "bar"), &scroll, px(0.), list, window, cx)
    }
}

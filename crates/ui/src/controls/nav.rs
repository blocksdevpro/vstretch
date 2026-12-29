//! The sidebar's list of pages, with one pill that travels between them.

use std::rc::Rc;

use gpui::{
    AnimationExt, App, Bounds, ElementId, FocusHandle, FontWeight, IntoElement, Pixels, RenderOnce,
    Role, SharedString, SpringAnimation, SpringPlayback, Window, canvas, div, point, prelude::*,
    px, size,
};

use super::{
    OnChange, OnChoose,
    hint::{Hint, Side},
    keys::{Down, NAV, Up},
    press::Press,
};
use crate::{
    assets::{Icon, IconName},
    motion::{self, PILL},
    paint::{Ring, fill_between_pixels},
    theme::{ActiveTheme, BODY, RADIUS_CONTROL, TypeSize},
};

const HEIGHT: Pixels = px(34.);
const GAP: Pixels = px(2.);

#[derive(IntoElement)]
pub struct NavList {
    id: ElementId,
    items: Vec<(IconName, SharedString, Option<SharedString>)>,
    selected: usize,
    on_change: Option<OnChange<usize>>,
}

impl NavList {
    pub fn new(id: impl Into<ElementId>, selected: usize) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            selected,
            on_change: None,
        }
    }

    pub fn item(mut self, icon: IconName, label: impl Into<SharedString>) -> Self {
        self.items.push((icon, label.into(), None));
        self
    }

    /// The keys that open the last item, which its hint shows.
    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        if let Some((.., last)) = self.items.last_mut() {
            *last = Some(keys.into());
        }
        self
    }

    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for NavList {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let presses: Vec<Press> = (0..self.items.len())
            .map(|index| {
                let id = ElementId::from((self.id.clone(), index.to_string()));
                Press::new(&id, false, window, cx)
            })
            .collect();
        let handles: Vec<FocusHandle> = presses.iter().map(|press| press.focus.clone()).collect();
        let on_change: Option<OnChoose> = self.on_change.map(Rc::from);
        let selected = self.selected;
        let pill = (selected < self.items.len()).then(|| pill(selected, window, cx));

        let mut list = div()
            .id(self.id)
            .role(Role::TabList)
            .relative()
            .flex()
            .flex_col()
            .gap(GAP)
            .children(pill);
        for (index, (press, (icon, label, keys))) in presses.into_iter().zip(self.items).enumerate()
        {
            let on_change = on_change.clone().filter(|_| index != selected);
            list = list.child(
                Item {
                    index,
                    icon,
                    label,
                    keys,
                    current: index == selected,
                }
                .render(press, &handles, on_change, window, cx),
            );
        }
        list
    }
}

struct Item {
    index: usize,
    icon: IconName,
    label: SharedString,
    keys: Option<SharedString>,
    current: bool,
}

impl Item {
    fn render(
        self,
        press: Press,
        handles: &[FocusHandle],
        on_change: Option<OnChoose>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let clear = theme.text.opacity(0.);
        let (over, down) = if self.current {
            // The pill is its fill.
            (clear, clear)
        } else {
            (theme.track, theme.selected)
        };
        let fill = press.fade("fill", clear, over, down, window, cx);
        let text = if self.current {
            theme.text
        } else {
            theme.muted
        };
        let text = press.fade("text", text, text, text, window, cx);
        let index = self.index;
        let hint = self
            .keys
            .map(|keys| Hint::new(self.label.clone()).keys(keys));
        let element = press
            .element(Role::Tab, self.label.clone())
            .aria_selected(self.current)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(handles.len())
            .key_context(NAV)
            .on_action(focus_on::<Up>(handles, index.checked_sub(1)))
            .on_action(focus_on::<Down>(handles, Some(index + 1)))
            .h(HEIGHT)
            .px_2()
            .flex()
            .items_center()
            .gap_3()
            .rounded(RADIUS_CONTROL)
            .type_size(BODY)
            .font_weight(FontWeight::MEDIUM)
            .bg(fill)
            .text_color(text)
            .child(Icon::new(self.icon))
            .child(self.label)
            .when_some(on_change, |this, handler| {
                this.on_click(move |_, window, cx| handler(index, window, cx))
            });
        let element = press.hint(hint, Side::Right, element, cx);
        press.watch(Ring::Around(RADIUS_CONTROL), element)
    }
}

/// An arrow key moves the focus and opens nothing until Enter or Space.
fn focus_on<A>(
    handles: &[FocusHandle],
    index: Option<usize>,
) -> impl Fn(&A, &mut Window, &mut App) + use<A> {
    let handle = index.and_then(|index| handles.get(index).cloned());
    move |_, window, cx| {
        if let Some(handle) = &handle {
            window.focus(handle, cx);
        }
    }
}

/// The one pill behind the open page. It travels, and starts from wherever it is
/// when another page is picked on the way.
fn pill(selected: usize, window: &Window, cx: &App) -> impl IntoElement {
    let color = cx.theme().selected;
    let top = (HEIGHT + GAP) * selected as f32;
    let playback = if motion::allowed(window, cx) {
        SpringPlayback::Running
    } else {
        SpringPlayback::Completed
    };
    div().absolute().inset_0().with_spring(
        "pill",
        SpringAnimation::new(PILL)
            .to(top)
            // Closer than this can't be seen, so it need not be drawn.
            .with_epsilon(0.05)
            .playback(playback),
        move |this, top| {
            this.child(
                canvas(
                    |_, _, _| (),
                    move |list, (), window, _| {
                        let scale = window.scale_factor();
                        let height = px((f32::from(HEIGHT) * scale).round() / scale);
                        let pill = Bounds::new(
                            list.origin + point(px(0.), top),
                            size(list.size.width, height),
                        );
                        fill_between_pixels(pill, RADIUS_CONTROL, color, window);
                    },
                )
                .size_full(),
            )
        },
    )
}

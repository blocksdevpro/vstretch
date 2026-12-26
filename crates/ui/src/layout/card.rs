//! A card and the rows inside it. Rows after the first draw a line above them.

use gpui::{
    AnyElement, App, Bounds, Div, ElementId, FontWeight, IntoElement, ParentElement, Pixels,
    RenderOnce, Role, SharedString, Stateful, Text, Toggled, Window, canvas, div, prelude::*, px,
    size, text,
};

use super::slot::{Place, Slot};
use crate::{
    assets::{Icon, IconName},
    controls::{OnChange, keys, press::Press},
    motion::{self, FAST, MOVE},
    paint::Ring,
    theme::{ActiveTheme, BODY, CAPTION, RADIUS_SURFACE, Theme, TypeSize, tabular},
};

/// Between a card's border and what is in its rows.
const PADDING: Pixels = px(16.);
const CHOICE_HEIGHT: Pixels = px(40.);

/// Holds [`Row`], [`ChoiceRow`] and [`Expander`] in any mix.
#[derive(IntoElement, Default)]
pub struct Card {
    rows: Vec<AnyElement>,
}

impl Card {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.rows.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let count = self.rows.len();
        div()
            .flex()
            .flex_col()
            .rounded(RADIUS_SURFACE)
            .border_1()
            .border_color(theme.line)
            .bg(theme.raised)
            .children(self.rows.into_iter().enumerate().map(|(index, row)| {
                let place = Place {
                    first: index == 0,
                    last: index + 1 == count,
                };
                div()
                    .relative()
                    .child(Slot { place, row })
                    .when(!place.first, |this| this.child(line(theme)))
            }))
    }
}

/// The hairline over a row.
fn line(theme: Theme) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left(PADDING)
        .right(PADDING)
        .h(px(1.))
        .bg(theme.line)
}

/// The left side of a row: its title, with a quieter line under it.
fn titles(title: SharedString, detail: Option<SharedString>, theme: Theme) -> impl IntoElement {
    let detail_id = ElementId::from((title.clone().into(), "detail"));
    div()
        .flex_1()
        .min_w_0()
        .type_size(BODY)
        .font_weight(FontWeight::MEDIUM)
        .child(text!(id = title.clone(), title))
        .children(detail.map(|detail| {
            div()
                .type_size(CAPTION)
                .font_weight(FontWeight::NORMAL)
                .text_color(theme.faint)
                .child(Text::new(detail_id, detail))
        }))
}

/// The right side of a row.
fn trailing(theme: Theme) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap_2()
        .type_size(CAPTION)
        .text_color(theme.faint)
}

/// A title, an optional line under it, and one control or value on the right.
#[derive(IntoElement)]
pub struct Row {
    title: SharedString,
    detail: Option<SharedString>,
    trailing: Vec<AnyElement>,
    dimmed: bool,
}

impl Row {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            detail: None,
            trailing: Vec::new(),
            dimmed: false,
        }
    }

    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// Caption-sized text on the right, such as Running.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.trailing.push(value.into().into_any_element());
        self
    }

    /// Dims the right side only, when what it changes is switched off.
    pub fn dimmed(mut self, dimmed: bool) -> Self {
        self.dimmed = dimmed;
        self
    }
}

/// Children go on the right, 8 px apart.
impl ParentElement for Row {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.trailing.extend(elements);
    }
}

impl RenderOnce for Row {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .min_h(height(self.detail.is_some()))
            .px(PADDING)
            .py_2()
            .flex()
            .items_center()
            .gap_4()
            .child(titles(self.title, self.detail, theme))
            .child(
                trailing(theme)
                    .when(self.dimmed, |this| this.opacity(0.4))
                    .children(self.trailing),
            )
    }
}

fn height(has_detail: bool) -> Pixels {
    px(if has_detail { 58. } else { 48. })
}

/// One of several sizes to pick from. A check marks the one in use.
#[derive(IntoElement)]
pub struct ChoiceRow {
    id: ElementId,
    label: SharedString,
    note: Option<SharedString>,
    action: Option<AnyElement>,
    chosen: bool,
    on_choose: Option<OnChange<()>>,
}

impl ChoiceRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, chosen: bool) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            note: None,
            action: None,
            chosen,
            on_choose: None,
        }
    }

    /// Faint text before the check, such as "Only 75 Hz".
    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// A small button before the check. Its handler has to stop the click, or the
    /// row takes it too.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    pub fn on_choose(mut self, handler: impl Fn((), &mut Window, &mut App) + 'static) -> Self {
        self.on_choose = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for ChoiceRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let press = Press::new(&self.id, self.on_choose.is_none(), window, cx);
        let shown = f32::from(u8::from(self.chosen));
        let shown = motion::follow((self.id.clone(), "check"), shown, FAST, window, cx);
        let spoken = match &self.note {
            Some(note) => format!("{}, {note}", self.label).into(),
            None => self.label.clone(),
        };
        let toggled = if self.chosen {
            Toggled::True
        } else {
            Toggled::False
        };
        let row = row_button(&press, Role::RadioButton, spoken, window, cx);
        let element =
            Place::current()
                .round(row)
                .aria_toggled(toggled)
                .h(CHOICE_HEIGHT)
                .font_features(tabular())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_weight(FontWeight::MEDIUM)
                        .child(self.label),
                )
                .child(
                    trailing(theme)
                        .children(self.note)
                        .children(self.action.map(|action| {
                            div().debug_selector(|| "row-action".into()).child(action)
                        }))
                        .child(
                            // The check's own margin hangs outside, so what is seen of
                            // it lines up with the switches and buttons of other rows.
                            div()
                                .mr(px(-2.))
                                .child(Icon::new(IconName::Check).color(theme.text.opacity(shown))),
                        ),
                )
                .when_some(self.on_choose, |this, handler| {
                    this.on_click(move |_, window, cx| handler((), window, cx))
                });
        press.watch(Ring::Inside, element)
    }
}

/// A row that is itself a button. Up and Down go to the next one like it.
fn row_button(
    press: &Press,
    role: Role,
    label: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let clear = theme.text.opacity(0.);
    let fill = press.fade("fill", clear, theme.row_hover, theme.track, window, cx);
    keys::answer_row_keys(press.element(role, label))
        .px(PADDING)
        .flex()
        .items_center()
        .gap_4()
        .type_size(BODY)
        .bg(fill)
}

/// A row that opens to show more rows below it. Those are dimmed, and only their
/// buttons can be clicked.
#[derive(IntoElement)]
pub struct Expander {
    id: ElementId,
    title: SharedString,
    detail: SharedString,
    open: bool,
    items: Vec<Item>,
    on_toggle: Option<OnChange<bool>>,
}

struct Item {
    label: SharedString,
    value: SharedString,
    action: Option<AnyElement>,
}

impl Expander {
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        detail: impl Into<SharedString>,
        open: bool,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            detail: detail.into(),
            open,
            items: Vec::new(),
            on_toggle: None,
        }
    }

    pub fn item(mut self, label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        self.items.push(Item {
            label: label.into(),
            value: value.into(),
            action: None,
        });
        self
    }

    /// Puts a button at the end of the last item.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        if let Some(item) = self.items.last_mut() {
            item.action = Some(action.into_any_element());
        }
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Expander {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let open = self.open;
        let press = Press::new(&self.id, self.on_toggle.is_none(), window, cx);
        let shown = f32::from(u8::from(open));
        let shown = motion::follow((self.id.clone(), "items"), shown, MOVE, window, cx);
        let just_opened = was_just_opened(&self.id, open, window);

        let mut place = Place::current();
        place.last &= !open;
        let chevron = Icon::new(IconName::ChevronDown)
            .size(px(14.))
            .color(theme.faint)
            .upside_down(open);
        let header = row_button(&press, Role::Button, self.title.clone(), window, cx);
        let header = place
            .round(header)
            .aria_description(self.detail.clone())
            .aria_expanded(open)
            .min_h(height(true))
            .py_2()
            .child(titles(self.title, Some(self.detail), theme))
            // The chevron's own margin hangs outside, as the check's does.
            .child(trailing(theme).child(div().mr(px(-3.)).child(chevron)))
            .when_some(self.on_toggle, |this, handler| {
                this.on_click(move |_, window, cx| handler(!open, window, cx))
            });
        let items = self.items.into_iter().map(|item| {
            div()
                .relative()
                .h(CHOICE_HEIGHT)
                .px(PADDING)
                .flex()
                .items_center()
                .gap_4()
                .type_size(BODY)
                .text_color(theme.faint)
                .child(div().flex_1().min_w_0().child(item.label))
                .child(
                    trailing(theme).child(item.value).children(
                        // A link has room around its word, which hangs outside.
                        item.action
                            .map(|action| div().ml_1().mr(px(-4.)).child(action)),
                    ),
                )
                .child(line(theme))
        });
        div()
            .flex()
            .flex_col()
            .child(press.watch(Ring::Inside, header))
            .when(open, |this| {
                this.child(
                    div()
                        .relative()
                        .opacity(shown)
                        .font_features(tabular())
                        .children(items)
                        .when(just_opened, |this| this.child(bring_into_view())),
                )
            })
    }
}

fn was_just_opened(id: &ElementId, open: bool, window: &mut Window) -> bool {
    window.with_global_id((id.clone(), "opened").into(), |id, window| {
        window.with_element_state(id, |before: Option<bool>, _| {
            (open && before == Some(false), open)
        })
    })
}

/// The row that opens is often the last on the page. Its first items come into
/// view with it, or nothing would seem to happen.
fn bring_into_view() -> impl IntoElement {
    const ENOUGH: Pixels = px(140.);
    canvas(
        |bounds, window, _| {
            let height = bounds.size.height.min(ENOUGH);
            window.request_autoscroll(Bounds::new(bounds.origin, size(bounds.size.width, height)));
        },
        |_, _, _, _| (),
    )
    .absolute()
    .inset_0()
}

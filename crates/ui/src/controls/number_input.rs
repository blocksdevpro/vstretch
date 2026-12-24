//! A field for one whole number.

use std::{ops::Range, time::Duration};

use gpui::{
    App, Bounds, ClipboardItem, Context, DispatchPhase, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Render, Role, ShapedLine, SharedString, Style, Task, TextAlign,
    UTF16Selection, Window, div, fill, point, prelude::*, px, relative, size, transparent_black,
};

use super::{
    digits::Digits,
    keys::{
        Backspace, Copy, Cut, Delete, DeleteToEnd, DeleteToStart, End, ExtendLeft, ExtendRight,
        ExtendToEnd, ExtendToStart, Left, NUMBER, Paste, Right, SelectAll, Start, Submit,
    },
};
use crate::theme::{ActiveTheme, BODY, CONTROL_HEIGHT, RADIUS_CONTROL, TypeSize, tabular};

/// The caret shows and hides for this long each, like everywhere in Windows.
const BLINK: Duration = Duration::from_millis(530);
/// After as many changes it stays, so a field left alone draws nothing more.
const BLINKS: usize = 10;

/// Of the caret and the selection, in the middle of the line.
const MARK_HEIGHT: Pixels = px(16.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberInputEvent {
    Changed,
    /// Enter was pressed.
    Submitted,
}

/// Digits only, four at most. Selection, caret, Home/End, copy and paste work as
/// in any Windows field, and focusing it with the keyboard selects everything.
pub struct NumberInput {
    label: SharedString,
    digits: Digits,
    focus: FocusHandle,
    focused: bool,
    caret_shown: bool,
    /// Runs while the caret blinks.
    blinking: Option<Task<()>>,
    dragging: bool,
    /// The line as last drawn and where it starts, to tell where a click landed.
    line: Option<(ShapedLine, Point<Pixels>)>,
}

impl EventEmitter<NumberInputEvent> for NumberInput {}

impl NumberInput {
    /// `label` is for screen readers.
    pub fn new(label: impl Into<SharedString>, value: u32, cx: &mut Context<Self>) -> Self {
        Self {
            label: label.into(),
            digits: Digits::new(value),
            focus: cx.focus_handle().tab_stop(true),
            focused: false,
            caret_shown: false,
            blinking: None,
            dragging: false,
            line: None,
        }
    }

    /// `None` when empty.
    pub fn value(&self) -> Option<u32> {
        self.digits.text().parse().ok()
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.digits.select_all();
        cx.notify();
    }

    /// Moves the caret or the selection.
    fn go(&mut self, how: impl FnOnce(&mut Digits), cx: &mut Context<Self>) {
        how(&mut self.digits);
        self.show_caret(cx);
        cx.notify();
    }

    fn edit(&mut self, how: impl FnOnce(&mut Digits) -> bool, cx: &mut Context<Self>) {
        if how(&mut self.digits) {
            cx.emit(NumberInputEvent::Changed);
        }
        self.show_caret(cx);
        cx.notify();
    }

    fn copy(&self, cx: &mut App) {
        let selected = self.digits.selected();
        if !selected.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
        }
    }

    /// Starts blinking afresh, with the caret there right away.
    fn show_caret(&mut self, cx: &mut Context<Self>) {
        self.caret_shown = true;
        self.blinking = Some(cx.spawn(async move |this, cx| {
            // An even number of changes leaves it shown.
            for _ in 0..BLINKS {
                cx.background_executor().timer(BLINK).await;
                let gone = this.update(cx, |this, cx| {
                    this.caret_shown = !this.caret_shown;
                    cx.notify();
                });
                if gone.is_err() {
                    return;
                }
            }
        }));
    }

    /// Follows the focus, which can come and go without telling the field.
    fn attend(&mut self, window: &Window, cx: &mut Context<Self>) {
        let focused = self.focus.is_focused(window);
        if focused && !self.focused && window.last_input_was_keyboard() {
            self.digits.select_all();
        }
        self.focused = focused;

        let ready = focused && window.is_window_active();
        if ready && self.blinking.is_none() {
            self.show_caret(cx);
        } else if !ready {
            self.blinking = None;
            self.caret_shown = false;
            self.dragging &= focused;
        }
    }

    fn position_at(&self, x: Pixels) -> usize {
        self.line.as_ref().map_or(0, |(line, start)| {
            line.closest_index_for_x(x - start.x).min(line.len())
        })
    }

    fn press(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count > 1 {
            return self.go(Digits::select_all, cx);
        }
        let position = self.position_at(event.position.x);
        self.dragging = true;
        self.go(|digits| digits.move_to(position, event.modifiers.shift), cx);
    }
}

impl Focusable for NumberInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// What Windows types and what an input method commits. Text it is still
/// composing is not shown, because only finished digits belong here.
impl EntityInputHandler for NumberInput {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let end = range.end.min(self.digits.text().len());
        let range = range.start.min(end)..end;
        let text = self.digits.text()[range.clone()].to_owned();
        *adjusted = Some(range);
        Some(text)
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let range = self.digits.selection();
        Some(UTF16Selection {
            reversed: self.digits.caret() == range.start && !range.is_empty(),
            range,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        None
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit(
            |digits| {
                if let Some(range) = range {
                    digits.select(range);
                }
                digits.insert(text)
            },
            cx,
        );
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        _: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let (line, start) = self.line.as_ref()?;
        Some(Bounds::from_corners(
            point(start.x + line.x_for_index(range.start), bounds.top()),
            point(start.x + line.x_for_index(range.end), bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.position_at(point.x))
    }
}

impl Render for NumberInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.attend(window, cx);
        let theme = cx.theme();
        let ring = if self.focused {
            theme.accent
        } else {
            transparent_black()
        };
        div()
            .id("number")
            .role(Role::NumberInput)
            .aria_label(self.label.clone())
            .aria_value(self.digits.text().to_owned())
            .track_focus(&self.focus)
            .key_context(NUMBER)
            .on_action(cx.listener(|this, _: &Left, _, cx| this.go(|d| d.left(false), cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.go(|d| d.right(false), cx)))
            .on_action(cx.listener(|this, _: &ExtendLeft, _, cx| this.go(|d| d.left(true), cx)))
            .on_action(cx.listener(|this, _: &ExtendRight, _, cx| this.go(|d| d.right(true), cx)))
            .on_action(cx.listener(|this, _: &Start, _, cx| this.go(|d| d.move_to(0, false), cx)))
            .on_action(cx.listener(|this, _: &End, _, cx| {
                this.go(|d| d.move_to(usize::MAX, false), cx);
            }))
            .on_action(cx.listener(|this, _: &ExtendToStart, _, cx| {
                this.go(|d| d.move_to(0, true), cx);
            }))
            .on_action(cx.listener(|this, _: &ExtendToEnd, _, cx| {
                this.go(|d| d.move_to(usize::MAX, true), cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &Backspace, _, cx| this.edit(Digits::backspace, cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.edit(Digits::delete_next, cx)))
            .on_action(cx.listener(|this, _: &DeleteToStart, _, cx| {
                this.edit(|d| d.delete(0), cx);
            }))
            .on_action(cx.listener(|this, _: &DeleteToEnd, _, cx| {
                this.edit(|d| d.delete(usize::MAX), cx);
            }))
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Cut, _, cx| {
                this.copy(cx);
                if !this.digits.selected().is_empty() {
                    this.edit(Digits::backspace, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Paste, _, cx| {
                let pasted = cx.read_from_clipboard().and_then(|item| item.text());
                this.edit(|d| d.insert(&pasted.unwrap_or_default()), cx);
            }))
            .on_action(cx.listener(|_, _: &Submit, _, cx| cx.emit(NumberInputEvent::Submitted)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, _, cx| this.press(event, cx)),
            )
            .cursor_text()
            .h(CONTROL_HEIGHT)
            .flex_1()
            .min_w_0()
            .px(px(9.))
            .flex()
            .items_center()
            .rounded(RADIUS_CONTROL)
            .border_1()
            .border_color(ring)
            .bg(theme.track)
            .type_size(BODY)
            .text_color(theme.text)
            .font_features(tabular())
            .child(Line(cx.entity()))
    }
}

/// Draws the digits, the selection and the caret, and takes what is typed.
struct Line(Entity<NumberInput>);

impl Element for Line {
    type RequestLayoutState = ();
    type PrepaintState = Option<ShapedLine>;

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
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<ShapedLine> {
        let text = SharedString::from(self.0.read(cx).digits.text().to_owned());
        let style = window.text_style();
        let size = style.font_size.to_pixels(window.rem_size());
        let run = style.to_run(text.len());
        let line = window.text_system().shape_line(text, size, &[run], None);
        self.0.update(cx, |input, _| {
            input.line = Some((line.clone(), bounds.origin));
        });
        Some(line)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        line: &mut Option<ShapedLine>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(line) = line.take() else {
            return;
        };
        let input = self.0.read(cx);
        let theme = cx.theme();
        let selection = input.digits.selection();
        let (focused, caret_shown) = (input.focused, input.caret_shown);
        let caret = line.x_for_index(input.digits.caret());

        let mark = |from: Pixels, width: Pixels| {
            let top = (bounds.size.height - MARK_HEIGHT) / 2.;
            Bounds::new(bounds.origin + point(from, top), size(width, MARK_HEIGHT))
        };

        if focused && !selection.is_empty() {
            let start = line.x_for_index(selection.start);
            let selected = mark(start, line.x_for_index(selection.end) - start);
            window.paint_quad(fill(selected, theme.selection));
        }
        // Can only fail for a glyph that has no picture, and digits have one.
        line.paint(
            bounds.origin,
            window.line_height(),
            TextAlign::Left,
            None,
            window,
            cx,
        )
        .ok();
        if focused && caret_shown && selection.is_empty() {
            window.paint_quad(fill(mark(caret, px(1.)), theme.text));
        }

        let focus = self.0.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
        self.follow_drag(window);
    }
}

impl Line {
    /// Selecting goes on when the pointer leaves the field.
    fn follow_drag(&self, window: &mut Window) {
        let input = self.0.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
            if phase != DispatchPhase::Capture || !input.read(cx).dragging {
                return;
            }
            input.update(cx, |input, cx| {
                input.dragging = event.pressed_button == Some(MouseButton::Left);
                let position = input.position_at(event.position.x);
                if input.dragging && position != input.digits.caret() {
                    input.go(|digits| digits.move_to(position, true), cx);
                }
            });
        });
        let input = self.0.clone();
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture && input.read(cx).dragging {
                input.update(cx, |input, _| input.dragging = false);
            }
        });
    }
}

//! Every key the controls answer to, in one place. A key goes to the innermost
//! control that wants it, so Escape closes an open list before its dialog.

use gpui::{App, Div, InteractiveElement, KeyBinding, Stateful, Window, actions};

actions!(
    vstretch_ui,
    [
        FocusNext,
        FocusPrevious,
        Up,
        Down,
        PageUp,
        PageDown,
        First,
        Last,
        Accept,
        Dismiss,
        NextRow,
        PreviousRow,
        InRowAction,
        Left,
        Right,
        ExtendLeft,
        ExtendRight,
        Start,
        End,
        ExtendToStart,
        ExtendToEnd,
        SelectAll,
        Backspace,
        Delete,
        DeleteToStart,
        DeleteToEnd,
        Cut,
        Copy,
        Paste,
        Submit,
    ]
);

pub(crate) const PAGE: &str = "Page";
pub(super) const NAV: &str = "Nav";
/// A row of a card that can be clicked.
const ROW: &str = "Row";
/// A select with its list closed, and open.
pub(super) const SELECT: &str = "Select";
pub(super) const SELECT_OPEN: &str = "SelectOpen";
pub(super) const NUMBER: &str = "NumberInput";
pub(super) const DIALOG: &str = "Dialog";

pub(super) fn bind(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("tab", FocusNext, None),
        KeyBinding::new("shift-tab", FocusPrevious, None),
        KeyBinding::new("pageup", PageUp, Some(PAGE)),
        KeyBinding::new("pagedown", PageDown, Some(PAGE)),
        KeyBinding::new("home", First, Some(PAGE)),
        KeyBinding::new("end", Last, Some(PAGE)),
        KeyBinding::new("up", Up, Some(NAV)),
        KeyBinding::new("down", Down, Some(NAV)),
        KeyBinding::new("up", PreviousRow, Some(ROW)),
        KeyBinding::new("down", NextRow, Some(ROW)),
        KeyBinding::new("up", Up, Some(SELECT)),
        KeyBinding::new("down", Down, Some(SELECT)),
        KeyBinding::new("up", Up, Some(SELECT_OPEN)),
        KeyBinding::new("down", Down, Some(SELECT_OPEN)),
        KeyBinding::new("pageup", PageUp, Some(SELECT_OPEN)),
        KeyBinding::new("pagedown", PageDown, Some(SELECT_OPEN)),
        KeyBinding::new("home", First, Some(SELECT_OPEN)),
        KeyBinding::new("end", Last, Some(SELECT_OPEN)),
        KeyBinding::new("enter", Accept, Some(SELECT_OPEN)),
        KeyBinding::new("space", Accept, Some(SELECT_OPEN)),
        KeyBinding::new("escape", Dismiss, Some(SELECT_OPEN)),
        KeyBinding::new("left", Left, Some(NUMBER)),
        KeyBinding::new("right", Right, Some(NUMBER)),
        KeyBinding::new("shift-left", ExtendLeft, Some(NUMBER)),
        KeyBinding::new("shift-right", ExtendRight, Some(NUMBER)),
        // The whole number is one word.
        KeyBinding::new("home", Start, Some(NUMBER)),
        KeyBinding::new("ctrl-left", Start, Some(NUMBER)),
        KeyBinding::new("end", End, Some(NUMBER)),
        KeyBinding::new("ctrl-right", End, Some(NUMBER)),
        KeyBinding::new("shift-home", ExtendToStart, Some(NUMBER)),
        KeyBinding::new("ctrl-shift-left", ExtendToStart, Some(NUMBER)),
        KeyBinding::new("shift-end", ExtendToEnd, Some(NUMBER)),
        KeyBinding::new("ctrl-shift-right", ExtendToEnd, Some(NUMBER)),
        KeyBinding::new("ctrl-a", SelectAll, Some(NUMBER)),
        KeyBinding::new("backspace", Backspace, Some(NUMBER)),
        KeyBinding::new("shift-backspace", Backspace, Some(NUMBER)),
        KeyBinding::new("ctrl-backspace", DeleteToStart, Some(NUMBER)),
        KeyBinding::new("delete", Delete, Some(NUMBER)),
        KeyBinding::new("ctrl-delete", DeleteToEnd, Some(NUMBER)),
        KeyBinding::new("ctrl-x", Cut, Some(NUMBER)),
        KeyBinding::new("shift-delete", Cut, Some(NUMBER)),
        KeyBinding::new("ctrl-c", Copy, Some(NUMBER)),
        KeyBinding::new("ctrl-insert", Copy, Some(NUMBER)),
        KeyBinding::new("ctrl-v", Paste, Some(NUMBER)),
        KeyBinding::new("shift-insert", Paste, Some(NUMBER)),
        KeyBinding::new("enter", Submit, Some(NUMBER)),
        KeyBinding::new("escape", Dismiss, Some(DIALOG)),
    ]);
    cx.on_action(|_: &FocusNext, cx| in_active_window(cx, Window::focus_next));
    cx.on_action(|_: &FocusPrevious, cx| in_active_window(cx, Window::focus_prev));
}

/// Actions that no control took come without their window.
fn in_active_window(cx: &mut App, act: fn(&mut Window, &mut App)) {
    // The window is still busy with the key and can't be borrowed until it is done.
    cx.defer(move |cx| {
        let window = cx.active_window().or_else(|| cx.windows().first().copied());
        if let Some(window) = window {
            // Fails only when the window has just closed.
            window.update(cx, |_, window, cx| act(window, cx)).ok();
        }
    });
}

/// Arrow keys move the focus between rows and never choose one, because a choice
/// can change the screen.
pub(crate) fn answer_row_keys(row: Stateful<Div>) -> Stateful<Div> {
    row.key_context(ROW)
        .on_action(|_: &NextRow, window, cx| focus_row(Window::focus_next, window, cx))
        .on_action(|_: &PreviousRow, window, cx| focus_row(Window::focus_prev, window, cx))
}

/// Marks a secondary control inside a row so Up and Down skip past it instead
/// of landing on actions such as Remove. Tab still reaches it.
pub(crate) fn skip_row_keys(action: Div) -> Div {
    action.on_action(|_: &InRowAction, _, _| {})
}

/// Stays where it is when what comes next is not a row.
fn focus_row(step: fn(&mut Window, &mut App), window: &mut Window, cx: &mut App) {
    let before = window.focused(cx);
    loop {
        step(window, cx);
        let focused = window.focused(cx);
        let is_row = focused
            .as_ref()
            .is_some_and(|focused| window.is_action_available_in(&NextRow, focused, cx));
        let in_action = focused
            .as_ref()
            .is_some_and(|focused| window.is_action_available_in(&InRowAction, focused, cx));
        if is_row && !in_action {
            return;
        }
        if !in_action || focused == before {
            if let Some(before) = before {
                window.focus(&before, cx);
            }
            return;
        }
    }
}

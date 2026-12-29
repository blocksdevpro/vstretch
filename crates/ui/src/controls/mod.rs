//! Things people click, type in or choose from.

pub mod button;
pub mod dialog;
mod digits;
pub mod hint;
pub(crate) mod keys;
mod menu;
pub mod nav;
pub mod number_input;
pub(crate) mod press;
pub mod select;
pub mod switch;

use std::rc::Rc;

use gpui::{App, Window};

/// Called with the new value when a control changes.
pub(crate) type OnChange<T> = Box<dyn Fn(T, &mut Window, &mut App) + 'static>;

/// The same for a list, where every item needs the handler.
type OnChoose = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Binds the keys the controls share: Tab, arrows, Enter, Space, Escape.
pub(crate) fn init(cx: &mut App) {
    keys::bind(cx);
}

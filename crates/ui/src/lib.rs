//! vstretch's look: colors, type, motion and controls.
//!
//! Nothing here knows what the app does. Controls take plain values and report
//! clicks; the window decides what they mean. Sizes, colors and times all come
//! from [`theme`] and [`motion`], so a page never writes its own.

mod assets;
mod controls;
mod layout;
pub mod motion;
mod paint;
mod text;
pub mod theme;

pub use assets::{Assets, Icon, IconName};
pub use controls::{
    button::{Button, LinkButton},
    dialog::Dialog,
    hint::Hint,
    nav::NavList,
    number_input::{NumberInput, NumberInputEvent},
    select::Select,
    switch::{StretchSwitch, Switch},
};
pub use layout::{
    card::{Card, ChoiceRow, Expander, Row},
    page::{Page, PageHeader, SectionLabel},
    scroll::ScrollArea,
    title_bar::{TITLE_BAR_HEIGHT, TitleBar},
};
pub use text::FadeText;
pub use theme::{ActiveTheme, Theme};

use gpui::App;

/// Loads the fonts, the theme and the keyboard shortcuts of the controls. Call
/// once, before the first window opens.
pub fn init(cx: &mut App) -> anyhow::Result<()> {
    assets::load_fonts(cx)?;
    theme::init(cx);
    controls::init(cx);
    Ok(())
}

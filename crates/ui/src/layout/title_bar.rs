//! The window's own title bar: the wordmark and the three window buttons.
//!
//! Windows still does the work. Each part says what it is, so dragging, double
//! clicks, the system menu, snapping and the layouts that open over the maximize
//! button all work as in any other window.

use gpui::{
    App, IntoElement, Pixels, RenderOnce, SharedString, TitlebarOptions, Window, WindowControlArea,
    div, prelude::*, px,
};

use crate::{
    assets::{Icon, IconName, Wordmark},
    controls::{
        hint::{Hint, Side},
        press::Press,
    },
    theme::{ActiveTheme, RADIUS_CONTROL},
};

/// A button's fill with the same 8 px above, below and beside it that the page
/// keeps from the window's edge.
pub const TITLE_BAR_HEIGHT: f32 = 44.;
const EDGE: Pixels = px(8.);
const FILL: (Pixels, Pixels) = (px(32.), px(28.));
/// Half the space between two fills. Clicks there count too.
const AROUND: Pixels = px(2.);

#[derive(IntoElement)]
pub struct TitleBar;

impl TitleBar {
    /// Goes with this title bar, so Windows doesn't draw its own. `title` is what
    /// the taskbar and Alt+Tab say.
    pub fn options(title: impl Into<SharedString>) -> TitlebarOptions {
        TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            traffic_light_position: None,
        }
    }
}

impl RenderOnce for TitleBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let name = if window.is_window_active() {
            theme.text
        } else {
            theme.faint
        };
        let size = if window.is_maximized() {
            Button::Restore
        } else {
            Button::Maximize
        };
        div()
            .flex_none()
            .w_full()
            .h(px(TITLE_BAR_HEIGHT))
            .flex()
            .child(
                div()
                    .id("title-bar")
                    .flex_1()
                    .h_full()
                    // In line with the icons in the sidebar.
                    .pl(px(16.))
                    .flex()
                    .items_center()
                    .window_control_area(WindowControlArea::Drag)
                    .child(Wordmark::new(px(14.), name)),
            )
            .child(Button::Minimize.render(window, cx))
            .child(size.render(window, cx))
            .child(Button::Close.render(window, cx))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
    Minimize,
    Maximize,
    Restore,
    Close,
}

impl Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (id, icon, area, hint) = match self {
            Self::Minimize => (
                "minimize",
                IconName::Minimize,
                WindowControlArea::Min,
                Some("Minimize"),
            ),
            // Windows opens its window layouts here, where a hint would be in
            // the way.
            Self::Maximize => ("maximize", IconName::Maximize, WindowControlArea::Max, None),
            Self::Restore => ("maximize", IconName::Restore, WindowControlArea::Max, None),
            Self::Close => (
                "close",
                IconName::Close,
                WindowControlArea::Close,
                Some("Close to tray"),
            ),
        };
        let theme = cx.theme();
        let press = Press::new(&id.into(), false, window, cx);
        let clear = theme.text.opacity(0.);
        let fill = press.fade("fill", clear, theme.hover, theme.press, window, cx);
        let resting = if window.is_window_active() {
            theme.muted
        } else {
            theme.faint
        };
        let color = press.fade("icon", resting, theme.text, theme.text, window, cx);
        // Tab passes them by, as in every window. Alt+Space opens the same menu.
        let element = div()
            .id(id)
            .flex_none()
            .h_full()
            .pl(AROUND)
            .pr(if self == Self::Close { EDGE } else { AROUND })
            .flex()
            .items_center()
            .window_control_area(area)
            .child(
                div()
                    .w(FILL.0)
                    .h(FILL.1)
                    .rounded(RADIUS_CONTROL)
                    .bg(fill)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(icon).size(px(10.)).color(color)),
            );
        let element = press.hint(hint.map(Hint::new), Side::Below, element, cx);
        press.watch(None, element)
    }
}

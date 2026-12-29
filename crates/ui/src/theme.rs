//! Stone and orange. Everything is neutral; `signal` appears only while the
//! screen is stretched.

use std::sync::Arc;

use gpui::{App, FontFeatures, Global, Hsla, Pixels, Styled, Window, WindowAppearance, px, rgb};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// The sidebar and the title bar.
    pub frame: Hsla,
    /// The sheet that holds a page.
    pub page: Hsla,
    /// Cards on the page.
    pub raised: Hsla,
    /// Menus and dialogs.
    pub popover: Hsla,
    /// A switch that is off.
    pub off: Hsla,
    pub faint: Hsla,
    pub muted: Hsla,
    pub text: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub on_accent: Hsla,
    /// Orange, for a stretched screen and nothing else.
    pub signal: Hsla,
    pub on_signal: Hsla,
    pub line: Hsla,
    pub outline: Hsla,
    /// The fill of buttons, selects and inputs.
    pub track: Hsla,
    pub hover: Hsla,
    pub press: Hsla,
    pub row_hover: Hsla,
    /// The pill behind the open page in the sidebar.
    pub selected: Hsla,
    pub selection: Hsla,
    pub scrim: Hsla,
    pub shadow: Hsla,
}

impl Global for Theme {}

impl Theme {
    pub fn dark() -> Self {
        let text: Hsla = rgb(0xf3efec).into();
        Self {
            dark: true,
            frame: rgb(0x120f0d).into(),
            page: rgb(0x1c1917).into(),
            raised: rgb(0x23201e).into(),
            popover: rgb(0x2c2927).into(),
            off: rgb(0x413e3c).into(),
            faint: rgb(0xa39f9c).into(),
            muted: rgb(0xc2bebb).into(),
            text,
            accent: rgb(0xebe7e4).into(),
            accent_hover: rgb(0xfdf9f6).into(),
            on_accent: rgb(0x1c1917).into(),
            signal: rgb(0xfd8e43).into(),
            on_signal: rgb(0x120f0d).into(),
            line: text.opacity(0.075),
            outline: text.opacity(0.13),
            track: text.opacity(0.07),
            hover: text.opacity(0.11),
            press: text.opacity(0.15),
            row_hover: text.opacity(0.035),
            selected: text.opacity(0.09),
            selection: text.opacity(0.2),
            scrim: gpui::black().opacity(0.42),
            shadow: gpui::black().opacity(0.45),
        }
    }

    pub fn light() -> Self {
        let text: Hsla = rgb(0x1b1917).into();
        Self {
            dark: false,
            frame: rgb(0xefedeb).into(),
            page: rgb(0xfaf9f8).into(),
            raised: rgb(0xffffff).into(),
            popover: rgb(0xffffff).into(),
            off: rgb(0xd4d2d0).into(),
            faint: rgb(0x63605d).into(),
            muted: rgb(0x55524f).into(),
            text,
            accent: text,
            accent_hover: rgb(0x353230).into(),
            on_accent: rgb(0xffffff).into(),
            signal: rgb(0xe15b02).into(),
            on_signal: rgb(0xffffff).into(),
            line: text.opacity(0.075),
            outline: text.opacity(0.13),
            track: text.opacity(0.07),
            hover: text.opacity(0.11),
            press: text.opacity(0.15),
            row_hover: text.opacity(0.035),
            selected: text.opacity(0.065),
            selection: text.opacity(0.2),
            scrim: text.opacity(0.18),
            shadow: gpui::black().opacity(0.16),
        }
    }

    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
        }
    }
}

/// `cx.theme()` anywhere a context is at hand.
pub trait ActiveTheme {
    fn theme(&self) -> Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> Theme {
        *self.global::<Theme>()
    }
}

pub(crate) fn init(cx: &mut App) {
    let theme = Theme::for_appearance(cx.window_appearance());
    cx.set_global(theme);
}

struct Pinned;

impl Global for Pinned {}

/// Keeps one theme whatever Windows says, for previews and screenshots.
pub fn pin(theme: Theme, cx: &mut App) {
    cx.set_global(theme);
    cx.set_global(Pinned);
}

/// Follows Windows. Call when the window opens and when its appearance changes.
pub fn follow_window(window: &mut Window, cx: &mut App) {
    if cx.has_global::<Pinned>() {
        return;
    }
    let theme = Theme::for_appearance(window.appearance());
    if cx.theme() != theme {
        cx.set_global(theme);
        window.refresh();
    }
}

pub const FONT: &str = "Inter";

/// Text sizes, each with its line height.
pub const CAPTION: (Pixels, Pixels) = (px(13.27), px(18.));
pub const BODY: (Pixels, Pixels) = (px(13.85), px(20.));
pub const DIALOG_TITLE: (Pixels, Pixels) = (px(15.58), px(22.));
pub const HEADING: (Pixels, Pixels) = (px(19.04), px(28.));

/// Sets a text size together with its line height.
pub(crate) trait TypeSize: Styled {
    fn type_size(self, (size, line_height): (Pixels, Pixels)) -> Self {
        self.text_size(size).line_height(line_height)
    }

    /// The same for a heading. It takes as much room, but its letters land a
    /// pixel higher than GPUI would put them, where the design has them.
    fn heading_size(self, (size, line_height): (Pixels, Pixels)) -> Self {
        self.type_size((size, line_height - px(1.))).pb(px(1.))
    }
}

impl<T: Styled> TypeSize for T {}

pub const RADIUS_SURFACE: Pixels = px(8.);
pub const RADIUS_CONTROL: Pixels = px(6.);
pub const RADIUS_INNER: Pixels = px(4.);

pub const CONTROL_HEIGHT: Pixels = px(32.);
/// Where every heading, label and row title starts, from the card's outer edge.
pub const TEXT_INSET: Pixels = px(17.);

/// Goes with [`FONT`] on the element around everything. Windows leaves kerning
/// off unless asked, and without it words come out wider than designed.
pub fn font_features() -> FontFeatures {
    features(&["kern"])
}

/// Digits of equal width, for lists of sizes and for inputs.
pub fn tabular() -> FontFeatures {
    features(&["kern", "tnum"])
}

fn features(names: &[&str]) -> FontFeatures {
    FontFeatures(Arc::new(
        names.iter().map(|name| ((*name).into(), 1)).collect(),
    ))
}

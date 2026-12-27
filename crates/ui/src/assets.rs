//! Fonts and icons, built into the executable.

use std::borrow::Cow;

use gpui::{
    App, AssetSource, Hsla, IntoElement, Pixels, RenderOnce, SharedString, Transformation, Window,
    percentage, prelude::*, px, svg,
};

pub(crate) fn load_fonts(cx: &mut App) -> anyhow::Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../fonts/Inter-Regular.ttf")),
        Cow::Borrowed(include_bytes!("../fonts/Inter-Medium.ttf")),
        Cow::Borrowed(include_bytes!("../fonts/Inter-SemiBold.ttf")),
    ])
}

/// The icons as GPUI assets. Pass to `Application::with_assets`.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if path == Wordmark::PATH {
            return Ok(Some(Cow::Borrowed(include_bytes!("../logo/wordmark.svg"))));
        }
        Ok(IconName::ALL
            .iter()
            .find(|icon| icon.path() == path)
            .map(|icon| Cow::Borrowed(icon.bytes())))
    }

    fn list(&self, _path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(IconName::ALL
            .iter()
            .map(|icon| icon.path().into())
            .chain([Wordmark::PATH.into()])
            .collect())
    }
}

macro_rules! icons {
    ($($name:ident => $file:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum IconName { $($name),* }

        impl IconName {
            const ALL: &[Self] = &[$(Self::$name),*];

            fn path(self) -> &'static str {
                match self { $(Self::$name => $file),* }
            }

            fn bytes(self) -> &'static [u8] {
                match self { $(Self::$name => include_bytes!(concat!("../icons/", $file))),* }
            }
        }
    };
}

icons! {
    Presets => "presets.svg",
    Display => "display.svg",
    Games => "games.svg",
    Hotkeys => "hotkeys.svg",
    General => "general.svg",
    ChevronDown => "chevron-down.svg",
    Check => "check.svg",
    Minimize => "window-minimize.svg",
    Maximize => "window-maximize.svg",
    Restore => "window-restore.svg",
    Close => "window-close.svg",
}

/// The name in its own letters. The v is the logo, so the two never stand side
/// by side.
#[derive(IntoElement)]
pub(crate) struct Wordmark {
    height: Pixels,
    color: Hsla,
}

impl Wordmark {
    const PATH: &str = "wordmark.svg";
    /// Width to height, as drawn.
    const SHAPE: f32 = 416.65 / 75.3;

    pub fn new(height: Pixels, color: Hsla) -> Self {
        Self { height, color }
    }
}

impl RenderOnce for Wordmark {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        svg()
            .path(Self::PATH)
            .flex_none()
            .w(self.height * Self::SHAPE)
            .h(self.height)
            .text_color(self.color)
    }
}

#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: Pixels,
    color: Option<Hsla>,
    upside_down: bool,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: px(16.),
            color: None,
            upside_down: false,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// A chevron that points up.
    pub(crate) fn upside_down(mut self, upside_down: bool) -> Self {
        self.upside_down = upside_down;
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        svg()
            .path(self.name.path())
            .size(self.size)
            .flex_none()
            .text_color(self.color.unwrap_or(window.text_style().color))
            .when(self.upside_down, |this| {
                this.with_transformation(Transformation::rotate(percentage(0.5)))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_wordmark_and_font_is_embedded() {
        let assets = Assets;
        assert!(
            assets
                .load(Wordmark::PATH)
                .unwrap()
                .is_some_and(|b| !b.is_empty())
        );
        for &icon in IconName::ALL {
            assert!(
                assets
                    .load(icon.path())
                    .unwrap()
                    .is_some_and(|b| !b.is_empty()),
                "missing {}",
                icon.path()
            );
        }
        assert_eq!(assets.list("").unwrap().len(), IconName::ALL.len() + 1);
        for font in [
            include_bytes!("../fonts/Inter-Regular.ttf").as_slice(),
            include_bytes!("../fonts/Inter-Medium.ttf").as_slice(),
            include_bytes!("../fonts/Inter-SemiBold.ttf").as_slice(),
        ] {
            assert!(font.len() > 12 && &font[..4] == b"\x00\x01\x00\x00");
        }
    }
}

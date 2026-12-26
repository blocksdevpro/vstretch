//! The list of pages, with the Stretch switch at its foot.

use gpui::{Context, IntoElement, div, prelude::*, px};
use vstretch_core::engine::Snapshot;
use vstretch_ui::{IconName, NavList};

use crate::{SettingsView, pages::PageName, status};

pub const WIDTH: f32 = 216.;

impl PageName {
    fn icon(self) -> IconName {
        match self {
            Self::Presets => IconName::Presets,
            Self::Display => IconName::Display,
            Self::Games => IconName::Games,
            Self::Hotkeys => IconName::Hotkeys,
            Self::General => IconName::General,
        }
    }
}

pub fn sidebar(
    page: PageName,
    snapshot: &Snapshot,
    status_line: String,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement {
    let pages = NavList::new("pages", page as usize).on_change(cx.processor(
        |view, index: usize, _, cx| {
            if let Some(&page) = PageName::ALL.get(index) {
                view.open_page(page, cx);
            }
        },
    ));
    div()
        .w(px(WIDTH))
        .h_full()
        .flex_none()
        .flex()
        .flex_col()
        .justify_between()
        // The first page starts level with the sheet beside it.
        .px_2()
        .pb_2()
        .child(PageName::ALL.iter().fold(pages, |pages, &page| {
            pages
                .item(page.icon(), page.title())
                .keys(format!("Ctrl+{}", page as usize + 1))
        }))
        .child(status::status(snapshot, status_line, cx))
}

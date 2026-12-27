//! Displays the license texts for vstretch and the third-party software built
//! into the executable (GPUI, Inter, Lucide/Feather, option-ext, and NVAPI).

use gpui::{Context, EventEmitter, FocusHandle, FontWeight, Window, div, prelude::*, px};
use vstretch_ui::{ActiveTheme, Button, Dialog, ScrollArea, theme::CAPTION};

pub enum LicensesDialogEvent {
    Close,
}

pub struct LicensesDialog {
    scroll_focus: FocusHandle,
}

impl EventEmitter<LicensesDialogEvent> for LicensesDialog {}

impl LicensesDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let scroll_focus = cx.focus_handle().tab_stop(true);
        window.focus(&scroll_focus, cx);
        Self { scroll_focus }
    }
}

const OVERVIEW: &str = "\
vstretch is under the MIT license. vstretch.exe also contains work by other \
people under their own licenses:

- GPUI (2022-2025 Zed Industries, Inc.): Apache License 2.0
- Inter 4.001 (2016 The Inter Project Authors): SIL Open Font License 1.1
- Lucide Icons (2026 Lucide Icons and Contributors) and Feather icons \
(2013-present Cole Bemis): ISC and MIT licenses
- NVIDIA NVAPI header definitions (NVIDIA Corporation): MIT license
- option-ext: Mozilla Public License 2.0 (https://www.mozilla.org/MPL/2.0/). \
Used unchanged; its source is at https://crates.io/crates/option-ext.

The other Rust crates listed in Cargo.lock use permissive licenses (MIT, \
Apache-2.0, BSD, ISC, Zlib, Unicode-3.0).";

const SECTIONS: &[(&str, &str)] = &[
    ("Overview & option-ext (MPL-2.0)", OVERVIEW),
    ("vstretch (MIT)", include_str!("../../../LICENSE")),
    (
        "Inter typeface (SIL Open Font License 1.1)",
        include_str!("../../ui/fonts/LICENSE.txt"),
    ),
    (
        "Lucide & Feather icons (ISC / MIT)",
        include_str!("../../ui/icons/LICENSE.txt"),
    ),
    (
        "NVAPI (MIT)",
        include_str!("../../core/src/display/win32/NVAPI-LICENSE.txt"),
    ),
    (
        "GPUI (Apache License 2.0)",
        include_str!("../../ui/LICENSE-APACHE"),
    ),
];

impl Render for LicensesDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let body = ScrollArea::new("licenses-body", px(300.))
            .track_focus(self.scroll_focus.clone())
            .children(SECTIONS.iter().enumerate().map(|(index, (title, text))| {
                div()
                    .pr(px(12.))
                    .when(index > 0, |this| {
                        this.mt_4().pt_4().border_t_1().border_color(theme.line)
                    })
                    .child(
                        div()
                            .mb_2()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(*title),
                    )
                    .child(
                        div()
                            .text_size(CAPTION.0)
                            .line_height(CAPTION.1)
                            .text_color(theme.muted)
                            .child(text.trim()),
                    )
            }));
        Dialog::new("licenses", "Licenses")
            .width(px(660.))
            .on_dismiss(cx.processor(|_, (), _, cx| cx.emit(LicensesDialogEvent::Close)))
            .child(div().mb(px(16.)).child(body))
            .child(
                div().flex().justify_end().child(
                    Button::new("close-licenses", "Close")
                        .primary()
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(LicensesDialogEvent::Close))),
                ),
            )
    }
}

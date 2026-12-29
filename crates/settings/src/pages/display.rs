//! Display: what native means, and how fast the screen runs.

use gpui::{Context, prelude::*};
use vstretch_core::engine::{Command, Snapshot};
use vstretch_ui::{Card, Page, PageHeader, Row, Select};

use super::PageName;
use crate::{
    SettingsView,
    options::{self, Options},
};

impl SettingsView {
    pub(super) fn display_page(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Page {
        let title = PageName::Display.title();
        let native = "Native resolution";
        let native_refresh = "Native refresh rate";
        let stretched_refresh = "Stretched refresh rate";
        let size = options::native_size(snapshot);
        let rows = [
            Some(
                Row::new(native)
                    .detail("What your screen goes back to.")
                    .child(self.menu("native-size", native, size, Command::NativeSize, cx)),
            ),
            options::native_refresh(snapshot).map(|rates| {
                Row::new(native_refresh).child(self.menu(
                    "native-refresh",
                    native_refresh,
                    rates,
                    Command::NativeRefresh,
                    cx,
                ))
            }),
            Some(Row::new(stretched_refresh).child(self.menu(
                "stretched-refresh",
                stretched_refresh,
                options::stretched_refresh(snapshot),
                Command::StretchRefresh,
                cx,
            ))),
        ];
        Page::new(title)
            .child(PageHeader::new(title))
            .child(Card::new().children(rows.into_iter().flatten()))
    }

    fn menu<T: Copy + 'static>(
        &self,
        id: &'static str,
        label: &'static str,
        options: Options<T>,
        command: fn(Option<T>) -> Command,
        cx: &mut Context<Self>,
    ) -> Select {
        let Options {
            values,
            labels,
            selected,
        } = options;
        let labels = labels.into_iter().map(Into::into).collect();
        let choose = move |index: usize| command(values.get(index).copied().flatten());
        Select::new(id, label, labels, selected).on_change(self.sends(choose, cx))
    }
}

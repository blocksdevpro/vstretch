//! Presets: the size to stretch to.

use gpui::{Context, div, prelude::*, px};
use vstretch_core::{
    display::Size,
    engine::{Command, Snapshot},
};
use vstretch_ui::{Button, Card, ChoiceRow, Expander, LinkButton, Page, PageHeader, SectionLabel};

use super::PageName;
use crate::{
    AskedSize, SettingsView,
    presets::{Choice, PresetList, is_built_in},
};

/// Named after the size, so a row stays the same row when others change.
fn id_of(size: Size) -> u64 {
    u64::from(size.width) << 32 | u64::from(size.height)
}

impl SettingsView {
    pub(super) fn presets_page(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Page {
        let title = PageName::Presets.title();
        let custom = Button::new("custom", "Custom…")
            .on_click(cx.listener(|view, _, window, cx| view.open_custom_dialog(window, cx)));
        let mut page = Page::new(title).child(PageHeader::new(title).action(custom));

        let list = PresetList::new(snapshot);
        let chosen = self.chosen_size(snapshot);
        let (missing_title, missing_detail) = list.missing_text(snapshot);
        for (index, group) in list.groups.into_iter().enumerate() {
            let heading = SectionLabel::new(group.heading);
            let rows = group.choices.into_iter().map(|choice| {
                let is_chosen = choice.size == chosen;
                self.preset_row(choice, is_chosen, cx)
            });
            let card = Card::new().children(rows.collect::<Vec<_>>());
            page = page
                .child(if index == 0 { heading.first() } else { heading })
                .child(card);
        }
        if list.missing.is_empty() {
            return page;
        }

        let row = Expander::new("missing", missing_title, missing_detail, self.shows_missing)
            .on_toggle(cx.processor(|view, open, _, cx| view.show_missing_sizes(open, cx)));
        let row = list.missing.into_iter().fold(row, |row, missing| {
            let size = missing.size;
            let row = row.item(size.to_string(), missing.note);
            if !missing.can_add {
                return row;
            }
            let add = LinkButton::new(("add", id_of(size)), "Add")
                .aria_label(format!("Add {size}"))
                .on_click(cx.listener(move |view, _, _, cx| view.add_size(size, cx)));
            row.action(add)
        });
        page.child(div().pt(px(26.)).child(Card::new().child(row)))
    }

    fn preset_row(&self, choice: Choice, chosen: bool, cx: &mut Context<Self>) -> ChoiceRow {
        let Choice { size, note, added } = choice;
        let mut row = ChoiceRow::new(("preset", id_of(size)), size.to_string(), chosen)
            .on_choose(cx.processor(move |view, (), _, cx| view.choose_size(size, cx)));
        if let Some(note) = note {
            row = row.note(note);
        }
        if added {
            let remove = LinkButton::new(("remove", id_of(size)), "Remove")
                .aria_label(format!("Remove {size}"))
                .on_click(cx.listener(move |view, _, _, cx| {
                    // The row under it would pick the size.
                    cx.stop_propagation();
                    view.engine(cx).send(Command::RemoveSize(size));
                }));
            row = row.action(remove);
        }
        row
    }

    /// Puts the size on screen for a moment. The engine then asks to keep it.
    pub(crate) fn add_size(&mut self, size: Size, cx: &mut Context<Self>) {
        if self.snapshot(cx).switching.is_none() {
            self.asked_add = true;
            self.engine(cx).send(Command::AddSize(size));
        }
    }

    /// Opens or closes the row of sizes the monitor doesn't offer.
    pub fn show_missing_sizes(&mut self, show: bool, cx: &mut Context<Self>) {
        self.shows_missing = show;
        cx.notify();
    }

    pub(crate) fn choose_size(&mut self, size: Size, cx: &mut Context<Self>) {
        self.ask_for_size(size, Command::Preset(size), cx);
    }

    /// A built-in size typed by hand is only picked. Remembering it would push
    /// out the custom size that isn't in the list.
    pub(crate) fn use_custom_size(&mut self, size: Size, cx: &mut Context<Self>) {
        if self.snapshot(cx).can_add(size) {
            self.add_size(size, cx);
            return;
        }
        let command = if is_built_in(size) {
            Command::Preset(size)
        } else {
            Command::Custom(size)
        };
        self.ask_for_size(size, command, cx);
    }

    fn ask_for_size(&mut self, size: Size, command: Command, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        // The engine takes one switch at a time, and drops this one too.
        if snapshot.switching.is_some() || size == self.chosen_size(&snapshot) {
            return;
        }
        self.asked_size = Some(AskedSize {
            size,
            switching: false,
        });
        self.engine(cx).send(command);
        cx.notify();
    }

    /// Where the check is: on what was clicked, or else on what is saved.
    pub(crate) fn chosen_size(&self, snapshot: &Snapshot) -> Size {
        match &self.asked_size {
            Some(asked) => asked.size,
            None => snapshot.stretch_size(),
        }
    }

    /// While stretched, the engine saves a size only after the screen has shown
    /// it. The check waits for that, then goes by the snapshot again.
    pub(crate) fn settle_asked_size(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.snapshot(cx);
        let Some(asked) = &mut self.asked_size else {
            return;
        };
        if snapshot.switching.is_some() {
            asked.switching = true;
        } else if asked.switching
            || asked.size == snapshot.stretch_size()
            || snapshot.notice.is_some()
        {
            self.asked_size = None;
        }
    }
}

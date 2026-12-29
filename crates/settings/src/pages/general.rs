//! General: startup, updates, and details for a bug report.

use std::time::Duration;

use gpui::{ClipboardItem, Context, Task, prelude::*, px};
use vstretch_core::{
    VERSION,
    engine::{self, Command, Snapshot, Update},
};
use vstretch_ui::{Button, Card, Page, PageHeader, Row, SectionLabel, Switch};

use super::PageName;
use crate::SettingsView;

const COPIED_FOR: Duration = Duration::from_millis(1400);
/// The width of "Copy details", so the button stays put while it says "Copied".
const COPY_WIDTH: f32 = 105.;

/// Where the "Copy details" button is.
#[derive(Default)]
pub enum CopyState {
    #[default]
    Ready,
    /// Asking Windows for the details, which can take a second.
    Working(#[expect(dead_code, reason = "dropping it would stop the copy")] Task<()>),
    Copied(#[expect(dead_code, reason = "dropping it would stop the timer")] Task<()>),
}

impl SettingsView {
    pub(super) fn general_page(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Page {
        let title = PageName::General.title();
        let startup = "Start with Windows";
        let sharing = "Share anonymous usage";
        let copied = matches!(self.copy, CopyState::Copied(_));
        Page::new(title)
            .child(PageHeader::new(title))
            .child(
                Card::new()
                    .child(
                        Row::new(startup)
                            .detail("Waits in the tray until you need it.")
                            .child(
                                Switch::new("startup", startup, snapshot.starts_with_windows)
                                    .on_change(self.sends(Command::StartWithWindows, cx)),
                            ),
                    )
                    .children(snapshot.shares_usage.map(|on| {
                        Row::new(sharing)
                            .detail("Helps find problems. Never names or files.")
                            .child(
                                Switch::new("sharing", sharing, on)
                                    .on_change(self.sends(Command::ShareUsage, cx)),
                            )
                    })),
            )
            .child(SectionLabel::new("About"))
            .child(
                Card::new()
                    .child(self.version_row(&snapshot.update, cx))
                    .child(
                        Row::new("Report a problem")
                            .detail("Copies your GPU and display details to paste on GitHub.")
                            .child(
                                Button::new("copy", if copied { "Copied" } else { "Copy details" })
                                    .min_width(px(COPY_WIDTH))
                                    .on_click(cx.listener(|view, _, _, cx| view.copy_details(cx))),
                            ),
                    )
                    .child(
                        Row::new("Licenses")
                            .detail("vstretch, GPUI, Inter, Lucide and other software.")
                            .child(
                                Button::new("licenses", "View licenses").on_click(cx.listener(
                                    |view, _, window, cx| {
                                        view.open_licenses_dialog(window, cx);
                                    },
                                )),
                            ),
                    ),
            )
    }

    fn version_row(&self, update: &Update, cx: &mut Context<Self>) -> Row {
        let text = UpdateText::new(update);
        let button = Button::new("update", text.button).disabled(text.command.is_none());
        let button = match text.command {
            Some(command) => {
                let send = self.sends(move |()| command.clone(), cx);
                button.on_click(move |_, window, cx| send((), window, cx))
            }
            None => button,
        };
        Row::new(format!("vstretch {VERSION}"))
            .detail(text.detail)
            .child(button)
    }

    fn copy_details(&mut self, cx: &mut Context<Self>) {
        if matches!(self.copy, CopyState::Working(_)) {
            return;
        }
        let snapshot = self.snapshot(cx);
        let report = cx.background_spawn(async move { engine::report(&snapshot) });
        self.copy = CopyState::Working(cx.spawn(async move |view, cx| {
            let report = report.await;
            view.update(cx, |view, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(report));
                view.show_copied(cx);
            })
            .ok();
        }));
    }

    fn show_copied(&mut self, cx: &mut Context<Self>) {
        self.copy = CopyState::Copied(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(COPIED_FOR).await;
            view.update(cx, |view, cx| {
                view.copy = CopyState::Ready;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

/// What the version row says, and what its button does. No command means there
/// is nothing to press right now.
#[derive(Debug, PartialEq)]
struct UpdateText {
    detail: String,
    button: &'static str,
    command: Option<Command>,
}

impl UpdateText {
    fn new(update: &Update) -> Self {
        let check = "Check for updates";
        let install = "Install and restart";
        let retry = "Try again";
        let (detail, button, command) = match update {
            Update::Unknown => (
                "Not checked yet.".into(),
                check,
                Some(Command::CheckForUpdates),
            ),
            Update::Checking => ("Checking…".into(), check, None),
            Update::Latest => (
                "You have the latest version.".into(),
                check,
                Some(Command::CheckForUpdates),
            ),
            Update::Ready(version) => (
                format!("Version {version} is ready."),
                install,
                Some(Command::InstallUpdate { show_window: true }),
            ),
            Update::Installing(version) => {
                (format!("Installing version {version}…"), install, None)
            }
            Update::Finishing(version) => (
                format!("Finishing version {version} before quitting…"),
                install,
                None,
            ),
            Update::CheckFailed => (
                "Couldn’t check for updates.".into(),
                retry,
                Some(Command::CheckForUpdates),
            ),
            Update::InstallFailed(version) => (
                format!("Couldn’t install version {version}."),
                retry,
                Some(Command::InstallUpdate { show_window: true }),
            ),
        };
        Self {
            detail,
            button,
            command,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_update_state_has_words_and_the_right_button() {
        let version = || "2.1.0".to_owned();
        for (update, detail, button, command) in [
            (
                Update::Unknown,
                "Not checked yet.",
                "Check for updates",
                Some(Command::CheckForUpdates),
            ),
            (Update::Checking, "Checking…", "Check for updates", None),
            (
                Update::Ready(version()),
                "Version 2.1.0 is ready.",
                "Install and restart",
                Some(Command::InstallUpdate { show_window: true }),
            ),
            (
                Update::Installing(version()),
                "Installing version 2.1.0…",
                "Install and restart",
                None,
            ),
            (
                Update::Finishing(version()),
                "Finishing version 2.1.0 before quitting…",
                "Install and restart",
                None,
            ),
            (
                Update::CheckFailed,
                "Couldn’t check for updates.",
                "Try again",
                Some(Command::CheckForUpdates),
            ),
            (
                Update::InstallFailed(version()),
                "Couldn’t install version 2.1.0.",
                "Try again",
                Some(Command::InstallUpdate { show_window: true }),
            ),
        ] {
            let expected = UpdateText {
                detail: detail.into(),
                button,
                command,
            };
            assert_eq!(UpdateText::new(&update), expected);
        }
    }
}

//! The pages of vstretch's settings window.
//!
//! [`SettingsView`] is the window's whole content. It draws the engine's latest
//! [`Snapshot`] and sends [`Command`]s back; it never touches the display, the
//! settings file or Windows itself.

mod custom_dialog;
mod custom_size;
#[cfg(test)]
#[path = "../examples/support/monitors.rs"]
mod fixtures;
mod keep_dialog;
mod licenses_dialog;
mod monitor;
mod options;
mod pages;
mod presets;
mod recorder;
mod sidebar;
mod status;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use gpui::{
    AnyView, App, Context, Entity, FocusHandle, Global, IntoElement, KeyDownEvent, Render,
    Subscription, Window, div, prelude::*, px,
};
use vstretch_core::{
    display::Size,
    engine::{Command, Handle, Snapshot},
};
use vstretch_ui::{ActiveTheme, TITLE_BAR_HEIGHT, TitleBar, theme};

pub use pages::PageName;

use custom_dialog::{CustomDialog, CustomDialogEvent};
use keep_dialog::KeepDialog;
use licenses_dialog::{LicensesDialog, LicensesDialogEvent};
use pages::general::CopyState;
use recorder::Recorder;

/// What the window draws and who it talks to. The app keeps one for as long as
/// it runs and updates `snapshot` on every change, window or not.
pub struct Model {
    pub snapshot: Arc<Snapshot>,
    pub engine: Handle,
}

/// The size of the window's content, in logical pixels. The title bar is part of
/// it: open the window with [`TitleBar::options`].
pub const WINDOW_SIZE: (f32, f32) = (780., TITLE_BAR_HEIGHT + 448.);

/// Outlives the window, so opening it again comes back to the same page.
#[derive(Default)]
struct LastPage(PageName);

impl Global for LastPage {}

/// Holds only what the engine doesn't know: what is open, and what was asked
/// for a moment ago.
pub struct SettingsView {
    model: Entity<Model>,
    /// Keeps shortcuts working while no control has the focus.
    focus: FocusHandle,
    page: PageName,
    dialog: Option<OpenDialog>,
    /// Open for as long as a new size is on trial.
    keep: Option<Entity<KeepDialog>>,
    recorder: Recorder,
    /// Whether the row of sizes the monitor doesn't offer is open.
    shows_missing: bool,
    /// The preset that was just clicked, until the engine says how it went.
    asked_size: Option<AskedSize>,
    /// True after sending `AddSize` until the engine reports the trial or ends switching.
    asked_add: bool,
    switching: Option<status::Switching>,
    copy: CopyState,
}

struct AskedSize {
    size: Size,
    /// The screen has started to change since.
    switching: bool,
}

struct OpenDialog {
    view: AnyView,
    /// What had the focus before, to give it back.
    opener: Option<FocusHandle>,
    _events: Subscription,
}

impl SettingsView {
    pub fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        theme::follow_window(window, cx);
        cx.observe_window_appearance(window, |_, window, cx| theme::follow_window(window, cx))
            .detach();
        cx.observe(&model, |view, _, cx| {
            let snapshot = view.snapshot(cx);
            if !snapshot.config.hotkey_enabled {
                view.stop_recording(cx);
            }
            if snapshot.trial.is_some() || snapshot.notice.is_some() {
                view.asked_add = false;
            }
            view.settle_asked_size(cx);
            view.follow_switching(cx);
            view.follow_trial(cx);
            cx.notify();
        })
        .detach();
        // Listening for a hotkey must end with the window's focus, and with the
        // window. The engine would wait for it forever.
        cx.observe_window_activation(window, |view, window, cx| {
            if !window.is_window_active() {
                view.stop_recording(cx);
            }
            // The title bar is quieter in the background.
            cx.notify();
        })
        .detach();
        cx.on_release(|view, cx| {
            let engine = view.engine(cx);
            view.recorder.stop(&engine);
            // Nobody is left to say yes, even if the trial is still starting.
            let snapshot = view.snapshot(cx);
            if snapshot.trial.is_some() || snapshot.switching.is_some() || view.asked_add {
                engine.send(Command::KeepSize(false));
            }
        })
        .detach();

        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.on_focus_lost(window, |view, window, cx| window.focus(&view.focus, cx))
            .detach();

        let mut view = Self {
            model,
            focus,
            page: cx.default_global::<LastPage>().0,
            dialog: None,
            keep: None,
            recorder: Recorder::default(),
            shows_missing: false,
            asked_size: None,
            asked_add: false,
            switching: None,
            copy: CopyState::default(),
        };
        // It can open in the middle of a change.
        view.follow_switching(cx);
        view.follow_trial(cx);
        view
    }

    pub fn open_page(&mut self, page: PageName, cx: &mut Context<Self>) {
        if page == self.page {
            return;
        }
        self.stop_recording(cx);
        self.page = page;
        cx.set_global(LastPage(page));
        cx.notify();
    }

    /// Asks for a size that isn't in the list.
    pub fn open_custom_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.keep.is_some() || self.snapshot(cx).switching.is_some() {
            return;
        }
        let opener = window.focused(cx);
        let view = cx.new(|cx| CustomDialog::new(self.model.clone(), window, cx));
        let events = cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            if let CustomDialogEvent::Use(size) = event {
                this.use_custom_size(*size, cx);
            }
            this.close_dialog(window, cx);
        });
        self.dialog = Some(OpenDialog {
            view: view.into(),
            opener,
            _events: events,
        });
        cx.notify();
    }

    /// Shows the license texts for vstretch and the third-party work embedded in it.
    pub fn open_licenses_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.keep.is_some() {
            return;
        }
        let opener = window.focused(cx);
        let view = cx.new(|cx| LicensesDialog::new(window, cx));
        let events = cx.subscribe_in(&view, window, |this, _, event, window, cx| {
            let LicensesDialogEvent::Close = event;
            this.close_dialog(window, cx);
        });
        self.dialog = Some(OpenDialog {
            view: view.into(),
            opener,
            _events: events,
        });
        cx.notify();
    }

    fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dialog) = self.dialog.take() {
            window.focus(&dialog.opener.unwrap_or(self.focus.clone()), cx);
            cx.notify();
        }
    }

    /// Asks about a new size as long as it is on screen.
    fn follow_trial(&mut self, cx: &mut Context<Self>) {
        let trial = self.snapshot(cx).trial;
        if trial.is_some() {
            // Two dialogs would fight for focus and cover Keep / Go back, and a
            // hotkey that is being recorded would take their keys.
            self.dialog = None;
            if self.recorder.is_listening() {
                self.stop_recording(cx);
            }
        }
        let asked = self.keep.as_ref().map(|dialog| dialog.read(cx).trial);
        if asked != trial {
            let model = self.model.clone();
            self.keep = trial.map(|trial| cx.new(|cx| KeepDialog::new(model, trial, cx)));
        }
    }

    fn snapshot(&self, cx: &App) -> Arc<Snapshot> {
        self.model.read(cx).snapshot.clone()
    }

    fn engine(&self, cx: &App) -> Handle {
        self.model.read(cx).engine.clone()
    }

    /// A control's handler that sends its new value and nothing else.
    fn sends<T, C: Fn(T) -> Command + 'static>(
        &self,
        command: C,
        cx: &App,
    ) -> impl Fn(T, &mut Window, &mut App) + use<T, C> {
        let engine = self.engine(cx);
        move |value, _, _| engine.send(command(value))
    }

    /// Ctrl+Tab goes through the pages and Ctrl+1 to Ctrl+5 opens one.
    fn page_shortcut(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let covered = self.dialog.is_some() || self.keep.is_some();
        if !modifiers.control || modifiers.alt || modifiers.platform || covered {
            return;
        }
        let pages = PageName::ALL;
        let open = self.page as usize;
        let index = match (keystroke.key.as_str(), modifiers.shift) {
            ("tab", false) => (open + 1) % pages.len(),
            ("tab", true) => (open + pages.len() - 1) % pages.len(),
            (key, false) => match key.parse::<usize>() {
                Ok(number) if (1..=pages.len()).contains(&number) => number - 1,
                _ => return,
            },
            _ => return,
        };
        self.open_page(pages[index], cx);
        cx.stop_propagation();
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let snapshot = self.snapshot(cx);
        let status_line = self.status_line(&snapshot);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.frame)
            .text_color(theme.text)
            .font_family(theme::FONT)
            .font_features(theme::font_features())
            .text_size(theme::BODY.0)
            .line_height(theme::BODY.1)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::page_shortcut))
            .capture_key_up(cx.listener(|view, _, _, cx| view.key_released(cx)))
            .child(TitleBar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(sidebar::sidebar(self.page, &snapshot, status_line, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .pr(px(8.))
                            .pb(px(8.))
                            .flex()
                            .child(self.render_page(&snapshot, cx)),
                    )
                    .children(self.dialog.as_ref().map(|dialog| dialog.view.clone()))
                    .children(self.keep.clone()),
            )
    }
}

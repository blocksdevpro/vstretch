//! The window as a whole, without a screen: what it remembers, what it tells
//! the engine, and what it shows until the engine has answered.

use std::sync::{Arc, Mutex};

use gpui::{
    AppContext as _, Entity, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext,
};
use vstretch_core::{
    config::Profile,
    display::Size,
    engine::{Command, Handle, Notice, Snapshot, Target},
};

use crate::{
    Model, PageName, SettingsView,
    fixtures::{self, OFFER_1440P},
};

struct Window<'a> {
    view: Entity<SettingsView>,
    model: Entity<Model>,
    sent: Arc<Mutex<Vec<Command>>>,
    cx: &'a mut VisualTestContext,
}

/// Opens the window with an engine that only writes down what it is told.
fn open(cx: &mut TestAppContext) -> Window<'_> {
    cx.update(|cx| {
        if !cx.has_global::<vstretch_ui::Theme>() {
            vstretch_ui::init(cx).unwrap();
        }
    });
    let sent = Arc::new(Mutex::new(Vec::new()));
    let log = sent.clone();
    let model = cx.new(|_| Model {
        snapshot: Arc::new(fixtures::snapshot((2560, 1440), 180, OFFER_1440P)),
        engine: Handle::new(move |command| log.lock().unwrap().push(command)),
    });
    let (view, cx) = cx.add_window_view(|window, cx| SettingsView::new(model.clone(), window, cx));
    Window {
        view,
        model,
        sent,
        cx,
    }
}

impl Window<'_> {
    fn sent(&self) -> Vec<Command> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }

    /// The engine says that something is different.
    fn change(&mut self, change: impl FnOnce(&mut Snapshot)) {
        self.model.update(self.cx, |model, cx| {
            change(Arc::make_mut(&mut model.snapshot));
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn page(&mut self) -> PageName {
        self.view.read_with(self.cx, |view, _| view.page)
    }

    /// The size with the check.
    fn chosen(&mut self) -> Size {
        self.view
            .read_with(self.cx, |view, cx| view.chosen_size(&view.snapshot(cx)))
    }

    fn record(&mut self) {
        self.view.update_in(self.cx, |view, window, cx| {
            view.open_page(PageName::Hotkeys, cx);
            view.record_hotkey(window, cx);
        });
        assert_eq!(self.sent(), [Command::RecordHotkey(true)]);
    }

    fn release(&mut self, key: &'static str) {
        self.cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse(key).unwrap(),
        });
    }
}

const ENDED: [Command; 1] = [Command::RecordHotkey(false)];

#[gpui::test]
fn chosen_keys_are_sent_once_they_are_up(cx: &mut TestAppContext) {
    let mut window = open(cx);
    window.record();
    window.cx.simulate_keystrokes("s");
    let needs_modifier = |view: &SettingsView, _: &gpui::App| view.recorder.needs_modifier();
    assert!(window.view.read_with(window.cx, needs_modifier));

    // The key repeats while it is held.
    window
        .cx
        .simulate_keystrokes("ctrl-alt-k ctrl-alt-k ctrl-alt-k");
    assert_eq!(window.sent(), []);
    window.release("k");
    let hotkey = Command::Hotkey("Ctrl+Alt+K".into());
    assert_eq!(window.sent(), [Command::RecordHotkey(false), hotkey]);

    // It listens no more, so these are ordinary keys again.
    window.cx.simulate_keystrokes("ctrl-alt-j");
    window.release("j");
    assert_eq!(window.sent(), []);
}

#[gpui::test]
fn listening_always_ends(cx: &mut TestAppContext) {
    let mut window = open(cx);
    window.record();
    window.cx.simulate_keystrokes("escape");
    assert_eq!(window.sent(), ENDED);

    window.record();
    let open_games = |view: &mut SettingsView, cx: &mut gpui::Context<_>| {
        view.open_page(PageName::Games, cx);
    };
    window.view.update(window.cx, open_games);
    assert_eq!(window.sent(), ENDED);

    window.record();
    window.cx.simulate_click(
        gpui::point(gpui::px(500.), gpui::px(400.)),
        Modifiers::none(),
    );
    assert_eq!(window.sent(), ENDED);

    window.cx.update(|window, _| window.activate_window());
    window.cx.run_until_parked();
    window.record();
    window.cx.deactivate_window();
    assert_eq!(window.sent(), ENDED);

    window.record();
    let sent = window.sent.clone();
    let Window {
        view, model, cx, ..
    } = window;
    drop((view, model));
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(*sent.lock().unwrap(), ENDED);
}

#[gpui::test]
fn no_key_reaches_a_control_while_listening(cx: &mut TestAppContext) {
    let mut window = open(cx);
    window.record();
    // Shift+Tab, Ctrl+Tab and Ctrl+1 would all go somewhere otherwise.
    window.cx.simulate_keystrokes("ctrl-tab");
    window.release("tab");
    assert_eq!(window.page(), PageName::Hotkeys);
    assert_eq!(
        window.sent(),
        [
            Command::RecordHotkey(false),
            Command::Hotkey("Ctrl+Tab".into())
        ]
    );
}

#[gpui::test]
fn the_page_outlives_the_window(cx: &mut TestAppContext) {
    let mut window = open(cx);
    assert_eq!(window.page(), PageName::Presets);
    window.cx.simulate_keystrokes("ctrl-3");
    assert_eq!(window.page(), PageName::Games);
    window.cx.simulate_keystrokes("ctrl-tab ctrl-tab ctrl-tab");
    assert_eq!(window.page(), PageName::Presets);
    window.cx.simulate_keystrokes("ctrl-shift-tab");
    assert_eq!(window.page(), PageName::General);
    window.cx.update(|window, _| window.remove_window());
    assert_eq!(open(cx).page(), PageName::General);
}

#[gpui::test]
fn the_check_waits_for_the_engine(cx: &mut TestAppContext) {
    let mut window = open(cx);
    let (old, small, large) = (
        Size::new(1920, 1440),
        Size::new(1280, 960),
        Size::new(1600, 1200),
    );
    let click = |window: &mut Window, size| {
        window
            .view
            .update(window.cx, |view, cx| view.choose_size(size, cx));
        window.sent()
    };
    let save = |now: &mut Snapshot, size: Size| {
        now.switching = None;
        now.config.stretch = Profile::new(size.width, size.height);
    };

    // Refused twice in a row, while the first notice is still up.
    for _ in 0..2 {
        assert_eq!(click(&mut window, large), [Command::Preset(large)]);
        assert_eq!(window.chosen(), large);
        window.change(|now| now.switching = Some(Target::Stretch));
        assert_eq!(window.chosen(), large);
        // The engine is busy, so this would lead nowhere.
        assert_eq!(click(&mut window, small), []);
        assert_eq!(window.chosen(), large);
        window.change(|now| {
            now.switching = None;
            now.notice = Some(Notice::CantUse(large));
        });
        assert_eq!(window.chosen(), old);
    }
    window.change(|now| now.notice = None);

    // Something else changes before the engine gets to it.
    click(&mut window, small);
    window.change(|now| now.starts_with_windows = false);
    assert_eq!(window.chosen(), small);
    window.change(|now| now.switching = Some(Target::Stretch));
    window.change(|now| save(now, small));
    assert_eq!(window.chosen(), small);

    // A second click before the screen starts to change. The engine drops it
    // while stretched, and takes both while native.
    click(&mut window, old);
    click(&mut window, large);
    window.change(|now| now.switching = Some(Target::Stretch));
    window.change(|now| save(now, old));
    assert_eq!(window.chosen(), old);
    click(&mut window, small);
    click(&mut window, large);
    window.change(|now| save(now, small));
    assert_eq!(window.chosen(), large);
    window.change(|now| save(now, large));
    assert_eq!(window.chosen(), large);
}

#[gpui::test]
fn only_sizes_missing_from_the_list_are_remembered(cx: &mut TestAppContext) {
    let window = open(cx);
    for (size, command) in [
        (Size::new(1280, 768), Command::Custom(Size::new(1280, 768))),
        (
            Size::new(1440, 1080),
            Command::Preset(Size::new(1440, 1080)),
        ),
    ] {
        let use_size = |view: &mut SettingsView, cx: &mut gpui::Context<_>| {
            view.use_custom_size(size, cx);
        };
        window.view.update(window.cx, use_size);
        assert_eq!(window.sent(), [command]);
    }
}

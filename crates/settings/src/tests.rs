//! The window as a whole, without a screen: what it remembers, what it tells
//! the engine, and what it shows until the engine has answered.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui::{
    AppContext as _, Entity, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext,
    point, px,
};
use vstretch_core::{
    config::Profile,
    display::{Mode, Size},
    engine::{Command, Handle, Notice, Snapshot, Target, Trial},
};

use crate::{
    Model, PageName, SettingsView,
    fixtures::{self, OFFER_1440P},
    status::is_on,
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
fn the_switch_moves_at_once_and_the_line_changes_once(cx: &mut TestAppContext) {
    let mut window = open(cx);
    let native = "Native until a game opens";
    let shows = |window: &mut Window| {
        window.view.read_with(window.cx, |view, cx| {
            let snapshot = view.snapshot(cx);
            (is_on(&snapshot), view.status_line(&snapshot))
        })
    };
    let wait = |window: &mut Window, time| {
        window.cx.executor().advance_clock(time);
        window.cx.run_until_parked();
    };
    let almost = Duration::from_millis(900);
    assert_eq!(shows(&mut window), (false, native.into()));

    // Refused: the switch goes back, and the line says why.
    window.change(|now| now.switching = Some(Target::Stretch));
    assert_eq!(shows(&mut window), (true, native.into()));
    let odd = fixtures::snapshot((1280, 720), 60, OFFER_1440P).current;
    window.change(|now| {
        // Moved half way, and on its way back.
        now.switching = Some(Target::Native);
        now.current = odd;
    });
    assert_eq!(shows(&mut window), (false, native.into()));
    window.change(|now| {
        now.switching = None;
        now.current = now.native;
        now.notice = Some(Notice::CantUse(Size::new(1920, 1440)));
    });
    let refused = "Can’t use 1920\u{a0}×\u{a0}1440";
    assert_eq!(shows(&mut window), (false, refused.into()));
    window.change(|now| now.notice = None);

    // As long as most screens take, and then one that takes long.
    for slow in [false, true] {
        window.change(|now| now.switching = Some(Target::Stretch));
        wait(&mut window, almost);
        assert_eq!(shows(&mut window), (true, native.into()));
        if slow {
            wait(&mut window, almost);
            assert_eq!(shows(&mut window), (true, "Switching…".into()));
        }
        window.change(|now| {
            now.switching = None;
            now.stretched = true;
            now.current = fixtures::snapshot((1920, 1440), 180, OFFER_1440P).current;
        });
        let stretched = "1920\u{a0}×\u{a0}1440";
        assert_eq!(shows(&mut window), (true, stretched.into()));
        // The old timer has nothing left to say.
        wait(&mut window, 2 * almost);
        assert_eq!(shows(&mut window), (true, stretched.into()));
        window.change(|now| {
            now.stretched = false;
            now.current = now.native;
        });
    }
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

#[gpui::test]
fn a_new_size_is_added_only_after_a_yes(cx: &mut TestAppContext) {
    let mut window = open(cx);
    let new = Size::new(1800, 1440);
    for typed in [false, true] {
        window.view.update(window.cx, |view, cx| match typed {
            true => view.use_custom_size(new, cx),
            false => view.add_size(new, cx),
        });
        assert_eq!(window.sent(), [Command::AddSize(new)]);
    }
    let asks = |window: &mut Window| {
        window
            .view
            .read_with(window.cx, |view, _| view.keep.clone())
    };
    assert!(asks(&mut window).is_none());

    let ends = window.cx.executor().now() + Duration::from_secs(15);
    window.change(|now| now.trial = Some(Trial { size: new, ends }));
    let dialog = asks(&mut window).expect("nobody asks");
    let says = |window: &mut Window, time| {
        dialog.update(window.cx, |dialog, cx| {
            assert!(dialog.text(cx).contains(time), "{}", dialog.text(cx));
        });
    };
    says(&mut window, "in 15 seconds");
    window.cx.executor().advance_clock(Duration::from_secs(14));
    window.cx.run_until_parked();
    says(&mut window, "in 1 second.");
    // Enter alone must not keep a size that nobody can see.
    window.cx.simulate_keystrokes("enter space ctrl-3");
    assert_eq!(window.sent(), []);
    assert_eq!(window.page(), PageName::Presets);
    window.cx.simulate_keystrokes("escape");
    assert_eq!(window.sent(), [Command::KeepSize(false)]);
    window.change(|now| now.trial = None);
    assert!(asks(&mut window).is_none());

    // Closing the window is no yes either.
    window.change(|now| now.trial = Some(Trial { size: new, ends }));
    drop(dialog);
    let sent = window.sent.clone();
    let Window {
        view, model, cx, ..
    } = window;
    drop((view, model));
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(*sent.lock().unwrap(), [Command::KeepSize(false)]);
}

#[gpui::test]
fn trial_closes_open_dialog_and_keep_dialog_never_says_zero_seconds(cx: &mut TestAppContext) {
    let mut window = open(cx);
    window.view.update_in(window.cx, |view, win, cx| {
        view.open_custom_dialog(win, cx);
    });
    assert!(
        window
            .view
            .read_with(window.cx, |view, _| view.dialog.is_some())
    );

    let new = Size::new(1800, 1440);
    let ends = window.cx.executor().now() + Duration::from_secs(15);
    window.change(|now| now.trial = Some(Trial { size: new, ends }));
    assert!(
        window
            .view
            .read_with(window.cx, |view, _| view.dialog.is_none())
    );
    let dialog = window
        .view
        .read_with(window.cx, |view, _| view.keep.clone())
        .expect("keep dialog");

    // Can't open Custom while a trial is up.
    window.view.update_in(window.cx, |view, win, cx| {
        view.open_custom_dialog(win, cx);
    });
    assert!(
        window
            .view
            .read_with(window.cx, |view, _| view.dialog.is_none())
    );

    // At the deadline it says "Going back…" rather than "0 seconds".
    window.cx.executor().advance_clock(Duration::from_secs(15));
    window.cx.run_until_parked();
    dialog.update(window.cx, |dialog, cx| {
        assert!(
            dialog.text(cx).contains("Going back…"),
            "{}",
            dialog.text(cx)
        );
    });
}

#[gpui::test]
fn closing_window_while_switching_cancels_any_starting_trial(cx: &mut TestAppContext) {
    let mut window = open(cx);
    window.change(|now| now.switching = Some(Target::Stretch));
    let sent = window.sent.clone();
    let Window {
        view, model, cx, ..
    } = window;
    drop((view, model));
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(*sent.lock().unwrap(), [Command::KeepSize(false)]);
}

#[gpui::test]
fn licenses_dialog_opens_and_escape_dismisses_it(cx: &mut TestAppContext) {
    let window = open(cx);
    window.view.update_in(window.cx, |view, win, cx| {
        view.open_licenses_dialog(win, cx);
    });
    window.cx.run_until_parked();
    assert!(
        window
            .view
            .read_with(window.cx, |view, _| view.dialog.is_some())
    );
    window.cx.simulate_keystrokes("escape");
    window.cx.run_until_parked();
    assert!(
        window
            .view
            .read_with(window.cx, |view, _| view.dialog.is_none())
    );
}

#[gpui::test]
fn disabling_hotkey_while_recording_stops_recording(cx: &mut TestAppContext) {
    let mut window = open(cx);
    window.record();
    window.change(|now| now.config.hotkey_enabled = false);
    assert_eq!(window.sent(), ENDED);
    assert!(
        window
            .view
            .read_with(window.cx, |view, _| !view.recorder.is_listening())
    );
}

#[gpui::test]
fn a_size_on_trial_gets_the_keys_a_recording_would_take(cx: &mut TestAppContext) {
    let mut window = open(cx);
    window.record();
    let size = Size::new(1800, 1440);
    let ends = window.cx.executor().now() + Duration::from_secs(15);
    window.change(|now| now.trial = Some(Trial { size, ends }));
    assert_eq!(window.sent(), ENDED);
    window.cx.simulate_keystrokes("escape");
    assert_eq!(window.sent(), [Command::KeepSize(false)]);
}

#[gpui::test]
fn closing_window_right_after_add_size_sends_keep_false(cx: &mut TestAppContext) {
    let window = open(cx);
    let new = Size::new(1800, 1440);
    window
        .view
        .update(window.cx, |view, cx| view.add_size(new, cx));
    assert_eq!(window.sent(), [Command::AddSize(new)]);
    let sent = window.sent.clone();
    let Window {
        view, model, cx, ..
    } = window;
    drop((view, model));
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert_eq!(*sent.lock().unwrap(), [Command::KeepSize(false)]);
}

#[gpui::test]
fn arrow_keys_skip_remove_action_while_tab_still_reaches_it(cx: &mut TestAppContext) {
    let mut window = open(cx);
    let new = Size::new(1800, 1440);
    window.change(|now| {
        let offered = now.modes.iter().copied().chain([Mode {
            width: new.width,
            height: new.height,
            refresh: 180,
        }]);
        now.modes = offered.collect();
        now.config.added = vec![Profile::new(new.width, new.height)];
    });
    let remove_box = window.cx.debug_bounds("row-action").expect("no Remove");
    // Click the left half of the added preset row so it gets focus without clicking Remove.
    let row_point = point(remove_box.left() - px(80.), remove_box.center().y);
    window.cx.simulate_click(row_point, Modifiers::none());
    window.cx.run_until_parked();
    let _ = window.sent();

    // Pressing Down must move to the next preset row, NOT Remove; Enter picks a preset, never removes.
    window.cx.simulate_keystrokes("down enter");
    // GPUI clicks when the key goes up.
    window.release("enter");
    window.cx.run_until_parked();
    let sent = window.sent();
    assert!(
        matches!(sent[..], [Command::Preset(size)] if size != new),
        "Down did not reach the next size: {sent:?}"
    );

    // Move back up to the added row; Up must also skip Remove.
    window.cx.simulate_keystrokes("up");
    window.cx.run_until_parked();
    // Tab from the added row must still reach Remove.
    window.cx.simulate_keystrokes("tab enter");
    window.release("enter");
    window.cx.run_until_parked();
    assert_eq!(window.sent(), [Command::RemoveSize(new)]);
}

#[gpui::test]
fn removing_a_size_does_not_pick_it(cx: &mut TestAppContext) {
    let mut window = open(cx);
    let new = Size::new(1800, 1440);
    window.change(|now| {
        let offered = now.modes.iter().copied().chain([Mode {
            width: new.width,
            height: new.height,
            refresh: 180,
        }]);
        now.modes = offered.collect();
        now.config.added = vec![Profile::new(new.width, new.height)];
    });
    let place = window
        .cx
        .debug_bounds("row-action")
        .expect("no Remove")
        .center();
    window.cx.simulate_click(place, Modifiers::none());
    assert_eq!(window.sent(), [Command::RemoveSize(new)]);
}

#[gpui::test]
fn a_hint_waits_for_the_pointer_to_rest_and_stays_inside_the_window(cx: &mut TestAppContext) {
    let window = open(cx);
    let cx = window.cx;
    let size = cx.update(|window, _| window.viewport_size());
    let at = [
        // Presets in the sidebar, the close button and the Stretch switch.
        point(px(60.), px(60.)),
        point(size.width - px(20.), px(20.)),
        point(px(184.), size.height - px(47.)),
    ];
    for place in at {
        cx.simulate_mouse_move(place, None, Modifiers::default());
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        assert!(cx.debug_bounds("hint").is_none(), "too early at {place:?}");
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        let hint = cx.debug_bounds("hint").expect("no hint");
        assert!(!hint.contains(&place), "in the way at {place:?}");
        assert!(hint.left() >= px(8.) && hint.right() <= size.width - px(8.));
        assert!(hint.top() >= px(8.) && hint.bottom() <= size.height - px(8.));
        // Away from everything that has one.
        cx.simulate_mouse_move(point(px(300.), px(20.)), None, Modifiers::default());
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("hint").is_none(),
            "still there after {place:?}"
        );
    }
}

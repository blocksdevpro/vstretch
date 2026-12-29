//! Sizes the monitor doesn't offer: trying, keeping and removing them.

use super::*;
use crate::{analytics::Event, engine::logic::adding::TRIAL_TIME, wake::PowerEvents};

const NEW: Mode = mode(1800, 1440, 180);
const KEPT: Did = Did::EndTrial(true);
const UNDONE: Did = Did::EndTrial(false);

fn added(mode: Mode) -> Profile {
    Profile {
        refresh: Some(mode.refresh),
        ..Profile::new(mode.width, mode.height)
    }
}

impl Pc {
    fn add(&mut self) {
        self.say(Command::AddSize(NEW.size()));
    }

    /// With the new size on screen, and nothing answered yet.
    fn on_trial() -> Self {
        let mut pc = Self::new();
        pc.add();
        assert_eq!(pc.did_to_windows(), [Did::Try(NEW.size())]);
        assert_eq!(pc.latest.trial.map(|trial| trial.size), Some(NEW.size()));
        pc
    }

    fn is_back(&self) {
        assert_eq!(self.screen(), Some(NATIVE));
        assert_eq!(self.latest.trial, None);
        assert_eq!(self.picked(), WIDE.size());
        assert_eq!(self.latest.config.added, []);
        assert!(!self.latest.stretched);
    }
}

#[test]
fn a_kept_size_becomes_the_preset() {
    let mut pc = Pc::on_trial();
    assert!(pc.latest.stretched, "it fills the screen now");
    assert_eq!(pc.latest.status(), "Trying 1800\u{a0}×\u{a0}1440");
    pc.say(Command::KeepSize(true));
    let config = Config {
        stretch: Profile::new(1800, 1440),
        added: vec![added(NEW)],
        ..pc.latest.config.clone()
    };
    assert_eq!(pc.did_to_windows(), [KEPT, Did::Save(config.clone())]);
    assert_eq!(pc.latest.config, config);
    assert_eq!(pc.screen(), Some(NATIVE));
    assert_eq!(pc.latest.trial, None);
    assert!(pc.latest.can_remove(NEW.size()));
    assert!(!pc.latest.can_add(NEW.size()), "it is there now");
    // From here on it is like any other.
    pc.flip();
    assert_eq!(pc.did_to_windows(), [Did::Stretch(NEW)]);
    // The answer comes twice when someone clicks twice.
    pc.say(Command::KeepSize(false));
    assert_eq!(pc.screen(), Some(NEW));
}

#[test]
fn no_answer_is_a_no() {
    let mut pc = Pc::on_trial();
    pc.pass(TRIAL_TIME - Duration::from_millis(1));
    assert_eq!(pc.did_to_windows(), []);
    pc.pass(Duration::from_millis(1));
    assert_eq!(pc.did_to_windows(), [UNDONE]);
    pc.is_back();
    assert_eq!(pc.notice(), None);
    assert!(pc.latest.can_add(NEW.size()), "nothing was wrong with it");
}

#[test]
fn everything_else_that_happens_is_a_no() {
    let say_no: [fn(&mut Pc); 3] = [
        |pc| pc.say(Command::KeepSize(false)),
        // Someone who sees nothing may try the hotkey.
        Pc::flip,
        |pc| {
            pc.engine.power_changed(PowerEvents {
                suspended: true,
                woke: false,
            });
            pc.check();
        },
    ];
    for no in say_no {
        let mut pc = Pc::on_trial();
        no(&mut pc);
        assert_eq!(pc.did_to_windows(), [UNDONE]);
        assert_eq!(pc.screen(), Some(NATIVE));
        assert!(pc.latest.config.added.is_empty());
    }

    // Leaving, with a stretch that must not come back first.
    let leave: [fn(&mut Pc); 2] = [
        |pc| pc.say(Command::Quit),
        |pc| assert!(pc.engine.executable_replaced()),
    ];
    for leave in leave {
        let mut pc = Pc::new();
        pc.flip();
        pc.add();
        pc.did_to_windows();
        leave(&mut pc);
        assert_eq!(pc.did_to_windows(), [UNDONE]);
        assert_eq!(pc.screen(), Some(NATIVE));
        assert!(pc.engine.leaving().is_some());
    }
}

#[test]
fn a_game_ends_the_trial_and_gets_its_stretch() {
    let mut pc = Pc::on_trial();
    pc.play(CS2);
    assert_eq!(pc.did_to_windows(), [UNDONE, Did::Stretch(WIDE)]);
    // The screen stays as it is while a game is open.
    pc.add();
    assert_eq!(pc.did_to_windows(), []);
    assert!(!pc.latest.can_add(NEW.size()));
}

#[test]
fn nothing_else_changes_the_screen_during_a_trial() {
    let mut pc = Pc::on_trial();
    for command in [
        Command::Preset(SMALL.size()),
        Command::Custom(SMALL.size()),
        Command::AddSize(Size::new(1500, 1080)),
        Command::NativeSize(Some(FULL_HD.size())),
        Command::StretchRefresh(Some(60)),
    ] {
        pc.say(command);
    }
    // Windows reports the new size, and later the window is opened again.
    pc.engine.display_changed();
    pc.pass(Duration::from_secs(3));
    pc.engine.display_changed();
    pc.say(Command::Refresh);
    assert_eq!(pc.did_to_windows(), []);
    assert!(pc.latest.trial.is_some());
    // Other settings still work.
    pc.say(Command::NativeOnAltTab(true));
    assert!(pc.latest.config.restore_on_alt_tab);
    assert!(pc.latest.trial.is_some());

    pc.outside(OTHER);
    assert!(pc.did_to_windows().contains(&UNDONE));
    assert_eq!(pc.latest.trial, None);
    assert_eq!(pc.screen(), Some(NATIVE));
}

#[test]
fn a_stretch_comes_back_after_the_trial() {
    for keep in [false, true] {
        let mut pc = Pc::new();
        pc.flip();
        pc.did_to_windows();
        pc.add();
        assert_eq!(
            pc.did_to_windows(),
            [Did::GoNative(NATIVE), Did::Try(NEW.size())]
        );
        pc.say(Command::KeepSize(keep));
        let last = if keep { NEW } else { WIDE };
        assert_eq!(pc.screen(), Some(last));
        assert!(pc.latest.stretched);
        assert_eq!(pc.picked(), last.size());
    }
}

#[test]
fn a_desktop_that_is_not_native_comes_back_too() {
    let mut pc = Pc::with(|world, _| world.current = Some(OTHER));
    pc.add();
    pc.say(Command::KeepSize(true));
    assert_eq!(pc.screen(), Some(OTHER));
    assert_eq!(pc.picked(), NEW.size());

    // The process that should have gone back is gone itself.
    for desktop in [OTHER, NATIVE] {
        let mut pc = Pc::with(|world, _| world.current = Some(desktop));
        pc.add();
        pc.world().trial_is_stuck = true;
        pc.pass(TRIAL_TIME);
        assert_eq!(pc.screen(), Some(desktop));
        assert_eq!(pc.latest.trial, None);
    }
}

#[test]
fn a_size_the_driver_refuses_changes_nothing() {
    let mut pc = Pc::with(|world, _| world.refused = vec![NEW]);
    pc.add();
    assert_eq!(pc.did_to_windows(), [Did::Try(NEW.size())]);
    pc.is_back();
    assert_eq!(pc.notice(), Some(Notice::CantAdd(NEW.size())));
    assert_eq!(pc.latest.status(), "Can’t add 1800\u{a0}×\u{a0}1440");
    // Asking again wouldn't help, but another size may still work.
    assert!(!pc.latest.can_add(NEW.size()));
    assert!(pc.latest.can_add(Size::new(1500, 1080)));
    pc.add();
    assert_eq!(pc.did_to_windows(), []);

    // Shown, but not saved.
    let mut pc = Pc::on_trial();
    pc.world().adding_fails = true;
    pc.say(Command::KeepSize(true));
    assert_eq!(pc.did_to_windows(), [KEPT]);
    pc.is_back();
    assert_eq!(pc.notice(), Some(Notice::CantAdd(NEW.size())));
}

#[test]
fn a_size_nobody_could_remember_is_taken_out_again() {
    let mut pc = Pc::on_trial();
    pc.world().saving_fails = true;
    pc.say(Command::KeepSize(true));
    assert_eq!(pc.did_to_windows(), [KEPT, Did::Remove(NEW)]);
    pc.is_back();
    assert_eq!(pc.notice(), Some(Notice::CantSave));
}

#[test]
fn only_sizes_the_monitor_lacks_are_tried_and_only_on_nvidia() {
    let mut pc = Pc::new();
    pc.say(Command::AddSize(SMALL.size()));
    assert_eq!(pc.did_to_windows(), []);
    let mut pc = Pc::with(|world, _| world.vendor = GpuVendor::Amd);
    pc.add();
    assert_eq!(pc.did_to_windows(), []);
    assert!(!pc.latest.adds_sizes());
}

#[test]
fn an_added_size_can_be_removed() {
    let with_new = |world: &mut World, config: &mut Config| {
        world.added = vec![NEW];
        config.added = vec![added(NEW)];
        config.stretch = Profile::new(1800, 1440);
    };
    // On screen, so it goes native first.
    let mut pc = Pc::with(with_new);
    pc.flip();
    pc.did_to_windows();
    pc.say(Command::RemoveSize(NEW.size()));
    let did = pc.did_to_windows();
    assert_eq!(did[..2], [Did::GoNative(NATIVE), Did::Remove(NEW)]);
    assert_eq!(pc.latest.config.added, []);
    assert_ne!(pc.picked(), NEW.size());
    assert!(
        pc.latest
            .modes
            .iter()
            .any(|mode| mode.size() == pc.picked())
    );
    assert!(pc.latest.can_add(NEW.size()));

    // Another one is picked, and it stays that way.
    let mut pc = Pc::with(|world, config| {
        with_new(world, config);
        config.stretch = Profile::new(1920, 1440);
    });
    pc.say(Command::RemoveSize(NEW.size()));
    assert_eq!(pc.picked(), WIDE.size());

    // One that vstretch didn't add is none of its business.
    let mut pc = Pc::with(|world, _| world.added = vec![NEW]);
    pc.say(Command::RemoveSize(NEW.size()));
    assert_eq!(pc.did_to_windows(), []);

    let mut pc = Pc::with(with_new);
    pc.world().adding_fails = true;
    pc.say(Command::RemoveSize(NEW.size()));
    assert_eq!(pc.notice(), Some(Notice::CantRemove(NEW.size())));
    assert_eq!(pc.latest.config.added, [added(NEW)]);
}

#[test]
fn trying_a_size_is_not_reported_as_stretching() {
    let mut pc = Pc::on_trial();
    pc.say(Command::KeepSize(true));
    let events = pc.engine.take_events();
    assert!(
        matches!(
            events[..],
            [Event::OptionChanged {
                name: "stretch_size",
                ..
            }]
        ),
        "{events:?}"
    );
}

#[test]
fn the_rate_the_driver_saved_is_remembered() {
    let mut pc = Pc::on_trial();
    pc.world().saved_rate = 179;
    pc.say(Command::KeepSize(true));
    let saved = mode(1800, 1440, 179);
    assert_eq!(pc.latest.config.added, [added(saved)]);
    pc.did_to_windows();
    pc.say(Command::RemoveSize(NEW.size()));
    assert_eq!(pc.did_to_windows()[0], Did::Remove(saved));
}

#[test]
fn a_saved_size_is_remembered_even_if_the_way_back_failed() {
    let mut pc = Pc::on_trial();
    pc.world().trial_is_stuck = true;
    pc.say(Command::KeepSize(true));
    assert_eq!(pc.latest.config.added, [added(NEW)]);
    assert_eq!(pc.screen(), Some(NATIVE), "Windows went back instead");
    assert_eq!(pc.notice(), None);

    // Windows can't go back either.
    let mut pc = Pc::on_trial();
    pc.world().trial_is_stuck = true;
    pc.world().refused.push(NATIVE);
    pc.say(Command::KeepSize(true));
    assert_eq!(pc.latest.config.added, [added(NEW)]);
    assert_eq!(pc.notice(), Some(Notice::CantGoNative));
}

#[test]
fn a_saved_size_that_windows_does_not_list_is_taken_out_again() {
    let mut pc = Pc::on_trial();
    pc.world().is_unlisted = true;
    pc.say(Command::KeepSize(true));
    assert_eq!(pc.did_to_windows(), [KEPT, Did::Remove(NEW)]);
    pc.is_back();
    assert_eq!(pc.notice(), Some(Notice::CantAdd(NEW.size())));

    // The monitor is gone, so nothing can be known about it.
    let mut pc = Pc::on_trial();
    pc.world().panel = None;
    pc.say(Command::KeepSize(true));
    assert!(pc.did_to_windows().contains(&Did::Remove(NEW)));
    assert_eq!(pc.latest.config.added, []);
}

#[test]
fn a_stretch_from_before_the_trial_comes_back_after_sleep() {
    let events = |suspended, woke| PowerEvents { suspended, woke };
    for was_stretched in [true, false] {
        let mut pc = Pc::new();
        if was_stretched {
            pc.flip();
        }
        pc.add();
        // The monitor turning on is no answer.
        pc.engine.power_changed(events(false, true));
        assert!(pc.latest.trial.is_some());
        pc.did_to_windows();
        pc.engine.power_changed(events(true, false));
        pc.check();
        assert_eq!(pc.did_to_windows(), [UNDONE], "not while it gets dark");
        assert_eq!(pc.screen(), Some(NATIVE));
        pc.engine.power_changed(events(false, true));
        pc.pass(Duration::from_secs(20));
        let after = if was_stretched { WIDE } else { NATIVE };
        assert_eq!(pc.screen(), Some(after));
    }
}

#[test]
fn a_late_answer_does_not_hide_what_went_wrong() {
    let mut pc = Pc::on_trial();
    pc.world().trial_is_stuck = true;
    pc.world().refused.push(NATIVE);
    pc.pass(TRIAL_TIME);
    assert_eq!(pc.notice(), Some(Notice::CantGoNative));
    pc.say(Command::KeepSize(true));
    assert_eq!(pc.notice(), Some(Notice::CantGoNative));
    assert_eq!(pc.latest.config.added, []);

    // Nor does it count as something else than quitting.
    let mut pc = Pc::new();
    pc.flip();
    pc.world().refused.push(NATIVE);
    pc.say(Command::Quit);
    pc.say(Command::KeepSize(false));
    pc.say(Command::Quit);
    assert!(pc.engine.leaving().is_some());
}

#[test]
fn another_monitor_gets_a_new_chance() {
    let changes: [fn(&mut World); 3] = [
        |world| world.monitor = Some("second".into()),
        |world| world.panel = Some(FULL_HD),
        |world| world.vendor = GpuVendor::Intel,
    ];
    for change in changes {
        let mut pc = Pc::with(|world, _| world.refused = vec![NEW]);
        pc.add();
        assert_eq!(pc.latest.refused, [NEW.size()]);
        pc.pass(Duration::from_secs(10));
        pc.engine.display_changed();
        assert_eq!(pc.latest.refused, [NEW.size()], "still the same one");
        change(&mut pc.world());
        pc.engine.display_changed();
        pc.check();
        assert_eq!(pc.latest.refused, []);
    }
}

#[test]
fn removing_a_size_forgets_everything_about_it() {
    let mut pc = Pc::with(|world, config| {
        world.added = vec![NEW];
        config.added = vec![added(NEW)];
        config.stretch = Profile::new(1800, 1440);
        config.custom = Some(Profile::new(1800, 1440));
    });
    // Waking up would bring the stretch back.
    pc.flip();
    pc.engine.power_changed(PowerEvents {
        suspended: true,
        woke: true,
    });
    pc.say(Command::RemoveSize(NEW.size()));
    assert_eq!(pc.latest.config.custom, None);
    pc.did_to_windows();
    pc.pass(Duration::from_secs(20));
    assert_eq!(pc.did_to_windows(), []);
    assert_eq!(pc.screen(), Some(NATIVE));

    // Another custom size has nothing to do with it.
    let mut pc = Pc::with(|world, config| {
        world.added = vec![NEW];
        config.added = vec![added(NEW)];
        config.custom = Some(Profile::new(1440, 1080));
    });
    pc.say(Command::RemoveSize(NEW.size()));
    assert_eq!(pc.latest.config.custom, Some(Profile::new(1440, 1080)));
}

//! Flips, presets, refresh rates and what native means.

use super::*;
use crate::engine::logic::Leave;

fn rate(mode: Mode, refresh: u32) -> Mode {
    Mode { refresh, ..mode }
}

#[test]
fn a_flip_says_so_first_and_waits_for_the_switch_to_move() {
    let mut pc = Pc::new();
    let delay = Duration::from_millis(150);
    pc.say(Command::Flip {
        delay,
        by: Control::Window,
    });
    assert_eq!(pc.latest.switching, Some(Target::Stretch));
    assert!(!pc.latest.stretched, "only Windows can confirm that");
    assert_eq!(pc.did_to_windows(), []);

    pc.pass(delay - Duration::from_millis(1));
    assert_eq!(pc.did_to_windows(), []);
    pc.pass(Duration::from_millis(1));
    assert_eq!(pc.did_to_windows(), [Did::Stretch(WIDE)]);
    assert!(pc.latest.stretched);
    assert_eq!(pc.latest.switching, None);

    pc.say(Command::Flip {
        delay,
        by: Control::Window,
    });
    assert_eq!(pc.latest.switching, Some(Target::Native));
    assert!(pc.latest.stretched, "still on screen");
    pc.pass(delay);
    assert!(!pc.latest.stretched);
    assert_eq!(pc.screen(), Some(NATIVE));
}

#[test]
fn a_flip_changes_the_status_once() {
    let mut pc = Pc::new();
    let native = pc.latest.status();
    let wide = WIDE.size().to_string();
    let delay = Duration::from_millis(150);
    for (from, to) in [(&native, &wide), (&wide, &native)] {
        pc.did_to_windows();
        pc.say(Command::Flip {
            delay,
            by: Control::Window,
        });
        assert_eq!(&pc.latest.status(), from);
        pc.pass(delay);
        let mut said = pc.statuses();
        said.dedup();
        assert_eq!(said, [from.clone(), to.clone()]);
    }
}

#[test]
fn flips_and_presets_while_switching_are_dropped() {
    let mut pc = Pc::new();
    let delay = Duration::from_millis(150);
    let before = pc.world().now;
    pc.say(Command::Flip {
        delay,
        by: Control::Window,
    });
    pc.flip();
    pc.preset(SMALL);
    pc.say(Command::Custom(SMALL.size()));
    pc.pass(delay);
    assert_eq!(pc.did_to_windows(), [Did::Stretch(WIDE)]);
    assert_eq!(pc.picked(), WIDE.size());

    // These were sent while the screen was black, and read only afterwards.
    let during = before + delay + SWITCH_TIME / 2;
    pc.say_at(
        Command::Flip {
            delay: NOW,
            by: Control::Hotkey,
        },
        during,
    );
    pc.say_at(Command::Preset(SMALL.size()), during);
    pc.engine.hotkey_pressed(during);
    assert_eq!(pc.did_to_windows(), []);
    assert!(pc.latest.stretched);

    pc.flip();
    assert!(!pc.latest.stretched, "a new click counts again");
}

#[test]
fn a_preset_picked_while_native_is_only_saved() {
    let mut pc = Pc::new();
    pc.preset(SMALL);
    let did = pc.did_to_windows();
    assert!(matches!(&did[..], [Did::Save(config)] if config.stretch.size() == SMALL.size()));
    assert_eq!(pc.picked(), SMALL.size());
    pc.preset(SMALL);
    assert_eq!(pc.did_to_windows(), []);
}

#[test]
fn a_preset_picked_while_stretched_is_shown_first_and_then_saved() {
    let mut pc = Pc::new();
    pc.flip();
    pc.did_to_windows();
    pc.preset(SMALL);
    assert!(pc.announced(&Did::Stretch(SMALL), Target::Stretch));
    let did = pc.did_to_windows();
    assert!(matches!(&did[..], [Did::Stretch(SMALL), Did::Save(config)]
        if config.stretch.size() == SMALL.size()));
    assert!(pc.latest.stretched);
    assert_eq!(pc.picked(), SMALL.size());
}

#[test]
fn a_refused_preset_leaves_the_old_one_saved_and_on_screen() {
    // The second time, the refused change moves the screen anyway.
    for leaves in [None, Some(OTHER)] {
        let mut pc = Pc::new();
        pc.flip();
        pc.did_to_windows();
        pc.world().refused.push(SMALL);
        pc.world().leaves = leaves;
        pc.preset(SMALL);
        assert_eq!(pc.picked(), WIDE.size());
        assert_eq!(pc.screen(), Some(WIDE));
        assert!(pc.latest.stretched);
        assert_eq!(pc.notice(), Some(Notice::CantUse(SMALL.size())));
        assert!(
            !pc.did_to_windows()
                .iter()
                .any(|did| matches!(did, Did::Save(_)))
        );
    }
}

#[test]
fn a_preset_that_can_not_be_saved_does_not_stay_on_screen() {
    let mut pc = Pc::new();
    pc.flip();
    pc.world().saving_fails = true;
    pc.preset(SMALL);
    assert_eq!(pc.picked(), WIDE.size());
    assert_eq!(pc.screen(), Some(WIDE));
    assert_eq!(pc.notice(), Some(Notice::CantSave));
}

#[test]
fn a_custom_size_is_remembered_and_picked_unless_refused() {
    let mut pc = Pc::new();
    pc.say(Command::Custom(SMALL.size()));
    let custom = |pc: &Pc| pc.latest.config.custom.as_ref().map(Profile::size);
    assert_eq!(custom(&pc), Some(SMALL.size()));
    assert_eq!(pc.picked(), SMALL.size());

    pc.flip();
    pc.world().refused.push(FULL_HD);
    pc.say(Command::Custom(FULL_HD.size()));
    assert_eq!(custom(&pc), Some(SMALL.size()));
    assert_eq!(pc.picked(), SMALL.size());
    assert_eq!(pc.notice(), Some(Notice::CantUse(FULL_HD.size())));

    // Another preset keeps the custom size in the list.
    pc.preset(WIDE);
    assert_eq!(custom(&pc), Some(SMALL.size()));
}

#[test]
fn a_refused_flip_stays_native_and_says_why_for_five_seconds() {
    let mut pc = Pc::new();
    pc.world().refused.push(WIDE);
    pc.world().leaves = Some(OTHER);
    pc.flip();
    assert_eq!(pc.screen(), Some(NATIVE));
    assert!(!pc.latest.stretched);
    assert_eq!(pc.notice(), Some(Notice::CantUse(WIDE.size())));
    // Opening the window must not hide it.
    pc.say(Command::Refresh);
    assert!(pc.notice().is_some());
    pc.pass(Duration::from_millis(4900));
    assert!(pc.notice().is_some());
    pc.pass(Duration::from_millis(100));
    assert_eq!(pc.notice(), None);
}

#[test]
fn black_bars_get_a_notice_and_the_stretch_stays() {
    let mut pc = Pc::new();
    pc.world().bars = true;
    pc.flip();
    assert_eq!(pc.notice(), Some(Notice::CantFill));
    assert_eq!(pc.screen(), Some(WIDE));
    assert!(pc.latest.stretched);

    let mut pc = Pc::new();
    pc.world().bars = true;
    pc.play(CS2);
    assert!(pc.latest.stretched);
    assert_eq!(pc.notice(), Some(Notice::CantFill));
}

#[test]
fn only_changes_by_others_are_read_in_full() {
    let mut pc = Pc::new();
    let looks = pc.world().looks;
    pc.flip();
    // Windows reports the change vstretch just made.
    pc.outside(WIDE);
    assert_eq!(pc.world().looks, looks);
    // Someone else was faster than the message.
    pc.outside(OTHER);
    assert_eq!(pc.world().looks, looks + 1);
    pc.pass(Duration::from_secs(10));
    // The same size, but it can be another monitor by now.
    pc.outside(OTHER);
    assert_eq!(pc.world().looks, looks + 2);
}

#[test]
fn a_new_action_takes_the_notice_away() {
    let mut pc = Pc::new();
    pc.world().refused.push(WIDE);
    pc.flip();
    let delay = Duration::from_millis(150);
    pc.say(Command::Flip {
        delay,
        by: Control::Window,
    });
    assert_eq!(pc.notice(), None);
    pc.pass(delay);
    assert!(pc.notice().is_some());
    pc.say(Command::NativeOnAltTab(true));
    assert_eq!(pc.notice(), None);
}

#[test]
fn nothing_stretches_without_a_way_back() {
    let mut pc = Pc::with(|world, _| world.panel = None);
    pc.flip();
    assert_eq!(pc.notice(), Some(Notice::NativeUnknown));
    assert_eq!(pc.latest.switching, None);
    assert_eq!(pc.did_to_windows(), []);
}

#[test]
fn a_flip_that_loses_its_way_back_does_not_block_the_next_one() {
    let mut pc = Pc::new();
    pc.flip();
    let delay = Duration::from_millis(150);
    pc.say(Command::Flip {
        delay,
        by: Control::Window,
    });
    // For a moment Windows can't say what the monitor is.
    pc.world().panel = None;
    pc.say(Command::Refresh);
    pc.pass(delay);
    assert_eq!(pc.notice(), Some(Notice::CantGoNative));
    assert_eq!(pc.latest.switching, None);
    pc.world().panel = Some(NATIVE);
    pc.say(Command::Refresh);
    pc.flip();
    assert_eq!(pc.screen(), Some(NATIVE));
}

#[test]
fn a_change_from_outside_shows_at_once_and_is_never_undone() {
    let mut pc = Pc::new();
    pc.play(VALORANT);
    assert!(pc.latest.stretched);
    pc.did_to_windows();
    pc.outside(OTHER);
    assert!(!pc.latest.stretched);
    assert!(!pc.latest.waiting);
    pc.close_games();
    pc.outside(FULL_HD);
    pc.pass(Duration::from_secs(60));
    assert_eq!(pc.did_to_windows(), []);
    // From there the switch is off, so it stretches.
    pc.flip();
    assert!(pc.latest.stretched);
}

#[test]
fn another_native_applies_at_once_while_native() {
    let mut pc = Pc::new();
    pc.say(Command::NativeSize(Some(FULL_HD.size())));
    let did = pc.did_to_windows();
    assert!(matches!(&did[..], [Did::GoNative(FULL_HD), Did::Save(_)]));
    assert_eq!(pc.latest.native, Some(FULL_HD));
    assert!(pc.latest.waiting);

    pc.say(Command::NativeRefresh(Some(60)));
    assert_eq!(pc.screen(), Some(rate(FULL_HD, 60)));
    // The rate comes along to a size that has it.
    pc.say(Command::NativeSize(Some(NATIVE.size())));
    assert_eq!(pc.screen(), Some(rate(NATIVE, 60)));
    pc.say(Command::NativeSize(None));
    assert_eq!(pc.screen(), Some(NATIVE));
    assert_eq!(pc.latest.config.native, None);
}

#[test]
fn a_refused_native_keeps_the_old_one() {
    let mut pc = Pc::new();
    pc.world().refused.push(FULL_HD);
    pc.world().leaves = Some(OTHER);
    pc.say(Command::NativeSize(Some(FULL_HD.size())));
    assert_eq!(pc.latest.config.native, None);
    assert_eq!(pc.screen(), Some(NATIVE));
    assert_eq!(pc.notice(), Some(Notice::CantGoNative));
    // Not in the monitor's list, so nothing even tries.
    pc.did_to_windows();
    pc.say(Command::NativeSize(Some(Size::new(1234, 567))));
    assert_eq!(pc.notice(), Some(Notice::CantGoNative));
    assert_eq!(pc.did_to_windows(), []);
}

#[test]
fn another_native_is_where_a_stretch_goes_back_to() {
    let mut pc = Pc::new();
    pc.flip();
    pc.did_to_windows();
    pc.say(Command::NativeSize(Some(FULL_HD.size())));
    let did = pc.did_to_windows();
    assert!(matches!(&did[..], [Did::Save(_), Did::Target(FULL_HD)]));
    assert!(pc.latest.stretched);
    pc.flip();
    assert_eq!(pc.screen(), Some(FULL_HD));
}

#[test]
fn a_running_game_goes_back_to_the_new_native() {
    let mut pc = Pc::new();
    pc.play(CS2);
    pc.say(Command::NativeSize(Some(FULL_HD.size())));
    pc.say(Command::NativeRefresh(Some(144)));
    // The screen doesn't go black for a mode nobody sees yet.
    assert_eq!(pc.screen(), Some(WIDE));
    pc.close_games();
    assert_eq!(pc.screen(), Some(rate(FULL_HD, 144)));
}

#[test]
fn a_stretch_rate_is_kept_only_if_the_size_has_it_and_windows_takes_it() {
    let mut pc = Pc::new();
    pc.say(Command::StretchRefresh(Some(144)));
    assert_eq!(pc.latest.config.stretch.refresh, Some(144));
    pc.flip();
    assert_eq!(pc.screen(), Some(rate(WIDE, 144)));

    pc.say(Command::StretchRefresh(Some(75)));
    assert_eq!(pc.latest.config.stretch.refresh, Some(144));
    assert_eq!(pc.notice(), Some(Notice::CantUse(WIDE.size())));

    pc.say(Command::StretchRefresh(Some(60)));
    assert_eq!(pc.screen(), Some(rate(WIDE, 60)));

    pc.world().refused.push(rate(WIDE, 180));
    pc.say(Command::StretchRefresh(None));
    assert_eq!(pc.latest.config.stretch.refresh, Some(60));
    assert_eq!(pc.screen(), Some(rate(WIDE, 60)));
    assert_eq!(pc.notice(), Some(Notice::CantUse(WIDE.size())));

    // The rate was picked for the old size.
    pc.preset(SMALL);
    assert_eq!(pc.latest.config.stretch.refresh, None);
    assert_eq!(pc.screen(), Some(SMALL));
}

#[test]
fn quit_goes_native_however_it_was_stretched() {
    let mut by_hand = Pc::new();
    by_hand.flip();
    let mut for_a_game = Pc::new();
    for_a_game.play(VALORANT);
    for mut pc in [by_hand, for_a_game] {
        assert!(pc.latest.stretched);
        pc.say(Command::Quit);
        assert_eq!(pc.screen(), Some(NATIVE));
        assert_eq!(pc.engine.leaving(), Some(Leave::Quit));
        pc.did_to_windows();
        pc.flip();
        assert_eq!(pc.did_to_windows(), [], "nothing after leaving");
    }
    let mut native = Pc::new();
    native.say(Command::Quit);
    assert_eq!(native.did_to_windows(), []);
    assert_eq!(native.engine.leaving(), Some(Leave::Quit));
}

#[test]
fn quit_during_the_delay_forgets_the_flip() {
    let mut pc = Pc::new();
    pc.say(Command::Flip {
        delay: Duration::from_millis(150),
        by: Control::Window,
    });
    pc.say(Command::Quit);
    assert_eq!(pc.did_to_windows(), []);
    assert_eq!(pc.engine.leaving(), Some(Leave::Quit));
}

#[test]
fn quit_stays_once_when_the_screen_will_not_go_native() {
    let mut pc = Pc::new();
    pc.flip();
    pc.world().refused.push(NATIVE);
    pc.say(Command::Quit);
    assert_eq!(pc.engine.leaving(), None);
    assert_eq!(pc.notice(), Some(Notice::CantGoNative));
    pc.say(Command::Quit);
    assert_eq!(pc.engine.leaving(), Some(Leave::Quit));
}

#[test]
fn a_native_set_during_the_delay_does_not_overtake_the_flip() {
    let mut pc = Pc::new();
    pc.say(Command::Flip {
        delay: Duration::from_millis(150),
        by: Control::Window,
    });
    pc.say(Command::NativeSize(Some(FULL_HD.size())));
    let did = pc.did_to_windows();
    assert!(matches!(
        &did[..],
        [Did::Stretch(WIDE), Did::Save(_), Did::Target(FULL_HD)]
    ));
}

#[test]
fn another_monitor_with_the_same_size_is_noticed_right_after_a_switch() {
    let mut pc = Pc::new();
    pc.flip();
    let looks = pc.world().looks;
    // Someone plugs in a monitor that shows the same mode and has another panel.
    pc.world().monitor = Some("second".into());
    pc.world().panel = Some(FULL_HD);
    pc.outside(WIDE);
    assert_eq!(pc.world().looks, looks + 1);
    assert_eq!(pc.latest.panel, Some(FULL_HD));
    // From here on it is the known one.
    pc.outside(WIDE);
    assert_eq!(pc.world().looks, looks + 1);
    pc.flip();
    assert_eq!(pc.screen(), Some(FULL_HD));

    // Windows doesn't say which monitor it is, so it has to be read every time.
    let mut pc = Pc::with(|world, _| world.monitor = None);
    pc.flip();
    let looks = pc.world().looks;
    pc.outside(WIDE);
    assert_eq!(pc.world().looks, looks + 1);
}

#[test]
fn a_crash_goes_back_to_a_new_native_even_when_it_looks_native_now() {
    let mut pc = Pc::new();
    pc.flip();
    pc.engine.power_changed(crate::wake::PowerEvents {
        suspended: true,
        woke: true,
    });
    // Windows shows the new native for a moment, and the stretch comes back.
    pc.outside(FULL_HD);
    pc.did_to_windows();
    pc.say(Command::NativeSize(Some(FULL_HD.size())));
    assert!(pc.did_to_windows().contains(&Did::Target(FULL_HD)));
}

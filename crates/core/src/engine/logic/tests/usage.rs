//! What the rules notice for the anonymous usage data.

use super::*;
use crate::{
    analytics::{Cause, Event},
    wake::PowerEvents,
};

fn stretched(by: Cause, mode: Mode, game: Option<&'static Game>) -> Event {
    Event::Stretched {
        by,
        size: mode.size(),
        refresh: mode.refresh,
        game,
        took: SWITCH_TIME,
    }
}

const fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(60 * minutes)
}

#[test]
fn a_game_is_followed_from_start_to_end() {
    let mut pc = Pc::new();
    assert_eq!(pc.engine.take_events(), []);
    pc.play(VALORANT);
    assert_eq!(
        pc.engine.take_events(),
        [
            Event::GameOpened(VALORANT),
            stretched(Cause::Game, WIDE, Some(VALORANT)),
        ]
    );
    pc.pass(minutes(30));
    // Alt+Tab changes nothing, so it says nothing.
    pc.games(&[VALORANT], None);
    pc.play(VALORANT);
    assert_eq!(pc.engine.take_events(), []);
    pc.close_games();
    assert_eq!(
        pc.engine.take_events(),
        [
            Event::GameClosed {
                game: VALORANT,
                // The stretch itself was a part of it.
                after: minutes(30) + SWITCH_TIME,
                stretched: true,
            },
            Event::WentNative {
                by: Cause::GameClosed,
                after: Some(minutes(30) + SWITCH_TIME),
            },
        ]
    );
}

#[test]
fn every_way_to_flip_has_its_own_name() {
    let mut pc = Pc::new();
    for by in [Control::Window, Control::Tray] {
        let delay = Duration::from_millis(120);
        for is_stretch in [true, false] {
            pc.say(Command::Flip { delay, by });
            assert_eq!(pc.engine.take_events(), [], "not yet");
            pc.pass(minutes(1));
            let events = pc.engine.take_events();
            match &events[..] {
                [event] if is_stretch => assert_eq!(*event, stretched(Cause::By(by), WIDE, None)),
                [Event::WentNative { by: cause, .. }] => assert_eq!(*cause, Cause::By(by)),
                _ => panic!("{events:?}"),
            }
        }
    }
    let now = pc.world().now;
    pc.engine.hotkey_pressed(now);
    let hotkey = stretched(Cause::By(Control::Hotkey), WIDE, None);
    assert_eq!(pc.engine.take_events(), [hotkey]);
    // Somebody else goes native.
    pc.pass(minutes(1));
    pc.outside(NATIVE);
    let [
        Event::WentNative {
            by: Cause::Other, ..
        },
    ] = pc.engine.take_events()[..]
    else {
        panic!("not noticed");
    };
}

#[test]
fn a_refused_size_is_a_problem_and_no_stretch() {
    let mut pc = Pc::with(|world, _| world.refused.push(WIDE));
    pc.flip();
    let refused = Event::Problem(Notice::CantUse(WIDE.size()));
    assert_eq!(pc.engine.take_events(), [refused]);
}

#[test]
fn quitting_ends_the_stretch() {
    let mut pc = Pc::new();
    pc.flip();
    pc.engine.take_events();
    pc.say(Command::Quit);
    let [
        Event::WentNative {
            by: Cause::Quit, ..
        },
    ] = pc.engine.take_events()[..]
    else {
        panic!("not noticed");
    };
}

#[test]
fn time_asleep_is_not_time_played() {
    let asleep = PowerEvents {
        suspended: true,
        woke: false,
    };
    let awake = PowerEvents {
        suspended: false,
        woke: true,
    };
    let mut pc = Pc::new();
    pc.play(CS2);
    pc.pass(minutes(10));
    pc.engine.power_changed(asleep);
    pc.world().now += minutes(8 * 60);
    // Windows went native meanwhile, and vstretch puts the stretch back.
    pc.world().current = Some(NATIVE);
    pc.engine.power_changed(awake);
    pc.pass(minutes(1));
    assert_eq!(pc.screen(), Some(WIDE));
    pc.engine.take_events();
    pc.close_games();
    let events = pc.engine.take_events();
    let [
        Event::GameClosed { after, .. },
        Event::WentNative {
            after: Some(stretch),
            ..
        },
    ] = events[..]
    else {
        panic!("{events:?}");
    };
    for time in [after, stretch] {
        assert!(time >= minutes(11) && time < minutes(13), "{time:?}");
    }
}

#[test]
fn a_reset_during_sleep_is_not_a_change() {
    let mut pc = Pc::new();
    pc.play(CS2);
    pc.engine.take_events();
    pc.engine.power_changed(PowerEvents {
        suspended: true,
        woke: false,
    });
    pc.outside(NATIVE);
    pc.engine.power_changed(PowerEvents {
        suspended: false,
        woke: true,
    });
    pc.pass(minutes(1));
    assert_eq!(pc.screen(), Some(WIDE));
    assert_eq!(pc.engine.take_events(), []);
}

#[test]
fn changed_options_and_the_window_are_noticed() {
    let mut pc = Pc::new();
    pc.say(Command::Refresh);
    pc.preset(SMALL);
    // The same again, and one that can't be saved.
    pc.preset(SMALL);
    pc.world().saving_fails = true;
    pc.say(Command::UseHotkey(false));
    assert_eq!(
        pc.engine.take_events(),
        [
            Event::WindowOpened,
            Event::OptionChanged {
                name: "stretch_size",
                value: "1440x1080".into(),
            },
            Event::Problem(Notice::CantSave),
        ]
    );
}

#[test]
fn nothing_is_noticed_while_sharing_is_off() {
    let mut pc = Pc::new();
    assert_eq!(pc.latest.shares_usage, Some(true));
    pc.flip();
    pc.say(Command::ShareUsage(false));
    assert_eq!(pc.latest.shares_usage, Some(false));
    assert!(!pc.engine.shares_usage());
    assert_eq!(pc.engine.take_events(), [], "also not what came before");
    pc.flip();
    pc.play(VALORANT);
    pc.engine.note_day();
    pc.close_games();
    assert_eq!(pc.engine.take_events(), []);
    pc.say(Command::ShareUsage(true));
    pc.flip();
    assert_eq!(pc.engine.take_events().len(), 1);
    // A switch that can't be saved goes back.
    pc.world().saving_fails = true;
    pc.say(Command::ShareUsage(false));
    assert_eq!(pc.latest.shares_usage, Some(true));
}

#[test]
fn a_screen_that_can_not_be_read_has_not_gone_native() {
    let mut pc = Pc::new();
    pc.flip();
    pc.engine.take_events();
    pc.pass(minutes(1));
    for current in [None, Some(WIDE)] {
        pc.world().current = current;
        pc.engine.display_changed();
        assert_eq!(pc.engine.take_events(), []);
    }
    // Quitting is the last chance to say that it ended.
    pc.world().current = None;
    pc.say(Command::Quit);
    let events = pc.engine.take_events();
    let [
        Event::WentNative {
            by: Cause::Quit, ..
        },
    ] = events[..]
    else {
        panic!("{events:?}");
    };
}

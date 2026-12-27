//! Stretching for games, and coming back from sleep.

use super::*;
use crate::{
    analytics::Event,
    wake::{self, PowerEvents},
};

const ASLEEP: PowerEvents = PowerEvents {
    suspended: true,
    woke: false,
};
const AWAKE: PowerEvents = PowerEvents {
    suspended: false,
    woke: true,
};

#[test]
fn a_game_stretches_and_its_end_goes_back() {
    let mut pc = Pc::new();
    assert!(pc.latest.waiting);
    pc.play(VALORANT);
    assert!(pc.announced(&Did::Stretch(WIDE), Target::Stretch));
    assert!(pc.latest.stretched && !pc.latest.waiting);
    assert_eq!(pc.latest.stretched_for, Some(VALORANT));
    assert_eq!(pc.latest.running, [VALORANT]);
    // Alt+Tab keeps it by default.
    pc.games(&[VALORANT], None);
    assert!(pc.latest.stretched);
    pc.close_games();
    assert!(pc.announced(&Did::GiveBack(NATIVE), Target::Native));
    assert!(!pc.latest.stretched && pc.latest.waiting);
    assert_eq!(pc.latest.stretched_for, None);
    assert_eq!(pc.latest.running, Vec::<&Game>::new());
}

#[test]
fn a_new_preset_during_a_game_still_goes_native_when_it_closes() {
    let mut pc = Pc::new();
    pc.play(VALORANT);
    pc.preset(SMALL);
    pc.say(Command::StretchRefresh(Some(144)));
    assert_eq!(pc.latest.stretched_for, Some(VALORANT));
    // A refused one doesn't change that either.
    pc.world().refused.push(FULL_HD);
    pc.preset(FULL_HD);
    pc.close_games();
    assert_eq!(pc.screen(), Some(NATIVE));
    pc.play(VALORANT);
    assert_eq!(pc.screen().map(Mode::size), Some(SMALL.size()));
}

#[test]
fn going_native_by_hand_lasts_until_the_game_closes() {
    let mut pc = Pc::new();
    pc.play(CS2);
    pc.flip();
    assert!(!pc.latest.stretched);
    assert!(!pc.latest.waiting, "this game doesn't stretch any more");
    pc.games(&[CS2], None);
    pc.play(CS2);
    assert!(!pc.latest.stretched);
    pc.close_games();
    assert!(pc.latest.waiting);
    pc.play(CS2);
    assert!(pc.latest.stretched);
}

#[test]
fn a_stretch_by_hand_belongs_to_the_game_in_use() {
    let mut pc = Pc::with(|_, config| config.auto_stretch = false);
    // Open, but never in front: nobody is playing it.
    pc.games(&[CS2], None);
    pc.flip();
    assert_eq!(pc.latest.running, [CS2]);
    assert_eq!(pc.latest.stretched_for, None);
    pc.play(CS2);
    assert_eq!(pc.latest.stretched_for, Some(CS2));
    // Stretching from the window, with the game behind it.
    pc.flip();
    pc.games(&[CS2], None);
    assert_eq!(pc.latest.stretched_for, None);
    pc.flip();
    assert_eq!(pc.latest.stretched_for, Some(CS2));
    // The stretch is the person's own, so it outlives the game.
    pc.close_games();
    assert!(pc.latest.stretched);
    assert_eq!(pc.latest.stretched_for, None);
}

#[test]
fn the_game_in_front_last_is_the_one_named() {
    let mut pc = Pc::new();
    pc.play(CS2);
    pc.games(&[VALORANT, CS2], Some(VALORANT));
    assert_eq!(pc.latest.stretched_for, Some(VALORANT));
    pc.games(&[VALORANT, CS2], None);
    assert_eq!(pc.latest.stretched_for, Some(VALORANT));
    // The other one is still open, so the stretch stays.
    pc.games(&[CS2], None);
    assert!(pc.latest.stretched);
    assert_eq!(pc.latest.stretched_for, None);
    pc.play(CS2);
    assert_eq!(pc.latest.stretched_for, Some(CS2));
}

#[test]
fn alt_tab_goes_native_only_when_asked_to() {
    let mut pc = Pc::new();
    pc.play(CS2);
    pc.games(&[CS2], None);
    pc.say(Command::NativeOnAltTab(true));
    assert_eq!(pc.screen(), Some(NATIVE));
    assert!(!pc.latest.waiting, "a game is already open");
    pc.play(CS2);
    assert!(pc.latest.stretched);
    pc.games(&[CS2], None);
    assert!(!pc.latest.stretched);
}

#[test]
fn turning_games_off_gives_the_screen_back_and_on_stretches_again() {
    let mut pc = Pc::new();
    pc.play(CS2);
    pc.say(Command::StretchForGames(false));
    assert_eq!(pc.screen(), Some(NATIVE));
    assert!(!pc.latest.waiting);
    pc.say(Command::StretchForGames(true));
    assert!(pc.latest.stretched);
}

#[test]
fn a_refused_stretch_for_a_game_is_tried_once() {
    let mut pc = Pc::new();
    pc.world().refused.push(WIDE);
    pc.play(CS2);
    assert_eq!(pc.notice(), Some(Notice::CantUse(WIDE.size())));
    pc.did_to_windows();
    pc.games(&[CS2], None);
    pc.play(CS2);
    assert_eq!(pc.did_to_windows(), []);
}

#[test]
fn games_and_changes_wait_for_an_announced_flip() {
    let mut pc = Pc::new();
    let delay = Duration::from_millis(150);
    pc.say(Command::Flip {
        delay,
        by: Control::Window,
    });
    pc.play(CS2);
    assert_eq!(pc.did_to_windows(), []);
    pc.pass(delay);
    assert_eq!(pc.did_to_windows(), [Did::Stretch(WIDE)]);
    pc.close_games();
    assert!(pc.latest.stretched, "stretched by hand");
}

#[test]
fn a_stretch_lost_while_asleep_comes_back_and_still_ends_with_the_game() {
    let mut pc = Pc::new();
    pc.play(VALORANT);
    pc.did_to_windows();
    pc.engine.power_changed(ASLEEP);
    // Monitors going away can change the display before the PC is awake again.
    pc.outside(NATIVE);
    pc.engine.power_changed(AWAKE);
    pc.outside(NATIVE);
    // Windows reports one wake twice, which must not count as another look.
    pc.engine.power_changed(AWAKE);
    assert_eq!(pc.did_to_windows(), []);
    pc.pass(wake::TICK - Duration::from_millis(1));
    assert_eq!(pc.did_to_windows(), []);
    pc.pass(Duration::from_millis(1));
    assert_eq!(pc.did_to_windows(), [Did::Stretch(WIDE)]);
    assert!(pc.latest.stretched);
    // Watched a little longer, then nothing is left to wake up for.
    pc.outside(NATIVE);
    pc.pass(wake::TICK);
    assert!(pc.latest.stretched);
    pc.pass(Duration::from_secs(20));
    assert_eq!(pc.engine.next_due(), None);
    pc.close_games();
    assert_eq!(pc.screen(), Some(NATIVE));
}

#[test]
fn a_game_that_ended_while_asleep_does_not_stretch_again() {
    let mut pc = Pc::new();
    pc.play(VALORANT);
    pc.engine.power_changed(ASLEEP);
    pc.close_games();
    pc.outside(NATIVE);
    pc.did_to_windows();
    pc.engine.power_changed(AWAKE);
    pc.pass(Duration::from_secs(20));
    assert_eq!(pc.did_to_windows(), []);
    assert!(pc.latest.waiting);
}

#[test]
fn a_flip_after_waking_wins_over_the_stretch_from_before() {
    let mut pc = Pc::new();
    pc.flip();
    pc.engine.power_changed(ASLEEP);
    pc.engine.power_changed(AWAKE);
    pc.flip();
    assert!(!pc.latest.stretched);
    pc.pass(Duration::from_secs(20));
    assert_eq!(pc.screen(), Some(NATIVE));
}

#[test]
fn a_stretch_that_does_not_come_back_after_waking_says_so_once() {
    let mut pc = Pc::new();
    pc.flip();
    pc.engine.power_changed(ASLEEP);
    pc.world().refused.push(WIDE);
    pc.outside(NATIVE);
    pc.engine.take_events();
    pc.did_to_windows();
    pc.engine.power_changed(AWAKE);
    pc.pass(5 * wake::TICK);
    assert!(pc.did_to_windows().len() > 1, "it keeps trying");
    assert_eq!(pc.notice(), None);
    assert_eq!(pc.engine.take_events(), []);
    while pc.notice().is_none() {
        pc.pass(wake::TICK);
    }
    assert_eq!(pc.notice(), Some(Notice::CantUse(WIDE.size())));
    pc.pass(Duration::from_secs(60));
    let problems = pc.engine.take_events();
    let problems = problems
        .iter()
        .filter(|event| matches!(event, Event::Problem(_)));
    assert_eq!(problems.count(), 1);
}

#[test]
fn a_late_stretch_after_waking_is_no_problem() {
    let mut pc = Pc::new();
    pc.flip();
    pc.engine.power_changed(ASLEEP);
    pc.world().refused.push(WIDE);
    // The monitor isn't there yet either.
    pc.world().panel = None;
    pc.outside(NATIVE);
    pc.did_to_windows();
    pc.engine.power_changed(AWAKE);
    pc.pass(3 * wake::TICK);
    assert_eq!(pc.did_to_windows(), [], "no stretch without a way back");
    pc.world().panel = Some(NATIVE);
    pc.pass(3 * wake::TICK);
    pc.world().refused.clear();
    pc.pass(Duration::from_secs(20));
    assert_eq!(pc.screen(), Some(WIDE));
    assert_eq!(pc.notice(), None);
}

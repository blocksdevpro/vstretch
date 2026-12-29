//! The hotkey, and another app holding it.

use super::*;
use crate::{config::hotkey, engine::HotkeyProblem};

fn keys(text: &str) -> Keys {
    hotkey::parse(text).unwrap()
}

fn say_hotkey(pc: &mut Pc, text: &str) {
    pc.say(Command::Hotkey(text.into()));
}

#[test]
fn new_keys_replace_the_old_ones_and_are_saved_neatly() {
    let mut pc = Pc::new();
    assert_eq!(pc.world().held, Some(keys("Ctrl+Alt+S")));
    say_hotkey(&mut pc, "alt+ctrl+f9");
    assert_eq!(pc.world().held, Some(keys("Ctrl+Alt+F9")));
    assert_eq!(pc.latest.config.hotkey, "Ctrl+Alt+F9");
    assert!(matches!(&pc.did_to_windows()[..], [Did::Save(_)]));
}

#[test]
fn taken_keys_bring_the_old_ones_back() {
    let mut pc = Pc::new();
    pc.world().taken.push(keys("Ctrl+Alt+F9"));
    pc.say(Command::RecordHotkey(true));
    say_hotkey(&mut pc, "Ctrl+Alt+F9");
    // The window stops listening right after. That must not hide the problem.
    pc.say(Command::RecordHotkey(false));
    assert_eq!(pc.world().held, Some(keys("Ctrl+Alt+S")));
    assert_eq!(pc.latest.config.hotkey, "Ctrl+Alt+S");
    assert_eq!(pc.latest.hotkey_problem, Some(HotkeyProblem::Taken));
    assert_eq!(pc.did_to_windows(), []);

    pc.say(Command::RecordHotkey(true));
    assert_eq!(pc.latest.hotkey_problem, None);
    say_hotkey(&mut pc, "Ctrl+Alt+F10");
    assert_eq!(pc.latest.hotkey_problem, None);
    assert_eq!(pc.latest.config.hotkey, "Ctrl+Alt+F10");
}

#[test]
fn text_that_is_no_hotkey_changes_nothing() {
    let mut pc = Pc::new();
    say_hotkey(&mut pc, "Ctrl+Alt");
    assert_eq!(pc.latest.hotkey_problem, Some(HotkeyProblem::Invalid));
    assert_eq!(pc.world().held, Some(keys("Ctrl+Alt+S")));
    assert_eq!(pc.latest.config.hotkey, "Ctrl+Alt+S");
}

#[test]
fn keys_that_can_not_be_saved_are_not_kept() {
    let mut pc = Pc::new();
    pc.world().saving_fails = true;
    say_hotkey(&mut pc, "Ctrl+Alt+F9");
    assert_eq!(pc.world().held, Some(keys("Ctrl+Alt+S")));
    assert_eq!(pc.latest.config.hotkey, "Ctrl+Alt+S");
    assert_eq!(pc.notice(), Some(Notice::CantSave));
    assert_eq!(pc.latest.hotkey_problem, None);
}

#[test]
fn listening_for_keys_frees_the_hotkey() {
    let mut pc = Pc::new();
    pc.say(Command::RecordHotkey(true));
    assert_eq!(pc.world().held, None);
    // One press was already on its way.
    let now = pc.world().now;
    pc.engine.hotkey_pressed(now);
    assert_eq!(pc.did_to_windows(), []);
    pc.say(Command::RecordHotkey(false));
    assert_eq!(pc.world().held, Some(keys("Ctrl+Alt+S")));
    pc.engine.hotkey_pressed(now);
    assert_eq!(pc.did_to_windows(), [Did::Stretch(WIDE)]);
}

#[test]
fn a_saved_hotkey_that_is_taken_at_the_start_says_so() {
    let mut pc = Pc::with(|world, _| world.taken.push(keys("Ctrl+Alt+S")));
    assert_eq!(pc.latest.hotkey_problem, Some(HotkeyProblem::Taken));
    // Opening the window tries again, in case the other app has gone.
    pc.world().taken.clear();
    pc.say(Command::Refresh);
    assert_eq!(pc.latest.hotkey_problem, None);
    assert_eq!(pc.world().held, Some(keys("Ctrl+Alt+S")));
}

#[test]
fn nonsense_in_the_file_says_so_and_can_be_replaced() {
    let mut pc = Pc::with(|_, config| config.hotkey = "Ctrl+Foo".into());
    assert_eq!(pc.latest.hotkey_problem, Some(HotkeyProblem::Invalid));
    say_hotkey(&mut pc, "Ctrl+Alt+S");
    assert_eq!(pc.latest.hotkey_problem, None);
}

#[test]
fn turned_off_it_is_free_for_others() {
    let mut pc = Pc::with(|world, _| world.taken.push(keys("Ctrl+Alt+S")));
    pc.say(Command::UseHotkey(false));
    assert_eq!(pc.world().held, None);
    assert_eq!(pc.latest.hotkey_problem, None);
    assert!(!pc.latest.config.hotkey_enabled);
    pc.say(Command::UseHotkey(true));
    assert_eq!(pc.latest.hotkey_problem, Some(HotkeyProblem::Taken));
}

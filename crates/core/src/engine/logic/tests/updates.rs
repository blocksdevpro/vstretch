//! Looking for updates and restarting into one.

use anyhow::anyhow;

use super::*;
use crate::{
    engine::{Update, logic::Leave},
    update::tests::available_release,
};

const INSTALL: Command = Command::InstallUpdate { show_window: true };

fn checks(pc: &Pc) -> usize {
    pc.did().iter().filter(|did| **did == Did::Check).count()
}

/// Runs the check that is due and finds version 9.0.0.
fn with_update() -> Pc {
    let mut pc = Pc::new();
    pc.pass(NOW);
    pc.engine.update_checked(Ok(Some(available_release())));
    pc.check();
    assert_eq!(pc.latest.update, Update::Ready("9.0.0".into()));
    pc
}

#[test]
fn looks_at_the_start_and_every_hour_without_a_word() {
    let mut pc = Pc::new();
    pc.pass(NOW);
    assert_eq!(checks(&pc), 1);
    assert_eq!(pc.latest.update, Update::Unknown);
    pc.engine.update_checked(Err(anyhow!("offline")));
    pc.pass(Duration::from_secs(59 * 60));
    assert_eq!(pc.latest.update, Update::Unknown);
    assert_eq!(checks(&pc), 1);
    pc.pass(Duration::from_secs(60));
    assert_eq!(checks(&pc), 2);
    pc.engine.update_checked(Ok(None));
    pc.pass(Duration::from_secs(60 * 60));
    assert_eq!(pc.latest.update, Update::Latest);
    assert_eq!(checks(&pc), 3);
    assert_eq!(pc.notice(), None);
}

#[test]
fn an_asked_check_always_gets_an_answer() {
    let mut pc = Pc::new();
    pc.pass(NOW);
    // Joins the quiet check that is already on its way.
    pc.say(Command::CheckForUpdates);
    assert_eq!(pc.latest.update, Update::Checking);
    assert_eq!(checks(&pc), 1);
    pc.engine.update_checked(Err(anyhow!("offline")));
    pc.check();
    assert_eq!(pc.latest.update, Update::CheckFailed);
    pc.say(Command::CheckForUpdates);
    assert_eq!(checks(&pc), 2);
    pc.engine.update_checked(Ok(None));
    pc.check();
    assert_eq!(pc.latest.update, Update::Latest);
}

#[test]
fn an_installed_update_restarts_and_reopens_the_window() {
    let mut pc = with_update();
    pc.play(CS2);
    pc.say(INSTALL);
    assert_eq!(pc.latest.update, Update::Installing("9.0.0".into()));
    pc.say(INSTALL);
    let installs = |did: &Did| matches!(did, Did::Install(_));
    assert_eq!(pc.did().iter().filter(|did| installs(did)).count(), 1);
    // Its own new executable is no reason to leave before it is done.
    assert!(!pc.engine.executable_replaced());
    pc.engine.update_installed(Ok(()));
    let leave = Leave::Restart { show_window: true };
    assert_eq!(pc.engine.leaving(), Some(leave));
    assert_eq!(
        pc.screen(),
        Some(NATIVE),
        "the game's stretch is given back"
    );
}

#[test]
fn a_restart_keeps_a_stretch_made_by_hand() {
    let mut pc = Pc::new();
    pc.flip();
    assert!(pc.engine.executable_replaced());
    let leave = Leave::Restart { show_window: false };
    assert_eq!(pc.engine.leaving(), Some(leave));
    assert_eq!(pc.screen(), Some(WIDE));
}

#[test]
fn a_failed_install_can_be_tried_again() {
    let mut pc = with_update();
    pc.say(INSTALL);
    pc.engine.update_installed(Err(anyhow!("download failed")));
    pc.check();
    assert_eq!(pc.latest.update, Update::InstallFailed("9.0.0".into()));
    assert_eq!(pc.engine.leaving(), None);
    pc.say(INSTALL);
    assert_eq!(pc.latest.update, Update::Installing("9.0.0".into()));
}

#[test]
fn quit_goes_native_at_once_but_lets_an_installation_finish() {
    let mut pc = with_update();
    pc.flip();
    pc.say(INSTALL);
    pc.say(Command::Quit);
    assert_eq!(pc.latest.update, Update::Finishing("9.0.0".into()));
    assert_eq!(pc.screen(), Some(NATIVE));
    assert_eq!(pc.engine.leaving(), None);
    // The person is gone already. A game must not stretch now.
    pc.play(CS2);
    assert_eq!(pc.screen(), Some(NATIVE));
    // Nor may it after the PC slept.
    pc.engine.power_changed(crate::wake::PowerEvents {
        suspended: true,
        woke: true,
    });
    pc.pass(Duration::from_secs(20));
    assert_eq!(pc.screen(), Some(NATIVE));
    pc.engine.update_installed(Ok(()));
    assert_eq!(pc.engine.leaving(), Some(Leave::Quit), "no restart");
    // The new executable is noticed only now.
    assert!(!pc.engine.executable_replaced());
    assert_eq!(pc.engine.leaving(), Some(Leave::Quit));
}

#[test]
fn an_update_from_the_tray_does_not_open_the_window() {
    let mut pc = with_update();
    pc.say(Command::InstallUpdate { show_window: false });
    pc.engine.update_installed(Ok(()));
    let leave = Leave::Restart { show_window: false };
    assert_eq!(pc.engine.leaving(), Some(leave));
}

#[test]
fn no_size_is_tried_while_an_update_replaces_vstretch() {
    let mut pc = with_update();
    let size = Size::new(1800, 1440);
    assert!(pc.latest.can_add(size));
    pc.say(INSTALL);
    assert!(!pc.latest.can_add(size));
    pc.did_to_windows();
    pc.say(Command::AddSize(size));
    assert_eq!(pc.did_to_windows(), []);
}

#[test]
fn no_size_is_removed_while_an_update_replaces_vstretch() {
    let size = Size::new(1800, 1440);
    let mut pc = Pc::new();
    pc.say(Command::AddSize(size));
    pc.say(Command::KeepSize(true));
    pc.pass(NOW);
    pc.engine.update_checked(Ok(Some(available_release())));
    pc.check();
    assert!(pc.latest.can_remove(size));
    pc.say(INSTALL);
    assert!(!pc.latest.can_remove(size));
    pc.did_to_windows();
    pc.say(Command::RemoveSize(size));
    assert_eq!(pc.did_to_windows(), []);
}

#[test]
fn a_restart_does_not_wait_for_the_screen_to_wake_up() {
    let mut pc = Pc::new();
    pc.flip();
    pc.engine.take_events();
    pc.engine.power_changed(crate::wake::PowerEvents {
        suspended: true,
        woke: true,
    });
    pc.world().current = Some(NATIVE);
    assert!(pc.engine.executable_replaced());
    assert_eq!(
        pc.engine.next_due(),
        Some(pc.engine.updates.next_check().unwrap())
    );
    assert_eq!(pc.engine.take_events().len(), 1, "it went native");
}

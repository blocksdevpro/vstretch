//! Saving, the settings file changing by itself, and starting with Windows.

use super::*;

#[test]
fn a_setting_shows_before_it_is_saved() {
    let mut pc = Pc::new();
    pc.say(Command::StretchForGames(false));
    let did = pc.did().clone();
    let shown = did
        .iter()
        .position(|did| matches!(did, Did::Publish(now) if !now.config.auto_stretch));
    let saved = did.iter().position(|did| matches!(did, Did::Save(_)));
    assert!(shown.is_some() && shown < saved);
}

#[test]
fn a_setting_that_can_not_be_saved_goes_back() {
    let mut pc = Pc::new();
    pc.world().saving_fails = true;
    for command in [
        Command::StretchForGames(false),
        Command::NativeOnAltTab(true),
        Command::UseHotkey(false),
        Command::Preset(SMALL.size()),
        Command::StretchRefresh(Some(60)),
        Command::StartWithWindows(true),
    ] {
        let before = pc.latest.config.clone();
        pc.say(command);
        assert_eq!(pc.latest.config, before);
        assert_eq!(pc.notice(), Some(Notice::CantSave));
    }
    assert!(!pc.latest.starts_with_windows);
}

#[test]
fn an_edited_file_counts_at_once_but_never_moves_the_screen() {
    let mut pc = Pc::new();
    pc.play(CS2);
    pc.did_to_windows();
    let edited = Config {
        stretch: Profile::new(SMALL.width, SMALL.height),
        native: Some(Profile::new(FULL_HD.width, FULL_HD.height)),
        hotkey: "Ctrl+Alt+F9".into(),
        ..pc.latest.config.clone()
    };
    pc.engine.settings_edited(edited.clone());
    pc.check();
    assert_eq!(pc.latest.config, edited);
    assert_eq!(pc.did_to_windows(), [Did::Target(FULL_HD)]);
    // What vstretch put on screen is a stretch, whatever the file says now.
    assert!(pc.latest.stretched);
    pc.close_games();
    assert_eq!(pc.screen(), Some(FULL_HD));
}

#[test]
fn start_with_windows_says_what_is_registered() {
    let mut pc = Pc::new();
    pc.say(Command::StartWithWindows(true));
    assert!(pc.latest.starts_with_windows);
    assert_eq!(pc.latest.config.start_with_windows, Some(true));

    pc.world().startup_fails = true;
    pc.say(Command::StartWithWindows(false));
    assert!(pc.latest.starts_with_windows);
    assert_eq!(pc.latest.config.start_with_windows, Some(true));
    assert_eq!(pc.notice(), Some(Notice::CantChangeStartup));

    // Turned off elsewhere, for example in an uninstaller.
    pc.world().startup = false;
    pc.say(Command::Refresh);
    assert!(!pc.latest.starts_with_windows);
}

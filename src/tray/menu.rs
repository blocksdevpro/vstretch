//! The tray's right-click menu.

use anyhow::Result;
use tray_icon::menu::{Menu, MenuId, MenuItem, PredefinedMenuItem};
use vstretch_core::{
    config::hotkey,
    engine::{Snapshot, Update},
};

use super::Action;

const FLIP: &str = "flip";
const SETTINGS: &str = "settings";
const UPDATE: &str = "update";
const QUIT: &str = "quit";

/// The update sits right above Quit.
const UPDATE_POSITION: usize = 3;

/// What the menu says. Compared before touching the real menu, because the
/// snapshot changes far more often than these few words.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Words {
    flip: String,
    can_flip: bool,
    update: Option<String>,
    can_update: bool,
    quit: &'static str,
    can_quit: bool,
}

impl Words {
    fn of(snapshot: &Snapshot) -> Self {
        let mut flip = if snapshot.stretched {
            "Go native".to_owned()
        } else {
            format!("Stretch to {}", snapshot.stretch_size())
        };
        if let Some(keys) = hotkey_in_use(snapshot) {
            // Windows puts what follows a tab at the right edge, like a shortcut.
            flip.push('\t');
            flip.push_str(&keys);
        }
        let finishing = matches!(snapshot.update, Update::Finishing(_));
        // After a failed try the update is still there, and a click tries again.
        let (version, can_update) = match &snapshot.update {
            Update::Ready(version) | Update::InstallFailed(version) => (Some(version), true),
            Update::Installing(version) | Update::Finishing(version) => (Some(version), false),
            _ => (None, true),
        };
        Self {
            flip,
            can_flip: snapshot.switching.is_none() && !finishing,
            update: version.map(|version| format!("Update to {version}")),
            can_update,
            quit: if finishing {
                "Finishing update…"
            } else {
                "Quit vstretch"
            },
            can_quit: !finishing,
        }
    }
}

/// Keys that would do nothing are not worth showing.
fn hotkey_in_use(snapshot: &Snapshot) -> Option<String> {
    let config = &snapshot.config;
    if !config.hotkey_enabled || snapshot.hotkey_problem.is_some() {
        return None;
    }
    hotkey::canonical(&config.hotkey)
        .ok()
        .filter(|keys| !keys.is_empty())
}

pub(super) struct TrayMenu {
    pub(super) root: Menu,
    flip: MenuItem,
    update: MenuItem,
    quit: MenuItem,
    words: Words,
}

impl TrayMenu {
    pub(super) fn new(snapshot: &Snapshot) -> Result<Self> {
        let words = Words::of(snapshot);
        let flip = MenuItem::with_id(FLIP, &words.flip, words.can_flip, None);
        let update = MenuItem::with_id(
            UPDATE,
            words.update.as_deref().unwrap_or(""),
            words.can_update,
            None,
        );
        let quit = MenuItem::with_id(QUIT, words.quit, words.can_quit, None);
        let root = Menu::with_items(&[
            &flip,
            &MenuItem::with_id(SETTINGS, "Settings", true, None),
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;
        if words.update.is_some() {
            root.insert(&update, UPDATE_POSITION)?;
        }
        Ok(Self {
            root,
            flip,
            update,
            quit,
            words,
        })
    }

    pub(super) fn update(&mut self, snapshot: &Snapshot) -> Result<()> {
        let words = Words::of(snapshot);
        if words == self.words {
            return Ok(());
        }
        if words.flip != self.words.flip {
            self.flip.set_text(&words.flip);
        }
        if words.can_flip != self.words.can_flip {
            self.flip.set_enabled(words.can_flip);
        }
        if let Some(update) = &words.update {
            self.update.set_text(update);
        }
        if words.can_update != self.words.can_update {
            self.update.set_enabled(words.can_update);
        }
        if words.quit != self.words.quit {
            self.quit.set_text(words.quit);
        }
        if words.can_quit != self.words.can_quit {
            self.quit.set_enabled(words.can_quit);
        }
        match (&self.words.update, &words.update) {
            (None, Some(_)) => self.root.insert(&self.update, UPDATE_POSITION)?,
            (Some(_), None) => self.root.remove(&self.update)?,
            _ => {}
        }
        self.words = words;
        Ok(())
    }
}

/// What a click on one of the items asks for.
pub(super) fn action(id: &MenuId) -> Option<Action> {
    match id.as_ref() {
        FLIP => Some(Action::Flip),
        SETTINGS => Some(Action::OpenSettings),
        UPDATE => Some(Action::InstallUpdate),
        QUIT => Some(Action::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use vstretch_core::{config::Config, display::GpuVendor, engine::Target};

    use super::*;

    fn snapshot() -> Snapshot {
        Snapshot {
            config: Config::default(),
            current: None,
            native: None,
            panel: None,
            modes: Arc::new([]),
            vendor: GpuVendor::Nvidia,
            stretched: false,
            switching: None,
            waiting: false,
            stretched_for: None,
            running: Vec::new(),
            trial: None,
            refused: Vec::new(),
            notice: None,
            hotkey_problem: None,
            starts_with_windows: false,
            shares_usage: None,
            update: Update::Latest,
        }
    }

    #[test]
    fn words_reflect_state_and_finishing_update() {
        let mut now = snapshot();
        let words = Words::of(&now);
        assert!(words.flip.starts_with("Stretch to "));
        assert!(words.can_flip);
        assert_eq!(words.update, None);
        assert_eq!(words.quit, "Quit vstretch");
        assert!(words.can_quit);

        now.switching = Some(Target::Stretch);
        assert!(!Words::of(&now).can_flip);

        now.switching = None;
        now.update = Update::Ready("2.1.0".into());
        let words = Words::of(&now);
        assert_eq!(words.update.as_deref(), Some("Update to 2.1.0"));
        assert!(words.can_update);

        now.update = Update::Finishing("2.1.0".into());
        let words = Words::of(&now);
        assert!(!words.can_flip);
        assert!(!words.can_update);
        assert_eq!(words.quit, "Finishing update…");
        assert!(!words.can_quit);
    }
}

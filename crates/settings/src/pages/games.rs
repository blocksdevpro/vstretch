//! Games: what happens on its own when one opens.

use gpui::{Context, prelude::*};
use vstretch_core::{
    engine::{Command, Snapshot},
    game::GAMES,
};
use vstretch_ui::{Card, Page, PageHeader, Row, SectionLabel, Switch};

use super::PageName;
use crate::SettingsView;

impl SettingsView {
    pub(super) fn games_page(&self, snapshot: &Snapshot, cx: &mut Context<Self>) -> Page {
        let title = PageName::Games.title();
        let config = &snapshot.config;
        let stretch = "Stretch when a game opens";
        let alt_tab = "Go native on Alt+Tab";
        let switches = Card::new()
            .child(
                Row::new(stretch)
                    .detail("Goes native when the game closes.")
                    .child(
                        Switch::new("stretch-for-games", stretch, config.auto_stretch)
                            .on_change(self.sends(Command::StretchForGames, cx)),
                    ),
            )
            .child(
                Row::new(alt_tab)
                    .detail("Stretches again when you return to the game.")
                    .child(
                        Switch::new("native-on-alt-tab", alt_tab, config.restore_on_alt_tab)
                            .disabled(!config.auto_stretch)
                            .on_change(self.sends(Command::NativeOnAltTab, cx)),
                    ),
            );
        let games = GAMES.iter().map(|game| {
            let row = Row::new(game.name);
            if snapshot.running.contains(&game) {
                row.value("Running")
            } else {
                row
            }
        });
        Page::new(title)
            .child(PageHeader::new(title))
            .child(switches)
            .child(SectionLabel::new("Games to stretch"))
            .child(Card::new().children(games))
    }
}

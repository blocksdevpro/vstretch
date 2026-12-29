//! The five pages. Each file draws one and sends what is changed on it.

mod display;
mod games;
pub mod general;
mod hotkeys;
mod presets;

use gpui::{Context, IntoElement};
use vstretch_core::engine::Snapshot;

use crate::SettingsView;

/// The pages, in the order of the sidebar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PageName {
    #[default]
    Presets,
    Display,
    Games,
    Hotkeys,
    General,
}

impl PageName {
    pub const ALL: [Self; 5] = [
        Self::Presets,
        Self::Display,
        Self::Games,
        Self::Hotkeys,
        Self::General,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Presets => "Presets",
            Self::Display => "Display",
            Self::Games => "Games",
            Self::Hotkeys => "Hotkeys",
            Self::General => "General",
        }
    }
}

impl SettingsView {
    pub(crate) fn render_page(
        &self,
        snapshot: &Snapshot,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        match self.page {
            PageName::Presets => self.presets_page(snapshot, cx),
            PageName::Display => self.display_page(snapshot, cx),
            PageName::Games => self.games_page(snapshot, cx),
            PageName::Hotkeys => self.hotkeys_page(snapshot, cx),
            PageName::General => self.general_page(snapshot, cx),
        }
    }
}

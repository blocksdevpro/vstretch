//! What the custom resolution dialog says about the numbers typed so far.

use std::cmp::Reverse;

use vstretch_core::{display::Size, engine::Snapshot};

use crate::{
    monitor::{Monitor, graphics_program},
    presets::is_built_in,
};

/// Below this it isn't a screen size yet, only the start of one. Matters when
/// Windows didn't say which sizes the monitor offers, and when any could be added.
const SMALLEST: Size = Size::new(320, 200);

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Usable(Size, String),
    /// The monitor doesn't offer it, but vstretch can add it.
    Addable(Size, String),
    Not(String),
}

impl Verdict {
    pub fn new(snapshot: &Snapshot, width: Option<u32>, height: Option<u32>) -> Self {
        let monitor = Monitor::new(snapshot);
        let size = Size::new(width.unwrap_or(0), height.unwrap_or(0));
        let too_small = size.width < SMALLEST.width || size.height < SMALLEST.height;
        let unsure = !monitor.is_known() || !monitor.offers(size);
        if size.width == 0 || size.height == 0 || (unsure && too_small) {
            return Self::Not("Type a width and a height.".into());
        }
        if let Some(native) = monitor.native
            && !monitor.fits(size)
        {
            return Self::Not(format!("Must fit inside {}.", native.size()));
        }
        if !monitor.suits(size) {
            return Self::Not("This wouldn’t look any wider than native.".into());
        }
        if snapshot.can_add(size) {
            let text = "Your monitor doesn’t offer this size, but vstretch can add it.";
            return Self::Addable(size, text.into());
        }
        if !monitor.offers(size) {
            // Once the driver has refused a size, closing the game doesn't help.
            if snapshot.adds_sizes()
                && !snapshot.refused.contains(&size)
                && let Some(game) = snapshot.running.first()
            {
                return Self::Not(format!(
                    "Your monitor doesn’t offer this size. Close {} to add it.",
                    game.short_name
                ));
            }
            return Self::Not(format!(
                "Your monitor doesn’t offer this size. Add it in {} first.",
                graphics_program(snapshot.vendor)
            ));
        }
        Self::Usable(size, monitor.looks(size))
    }

    pub fn text(&self) -> &str {
        match self {
            Self::Usable(_, text) | Self::Addable(_, text) | Self::Not(text) => text,
        }
    }

    pub fn size(&self) -> Option<Size> {
        match self {
            Self::Usable(size, _) | Self::Addable(size, _) => Some(*size),
            Self::Not(_) => None,
        }
    }
}

/// What the dialog starts with: the last custom size, or an example that works
/// on this monitor. The gentlest stretch the page doesn't list already.
pub fn starting_size(snapshot: &Snapshot) -> Size {
    if let Some(custom) = &snapshot.config.custom {
        return custom.size();
    }
    let monitor = Monitor::new(snapshot);
    monitor
        .sizes()
        .into_iter()
        .filter(|&size| monitor.native.is_some() && monitor.suits(size) && !is_built_in(size))
        .min_by_key(|&size| (monitor.percent_wider(size), Reverse(size.height)))
        .unwrap_or_else(|| snapshot.stretch_size())
}

#[cfg(test)]
mod tests {
    use vstretch_core::{config::Profile, display::GpuVendor, game::GAMES};

    use super::*;
    use crate::fixtures::{self, OFFER_1080P, OFFER_1440P};

    fn say(snapshot: &Snapshot, width: u32, height: u32) -> String {
        Verdict::new(snapshot, Some(width), Some(height))
            .text()
            .replace('\u{a0}', " ")
    }

    #[test]
    fn says_what_is_wrong_in_the_mockups_words() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        for (width, height, text) in [
            (0, 768, "Type a width and a height."),
            (2561, 1440, "Must fit inside 2560 × 1440."),
            (1280, 1441, "Must fit inside 2560 × 1440."),
            (2560, 1440, "This wouldn’t look any wider than native."),
            (1366, 768, "This wouldn’t look any wider than native."),
            (
                1300,
                768,
                "Your monitor doesn’t offer this size, but vstretch can add it.",
            ),
            (13, 768, "Type a width and a height."),
            (1280, 768, "5:3, looks 7% wider"),
            (1440, 1080, "4:3, looks 33% wider"),
        ] {
            assert_eq!(say(&snapshot, width, height), text, "{width}x{height}");
        }
        snapshot.running = vec![&GAMES[0]];
        assert_eq!(
            say(&snapshot, 1300, 768),
            "Your monitor doesn’t offer this size. Close VALORANT to add it."
        );
        assert_eq!(say(&snapshot, 13, 768), "Type a width and a height.");
        snapshot.refused = vec![Size::new(1300, 768)];
        for running in [vec![&GAMES[0]], Vec::new()] {
            snapshot.running = running;
            assert_eq!(
                say(&snapshot, 1300, 768),
                "Your monitor doesn’t offer this size. Add it in NVIDIA Control Panel first."
            );
        }
        snapshot.vendor = GpuVendor::Other;
        assert_eq!(
            say(&snapshot, 1300, 768),
            "Your monitor doesn’t offer this size. Add it in your graphics settings first."
        );
        assert_eq!(say(&snapshot, 13, 768), "Type a width and a height.");
        assert_eq!(
            Verdict::new(&snapshot, None, Some(768)).text(),
            "Type a width and a height."
        );
    }

    #[test]
    fn only_a_size_that_works_can_be_used() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        let size = |snapshot: &Snapshot, width, height| {
            Verdict::new(snapshot, Some(width), Some(height)).size()
        };
        assert_eq!(size(&snapshot, 1280, 768), Some(Size::new(1280, 768)));
        assert_eq!(size(&snapshot, 1300, 768), Some(Size::new(1300, 768)));
        assert_eq!(size(&snapshot, 1920, 1080), None);
        snapshot.vendor = GpuVendor::Amd;
        assert_eq!(size(&snapshot, 1300, 768), None);
    }

    #[test]
    fn nothing_is_ruled_out_without_a_reason() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, &[]);
        assert_eq!(say(&snapshot, 1500, 1080), "25:18, looks 28% wider");
        assert_eq!(say(&snapshot, 1, 1080), "Type a width and a height.");
        snapshot.native = None;
        snapshot.panel = None;
        assert_eq!(say(&snapshot, 1500, 1080), "25:18");
    }

    #[test]
    fn starts_with_something_that_works() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        assert_eq!(starting_size(&snapshot), Size::new(1280, 768));
        snapshot.config.custom = Some(Profile::new(1600, 1024));
        assert_eq!(starting_size(&snapshot), Size::new(1600, 1024));

        let mut snapshot = fixtures::snapshot((1920, 1080), 144, OFFER_1080P);
        snapshot.config.stretch = Profile::new(1280, 960);
        assert_eq!(starting_size(&snapshot), Size::new(1280, 960));
        snapshot.modes = [].into();
        assert_eq!(starting_size(&snapshot), Size::new(1280, 960));
    }
}

//! What the monitor can do, and how a size compares to its own shape.

use std::cmp::Reverse;

use vstretch_core::{
    display::{self, GpuVendor, Mode, Size},
    engine::Snapshot,
};

/// Shapes people know by name. Drivers round sizes, so 1366 × 768 counts as
/// 16:9 and 1568 × 1080 as 16:11. Ultrawides are sold as 21:9 but aren't.
const SHAPES: &[(&str, u32, u32)] = &[
    ("1:1", 1, 1),
    ("5:4", 5, 4),
    ("4:3", 4, 3),
    ("16:11", 16, 11),
    ("3:2", 3, 2),
    ("16:10", 16, 10),
    ("5:3", 5, 3),
    ("16:9", 16, 9),
    ("21:9", 64, 27),
    ("21:9", 43, 18),
    ("32:9", 32, 9),
];
/// How far off a size may be and still go by a known shape's name.
const SHAPE_TOLERANCE: f64 = 0.005;
/// Past this, a ratio such as 175:108 says nothing to anyone.
const LARGEST_RATIO_PART: u32 = 50;

/// The parts of a snapshot that say which sizes make sense.
#[derive(Clone, Copy)]
pub struct Monitor<'a> {
    /// `None` when Windows can't say.
    pub native: Option<Mode>,
    modes: &'a [Mode],
}

impl<'a> Monitor<'a> {
    pub fn new(snapshot: &'a Snapshot) -> Self {
        Self {
            native: snapshot.native.or(snapshot.panel),
            modes: &snapshot.modes,
        }
    }

    /// False when Windows didn't list any modes, so nothing can be ruled out.
    pub fn is_known(self) -> bool {
        !self.modes.is_empty()
    }

    /// Whether the monitor can be switched to this size, as far as we know.
    pub fn offers(self, size: Size) -> bool {
        !self.is_known() || self.modes.iter().any(|mode| mode.size() == size)
    }

    /// Every size it offers, largest first.
    pub fn sizes(self) -> Vec<Size> {
        let mut sizes: Vec<Size> = self.modes.iter().map(|mode| mode.size()).collect();
        sort_sizes(&mut sizes);
        sizes
    }

    /// The refresh rates it offers at this size, fastest first.
    pub fn rates(self, size: Size) -> Vec<u32> {
        display::rates(self.modes, size)
    }

    pub fn fits(self, size: Size) -> bool {
        self.native
            .is_none_or(|native| size.width <= native.width && size.height <= native.height)
    }

    /// How much wider everything looks once this size fills the native shape.
    /// `None` when native is unknown.
    pub fn percent_wider(self, size: Size) -> Option<i64> {
        let native = self.native?;
        if size.width == 0 || size.height == 0 || native.width == 0 || native.height == 0 {
            return None;
        }
        let change = ratio(native.size()) / ratio(size);
        Some((change * 100. - 100.).round() as i64)
    }

    /// Worth stretching to: no larger than native, and wider-looking.
    pub fn suits(self, size: Size) -> bool {
        self.fits(size) && self.percent_wider(size).is_none_or(|percent| percent >= 1)
    }

    /// `4:3, looks 33% wider`, or as much of it as there is to say.
    pub fn looks(self, size: Size) -> String {
        let percent = self.percent_wider(size).filter(|&percent| percent >= 1);
        match (shape(size), percent) {
            (Some(shape), Some(percent)) => format!("{shape}, looks {percent}% wider"),
            (Some(shape), None) => shape,
            (None, Some(percent)) => format!("Looks {percent}% wider"),
            (None, None) => size.to_string(),
        }
    }
}

pub fn sort_sizes(sizes: &mut Vec<Size>) {
    sizes.sort_unstable_by_key(|size| Reverse((size.height, size.width)));
    sizes.dedup();
}

/// The name of a size's shape, such as `4:3`. `None` when it has no simple one.
pub fn shape(size: Size) -> Option<String> {
    let known = SHAPES
        .iter()
        .map(|&(name, width, height)| {
            let off = (ratio(size) / ratio(Size::new(width, height)) - 1.).abs();
            (name, off)
        })
        .filter(|&(_, off)| off <= SHAPE_TOLERANCE)
        .min_by(|(_, a), (_, b)| a.total_cmp(b));
    if let Some((name, _)) = known {
        return Some(name.into());
    }
    let divisor = greatest_common_divisor(size.width, size.height).max(1);
    let (width, height) = (size.width / divisor, size.height / divisor);
    (width.max(height) <= LARGEST_RATIO_PART).then(|| format!("{width}:{height}"))
}

pub fn ratio(size: Size) -> f64 {
    f64::from(size.width) / f64::from(size.height.max(1))
}

fn greatest_common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        greatest_common_divisor(b, a % b)
    }
}

/// Where a person adds a size, as it reads after "Add one in".
pub fn graphics_program(vendor: GpuVendor) -> &'static str {
    match vendor {
        GpuVendor::Nvidia => "NVIDIA Control Panel",
        GpuVendor::Amd => "AMD Software",
        GpuVendor::Intel => "Intel Graphics Software",
        GpuVendor::Microsoft | GpuVendor::Other => "your graphics settings",
    }
}

#[cfg(test)]
mod tests {
    use vstretch_core::config::presets::POPULAR_STRETCH;

    use super::*;
    use crate::fixtures;

    #[test]
    fn shapes_match_the_names_of_the_built_in_sizes() {
        for preset in POPULAR_STRETCH {
            let size = Size::new(preset.width, preset.height);
            assert_eq!(shape(size).as_deref(), Some(preset.aspect), "{size}");
        }
    }

    #[test]
    fn shapes_go_by_the_name_people_use_or_by_none() {
        for (width, height, name) in [
            (1366, 768, Some("16:9")),
            (1360, 768, Some("16:9")),
            (1280, 768, Some("5:3")),
            (1600, 1024, Some("25:16")),
            (2560, 1080, Some("21:9")),
            (3440, 1440, Some("21:9")),
            (5120, 1440, Some("32:9")),
            (1080, 1440, Some("3:4")),
            (1750, 1080, None),
        ] {
            let size = Size::new(width, height);
            assert_eq!(shape(size).as_deref(), name, "{size}");
        }
    }

    #[test]
    fn percentages_follow_the_native_shape() {
        let four_three = Size::new(1440, 1080);
        for (native, percent) in [
            ((2560, 1440), 33),
            ((1920, 1200), 20),
            ((3440, 1440), 79),
            ((1280, 1024), -6),
        ] {
            let mut snapshot = fixtures::snapshot(native, 144, &[]);
            assert_eq!(
                Monitor::new(&snapshot).percent_wider(four_three),
                Some(percent)
            );
            snapshot.native = None;
            snapshot.panel = None;
            assert_eq!(Monitor::new(&snapshot).percent_wider(four_three), None);
        }
    }

    #[test]
    fn says_only_what_is_known() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, &[]);
        let looks = |snapshot: &Snapshot, width, height| {
            Monitor::new(snapshot).looks(Size::new(width, height))
        };
        assert_eq!(looks(&snapshot, 1280, 768), "5:3, looks 7% wider");
        assert_eq!(looks(&snapshot, 1750, 1080), "Looks 10% wider");
        assert_eq!(looks(&snapshot, 1920, 1080), "16:9");
        snapshot.native = None;
        snapshot.panel = None;
        assert_eq!(looks(&snapshot, 1280, 768), "5:3");
    }

    #[test]
    fn rates_are_the_ones_of_that_size() {
        let snapshot = fixtures::snapshot(
            (2560, 1440),
            180,
            &[(1440, 1080, &[60, 180, 120]), (1920, 1440, &[60])],
        );
        let monitor = Monitor::new(&snapshot);
        assert_eq!(monitor.rates(Size::new(1440, 1080)), [180, 120, 60]);
        assert_eq!(monitor.rates(Size::new(1920, 1440)), [60]);
        assert!(monitor.rates(Size::new(800, 600)).is_empty());
    }
}

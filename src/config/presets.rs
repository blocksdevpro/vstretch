//! Built-in stretch resolutions shared by the tray and terminal pickers.

use super::Profile;
use crate::display::Mode;

/// A built-in stretch preset.
pub struct PopularPreset {
    pub width: u32,
    pub height: u32,
    pub aspect: &'static str,
    /// An optional label shown beside the resolution in the terminal picker.
    pub tag: Option<&'static str>,
}

impl PopularPreset {
    /// Pads the dimensions so resolution columns line up in the picker.
    pub fn resolution_label(&self) -> String {
        format!("{:>4} × {:<4}", self.width, self.height)
    }

    #[cfg(test)]
    fn name(&self) -> String {
        format!("{}x{}", self.width, self.height)
    }
}

/// Built-in stretch resolutions, sorted by descending height, then width.
/// Exactly one `common` and one `popular` tag in the whole list.
pub const POPULAR_STRETCH: &[PopularPreset] = &[
    PopularPreset {
        width: 2304,
        height: 1440,
        aspect: "16:10",
        tag: None,
    },
    PopularPreset {
        width: 1920,
        height: 1440,
        aspect: "4:3",
        tag: None,
    },
    PopularPreset {
        width: 1800,
        height: 1440,
        aspect: "5:4",
        tag: None,
    },
    PopularPreset {
        width: 1920,
        height: 1200,
        aspect: "16:10",
        tag: None,
    },
    PopularPreset {
        width: 1600,
        height: 1200,
        aspect: "4:3",
        tag: None,
    },
    PopularPreset {
        width: 1728,
        height: 1080,
        aspect: "16:10",
        tag: None,
    },
    PopularPreset {
        width: 1620,
        height: 1080,
        aspect: "3:2",
        tag: None,
    },
    PopularPreset {
        width: 1568,
        height: 1080,
        aspect: "16:11",
        tag: None,
    },
    PopularPreset {
        width: 1440,
        height: 1080,
        aspect: "4:3",
        tag: Some("popular"),
    },
    PopularPreset {
        width: 1350,
        height: 1080,
        aspect: "5:4",
        tag: None,
    },
    PopularPreset {
        width: 1280,
        height: 1080,
        aspect: "32:27",
        tag: None,
    },
    PopularPreset {
        width: 1080,
        height: 1080,
        aspect: "1:1",
        tag: None,
    },
    PopularPreset {
        width: 1680,
        height: 1050,
        aspect: "16:10",
        tag: None,
    },
    PopularPreset {
        width: 1400,
        height: 1050,
        aspect: "4:3",
        tag: None,
    },
    PopularPreset {
        width: 1280,
        height: 1024,
        aspect: "5:4",
        tag: None,
    },
    PopularPreset {
        width: 1280,
        height: 960,
        aspect: "4:3",
        tag: Some("common"),
    },
    PopularPreset {
        width: 1440,
        height: 900,
        aspect: "16:10",
        tag: None,
    },
    PopularPreset {
        width: 1152,
        height: 864,
        aspect: "4:3",
        tag: None,
    },
    PopularPreset {
        width: 1280,
        height: 800,
        aspect: "16:10",
        tag: None,
    },
    PopularPreset {
        width: 1024,
        height: 768,
        aspect: "4:3",
        tag: None,
    },
    PopularPreset {
        width: 800,
        height: 600,
        aspect: "4:3",
        tag: None,
    },
];

/// Preference order when choosing an out-of-the-box stretch preset on first run.
///
/// Many AMD and Intel systems do not expose 1440×1080 in their default EDID
/// without a custom resolution, so falling back to the best supported 4:3 /
/// 5:4 / 16:10 preset lets vstretch work immediately on first launch.
const FIRST_RUN_PREFERENCE: &[(u32, u32)] = &[
    (1440, 1080),
    (1280, 960),
    (1400, 1050),
    (1280, 1024),
    (1680, 1050),
    (1440, 900),
    (1152, 864),
    (1280, 800),
    (1024, 768),
    (800, 600),
    (1920, 1440),
    (2304, 1440),
    (1800, 1440),
    (1920, 1200),
    (1600, 1200),
    (1728, 1080),
    (1620, 1080),
    (1568, 1080),
    (1350, 1080),
    (1280, 1080),
    (1080, 1080),
];

/// Picks the best supported default stretch profile for first-run config init.
///
/// Always prefers 1440×1080 when supported (matching the documented default) and
/// falls back to the highest-priority supported preset that differs from and fits
/// within the detected panel.
pub fn best_default_stretch(available: &[Mode], panel: Option<Mode>) -> Profile {
    if available.is_empty() {
        return Profile::new(1440, 1080);
    }
    let fits_panel = |w: u32, h: u32| match panel {
        Some(p) => (w != p.width || h != p.height) && w <= p.width && h <= p.height,
        None => true,
    };
    for &(w, h) in FIRST_RUN_PREFERENCE {
        if fits_panel(w, h) && available.iter().any(|m| m.width == w && m.height == h) {
            return Profile::new(w, h);
        }
    }
    Profile::new(1440, 1080)
}

impl PopularPreset {
    #[cfg(test)]
    fn find(query: &str) -> Option<&'static PopularPreset> {
        let q = query.trim().to_lowercase().replace('×', "x");
        POPULAR_STRETCH
            .iter()
            .find(|p| p.name().eq_ignore_ascii_case(&q))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, refresh: u32) -> Mode {
        Mode {
            width,
            height,
            refresh,
        }
    }

    #[test]
    fn find_popular_preset() {
        let p = PopularPreset::find("1440x1080").unwrap();
        assert_eq!((p.width, p.height), (1440, 1080));
        assert!(PopularPreset::find("1568x1080").is_some());
        assert!(PopularPreset::find("2304x1440").is_some());
        assert!(PopularPreset::find("9999x9999").is_none());
    }

    #[test]
    fn popular_stretch_invariants_hold() {
        use std::collections::HashSet;

        let mut seen = HashSet::new();
        for pair in POPULAR_STRETCH.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            assert!(
                (a.height, a.width) > (b.height, b.width),
                "{}x{} must come before {}x{}",
                a.width,
                a.height,
                b.width,
                b.height
            );
        }
        for preset in POPULAR_STRETCH {
            assert!(seen.insert((preset.width, preset.height)));
            assert!(
                preset.aspect.len() <= 5,
                "aspect too wide: {}",
                preset.aspect
            );
            assert!(
                FIRST_RUN_PREFERENCE.contains(&(preset.width, preset.height)),
                "missing {}x{} in FIRST_RUN_PREFERENCE",
                preset.width,
                preset.height
            );
        }
        assert_eq!(
            POPULAR_STRETCH
                .iter()
                .filter(|p| p.tag == Some("popular"))
                .count(),
            1
        );
        assert_eq!(
            POPULAR_STRETCH
                .iter()
                .filter(|p| p.tag == Some("common"))
                .count(),
            1
        );
    }

    #[test]
    fn best_default_stretch_keeps_1440x1080_when_supported() {
        let modes = [
            mode(1920, 1080, 144),
            mode(1440, 1080, 144),
            mode(1280, 960, 144),
        ];
        assert_eq!(
            best_default_stretch(&modes, Some(mode(1920, 1080, 144))),
            Profile::new(1440, 1080)
        );
    }

    #[test]
    fn best_default_stretch_falls_back_on_amd_and_intel_edid_without_1440x1080() {
        // Typical Intel Iris Xe / AMD Radeon 1080p laptop EDID without 1440x1080.
        let intel_laptop = [
            mode(1920, 1080, 144),
            mode(1680, 1050, 60),
            mode(1280, 1024, 60),
            mode(1280, 960, 120),
            mode(1024, 768, 60),
        ];
        assert_eq!(
            best_default_stretch(&intel_laptop, Some(mode(1920, 1080, 144))),
            Profile::new(1280, 960)
        );

        // Panel without 1440x1080 or 1280x960 falls back to 1280x1024.
        let minimal_edid = [
            mode(1920, 1080, 60),
            mode(1280, 1024, 60),
            mode(1024, 768, 60),
        ];
        assert_eq!(
            best_default_stretch(&minimal_edid, Some(mode(1920, 1080, 60))),
            Profile::new(1280, 1024)
        );

        // Empty available list preserves the documented 1440x1080 default.
        assert_eq!(best_default_stretch(&[], None), Profile::new(1440, 1080));
    }
}

//! Which sizes the Presets page lists, in which groups, and what it says about
//! each one.

use vstretch_core::{config::presets::POPULAR_STRETCH, display::Size, engine::Snapshot};

use crate::monitor::{Monitor, graphics_program, shape};

/// These come first, in this order. Other shapes follow.
const FIRST_SHAPES: [&str; 3] = ["4:3", "5:4", "16:10"];
/// A size is worth a note when it runs this much slower than native. A 180 Hz
/// monitor that does 165 Hz stretched isn't news; one that does 60 Hz is.
const SLOWER_PERCENT: u32 = 90;

#[derive(Debug, PartialEq, Eq)]
pub struct PresetList {
    pub groups: Vec<Group>,
    pub missing: Vec<Missing>,
}

/// A size the monitor doesn't offer.
#[derive(Debug, PartialEq, Eq)]
pub struct Missing {
    pub size: Size,
    /// The name of its shape, or where to add it when vstretch couldn't.
    pub note: String,
    /// vstretch can try to add it now.
    pub can_add: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Group {
    pub heading: String,
    pub choices: Vec<Choice>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Choice {
    pub size: Size,
    pub note: Option<String>,
    /// vstretch added it, and can remove it.
    pub added: bool,
}

impl PresetList {
    /// Every size shows up once: in a group, under `missing`, or not at all
    /// when it makes no sense here. The one in use is always in a group, even
    /// if the monitor stopped offering it.
    pub fn new(snapshot: &Snapshot) -> Self {
        let monitor = Monitor::new(snapshot);
        let in_use = snapshot.stretch_size();
        let listed = |size| size == in_use || (monitor.suits(size) && monitor.offers(size));
        let missing = |size| size != in_use && monitor.suits(size) && !monitor.offers(size);
        let choice = |size| Choice {
            size,
            note: note(monitor, size),
            added: snapshot.is_added(size) && snapshot.running.is_empty(),
        };

        // A size typed by hand, those that vstretch added, and one from an older
        // settings file.
        let config = &snapshot.config;
        let saved = config.custom.iter().chain(&config.added);
        let mut own: Vec<Size> = Vec::new();
        for size in saved.map(|saved| saved.size()).chain([in_use]) {
            if !own.contains(&size) && !is_built_in(size) {
                own.push(size);
            }
        }

        let mut groups = Vec::new();
        let own_listed: Vec<Size> = own.iter().copied().filter(|&size| listed(size)).collect();
        if !own_listed.is_empty() {
            groups.push(Group {
                heading: own_heading(monitor, &own_listed),
                choices: own_listed.into_iter().map(choice).collect(),
            });
        }
        for name in shapes() {
            let sizes: Vec<Size> = built_in(name).filter(|&size| listed(size)).collect();
            if let Some(&largest) = sizes.first() {
                groups.push(Group {
                    heading: monitor.looks(largest),
                    choices: sizes.into_iter().map(choice).collect(),
                });
            }
        }

        let all = POPULAR_STRETCH
            .iter()
            .map(|preset| Size::new(preset.width, preset.height));
        let missing = own
            .into_iter()
            .chain(all)
            .filter(|&size| missing(size))
            .map(|size| Missing {
                size,
                note: match snapshot.refused.contains(&size) {
                    true => format!("Add it in {}", graphics_program(snapshot.vendor)),
                    false => shape(size).unwrap_or_default(),
                },
                can_add: snapshot.can_add(size),
            })
            .collect();
        Self { groups, missing }
    }

    /// The title and the line under it for the closed row at the end.
    pub fn missing_text(&self, snapshot: &Snapshot) -> (String, String) {
        let program = graphics_program(snapshot.vendor);
        let (title, one) = match self.missing.len() {
            1 => ("1 size your monitor doesn’t offer".into(), "it"),
            count => (format!("{count} sizes your monitor doesn’t offer"), "one"),
        };
        let detail = if !snapshot.adds_sizes() {
            format!("Add {one} in {program} and it shows up above.")
        } else if let Some(game) = snapshot.running.first() {
            format!("Close {} to add {one}.", game.short_name)
        } else {
            format!("Add {one}, and see if it looks right.")
        };
        (title, detail)
    }
}

/// Whether vstretch lists this size by itself, so it needn't be remembered.
pub fn is_built_in(size: Size) -> bool {
    POPULAR_STRETCH
        .iter()
        .any(|preset| size == Size::new(preset.width, preset.height))
}

/// Built-in sizes of one shape, largest first.
fn built_in(name: &str) -> impl Iterator<Item = Size> {
    POPULAR_STRETCH
        .iter()
        .filter(move |preset| preset.aspect == name)
        .map(|preset| Size::new(preset.width, preset.height))
}

fn shapes() -> Vec<&'static str> {
    let mut shapes = FIRST_SHAPES.to_vec();
    for preset in POPULAR_STRETCH {
        if !shapes.contains(&preset.aspect) {
            shapes.push(preset.aspect);
        }
    }
    shapes
}

fn own_heading(monitor: Monitor, sizes: &[Size]) -> String {
    let percent = |size: Size| monitor.percent_wider(size).filter(|&percent| percent >= 1);
    match sizes {
        [size] => match percent(*size) {
            Some(percent) => format!("Custom, looks {percent}% wider"),
            None => "Custom".into(),
        },
        // Two sizes of different shapes have no one number.
        _ => "Custom".into(),
    }
}

fn note(monitor: Monitor, size: Size) -> Option<String> {
    if !monitor.offers(size) {
        return Some("Not offered".into());
    }
    let native = monitor.native?.refresh;
    let fastest = *monitor.rates(size).first()?;
    (u64::from(fastest) * 100 <= u64::from(native) * u64::from(SLOWER_PERCENT))
        .then(|| format!("Only {fastest} Hz"))
}

#[cfg(test)]
mod tests {
    use vstretch_core::{
        config::Profile,
        display::{GpuVendor, Mode},
        game::GAMES,
    };

    use super::*;
    use crate::fixtures::{self, OFFER_1440P};

    const X: &str = "\u{a0}×\u{a0}";

    fn text(list: &PresetList) -> Vec<String> {
        list.groups
            .iter()
            .map(|group| {
                let sizes: Vec<String> = group
                    .choices
                    .iter()
                    .map(|choice| {
                        let note = choice.note.as_deref();
                        let note = note.map(|note| format!(" ({note})")).unwrap_or_default();
                        format!("{}{note}", choice.size.to_string().replace(X, "x"))
                    })
                    .collect();
                format!("{}: {}", group.heading, sizes.join(" "))
            })
            .collect()
    }

    fn missing(list: &PresetList) -> Vec<String> {
        list.missing
            .iter()
            .map(|missing| {
                let size = missing.size.to_string().replace(X, "x");
                format!("{size} {}", missing.note)
            })
            .collect()
    }

    #[test]
    fn matches_the_mockup_on_the_monitor_it_was_drawn_for() {
        let snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        let list = PresetList::new(&snapshot);
        assert_eq!(
            text(&list),
            [
                "4:3, looks 33% wider: 1920x1440 1600x1200 1440x1080 1280x960 1152x864 1024x768 800x600",
                "5:4, looks 42% wider: 1280x1024",
                "16:10, looks 11% wider: 1920x1200 1680x1050 1440x900 1280x800",
            ]
        );
        assert_eq!(
            missing(&list),
            [
                "2304x1440 16:10",
                "1800x1440 5:4",
                "1728x1080 16:10",
                "1620x1080 3:2",
                "1568x1080 16:11",
                "1350x1080 5:4",
                "1280x1080 32:27",
                "1080x1080 1:1",
                "1400x1050 4:3",
            ]
        );
        assert_eq!(
            list.missing_text(&snapshot),
            (
                "9 sizes your monitor doesn’t offer".into(),
                "Add one, and see if it looks right.".into()
            )
        );
    }

    #[test]
    fn a_laptop_with_few_modes_hides_what_is_too_large() {
        let mut snapshot = fixtures::snapshot(
            (1920, 1080),
            144,
            &[
                (1920, 1080, &[144, 60]),
                (1280, 1024, &[60]),
                (1280, 960, &[120]),
                (1024, 768, &[143, 60]),
            ],
        );
        snapshot.config.stretch = Profile::new(1280, 960);
        snapshot.vendor = GpuVendor::Amd;
        let list = PresetList::new(&snapshot);
        assert_eq!(
            text(&list),
            [
                "4:3, looks 33% wider: 1280x960 (Only 120 Hz) 1024x768",
                "5:4, looks 42% wider: 1280x1024 (Only 60 Hz)",
            ]
        );
        assert!(!missing(&list).iter().any(|size| size.contains("1440 ")));
        assert_eq!(missing(&list)[0], "1728x1080 16:10");
        assert_eq!(
            list.missing_text(&snapshot).1,
            "Add one in AMD Software and it shows up above."
        );
    }

    #[test]
    fn a_16_10_monitor_never_lists_its_own_shape() {
        let mut snapshot = fixtures::snapshot(
            (1920, 1200),
            60,
            &[
                (1920, 1200, &[60]),
                (1680, 1050, &[60]),
                (1600, 1200, &[60]),
                (1440, 900, &[60]),
            ],
        );
        snapshot.config.stretch = Profile::new(1600, 1200);
        let list = PresetList::new(&snapshot);
        assert_eq!(text(&list), ["4:3, looks 20% wider: 1600x1200"]);
        assert!(!missing(&list).iter().any(|size| size.ends_with(" 16:10")));
        assert!(missing(&list).contains(&"1620x1080 3:2".into()));
    }

    #[test]
    fn an_ultrawide_counts_from_its_own_shape() {
        let mut snapshot = fixtures::snapshot(
            (3440, 1440),
            165,
            &[
                (3440, 1440, &[165]),
                (2560, 1440, &[165]),
                (1920, 1440, &[165]),
                (1920, 1200, &[165]),
            ],
        );
        snapshot.config.stretch = Profile::new(1920, 1440);
        assert_eq!(
            text(&PresetList::new(&snapshot)),
            [
                "4:3, looks 79% wider: 1920x1440",
                "16:10, looks 49% wider: 1920x1200",
            ]
        );
    }

    #[test]
    fn other_shapes_come_last_each_with_its_own_heading() {
        let mut snapshot = fixtures::snapshot(
            (1920, 1080),
            240,
            &[
                (1080, 1080, &[240]),
                (1568, 1080, &[240]),
                (1440, 1080, &[240]),
            ],
        );
        snapshot.config.stretch = Profile::new(1440, 1080);
        assert_eq!(
            text(&PresetList::new(&snapshot)),
            [
                "4:3, looks 33% wider: 1440x1080",
                "16:11, looks 22% wider: 1568x1080",
                "1:1, looks 78% wider: 1080x1080",
            ]
        );
    }

    #[test]
    fn unknown_modes_rule_nothing_out() {
        let snapshot = fixtures::snapshot((2560, 1440), 180, &[]);
        let list = PresetList::new(&snapshot);
        let count: usize = list.groups.iter().map(|group| group.choices.len()).sum();
        assert_eq!(count, POPULAR_STRETCH.len());
        assert!(list.missing.is_empty());
        assert!(
            list.groups
                .iter()
                .flat_map(|group| &group.choices)
                .all(|choice| choice.note.is_none())
        );
    }

    #[test]
    fn unknown_native_leaves_the_percentages_out() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        snapshot.native = None;
        snapshot.panel = None;
        let list = PresetList::new(&snapshot);
        let headings: Vec<&str> = list
            .groups
            .iter()
            .map(|group| group.heading.as_str())
            .collect();
        assert_eq!(headings, ["4:3", "5:4", "16:10"]);
        assert_eq!(list.missing.len(), 9);
    }

    #[test]
    fn a_custom_size_gets_its_own_group_on_top() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        snapshot.config.custom = Some(Profile::new(1280, 768));
        assert_eq!(
            text(&PresetList::new(&snapshot))[0],
            "Custom, looks 7% wider: 1280x768"
        );
        // One of the listed sizes needs no second row.
        snapshot.config.custom = Some(Profile::new(1440, 1080));
        assert_eq!(PresetList::new(&snapshot).groups.len(), 3);
        // Taken out of the graphics settings since.
        snapshot.config.custom = Some(Profile::new(1500, 1080));
        let list = PresetList::new(&snapshot);
        assert_eq!(list.groups.len(), 3);
        assert_eq!(missing(&list)[0], "1500x1080 25:18");
    }

    #[test]
    fn the_size_in_use_is_always_listed_once() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        // Built in, no longer offered.
        snapshot.config.stretch = Profile::new(1400, 1050);
        let list = PresetList::new(&snapshot);
        assert!(text(&list)[0].contains("1440x1080 1400x1050 (Not offered) 1280x960"));
        assert_eq!(list.missing.len(), 8);
        // From an older settings file, beside another custom size.
        snapshot.config.stretch = Profile::new(1500, 1080);
        snapshot.config.custom = Some(Profile::new(1280, 768));
        let list = PresetList::new(&snapshot);
        assert_eq!(text(&list)[0], "Custom: 1280x768 1500x1080 (Not offered)");
        assert_eq!(list.missing.len(), 9);
        // Picked on a larger monitor, or one that has been turned upright.
        for native in [(1920, 1080), (1440, 2560)] {
            let mut snapshot = fixtures::snapshot(native, 60, &[(native.0, native.1, &[60])]);
            snapshot.config.stretch = Profile::new(1920, 1440);
            assert!(text(&PresetList::new(&snapshot))[0].contains("1920x1440 (Not offered)"));
        }
    }

    #[test]
    fn one_missing_size_reads_as_one() {
        let snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        let mut list = PresetList::new(&snapshot);
        list.missing.truncate(1);
        assert_eq!(
            list.missing_text(&snapshot),
            (
                "1 size your monitor doesn’t offer".into(),
                "Add it, and see if it looks right.".into()
            )
        );
    }

    #[test]
    fn missing_sizes_can_be_added_on_nvidia() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        let new = Size::new(1800, 1440);
        let row = |snapshot: &Snapshot| {
            let list = PresetList::new(snapshot);
            let row = list.missing.into_iter().find(|missing| missing.size == new);
            let row = row.expect("not under missing");
            (row.note, row.can_add)
        };
        assert_eq!(row(&snapshot), ("5:4".into(), true));
        // Never while the screen belongs to a game.
        snapshot.running = vec![&GAMES[1]];
        assert_eq!(row(&snapshot), ("5:4".into(), false));
        assert_eq!(
            PresetList::new(&snapshot).missing_text(&snapshot).1,
            "Close CS2 to add one."
        );
        snapshot.running.clear();
        snapshot.refused = vec![new];
        assert_eq!(
            row(&snapshot),
            ("Add it in NVIDIA Control Panel".into(), false)
        );
        snapshot.refused.clear();
        snapshot.vendor = GpuVendor::Intel;
        assert_eq!(row(&snapshot), ("5:4".into(), false));
    }

    #[test]
    fn sizes_that_vstretch_added_can_be_removed() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        let added = [(1800, 1440), (1500, 1080), (1620, 1080)];
        let profile = |(width, height)| Profile::new(width, height);
        snapshot.config.added = added.map(profile).to_vec();
        // The last one belongs to another monitor.
        let mode = |(width, height)| Mode {
            width,
            height,
            refresh: 180,
        };
        let offered = added[..2].iter().copied().map(mode);
        snapshot.modes = snapshot.modes.iter().copied().chain(offered).collect();
        let list = PresetList::new(&snapshot);
        let removable: Vec<Size> = list
            .groups
            .iter()
            .flat_map(|group| &group.choices)
            .filter(|choice| choice.added)
            .map(|choice| choice.size)
            .collect();
        assert_eq!(removable, [Size::new(1500, 1080), Size::new(1800, 1440)]);
        assert_eq!(text(&list)[0], "Custom, looks 28% wider: 1500x1080");
        assert!(missing(&list).contains(&"1620x1080 3:2".into()));

        // Never while a game owns the screen (matches Add).
        snapshot.running = vec![&GAMES[0]];
        let list = PresetList::new(&snapshot);
        assert!(
            list.groups
                .iter()
                .flat_map(|group| &group.choices)
                .all(|choice| !choice.added)
        );
    }

    #[test]
    fn notes_are_kept_for_real_losses() {
        let note = |native, fastest| {
            let snapshot =
                fixtures::snapshot((1920, 1080), native, &[(1440, 1080, &[fastest, 24])]);
            super::note(Monitor::new(&snapshot), Size::new(1440, 1080))
        };
        assert_eq!(note(180, 180), None);
        assert_eq!(note(144, 143), None);
        assert_eq!(note(60, 59), None);
        assert_eq!(note(180, 165), None);
        assert_eq!(note(165, 144), Some("Only 144 Hz".into()));
        assert_eq!(note(144, 75), Some("Only 75 Hz".into()));
    }
}

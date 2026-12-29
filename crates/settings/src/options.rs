//! The choices in the Display page's menus.

use vstretch_core::{
    config::Profile,
    display::{Size, native_mode, stretch_mode},
    engine::Snapshot,
};

use crate::monitor::{Monitor, ratio, sort_sizes};

/// How far a size's shape may be from the monitor's and still be a sensible
/// native. Covers 1360 × 768 and 2560 × 1080, which are only nearly the same.
const SAME_SHAPE: f64 = 0.01;
/// Nobody goes back to a desktop smaller than this.
const SMALLEST_NATIVE: u32 = 1300;

/// One menu. The first choice is always Automatic, which is `None`.
#[derive(Debug, PartialEq, Eq)]
pub struct Options<T> {
    pub values: Vec<Option<T>>,
    pub labels: Vec<String>,
    pub selected: usize,
}

impl<T: Copy + PartialEq> Options<T> {
    fn new(automatic: String, values: Vec<T>, chosen: Option<T>, label: fn(T) -> String) -> Self {
        let labels = values.iter().map(|&value| label(value));
        let labels = std::iter::once(automatic).chain(labels).collect();
        let values: Vec<Option<T>> = std::iter::once(None)
            .chain(values.into_iter().map(Some))
            .collect();
        let selected = values.iter().position(|&value| value == chosen);
        Self {
            labels,
            selected: selected.unwrap_or(0),
            values,
        }
    }
}

/// The monitor's own size, or a smaller one of the same shape.
pub fn native_size(snapshot: &Snapshot) -> Options<Size> {
    let panel = snapshot.panel.map(|panel| panel.size());
    let chosen = snapshot.config.native.as_ref().map(Profile::size);
    let mut sizes = Monitor::new(snapshot).sizes();
    sizes.retain(|&size| panel.is_some_and(|panel| could_be_native(size, panel)));
    sizes.extend(chosen);
    sort_sizes(&mut sizes);
    let automatic = match panel {
        Some(panel) => format!("Automatic ({panel})"),
        None => "Automatic".into(),
    };
    Options::new(automatic, sizes, chosen, |size| size.to_string())
}

fn could_be_native(size: Size, panel: Size) -> bool {
    size != panel
        && size.width <= panel.width
        && size.height <= panel.height
        && size.width.max(size.height) > SMALLEST_NATIVE
        && (ratio(size) / ratio(panel) - 1.).abs() <= SAME_SHAPE
}

/// `None` unless native is set by hand: otherwise the monitor decides.
pub fn native_refresh(snapshot: &Snapshot) -> Option<Options<u32>> {
    let native = snapshot.config.native.as_ref()?;
    let any_rate = Profile::new(native.width, native.height);
    let automatic = snapshot
        .panel
        .and_then(|panel| native_mode(Some(&any_rate), Some(panel), &snapshot.modes));
    let automatic = automatic.map(|mode| mode.refresh);
    Some(refresh(snapshot, native, automatic))
}

pub fn stretched_refresh(snapshot: &Snapshot) -> Options<u32> {
    let stretch = &snapshot.config.stretch;
    let native = snapshot.config.native.as_ref();
    let any_rate = Profile::new(stretch.width, stretch.height);
    let mode = stretch_mode(&any_rate, native, snapshot.panel, &snapshot.modes);
    let is_known =
        snapshot.panel.is_some() || native.is_some_and(|native| native.refresh.is_some());
    refresh(snapshot, stretch, is_known.then_some(mode.refresh))
}

/// `automatic` is the rate it comes to when none is picked, if that is known.
fn refresh(snapshot: &Snapshot, profile: &Profile, automatic: Option<u32>) -> Options<u32> {
    let mut rates = tidy(Monitor::new(snapshot).rates(profile.size()));
    // A rate from the settings file stays visible, offered or not.
    if let Some(chosen) = profile.refresh
        && !rates.contains(&chosen)
    {
        rates.push(chosen);
        rates.sort_unstable_by(|a, b| b.cmp(a));
    }
    let automatic = match automatic {
        Some(rate) => format!("Automatic ({})", hertz(rate)),
        None => "Automatic".into(),
    };
    Options::new(automatic, rates, profile.refresh, hertz)
}

/// Windows often lists one rate twice, as 59 and 60 or 143 and 144. Keeps the
/// higher name. `rates` go from fast to slow.
fn tidy(mut rates: Vec<u32>) -> Vec<u32> {
    rates.dedup_by(|slower, faster| *faster - *slower <= 1);
    rates
}

fn hertz(rate: u32) -> String {
    format!("{rate} Hz")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, OFFER_1080P, OFFER_1440P};

    fn plain(labels: &[String]) -> Vec<String> {
        labels
            .iter()
            .map(|label| label.replace('\u{a0}', " "))
            .collect()
    }

    #[test]
    fn native_sizes_match_the_mockup() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        let options = native_size(&snapshot);
        assert_eq!(
            plain(&options.labels),
            [
                "Automatic (2560 × 1440)",
                "1920 × 1080",
                "1600 × 900",
                "1366 × 768",
                "1360 × 768",
            ]
        );
        assert_eq!(options.selected, 0);
        assert_eq!(options.values[0], None);

        snapshot.config.native = Some(Profile::new(1600, 900));
        let options = native_size(&snapshot);
        assert_eq!(options.selected, 2);
        assert_eq!(options.values[2], Some(Size::new(1600, 900)));
    }

    #[test]
    fn a_native_from_the_settings_file_is_always_listed() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        snapshot.config.native = Some(Profile::new(2560, 1440));
        let options = native_size(&snapshot);
        assert_eq!(options.selected, 1);
        assert_eq!(options.labels.len(), 6);

        // Windows knows nothing about the monitor.
        snapshot.panel = None;
        snapshot.modes = [].into();
        let options = native_size(&snapshot);
        assert_eq!(plain(&options.labels), ["Automatic", "2560 × 1440"]);
        assert_eq!(options.selected, 1);
    }

    #[test]
    fn native_sizes_allow_nearly_the_same_shape() {
        let snapshot = fixtures::snapshot(
            (3440, 1440),
            165,
            &[
                (3440, 1440, &[165]),
                (2560, 1440, &[165]),
                (2560, 1080, &[165]),
            ],
        );
        assert_eq!(
            plain(&native_size(&snapshot).labels),
            ["Automatic (3440 × 1440)", "2560 × 1080"]
        );
    }

    #[test]
    fn native_refresh_waits_for_a_size_set_by_hand() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        assert_eq!(native_refresh(&snapshot), None);
        snapshot.config.native = Some(Profile::new(1920, 1080));
        let options = native_refresh(&snapshot).unwrap();
        assert_eq!(
            options.labels,
            [
                "Automatic (180 Hz)",
                "180 Hz",
                "144 Hz",
                "120 Hz",
                "100 Hz",
                "60 Hz"
            ]
        );
        assert_eq!(options.selected, 0);
    }

    #[test]
    fn stretched_rates_are_the_ones_of_the_chosen_size() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, OFFER_1440P);
        assert_eq!(
            stretched_refresh(&snapshot).labels,
            ["Automatic (180 Hz)", "180 Hz", "120 Hz", "60 Hz"]
        );
        snapshot.config.stretch.refresh = Some(120);
        assert_eq!(stretched_refresh(&snapshot).selected, 2);
        // Automatic follows a native rate set by hand.
        snapshot.config.native = Some(Profile {
            refresh: Some(120),
            ..Profile::new(2560, 1440)
        });
        assert_eq!(stretched_refresh(&snapshot).labels[0], "Automatic (120 Hz)");
    }

    #[test]
    fn automatic_names_the_rate_it_can_really_reach() {
        let mut snapshot = fixtures::snapshot((1920, 1080), 144, OFFER_1080P);
        for (width, height, label) in [
            (1280, 960, "Automatic (120 Hz)"),
            (1024, 768, "Automatic (143 Hz)"),
            (1280, 1024, "Automatic (60 Hz)"),
        ] {
            snapshot.config.stretch = Profile::new(width, height);
            assert_eq!(stretched_refresh(&snapshot).labels[0], label);
        }
    }

    #[test]
    fn unknown_monitors_offer_only_automatic() {
        let mut snapshot = fixtures::snapshot((2560, 1440), 180, &[]);
        assert_eq!(stretched_refresh(&snapshot).labels, ["Automatic (180 Hz)"]);
        snapshot.native = None;
        snapshot.panel = None;
        assert_eq!(stretched_refresh(&snapshot).labels, ["Automatic"]);
        snapshot.config.stretch.refresh = Some(75);
        let options = stretched_refresh(&snapshot);
        assert_eq!(options.labels, ["Automatic", "75 Hz"]);
        assert_eq!(options.selected, 1);
    }

    #[test]
    fn rates_windows_lists_twice_show_once() {
        assert_eq!(
            tidy(vec![144, 143, 120, 119, 60, 59, 50]),
            [144, 120, 60, 50]
        );
        let mut snapshot = fixtures::snapshot((1920, 1080), 60, &[(1440, 1080, &[60, 59, 50])]);
        snapshot.config.stretch = Profile {
            refresh: Some(59),
            ..Profile::new(1440, 1080)
        };
        let options = stretched_refresh(&snapshot);
        assert_eq!(
            options.labels,
            ["Automatic (60 Hz)", "60 Hz", "59 Hz", "50 Hz"]
        );
        assert_eq!(options.selected, 2);
    }
}

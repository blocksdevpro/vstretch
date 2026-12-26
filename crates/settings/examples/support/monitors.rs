//! Made-up machines: the monitors to try the window on. The unit tests use
//! them too.

use vstretch_core::{
    config::{Config, Profile},
    display::{GpuVendor, Mode},
    engine::{Snapshot, Update},
};

/// Width, height, and the refresh rates offered at that size.
pub type Offer<'a> = &'a [(u32, u32, &'a [u32])];

const EVERY_RATE: &[u32] = &[180, 144, 120, 100, 60];
const SOME_RATES: &[u32] = &[180, 120, 60];

/// The monitor the design was drawn for: 2560 × 1440 at 180 Hz.
pub const OFFER_1440P: Offer<'static> = &[
    (2560, 1440, EVERY_RATE),
    (1920, 1440, SOME_RATES),
    (1920, 1200, SOME_RATES),
    (1600, 1200, SOME_RATES),
    (1920, 1080, EVERY_RATE),
    (1680, 1050, EVERY_RATE),
    (1600, 1024, EVERY_RATE),
    (1600, 900, EVERY_RATE),
    (1440, 1080, EVERY_RATE),
    (1440, 900, EVERY_RATE),
    (1366, 768, EVERY_RATE),
    (1360, 768, EVERY_RATE),
    (1280, 1024, EVERY_RATE),
    (1280, 960, EVERY_RATE),
    (1280, 800, EVERY_RATE),
    (1280, 768, EVERY_RATE),
    (1280, 720, EVERY_RATE),
    (1152, 864, EVERY_RATE),
    (1024, 768, EVERY_RATE),
    (800, 600, EVERY_RATE),
];

/// A 1920 × 1080 laptop at 144 Hz whose driver adds only a few sizes.
pub const OFFER_1080P: Offer<'static> = &[
    (1920, 1080, &[144, 60]),
    (1600, 900, &[144, 60]),
    (1280, 1024, &[60]),
    (1280, 960, &[120, 60]),
    (1280, 720, &[144, 60]),
    (1024, 768, &[143, 60]),
];

/// Native, with everything at its defaults and nothing going on.
pub fn snapshot(native: (u32, u32), refresh: u32, offer: Offer) -> Snapshot {
    let native = Mode {
        width: native.0,
        height: native.1,
        refresh,
    };
    let modes = offer.iter().flat_map(|&(width, height, rates)| {
        rates.iter().map(move |&refresh| Mode {
            width,
            height,
            refresh,
        })
    });
    Snapshot {
        config: Config {
            stretch: Profile::new(1920, 1440),
            ..Config::default()
        },
        current: Some(native),
        native: Some(native),
        panel: Some(native),
        modes: modes.collect(),
        vendor: GpuVendor::Nvidia,
        stretched: false,
        switching: None,
        waiting: true,
        stretched_for: None,
        running: Vec::new(),
        trial: None,
        refused: Vec::new(),
        notice: None,
        hotkey_problem: None,
        starts_with_windows: true,
        shares_usage: Some(true),
        update: Update::Latest,
    }
}

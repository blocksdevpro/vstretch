//! Raw Windows calls that read and change the primary display.
//!
//! Everything here talks to GDI or CCD directly. Policy (which mode to apply,
//! crash recovery) lives in the parent module and in `recovery`.
//!
//! - [`adapter`]: the graphics card and the monitors behind the primary display.
//! - [`modes`]: the current mode, and every mode Windows lists.
//! - [`ccd`]: the signal on the cable and how the picture is scaled onto it.
//! - [`panel`]: works out the monitor's own size and rate from all of that.
//! - [`apply`]: changes the mode, with what each driver needs to accept it.
//! - [`mod@diagnose`]: the display part of a bug report.
//! - [`nvapi`]: NVIDIA's own functions for adding sizes.

mod adapter;
mod apply;
mod ccd;
mod diagnose;
mod modes;
pub mod nvapi;
mod panel;

use windows::Win32::{
    Devices::Display::DISPLAYCONFIG_SCALING_STRETCHED, Graphics::Gdi::DMDFO_STRETCH,
};

pub use adapter::{GpuVendor, primary_adapter};
pub use apply::apply_mode;
pub use ccd::has_bars;
pub use diagnose::diagnose;
pub use modes::{
    available_modes, current_mode, desktop_snapshot, display_identity, panel_and_selectable_modes,
    refresh_modes, saved_mode,
};
pub use panel::panel_mode;

/// Full-screen scaling, so 4:3 modes fill a 16:9 panel instead of leaving bars.
pub(super) const STRETCH_SCALING: u32 = DMDFO_STRETCH.0;

/// CCD full-screen stretched scaling (`DISPLAYCONFIG_SCALING_STRETCHED`).
pub(super) const CCD_SCALING_STRETCHED: u32 = DISPLAYCONFIG_SCALING_STRETCHED.0 as u32;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Profile,
        display::{self, Screen},
    };
    use anyhow::{Context, Result};
    use modes::{current_devmode, devmode_fixed_output};

    #[test]
    fn recovery_snapshot_identifies_the_real_primary_monitor() -> Result<()> {
        let snapshot = desktop_snapshot()?;
        assert!(!snapshot.monitor.is_empty());
        assert_eq!(snapshot.mode, current_mode()?);
        assert!(snapshot.scaling.is_none_or(|value| value <= 2));
        let saved = saved_mode()?;
        // Windows can report 0x0@0 when no explicit registry mode is stored yet.
        assert!(
            (saved.width == 0 && saved.height == 0 && saved.refresh == 0)
                || (saved.width > 0 && saved.height > 0 && saved.refresh > 0)
        );
        Ok(())
    }

    #[test]
    fn primary_adapter_and_diagnose_run_non_destructively() {
        let before = current_mode().ok();
        let report = diagnose(&Profile::new(1440, 1080), None);
        assert!(report.contains("Primary GPU"));
        assert!(report.contains("Built-in stretch presets"));
        assert_eq!(current_mode().ok(), before);
    }

    #[test]
    #[ignore = "tests 1280x960 and 1440x1080 full-screen scaling, restoring the original mode"]
    fn primary_stretch_round_trip() -> Result<()> {
        let original = current_mode()?;
        let native = Profile {
            refresh: Some(original.refresh),
            ..Profile::new(original.width, original.height)
        };
        let result = (|| -> Result<()> {
            for profile in [Profile::new(1280, 960), Profile::new(1440, 1080)] {
                let stretch = Screen::read().stretch(&profile, Some(&native));
                let applied = display::stretch(stretch)?.mode;
                anyhow::ensure!(
                    applied.matches_profile(&profile),
                    "another size was applied"
                );
                anyhow::ensure!(current_mode()? == applied, "stretch was not applied");
                anyhow::ensure!(
                    devmode_fixed_output(&current_devmode()?) == Some(STRETCH_SCALING),
                    "driver did not apply full-screen stretch scaling"
                );
                println!("Applied {} with full-screen scaling", applied.label());
                let restored = display::restore_native(original, &profile)?;
                anyhow::ensure!(restored == original, "another mode was restored");
                anyhow::ensure!(current_mode()? == original, "native was not restored");
                println!("Restored {}", original.label());
            }
            Ok(())
        })();
        // Restore even if applying or verifying either half fails.
        display::change_mode(original).context("restore original display after test")?;
        result
    }
}

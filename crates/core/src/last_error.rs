//! Keeps the last thing that went wrong, for the bug report.

use std::{
    fmt::Display,
    sync::{Mutex, PoisonError},
    time::Instant,
};

static LAST: Mutex<Option<(String, Instant)>> = Mutex::new(None);

pub(super) fn record(error: &impl Display) {
    let error = error.to_string();
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some((error, Instant::now()));
}

/// The error in full, and how many minutes ago it happened.
pub(super) fn get() -> Option<(String, u64)> {
    let last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    last.as_ref()
        .map(|(error, at)| (error.clone(), at.elapsed().as_secs() / 60))
}

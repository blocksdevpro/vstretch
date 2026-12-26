//! The time and random IDs in the forms PostHog wants.

use std::time::{SystemTime, UNIX_EPOCH};

use windows::{Win32::System::SystemInformation::GetSystemTime, core::GUID};

/// UTC, such as `2026-12-26T15:04:05.123Z`.
pub(super) fn now() -> String {
    // SAFETY: takes no arguments and returns a plain struct.
    let time = unsafe { GetSystemTime() };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        time.wYear,
        time.wMonth,
        time.wDay,
        time.wHour,
        time.wMinute,
        time.wSecond,
        time.wMilliseconds
    )
}

/// The date of [`now`]. PostHog counts days in UTC too.
pub(super) fn today() -> String {
    now()[..10].to_owned()
}

/// A random ID that says nothing about the PC or the person.
pub(super) fn random_id() -> Option<String> {
    Some(write(random()?))
}

/// An ID for one event. It starts with the time, which PostHog stores better.
pub(super) fn event_id() -> Option<String> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    Some(write(with_time(random()?, time.as_millis() as u64)))
}

/// Up to `most`, to spread what many PCs would do at the same moment.
pub(super) fn random_below(most: u64) -> u64 {
    // The lowest bits of a GUID are random.
    random().unwrap_or_default() as u64 % most.max(1)
}

fn random() -> Option<u128> {
    GUID::new().ok().map(|id| id.to_u128())
}

/// Turns a version 4 UUID into version 7: 48 bits of time, then the version.
fn with_time(random: u128, milliseconds: u64) -> u128 {
    let rest = random & ((1 << 76) - 1);
    u128::from(milliseconds) << 80 | 7 << 76 | rest
}

fn write(id: u128) -> String {
    let id = format!("{id:032x}");
    let parts = [&id[..8], &id[8..12], &id[12..16], &id[16..20], &id[20..]];
    parts.join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_ids_are_version_7_and_start_with_the_time() {
        let random = 0xffff_ffff_ffff_4abc_9def_0123_4567_89ab;
        let id = write(with_time(random, 0x0190_0000_0001));
        assert_eq!(id, "01900000-0001-7abc-9def-0123456789ab");
        let (first, second) = (event_id().unwrap(), event_id().unwrap());
        assert_ne!(first, second);
        assert_eq!(first.as_bytes()[14], b'7');
        assert!(b"89ab".contains(&first.as_bytes()[19]));
    }

    #[test]
    fn install_ids_are_random() {
        let (first, second) = (random_id().unwrap(), random_id().unwrap());
        assert_ne!(first, second);
        assert_eq!((first.len(), first.as_bytes()[14]), (36, b'4'));
    }

    #[test]
    fn the_time_is_utc_with_milliseconds() {
        let now = now();
        assert_eq!((now.len(), &now[10..11], &now[23..]), (24, "T", "Z"));
        assert!(now.starts_with(&today()));
    }
}

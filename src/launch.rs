//! What this copy of vstretch was started for.
//!
//! People just open the app. The words read here are only ones that vstretch
//! and its installer pass themselves.

use std::ffi::OsString;

use vstretch_core::display::driver;

/// Starts in the tray, with Windows or after an update.
pub const BACKGROUND: &str = "--background";
/// Added by the panic hook to [`BACKGROUND`].
pub const AFTER_CRASH: &str = "--after-crash=";

#[derive(Debug, PartialEq, Eq)]
pub enum Launch {
    /// Start, or bring up the window of the copy that already runs.
    Window,
    /// Start in the tray, or do nothing when a copy already runs. After a crash,
    /// `crashed` is the process that has to be gone first.
    Quiet { crashed: Option<u32> },
    /// The second vstretch, which tries new sizes for the first. `driver::run`
    /// reads what it should do.
    Driver(String),
}

impl Launch {
    /// Reads the arguments after the program's name. Anything unknown opens the
    /// window, so shortcuts made for older versions keep working.
    pub fn read(arguments: impl IntoIterator<Item = OsString>) -> Self {
        let words: Vec<_> = arguments
            .into_iter()
            .map(|word| word.to_string_lossy().into_owned())
            .collect();
        match &words[..] {
            [first, rest @ ..] if first == BACKGROUND => Self::Quiet {
                crashed: rest
                    .iter()
                    .find_map(|word| word.strip_prefix(AFTER_CRASH)?.parse().ok()),
            },
            [task] if task.starts_with(driver::OPTION) => {
                Self::Driver(task[driver::OPTION.len()..].into())
            }
            _ => Self::Window,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch(line: &str) -> Launch {
        Launch::read(line.split_whitespace().map(OsString::from))
    }

    #[test]
    fn only_a_background_start_is_quiet() {
        assert_eq!(launch(""), Launch::Window);
        assert_eq!(launch("--background"), Launch::Quiet { crashed: None });
    }

    #[test]
    fn a_crashed_copy_is_named_only_with_a_quiet_start() {
        let crashed = Some(4711);
        assert_eq!(
            launch("--background --after-crash=4711"),
            Launch::Quiet { crashed }
        );
        assert_eq!(launch("--after-crash=4711"), Launch::Window);
    }

    #[test]
    fn the_second_process_gets_its_task_as_it_is() {
        let task = Launch::Driver("try:1800x1440".into());
        assert_eq!(launch("--driver=try:1800x1440"), task);
    }

    #[test]
    fn options_of_older_versions_open_the_window() {
        for old in ["--tui", "--auto", "-a", "--update", "1440x1080"] {
            assert_eq!(launch(old), Launch::Window, "{old}");
        }
    }
}

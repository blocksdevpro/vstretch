//! Non-blocking background update checks and installations for the system tray.

use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use anyhow::Result;

use crate::update::{self, Release};

/// How often the running tray checks GitHub automatically in the background.
const AUTO_CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);

type WorkerResult<T> = Receiver<std::result::Result<T, String>>;

fn spawn_worker<T: Send + 'static>(
    task: impl FnOnce() -> Result<T> + Send + 'static,
) -> WorkerResult<T> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(task().map_err(|error| format!("{error:#}")));
    });
    receiver
}

/// An update outcome ready for the tray UI thread to act on.
#[derive(Debug)]
pub(super) enum UpdateNotice {
    /// A user-initiated check confirmed the current version is the latest.
    UpToDate,
    /// A user-initiated check found a newer release; prompt to install it.
    PromptInstall(Release),
    /// Installation succeeded; restore any owned mode and restart into the new binary.
    Restart,
    /// A user-initiated check or installation failed.
    Failed(String),
}

enum State {
    Idle,
    Checking {
        user_initiated: bool,
        result: WorkerResult<Option<Release>>,
    },
    Available(Release),
    Installing {
        version: String,
        result: WorkerResult<()>,
    },
    ReadyToRestart,
}

pub(super) struct TrayUpdater {
    state: State,
    last_check: Instant,
}

impl TrayUpdater {
    /// Starts with an automatic background update check.
    pub(super) fn new() -> Self {
        let now = Instant::now();
        let mut updater = Self {
            state: State::Idle,
            last_check: now,
        };
        updater.start_check(false, now, update::check);
        updater
    }

    #[cfg(test)]
    fn idle(now: Instant) -> Self {
        Self {
            state: State::Idle,
            last_check: now,
        }
    }

    pub(super) fn is_installing(&self) -> bool {
        matches!(self.state, State::Installing { .. })
    }

    pub(super) fn should_restart(&self) -> bool {
        matches!(self.state, State::ReadyToRestart)
    }

    pub(super) fn available_release(&self) -> Option<&Release> {
        match &self.state {
            State::Available(release) => Some(release),
            _ => None,
        }
    }

    pub(super) fn menu_label(&self) -> String {
        match &self.state {
            State::Idle => "Check for updates".into(),
            State::Checking { .. } => "Checking for updates…".into(),
            State::Available(release) => format!("Install update\tv{}", release.version),
            State::Installing { version, .. } => format!("Installing v{version}…"),
            State::ReadyToRestart => "Restarting to update…".into(),
        }
    }

    pub(super) fn menu_enabled(&self) -> bool {
        matches!(self.state, State::Idle | State::Available(_))
    }

    pub(super) fn tooltip_note(&self) -> Option<String> {
        match &self.state {
            State::Available(release) => Some(format!("Update v{} available", release.version)),
            State::Installing { version, .. } => Some(format!("Installing v{version}…")),
            _ => None,
        }
    }

    /// Triggers a manual check from the tray menu.
    pub(super) fn check_now(&mut self) {
        self.start_check(true, Instant::now(), update::check);
    }

    /// Starts downloading and installing `release` on a background thread.
    pub(super) fn install_release(&mut self, release: Release) {
        self.start_install(release, |r| update::install(&r));
    }

    fn start_check(
        &mut self,
        user_initiated: bool,
        now: Instant,
        check: impl FnOnce() -> Result<Option<Release>> + Send + 'static,
    ) {
        if matches!(
            self.state,
            State::Checking { .. } | State::Installing { .. } | State::ReadyToRestart
        ) {
            return;
        }
        self.last_check = now;
        self.state = State::Checking {
            user_initiated,
            result: spawn_worker(check),
        };
    }

    fn start_install(
        &mut self,
        release: Release,
        install: impl FnOnce(Release) -> Result<()> + Send + 'static,
    ) {
        if matches!(self.state, State::Installing { .. } | State::ReadyToRestart) {
            return;
        }
        let version = release.version.to_string();
        self.state = State::Installing {
            version,
            result: spawn_worker(move || install(release)),
        };
    }

    /// Polls any in-flight worker and schedules periodic background checks.
    pub(super) fn poll(&mut self) -> Option<UpdateNotice> {
        self.poll_at(Instant::now(), update::check)
    }

    fn poll_at(
        &mut self,
        now: Instant,
        auto_check: impl FnOnce() -> Result<Option<Release>> + Send + 'static,
    ) -> Option<UpdateNotice> {
        match &self.state {
            State::Idle => {
                if now.saturating_duration_since(self.last_check) >= AUTO_CHECK_INTERVAL {
                    self.start_check(false, now, auto_check);
                }
                None
            }
            State::Checking {
                user_initiated,
                result,
            } => {
                let user_initiated = *user_initiated;
                match result.try_recv() {
                    Ok(Ok(Some(release))) => {
                        self.state = State::Available(release.clone());
                        user_initiated.then_some(UpdateNotice::PromptInstall(release))
                    }
                    Ok(Ok(None)) => {
                        self.state = State::Idle;
                        user_initiated.then_some(UpdateNotice::UpToDate)
                    }
                    Ok(Err(error)) => {
                        self.state = State::Idle;
                        user_initiated.then_some(UpdateNotice::Failed(error))
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.state = State::Idle;
                        user_initiated.then_some(UpdateNotice::Failed(
                            "Update check stopped unexpectedly".into(),
                        ))
                    }
                    Err(TryRecvError::Empty) => None,
                }
            }
            State::Installing { result, .. } => match result.try_recv() {
                Ok(Ok(())) => {
                    self.state = State::ReadyToRestart;
                    Some(UpdateNotice::Restart)
                }
                Ok(Err(error)) => {
                    self.state = State::Idle;
                    Some(UpdateNotice::Failed(error))
                }
                Err(TryRecvError::Disconnected) => {
                    self.state = State::Idle;
                    Some(UpdateNotice::Failed(
                        "Update installation stopped unexpectedly".into(),
                    ))
                }
                Err(TryRecvError::Empty) => None,
            },
            State::Available(_) | State::ReadyToRestart => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;

    fn wait_notice(updater: &mut TrayUpdater, now: Instant) -> Option<UpdateNotice> {
        for _ in 0..100 {
            if let Some(notice) = updater.poll_at(now, || Ok(None)) {
                return Some(notice);
            }
            if !matches!(
                updater.state,
                State::Checking { .. } | State::Installing { .. }
            ) {
                return None;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("updater worker did not complete");
    }

    #[test]
    fn background_check_updates_menu_silently_without_popup() {
        let now = Instant::now();
        let mut updater = TrayUpdater::idle(now);
        updater.start_check(false, now, || Ok(Some(update::tests::available_release())));
        assert!(!updater.menu_enabled());
        assert_eq!(updater.menu_label(), "Checking for updates…");

        assert!(wait_notice(&mut updater, now).is_none());
        assert!(updater.menu_enabled());
        assert_eq!(updater.menu_label(), "Install update\tv9.0.0");
        assert_eq!(
            updater.tooltip_note().as_deref(),
            Some("Update v9.0.0 available")
        );
    }

    #[test]
    fn background_offline_error_stays_silent() {
        let now = Instant::now();
        let mut updater = TrayUpdater::idle(now);
        updater.start_check(false, now, || bail!("offline"));
        assert!(wait_notice(&mut updater, now).is_none());
        assert!(updater.menu_enabled());
        assert_eq!(updater.menu_label(), "Check for updates");
    }

    #[test]
    fn manual_check_reports_up_to_date_prompt_and_errors() {
        let now = Instant::now();
        let mut updater = TrayUpdater::idle(now);

        updater.start_check(true, now, || Ok(None));
        assert!(matches!(
            wait_notice(&mut updater, now),
            Some(UpdateNotice::UpToDate)
        ));

        updater.start_check(true, now, || bail!("network down"));
        assert!(matches!(
            wait_notice(&mut updater, now),
            Some(UpdateNotice::Failed(msg)) if msg.contains("network down")
        ));

        updater.start_check(true, now, || Ok(Some(update::tests::available_release())));
        assert!(matches!(
            wait_notice(&mut updater, now),
            Some(UpdateNotice::PromptInstall(rel)) if rel.version.to_string() == "9.0.0"
        ));
    }

    #[test]
    fn install_transitions_to_restart_and_periodic_auto_check_runs() {
        let now = Instant::now();
        let mut updater = TrayUpdater::idle(now);

        // Before 1 hour: stays Idle.
        assert!(
            updater
                .poll_at(now + Duration::from_secs(60), || Ok(None))
                .is_none()
        );
        assert_eq!(updater.menu_label(), "Check for updates");

        // After 1 hour: starts a background check automatically.
        let later = now + AUTO_CHECK_INTERVAL;
        assert!(
            updater
                .poll_at(later, || Ok(Some(update::tests::available_release())))
                .is_none()
        );
        assert!(wait_notice(&mut updater, later).is_none());
        let release = updater.available_release().unwrap().clone();

        updater.start_install(release, |_| Ok(()));
        assert!(updater.is_installing());
        assert!(!updater.menu_enabled());
        assert!(matches!(
            wait_notice(&mut updater, later),
            Some(UpdateNotice::Restart)
        ));
        assert!(updater.should_restart());
    }
}

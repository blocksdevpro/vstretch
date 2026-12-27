//! Anonymous usage data for PostHog, unless the person turned it off.
//!
//! - [`event`]: what can be reported, and nothing else.
//! - [`crash`]: where vstretch crashed last time.
//! - [`posthog`]: one request with a few events.
//!
//! [`Analytics`] keeps events in `usage.json`, next to the settings, until
//! PostHog has them. Quitting never waits for the network that way, and people
//! can read what is about to be sent. It has no clock or thread of its own: the
//! engine says what time it is and carries requests out in the background.

mod clock;
mod crash;
mod event;
mod posthog;

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use windows::Win32::Globalization::{GetUserDefaultGeoName, GetUserDefaultLocaleName};

use crash::Crash;
pub use crash::note_crash;
pub(crate) use event::{Cause, Event};
pub(crate) use posthog::{Answer, Request};

use crate::{
    VERSION,
    display::{GpuVendor, Mode},
    last_error,
    platform::WindowsVersion,
};

/// Set by build.rs, and only used by release builds. Without it nothing is
/// written or sent, and the window has no switch for it.
pub(crate) const KEY: Option<&str> = if cfg!(debug_assertions) {
    None
} else {
    match option_env!("VSTRETCH_VALIDATED_POSTHOG_KEY") {
        Some(key) if !key.is_empty() => Some(key),
        _ => None,
    }
};

const FILE: &str = "usage.json";
/// Things tend to happen together: a game opens and the screen stretches.
const COLLECT: Duration = Duration::from_secs(30);
const NEXT_BATCH: Duration = Duration::from_secs(2);
const FIRST_RETRY: Duration = Duration::from_secs(60);
const LONGEST_RETRY: Duration = Duration::from_secs(60 * 60);
/// How often to look whether another day began.
const LOOK_AT_DATE: Duration = Duration::from_secs(60 * 60);
/// Events in one request.
const BATCH: usize = 50;
/// Events kept while there is no network. The oldest go first.
const KEPT: usize = 200;
/// Nobody does this much by hand. A mistake in vstretch could.
const PER_DAY: usize = 300;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Saved {
    /// Random, made on this PC, and gone when sharing is turned off.
    id: String,
    /// The vstretch that ran last.
    version: String,
    /// The last day that [`Event::Day`] was reported for.
    day: String,
    /// Exactly what will be sent.
    waiting: Vec<Value>,
}

/// The same request until PostHog has answered it.
struct Batch {
    id: String,
    attempt: u32,
    created_at: String,
    /// Which of [`Saved::waiting`] it carries.
    events: Vec<String>,
}

impl Batch {
    fn carries(&self, event: &Value) -> bool {
        self.events.contains(&id_of(event))
    }
}

/// What goes with every event about the display.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Monitor {
    pub(crate) vendor: GpuVendor,
    pub(crate) native: Option<Mode>,
}

pub(crate) struct Analytics {
    key: Option<&'static str>,
    file: PathBuf,
    /// `None` while nothing may be collected.
    saved: Option<Saved>,
    is_changed: bool,
    /// Without a file every start would look like another PC, so nothing is
    /// sent until writing it works.
    is_stored: bool,
    /// When to write the file again after it didn't work.
    save_at: Option<Instant>,
    failed_saves: u32,
    /// The same for every event.
    pc: Value,
    look_at_date: Instant,
    send_at: Option<Instant>,
    batch: Option<Batch>,
    is_sending: bool,
    failures: u32,
    today: usize,
}

impl Analytics {
    /// Also returns what this start has to report: a new installation, another
    /// version, or a crash. `had_settings` is false on the first start ever.
    pub(crate) fn open(
        key: Option<&'static str>,
        folder: &Path,
        may_share: bool,
        had_settings: bool,
        now: Instant,
    ) -> (Self, Vec<Event>) {
        let mut analytics = Self {
            key,
            file: folder.join(FILE),
            saved: None,
            is_changed: false,
            is_stored: false,
            save_at: None,
            failed_saves: 0,
            pc: json!({}),
            look_at_date: now,
            send_at: None,
            batch: None,
            is_sending: false,
            failures: 0,
            today: 0,
        };
        crash::allow(key.is_some() && may_share);
        // Another build with a key may have left these files, and still need them.
        if key.is_none() {
            return (analytics, Vec::new());
        }
        let crash = Crash::take(folder);
        if !may_share {
            analytics.forget();
            return (analytics, Vec::new());
        }
        let last = analytics.read();
        let mut events = Vec::new();
        match &last {
            None if !had_settings => events.push(Event::Installed),
            // Versions before 2.0 had settings and nothing to report.
            None => events.push(Event::Updated { from: "1.x".into() }),
            Some(last) if last.version != VERSION => events.push(Event::Updated {
                from: last.version.clone(),
            }),
            Some(_) => {}
        }
        events.extend(crash.map(Event::Crashed));
        analytics.begin(last, now);
        (analytics, events)
    }

    fn read(&self) -> Option<Saved> {
        serde_json::from_slice(&fs::read(&self.file).ok()?).ok()
    }

    fn begin(&mut self, last: Option<Saved>, now: Instant) {
        self.pc = about_this_pc();
        self.saved = last.or_else(|| {
            Some(Saved {
                id: clock::random_id()?,
                version: String::new(),
                day: String::new(),
                waiting: Vec::new(),
            })
        });
        if let Some(saved) = &mut self.saved {
            saved.version = VERSION.into();
            self.is_changed = true;
            self.look_at_date = now;
            self.send_at = (!saved.waiting.is_empty()).then(|| now + COLLECT);
        }
    }

    /// Everything that was collected goes away, and so does the ID.
    fn forget(&mut self) {
        self.saved = None;
        self.is_changed = false;
        self.is_stored = false;
        self.save_at = None;
        self.failed_saves = 0;
        self.send_at = None;
        self.batch = None;
        self.failures = 0;
        if let Err(error) = fs::remove_file(&self.file)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            last_error::record(&format!("deleting {FILE}: {error}"));
        }
    }

    /// Follows the switch in the window. Call it before collecting anything.
    pub(crate) fn allow(&mut self, may_share: bool, now: Instant) {
        let may_share = may_share && self.key.is_some();
        crash::allow(may_share);
        match (may_share, self.saved.is_some()) {
            (true, false) => self.begin(None, now),
            (false, true) => self.forget(),
            _ => {}
        }
    }

    /// True once for every day.
    pub(crate) fn is_new_day(&mut self, now: Instant) -> bool {
        let Some(saved) = &mut self.saved else {
            return false;
        };
        if now < self.look_at_date {
            return false;
        }
        self.look_at_date = now + LOOK_AT_DATE;
        let day = clock::today();
        if saved.day == day {
            return false;
        }
        saved.day = day;
        self.is_changed = true;
        self.today = 0;
        true
    }

    pub(crate) fn collect(&mut self, event: &Event, monitor: Monitor, now: Instant) {
        let Some(saved) = &mut self.saved else { return };
        if self.today >= PER_DAY {
            return;
        }
        let Some(id) = clock::event_id() else { return };
        let mut properties = self.pc.clone();
        merge(&mut properties, about(monitor));
        merge(&mut properties, event.properties());
        saved.waiting.push(json!({
            "event": event.name(),
            "uuid": id,
            "distinct_id": saved.id,
            "timestamp": clock::now(),
            // Anonymous: PostHog makes no profile of this PC.
            "options": { "process_person_profile": false },
            "properties": properties,
        }));
        let too_many = saved.waiting.len().saturating_sub(KEPT);
        saved.waiting.drain(..too_many);
        self.is_changed = true;
        self.today += 1;
        self.send_at.get_or_insert(now + COLLECT);
    }

    /// Writes down what was collected, and returns a request once it is due.
    /// Its answer goes to [`Analytics::answered`].
    pub(crate) fn save_and_send(&mut self, now: Instant) -> Option<Request> {
        if self.save_at.is_none_or(|due| now >= due) {
            self.save(now);
        }
        if !self.is_stored || self.is_sending || self.send_at.is_none_or(|due| now < due) {
            return None;
        }
        self.send_at = None;
        let saved = self.saved.as_ref()?;
        // Too many new events may have pushed out all that it was made for.
        let is_left = |event| (self.batch.as_ref()).is_some_and(|batch| batch.carries(event));
        if !saved.waiting.iter().any(is_left) {
            self.batch = None;
        }
        if self.batch.is_none() {
            let events: Vec<_> = saved.waiting.iter().take(BATCH).map(id_of).collect();
            if events.is_empty() {
                return None;
            }
            self.batch = Some(Batch {
                id: clock::random_id()?,
                attempt: 0,
                created_at: clock::now(),
                events,
            });
        }
        let batch = self.batch.as_mut()?;
        batch.attempt += 1;
        self.is_sending = true;
        Some(Request {
            key: self.key?.into(),
            id: batch.id.clone(),
            attempt: batch.attempt,
            created_at: batch.created_at.clone(),
            events: saved
                .waiting
                .iter()
                .filter(|event| batch.carries(event))
                .cloned()
                .collect(),
        })
    }

    /// `Err` means that PostHog couldn't be reached.
    pub(crate) fn answered(&mut self, answer: Result<Answer>, now: Instant) {
        self.is_sending = false;
        // Sharing was turned off meanwhile.
        let (Some(saved), Some(batch)) = (&mut self.saved, &mut self.batch) else {
            return;
        };
        let again = match answer {
            Ok(Answer::Read { again }) => again,
            Ok(Answer::Refused(status)) => {
                last_error::record(&format!("PostHog refused usage data: {status}"));
                Vec::new()
            }
            Ok(Answer::Later(status)) => {
                if status == 429 {
                    // Too many requests. Asking soon would only add to them.
                    self.failures = 10;
                }
                batch.events.clone()
            }
            // Being offline is nothing to write in a bug report.
            Err(_) => batch.events.clone(),
        };
        let before = saved.waiting.len();
        saved.waiting.retain(|event| {
            let id = id_of(event);
            !batch.events.contains(&id) || again.contains(&id)
        });
        self.is_changed |= saved.waiting.len() != before;
        // Too many new events may have pushed out some of these.
        batch.events = saved
            .waiting
            .iter()
            .map(id_of)
            .filter(|id| again.contains(id))
            .collect();
        if batch.events.is_empty() {
            self.batch = None;
            self.failures = 0;
            self.send_at = (!saved.waiting.is_empty()).then(|| now + NEXT_BATCH);
        } else {
            self.send_at = Some(now + retry_after(self.failures));
            self.failures += 1;
        }
    }

    pub(crate) fn next_due(&self) -> Option<Instant> {
        self.saved.as_ref()?;
        let send_at = self.send_at.filter(|_| self.is_stored && !self.is_sending);
        let save_at = self.save_at.filter(|_| self.is_changed);
        let all = [send_at, save_at, Some(self.look_at_date)];
        all.into_iter().flatten().min()
    }

    /// Writes down what was collected, if there is anything new. After an error
    /// it stays new, and [`Analytics::next_due`] says when to try again.
    pub(crate) fn save(&mut self, now: Instant) {
        if !self.is_changed {
            return;
        }
        self.is_stored = self.write().is_ok();
        self.is_changed = !self.is_stored;
        if self.is_stored {
            self.save_at = None;
            self.failed_saves = 0;
        } else {
            self.save_at = Some(now + retry_after(self.failed_saves));
            self.failed_saves += 1;
        }
    }

    /// Complete or not at all: a PC can go off at any moment.
    fn write(&self) -> Result<()> {
        let Some(saved) = &self.saved else {
            return Ok(());
        };
        let folder = self.file.parent().context("no folder for usage data")?;
        fs::create_dir_all(folder)?;
        let mut file = tempfile::Builder::new()
            .prefix(".vstretch-usage-")
            .tempfile_in(folder)?;
        file.write_all(&serde_json::to_vec_pretty(saved)?)?;
        file.as_file().sync_all()?;
        file.into_temp_path().persist(&self.file)?;
        Ok(())
    }
}

/// Doubles every time, plus up to a quarter so that PCs don't all come back at
/// the same moment.
fn retry_after(failures: u32) -> Duration {
    let wait = (FIRST_RETRY * 2u32.pow(failures.min(10))).min(LONGEST_RETRY);
    wait + Duration::from_millis(clock::random_below(wait.as_millis() as u64 / 4))
}

fn id_of(event: &Value) -> String {
    event["uuid"].as_str().unwrap_or_default().to_owned()
}

fn merge(properties: &mut Value, more: Value) {
    if let (Value::Object(properties), Value::Object(more)) = (properties, more) {
        properties.extend(more);
    }
}

fn about(monitor: Monitor) -> Value {
    json!({
        "gpu_brand": monitor.vendor.label(),
        "native_size": monitor.native.map(|mode| event::plain(mode.size())),
        "native_refresh_rate": monitor.native.map(|mode| mode.refresh.to_string()),
    })
}

fn about_this_pc() -> Value {
    let mut language = [0u16; 85];
    // SAFETY: the buffer is writable for as long as the call takes.
    let written = unsafe { GetUserDefaultLocaleName(&mut language) };
    let language = text(&language, written);
    let mut country = [0u16; 16];
    // SAFETY: as above.
    let written = unsafe { GetUserDefaultGeoName(&mut country) };
    let country = text(&country, written);
    let windows = WindowsVersion::read();
    json!({
        "$app_version": VERSION,
        "$os": "Windows",
        "$os_version": windows.build,
        "windows_release": windows.release,
        // From the settings of Windows, so nobody has to look up an address.
        "country_code": country,
        "language_code": language,
        "$geoip_disable": true,
    })
}

/// What a call wrote, without the nul at its end. `None` if it failed.
fn text(buffer: &[u16], written: i32) -> Option<String> {
    let length = usize::try_from(written).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(buffer.get(..length)?))
}

#[cfg(test)]
mod tests;

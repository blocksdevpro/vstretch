//! What is kept, what is sent, and what happens when it doesn't arrive.

use super::*;
use crate::engine::Control;

const TEST_KEY: Option<&str> = Some("phc_test");
const MONITOR: Monitor = Monitor {
    vendor: GpuVendor::Nvidia,
    native: Some(Mode {
        width: 2560,
        height: 1440,
        refresh: 180,
    }),
};
const HOUR: Duration = Duration::from_secs(60 * 60);

struct Pc {
    folder: tempfile::TempDir,
    now: Instant,
}

impl Pc {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
            now: Instant::now(),
        }
    }

    fn start(&self, may_share: bool, had_settings: bool) -> (Analytics, Vec<Event>) {
        Analytics::open(
            TEST_KEY,
            self.folder.path(),
            may_share,
            had_settings,
            self.now,
        )
    }

    fn files(&self) -> usize {
        fs::read_dir(self.folder.path()).unwrap().count()
    }

    fn stored(&self) -> Option<Saved> {
        serde_json::from_slice(&fs::read(self.folder.path().join(FILE)).ok()?).ok()
    }

    /// Lets time pass until the next request is due.
    fn request(&mut self, analytics: &mut Analytics) -> Request {
        self.now += LONGEST_RETRY * 2;
        analytics.save_and_send(self.now).expect("nothing to send")
    }
}

fn names(request: &Request) -> Vec<&str> {
    request
        .events
        .iter()
        .map(|event| event["event"].as_str().unwrap())
        .collect()
}

#[test]
fn every_start_reports_what_is_new_about_it() {
    let pc = Pc::new();
    let (mut analytics, news) = pc.start(true, false);
    assert_eq!(news, [Event::Installed]);
    analytics.save_and_send(pc.now);
    let id = pc.stored().unwrap().id;
    let (_, news) = pc.start(true, true);
    assert_eq!(news, []);
    assert_eq!(pc.stored().unwrap().id, id, "still the same PC");

    // As an older version left it.
    let mut saved = pc.stored().unwrap();
    saved.version = "1.9.0".into();
    fs::write(
        pc.folder.path().join(FILE),
        serde_json::to_vec(&saved).unwrap(),
    )
    .unwrap();
    let from = "1.9.0".to_owned();
    assert_eq!(pc.start(true, true).1, [Event::Updated { from }]);

    // Settings from before there was any of this.
    let from = "1.x".to_owned();
    assert_eq!(Pc::new().start(true, true).1, [Event::Updated { from }]);
}

#[test]
fn an_event_says_only_what_it_should() {
    let mut pc = Pc::new();
    let (mut analytics, _) = pc.start(true, true);
    let stretched = Event::Stretched {
        by: Cause::By(Control::Hotkey),
        size: crate::display::Size::new(1920, 1440),
        refresh: 180,
        game: None,
        took: Duration::from_millis(420),
    };
    analytics.collect(&stretched, MONITOR, pc.now);
    assert_eq!(analytics.save_and_send(pc.now), None, "waits for more");
    let request = pc.request(&mut analytics);
    let [event] = &request.events[..] else {
        panic!("{:?}", request.events)
    };
    assert_eq!(event["event"], "display:stretch_start");
    assert_eq!(event["distinct_id"], pc.stored().unwrap().id);
    assert_eq!(event["options"]["process_person_profile"], false);
    let properties = event["properties"].as_object().unwrap();
    let mut keys: Vec<_> = properties.keys().map(String::as_str).collect();
    keys.sort_unstable();
    // Adding one here means telling people about it in README.md.
    assert_eq!(
        keys,
        [
            "$app_version",
            "$geoip_disable",
            "$os",
            "$os_version",
            "country_code",
            "game_name",
            "gpu_brand",
            "language_code",
            "native_refresh_rate",
            "native_size",
            "stretch_refresh_rate",
            "stretch_size",
            "switch_duration_ms",
            "trigger_name",
            "windows_release",
        ]
    );
    assert_eq!(properties["trigger_name"], "hotkey");
    assert_eq!(properties["stretch_size"], "1920x1440");
    assert_eq!(properties["gpu_brand"], "NVIDIA");
    // The whole value: a short name can be a part of any other word.
    for name in ["USERNAME", "COMPUTERNAME"] {
        if let Ok(name) = std::env::var(name) {
            assert!(!properties.values().any(|value| *value == *name));
        }
    }
}

#[test]
fn off_means_nothing_is_kept_or_sent() {
    let mut pc = Pc::new();
    let (mut analytics, news) = pc.start(false, false);
    assert_eq!(news, []);
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    assert!(!analytics.is_new_day(pc.now));
    assert_eq!(analytics.save_and_send(pc.now), None);
    assert_eq!((analytics.next_due(), pc.files()), (None, 0));

    // On, and off again while a request is on its way.
    analytics.allow(true, pc.now);
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    let first = pc.request(&mut analytics);
    analytics.allow(false, pc.now);
    assert_eq!(pc.files(), 0);
    analytics.answered(Ok(Answer::Later(503)), pc.now);
    assert_eq!(analytics.next_due(), None);

    // Coming back is a new ID, and not a new installation.
    analytics.allow(true, pc.now);
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    let second = pc.request(&mut analytics);
    assert_eq!(names(&second), ["settings:window_open"]);
    assert_ne!(
        first.events[0]["distinct_id"],
        second.events[0]["distinct_id"]
    );

    // Turned off in the file while vstretch wasn't running.
    pc.start(false, true);
    assert_eq!(pc.files(), 0);
    // Also a file that can't be read any more, and the last crash.
    for file in [FILE, "crash.json"] {
        fs::write(pc.folder.path().join(file), "{").unwrap();
    }
    pc.start(false, true);
    assert_eq!(pc.files(), 0);
}

#[test]
fn a_build_without_a_key_touches_nothing() {
    let pc = Pc::new();
    for file in [FILE, "crash.json"] {
        fs::write(pc.folder.path().join(file), "{}").unwrap();
    }
    for may_share in [true, false] {
        let (mut analytics, news) =
            Analytics::open(None, pc.folder.path(), may_share, false, pc.now);
        analytics.allow(true, pc.now);
        analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
        assert_eq!(analytics.save_and_send(pc.now), None);
        assert_eq!((news, analytics.next_due()), (Vec::new(), None));
        assert_eq!(pc.files(), 2);
    }
}

#[test]
fn a_file_that_could_not_be_written_is_tried_again_by_itself() {
    let mut pc = Pc::new();
    let (mut analytics, _) = pc.start(true, false);
    assert!(analytics.is_new_day(pc.now), "or that would be due first");
    let file = pc.folder.path().join(FILE);
    fs::create_dir(&file).unwrap();
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    analytics.save_and_send(pc.now);
    let first = analytics.next_due().unwrap();
    assert!(first >= pc.now + FIRST_RETRY);
    analytics.save_and_send(first);
    let second = analytics.next_due().unwrap();
    assert!(second >= first + 2 * FIRST_RETRY, "less and less often");
    fs::remove_dir(&file).unwrap();
    // Nothing new happened, and it is written all the same.
    pc.now = second;
    analytics.save_and_send(pc.now);
    assert_eq!(pc.stored().unwrap().waiting.len(), 1);
    assert_eq!(analytics.save_at, None);

    // Quitting doesn't wait for the next try.
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    analytics.save(pc.now);
    fs::remove_dir(&file).unwrap();
    analytics.save(pc.now);
    assert_eq!(pc.stored().unwrap().waiting.len(), 2);
}

#[test]
fn a_batch_that_was_pushed_out_is_not_sent_empty() {
    let mut pc = Pc::new();
    let (mut analytics, _) = pc.start(true, true);
    analytics.collect(&Event::Installed, MONITOR, pc.now);
    let first = pc.request(&mut analytics);
    analytics.answered(Err(anyhow::anyhow!("offline")), pc.now);
    for _ in 0..KEPT {
        analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    }
    let second = pc.request(&mut analytics);
    assert_eq!(names(&second), ["settings:window_open"; BATCH]);
    assert_eq!(second.attempt, 1);
    assert_ne!(second.id, first.id);
}

#[test]
fn a_failed_request_is_tried_again_and_again_but_never_twice_at_once() {
    let mut pc = Pc::new();
    let (mut analytics, _) = pc.start(true, true);
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    let first = pc.request(&mut analytics);
    // Something new while it is on its way.
    analytics.collect(&Event::Installed, MONITOR, pc.now);
    assert_eq!(analytics.save_and_send(pc.now + HOUR), None);
    analytics.answered(Err(anyhow::anyhow!("offline")), pc.now);
    assert!(analytics.is_new_day(pc.now), "or that would be due first");
    let due = analytics.next_due().unwrap();
    assert!(due >= pc.now + FIRST_RETRY && due <= pc.now + FIRST_RETRY * 5 / 4);
    assert_eq!(analytics.save_and_send(pc.now), None, "not so soon");

    let second = pc.request(&mut analytics);
    assert_eq!((first.attempt, second.attempt), (1, 2));
    assert_eq!((&first.id, &first.events), (&second.id, &second.events));
    analytics.answered(Ok(Answer::Read { again: Vec::new() }), pc.now);
    let third = pc.request(&mut analytics);
    assert_eq!(names(&third), ["app:install"]);
    assert_eq!(third.attempt, 1);
    assert_ne!(third.id, first.id);
    analytics.answered(Ok(Answer::Refused(400)), pc.now);
    pc.now += HOUR;
    assert_eq!(analytics.save_and_send(pc.now), None);
    assert_eq!(pc.stored().unwrap().waiting, Vec::<Value>::new());
}

#[test]
fn only_the_events_that_failed_go_again() {
    let mut pc = Pc::new();
    let (mut analytics, _) = pc.start(true, true);
    for event in [Event::Installed, Event::WindowOpened] {
        analytics.collect(&event, MONITOR, pc.now);
    }
    let first = pc.request(&mut analytics);
    let again = vec![id_of(&first.events[1])];
    analytics.answered(Ok(Answer::Read { again }), pc.now);
    let second = pc.request(&mut analytics);
    assert_eq!(second.events, first.events[1..]);
    assert_eq!((&second.id, second.attempt), (&first.id, 2));
}

#[test]
fn what_was_not_sent_waits_for_the_next_start() {
    let mut pc = Pc::new();
    let (mut analytics, _) = pc.start(true, true);
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    analytics.save_and_send(pc.now);
    drop(analytics);
    let (mut analytics, _) = pc.start(true, true);
    assert_eq!(names(&pc.request(&mut analytics)), ["settings:window_open"]);
}

#[test]
fn nothing_is_sent_while_the_id_cannot_be_kept() {
    let mut pc = Pc::new();
    let (mut analytics, _) = pc.start(true, false);
    // A folder in its place can't be replaced by a file.
    let file = pc.folder.path().join(FILE);
    fs::create_dir(&file).unwrap();
    analytics.collect(&Event::Installed, MONITOR, pc.now);
    pc.now += HOUR;
    assert_eq!(analytics.save_and_send(pc.now), None);
    assert!(analytics.is_new_day(pc.now));
    let due = analytics.next_due().unwrap();
    assert!(due > pc.now, "or the engine would never sleep");
    fs::remove_dir(&file).unwrap();
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    assert_eq!(pc.request(&mut analytics).events.len(), 2);
}

#[test]
fn a_day_is_reported_once_and_has_a_limit() {
    let mut pc = Pc::new();
    let (mut analytics, _) = pc.start(true, true);
    assert!(analytics.is_new_day(pc.now));
    assert!(!analytics.is_new_day(pc.now));
    assert_eq!(analytics.next_due(), Some(pc.now + LOOK_AT_DATE));
    pc.now += HOUR;
    assert!(!analytics.is_new_day(pc.now), "still the same date");
    // Another start on the same day.
    analytics.save_and_send(pc.now);
    let (mut analytics, _) = pc.start(true, true);
    assert!(!analytics.is_new_day(pc.now));
    // Yesterday, as far as the file knows.
    analytics.saved.as_mut().unwrap().day = "2026-01-01".into();
    pc.now += HOUR;
    assert!(analytics.is_new_day(pc.now));

    for _ in 0..2 * PER_DAY {
        analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    }
    assert_eq!(analytics.today, PER_DAY);
    assert_eq!(pc.request(&mut analytics).events.len(), BATCH);
    assert_eq!(pc.stored().unwrap().waiting.len(), KEPT);
}

#[test]
fn waiting_gets_longer_up_to_an_hour() {
    for (failures, seconds) in [(0, 60), (1, 120), (3, 480), (6, 3600), (40, 3600)] {
        let wait = retry_after(failures);
        let shortest = Duration::from_secs(seconds);
        assert!(wait >= shortest && wait <= shortest * 5 / 4, "{wait:?}");
    }
}

/// Sends one real request. PostHog says "ok" to a key without a project and
/// stores nothing, so the default key is safe. `VSTRETCH_POSTHOG_TEST_KEY` can
/// name a real one, to see the event arrive.
#[test]
#[ignore = "sends an event to PostHog"]
fn posthog_takes_what_vstretch_sends() {
    let mut pc = Pc::new();
    let key = std::env::var("VSTRETCH_POSTHOG_TEST_KEY");
    let key: &'static str = key.unwrap_or("phc_noproject000".into()).leak();
    let (mut analytics, news) = Analytics::open(Some(key), pc.folder.path(), true, false, pc.now);
    for event in &news {
        analytics.collect(event, MONITOR, pc.now);
    }
    analytics.collect(&Event::WindowOpened, MONITOR, pc.now);
    let mut request = pc.request(&mut analytics);
    for event in &mut request.events {
        event["event"] = "test:delivery_check".into();
    }
    let answer = request.send().unwrap();
    assert_eq!(answer, Answer::Read { again: Vec::new() });
    println!("sent as {}", request.events[0]["distinct_id"]);
}

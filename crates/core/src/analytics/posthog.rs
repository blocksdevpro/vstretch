//! PostHog's capture API, version 1.
//!
//! <https://posthog.com/docs/api/capture-v1>

use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};

use super::clock;
use crate::{VERSION, https};

const ADDRESS: &str = "https://us.i.posthog.com/i/v1/analytics/events";
/// An answer is a few lines for every event.
const LONGEST_ANSWER: u64 = 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(15);

/// Some events on their way. Sending them again keeps the ID, so that PostHog
/// can tell a second try from a second batch.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Request {
    pub(super) key: String,
    pub(super) id: String,
    /// Starts at 1.
    pub(super) attempt: u32,
    pub(super) created_at: String,
    pub(super) events: Vec<Value>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    /// Done, apart from the events with these IDs.
    Read { again: Vec<String> },
    /// Trying again wouldn't help.
    Refused(u32),
    /// A temporary problem.
    Later(u32),
}

impl Request {
    /// Takes as long as the network does.
    pub(crate) fn send(&self) -> Result<Answer> {
        let headers = [
            format!("Authorization: Bearer {}", self.key),
            "Content-Type: application/json".into(),
            format!("PostHog-Sdk-Info: vstretch/{VERSION}"),
            format!("PostHog-Request-Id: {}", self.id),
            format!("PostHog-Attempt: {}", self.attempt),
            format!("PostHog-Request-Timestamp: {}", clock::now()),
        ];
        let body = json!({ "created_at": self.created_at, "batch": self.events }).to_string();
        let (status, answer) = https::post(
            ADDRESS,
            &headers.join("\r\n"),
            body.as_bytes(),
            LONGEST_ANSWER,
            PATIENCE,
        )?;
        Ok(read(status, &answer))
    }
}

fn read(status: u32, answer: &[u8]) -> Answer {
    match status {
        200 => {}
        404 | 408 | 429 | 500..=599 => return Answer::Later(status),
        _ => return Answer::Refused(status),
    }
    let answer: Value = serde_json::from_slice(answer).unwrap_or_default();
    // Without results it wasn't PostHog that answered.
    let Some(results) = answer["results"].as_object() else {
        return Answer::Refused(status);
    };
    let again = results
        .iter()
        .filter(|(_, result)| result["result"] == "retry")
        .map(|(id, _)| id.clone())
        .collect();
    Answer::Read { again }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_still_arrive_is_sent_again() {
        let answer = br#"{"results": {
            "a": {"result": "ok"},
            "b": {"result": "retry", "details": "not_persisted"},
            "c": {"result": "drop", "details": "event_too_big"},
            "d": {"result": "something new"}
        }}"#;
        let again = vec!["b".to_owned()];
        assert_eq!(read(200, answer), Answer::Read { again });
        for busy in [500, 503, 520, 599] {
            assert_eq!(read(busy, b"busy"), Answer::Later(busy));
        }
        assert_eq!(read(429, b""), Answer::Later(429));
        assert_eq!(read(401, b"{}"), Answer::Refused(401));
        // A login page of a hotel's Wi-Fi, for example.
        assert_eq!(read(200, b"<html>"), Answer::Refused(200));
    }
}

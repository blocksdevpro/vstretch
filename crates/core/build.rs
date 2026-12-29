//! Hands the PostHog project key to release builds.
//!
//! The key isn't in the repository, so a build made without it, such as a
//! contributor's, has no analytics at all.

use std::env;

const KEY: &str = "VSTRETCH_POSTHOG_KEY";
/// What the code reads. Another name, so a key that was never checked here, or an
/// empty one, can't get in through the environment.
const VALIDATED: &str = "VSTRETCH_VALIDATED_POSTHOG_KEY";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed={KEY}");
    let key = env::var(KEY).unwrap_or_default();
    let key = key.trim();
    if key.is_empty() {
        if env::var("PROFILE").is_ok_and(|profile| profile == "release") {
            println!("cargo:warning=built without {KEY}: this build never sends usage data");
        }
        return;
    }
    // A personal key (phx_) can read and change the whole PostHog account, and
    // everyone who downloads the app can read what is built into it.
    let is_public = key
        .strip_prefix("phc_")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric()));
    assert!(is_public, "{KEY} must be a PostHog project key (phc_…)");
    println!("cargo:rustc-env={VALIDATED}={key}");
}

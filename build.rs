//! Puts the icons and the version into the executable.
//!
//! The Windows manifest (sharp text on every screen, current menus and dialogs)
//! comes with GPUI and is not repeated here: two would not link.

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let version = |part: &str| env::var(format!("CARGO_PKG_VERSION{part}")).unwrap_or_default();
    embed_resource::compile(
        "assets/vstretch.rc",
        [
            format!("VERSION=\"{}\"", version("")),
            format!("VERSION_MAJOR={}", version("_MAJOR")),
            format!("VERSION_MINOR={}", version("_MINOR")),
            format!("VERSION_PATCH={}", version("_PATCH")),
        ],
    )
    .manifest_optional()
    .unwrap();
}

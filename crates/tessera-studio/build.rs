//! macOS: run outside a bundle, the program takes its resources from the folder it stands in. The
//! system's panels offer the languages found there: an empty `<lang>.lproj` for each of ours, else
//! they are in English whatever the user's language. The `.app` says the same in its Info.plist.

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    // OUT_DIR is somewhere under <profile>/build, at a depth Cargo changes: the binaries are in <profile>
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let Some(profile) = out.ancestors().find(|d| d.file_name().is_some_and(|n| n == "build")).and_then(|d| d.parent()) else { return };
    for lang in ["en", "fr"] {
        let folder = profile.join(format!("{lang}.lproj"));
        if let Err(e) = std::fs::create_dir_all(&folder) {
            println!("cargo:warning=cannot create {}: {e}", folder.display());
        }
        // made again if someone removes it
        println!("cargo:rerun-if-changed={}", folder.display());
    }
}

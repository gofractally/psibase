//! Tells the tests whether Home's web Settings is in this tree.
//!
//! The terminal's Settings has the web's sections, in the web's order and
//! words. The web's list is TypeScript (`SECTIONS` in Home's
//! `ui/src/settings/settings.ts`), so a test reads that file and compares
//! (`src/settings/tests.rs`). Where the file is not in the tree the test
//! cannot run, and it must SAY so (shown as ignored, with the reason)
//! instead of passing: that needs to be known when the tests are built.

use std::path::Path;

const WEB: &str = "../../packages/user/Home/ui/src/settings/settings.ts";

fn main() {
    println!("cargo:rustc-check-cfg=cfg(web_settings_in_tree)");
    let web = Path::new(env!("CARGO_MANIFEST_DIR")).join(WEB);
    if web.is_file() {
        println!("cargo:rustc-cfg=web_settings_in_tree");
        println!("cargo:rerun-if-changed={}", web.display());
        return;
    }
    // (Not there yet: look again when the nearest directory that IS there changes.)
    let mut near = web.as_path();
    while let Some(up) = near.parent() {
        near = up;
        if near.is_dir() {
            break;
        }
    }
    println!("cargo:rerun-if-changed={}", near.display());
}

use std::process::Command;

// Asking for this package by name must not fail when warnings are denied.
// Needs Cargo 1.100 or later, the first to report unused dependencies.
#[test]
fn check_by_name_with_warnings_denied() {
    let output = Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["check", "--all-targets", "-p", env!("CARGO_PKG_NAME")])
        .args(["--config", "build.warnings=\"deny\""])
        .args(["--target-dir", env!("CARGO_TARGET_TMPDIR")])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

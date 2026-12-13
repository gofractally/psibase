// The service is built in one of several shapes of its tables, which are
// the releases of one service over time (src/lib.rs). RETIRE_SHAPE picks
// the shape; without it the service is the release that retired a table.
fn main() {
    println!("cargo:rerun-if-env-changed=RETIRE_SHAPE");
    let shape = std::env::var("RETIRE_SHAPE").unwrap_or_else(|_| "2".into());
    assert!(
        matches!(shape.as_str(), "1" | "2" | "3" | "4" | "5"),
        "RETIRE_SHAPE is 1 to 5"
    );
    println!("cargo:rustc-env=RETIRE_TEST_SHAPE={shape}");
}

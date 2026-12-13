// Builds ./inner for the service target with a cargo of its own, as a
// build script that embeds another module would.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=inner");
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let status = Command::new(std::env::var_os("CARGO").unwrap())
        .args([
            "build",
            "--offline",
            "--release",
            "--target",
            "wasm32-wasip1",
        ])
        .args(["--manifest-path", "inner/Cargo.toml"])
        .args(["--target-dir", &format!("{out_dir}/inner-target")])
        .status()
        .unwrap();
    assert!(status.success(), "the nested build failed");
}

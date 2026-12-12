// The build of the WASI polyfill that is linked into every service
// (`SERVICE_POLYFILL` in src/main.rs). Included by build.rs, which makes the
// copy cargo-psibase embeds, and by the tests in src/main.rs, which make it
// again in two other directories and compare.
//
// A service's bytes hold the polyfill's, so the polyfill has to be the same
// wherever, and whenever, cargo-psibase is built (gofractally/psibase#2518):
// - `--locked`, with the lock file kept beside the sources: without it the
//   `wasi` crate was whatever version the day's registry had;
// - the flags are given here and nowhere else (CARGO_ENCODED_RUSTFLAGS goes
//   before every other source of flags): the flags of the build that
//   cargo-psibase itself is part of used to reach this one, and a build
//   script's cargo sets them even when they are empty;
// - the paths rustc may write (a panic's file) are remapped, as for a
//   service.
// Cargo's own `-C metadata` needs no rewriting here: the polyfill is the
// root of its own workspace, which cargo identifies by a relative path, and
// neither it nor `wasi` is built with anything for the host (see
// src/rustc_wrapper.rs for what happens when a crate is).
//
// What is NOT fixed here is the toolchain: the polyfill is compiled by the
// rustc that compiles cargo-psibase, and optimized by the binaryen it links.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const POLYFILL_NAME: &str = "service_wasi_polyfill";

/// Builds the polyfill from `source` (the directory `service_wasi_polyfill`)
/// in `work`, and leaves the optimized module at `out`.
pub fn build_polyfill(cargo: &OsStr, source: &Path, work: &Path, out: &Path) -> Result<(), String> {
    let io = |what: &str, e: std::io::Error| format!("{what}: {e}");
    let name = POLYFILL_NAME;
    let package_dir = work.join(format!("{name}-package"));
    let _ = std::fs::remove_dir_all(&package_dir);
    std::fs::create_dir_all(package_dir.join("src")).map_err(|e| io("create the package", e))?;
    for (from, to) in [
        ("Cargo.toml.in", "Cargo.toml"),
        ("Cargo.lock", "Cargo.lock"),
        ("src/lib.rs", "src/lib.rs"),
    ] {
        std::fs::copy(source.join(from), package_dir.join(to))
            .map_err(|e| io(&format!("copy {from}"), e))?;
    }

    // The more specific prefix last (rustc takes the last that matches).
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")));
    let mut remap: Vec<(PathBuf, &str)> = vec![(package_dir.clone(), ".")];
    if let Some(home) = cargo_home {
        remap.push((home, "/cargo"));
    }
    remap.sort_by_key(|(from, _)| from.components().count());
    let flags: Vec<String> = remap
        .iter()
        .map(|(from, to)| format!("--remap-path-prefix={}={to}", from.display()))
        .collect();

    let target_dir = work.join(format!("{name}-target"));
    let status = Command::new(cargo)
        .arg("rustc")
        .arg("--locked")
        .args(["--color", "always"])
        .args(["--target", "wasm32-wasip1"])
        .arg("--target-dir")
        .arg(&target_dir)
        .arg("--manifest-path")
        .arg(package_dir.join("Cargo.toml"))
        .arg("--release")
        .args([
            "--",
            "-C",
            "target-feature=+simd128,+bulk-memory,+sign-ext,+nontrapping-fptoint",
        ])
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        .env_remove("RUSTFLAGS")
        .status()
        .map_err(|e| io("start cargo", e))?;
    if !status.success() {
        return Err(format!("cargo rustc for {name}: {status}"));
    }

    let infile = target_dir.join(format!("wasm32-wasip1/release/{name}.wasm"));
    let debug_build = false;
    wasm_opt::OptimizationOptions::new_opt_level_2()
        .shrink_level(wasm_opt::ShrinkLevel::Level1)
        .enable_feature(wasm_opt::Feature::BulkMemory)
        .enable_feature(wasm_opt::Feature::TruncSat)
        .enable_feature(wasm_opt::Feature::SignExt)
        .enable_feature(wasm_opt::Feature::Simd)
        .debug_info(debug_build)
        .run(&infile, out)
        .map_err(|e| format!("wasm-opt for {name}: {e}"))
}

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
// - CARGO_PROFILE_*, CARGO_TARGET_* and the like are taken out of the
//   environment and CARGO_INCREMENTAL is set to 0; every setting of the
//   release profile is given on the command line (which goes before a
//   cargo configuration file), for the profile and for each table that
//   goes before the profile ([profile.release.package."*"] and the two
//   packages by name); and the target's own linker is named last: a
//   developer's [profile.release], a per-package override or a
//   [target.wasm32-wasip1] linker does not reach the polyfill (the test
//   in src/main.rs builds it under such a configuration file);
// - the paths rustc may write (a panic's file) are remapped, as for a
//   service.
//
// Cargo's own `-C metadata` is not rewritten here (no wrapper exists yet
// when this runs). It does not hold the PATH: the polyfill is the root of
// its own workspace, which cargo identifies by a relative path, and `wasi`
// is a registry crate; the test in src/main.rs holds that.
//
// THE HOST. For a crate that is built with something for the host (a
// proc-macro, a build script) cargo's value changes with the host
// (src/rustc_wrapper.rs). Neither the polyfill nor `wasi` is, and what was
// checked, on an aarch64-apple-darwin machine, 2026-12-12:
// - cargo given a rustc whose `-vV` says another host
//   (x86_64-unknown-linux-gnu) gives both crates the same `-C metadata`
//   and the same module;
// - the polyfill built by the x86_64-apple-darwin cargo and rustc of the
//   same release (under Rosetta; this file's function, run from the test
//   in src/main.rs) is byte for byte the one embedded by the aarch64
//   build.
// What was NOT checked: cargo-psibase itself was not built for or on
// another host, so the wasm-opt step ran in the aarch64 build of binaryen
// both times; and no Linux or Windows host was tried. "The same on every
// host" is therefore shown for rustc and cargo on two macOS architectures,
// and is an expectation beyond that. If a later `wasi` gains a build
// script, the first paragraph above stops being true.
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
    let mut command = Command::new(cargo);
    // What the environment says of profiles, targets and flags is for the
    // build around this one (or the developer's other work), not for the
    // polyfill.
    for (variable, _) in std::env::vars_os() {
        let name = variable.to_string_lossy();
        if name.starts_with("CARGO_PROFILE_")
            || name.starts_with("CARGO_TARGET_")
            || name == "CARGO_BUILD_RUSTFLAGS"
            || name == "CARGO_BUILD_TARGET"
            || name == "RUSTFLAGS"
        {
            command.env_remove(&variable);
        }
    }
    command.env("CARGO_INCREMENTAL", "0");
    // And what a cargo configuration file says ([profile.release] in
    // ~/.cargo/config.toml or in a directory above this build): every
    // setting of the profile is given here, which goes before any file.
    // They are the manifest's two (lto, opt-level) and cargo's defaults
    // for the rest.
    for setting in ["lto=true", "panic=\"unwind\"", "strip=\"debuginfo\""] {
        command
            .arg("--config")
            .arg(format!("profile.release.{setting}"));
    }
    // These can also be set for a package or for all of them, and such a
    // table goes before the profile's own: they are given for each of the
    // tables that can apply to the two packages of this build.
    for table in [
        "profile.release".to_string(),
        "profile.release.package.\"*\"".to_string(),
        "profile.release.package.wasi".to_string(),
        format!("profile.release.package.{name}"),
    ] {
        for setting in [
            "opt-level=\"s\"",
            "codegen-units=16",
            "debug=false",
            "debug-assertions=false",
            "overflow-checks=false",
            "incremental=false",
        ] {
            command.arg("--config").arg(format!("{table}.{setting}"));
        }
    }
    let status = command
        // Cargo looks for configuration files from the directory it is
        // started in: the package's own, not wherever the build script or
        // a test happens to run.
        .current_dir(&package_dir)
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
            // The target's own linker. Observed with cargo 1.100 and a
            // linker that does not exist configured for wasm32-wasip1
            // ([target.wasm32-wasip1] in a file, or --config): without
            // this the build fails on that linker; with this argument
            // here, after `--`, it builds (cargo's own `-C linker` comes
            // before the arguments given after `--`, and rustc takes the
            // last). The same holds with it in CARGO_ENCODED_RUSTFLAGS.
            // The test in src/main.rs keeps that observed.
            "-C",
            "linker=rust-lld",
        ])
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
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

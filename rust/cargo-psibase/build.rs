use std::path::{Path, PathBuf};
use std::{
    env,
    process::{exit, Command},
};

mod polyfill_build {
    include!("polyfill_build.rs");
}
use polyfill_build::{build_polyfill, POLYFILL_NAME};

/// Set for the copy of this build script that `linked_binaryen` starts.
const BINARYEN_PROBE: &str = "CARGO_PSIBASE_BINARYEN_PROBE";

extern "C" {
    /// binaryen's own `wasm-opt` program, in the library the `wasm-opt`
    /// crate links (wasm-opt-sys, `src/wasm-opt-main-shim.cpp`).
    fn wasm_opt_main(
        argc: std::ffi::c_int,
        argv: *const *const std::ffi::c_char,
    ) -> std::ffi::c_int;
}

/// The binaryen release cargo-psibase gets linked with, for the check in
/// main.rs (`check_binaryen_version`), ASKED OF THE LIBRARY ITSELF:
/// `wasm-opt --version`, run inside a second copy of this build script
/// (the answer is printed by the C++ code, which then exits). Nothing is
/// read from a lock file or a manifest, so it is right however
/// cargo-psibase is built (in the tree, as a path dependency, by
/// `cargo install` with or without `--locked`).
///
/// This build script and cargo-psibase link the same library: the
/// `wasm-opt-sys` package declares `links = "binaryen"`, and cargo allows
/// one package with that in a build, for build dependencies and
/// dependencies together.
///
/// A version that cannot be read stops the build of cargo-psibase here.
fn linked_binaryen() -> String {
    let output = Command::new(env::current_exe().unwrap())
        .env(BINARYEN_PROBE, "1")
        .output()
        .expect("cannot start the binaryen version probe");
    let text = String::from_utf8_lossy(&output.stdout);
    // "wasm-opt version 133 (version_133)"
    let version: String = text
        .split("version ")
        .nth(1)
        .unwrap_or_default()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if !output.status.success() || version.is_empty() {
        panic!(
            "cannot tell which binaryen this build links: `wasm-opt --version` of the linked \
             library exited with {} and printed {text:?}",
            output.status
        );
    }
    version
}

fn main() {
    if env::var_os(BINARYEN_PROBE).is_some() {
        let args = [c"wasm-opt".as_ptr(), c"--version".as_ptr()];
        // Prints the version and exits.
        exit(unsafe { wasm_opt_main(args.len() as std::ffi::c_int, args.as_ptr()) });
    }
    println!(
        "cargo:rustc-env=CARGO_PSIBASE_LINKED_BINARYEN={}",
        linked_binaryen()
    );
    let cargo = env::var_os("CARGO").unwrap();
    let target = env::var("TARGET").unwrap();
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    if target.starts_with("wasm") {
        return;
    }

    println!("cargo:rerun-if-changed={POLYFILL_NAME}");
    println!("cargo:rerun-if-changed=polyfill_build.rs");
    if let Err(e) = build_polyfill(
        &cargo,
        Path::new(POLYFILL_NAME),
        &out_dir,
        &out_dir.join(format!("{POLYFILL_NAME}.wasm")),
    ) {
        eprintln!("{e}");
        exit(1);
    }
}

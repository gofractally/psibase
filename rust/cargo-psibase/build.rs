use std::path::PathBuf;
use std::{
    env,
    fs::{create_dir_all, hard_link, remove_dir_all},
    process::{exit, Command},
};
use wasm_opt::OptimizationOptions;

/// The binaryen release this program gets linked with, for the check in
/// main.rs (`check_binaryen_version`): version 0.N.x of the `wasm-opt-sys`
/// crate is binaryen N, and the crate's version is in the lock file (the
/// package's own when it is built from a published crate, the workspace's
/// in the tree). `unknown` if there is no lock file to read or it names
/// more than one.
fn linked_binaryen() -> String {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    for lock in [
        manifest_dir.join("Cargo.lock"),
        manifest_dir.join("../Cargo.lock"),
    ] {
        let Ok(text) = std::fs::read_to_string(&lock) else {
            continue;
        };
        println!("cargo:rerun-if-changed={}", lock.display());
        let mut releases = std::collections::BTreeSet::new();
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            if line == "name = \"wasm-opt-sys\"" {
                let release = lines
                    .next()
                    .and_then(|version| version.strip_prefix("version = \"0."))
                    .and_then(|version| version.split('.').next());
                releases.insert(release.unwrap_or("unknown").to_string());
            }
        }
        if releases.len() == 1 {
            return releases.pop_first().unwrap();
        }
        break;
    }
    "unknown".to_string()
}

fn main() {
    println!(
        "cargo:rustc-env=CARGO_PSIBASE_LINKED_BINARYEN={}",
        linked_binaryen()
    );
    let cargo = env::var("CARGO").unwrap();
    let target = env::var("TARGET").unwrap();
    let out_dir = env::var("OUT_DIR").unwrap();

    if target.starts_with("wasm") {
        return;
    }

    let build = |name| {
        println!("cargo:rerun-if-changed={}", name);

        let package_dir = out_dir.clone() + "/" + name + "-package";
        let _ = remove_dir_all(&package_dir);
        create_dir_all(package_dir.clone() + "/src").unwrap();
        hard_link(
            name.to_string() + "/Cargo.toml.in",
            package_dir.clone() + "/Cargo.toml",
        )
        .unwrap();
        hard_link(
            name.to_string() + "/src/lib.rs",
            package_dir.clone() + "/src/lib.rs",
        )
        .unwrap();

        let target_dir = out_dir.clone() + "/" + name + "-target";
        if !Command::new(&cargo)
            .args(["rustc"])
            .args(["--color", "always"])
            .args(["--target", "wasm32-wasip1"])
            .args(["--target-dir", &target_dir])
            .args(["--manifest-path", &(package_dir + "/Cargo.toml")])
            .args(["--release"])
            .args([
                "--",
                "-C",
                "target-feature=+simd128,+bulk-memory,+sign-ext,+nontrapping-fptoint",
            ])
            .status()
            .unwrap()
            .success()
        {
            exit(1);
        }

        let infile = PathBuf::from(target_dir + "/wasm32-wasip1/release/" + name + ".wasm");
        let outfile = PathBuf::from(out_dir.clone() + "/" + name + ".wasm");
        let debug_build = false;
        OptimizationOptions::new_opt_level_2()
            .shrink_level(wasm_opt::ShrinkLevel::Level1)
            .enable_feature(wasm_opt::Feature::BulkMemory)
            .enable_feature(wasm_opt::Feature::TruncSat)
            .enable_feature(wasm_opt::Feature::SignExt)
            .enable_feature(wasm_opt::Feature::Simd)
            .debug_info(debug_build)
            .run(&infile, &outfile)
            .unwrap();
    };

    build("service_wasi_polyfill");
}

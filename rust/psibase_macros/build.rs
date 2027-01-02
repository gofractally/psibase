use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = match fs::read_dir(dir) {
        Ok(entries) => entries.filter_map(|e| e.ok()).map(|e| e.path()).collect(),
        Err(_) => return,
    };
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            sources(&entry, found);
        } else if entry.extension().is_some_and(|e| e == "rs" || e == "toml") {
            found.push(entry);
        }
    }
}

fn mix(state: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *state ^= u64::from(*byte);
        *state = state.wrapping_mul(0x0000_0100_0000_01b3);
    }
    *state ^= 0xff;
    *state = state.wrapping_mul(0x0000_0100_0000_01b3);
}

fn main() {
    let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    let mut state: u64 = 0xcbf2_9ce4_8422_2325;
    mix(
        &mut state,
        env::var("CARGO_PKG_VERSION").unwrap_or_default().as_bytes(),
    );
    for library in ["psibase-macros-derive", "psibase-macros-lib"] {
        let dir = here.join(library);
        if !dir.is_dir() {
            continue;
        }
        println!("cargo:rerun-if-changed={}", dir.display());
        let mut files = Vec::new();
        sources(&dir, &mut files);
        for file in files {
            let name = file.strip_prefix(&here).unwrap_or(&file);
            mix(&mut state, name.to_string_lossy().as_bytes());
            mix(&mut state, &fs::read(&file).unwrap_or_default());
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-env=PSIBASE_MACRO_SOURCES={state:016x}");
}

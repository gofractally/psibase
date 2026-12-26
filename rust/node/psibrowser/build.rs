//! Embeds the node-local services in the executable, if told where an
//! installation is: `PSIBROWSER_EMBED_PREFIX=<prefix>` at build time takes
//! `<prefix>/share/psibase/config.in` and, of
//! `<prefix>/share/psibase/packages`, the index and the packages whose name
//! starts with `X` (the node-local ones). Without it nothing is embedded
//! and the executable needs `--prefix` (or to sit in an installation).

use std::fmt::Write;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-env-changed=PSIBROWSER_EMBED_PREFIX");
    let out = std::env::var("OUT_DIR").expect("OUT_DIR");
    if std::env::var_os("CARGO_FEATURE_PSIDE").is_some()
        && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
    {
        link_pside_ai(Path::new(&out));
    }
    let mut text = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    if let Ok(prefix) = std::env::var("PSIBROWSER_EMBED_PREFIX") {
        let share = Path::new(&prefix).join("share").join("psibase");
        let mut files = vec![
            share.join("config.in"),
            share.join("packages").join("index.json"),
        ];
        let mut packages: Vec<_> = std::fs::read_dir(share.join("packages"))
            .unwrap_or_else(|e| {
                panic!(
                    "PSIBROWSER_EMBED_PREFIX: {}: {e}",
                    share.join("packages").display()
                )
            })
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension().is_some_and(|e| e == "psi")
                    && path
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('X'))
            })
            .collect();
        packages.sort();
        files.extend(packages);
        for file in files {
            let file = file
                .canonicalize()
                .unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            println!("cargo:rerun-if-changed={}", file.display());
            let relative = file
                .strip_prefix(Path::new(&prefix).canonicalize().expect("prefix"))
                .expect("under the prefix");
            writeln!(
                text,
                "    ({:?}, include_bytes!({:?})),",
                relative.to_string_lossy(),
                file.to_string_lossy()
            )
            .unwrap();
        }
    }
    text.push_str("];\n");
    std::fs::write(Path::new(&out).join("embedded.rs"), text).expect("write embedded.rs");
}

// Compile into the editor process. No external runner or model socket.
// FoundationModels is optional at runtime. Local HTTP still works on macOS 14.
fn link_pside_ai(out: &Path) {
    use std::process::Command;
    const SOURCES: [&str; 5] = [
        "../../../packages/user/Ai/apple/Engine.swift",
        "pside/ai/Loopback.swift",
        "pside/ai/ModelBridge.swift",
        "pside/ai/PsiDELink.swift",
        "pside/NetworkPicker.swift",
    ];
    for file in SOURCES {
        println!("cargo:rerun-if-changed={file}");
    }
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    println!("cargo:rerun-if-env-changed=SDKROOT");
    let sdk = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
        .expect("Apple development tools are required for native PsiDE");
    assert!(sdk.status.success(), "Missing macOS SDK");
    let sdk = String::from_utf8(sdk.stdout).expect("macOS SDK path");
    let arch = match std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => panic!("Unsupported macOS architecture"),
    };
    let object = out.join("PsiDEModels.o");
    let result = Command::new("xcrun")
        .args([
            "--sdk",
            "macosx",
            "swiftc",
            "-parse-as-library",
            "-O",
            "-whole-module-optimization",
            "-emit-object",
            "-target",
        ])
        .arg(format!("{arch}-apple-macosx14.0"))
        .args(SOURCES)
        .arg("-o")
        .arg(&object)
        .status()
        .expect("Cannot compile the native model bridge");
    assert!(result.success(), "Building PsiDE requires a macOS 26 SDK");
    // Match Info.plist so Swift concurrency resolves via /usr/lib/swift,
    // including when rustc defaults to the older macOS 11 deployment target.
    println!("cargo:rustc-link-arg-bin=pside=-mmacosx-version-min=14.0");
    println!("cargo:rustc-link-arg-bin=pside={}", object.display());
    println!(
        "cargo:rustc-link-arg-bin=pside=-L{}/usr/lib/swift",
        sdk.trim()
    );
    println!("cargo:rustc-link-arg-bin=pside=-Wl,-weak_framework,FoundationModels");
}

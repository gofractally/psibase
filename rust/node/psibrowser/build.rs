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

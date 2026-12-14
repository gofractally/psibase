//! THE BUILT MODULES IMPORT ONLY WHAT THE HOST GIVES. The browser host and
//! the terminal refuse a client plugin or a view that imports anything
//! but `psi.send`, `psi.log` and `psi.now_ms` (Supervisor
//! `host/wasm-module.ts`, `rust/clpsi/src/wasm.rs`). A dependency can
//! bring an import in without a line of this package changing (the crate
//! `psibase` brings wasm-bindgen's into a wasm32-unknown-unknown build),
//! and nothing but the built file shows it.
//!
//! These read the files the package carries: `dist/client/client-plugin.wasm`
//! and `dist/cli/cli.wasm`, as the recipe in ../service/Cargo.toml builds
//! them. A file that is not there fails the test: build it first.

use wasmparser::{Parser, Payload};

const ALLOWED: [(&str, &str); 3] = [("psi", "send"), ("psi", "log"), ("psi", "now_ms")];

/// Every import of the module at `path` (under this package's `dist`).
fn imports(path: &str) -> Vec<(String, String)> {
    let file = format!("{}/dist/{path}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&file).unwrap_or_else(|e| {
        panic!("{file}: {e}. Build the client plugin and the view first (see service/Cargo.toml)")
    });
    let mut all = Vec::new();
    for payload in Parser::new(0).parse_all(&bytes) {
        if let Payload::ImportSection(section) = payload.expect("a wasm module") {
            for import in section {
                let import = import.expect("an import");
                all.push((import.module.to_string(), import.name.to_string()));
            }
        }
    }
    all
}

fn outside(path: &str) -> Vec<String> {
    imports(path)
        .into_iter()
        .filter(|(module, name)| !ALLOWED.contains(&(module.as_str(), name.as_str())))
        .map(|(module, name)| format!("{module}.{name}"))
        .collect()
}

// FAULT: the built client plugin imports something the host does not
// give (wasm-bindgen's placeholders, WASI), so the host refuses to load it.
#[test]
fn the_built_client_plugin_imports_only_what_the_host_gives() {
    assert_eq!(outside("client/client-plugin.wasm"), Vec::<String>::new());
    // (It does talk to the host: a module with no imports at all is not it.)
    assert!(imports("client/client-plugin.wasm").contains(&("psi".into(), "send".into())));
}

// FAULT: the same of the terminal view.
#[test]
fn the_built_terminal_view_imports_only_what_the_host_gives() {
    assert_eq!(outside("cli/cli.wasm"), Vec::<String>::new());
    assert!(imports("cli/cli.wasm").contains(&("psi".into(), "send".into())));
}

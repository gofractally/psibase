// Portable stages of cargo-psibase. link.rs is the platform linker from
// rust/cargo-psibase/src/link.rs, excluding the native-only test harness.
mod link;
use anyhow::{bail, Result};
use std::fs;
fn main() -> Result<()> {
    // The debugger must apply the same ABI rewrite and validation as release
    // builds. Walrus relocates the compiler's DWARF addresses as it rewrites
    // code. Enable this only for the dedicated client/service debug link.
    let debug = std::env::args().nth(2).as_deref() == Some("--debug");
    match std::env::args().nth(1).as_deref() {
        Some("manifest") => {
            let docs: Vec<String> = serde_json::from_slice(&fs::read("/tmp/input")?)?;
            let data = docs
                .into_iter()
                .map(|doc| toml::from_str::<toml::Value>(&doc))
                .collect::<Result<Vec<_>, _>>()?;
            fs::write("/tmp/output", serde_json::to_vec(&data)?)?;
        }
        Some(mode @ ("client" | "schema")) => {
            let mut config = walrus::ModuleConfig::new();
            config
                .generate_dwarf(debug)
                .generate_name_section(debug)
                .generate_producers_section(false);
            let mut m = config.parse(&fs::read("/tmp/input")?)?;
            // The current Rust stdlib probes fd 3 for preopened directories.
            // Neither client host provides a filesystem. Answer EBADF locally.
            for name in ["fd_prestat_get", "fd_prestat_dir_name"] {
                if let Ok(id) = m.imports.get_func("wasi_snapshot_preview1", name) {
                    m.replace_imported_func(id, |(b, _)| {
                        b.i32_const(8);
                    })?;
                }
            }
            if mode == "schema" {
                let remove: Vec<_> = m
                    .exports
                    .iter()
                    .filter(|e| !matches!(e.name.as_str(), "pside_schema" | "memory"))
                    .map(|e| e.id())
                    .collect();
                for id in remove {
                    m.exports.delete(id);
                }
            }
            walrus::passes::gc::run(&mut m);
            for item in m.imports.iter() {
                match item.module.as_str() {
                    "wasi_snapshot_preview1"
                        if matches!(
                            item.name.as_str(),
                            "fd_write"
                                | "environ_get"
                                | "environ_sizes_get"
                                | "clock_time_get"
                                | "proc_exit"
                                | "random_get"
                        ) => {}
                    "psi"
                        if mode == "client"
                            && matches!(item.name.as_str(), "send" | "log" | "now_ms") => {}
                    _ => bail!("unsupported {mode} import {}.{}", item.module, item.name),
                }
            }
            fs::write("/tmp/output", m.emit_wasm())?;
        }
        Some("finish") => {
            let mut config = walrus::ModuleConfig::new();
            config
                .generate_name_section(false)
                .generate_producers_section(false);
            let mut service = config.parse(&fs::read("/tmp/input")?)?;
            fs::write("/tmp/output", service.emit_wasm())?;
        }
        Some("service") => {
            let mut config = walrus::ModuleConfig::new();
            config
                .generate_dwarf(debug)
                .generate_name_section(debug)
                .generate_producers_section(false);
            let mut service = config.parse(&fs::read("/tmp/input")?)?;
            let system = config.parse(&fs::read("/tmp/polyfill")?)?;
            link::link_module(&system, &mut service)?;
            link::bind_env(&mut service)?;
            let exports = [
                "psibase_alloc",
                "start",
                "called",
                "serve",
                "processTransaction",
                "recv",
                "close",
            ];
            let extra: Vec<_> = service
                .exports
                .iter()
                .filter(|exp| {
                    !matches!(exp.item, walrus::ExportItem::Function(_))
                        || !exports.contains(&exp.name.as_str())
                })
                .map(|exp| exp.id())
                .collect();
            for id in extra {
                service.exports.delete(id);
            }
            walrus::passes::gc::run(&mut service);
            for dep in service.imports.iter() {
                if dep.module != "env" {
                    bail!("unresolved service import {}.{}", dep.module, dep.name);
                }
            }
            fs::write("/tmp/output", service.emit_wasm())?;
        }
        _ => bail!("unknown tool"),
    }
    Ok(())
}

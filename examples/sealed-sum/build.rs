fn main() {
    // The vault's runner takes only a module whose memory states its most,
    // at most 256 pages (16 MiB).
    if std::env::var("CARGO_CFG_TARGET_FAMILY").as_deref() == Ok("wasm") {
        println!("cargo:rustc-link-arg-cdylib=--max-memory=16777216");
    }
}

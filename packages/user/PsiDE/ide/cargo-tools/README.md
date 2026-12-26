# Building the SDK packaging tools

Only network maintainers need these steps. The browser and clpsi both consume the prepared Wasm tools. Use the pinned development checkout, a dedicated scratch directory and a populated Cargo source cache. Set PSIDE to the full SDK directory, CHECKOUT to the matching Psibase checkout and TMP_BUILD to an empty scratch directory. These commands assume a Rust toolchain with wasm32-wasip1 and Binaryen 133 on PATH.

The small manifest and linker tool uses the Psibase service linker from `rust/cargo-psibase/src/link.rs` without the native test module. Compare the local copy when changing Psibase versions. The tool loads project TOML, applies the service ABI polyfill and checks the client and reflection module imports. It resolves the unsupported WASI preopen probes to EBADF inside the guest. Compiler and linker commands are fixed by the SDK.

```sh
cd "$PSIDE/cargo-tools"
export CARGO_TARGET_DIR="$TMP_BUILD/target"
cargo build --release --offline --locked --target wasm32-wasip1
cp "$CARGO_TARGET_DIR/wasm32-wasip1/release/pside-cargo-tools.wasm" "$PSIDE/sdk/cargo/tools.wasm"
cd "$CHECKOUT/rust/cargo-psibase"
cp src/service/src/lib.rs "$PSIDE/sdk/cargo/service.rs"
mkdir "$TMP_BUILD/polyfill"
cp -R service_wasi_polyfill/src service_wasi_polyfill/Cargo.lock "$TMP_BUILD/polyfill/"
cp service_wasi_polyfill/Cargo.toml.in "$TMP_BUILD/polyfill/Cargo.toml"
cd "$TMP_BUILD/polyfill"
cargo rustc --release --offline --locked --target wasm32-wasip1 -- -C target-feature=+simd128,+bulk-memory,+sign-ext,+nontrapping-fptoint
wasm-opt -Os --enable-simd --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext "$CARGO_TARGET_DIR/wasm32-wasip1/release/service_wasi_polyfill.wasm" -o "$PSIDE/sdk/cargo/polyfill.wasm"
```

See [Binaryen](Binaryen.md) for rebuilding the Wasm optimizer and [the Cargo SDK guide](../prepare-cargo-sdk.md) for preparing the locked dependency pack. Rebuild the SDK lock after changing any tool and rerun the three-host comparison before distributing a release.

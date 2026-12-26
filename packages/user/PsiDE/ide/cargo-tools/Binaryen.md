# Binaryen for the Tickets SDK

PsiDE uses **Binaryen 133** from the same crate archive pinned by Psibase’s Rust workspace in `rust/Cargo.lock`. The browser and terminal both run `sdk/cargo/wasm-opt.wasm` in a fresh in-memory filesystem. The runner in `cargo-opt.mjs` asks the binary for its version before optimizing the first module. A different version stops the build. The service flags follow `rust/cargo-psibase/src/main.rs`. Keep the post-optimization Walrus pass and schema embedding after this step.

| Input or output | Version or SHA-256 |
| --- | --- |
| `wasm-opt-sys-0.133.0.crate` | `03c1c931b77fa3387f8e71af53b4e01ab7f886b00174a5142a0ead5ef47d9158` |
| WASI SDK | 33.0 with Clang 22.1.0-wasi-sdk, targeting wasm32-wasip1 |
| Native wasm-opt for the SDK build | 133 |
| CMake and Ninja | 4.3.0 and 1.13.2 |
| `sdk/cargo/wasm-opt.wasm` | `d3b22c27a091562c02ce2c8e5d6e4db51a6d416731ed9d3818bff70046b2e4d3` |

## Rebuild the SDK tool

Start in the PsiDE SDK root with Python 3.12+, a local Cargo registry cache including the pinned crate, a local WASI SDK, CMake, Ninja and native wasm-opt 133. Use the path to your installation in WASI_SDK. These prerequisites apply only to SDK maintenance. App builders run the preinstalled SDK tools.

```sh
PSIDE="$PWD"
BUILD="$(mktemp -d)"
cd "$BUILD"
python3 "$PSIDE/cargo-tools/build-binaryen.py" \
  "$HOME"/.cargo/registry/cache/*/wasm-opt-sys-0.133.0.crate \
  "$WASI_SDK" "$BUILD/wasm-opt.wasm"
cmp "$BUILD/wasm-opt.wasm" "$PSIDE/sdk/cargo/wasm-opt.wasm"
```

The script verifies the crate archive, the configured project version and the native optimizer version. It uses the upstream release sources. The archive omits the lit test directory, so the build script creates an empty test target. The CMake include supplies precompiled headers, keeps LLVM’s suffix-tree support while excluding full DWARF support, and adds the WASI response `ENOSYS` for the POSIX lock used only by fuzz statistics. The SDK runs one thread with private files and does not request fuzzing. Finally the native 133 tool normalizes the optimizer executable’s own exception instructions to the standard WebAssembly format. Browsers reject the combination of legacy instructions and standard instructions in an unnormalized WASI SDK 33 build.

## Check the outputs

From the SDK root run `node --test test/cargo-opt.test.mjs` for offline regression tests. For comparison against a trusted native Binaryen 133 and installed Chromium and WebKit engines, run the next command with the paths of the same input modules you want each engine to optimize. The test uses Playwright Core and intercepts all browser requests locally.

```sh
node test/cargo-opt-browser.mjs tickets.wasm r-tickets.wasm verify-tkt.wasm
```

This comparison isolates the optimizer. To check the generator against a trusted native Cargo build, run `node test/cargo-schema-native.mjs PATH_TO_PSIBASE` with the wasm32-wasip1 Rust target and an offline registry mirror. It compares ten publications to `test/native-ticket-reference`. Release verification separately checks the entire application against its source snapshot.

## Notices

Binaryen is copyright the WebAssembly Community Group participants. The Apache 2.0 license is in `BINARYEN-LICENSE`. Bundled LLVM and FP16 notices are in `LLVM-LICENSE`, `LLVM-SUPPORT-LICENSE` and `FP16-LICENSE`.

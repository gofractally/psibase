# Preparing the Tickets dependency SDK

PsiDE and clpsi rebuild Tickets with an installed, trusted SDK. No external Rust toolchain or package registry is needed to verify a release. The following steps are for the network maintainer preparing a new SDK version.

## Inputs

Use a clean build directory outside the source and SDK trees. Set `PSIDE` to this source directory, `CHECKOUT` to a prepared Psibase checkout and `PSISERVE` to the matching prepared Psiserve tree. The reference pack used Psibase revision `c61efd6bbc0ec56cc2ab43f3a5730e615763db42`, Python 3.14, Cargo 1.100.0, Git and Node 22.22.2. Populate Cargo’s local registry cache for the user workspace’s lockfile ahead of time.

The maintainer needs the Psiserve Rust development build with `build/rust-wasi/toolchain.json`, its configured psizam-wasi runner, sysroot, Rust source overlays and Wasm compiler. The runner needs its configured native Cargo executable for workspace queries. The compiled Rust SDK under `$PSIDE/sdk/rust` must match that toolchain. A stock clone of Psiserve may lack these development files. The reference inputs have these SHA-256 digests.

| Input | Digest |
| --- | --- |
| Psiserve rustc.wasm (input) | `d4cb5dcf4604916ee928018ae2e362e042537469a9c5129a25aa2bf8e1ec1e0c` |
| PsiDE rustc.wasm (optimized) | `8b57a1067fe79fa4533efb9a7963fe5354bffb334265a38af2445703986867c4` |
| scripts/rustc-wasm.py | `4ad7ef65b539c84f097dede49b3a18ac03f0c62a9cc7fe23765fd85a3538892c` |
| cmake/rust-wasi/crates/manifest.json | `bca476d7104543d7e5c21fe236bda84df48dc81c02fd1689263a5b43e53a7f65` |

## Prepare and check the pack

Run the following from the clean build directory. The maintainer needs Binaryen 133. The staging command checks the input compiler, runs `wasm-opt -Oz --strip-debug --strip-producers` and checks the output before replacing the compiler. The installed kit already contains this optimized Wasm.

```sh
PSISERVE_ROOT="$PSISERVE" node "$PSIDE/prepare-rust.mjs"
python3 "$PSIDE/prepare-cargo-sdk.py" "$CHECKOUT" --psiserve "$PSISERVE" --jobs 8
cmp pack/manifest.json "$PSIDE/sdk/cargo/manifest.json"
```

The Python command copies the Psiserve launcher into the build directory and adapts the Cargo build-script name and WASI directory mounts. Native Cargo orchestrates a locked, offline `wasm32-wasip1` build in a local target directory. Rust compilation, build scripts and procedural macros execute as Wasm. The launcher records the actual invocations. The preparation tool checks the seven Tickets crate manifests and captures their dependency aliases, editions, features, crate types and entry points.

The second compilation stage runs `prepare-cargo-libraries.mjs` under Node with the editor’s Wasm process host. This stage rebuilds the `psibase` and `psibase_service` platform libraries using the same compiler, a fixed virtual directory layout, optimization level 1 and 32 codegen units. The generated `platform-libraries.json` records those compiler inputs.

After a successful Cargo run, add `--reuse` to repeat the second stage and pack validation from the same directory. Use a fresh directory whenever the compiler, checkout or Cargo graph changes.

The earlier reference pack retained 300 files (404,764,303 bytes) and seven application build recipes. Its manifest has SHA-256 `8357547c0c6ab53a4f031c9a9cac8d4f1e568a5b687da898914f97f6373c55d3`. The compressed-code SDK adds the `psibase_code` library for 301 inputs. The current pack digest is pinned in [source-setup.json](source-setup.json) under `sdk/cargo/manifest.json`. Keep every file listed in the manifest, including Rust compiler metadata and optional libraries.

## Prepare the C++ service pack

Use the same Psibase checkout, a matching LLVM 21 PSIDK, the Wasm OpenSSL headers and the configured Psiserve LLVM/WASI build tree. Set `PSIDK` and `OPENSSL` to their install prefixes. Run both preparation steps before regenerating SDK locks.

```sh
PSISERVE_LLVM_ROOT="$PSISERVE" node "$PSIDE/prepare-cpp.mjs"
python3 "$PSIDE/prepare-cpp-service.py" \
  --checkout "$CHECKOUT" --psidk "$PSIDK" --openssl "$OPENSSL" \
  --llvm-wasi "$PSISERVE/build/llvm-wasi" --destination "$PSIDE/sdk/cpp"
```

The second step relinks Clang with an 8 MiB stack for C++ reflection, builds the Wasm service archives and packages the headers and target libraries into `sdk/cpp/service.pack`. The clang build tree must retain its driver link command in `clang-wasi-build/tools/clang/tools/driver/CMakeFiles/clang.dir/link.txt`. The SDK lock command writes the C++ tool digests to `sdk/cargo/psidk.json`. A C++ Tickets release still needs the Rust inputs to generate the schema, query service, verifier and clients. After building both releases, run `node test/tickets-parity.mjs RUST_RELEASE CPP_RELEASE` from the installed SDK to compare the service calls, return values, event bytes and access checks.

## Profile the download

Run `node profile-cargo.mjs` after installing the full pack and regenerating the SDK and template locks. It runs both Tickets implementations and the funding starter against the complete catalog. Pass project directories to measure a different set. Only successful runs replace `sdk/cargo/prefetch.json`. It contains sorted content hashes for files whose data was accessed. Directory listings and file size checks do not count as content reads.

The prefetch list is a performance hint. It can change independently of the SDK lock. The compiler sees all entries with the correct sizes and timestamps. If an initially deferred file is needed, the driver discards the scratch filesystem and retries once with the full verified manifest. Without hints it loads the full manifest immediately. File bytes are always checked against the manifest before use. An offline Rust installation keeps the entire catalog so a different build can read a previously unseen file while disconnected.

## Upgrade the SDK

Compare compiler and dependency changes before promoting a new network SDK. Rebuilding platform dependencies with different host paths or tools can change their bytes and the manifest digest. Reproducibility of application verification is scoped to a fixed SDK identity.

Keep this development SDK and releases built with it private. The current platform libraries include absolute local paths, some of which survive linking into Tickets Wasm files. Before public distribution, rebuild the platform and standard libraries with source paths remapped, inspect the resulting Wasm files and review the license notices.

In a new SDK version, replace the `sdk/cargo/files` directory and `sdk/cargo/manifest.json` together. Preserve the other files under `sdk/cargo`. Follow the README’s SDK lock and packaging steps, then run the Tickets browser and clpsi comparison tests.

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

The second stage runs `prepare-cargo-libraries.mjs` under Node with the editor’s Wasm process host. It rebuilds PSIO, the Psibase name and code libraries, the platform service and client runtimes, Client Picture and the NFT and Tokens client interfaces in dependency order. Each crate uses a fixed virtual source path, size optimization (`-Copt-level=s`), one code generation unit and `-Clinker-plugin-lto`. LLVM bitcode replaces the executable object members of these Rust archives. Rust metadata stays available to the compiler. The linker optimizes the selected code together with project code. Other precompiled Cargo libraries retain their existing object format and do not participate in LLVM optimization across crates.

The generated `platform-libraries.json` records the compiler inputs. The pack manifest carries the dependency names, features, flags and archive filenames under `libraryProfiles`. For a reviewed pack that already has those recipes, a maintainer can rebuild the platform libraries in a fresh staging directory without resolving Cargo again.

```sh
python3 "$PSIDE/prepare-cargo-sdk.py" "$CHECKOUT" \
  --refresh-libraries "$PSIDE/sdk/cargo" --output "$PWD/refreshed"
cmp refreshed/manifest.json "$PSIDE/sdk/cargo/manifest.json"
```

Use the comparison to check reproduction with the same inputs. When upgrading a compiler, changing crate features or changing dependency versions, run the full preparation step. A change to a platform archive also requires rebuilding any supplementary SDK libraries compiled against it, recomputing prefetch hints and updating the SDK lock before release.

After a successful Cargo run, add `--reuse` to repeat the second stage and pack validation from the same directory. Use a fresh directory whenever the compiler, checkout or Cargo graph changes.

The full pack retains all files in `sdk/cargo/manifest.json` and the seven application build recipes. The matching SHA-256 is recorded in `source-setup.json`. Keep every file listed in the manifest, including Rust compiler metadata and optional libraries.

## Prepare the C++ service pack

Use the same Psibase checkout, a matching LLVM 21 PSIDK, the Wasm OpenSSL headers and the configured Psiserve LLVM/WASI build tree. Set `PSIDK` and `OPENSSL` to their install prefixes. Run both preparation steps before regenerating SDK locks.

```sh
PSISERVE_LLVM_ROOT="$PSISERVE" node "$PSIDE/prepare-cpp.mjs"
python3 "$PSIDE/prepare-cpp-service.py" \
  --checkout "$CHECKOUT" --psidk "$PSIDK" --openssl "$OPENSSL" \
  --llvm-wasi "$PSISERVE/build/llvm-wasi" --destination "$PSIDE/sdk/cpp"
```

The second step relinks Clang and LLD with 8 MiB host stacks for reflection and LLVM optimization. The generated services keep their own stack settings. Retain both link commands in the LLVM build tree under `clang-wasi-build/tools/clang/tools/driver/CMakeFiles/clang.dir/link.txt` and `clang-wasi-build/tools/lld/tools/lld/CMakeFiles/lld.dir/link.txt`. The PSIDK archives use size optimization and full LTO. Compile `callInto.cpp` as a regular Wasm object so LLD recognizes the stack pointer in its inline assembly as a global. The pack includes those archives, the target libraries and headers. The SDK lock command writes the C++ tool digests to `sdk/cargo/psidk.json`. A C++ Tickets release still needs the Rust inputs to generate the schema, query service, verifier and clients. After building both releases, run `node test/tickets-parity.mjs RUST_RELEASE CPP_RELEASE` from the installed SDK to compare the service calls, return values, event bytes and access checks.

## Profile the download

Run `node profile-cargo.mjs` after installing the full pack and regenerating the SDK and template locks. It runs both Tickets implementations and the funding starter against the complete catalog. Pass project directories to measure a different set. Only successful runs replace `sdk/cargo/prefetch.json`. It contains sorted content hashes for files whose data was accessed. Directory listings and file size checks do not count as content reads.

The prefetch list is a performance hint. It can change independently of the SDK lock. The compiler sees all entries with the correct sizes and timestamps. If an initially deferred file is needed, the driver discards the scratch filesystem and retries once with the full verified manifest. Without hints it loads the full manifest immediately. File bytes are always checked against the manifest before use. An offline Rust installation keeps the entire catalog so a different build can read a previously unseen file while disconnected.

## Upgrade the SDK

Compare compiler and dependency changes before promoting a new network SDK. Rebuilding platform dependencies with different host paths or tools can change their bytes and the manifest digest. Reproducibility of application verification is scoped to a fixed SDK identity.

The platform compilation stage mounts checkout files under `/work`. Older third-party Cargo archives can still contain absolute host paths in diagnostics. For a public SDK, remap source paths when preparing third-party and standard libraries, inspect the emitted Wasm files and review the license notices.

In a new SDK version, replace the `sdk/cargo/files` directory and `sdk/cargo/manifest.json` together. Preserve the other files under `sdk/cargo`. Follow the README’s SDK lock and packaging steps, then run the Tickets browser and clpsi comparison tests.

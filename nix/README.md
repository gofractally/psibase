# Nix-Based Development Environment for Psibase (Linux)

How to use Nix as an alternative to the Docker-based development environment (psibase-contributor).
**Supported platforms: Linux x86_64 and Linux aarch64.**
Not (yet) supported: macOS

# Overview

The Nix configuration includes

- **C++**: GCC (native), LLVM/Clang 18 (WASM, clangd), Boost, CMake
- **Rust**: 1.98.0 (pinned) with WASM targets (`wasm32-unknown-unknown`, `wasm32-wasip1`)
- **WebAssembly**: WASI SDK 29, wasm-pack, wasm-tools, binaryen
- **JavaScript**: Node.js 24.22.1, Yarn 4.18.0
- **Tools**: clangd, gdb, direnv, mkcert, SoftHSM2, gh, cursor-agent (cursor-cli)
- **Docs**: mdbook with plugins

You do **not** need to pre-install Rust, Node, or other dev tools; `nix develop` provides everything.

# Prerequisites

- **Nix 2.27 or newer** (the pkg mgr, not the OS) *with flakes enabled* (2.27+ is required for `self.submodules = true` in `flake.nix`, which applies to both `nix develop` and `nix build`)
- **direnv** (optional but recommended)

## Install Nix (Linux)

There are 2 primary ways to install Nix. Recommended: Determinate Systems' installer

### RECOMMENDED: Determinate Systems' installer
```bash
curl --proto '=https' --tlsv1.2 -sSf -L https://install.determinate.systems/nix | sh -s -- install
```

### Fallback: the official installer

```bash
sh <(curl -L https://nixos.org/nix/install) --daemon
```

Note: the default installer requires you manually enable flakes in `~/.config/nix/nix.conf` or `/etc/nix/nix.conf`:

```
experimental-features = nix-command flakes
```

### Configuring for NixOS

```nix
nix.settings.experimental-features = [ "nix-command" "flakes" ];
```

# Quick Start

## 1. Enter the development shell

From the **psibase** repo root:

```bash
nix develop
```

## 2. One-time Setup

### 2.1 For VS Code and forks: run .vscode/scripts/env-setup.sh
This will ensure your build and dev envs can find everything they need

### 2.2 Initializing/Configuring the Environment (and IDE)

#### Launching IDE within the nix-shell
Launch Cursor (or another IDE) from the dev shell so the editor and its terminals inherit the flake environment (including `HOST_IP` for Launch/Continue tasks):

```bash
nix develop -c cursor /path/to/your.code-workspace
```

Or use a wrapper script (see `~/repos/cursor-workspaces/cursor-psibase-via-nix.sh`).

## 3. Build and Launch psibase
Build or Launch with the tasks.json buttons or by running the same command at the nix shell

# Environment variables set by the shell

| Variable | Description |
|----------|-------------|
| `HOST_IP` | Loopback admin IP (`127.0.0.1`) for Launch/Continue tasks and `launch.sh` |
| `WASI_SDK_PREFIX` | Path to WASI SDK |
| `CC` / `CXX` | GCC via Nix stdenv |
| `LIBCLANG_PATH` | For rust-analyzer |
| `RUST_SRC_PATH` | For rust-analyzer |
| `IN_NIX_SHELL` | Set to `1` when in a nix shell |

# Troubleshooting

- **First nix build fails**: Try wiping your build/ dir to regenerate caches
- **"command not found"** at the cli: Ensure you're in a `nix develop` shell.
- **Wrong cargo tool versions**: cargo tools are pinned and provided by the flake. If `which cargo-component` does not point at the right thing, a host-installed copy may be shadowing it on `PATH`
- **ICU / ABI errors**: Ensure you're in the Nix shell and do a clean build (`rm -rf build && mkdir build`). The flake sets `ICU_ROOT` and `CMAKE_IGNORE_PATH` to avoid picking up system ICU from `/usr/lib`.
- **cargo-component "Invalid cross-device link"**: The flake sets `TMPDIR` under `$HOME/.cache` so temp files stay on the same filesystem as the repo. If you still see this from a Cursor agent/sandbox run, retry the build from a normal terminal in `nix develop`.
- **Rust analyzer not finding deps**: Run the editor from inside the Nix shell or use the direnv extension.

# Updating the environment

```bash
nix flake update
nix develop
```

# Files

- `flake.nix` / `flake.lock` — Nix flake at repo root
- `nix/rust-toolchain.toml` — Rust version and targets
- `nix/release.nix` — `nix build` of the chain and the SDK

# Building the chain

```bash
nix build .#psibase
```

This runs the normal CMake build (`cmake --build` then `cmake --install`) in the Nix sandbox, so the result has the same layout as a `make install`: `bin/psinode`, `bin/psibase`, `share/psibase/packages/*.psi` and `index.json`, and the SDK. The SDK includes the WASI SDK's compiler and sysroot, as a regular release does, so `result/bin/psidk-cmake-args` works outside `nix develop`.

## Cached package build tools

The release uses two independent host tools. Build them separately to warm the cache or inspect their outputs:

```bash
nix build --max-jobs 1 --cores 4 --out-link result-packager .#cargo-psibase
nix build --max-jobs 1 --cores 4 --out-link result-tester .#psitest-rs
```

`cargo-psibase` packages applications and embeds the WASI polyfill. `psitest-rs` runs schema generation. Neither depends on the application workspaces' lockfiles or UI sources. Both depend on the shared Rust SDK, including the IPFS format module it imports. A cold build still compiles both tools; subsequent application edits reuse them. This does not make the rest of the release incremental.

CMake builds the tools from source by default. To reuse matching binaries in a separate build directory, pass `-DPSIBASE_CARGO_PSIBASE=/absolute/path/to/cargo-psibase` and `-DPSIBASE_TESTER_EXECUTABLE=/absolute/path/to/psitest-rs` at configure time. The tester override applies only to `PSIBASE_TESTER=rust`.

Run `python3 nix/test-tool-cache.py` from a checkout with submodules initialized to check which edits invalidate each tool without compiling them.

## Standalone Rust node

To build only the Rust node with passkey vault support, without rebuilding the SDK or applications:

```bash
nix build --max-jobs 1 --cores 4 --out-link result-node .#psinode-rs
test -x result-node/bin/psinode-rs
```

This output contains only the executable. Set `PSINODE_RS_PREFIX` to the absolute path of a matching Psibase installation (the directory containing `share/psibase`). The Rust node sets `PSIBASE_DATADIR` from that prefix. In normal mode, plan for an admin passkey sign-in to unlock the vault before the node serves applications or produces blocks. See [the vault documentation](../rust/node/psinode/VAULT.md).

The main build uses `$NIX_BUILD_CORES` jobs, and `--cores N` lowers that. It does not cap everything: Botan and BearSSL run `make -j` with the host's CPU count, and concurrent Cargo targets each use up to `$NIX_BUILD_CORES` jobs.

The sandbox has no network, so Nix supplies what CMake would download, through the hooks CMake already has:

- `.#wasm-deps` — the archives of the wasm libraries (Botan, secp256k1, BearSSL, blst, zlib, GMP, OpenSSL, SQLite, Boost), copied into a writable directory passed as `-DPSIBASE_WASM_DEPS_DIR`. CMake checks its own hashes, so when CMake gains or bumps a download, add it to the list in `nix/release.nix`.
- CommonApi's JS (htm, react, react-dom) is placed in `packages/user/CommonApi/common/resources/thirdParty/src`, where CMake uses a file whose hash is right instead of fetching it.
- psio, psitri, ucc and psizam are fetched at the commits `cmake/PsibaseDependencies.cmake` declares, and simdjson at the release psio pins; each is passed as `-DFETCHCONTENT_SOURCE_DIR_<NAME>` and linked into `external/<name>` for Cargo workspaces and `external/psio/js`.
- The WASI SDK is the flake's `wasi-sdk`, passed as `WASI_SDK_PREFIX`.
- `.#cargo-vendor` — crates for every `Cargo.lock` in the tree, fetched by the checksums in the lockfiles; crates from git are fetched at the commits the lockfiles name. It needs no hash, and a new or changed `Cargo.lock` is picked up on its own.
- `.#yarn-cache` — packages for `yarn.lock`, including optional packages for Linux x64 and arm64 (glibc). Nix verifies each npm archive independently and Yarn applies its built-in patches offline.
- Standalone npm projects (`external/psio/js` and `packages/user/Favor/ui`) — `pkgs.importNpmLock.buildNodeModules` reads each `package-lock.json` directly. The sandbox's `npm ci` selects the matching dependencies by lockfile content, even in a copied build directory. Add new standalone release projects to `npmRoots` in `nix/release.nix`; no manual hashes are needed.
- Submodules come from the flake's `self` (`self.submodules = true`, requiring Nix 2.27+), so run `git submodule update --init --recursive` first.

For ordinary dependency changes, `nix build .#yarn-cache` reads checksums directly from `yarn.lock`. Yarn omits checksums for platform-specific optional packages. If you change those packages, run `nix run .#update-yarn-hashes` from the repo root. This downloads the supported optional packages from npm; review and commit the generated `nix/yarn-optional.json` changes alongside `yarn.lock`. There is no whole-cache hash to update.

`launch-nix.sh` runs the node from the store path `result` points at when it starts and prints a boot command for the same path. Like `launch.sh`, it deletes `db/` before starting.

# Relationship to Docker

Docker (psibase-contributor) remains a supported path. Nix is an **additional** option for Linux: one clone of psibase, then `nix develop` and build.

#!/usr/bin/env bash

SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" &> /dev/null && pwd )"
PROJECT_ROOT="$(dirname "$(dirname "$SCRIPT_DIR")")"

# Compiler caches, shared by every worktree of this repository. Both hash
# absolute paths unless told which directory to leave out, and then compile the
# same source again in each worktree.
export CCACHE_BASEDIR="$PROJECT_ROOT"
export CCACHE_NOHASHDIR=1

# sccache reads SCCACHE_BASEDIRS for each compile, so naming this worktree is
# enough: no list of worktrees, no server restart.
#
# A crate that reads env!("CARGO_MANIFEST_DIR") holds its worktree's path in
# what it compiles to. VERBATIM_ENV_DEPS keeps those crates apart, so that a
# test never reads its fixtures from another worktree.
export RUSTC_WRAPPER=sccache
export SCCACHE_BASEDIRS="$PROJECT_ROOT"
export SCCACHE_BASEDIRS_VERBATIM_ENV_DEPS=CARGO_MANIFEST_DIR,CARGO_MANIFEST_PATH

if [ -n "${IN_NIX_SHELL:-}" ] || [ -n "${NIX_CC:-}" ]; then
  # shellcheck source=../../nix/linker-env.sh
  . "$PROJECT_ROOT/nix/linker-env.sh"
fi

mkdir -p "$PROJECT_ROOT/build"
cd "$PROJECT_ROOT/build"
# CMAKE_SKIP_BUILD_RPATH: under Nix the cc/ld wrapper bakes RUNPATH itself.
# If CMake also records a build RPATH, the install step's RPATH_CHANGE sees a
# RUNPATH it did not write and aborts. Same flag nixpkgs' cmake hook uses.
cmake -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
      -DCMAKE_SKIP_BUILD_RPATH=ON \
      -DCMAKE_BUILD_TYPE=Release \
      -DBUILD_DEBUG_WASM=ON \
      -DCMAKE_CXX_COMPILER_LAUNCHER=ccache \
      -DCMAKE_C_COMPILER_LAUNCHER=ccache \
      -DCMAKE_INSTALL_PREFIX="psidk" \
      -DICU_LIBRARY_DIR="${ICU_LIBRARY_DIR:-${ICU_ROOT}/lib}" \
      -DCMAKE_PREFIX_PATH="${CMAKE_PREFIX_PATH}" \
      -DOPENSSL_ROOT_DIR="${OPENSSL_ROOT_DIR:-$(dirname "$(dirname "$(pkg-config --variable=includedir openssl 2>/dev/null)")")}" \
      -DCMAKE_IGNORE_PATH="${CMAKE_IGNORE_PATH:-/usr/lib:/usr/lib64}" \
      -DCMAKE_SYSTEM_IGNORE_PATH="${CMAKE_SYSTEM_IGNORE_PATH:-/usr/lib:/usr/lib64}" \
      "$PROJECT_ROOT"
cores_divisor="${1:-3}"
num_procs="$(nproc)"
jobs=$(( num_procs / cores_divisor ))
if [ "$jobs" -lt 1 ]; then jobs=1; fi
make install -j "$jobs"
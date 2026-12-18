#!/usr/bin/env bash
# Builds the C++ reference tool for the engine of rust/node/psizam: one scenario run on the engine
# stack the C++ node runs services on.
#
#   cpp-reference/engine/build.sh        # writes cpp-reference/engine/build/vm-reference
#
# What is linked:
#   - libraries/psibase/native/src/PsizamPolicy.cpp from this checkout,
#     compiled unmodified (the node's admission: the stack costs), exactly as
#     rust/node/psizam/cpp-reference/admission/build.sh compiles it; the psibase
#     symbols it refers to and never calls are generated as stubs that abort;
#   - vm_reference.cpp, over psizam's wasmtime_backend.hpp and psibase's
#     WasmtimeHost.hpp;
#   - the shim, libpsizam_wasmtime_shim.a. By default the one the build
#     directory PSINODE_CPP_BUILD holds (the library its psinode and psitest
#     link; nothing is written there). SHIM_LIB names another; SHIM_BUILD=1 builds it from
#     $PSIZAM_DIR/wasmtime/shim into cpp-reference/engine/build/shim-target with
#     `cargo build --release --locked` (several minutes).
#
#   PSINODE_CPP_BUILD  the CMake build directory of this checkout; required
#                      unless SIMDJSON_INC, BREW_INC, OPENSSL_INC and SHIM_LIB
#                      (or SHIM_BUILD=1) are given
#   PSIBASE_DEPS   a directory with psio/, ucc/, psitri/ and psizam/ checkouts
#                  (default: this tree's external/, where the CMake configure
#                  puts them)
#   PSIZAM_DIR     psizam at the commit cmake/PsibaseDependencies.cmake pins
#                  (default: $PSIBASE_DEPS/psizam)
#   SIMDJSON_INC   simdjson's include directory
#   BREW_INC       where boost's headers are
#   OPENSSL_INC    where openssl's headers are
#   CXX            the compiler, a clang (default: clang++, else the newest
#                  clang++-NN on PATH)
#   OUT            where the tool is written (default: cpp-reference/engine/build)
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../../.." && pwd)"
out="${OUT:-$here/build}"
mkdir -p "$out"

# The tools are built with clang whatever compiler built the tree (the flags
# below are clang's). Where there is no bare `clang++` (Ubuntu's clang-NN
# packages install only clang++-NN), the newest clang++-NN on PATH is taken.
if [ -z "${CXX:-}" ]; then
   if command -v clang++ >/dev/null 2>&1; then
      CXX=clang++
   else
      CXX="$(compgen -c clang++- | grep -E '^clang\+\+-[0-9]+$' | sort -t- -k2 -n | tail -n 1 || true)"
      if [ -z "$CXX" ]; then
         echo "no clang++ and no clang++-NN on PATH; set CXX to a clang" >&2
         exit 1
      fi
   fi
fi
: "${PSIBASE_DEPS:=$root/external}"
: "${PSIZAM_DIR:=$PSIBASE_DEPS/psizam}"
# What is taken from the C++ build directory, unless each is given.
cache_value() {
   sed -n "s|^$1:[A-Z]*=||p" "$PSINODE_CPP_BUILD/CMakeCache.txt" | head -n 1
}
if [ -z "${SIMDJSON_INC:-}" ] || [ -z "${BREW_INC:-}" ] || [ -z "${OPENSSL_INC:-}" ] ||
   { [ -z "${SHIM_LIB:-}" ] && [ "${SHIM_BUILD:-0}" != 1 ]; }; then
   if [ -z "${PSINODE_CPP_BUILD:-}" ] || [ ! -f "$PSINODE_CPP_BUILD/CMakeCache.txt" ]; then
      echo "PSINODE_CPP_BUILD must name the CMake build directory of this checkout" >&2
      echo "(or give SIMDJSON_INC, BREW_INC, OPENSSL_INC and SHIM_LIB or SHIM_BUILD=1)" >&2
      exit 1
   fi
fi
: "${SIMDJSON_INC:=$PSINODE_CPP_BUILD/_deps/simdjson-src/include}"
: "${BREW_INC:=$(cache_value Boost_INCLUDE_DIR)}"
: "${OPENSSL_INC:=$(cache_value OPENSSL_INCLUDE_DIR)}"
: "${SHIM_LIB:=${PSINODE_CPP_BUILD:-}/native/external/psizam-wasmtime/cargo/release/libpsizam_wasmtime_shim.a}"

pinned="$(sed -n '/FetchContent_Declare(psizam/,/)/p' "$root/cmake/PsibaseDependencies.cmake" |
   sed -n 's/.*GIT_TAG \([0-9a-f]*\).*/\1/p')"
actual="$(git -C "$PSIZAM_DIR" rev-parse HEAD)"
if [ "$pinned" != "$actual" ]; then
   echo "psizam at $PSIZAM_DIR is $actual; psibase pins $pinned" >&2
   exit 1
fi
if [ -n "$(git -C "$PSIZAM_DIR" status --porcelain --untracked-files=no -- include wasmtime)" ]; then
   echo "psizam at $PSIZAM_DIR has local changes under include/ or wasmtime/" >&2
   exit 1
fi

if [ "${SHIM_BUILD:-0}" = 1 ]; then
   (cd "$PSIZAM_DIR/wasmtime/shim" &&
      CARGO_TARGET_DIR="$out/shim-target" cargo build --release --locked -j 6)
   SHIM_LIB="$out/shim-target/release/libpsizam_wasmtime_shim.a"
fi
if [ ! -f "$SHIM_LIB" ]; then
   echo "no shim library at $SHIM_LIB (set SHIM_LIB, or SHIM_BUILD=1)" >&2
   exit 1
fi
# The library says what it was built from; the Rust crate must name the same
# revision of the fork.
identity="$(strings -a "$SHIM_LIB" | grep -m1 'gofractally/wasmtime?rev=' || true)"
revision="$(sed -n 's/^pub const WASMTIME_REVISION: &str = "\(.*\)";/\1/p' "$here/../../src/engine/config.rs")"
case "$identity" in
   *"rev=$revision#$revision"*) ;;
   *)
      echo "the shim library is not built from wasmtime $revision: $identity" >&2
      exit 1
      ;;
esac

includes=(
   -I"$root/libraries/psibase/native/include"
   -I"$root/libraries/psibase/common/include"
   -I"$PSIBASE_DEPS/psio/cpp/include"
   -I"$PSIBASE_DEPS/psio/cpp/external/xxhash"
   -I"$SIMDJSON_INC"
   -I"$root/external/rapidjson/include"
)
while IFS= read -r dir; do
   includes+=(-I"$dir")
done < <(find "$root/packages" -type d -name include -not -path '*/node_modules/*' -not -path '*/target/*' | sort)
includes+=(
   -I"$PSIZAM_DIR/include"
   -I"$PSIZAM_DIR/external/softfloat/source/include"
   -I"$PSIBASE_DEPS/ucc/include"
   -I"$PSIBASE_DEPS/psitri/libraries/psitri_api/include"
   -I"$PSIBASE_DEPS/psitri/libraries/adb/include"
   -I"$PSIBASE_DEPS/psitri/libraries/sal/include"
   -I"$PSIBASE_DEPS/psitri/libraries/sal_art_ref/include"
   -I"$PSIBASE_DEPS/psitri/libraries/art/include"
)
# Empty when the build found the headers on the compiler's own search path.
# Nor is /usr/include named: it is on that path already, and naming it
# again puts it ahead of the C++ library's own headers, whose
# `#include_next <stdlib.h>` then finds nothing (libstdc++ on Linux).
for dir in "$BREW_INC" "$OPENSSL_INC"; do
   if [ -n "$dir" ] && [ "$dir" != /usr/include ]; then
      includes+=(-isystem "$dir")
   fi
done
# The defines of the psibase target in a PSIBASE_VM_BACKEND=WASMTIME build.
defines=(
   -DBOOST_ATOMIC_NO_LIB -DBOOST_CHRONO_NO_LIB -DBOOST_CONTAINER_NO_LIB -DBOOST_DATE_TIME_NO_LIB
   -DBOOST_FILESYSTEM_NO_LIB -DBOOST_LOG_NO_LIB -DBOOST_PROGRAM_OPTIONS_NO_LIB -DBOOST_REGEX_NO_LIB
   -DBOOST_THREAD_NO_LIB -DINLINE_LEVEL=5 -DPSIBASE_VM_WASMTIME -DPSIO_EXCEPTIONS_ENABLED=1
   -DPSIO_HAVE_SIMDJSON=1 -DPSIZAM_DISABLE_EH -DPSIZAM_ENABLE_WASMTIME_BACKEND -DPSIZAM_SOFTFLOAT
   -DSIMDJSON_THREADS_ENABLED=1 -DSOFTFLOAT_FAST_DIV32TO16 -DSOFTFLOAT_FAST_DIV64TO32
   -DSOFTFLOAT_FAST_INT64 -DSOFTFLOAT_ROUND_EVEN -DXXH_INLINE_ALL
)
flags=(-O2 -DNDEBUG -std=gnu++23 -fbracket-depth=1024)

"$CXX" "${flags[@]}" "${defines[@]}" "${includes[@]}" \
   -c "$root/libraries/psibase/native/src/PsizamPolicy.cpp" -o "$out/PsizamPolicy.o"
"$CXX" "${flags[@]}" "${defines[@]}" "${includes[@]}" \
   -c "$here/vm_reference.cpp" -o "$out/vm_reference.o"

nm -g "$out/PsizamPolicy.o" "$out/vm_reference.o" | sed -n 's/^[0-9a-f]* [TSDB] //p' | sort -u >"$out/defined.txt"
nm -u "$out/PsizamPolicy.o" "$out/vm_reference.o" | sed -n 's/^ *U //p; /^__*Z/p' | grep -E '^__?Z' | sort -u >"$out/undefined.txt"
{
   echo '#include <stdio.h>'
   echo '#include <stdlib.h>'
   n=0
   while IFS= read -r symbol; do
      if grep -Fxq -- "$symbol" "$out/defined.txt"; then
         continue
      fi
      demangled="$(c++filt "$symbol" 2>/dev/null || echo "$symbol")"
      case "$demangled" in
         psibase::* | psitri::* | sal::* | "vtable for psibase::"* | "typeinfo for psibase::"*) ;;
         *) continue ;;
      esac
      n=$((n + 1))
      echo "void stub_$n(void) __asm__(\"$symbol\");"
      echo "void stub_$n(void) { fputs(\"vm-reference: reached a stub: ${demangled//\"/}\\n\", stderr); abort(); }"
   done <"$out/undefined.txt"
} >"$out/stubs.c"
cc -O1 -c "$out/stubs.c" -o "$out/stubs.o"

# System libraries the Rust standard library needs (psizam/wasmtime/CMakeLists.txt).
system_libs=(-lpthread -ldl -lm)
if [ "$(uname -s)" = Darwin ]; then
   system_libs=(-liconv)
fi
"$CXX" "$out/vm_reference.o" "$out/PsizamPolicy.o" "$out/stubs.o" "$SHIM_LIB" "${system_libs[@]}" \
   -o "$out/vm-reference"
echo "$out/vm-reference"

#!/usr/bin/env bash
# Builds the C++ reference tool for psinode-vm: one scenario run on the engine
# stack the C++ node runs services on.
#
#   cpp-reference/build.sh        # writes cpp-reference/build/vm-reference
#
# What is linked:
#   - libraries/psibase/native/src/PsizamPolicy.cpp from this checkout,
#     compiled unmodified (the node's admission: the stack costs), exactly as
#     rust/psinode-admission/cpp-reference/build.sh compiles it; the psibase
#     symbols it refers to and never calls are generated as stubs that abort;
#   - vm_reference.cpp, over psizam's wasmtime_backend.hpp and psibase's
#     WasmtimeHost.hpp;
#   - the shim, libpsizam_wasmtime_shim.a. By default the one a psibase build
#     tree already holds (the library its psinode and psitest link; nothing
#     is written there). SHIM_LIB names another; SHIM_BUILD=1 builds it from
#     $PSIZAM_DIR/wasmtime/shim into cpp-reference/build/shim-target with
#     `cargo build --release --locked` (several minutes).
#
#   PSIZAM_DIR     psizam at the commit cmake/PsibaseDependencies.cmake pins
#   PSIBASE_DEPS   a directory with psio/, ucc/ and psitri/ checkouts
#   SIMDJSON_INC   simdjson's include directory
#   BREW_INC       where boost's headers are
#   OPENSSL_INC    where openssl's headers are
#   CXX            the compiler (clang++)
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
out="$here/build"
mkdir -p "$out"

: "${CXX:=clang++}"
: "${PSIZAM_DIR:=/Users/dlarimer/psizam-jit2-nan}"
: "${PSIBASE_DEPS:=/Users/dlarimer/psibase-tokens2/external}"
: "${SIMDJSON_INC:=/Users/dlarimer/psibase-cpp-reference/_deps/simdjson-src/include}"
: "${BREW_INC:=/opt/homebrew/include}"
: "${OPENSSL_INC:=/opt/homebrew/opt/openssl@3/include}"
: "${SHIM_LIB:=/Users/dlarimer/psibase-cpp-reference/native/external/psizam-wasmtime/cargo/release/libpsizam_wasmtime_shim.a}"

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
revision="$(sed -n 's/^pub const WASMTIME_REVISION: &str = "\(.*\)";/\1/p' "$here/../src/config.rs")"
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
   -isystem "$BREW_INC"
   -isystem "$OPENSSL_INC"
)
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
nm -u "$out/PsizamPolicy.o" "$out/vm_reference.o" | sed -n 's/^ *U //p; /^__Z/p' | grep '^__Z' | sort -u >"$out/undefined.txt"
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
"$CXX" "$out/vm_reference.o" "$out/PsizamPolicy.o" "$out/stubs.o" "$SHIM_LIB" -liconv \
   -o "$out/vm-reference"
echo "$out/vm-reference"

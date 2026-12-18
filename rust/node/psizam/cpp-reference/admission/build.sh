#!/usr/bin/env bash
# Builds the C++ reference tool for the admission of rust/node/psizam: the node's own
# admission (libraries/psibase/native/src/PsizamPolicy.cpp, compiled unmodified
# from this checkout) with a small main() in front of it.
#
#   cpp-reference/admission/build.sh              # writes cpp-reference/admission/build/admission-reference
#   SANITIZE=1 cpp-reference/admission/build.sh   # writes cpp-reference/admission/build-sanitize/admission-reference
#
# Nothing of the psibase CMake build is linked. The dependencies are headers
# only (psizam, psio, ucc, psitri, simdjson, rapidjson, boost, openssl);
# where they are is given by the variables below. The defaults are those of
# a checkout whose CMake build directory is PSINODE_CPP_BUILD: the configure
# step puts the pinned checkouts in external/ (the script checks psizam's
# commit) and simdjson in the build directory, and its CMakeCache.txt names
# the boost and openssl headers it found.
#
#   PSINODE_CPP_BUILD  the CMake build directory of this checkout; required
#                      unless SIMDJSON_INC, BREW_INC and OPENSSL_INC are given
#   PSIBASE_DEPS   a directory with psio/, ucc/, psitri/ and psizam/ checkouts
#                  (default: this tree's external/)
#   PSIZAM_DIR     psizam at the pinned commit (default: $PSIBASE_DEPS/psizam)
#   SIMDJSON_INC   simdjson's include directory
#   BREW_INC       where boost's headers are
#   OPENSSL_INC    where openssl's headers are
#   CXX            the compiler, a clang (default: clang++, else the newest
#                  clang++-NN on PATH)
#   OUT            where the tool is written (default: cpp-reference/admission/build)
#
# The defines are those of the psibase target for PsizamPolicy.cpp in a
# PSIBASE_VM_BACKEND=WASMTIME build (the default backend), read from the
# build.ninja of such a build; external/psizam-core.cmake sets
# PSIZAM_SOFTFLOAT and PSIZAM_DISABLE_EH, which are the two that change what
# the parser accepts (PSIZAM_DISABLE_EH turns exception handling off whatever
# the options say).
#
# How it links without libpsibase: PsizamPolicy.cpp refers to symbols that
# admission never calls (the bodies of the host functions, whose C++
# signatures the import table is derived from; the AOT cache). The script
# lists the object's undefined psibase/psitri symbols with nm and generates a
# definition for each that aborts (build/stubs.c). The admission code itself is
# the real object file, not a copy.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../../../.." && pwd)"
# SANITIZE=1 builds build-sanitize/admission-reference instead, with
# AddressSanitizer and UndefinedBehaviorSanitizer and no recovery: the tool
# then dies on what would otherwise be silent undefined behaviour in the C++
# parser, and the differential test reports the module as a CRASH.
out="${OUT:-$here/build}"
sanitize=()
if [ "${SANITIZE:-0}" = 1 ]; then
   out="${OUT:-$here/build-sanitize}"
   # SANITIZE_SKIP names checks to leave out (for example "enum"), to look
   # past a finding that every other one would hide behind.
   sanitize=(-fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -g)
   if [ -n "${SANITIZE_SKIP:-}" ]; then
      sanitize+=("-fno-sanitize=$SANITIZE_SKIP")
   fi
fi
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
if [ -z "${SIMDJSON_INC:-}" ] || [ -z "${BREW_INC:-}" ] || [ -z "${OPENSSL_INC:-}" ]; then
   if [ -z "${PSINODE_CPP_BUILD:-}" ] || [ ! -f "$PSINODE_CPP_BUILD/CMakeCache.txt" ]; then
      echo "PSINODE_CPP_BUILD must name the CMake build directory of this checkout" >&2
      echo "(or give SIMDJSON_INC, BREW_INC and OPENSSL_INC)" >&2
      exit 1
   fi
fi
: "${SIMDJSON_INC:=$PSINODE_CPP_BUILD/_deps/simdjson-src/include}"
: "${BREW_INC:=$(cache_value Boost_INCLUDE_DIR)}"
: "${OPENSSL_INC:=$(cache_value OPENSSL_INCLUDE_DIR)}"

pinned="$(sed -n '/FetchContent_Declare(psizam/,/)/p' "$root/cmake/PsibaseDependencies.cmake" |
   sed -n 's/.*GIT_TAG \([0-9a-f]*\).*/\1/p')"
actual="$(git -C "$PSIZAM_DIR" rev-parse HEAD)"
if [ "$pinned" != "$actual" ]; then
   echo "psizam at $PSIZAM_DIR is $actual; psibase pins $pinned" >&2
   exit 1
fi
if [ -n "$(git -C "$PSIZAM_DIR" status --porcelain --untracked-files=no -- include)" ]; then
   echo "psizam at $PSIZAM_DIR has local changes under include/" >&2
   exit 1
fi

includes=(
   -I"$root/libraries/psibase/native/include"
   -I"$root/libraries/psibase/common/include"
   -I"$PSIBASE_DEPS/psio/cpp/include"
   -I"$PSIBASE_DEPS/psio/cpp/external/xxhash"
   -I"$SIMDJSON_INC"
   -I"$root/external/rapidjson/include"
)
# The psibase target sees the include directory of every package.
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
defines=(
   -DBOOST_ATOMIC_NO_LIB -DBOOST_CHRONO_NO_LIB -DBOOST_CONTAINER_NO_LIB -DBOOST_DATE_TIME_NO_LIB
   -DBOOST_FILESYSTEM_NO_LIB -DBOOST_LOG_NO_LIB -DBOOST_PROGRAM_OPTIONS_NO_LIB -DBOOST_REGEX_NO_LIB
   -DBOOST_THREAD_NO_LIB -DINLINE_LEVEL=5 -DPSIBASE_VM_WASMTIME -DPSIO_EXCEPTIONS_ENABLED=1
   -DPSIO_HAVE_SIMDJSON=1 -DPSIZAM_DISABLE_EH -DPSIZAM_ENABLE_WASMTIME_BACKEND -DPSIZAM_SOFTFLOAT
   -DSIMDJSON_THREADS_ENABLED=1 -DSOFTFLOAT_FAST_DIV32TO16 -DSOFTFLOAT_FAST_DIV64TO32
   -DSOFTFLOAT_FAST_INT64 -DSOFTFLOAT_ROUND_EVEN -DXXH_INLINE_ALL
)
flags=(-O2 -DNDEBUG -std=gnu++23 -fbracket-depth=1024 ${sanitize[@]+"${sanitize[@]}"})

"$CXX" "${flags[@]}" "${defines[@]}" "${includes[@]}" \
   -c "$root/libraries/psibase/native/src/PsizamPolicy.cpp" -o "$out/PsizamPolicy.o"
"$CXX" "${flags[@]}" "${defines[@]}" "${includes[@]}" \
   -c "$here/admission_reference.cpp" -o "$out/admission_reference.o"

# Every symbol the two objects leave undefined that is not the C or C++
# runtime's: defined here to abort, so that reaching one is loud.
nm -g "$out/PsizamPolicy.o" "$out/admission_reference.o" | sed -n 's/^[0-9a-f]* [TSDB] //p' | sort -u >"$out/defined.txt"
nm -u "$out/PsizamPolicy.o" "$out/admission_reference.o" | sed -n 's/^ *U //p; /^__*Z/p' | grep -E '^__?Z' | sort -u >"$out/undefined.txt"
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
      # On Mach-O the assembler name is the symbol as nm prints it.
      echo "void stub_$n(void) __asm__(\"$symbol\");"
      echo "void stub_$n(void) { fputs(\"admission-reference: reached a stub: ${demangled//\"/}\\n\", stderr); abort(); }"
   done <"$out/undefined.txt"
} >"$out/stubs.c"
cc -O1 -c "$out/stubs.c" -o "$out/stubs.o"

"$CXX" ${sanitize[@]+"${sanitize[@]}"} "$out/admission_reference.o" "$out/PsizamPolicy.o" "$out/stubs.o" \
   -o "$out/admission-reference"
echo "$out/admission-reference"

# One build directory, as far as the libraries of cmake/WasmDeps.cmake go:
# what wasm/CMakeLists.txt does for zlib, with a made-up library that no
# compiler builds. run.cmake starts it.
#
#   cmake -DTREE=<source tree> -DBUILD=<build directory>
#         -DARCHIVES=<directory of made-up-1.tar> -DCOUNT=<file> -DSLEEP=<seconds>
#         [-DPSIBASE_WASM_DEPS_DIR=<value>] -P one-build.cmake
#
# The made-up build script adds a line to COUNT each time it runs, waits
# SLEEP seconds, and installs the two files of the archive.
cmake_minimum_required(VERSION 3.16.3)

include(${TREE}/cmake/WasmDeps.cmake)
message("folder=[${PSIBASE_WASM_DEPS_DIR}]")

set(DEP_URL file://${ARCHIVES})
set(DEP_PREFIX ${BUILD}/deps)
set(DEP_BUILD_JOBS 1)
set(DEP_COMPILER_VERSION "made-up compiler 1")
set(CMAKE_C_COMPILER made-up-cc)
set(CMAKE_CXX_COMPILER made-up-c++)

file(SHA256 ${ARCHIVES}/made-up-1.tar sha256)
build_dep(made-up-1 made-up-1.tar ${sha256} lib/libmade-up.a "\
       echo built >> ${COUNT}                       \
    && sleep ${SLEEP}                               \
    && tar xf <ARCHIVE>                             \
    && mkdir -p <PREFIX>/lib <PREFIX>/include       \
    && cp made-up-1/libmade-up.a <PREFIX>/lib/      \
    && cp made-up-1/made-up.h <PREFIX>/include/     \
")

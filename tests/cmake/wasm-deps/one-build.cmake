# One build directory, as far as the libraries of cmake/WasmDeps.cmake go:
# what wasm/CMakeLists.txt does for zlib, with a made-up library that no
# compiler builds. run.cmake starts it.
#
#   cmake -DTREE=<source tree> -DBUILD=<build directory>
#         -DARCHIVES=<directory of made-up-1.tar> -DCOUNT=<file> -DSLEEP=<seconds>
#         [-DADDRESS=<directory the archive is fetched from, if not ARCHIVES>]
#         [-DPSIBASE_WASM_DEPS_DIR=<value>] [-DPSIBASE_WASM_DEPS_JOBS=<value>]
#         -P one-build.cmake
#
# The made-up build script adds a line to COUNT each time it runs, writes the
# number of jobs it was given to COUNT.jobs, waits SLEEP seconds, and installs
# the two files of the archive.
#
# Three files beside COUNT steer the script from outside. It is then the same
# script in every run of a case, and so the same entry of the directory:
#   COUNT.cut    it installs half a library and kills the cmake that runs it
#                (a run that is cut short)
#   COUNT.fail   it installs half a library, says so and fails
#   COUNT.empty  it installs nothing and ends well
cmake_minimum_required(VERSION 3.16.3)

include(${TREE}/cmake/WasmDeps.cmake)
message("folder=[${PSIBASE_WASM_DEPS_DIR}]")

if(NOT DEFINED ADDRESS)
    set(ADDRESS ${ARCHIVES})
endif()
set(DEP_URL file://${ADDRESS})
set(DEP_PREFIX ${BUILD}/deps)
set(DEP_COMPILER_VERSION "made-up compiler 1")
set(CMAKE_C_COMPILER made-up-cc)
set(CMAKE_CXX_COMPILER made-up-c++)

# (the cmake that runs the script is its parent; it is killed only if it is
# a cmake)
file(SHA256 ${ARCHIVES}/made-up-1.tar sha256)
build_dep(made-up-1 made-up-1.tar ${sha256} lib/libmade-up.a "\
       echo built >> ${COUNT}                                               \
    && echo <JOBS> > ${COUNT}.jobs                                          \
    && sleep ${SLEEP}                                                       \
    && tar xf <ARCHIVE>                                                     \
    && mkdir -p <PREFIX>/lib <PREFIX>/include                               \
    && ( ! test -e ${COUNT}.cut || (                                        \
               echo half > <PREFIX>/lib/libmade-up.a                        \
            && ps -o comm= -p $PPID | grep -q cmake                         \
            && kill -9 $PPID                                                \
            && false ) )                                                    \
    && ( ! test -e ${COUNT}.fail || (                                       \
               echo half > <PREFIX>/lib/libmade-up.a                        \
            && echo the made-up build went wrong                            \
            && false ) )                                                    \
    && ( test -e ${COUNT}.empty || (                                        \
               cp made-up-1/libmade-up.a <PREFIX>/lib/                      \
            && cp made-up-1/made-up.h <PREFIX>/include/ ) )                 \
")

cmake_minimum_required(VERSION 3.16.3)
cmake_policy(VERSION 3.16)
project(wasm)
enable_testing()

set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

set(IS_WASM YES)
set(BUILD_STATIC ON)
get_filename_component(ROOT_SOURCE_DIR ${CMAKE_SOURCE_DIR}/.. ABSOLUTE)
get_filename_component(ROOT_BINARY_DIR ${CMAKE_BINARY_DIR}/.. ABSOLUTE)

set(CMAKE_CXX_STANDARD 23)
# No target here uses C++ modules. Without this, newer CMake asks the WASI SDK
# for clang-scan-deps, which it does not ship.
set(CMAKE_CXX_SCAN_FOR_MODULES OFF)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

option(FORCE_COLORED_OUTPUT "Always produce ANSI-colored output" TRUE)
if(${FORCE_COLORED_OUTPUT})
    add_compile_options(-fcolor-diagnostics)
endif()

option(BUILD_RELEASE_WASM "Build release wasms" ON)
option(BUILD_DEBUG_WASM "Build debug wasms" OFF)

# Services are compiled with wide arithmetic, which binaryen reads from version
# 133. The tool that post-processes them is wasm-opt, and it is run by name:
# by clang when it links, and by sdk/psibase-wasm-opt. So the copy to check is
# the first one on PATH and nothing else. A plain find_program looks in
# CMAKE_PREFIX_PATH and the system directories first, and would report a copy
# the build never runs (or miss an old one that it does).
unset(PSIBASE_WASM_OPT CACHE)
find_program(PSIBASE_WASM_OPT wasm-opt PATHS ENV PATH NO_DEFAULT_PATH)
if(NOT PSIBASE_WASM_OPT)
    message(FATAL_ERROR "wasm-opt (binaryen 133 or newer) must be on PATH to build the services")
endif()
execute_process(COMMAND ${PSIBASE_WASM_OPT} --version
    OUTPUT_VARIABLE binaryen_version_text OUTPUT_STRIP_TRAILING_WHITESPACE)
string(REGEX MATCH "version ([0-9]+)" binaryen_version_match "${binaryen_version_text}")
if(NOT CMAKE_MATCH_1 OR CMAKE_MATCH_1 LESS 133)
    message(FATAL_ERROR
        "${PSIBASE_WASM_OPT} is '${binaryen_version_text}'. binaryen 133 or newer is "
        "required: older versions cannot read the wide-arithmetic instructions services are "
        "compiled with. Put a newer binaryen first on PATH.")
endif()
message(STATUS "binaryen: ${PSIBASE_WASM_OPT} (${binaryen_version_text})")

# Point to psidk-config.cmake to allow documentation examples to build
set(psidk_DIR ${CMAKE_SOURCE_DIR})

# The tester the main project chose (PSIBASE_TESTER, the top CMakeLists.txt):
# every schema step and every test here runs ${PSIBASE_TESTER_EXECUTABLE}, and
# a test adds ${PSIBASE_TESTER_ENVIRONMENT} to its environment (psitest-rs
# runs from the cargo target directory and is told where the build's packages
# are).
if(NOT PSIBASE_TESTER_EXECUTABLE)
    message(FATAL_ERROR "PSIBASE_TESTER_EXECUTABLE is not set: this project is configured by the main one, which chooses the tester (PSIBASE_TESTER)")
endif()
set(PSIBASE_TESTER_ENVIRONMENT)
if(PSIBASE_TESTER STREQUAL "rust")
    set(PSIBASE_TESTER_ENVIRONMENT PSIBASE_DATADIR=${ROOT_BINARY_DIR}/share/psibase)
endif()

# The services that are written in C++ and in Rust, and the form of each
# that this build packs (PSIBASE_FORM_<Name>, with the main project's
# values): ../cmake/ServiceForms.cmake.
include(${ROOT_SOURCE_DIR}/cmake/ServiceForms.cmake)

function(native_test N)
endfunction()

# What only the tests need is not part of the default build
# (gofractally/psibase#3523): the test programs, the test services and the
# schema generators of those services. A build is mostly made for the
# packages, and these were half of its work. The target wasm-tests builds
# them all; each one keeps its own target too (Accounts-test, Nest, ...).
#
# The main project has a target of the same name, which builds this one and
# the test packages, and ctest builds that before any entry that reads a
# test program, a test service or a test package: such an entry requires the
# fixture wasm-tests (its setup is the entry build-wasm-tests of
# rust/CMakeLists.txt). By hand, in the main build directory:
#   cmake --build . --target wasm-tests
#
# wasm-node-tests is a few of them: the test services that the Rust node's
# own crate tests read (rust/CMakeLists.txt, rust-node-crates; the services
# are named in packages/CMakeLists.txt). Those tests run no test program,
# and their fixture, wasm-node-tests, builds no more than these. Each of
# them is built by wasm-tests as well.
#
# wasm_test_only(<target>...): the targets leave `all` and join wasm-tests.
add_custom_target(wasm-tests)
add_custom_target(wasm-node-tests)
function(wasm_test_only)
    set_target_properties(${ARGN} PROPERTIES EXCLUDE_FROM_ALL ON)
    add_dependencies(wasm-tests ${ARGN})
endfunction()

# wasm_test_only_service(<service>): a test service, with its schema
# generator and its schema where it has them (psibase_schema).
function(wasm_test_only_service service)
    wasm_test_only(${service})
    if(TARGET ${service}-schema)
        wasm_test_only(${service}-schema-gen ${service}-schema)
    endif()
endfunction()

# One form per service (gofractally/psibase#3523): a service that is
# written in C++ and in Rust is packed in one form, and the default build
# compiles no other. ../cmake/ServiceForms.cmake lists those services.
#
# psibase_cpp_form(<target> <Name>): call it for the C++ form of a service
# where psibase_schema(<target> ...) would be called (<target> is <Name>,
# or <Name>-debug). For a service that has no Rust form, and for one this
# build packs in its C++ form, it is psibase_schema: the module is part of
# the default build, and so is its schema, at the top of the build folder.
# Where the build packs the Rust form, no schema is generated (nothing
# would read it) and the module leaves `all` for wasm-tests: tests give a
# chain the C++ module by its name (VerifyK1.wasm, VerifyBls.wasm, ...),
# and the C++ form is then still compiled by some build.
#
# With PSIBASE_BUILD_CPP_NODE, the module of a service the list marks
# CPP_NODE_TESTS stays in the default build whatever form is packed, as
# MockTransact does (../packages/CMakeLists.txt): the tests of the node
# program written in C++ read it by name, and their entries have no
# fixture. Its schema is still not generated.
#
# Where the list says that the C++ form of the service is not built
# (CPP_NOT_BUILT: AuthSig, Producers), a call of this stops the configure:
# no target of that form is declared until the list says otherwise. Which
# of these holds is decided beside the list
# (psibase_service_form_cpp_place).
function(psibase_cpp_form target name)
    psibase_service_form_cpp_place(${name} place)
    if(place STREQUAL "packed")
        psibase_schema(${target} OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    elseif(place STREQUAL "tests")
        wasm_test_only(${target})
    endif()
    # (node-tests: the module stays where it is, in the default build)
endfunction()

# wasm_test_only_directory(<directory>): every target of a directory that
# holds nothing but tests, and of the directories below it. Call it after
# the add_subdirectory of that directory.
function(wasm_test_only_directory directory)
    get_property(targets DIRECTORY ${directory} PROPERTY BUILDSYSTEM_TARGETS)
    foreach(target IN LISTS targets)
        get_target_property(type ${target} TYPE)
        # (an interface library is headers and options: nothing is built)
        if(NOT type STREQUAL "INTERFACE_LIBRARY")
            wasm_test_only(${target})
        endif()
    endforeach()
    get_property(below DIRECTORY ${directory} PROPERTY SUBDIRECTORIES)
    foreach(subdirectory IN LISTS below)
        wasm_test_only_directory(${subdirectory})
    endforeach()
endfunction()

function(add_wasm_test N)
    add_test(
        NAME t-${N}
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND ${PSIBASE_TESTER_EXECUTABLE} -v ${N}.wasm -s
    )
    set_tests_properties(t-${N} PROPERTIES
        ENVIRONMENT "NODE_PATH=dist;${PSIBASE_TESTER_ENVIRONMENT}"
        FIXTURES_REQUIRED wasm-tests)
endfunction()

function(add_wasm_test_release N)
    if(BUILD_RELEASE_WASM)
        add_wasm_test(${N})
    endif()
endfunction()

function(native_and_wasm_test N)
    add_test(
        NAME t-${N}
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND ${PSIBASE_TESTER_EXECUTABLE} ${N}.wasm -s
    )
    set_tests_properties(t-${N} PROPERTIES
        ENVIRONMENT "NODE_PATH=dist;${PSIBASE_TESTER_ENVIRONMENT}"
        FIXTURES_REQUIRED wasm-tests)
endfunction()

function(copy_headers from to)
    file(GLOB foo
        ${CMAKE_CURRENT_SOURCE_DIR}/${from}/*.h
        ${CMAKE_CURRENT_SOURCE_DIR}/${from}/*.hpp
        ${CMAKE_CURRENT_SOURCE_DIR}/${from}/*.hxx
    )
    file(COPY ${foo} DESTINATION ${ROOT_BINARY_DIR}/psidk/${to})
endfunction()

macro(conditional_add)
    if(BUILD_RELEASE_WASM)
        add("")
    endif()
    if(BUILD_DEBUG_WASM)
        add("-debug")
    endif()
endmacro()

include(GNUInstallDirs)
install(FILES ${ROOT_SOURCE_DIR}/LICENSE DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/licenses COMPONENT libpsibase)

# Wide arithmetic (i64.add128, i64.mul_wide_u, ...) is part of the instruction
# set every psibase engine executes; 128-bit math compiles to it directly.
#
# No -msimd128: the code a claim names (a signature checker) may hold no
# vector operator, and with the flag the compiler writes them for plain
# copies. No source here uses one, so no service is built with them
# (gofractally/psibase#3410).
set(WASM_FEATURES -msign-ext -mnontrapping-fptoint -mbulk-memory -mwide-arithmetic)

add_library(wasm-base INTERFACE)
target_compile_options(wasm-base INTERFACE ${WASM_FEATURES} -fno-exceptions -DCOMPILING_WASM -mthread-model single -O3)
target_link_options(wasm-base INTERFACE ${WASM_FEATURES} -B${ROOT_SOURCE_DIR}/libraries/psibase/sdk/psibase- -Wl,--strip-all -O3 -L${ROOT_BINARY_DIR}/wasm/deps/lib)

# The console is a debug import (doc/consensus/host-api.md, section 6): a
# service built in debug writes to it, one built in release generates nothing
# for console output and does not import it. PSIBASE_DEBUG_CONSOLE is what the
# SDK's sources ask; a target of a node-local service, which may log on any
# chain, can define it for its release build as well.
add_library(wasm-base-debug INTERFACE)
target_compile_options(wasm-base-debug INTERFACE ${WASM_FEATURES} -fno-exceptions -DCOMPILING_WASM -DPSIBASE_DEBUG_CONSOLE -mthread-model single -ggdb)
target_link_options(wasm-base-debug INTERFACE ${WASM_FEATURES} -ggdb -L${ROOT_BINARY_DIR}/wasm/deps/lib)

# No path of this machine in what is compiled.
#
# The name of a file is in the code wherever the code asks for it (__FILE__:
# the message of an assertion, a test's place in Catch2's registry), and it is
# the name the compiler was given: an absolute path, or what a compiler cache
# with a base directory made of that path, which is the path from the
# directory the compiler runs in. So the bytes of a service depended on where
# the tree is, on where the build directory is and what it is called, and on
# the cache's settings.
#
# file_prefix_maps(<variable> <directory> <name>) gives the options that name
# a file under <directory> by <name> and its path below <directory>, for both
# of those forms. <name> is empty or ends in a slash. (The compiler runs in
# the top directory of this build. A file below that directory is given to it
# by its path from there when a cache has a base directory: nothing is
# mapped for that form when <directory> is that directory itself, so its
# files are named from there, and the absolute form is mapped to the same.)
#
# Where several directories match, the compiler takes the longest: an include
# directory of the tree below is named as it is installed, any other file of
# the tree from the top of the tree.
#
# (ccache files an object under the fact that a -ffile-prefix-map is given,
# not under its value: an object is still found from another directory, and
# a change of only a value here does not compile again what a cache holds.)
function(file_prefix_maps variable directory name)
    get_filename_component(full ${directory} ABSOLUTE)
    set(maps -ffile-prefix-map=${full}/=${name})
    file(RELATIVE_PATH relative ${CMAKE_BINARY_DIR} ${full})
    # (the path to a directory above ends in a slash: "../../")
    string(REGEX REPLACE "/+$" "" relative "${relative}")
    if(NOT relative STREQUAL "")
        list(APPEND maps -ffile-prefix-map=${relative}/=${name})
    endif()
    set(${variable} ${maps} PARENT_SCOPE)
endfunction()

# Every file of the tree is named from the top of the tree
# (libraries/psibase/common/src/base64.cpp), every file of this build
# directory from this build directory (boost/boost/..., deps/include/...),
# a file of the compiler's from "wasi-sdk" (debug information names the
# directory of its own headers, wasi-sdk/lib/clang/<version>/include) and a
# header of the sysroot from "wasi-sysroot".
#
# The order is from the outer directory to the inner one, and the include
# directories of a target come after these: for a file's name in the code
# the compiler takes the longest directory that matches, for debug
# information the last one given.
file_prefix_maps(tree_prefix_maps ${ROOT_SOURCE_DIR} "")
file_prefix_maps(build_prefix_maps ${CMAKE_BINARY_DIR} "")
add_compile_options(${tree_prefix_maps} ${build_prefix_maps})
if(WASI_SDK_PREFIX)
    file_prefix_maps(sdk_prefix_maps ${WASI_SDK_PREFIX} wasi-sdk/)
    add_compile_options(${sdk_prefix_maps})
endif()
if(CMAKE_SYSROOT)
    file_prefix_maps(sysroot_prefix_maps ${CMAKE_SYSROOT} wasi-sysroot/)
    add_compile_options(${sysroot_prefix_maps})
endif()
# Debug information also names the directory the compiler ran in, which is
# this build directory: "." in its place.
target_compile_options(wasm-base-debug INTERFACE -fdebug-compilation-dir=.)

function(target_mapped_include_directories target type)
    foreach(dir IN LISTS ARGN)
        # (The directory is given to the compiler by its own path, with no
        # ".." in it: a header is named by the path the compiler was given,
        # and that is the path that is mapped.)
        get_filename_component(full ${dir} ABSOLUTE)
        target_include_directories(${target} ${type} ${full})
        file_prefix_maps(maps ${full} ${CMAKE_INSTALL_FULL_INCLUDEDIR}/)
        target_compile_options(${target} ${type} ${maps})
    endforeach()
endfunction()

set(DEP_URL https://github.com/gofractally/psibase/releases/download/deps)
set(GMP_ARCHIVE gmp-6.2.1.tar.zst)
set(GMP_EXTRACTED gmp-6.2.1)
set(GMP_SHA256 8a0c3596c09855450eb67f6e81c5fb6a10babfc4a803d012a877b54c430ea66b)
set(OPENSSL_ARCHIVE openssl-3.0.7.tar.gz)
set(OPENSSL_EXTRACTED openssl-3.0.7)
set(OPENSSL_SHA256 83049d042a260e696f62406ac5c08bf706fd84383f945cf21bd61e9ed95c396e)
set(ZLIB_ARCHIVE zlib-1.2.13.tar.gz)
set(ZLIB_EXTRACTED zlib-1.2.13)
set(ZLIB_SHA256 b3a24de97a8fdbc835b9833169501030b8977031bcb54b3b3ac13740f846ab30)
set(DEP_PREFIX ${CMAKE_BINARY_DIR}/deps)

# The directory the libraries below are kept in for every build directory of
# a machine (PSIBASE_WASM_DEPS_DIR), the number of jobs of the build of one
# (PSIBASE_WASM_DEPS_JOBS, <JOBS> in the scripts below), and the functions
# that fetch and build them: download, dep_archive and build_dep. A build
# that fails stops CMake.
include(${ROOT_SOURCE_DIR}/cmake/WasmDeps.cmake)

# The compiler, as far as a library built in the shared directory is filed
# under it. Where it is and the sysroot are in the library's script; this is
# its version, for an SDK that is replaced where it stands.
set(DEP_COMPILER_VERSION)
if(PSIBASE_WASM_DEPS_DIR)
    execute_process(COMMAND ${CMAKE_C_COMPILER} --version OUTPUT_VARIABLE DEP_COMPILER_VERSION)
    if(EXISTS ${WASI_SDK_PREFIX}/VERSION)
        file(READ ${WASI_SDK_PREFIX}/VERSION wasi_sdk_version)
        string(APPEND DEP_COMPILER_VERSION "${wasi_sdk_version}")
    endif()
endif()

build_dep(${ZLIB_EXTRACTED} ${ZLIB_ARCHIVE} ${ZLIB_SHA256} lib/libz.a "\
       rm -rf ${ZLIB_EXTRACTED}                                             \
    && tar xf <ARCHIVE>                                                     \
    && cd ${ZLIB_EXTRACTED}                                                 \
    && export CC=\"<CC>\"                                                   \
    && export CXX=\"<CXX>\"                                                 \
    && export AR=${CMAKE_AR}                                                \
    && export RANLIB=${CMAKE_RANLIB}                                        \
    && export CFLAGS=\"--sysroot=${CMAKE_SYSROOT} --target=wasm32-wasip1\"  \
    && export uname=wasi                                                    \
    && ./configure --prefix=<PREFIX> --static                               \
    && make -j<JOBS>                                                        \
    && make -j<JOBS> install                                                \
")

build_dep(${GMP_EXTRACTED} ${GMP_ARCHIVE} ${GMP_SHA256} lib/libgmp.a "\
       rm -rf ${GMP_EXTRACTED}                                                      \
    && tar --zstd -xf <ARCHIVE>                                                     \
    && cd ${GMP_EXTRACTED}                                                          \
    && ./configure                                                                  \
        CC=\"<CC>\"                                                                 \
        AR=${CMAKE_AR}                                                              \
        RANLIB=${CMAKE_RANLIB}                                                      \
        CFLAGS=\"--sysroot=${CMAKE_SYSROOT} -D_WASI_EMULATED_SIGNAL --target=wasm32-wasip1\"               \
        LDFLAGS=-lwasi-emulated-signal                                              \
        --prefix=<PREFIX>                                                           \
        --host none                                                                 \
        --disable-assembly                                                          \
    && make -j<JOBS>                                                                \
    && make -j<JOBS> install                                                        \
")

# OpenSSL writes into libcrypto.a the place it is installed in (OPENSSLDIR and
# the like), the command line of its compiler and the time of its build. So
# that the library is the same bytes wherever and whenever it is built:
# - it is configured for the place the SDK is installed in, and installed
#   into <PREFIX> by DESTDIR;
# - its build information (crypto/buildinf.h, which its makefile makes only
#   when it is not there) is written here: the flags that name no path, and
#   the day of the release for the time of the build.
set(OPENSSL_FLAGS "--target=wasm32-wasip1 -D_WASI_EMULATED_SIGNAL -D_WASI_EMULATED_PROCESS_CLOCKS -DNO_SYSLOG -DOPENSSL_NO_SECURE_MEMORY -Wno-error=implicit-function-declaration")
set(OPENSSL_BUILD_FLAGS "--sysroot=${CMAKE_SYSROOT} ${OPENSSL_FLAGS}")
get_filename_component(OPENSSL_INSTALLED ${CMAKE_INSTALL_FULL_LIBDIR} DIRECTORY)
# (2022-11-01, the day of 3.0.7)
set(OPENSSL_DATE 1667260800)
build_dep(${OPENSSL_EXTRACTED} ${OPENSSL_ARCHIVE} ${OPENSSL_SHA256} lib/libssl.a "\
       rm -rf ${OPENSSL_EXTRACTED}                                                  \
    && tar xf <ARCHIVE>                                                             \
    && cd ${OPENSSL_EXTRACTED}                                                      \
    && perl ./Configure linux-generic32                                             \
        --prefix=${OPENSSL_INSTALLED}                                               \
        --openssldir=${OPENSSL_INSTALLED}/ssl                                       \
        no-afalgeng no-asm no-autoalginit no-autoerrinit no-autoload-config no-dso no-async no-shared no-sock no-tests no-threads no-ui       \
        CC=\"<CC>\"                                                                 \
        CXX=\"<CXX>\"                                                               \
        AR=${CMAKE_AR}                                                              \
        RANLIB=${CMAKE_RANLIB}                                                      \
        CFLAGS=\"${OPENSSL_BUILD_FLAGS}\"                                           \
        CXXFLAGS=\"${OPENSSL_BUILD_FLAGS}\"                                         \
    && SOURCE_DATE_EPOCH=${OPENSSL_DATE} perl util/mkbuildinf.pl \"clang ${OPENSSL_FLAGS}\" linux-generic32 > crypto/buildinf.h \
    && make -j<JOBS> DESTDIR=<PREFIX>/openssl-staged install_dev install_engines    \
    && mkdir -p <PREFIX>/lib <PREFIX>/include                                       \
    && cp -R <PREFIX>/openssl-staged${OPENSSL_INSTALLED}/lib/. <PREFIX>/lib/        \
    && cp -R <PREFIX>/openssl-staged${OPENSSL_INSTALLED}/include/. <PREFIX>/include/ \
    && rm -rf <PREFIX>/openssl-staged                                               \
")

# For generating the schema
include(../libraries/psibase/sdk/pack_service.cmake)

add_subdirectory(../external external)
add_subdirectory(boost)
add_subdirectory(sqlite3)
add_subdirectory(../libraries libraries)
add_subdirectory(../packages packages)
add_subdirectory(../programs programs)

install(FILES ${DEP_PREFIX}/lib/libcrypto.a ${DEP_PREFIX}/lib/libz.a TYPE LIB COMPONENT libpsibase)

# With a single slot, almost every service instance of a transaction is one the
# wasmtime engine's pool cannot provide, so this runs the path that creates
# instances without it. Engines other than wasmtime ignore the variable.
if(BUILD_RELEASE_WASM)
    add_test(
        NAME t-TransferBench-test-one-pool-slot
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND ${PSIBASE_TESTER_EXECUTABLE} TransferBench-test.wasm -s
    )
    set_tests_properties(t-TransferBench-test-one-pool-slot PROPERTIES
        ENVIRONMENT "NODE_PATH=dist;PSIBASE_WASMTIME_POOL=1;${PSIBASE_TESTER_ENVIRONMENT}"
        FIXTURES_REQUIRED wasm-tests)
endif()

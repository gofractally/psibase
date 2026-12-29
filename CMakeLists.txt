cmake_minimum_required(VERSION 3.20)
cmake_policy(VERSION 3.16.3...3.31.6)
project(psibase)
include(ExternalProject)

# No target here uses C++ modules. With the policies of CMake 3.28 and later
# (cmake_policy above) every source of a target built as C++20 or later is
# scanned for them before it is compiled: a step for each source, and a step
# for each such target after every run of CMake. (wasm/CMakeLists.txt has the
# same line.)
set(CMAKE_CXX_SCAN_FOR_MODULES OFF)

if(CMAKE_BINARY_DIR STREQUAL CMAKE_CURRENT_SOURCE_DIR)
    message(FATAL_ERROR "Building in-source is not supported; create a build dir and remove ${CMAKE_SOURCE_DIR}/CMakeCache.txt and ${CMAKE_SOURCE_DIR}/CMakeFiles")
endif()

if(NOT DEFINED WASI_SDK_PREFIX AND DEFINED ENV{WASI_SDK_PREFIX})
    set(WASI_SDK_PREFIX $ENV{WASI_SDK_PREFIX})
endif()

if(NOT DEFINED ICU_LIBRARY_DIR )
    set(ICU_LIBRARY_DIR $ENV{ICU_LIBRARY_DIR})
endif()

option (FORCE_COLORED_OUTPUT "Always produce ANSI-colored output (GNU/Clang only)." TRUE)
if (${FORCE_COLORED_OUTPUT})
    if ("${CMAKE_CXX_COMPILER_ID}" STREQUAL "GNU")
       add_compile_options (-fdiagnostics-color=always)
    else ()
       add_compile_options(-fcolor-diagnostics)
    endif ()
endif ()

# Warnings fail the build: C and C++ here and in the wasm project (CMake 3.24
# and later), and Rust wherever cargo is started in the build directory, which
# is where cargo looks for this file. Cargo applies it to path crates only, not
# to registry or git dependencies, and builds nothing again because of it.
option(PSIBASE_WARNINGS_AS_ERRORS "Treat C, C++ and Rust warnings as errors" ON)
set(CMAKE_COMPILE_WARNING_AS_ERROR ${PSIBASE_WARNINGS_AS_ERRORS})
if(PSIBASE_WARNINGS_AS_ERRORS)
    file(WRITE ${CMAKE_BINARY_DIR}/.cargo/config.toml "[build]\nwarnings = \"deny\"\n")
else()
    file(REMOVE ${CMAKE_BINARY_DIR}/.cargo/config.toml)
endif()

file(WRITE ${CMAKE_BINARY_DIR}/CTestTestfile.cmake)

option(BUILD_STATIC "Build static binaries" OFF)
option(ENABLE_SSL "Build psinode with TLS support" ON)

# Homebrew keeps ICU outside the linker's default search path, and Boost's
# static libraries name it without one. Find it rather than leave every
# native link to fail with "library 'icudata' not found".
if(APPLE AND NOT ICU_LIBRARY_DIR)
    # `brew --prefix icu4c` names the newest formula even when an older one
    # is what is installed, so look for the library itself.
    execute_process(COMMAND brew --prefix
        OUTPUT_VARIABLE brew_prefix OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
    file(GLOB icu_candidates "${brew_prefix}/opt/icu4c/lib" "${brew_prefix}/opt/icu4c@*/lib"
        "/opt/homebrew/opt/icu4c*/lib" "/usr/local/opt/icu4c*/lib")
    foreach(candidate IN LISTS icu_candidates)
        file(GLOB icu_data "${candidate}/libicudata.*")
        if(icu_data)
            set(ICU_LIBRARY_DIR "${candidate}" CACHE PATH "Directory holding the ICU libraries")
            break()
        endif()
    endforeach()
endif()

set(USER_WORKSPACE_TARGET ${CMAKE_CURRENT_BINARY_DIR}/packages/user/target)
set(SYSTEM_WORKSPACE_TARGET ${CMAKE_CURRENT_BINARY_DIR}/packages/system/target)

# The tester: the program that runs test modules (t-*, rs-test-*) and the
# schema generators of the package build.
#
#   -DPSIBASE_TESTER=rust   psitest-rs, of the Rust node workspace (rust/node)
#   -DPSIBASE_TESTER=cpp    psitest (programs/psitest)
#
# Everything that runs the tester runs ${PSIBASE_TESTER_EXECUTABLE} and
# depends on the target psibase-tester; a test adds
# ${PSIBASE_TESTER_ENVIRONMENT} to its environment. Nothing names psitest or
# psitest-rs directly, and nothing is copied: psitest-rs runs from the cargo
# target directory, where no packages are beside it, so its tests are told
# where the build's packages are (PSIBASE_DATADIR).
#
# With rust, psitest (C++) is not part of `all`, is not installed, and its
# own tests are not registered.
set(PSIBASE_TESTER rust CACHE STRING "The tester the build and its tests run: rust (psitest-rs) or cpp (psitest)")
set_property(CACHE PSIBASE_TESTER PROPERTY STRINGS rust cpp)
if(NOT PSIBASE_TESTER MATCHES "^(rust|cpp)$")
    message(FATAL_ERROR "PSIBASE_TESTER is '${PSIBASE_TESTER}': it is rust (psitest-rs) or cpp (psitest)")
endif()

# The programs written in C++ that run natively: the node (programs/psinode,
# with psibase-precompile and psibase-delta-merge), its tester
# (programs/psitest), the two snapshot tools the tester runs
# (programs/snapshot, built as wasm) and the native libraries only they link
# (libraries/net, libraries/psibase_http, the native build of
# libraries/psibase), with their tests.
#
# OFF, the default: none of them is configured, built, tested, installed or
# packaged. The node program is the Rust one (rust/node) and the tester is
# psitest-rs. Services written in C++, the C++ service library and its wasm
# tests are built by the wasm compilers either way. The option is passed to
# the wasm project as PSIBASE_TESTER is.
option(PSIBASE_BUILD_CPP_NODE
    "Build the node program written in C++, its tester, its snapshot tools and their tests. On this branch these programs are not maintained and may not compile with it ON."
    OFF)
if(PSIBASE_TESTER STREQUAL "cpp" AND NOT PSIBASE_BUILD_CPP_NODE)
    message(FATAL_ERROR "PSIBASE_TESTER=cpp asks for the tester written in C++, which is built only with -DPSIBASE_BUILD_CPP_NODE=ON.")
endif()

# One form per service (gofractally/psibase#3523): the services that are
# written in C++ and in Rust, the form of each that a build packs, and the
# option that chooses the other (-DPSIBASE_FORM_<Name>=rust|cpp). The list,
# and what it holds a build to, is cmake/ServiceForms.cmake. The options are
# passed to the wasm project as PSIBASE_TESTER is.
include(cmake/ServiceForms.cmake)

# The Rust node workspace's tools (psinode-rs, psinode-replay, psitest-rs) are
# built by one cargo command into one target directory. The ctest entry
# rust-node-build-node (rust/CMakeLists.txt) runs the same command: built
# with other packages or features, cargo would link psitest-rs again each
# time the other command ran, and everything made with it would be made
# again.
set(PSIBASE_RUST_NODE_TARGET ${CMAKE_CURRENT_BINARY_DIR}/rust/rust-node-target)
set(PSIBASE_RUST_NODE_BUILD_COMMAND
    cargo build -r --locked --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/node/Cargo.toml
        --target-dir ${PSIBASE_RUST_NODE_TARGET}
        -p psinode -p psinode-replay -p psitest --features psinode/crash-points)

if(PSIBASE_TESTER STREQUAL "rust")
    set(PSIBASE_TESTER_EXECUTABLE "" CACHE FILEPATH "Prebuilt psitest-rs (otherwise built from source)")
    set(PSIBASE_TESTER_ENVIRONMENT PSIBASE_DATADIR=${CMAKE_CURRENT_BINARY_DIR}/share/psibase)
    if(PSIBASE_TESTER_EXECUTABLE)
        if(NOT EXISTS "${PSIBASE_TESTER_EXECUTABLE}" OR IS_DIRECTORY "${PSIBASE_TESTER_EXECUTABLE}")
            message(FATAL_ERROR "Missing prebuilt tester: ${PSIBASE_TESTER_EXECUTABLE}")
        endif()
        add_custom_target(psibase-tester DEPENDS "${PSIBASE_TESTER_EXECUTABLE}")
    else()
        set(PSIBASE_TESTER_EXECUTABLE ${PSIBASE_RUST_NODE_TARGET}/release/psitest-rs)
        # Let Cargo track its inputs, leaving the executable unchanged on a no-op build.
        add_custom_target(psibase-tester
            COMMAND ${PSIBASE_RUST_NODE_BUILD_COMMAND}
            BYPRODUCTS ${PSIBASE_TESTER_EXECUTABLE}
            COMMENT "Building psitest-rs (the Rust node workspace)"
            VERBATIM
        )
    endif()
    install(PROGRAMS ${PSIBASE_TESTER_EXECUTABLE} TYPE BIN COMPONENT Tester)
else()
    set(PSIBASE_TESTER_EXECUTABLE ${CMAKE_CURRENT_BINARY_DIR}/psitest)
    set(PSIBASE_TESTER_ENVIRONMENT)
    add_custom_target(psibase-tester)
    add_dependencies(psibase-tester psitest)
endif()
message(STATUS "psibase tester: ${PSIBASE_TESTER} (${PSIBASE_TESTER_EXECUTABLE})")

# The node program as it is installed (component ServerBin).
#
# The psinode-rs that the command above leaves in the build directory is the
# TEST build: `psinode/crash-points` compiles in three switches that the
# environment of the process arms (PSINODE_RS_CRASH_AFTER,
# PSINODE_RS_RUN_FAULT, PSINODE_RS_STORE_FAULT), by which the tests of the
# node kill it or make it fail at a chosen place. That program is never
# installed.
#
# The target rust-node-for-install builds the node and the tools an operator
# runs beside it WITHOUT that feature: the installed programs have no trace
# of the three switches. It has a target directory of its own: in the tests'
# directory the programs would be those of whichever of the two commands ran
# last, and what is made with them would be made again each time (see
# above). It is not part of the default build: the install of ServerBin
# builds it first and stops with the build's error when it fails, or when
# one of the programs is not there afterwards, before any is installed. No
# program is installed from the tests' directory in its place.
#
# Installed: psinode-rs; psinode-rs-create-snapshot and
# psinode-rs-load-snapshot (snapshot files); psinode-rs-truncate-block-log
# and psinode-rs-verify-store (the block log and the store of a stopped
# node); psinode-rs-delta-sync (a database brought to a node's head by its
# state deltas); psinode-replay (the blocks of a snapshot file or of a
# recording executed from an empty store and compared).
# Left in the build directory: psinode-rs-delta-bench and
# psinode-rs-delta-merge (a measurement and a comparison of two nodes' files,
# which the same command builds), psitest-rs (component Tester, above) and
# the tools of psinode-difftest.
#
# With PSIBASE_BUILD_CPP_NODE the node program written in C++ is installed
# beside them, as before (programs/psinode/CMakeLists.txt).
set(PSIBASE_RUST_NODE_INSTALL_TARGET ${CMAKE_CURRENT_BINARY_DIR}/rust/rust-node-install-target)
set(PSIBASE_RUST_NODE_INSTALL_PROGRAMS)
foreach(program IN ITEMS
        psinode-rs
        psinode-rs-create-snapshot
        psinode-rs-load-snapshot
        psinode-rs-truncate-block-log
        psinode-rs-verify-store
        psinode-rs-delta-sync
        psinode-replay)
    list(APPEND PSIBASE_RUST_NODE_INSTALL_PROGRAMS ${PSIBASE_RUST_NODE_INSTALL_TARGET}/release/${program})
endforeach()
add_custom_target(rust-node-for-install
    COMMAND cargo build -r --locked --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/node/Cargo.toml
        --target-dir ${PSIBASE_RUST_NODE_INSTALL_TARGET}
        -p psinode -p psinode-replay
    BYPRODUCTS ${PSIBASE_RUST_NODE_INSTALL_PROGRAMS}
    COMMENT "Building the Rust node for installation (without the test switches)"
    VERBATIM
)
install(CODE "
    execute_process(
        COMMAND \"${CMAKE_COMMAND}\" --build \"${CMAKE_BINARY_DIR}\" --target rust-node-for-install
        RESULT_VARIABLE rust_node_for_install_result)
    if(NOT rust_node_for_install_result EQUAL 0)
        message(FATAL_ERROR \"The target rust-node-for-install was not built (\${rust_node_for_install_result}): the node program is not installed. The build's error is above.\")
    endif()
    set(rust_node_for_install_programs \"${PSIBASE_RUST_NODE_INSTALL_PROGRAMS}\")
    foreach(program IN LISTS rust_node_for_install_programs)
        if(NOT EXISTS \"\${program}\")
            message(FATAL_ERROR \"The target rust-node-for-install left no \${program}: none of the node's programs is installed.\")
        endif()
    endforeach()
" COMPONENT ServerBin)
install(PROGRAMS ${PSIBASE_RUST_NODE_INSTALL_PROGRAMS} TYPE BIN COMPONENT ServerBin)

# The Rust tests also need the selected packager's path.
set(PSIBASE_CARGO_PSIBASE "" CACHE FILEPATH "Prebuilt cargo-psibase (otherwise built from source)")
if(PSIBASE_CARGO_PSIBASE)
    if(NOT EXISTS "${PSIBASE_CARGO_PSIBASE}" OR IS_DIRECTORY "${PSIBASE_CARGO_PSIBASE}")
        message(FATAL_ERROR "Missing prebuilt packager: ${PSIBASE_CARGO_PSIBASE}")
    endif()
    add_custom_target(cargo-psibase DEPENDS "${PSIBASE_CARGO_PSIBASE}")
else()
    set(PSIBASE_CARGO_PSIBASE ${CMAKE_CURRENT_BINARY_DIR}/rust/release/cargo-psibase)
    # FIRST INTO ITS TARGET DIRECTORY. <build>/rust is the target directory
    # of rust/'s workspace, and five other steps build into it: gen-cpp-doc,
    # md2man, SupervisorWasm, reserved-names and rust. cargo lets one build
    # at a time into a target directory and gives its lock to whichever asks
    # first, and every packaging step and every Rust service's build waits
    # for cargo-psibase. So each of the five is built after it
    # (`add_dependencies(<step> cargo-psibase)`, beside each of them). That
    # is an order and no more: nothing of cargo-psibase becomes an input of
    # theirs, and none of them is made again because cargo-psibase was. Its
    # cost: asked for alone, one of the five builds cargo-psibase first.
    # tools/build-time/check-rust-services.py holds a configured build to it.
    ExternalProject_Add(
        cargo-psibase
        SOURCE_DIR          ${CMAKE_CURRENT_SOURCE_DIR}/rust
        CONFIGURE_COMMAND   ""
        BUILD_COMMAND       cargo build -r --bin cargo-psibase --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/rust
        BUILD_BYPRODUCTS    ${PSIBASE_CARGO_PSIBASE}
        BUILD_ALWAYS        1
        INSTALL_COMMAND     ""
    )
endif()

add_subdirectory(native)
add_subdirectory(rust)
file(APPEND ${CMAKE_BINARY_DIR}/CTestTestfile.cmake "subdirs(\"native\" \"rust\")\n")

option(BUILD_DEBUG_WASM "Build debug wasms" OFF)

include(GNUInstallDirs)

if(DEFINED WASI_SDK_PREFIX)
    # Services are compiled with -mwide-arithmetic. A given SDK whose clang
    # does not know the option would otherwise fail much later, inside the
    # build of a dependency, so check it now. An SDK that the build downloads
    # itself (below) is a known version and is not checked.
    file(WRITE "${CMAKE_BINARY_DIR}/wasi-sdk-check/check.c" "int psibase_wasi_sdk_check;\n")
    execute_process(
        COMMAND "${WASI_SDK_PREFIX}/bin/clang" --target=wasm32-wasip1 -mwide-arithmetic
            -c "${CMAKE_BINARY_DIR}/wasi-sdk-check/check.c"
            -o "${CMAKE_BINARY_DIR}/wasi-sdk-check/check.o"
        RESULT_VARIABLE wasi_sdk_check_result
        OUTPUT_VARIABLE wasi_sdk_check_output
        ERROR_VARIABLE wasi_sdk_check_output)
    if(NOT wasi_sdk_check_result EQUAL 0)
        message(FATAL_ERROR
            "WASI_SDK_PREFIX=${WASI_SDK_PREFIX} cannot build psibase services: "
            "${WASI_SDK_PREFIX}/bin/clang did not compile a wasm32-wasip1 file with -mwide-arithmetic.\n"
            "${wasi_sdk_check_output}\n"
            "Use wasi-sdk 29 or newer. On Linux, leaving WASI_SDK_PREFIX unset "
            "(in the environment as well as on the command line) makes the build download it.")
    endif()
    install(DIRECTORY ${WASI_SDK_PREFIX}/ USE_SOURCE_PERMISSIONS DESTINATION . COMPONENT WASI EXCLUDE_FROM_ALL)
elseif(${CMAKE_HOST_SYSTEM_NAME} STREQUAL "Linux")
    if (${CMAKE_HOST_SYSTEM_PROCESSOR} STREQUAL "x86_64")
        set(WASI_SDK_URL https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-29/wasi-sdk-29.0-x86_64-linux.tar.gz)
        set(WASI_SDK_SHA256 87d1d1a2879d139cdc624b968efad3d4a97b8078cdff95e63ac88ecafd1a0171)
    elseif(${CMAKE_HOST_SYSTEM_PROCESSOR} MATCHES "^(arm|aarch).*" )
        set(WASI_SDK_URL https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-29/wasi-sdk-29.0-arm64-linux.tar.gz)
        set(WASI_SDK_SHA256 052ad773397dc9e5aa99fb4cfef694175e6b1e81bb2ad1d3c8e7b3fc81441b7c)
    endif()
    if(DEFINED WASI_SDK_URL)
        ExternalProject_Add(wasi-sdk
            URL ${WASI_SDK_URL}
            URL_HASH SHA256=${WASI_SDK_SHA256}
            CONFIGURE_COMMAND ""
            BUILD_COMMAND ""
            INSTALL_COMMAND ""
        )

        ExternalProject_Get_Property(wasi-sdk SOURCE_DIR)
        set(WASI_SDK_PREFIX ${SOURCE_DIR})
        set(wasm-deps wasi-sdk)
        install(DIRECTORY ${WASI_SDK_PREFIX}/ USE_SOURCE_PERMISSIONS DESTINATION . COMPONENT WASI)
    endif()
endif()

if(DEFINED WASI_SDK_PREFIX)
    # Botan is used by verify-r1 and by the key libraries of AuthSig (Spki,
    # PrivateKeyInfo) and XKeys. The kinds of keys supported need to be
    # configured here.  We use a minimized build to keep the size of the services
    # down. Static linking is not enough because the algorithms are looked up
    # dynamically. pcurves_secp256r1 and pcurves_secp256k1 are the fixed-size
    # implementations of the two curves that have a verifier.
    #
    # --cpu=generic is used instead of --cpu=wasm, because Botan thinks that wasm means emscripten.
    # --cc=gcc is used instead of clang, because Botan's clang configration includes -pthread.
    # The stack protector requires an entropy source so we can't support it.
    #  -msimd128 is disabled because binaryen 105 doesn't fully support it
    #
    # It is built with 64-bit words: see wasm/patch-botan-word64.cmake.
    # -mwide-arithmetic makes the 64x64->128 multiply one instruction.
    #
    # verify-r1 is written on Botan's fixed-size curve arithmetic
    # (botan/internal/pcurves.h), which is not part of Botan's public
    # interface and is not installed by its "make install". The internal
    # headers are therefore installed here too, apart from the public ones, in
    # include/botan-3-internal. That service depends on Botan's internals as
    # they are in exactly this version; the version is pinned by the hash
    # below, and a change of version means reading verify-r1 against the new
    # source again (packages/system/VerifyR1/src/VerifyR1.cpp says what to
    # compare).
    # The version is part of the build prefix, and the install step clears
    # what an earlier version installed. Botan's makefile adds to an existing
    # libbotan-3.a, so building a new version in the old directory left
    # objects of both versions in the archive (duplicate symbols at link).
    #
    # Botan, BearSSL and blst are built by their own build systems or by a
    # command written here, which CMake's launcher variables do not reach. The
    # compiler launcher of this build (a compiler cache, if any) is handed to
    # each of them, as it is to the other wasm projects.
    set(wasm_botan_compiler_cache)
    set(wasm_cc ${WASI_SDK_PREFIX}/bin/clang)
    if(CMAKE_CXX_COMPILER_LAUNCHER)
        list(JOIN CMAKE_CXX_COMPILER_LAUNCHER " " wasm_cxx_launcher)
        set(wasm_botan_compiler_cache "--compiler-cache=${wasm_cxx_launcher}")
    endif()
    if(CMAKE_C_COMPILER_LAUNCHER)
        list(JOIN CMAKE_C_COMPILER_LAUNCHER " " wasm_c_launcher)
        set(wasm_cc "${wasm_c_launcher} ${wasm_cc}")
    endif()
    # PSIBASE_WASM_DEPS_DIR: the directory the wasm libraries are kept in for
    # every build directory of a machine, or OFF. PSIBASE_WASM_DEPS_JOBS: the
    # number of jobs of the build of one of them (Botan and BearSSL below;
    # zlib, gmp and OpenSSL in the wasm project). That file says which, and
    # how many.
    include(cmake/WasmDeps.cmake)

    # wasm_archive(<variable> <url> <file name> <sha256>)
    #
    # The archive one of the projects below is made from, as its URL.
    # Without a shared directory (PSIBASE_WASM_DEPS_DIR is OFF) that is the
    # url: each build directory downloads the archive when it is built.
    # With one the archive is fetched into it here, when CMake runs, unless
    # it is there with this hash, and <variable> is that file: every build
    # directory unpacks its own sources from the one copy, and a new build
    # directory downloads nothing.
    #
    # Two build directories that are configured at once are safe. An archive
    # is fetched under a lock, by download (cmake/WasmDeps.cmake): under
    # another name, and it gets its name when it is whole and has the hash. A
    # file with the name is never written to, so a build that unpacks it at
    # that moment reads a whole file.
    function(wasm_archive variable url name sha256)
        if(NOT PSIBASE_WASM_DEPS_DIR)
            set(${variable} ${url} PARENT_SCOPE)
            return()
        endif()
        set(path ${PSIBASE_WASM_DEPS_DIR}/${name})
        file(MAKE_DIRECTORY ${PSIBASE_WASM_DEPS_DIR})
        file(LOCK ${PSIBASE_WASM_DEPS_DIR}/archives.lock GUARD FUNCTION)
        download(${url} ${path} ${sha256})
        set(${variable} ${path} PARENT_SCOPE)
    endfunction()

    # No path of this machine in the wasm libraries (wasm/CMakeLists.txt,
    # file_prefix_maps, says why). Of the libraries below, Botan and Catch2
    # put the names of their source files into their objects.
    #
    # Botan's makefile gives the compiler each source file by its absolute
    # path; a compiler cache with a base directory makes that the path from
    # Botan's build directory, which lies beside its source directory
    # (<prefix>/src/wasm-botan-build and <prefix>/src/wasm-botan). Both are
    # named "botan". Botan's own headers are given by their path in its
    # build directory (build/include/...), which is the same everywhere.
    set(wasm_botan_prefix_maps "-ffile-prefix-map=<SOURCE_DIR>/=botan/ -ffile-prefix-map=../wasm-botan/=botan/")
    # Catch2 names its own files from the top of its source directory
    # (src/catch2/...): its CMake files map the absolute path. The same is
    # done here for the path a cache's base directory makes of it, from
    # Catch2's build directory (<build>/catch2), and for what Catch2
    # generates in that build directory.
    file(RELATIVE_PATH wasm_catch2_source ${CMAKE_CURRENT_BINARY_DIR}/catch2 ${CMAKE_CURRENT_SOURCE_DIR}/external/Catch2)
    string(REGEX REPLACE "/+$" "" wasm_catch2_source "${wasm_catch2_source}")
    set(wasm_catch2_prefix_maps "-ffile-prefix-map=${wasm_catch2_source}/= -ffile-prefix-map=${CMAKE_CURRENT_BINARY_DIR}/catch2/=")

    set(WASM_BOTAN_VERSION 3.14.1)
    set(WASM_BOTAN_SHA256 5b85cba0f014d344eb8e9919aee0a3bdc31e16acb05816410025be9bee1e0930)
    wasm_archive(wasm_botan_archive
        https://botan.randombit.net/releases/Botan-${WASM_BOTAN_VERSION}.tar.xz
        Botan-${WASM_BOTAN_VERSION}.tar.xz ${WASM_BOTAN_SHA256})
    ExternalProject_Add(wasm-botan
        URL ${wasm_botan_archive}
        URL_HASH SHA256=${WASM_BOTAN_SHA256}
        DEPENDS ${wasm-deps}
        PREFIX ${CMAKE_CURRENT_BINARY_DIR}/wasm/botan-${WASM_BOTAN_VERSION}
        INSTALL_DIR ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps
        PATCH_COMMAND ${CMAKE_COMMAND} -DTYPES_H=<SOURCE_DIR>/src/lib/utils/types.h -P ${CMAKE_CURRENT_SOURCE_DIR}/wasm/patch-botan-word64.cmake
        CONFIGURE_COMMAND python3 <SOURCE_DIR>/configure.py --cc-bin=${WASI_SDK_PREFIX}/bin/clang++ --cc=gcc --cpu=generic --os=none --ar-command=${WASI_SDK_PREFIX}/bin/llvm-ar --build-targets=static --with-sysroot-dir=${WASI_SDK_PREFIX}/share/wasi-sysroot --minimized-build --enable-modules=ecdsa,bcrypt,raw_hash,auto_rng,sha2_64,getentropy,pcurves_secp256r1,pcurves_secp256k1 --with-os-feature=getentropy "--cxxflags=--target=wasm32-wasip1 -O3 -msign-ext -mnontrapping-fptoint -mbulk-memory -mwide-arithmetic ${wasm_botan_prefix_maps}" --without-stack-protector --prefix=<INSTALL_DIR> ${wasm_botan_compiler_cache}
        BUILD_COMMAND make -j${PSIBASE_WASM_DEPS_JOBS}
        INSTALL_COMMAND ${CMAKE_COMMAND} -E rm -rf <INSTALL_DIR>/lib/libbotan-3.a <INSTALL_DIR>/include/botan-3 <INSTALL_DIR>/include/botan-3-internal
        COMMAND make install
        COMMAND cp -RL <BINARY_DIR>/build/include/internal <INSTALL_DIR>/include/botan-3-internal
    )
    install(FILES ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps/lib/libbotan-3.a
        DESTINATION ${CMAKE_INSTALL_DATADIR}/wasi-sysroot/lib
        COMPONENT libpsibase
    )
    install(DIRECTORY ${CMAKE_BINARY_DIR}/wasm/deps/include/botan-3
        DESTINATION ${CMAKE_INSTALL_DATADIR}/wasi-sysroot/include
        COMPONENT libpsibase
    )

    # Two verifier services use a small library each instead of Botan:
    # libsecp256k1 for secp256k1 (VerifyK1) and BearSSL's P-256 for the second
    # secp256r1 verifier (VerifyBr1). Each is built by its own build system
    # and only the objects the service references are linked.
    #
    # Both are built for 64-bit arithmetic, whose 64x64->128 multiply is one
    # wide-arithmetic instruction. (Without -mwide-arithmetic it would be a
    # library call and several times slower than the 32-bit code.)
    set(wasm_crypto_c_flags "--target=wasm32-wasip1 --sysroot=${WASI_SDK_PREFIX}/share/wasi-sysroot -O3 -msign-ext -mnontrapping-fptoint -mbulk-memory -mwide-arithmetic")

    # The verification table is 2^(window-1) * 64 bytes. A window of 8 (8 KiB)
    # is within 10% of the fastest setting and keeps the service in one page.
    #
    # The library's own default callbacks print with fprintf before they
    # abort, and a module that links them links the C library's printing,
    # which holds floating-point code: a claim's code may hold none, so the
    # Rust node refuses such a verifier. The library is therefore told to take
    # its two callbacks from the module that links it
    # (SECP256K1_USE_EXTERNAL_DEFAULT_CALLBACKS). EVERY SOURCE THAT INCLUDES
    # <secp256k1.h> INCLUDES <psibase/secp256k1Callbacks.hpp>, which defines
    # them; a module that links the library without them does not link.
    set(WASM_SECP256K1_SHA256 785bb98e7d6705c51c8dfa8ac3af6aa2ccfa3774714d51c0b9e28fac1146e9f1)
    wasm_archive(wasm_secp256k1_archive
        https://github.com/bitcoin-core/secp256k1/archive/refs/tags/v0.6.0.tar.gz
        secp256k1-0.6.0.tar.gz ${WASM_SECP256K1_SHA256})
    ExternalProject_Add(wasm-secp256k1
        URL ${wasm_secp256k1_archive}
        URL_HASH SHA256=${WASM_SECP256K1_SHA256}
        DOWNLOAD_NAME secp256k1-0.6.0.tar.gz
        DEPENDS ${wasm-deps}
        PREFIX ${CMAKE_CURRENT_BINARY_DIR}/wasm/secp256k1
        INSTALL_DIR ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps
        TEST_EXCLUDE_FROM_MAIN 1
        CMAKE_ARGS
            -DCMAKE_BUILD_TYPE=Release
            -DCMAKE_INSTALL_PREFIX=<INSTALL_DIR>
            -DCMAKE_INSTALL_LIBDIR=lib
            -DCMAKE_TOOLCHAIN_FILE=${CMAKE_CURRENT_SOURCE_DIR}/wasm/toolchain.cmake
            -DWASI_SDK_PREFIX=${WASI_SDK_PREFIX}
            -DCMAKE_C_COMPILER_LAUNCHER=${CMAKE_C_COMPILER_LAUNCHER}
            "-DCMAKE_C_FLAGS=${wasm_crypto_c_flags}"
            -DBUILD_SHARED_LIBS=OFF
            -DSECP256K1_INSTALL=ON
            -DSECP256K1_ENABLE_MODULE_ECDH=OFF
            -DSECP256K1_ENABLE_MODULE_RECOVERY=OFF
            -DSECP256K1_ENABLE_MODULE_EXTRAKEYS=OFF
            -DSECP256K1_ENABLE_MODULE_SCHNORRSIG=OFF
            -DSECP256K1_ENABLE_MODULE_MUSIG=OFF
            -DSECP256K1_ENABLE_MODULE_ELLSWIFT=OFF
            -DSECP256K1_ECMULT_WINDOW_SIZE=8
            -DSECP256K1_ECMULT_GEN_KB=2
            -DSECP256K1_TEST_OVERRIDE_WIDE_MULTIPLY=int128
            -DSECP256K1_USE_EXTERNAL_DEFAULT_CALLBACKS=ON
            -DSECP256K1_ASM=OFF
            -DSECP256K1_VALGRIND=OFF
            -DSECP256K1_BUILD_BENCHMARK=OFF
            -DSECP256K1_BUILD_TESTS=OFF
            -DSECP256K1_BUILD_EXHAUSTIVE_TESTS=OFF
            -DSECP256K1_BUILD_CTIME_TESTS=OFF
            -DSECP256K1_BUILD_EXAMPLES=OFF
    )

    # BearSSL has no release containing the 64-bit P-256 code, so a commit is
    # pinned. It is fetched from the project's own fork, not from the author's
    # server: the code that verifies signatures is then held where the rest
    # of the project's code is, and any change to it is a commit there that
    # can be reviewed. The fork's master is upstream's history, unmodified.
    #
    # It is the archive of that commit, pinned by hash, and not a clone: a
    # project fetched by git has an update step that runs on every build, and
    # the steps after it with it, so that every build installed the library
    # again and the services using it were linked again. (The files of the
    # archive are those of the commit: compared with a clone when the hash
    # was taken.)
    set(WASM_BEARSSL_COMMIT 7bea48e5e850ab4cafbe68d3765cdaba13a86d6f)
    set(wasm_bearssl_headers)
    foreach(header bearssl bearssl_aead bearssl_block bearssl_ec bearssl_hash
            bearssl_hmac bearssl_kdf bearssl_pem bearssl_prf bearssl_rand
            bearssl_rsa bearssl_ssl bearssl_x509)
        list(APPEND wasm_bearssl_headers <SOURCE_DIR>/inc/${header}.h)
    endforeach()
    set(WASM_BEARSSL_SHA256 8f02ff853b88477a760df9c963a3feea8fa057328f50ebdb94a7be6886b862cd)
    wasm_archive(wasm_bearssl_archive
        https://github.com/gofractally/BearSSL/archive/${WASM_BEARSSL_COMMIT}.tar.gz
        BearSSL-${WASM_BEARSSL_COMMIT}.tar.gz ${WASM_BEARSSL_SHA256})
    ExternalProject_Add(wasm-bearssl
        URL ${wasm_bearssl_archive}
        URL_HASH SHA256=${WASM_BEARSSL_SHA256}
        DOWNLOAD_NAME BearSSL-${WASM_BEARSSL_COMMIT}.tar.gz
        DEPENDS ${wasm-deps}
        PREFIX ${CMAKE_CURRENT_BINARY_DIR}/wasm/bearssl
        INSTALL_DIR ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps
        BUILD_IN_SOURCE 1
        TEST_EXCLUDE_FROM_MAIN 1
        CONFIGURE_COMMAND ""
        BUILD_COMMAND make -j${PSIBASE_WASM_DEPS_JOBS} lib
            "CC=${wasm_cc}"
            AR=${WASI_SDK_PREFIX}/bin/llvm-ar
            BUILD=build-wasm
            "CFLAGS=${wasm_crypto_c_flags} -DBR_64=1 -DBR_INT128=1 -DBR_USE_URANDOM=0 -DBR_USE_GETENTROPY=0 -DBR_USE_UNIX_TIME=0"
        # Files that did not change keep their time, so that building the
        # library again to the same bytes does not link its users again.
        INSTALL_COMMAND ${CMAKE_COMMAND} -E make_directory <INSTALL_DIR>/lib <INSTALL_DIR>/include/bearssl
        COMMAND ${CMAKE_COMMAND} -E copy_if_different <SOURCE_DIR>/build-wasm/libbearssl.a <INSTALL_DIR>/lib/libbearssl.a
        COMMAND ${CMAKE_COMMAND} -E copy_if_different ${wasm_bearssl_headers} <INSTALL_DIR>/include/bearssl/
    )

    # blst (BLS12-381 signatures) for verify-bls. A release, pinned by hash,
    # built by this command and not by blst's own script: one translation
    # unit (src/server.c) in blst's portable C, which is what blst itself
    # builds for wasm32 (bindings/rust/build.rs): no assembly, 32-bit limbs.
    #
    # 64-bit limbs (as the other two libraries above use) are not a
    # configuration blst has for a 32-bit target. Forcing them compiles, and
    # the G2 scalar multiplication then traps, so it is not done.
    set(WASM_BLST_VERSION 0.3.17)
    set(WASM_BLST_SHA256 c3fef37b566b67419703b2bbb648e15176276af9a880c22aa8f5f2e8cecc2e4d)
    wasm_archive(wasm_blst_archive
        https://github.com/supranational/blst/archive/refs/tags/v${WASM_BLST_VERSION}.tar.gz
        blst-${WASM_BLST_VERSION}.tar.gz ${WASM_BLST_SHA256})
    ExternalProject_Add(wasm-blst
        URL ${wasm_blst_archive}
        URL_HASH SHA256=${WASM_BLST_SHA256}
        DOWNLOAD_NAME blst-${WASM_BLST_VERSION}.tar.gz
        DEPENDS ${wasm-deps}
        PREFIX ${CMAKE_CURRENT_BINARY_DIR}/wasm/blst-${WASM_BLST_VERSION}
        INSTALL_DIR ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps
        BUILD_IN_SOURCE 1
        TEST_EXCLUDE_FROM_MAIN 1
        CONFIGURE_COMMAND ""
        BUILD_COMMAND ${CMAKE_C_COMPILER_LAUNCHER} ${WASI_SDK_PREFIX}/bin/clang
            --target=wasm32-wasip1 --sysroot=${WASI_SDK_PREFIX}/share/wasi-sysroot
            -O3 -msign-ext -mnontrapping-fptoint -mbulk-memory -mwide-arithmetic
            -ffreestanding -fno-builtin -Wno-unused-function
            -D__BLST_NO_ASM__ -D__BLST_PORTABLE__
            -c <SOURCE_DIR>/src/server.c -o <SOURCE_DIR>/blst-wasm.o
        COMMAND ${CMAKE_COMMAND} -E rm -f <SOURCE_DIR>/libblst.a
        COMMAND ${WASI_SDK_PREFIX}/bin/llvm-ar rcs <SOURCE_DIR>/libblst.a <SOURCE_DIR>/blst-wasm.o
        INSTALL_COMMAND ${CMAKE_COMMAND} -E copy <SOURCE_DIR>/libblst.a <INSTALL_DIR>/lib/libblst.a
        COMMAND ${CMAKE_COMMAND} -E make_directory <INSTALL_DIR>/include/blst
        COMMAND ${CMAKE_COMMAND} -E copy <SOURCE_DIR>/bindings/blst.h <SOURCE_DIR>/bindings/blst_aux.h <INSTALL_DIR>/include/blst/
    )

    ExternalProject_Add(wasm-catch2
        SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/external/Catch2
        BINARY_DIR catch2
        # Its source is a submodule: without this an existing build tree keeps
        # the library of the commit it was first built at when the pin moves.
        # (Where nothing changed, its own build does nothing.)
        BUILD_ALWAYS 1
        TEST_EXCLUDE_FROM_MAIN 1
        EXCLUDE_FROM_ALL 1
        DEPENDS ${wasm-deps}
        PREFIX ${CMAKE_CURRENT_BINARY_DIR}/wasm/catch2
        INSTALL_DIR ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps
        CMAKE_ARGS
            -DCMAKE_BUILD_TYPE=Release
            -DCMAKE_INSTALL_PREFIX=<INSTALL_DIR>
            -DBUILD_TESTING=OFF
            -DCATCH_INSTALL_DOCS=OFF
            -DCATCH_INSTALL_EXTRAS=OFF
            -DCATCH_CONFIG_NO_POSIX_SIGNALS=ON
            "-DCMAKE_CXX_FLAGS=${wasm_catch2_prefix_maps}"
            -DCMAKE_C_COMPILER_LAUNCHER=${CMAKE_C_COMPILER_LAUNCHER}
            -DCMAKE_CXX_COMPILER_LAUNCHER=${CMAKE_CXX_COMPILER_LAUNCHER}
            -DCMAKE_TOOLCHAIN_FILE=${CMAKE_CURRENT_SOURCE_DIR}/wasm/toolchain.cmake
            -DWASI_SDK_PREFIX=${WASI_SDK_PREFIX}
            -DWASM_CLANG_PREFIX=${WASM_CLANG_PREFIX}
            -DWASM_CLANG_SUFFIX=${WASM_CLANG_SUFFIX}
            -DCMAKE_SYSROOT=${WASI_SDK_PREFIX}/share/wasi-sysroot
    )
    install(
        FILES ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps/lib/libCatch2.a
              ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps/lib/libCatch2Main.a
        DESTINATION ${CMAKE_INSTALL_DATADIR}/wasi-sysroot/lib
        COMPONENT libpsibase
    )
    install(DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps/lib/cmake/Catch2
        DESTINATION ${CMAKE_INSTALL_DATADIR}/wasi-sysroot/lib/cmake
        COMPONENT libpsibase
    )
    install(DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/wasm/deps/include/catch2
        DESTINATION ${CMAKE_INSTALL_DATADIR}/wasi-sysroot/include
        COMPONENT libpsibase
    )
    install(FILES ${CMAKE_CURRENT_SOURCE_DIR}/external/Catch2/LICENSE.txt DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/licenses RENAME LICENSE.catch2 COMPONENT libpsibase)

    # C++ packages: the modules and schemas the wasm project's default
    # build leaves. A service that is written in Rust too is on this list
    # only where the build packs its C++ form (cmake/ServiceForms.cmake):
    # where it packs the Rust form, the default build leaves no C++ module
    # of that service.
    set(SERVICES CommonApi
        DynLd Events EventIndex Explorer Invite
        Nop Packages HttpServer Sites RAccounts
        RAuthSig RAuthDelegate RDynLd REvents RInvite RPackages
        RHttpServer RSetCode RTransact
        VerifyBr1 XAdmin XDb XHttp XKeys XRun XSites XTimer XTransact
        XPackages XPeers XProxy XSignup XUsage XIpfs XEvents XIntro XIndex
        GraphqlProxy
        ${PSIBASE_CPP_FORM_SERVICES})
    set(WASM_BYPRODUCTS)
    foreach(s ${SERVICES})
        list(APPEND WASM_BYPRODUCTS ${CMAKE_CURRENT_BINARY_DIR}/${s}.wasm ${CMAKE_CURRENT_BINARY_DIR}/${s}-schema.json)
    endforeach()
    # The test services that the test packages pack (below, test-packages/).
    # They are not built by the default build of the wasm project but by its
    # target wasm-tests, with every other test service and test program:
    # the step wasm-tests-step, after the project itself.
    set(TEST_SERVICES PSubjectiveService CounterService AsyncQueryService
        SubjectiveCounterService KeepSocketService Loop XSocketListService
        XDelay XVaultAsk XSendFiles ServerId UiEmitter VerifyMirror Nest Calls)
    set(WASM_TEST_BYPRODUCTS)
    foreach(s ${TEST_SERVICES})
        list(APPEND WASM_TEST_BYPRODUCTS
            ${CMAKE_CURRENT_BINARY_DIR}/${s}.wasm ${CMAKE_CURRENT_BINARY_DIR}/${s}-schema.json)
    endforeach()
    # The few of them that the Rust node's own crate tests read: the service
    # the test package WSEcho packs, and MarkedOutletWriter.wasm, which no
    # package packs. The wasm project's target wasm-node-tests builds these
    # alone: the step wasm-node-tests-step.
    set(WASM_NODE_TEST_BYPRODUCTS
        ${CMAKE_CURRENT_BINARY_DIR}/WSEcho.wasm
        ${CMAKE_CURRENT_BINARY_DIR}/WSEcho-schema.json
        ${CMAKE_CURRENT_BINARY_DIR}/MarkedOutletWriter.wasm)

    ExternalProject_Add(wasm
        SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/wasm
        DEPENDS ${wasm-deps} wasm-botan wasm-secp256k1 wasm-bearssl wasm-blst wasm-catch2 psibase-tester
        BINARY_DIR wasm
        INSTALL_COMMAND ""
        BUILD_ALWAYS 1
        # (written when the wasm project is configured; the doc examples are
        # configured with it and name it as what their configure step needs)
        BUILD_BYPRODUCTS ${CMAKE_CURRENT_BINARY_DIR}/psidk-cmake-args
        TEST_EXCLUDE_FROM_MAIN 1
        STEP_TARGETS configure
        CMAKE_ARGS
            -DCMAKE_BUILD_TYPE=
            -DBUILD_RELEASE_WASM=ON
            -DBUILD_DEBUG_WASM=${BUILD_DEBUG_WASM}
            -DCMAKE_TARGET_MESSAGES=${CMAKE_TARGET_MESSAGES}
            -DCMAKE_TOOLCHAIN_FILE=${CMAKE_CURRENT_SOURCE_DIR}/wasm/toolchain.cmake
            -DWASI_SDK_PREFIX=${WASI_SDK_PREFIX}
            -DWASM_CLANG_PREFIX=${WASM_CLANG_PREFIX}
            -DWASM_CLANG_SUFFIX=${WASM_CLANG_SUFFIX}
            -DCMAKE_SYSROOT=${WASI_SDK_PREFIX}/share/wasi-sysroot
            -DFORCE_COLORED_OUTPUT=${FORCE_COLORED_OUTPUT}
            -DCMAKE_COMPILE_WARNING_AS_ERROR=${PSIBASE_WARNINGS_AS_ERRORS}
            -DCMAKE_C_COMPILER_LAUNCHER=${CMAKE_C_COMPILER_LAUNCHER}
            -DCMAKE_CXX_COMPILER_LAUNCHER=${CMAKE_CXX_COMPILER_LAUNCHER}
            -DCMAKE_FIND_ROOT_PATH=${CMAKE_CURRENT_BINARY_DIR}/wasm/deps
            -DCMAKE_PREFIX_PATH=/
            -DCMAKE_INSTALL_PREFIX=${CMAKE_INSTALL_PREFIX}
            -DCMAKE_INSTALL_INCLUDEDIR=${CMAKE_INSTALL_DATADIR}/wasi-sysroot/include
            -DCMAKE_INSTALL_LIBDIR=${CMAKE_INSTALL_DATADIR}/wasi-sysroot/lib
            -DPSIBASE_TESTER=${PSIBASE_TESTER}
            -DPSIBASE_TESTER_EXECUTABLE=${PSIBASE_TESTER_EXECUTABLE}
            -DPSIBASE_BUILD_CPP_NODE=${PSIBASE_BUILD_CPP_NODE}
            ${PSIBASE_SERVICE_FORM_ARGS}
            -DPSIBASE_CARGO_PSIBASE=${PSIBASE_CARGO_PSIBASE}
            -DPSIBASE_PSIO_SOURCE_DIR=${PSIBASE_PSIO_SOURCE_DIR}
            # (the directory or OFF, as cmake/WasmDeps.cmake left it: the wasm
            # project is handed what this one uses, whatever was or was not set)
            -DPSIBASE_WASM_DEPS_DIR=${PSIBASE_WASM_DEPS_DIR}
            -DPSIBASE_WASM_DEPS_JOBS=${PSIBASE_WASM_DEPS_JOBS}
            -DUSER_WORKSPACE_TARGET=${USER_WORKSPACE_TARGET}
            -DSYSTEM_WORKSPACE_TARGET=${SYSTEM_WORKSPACE_TARGET}
        BUILD_BYPRODUCTS ${WASM_BYPRODUCTS}
    )
    file(APPEND ${CMAKE_BINARY_DIR}/CTestTestfile.cmake "subdirs(\"wasm\")\n")
    ExternalProject_Add_StepTargets(wasm test)

    # What only the tests need is not part of the default build
    # (gofractally/psibase#3523; wasm/CMakeLists.txt says what leaves it).
    # This step builds it in the wasm project. It is not part of `all`: the
    # target wasm-tests (below, with the test packages) asks for it, and so
    # does a test package by the service it packs. The wasm project is asked
    # as its own build step asks it: by make's own variable where make
    # builds, so that the jobs of `make -j` go on into it, else by
    # `cmake --build`, whose number of jobs is CMAKE_BUILD_PARALLEL_LEVEL.
    if(CMAKE_GENERATOR MATCHES "Make")
        set(wasm_tests_build $(MAKE) wasm-tests)
        set(wasm_node_tests_build $(MAKE) wasm-node-tests)
    else()
        set(wasm_tests_build ${CMAKE_COMMAND} --build . --target wasm-tests)
        set(wasm_node_tests_build ${CMAKE_COMMAND} --build . --target wasm-node-tests)
    endif()
    add_custom_target(wasm-tests-step
        COMMAND ${wasm_tests_build}
        WORKING_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/wasm
        BYPRODUCTS ${WASM_TEST_BYPRODUCTS}
        COMMENT "Building the test programs and test services of the wasm project"
        VERBATIM
    )
    add_dependencies(wasm-tests-step wasm)
    # The same for the few that the Rust node's own crate tests read. The
    # step of all of them comes after this one: the two build in one
    # directory, and never at once.
    add_custom_target(wasm-node-tests-step
        COMMAND ${wasm_node_tests_build}
        WORKING_DIRECTORY ${CMAKE_CURRENT_BINARY_DIR}/wasm
        BYPRODUCTS ${WASM_NODE_TEST_BYPRODUCTS}
        COMMENT "Building the test services that the Rust node's crate tests read"
        VERBATIM
    )
    add_dependencies(wasm-node-tests-step wasm)
    add_dependencies(wasm-tests-step wasm-node-tests-step)
    # `wasm-test` runs the wasm project's own ctest, which has no entry that
    # builds: the test programs are built before it.
    ExternalProject_Add_StepDependencies(wasm test wasm-tests-step)
    # t-psibase-common-tests runs a test program too, and the directory that
    # adds the entry is shared (libraries/psibase/common/tests): its fixture
    # is said here. (ctest reads this file after the wasm project's.)
    file(APPEND ${CMAKE_BINARY_DIR}/CTestTestfile.cmake
        "set_tests_properties(t-psibase-common-tests PROPERTIES FIXTURES_REQUIRED wasm-tests)\n")
    install(CODE "include(${CMAKE_CURRENT_BINARY_DIR}/wasm/cmake_install.cmake)" COMPONENT libpsibase)
else()
    message(WARNING "WASI_SDK_PREFIX isn't defined; skipping wasm")
endif()

# Documentation
ExternalProject_Add(
    gen-cpp-doc
    DEPENDS             wasm
    SOURCE_DIR          ${CMAKE_CURRENT_SOURCE_DIR}/rust
    CONFIGURE_COMMAND   ""
    BUILD_COMMAND       cargo build -r --bin gen-cpp-doc --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/rust
    INSTALL_COMMAND     ""
)
ExternalProject_Add(
    md2man
    SOURCE_DIR          ${CMAKE_CURRENT_SOURCE_DIR}/rust
    CONFIGURE_COMMAND   ""
    BUILD_COMMAND       cargo build -r --bin md2man --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/rust
    BUILD_ALWAYS        1
    INSTALL_COMMAND     ""
)
# (cargo-psibase is the first built into <build>/rust: see where it is added.)
add_dependencies(gen-cpp-doc cargo-psibase)
add_dependencies(md2man cargo-psibase)

function(ADD_BOOK_FILES path extension)
    file(COPY ${CMAKE_CURRENT_SOURCE_DIR}${path} DESTINATION ${CMAKE_CURRENT_BINARY_DIR}${path})
    file(GLOB DOC_FILES ${CMAKE_CURRENT_BINARY_DIR}${path}*.${extension})
    set(doc-src ${doc-src} ${DOC_FILES} PARENT_SCOPE)
endfunction()

configure_file(doc/book.toml.in doc/book.toml)
configure_file(doc/theme/index.hbs doc/theme/index.hbs)
ADD_BOOK_FILES("/doc/theme/js/" "js")
ADD_BOOK_FILES("/doc/theme/css/" "css")
ADD_BOOK_FILES("/doc/src/_img/" "svg")

# CONFIGURE_DEPENDS: a file that moved or was removed (a header's package renamed, a page
# deleted) must not leave a configured build directory naming the old path: the build then
# stops at once with "missing and no known rule to make it" until cmake is run again.
file(GLOB_RECURSE doc-src CONFIGURE_DEPENDS ${CMAKE_CURRENT_SOURCE_DIR}/doc/src/*.md)
list(APPEND doc-src ${CMAKE_CURRENT_BINARY_DIR}/doc/book.toml)

file(GLOB_RECURSE doc-cpp CONFIGURE_DEPENDS ${CMAKE_CURRENT_SOURCE_DIR}/doc/src/development/services/cpp-service/*.cpp)
file(GLOB_RECURSE doc-cmake CONFIGURE_DEPENDS doc/src/development/services/cpp-service/*/CMakeLists.txt)
file(GLOB doc-headers CONFIGURE_DEPENDS libraries/psibase/common/include/psibase/*.hpp)
file(GLOB doc-service-headers CONFIGURE_DEPENDS packages/*/*/include/services/*/*.hpp)
add_custom_command(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/book/html/index.html
    BYPRODUCTS ${CMAKE_CURRENT_BINARY_DIR}/book/html
    DEPENDS gen-cpp-doc ${doc-src} ${doc-cpp} ${doc-cmake} ${doc-headers} ${doc-service-headers}
    COMMAND ${CMAKE_COMMAND} -E remove_directory ${CMAKE_CURRENT_BINARY_DIR}/book
    COMMAND mdbook build -d ${CMAKE_CURRENT_BINARY_DIR}/book ${CMAKE_CURRENT_BINARY_DIR}/doc
    COMMAND find ${CMAKE_CURRENT_BINARY_DIR}/book "(" -name ".*" -o -name "*~" ")" -delete
    VERBATIM
)
add_custom_target(
    doc
    DEPENDS ${CMAKE_CURRENT_BINARY_DIR}/book/html/index.html
)

function(add_manpage name)
    add_custom_command(
        OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/doc/${name}.1
        DEPENDS md2man doc/src/run-infrastructure/cli/${name}.md
        COMMAND ${CMAKE_CURRENT_BINARY_DIR}/rust/release/md2man < ${CMAKE_CURRENT_SOURCE_DIR}/doc/src/run-infrastructure/cli/${name}.md > ${CMAKE_CURRENT_BINARY_DIR}/doc/${name}.1
    )
    add_custom_target(${name}.1 ALL DEPENDS ${CMAKE_CURRENT_BINARY_DIR}/doc/${name}.1)
    install(FILES ${CMAKE_CURRENT_BINARY_DIR}/doc/${name}.1 TYPE MAN COMPONENT Client)
endfunction()

# (psinode and the two snapshot tools are built only with
# PSIBASE_BUILD_CPP_NODE, and their pages with them.)
if(PSIBASE_BUILD_CPP_NODE)
    add_manpage(psinode)
endif()
add_manpage(psibase)
if(PSIBASE_BUILD_CPP_NODE)
    add_manpage(psibase-create-snapshot)
    add_manpage(psibase-load-snapshot)
endif()

include(web-apps.cmake)

# Static (not built) resource dependencies
file(GLOB plugin-wit LIST_DIRECTORIES false ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi/common/packages/wit/*)

# Build each component
include(libraries/psibase/sdk/rs-components.cmake)
# The modules of the client-plugin system
# (doc/src/specifications/app-architecture/client-plugins.md).
#
# `supervisor.wasm`: the broker of rust/psibase_broker for a host that is not
# Rust (a browser). It goes in the Supervisor package, beside the UI.
set(SUPERVISOR_WASM ${COMPONENT_BIN_DIR}/supervisor.wasm)
ExternalProject_Add(SupervisorWasm
    SOURCE_DIR          ${CMAKE_CURRENT_SOURCE_DIR}/rust
    CONFIGURE_COMMAND   ""
    # Built for size, as the client plugins are (packages/user/Cargo.toml's
    # release profile): rust/'s workspace has no release profile of its own
    # (it also builds the host's tools, which keep cargo's), so the four
    # settings are given to THIS command only. Without them the module is
    # cargo's default release build and carries its name section:
    # 836,685 bytes (187,570 brotli -q 11) against 656,801 (162,289).
    BUILD_COMMAND       cargo build -r -p psibase_broker --target wasm32-unknown-unknown --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/rust
                        --config "profile.release.opt-level=\"s\"" --config profile.release.lto=true --config profile.release.strip=true --config profile.release.codegen-units=1
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${CMAKE_CURRENT_BINARY_DIR}/rust/wasm32-unknown-unknown/release/psibase_broker.wasm ${SUPERVISOR_WASM}
    BUILD_BYPRODUCTS    ${SUPERVISOR_WASM}
    BUILD_ALWAYS        1
    INSTALL_COMMAND     ""
)
# (cargo-psibase is the first built into <build>/rust: see where it is added.)
add_dependencies(SupervisorWasm cargo-psibase)

# The signer module of the verify-384 key type (gofractally/psibase#2554):
# `signer.wasm`, the one program that makes a P-384 public key and proof, in
# a browser's Vault and on the command line. A crate with a workspace and a
# lock file of its own (it has no import, and nothing of the system
# workspace may reach it); the module is put where its package takes it
# from, packages/system/VerifyP384/signer/dist/signer.wasm.
set(VERIFY_P384_SIGNER_SOURCE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/VerifyP384/signer)
set(VERIFY_P384_SIGNER_WASM ${VERIFY_P384_SIGNER_SOURCE}/dist/signer.wasm)
set(VERIFY_P384_SIGNER_VECTORS ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/VerifyP384/listing/signer-vectors.json)
set(VERIFY_P384_SIGNER_SHARE ${CMAKE_CURRENT_BINARY_DIR}/share/psibase/signers/verify-384)
ExternalProject_Add(VerifyP384Signer
    SOURCE_DIR          ${VERIFY_P384_SIGNER_SOURCE}
    DEPENDS             cargo-psibase
    CONFIGURE_COMMAND   ""
    # Built by `cargo psibase module`, as a service is built: the module is
    # published, and it is then the same file whatever directory or machine
    # builds it (with the same compiler), with no path of this machine in it.
    BUILD_COMMAND       ${PSIBASE_CARGO_PSIBASE} --manifest-path ${VERIFY_P384_SIGNER_SOURCE}/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/verify-p384-signer module --target wasm32-unknown-unknown -- --locked
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${VERIFY_P384_SIGNER_SOURCE}/dist
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${CMAKE_CURRENT_BINARY_DIR}/verify-p384-signer/wasm32-unknown-unknown/release/verify_p384_signer.wasm ${VERIFY_P384_SIGNER_WASM}
    # And with the tools: the `psibase` program uses a P-384 key FILE through
    # the module in its share directory, after checking it against the
    # vectors beside it (rust/psibase_signer, `shipped`).
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${VERIFY_P384_SIGNER_SHARE}
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${VERIFY_P384_SIGNER_WASM} ${VERIFY_P384_SIGNER_SHARE}/signer.wasm
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${VERIFY_P384_SIGNER_VECTORS} ${VERIFY_P384_SIGNER_SHARE}/signer-vectors.json
    BUILD_BYPRODUCTS    ${VERIFY_P384_SIGNER_WASM} ${VERIFY_P384_SIGNER_SHARE}/signer.wasm ${VERIFY_P384_SIGNER_SHARE}/signer-vectors.json
    BUILD_ALWAYS        1
    INSTALL_COMMAND     ""
)

# Each app's `/client/client-plugin.wasm`: built for wasm32-wasip1 (the `psibase`
# crate needs it) and put where the app's package takes its site's files
# from, `<App>/client-plugin/dist/client/client-plugin.wasm`.
set(CLIENT_PLUGIN_APPS Tokens:tokens Nft:nft Sites:sites Profiles:profiles Ipfs:ipfs AppStore:appstore Relay:relay Bridge:bridge Invite:invite Home:home Hosts:hosts KeyRoots:key-roots ../system/Accounts:accounts ../system/Producers:producers)
set(CLIENT_PLUGIN_BUILD cargo build -r --target wasm32-wasip1 --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET})
set(CLIENT_PLUGIN_COPIES "")
set(CLIENT_PLUGIN_FILES "")
foreach(APP_TUPLE ${CLIENT_PLUGIN_APPS})
    string(REGEX REPLACE "^([^:]+):([^:]+)$" \\1 APP_DIR ${APP_TUPLE})
    string(REGEX REPLACE "^([^:]+):([^:]+)$" \\2 APP_CRATE ${APP_TUPLE})
    set(CLIENT_PLUGIN_FILE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/${APP_DIR}/client-plugin/dist/client/client-plugin.wasm)
    # Cargo names the module after the crate with `_` for each `-` (key-roots).
    string(REPLACE "-" "_" APP_MODULE ${APP_CRATE})
    list(APPEND CLIENT_PLUGIN_BUILD -p ${APP_CRATE}-client-plugin)
    list(APPEND CLIENT_PLUGIN_COPIES COMMAND ${CMAKE_COMMAND} -E make_directory ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/${APP_DIR}/client-plugin/dist)
    list(APPEND CLIENT_PLUGIN_COPIES COMMAND ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-wasip1/release/${APP_MODULE}_client_plugin.wasm ${CLIENT_PLUGIN_FILE})
    list(APPEND CLIENT_PLUGIN_FILES ${CLIENT_PLUGIN_FILE})
    set(ClientPlugin_FILE_${APP_CRATE} ${CLIENT_PLUGIN_FILE})
endforeach()
# The file store's terminal view (`/cli/cli.wasm`, packages/user/Ipfs/cli-view):
# no chain crate in it, so no WASI. It goes beside the app's client plugin,
# in the directory its package takes its site's files from.
set(IPFS_CLI_VIEW_FILE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Ipfs/client-plugin/dist/cli/cli.wasm)
# The terminal views of the apps listed here (`/cli/cli.wasm` of
# each): what psicl, the terminal client, runs from each app's site;
# no page of the base runs one. Each goes beside its app's client
# plugin (gofractally/psibase#2439).
set(CLI_VIEW_APPS Tokens:tokens Profiles:profiles Bridge:bridge Invite:invite Hosts:hosts ../system/Accounts:accounts)
set(CLI_VIEW_BUILD cargo build -r --target wasm32-unknown-unknown --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET})
set(CLI_VIEW_COPIES "")
set(CLI_VIEW_FILES "")
foreach(APP_TUPLE ${CLI_VIEW_APPS})
    string(REGEX REPLACE "^([^:]+):([^:]+)$" \\1 APP_DIR ${APP_TUPLE})
    string(REGEX REPLACE "^([^:]+):([^:]+)$" \\2 APP_CRATE ${APP_TUPLE})
    set(CLI_VIEW_FILE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/${APP_DIR}/client-plugin/dist/cli/cli.wasm)
    list(APPEND CLI_VIEW_BUILD -p ${APP_CRATE}-cli-view)
    list(APPEND CLI_VIEW_COPIES COMMAND ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/${APP_CRATE}_cli_view.wasm ${CLI_VIEW_FILE})
    list(APPEND CLI_VIEW_FILES ${CLI_VIEW_FILE})
endforeach()
ExternalProject_Add(ClientPlugins
    SOURCE_DIR          ${CMAKE_CURRENT_SOURCE_DIR}/packages/user
    CONFIGURE_COMMAND   ""
    BUILD_COMMAND       ${CLIENT_PLUGIN_BUILD}
    ${CLIENT_PLUGIN_COPIES}
    COMMAND             cargo build -r --target wasm32-unknown-unknown --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET} -p ipfs-cli-view
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/ipfs_cli_view.wasm ${IPFS_CLI_VIEW_FILE}
    COMMAND             ${CLI_VIEW_BUILD}
    ${CLI_VIEW_COPIES}
    BUILD_BYPRODUCTS    ${CLIENT_PLUGIN_FILES} ${IPFS_CLI_VIEW_FILE} ${CLI_VIEW_FILES}
    BUILD_ALWAYS        1
    INSTALL_COMMAND     ""
)

# vserver's `/client/client-plugin.wasm` (fuel: every client keeps the payer's fuel up
# through it). Its crate is a workspace of its own and packs no service's
# actions itself, so it is a plain wasm32-unknown-unknown module.
set(VSERVER_CLIENT_PLUGIN_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/VirtualServer/client-plugin)
set(VSERVER_CLIENT_PLUGIN_FILE ${VSERVER_CLIENT_PLUGIN_DIR}/dist/client/client-plugin.wasm)
ExternalProject_Add(VServerClientPlugin
    SOURCE_DIR          ${VSERVER_CLIENT_PLUGIN_DIR}
    CONFIGURE_COMMAND   ""
    BUILD_COMMAND       cargo build -r --target wasm32-unknown-unknown --manifest-path ${VSERVER_CLIENT_PLUGIN_DIR}/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/vserver-client-plugin
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${VSERVER_CLIENT_PLUGIN_DIR}/dist
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${CMAKE_CURRENT_BINARY_DIR}/vserver-client-plugin/wasm32-unknown-unknown/release/vserver_client_plugin.wasm ${VSERVER_CLIENT_PLUGIN_FILE}
    # Its terminal view (`/cli/cli.wasm`, ../cli-view: a workspace of its own), beside the plugin.
    COMMAND             cargo build -r --target wasm32-unknown-unknown --manifest-path ${VSERVER_CLIENT_PLUGIN_DIR}/../cli-view/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/vserver-client-plugin
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${CMAKE_CURRENT_BINARY_DIR}/vserver-client-plugin/wasm32-unknown-unknown/release/vserver_cli_view.wasm ${VSERVER_CLIENT_PLUGIN_DIR}/dist/cli/cli.wasm
    BUILD_BYPRODUCTS    ${VSERVER_CLIENT_PLUGIN_FILE} ${VSERVER_CLIENT_PLUGIN_DIR}/dist/cli/cli.wasm
    BUILD_ALWAYS        1
    INSTALL_COMMAND     ""
)

add_rs_component(packages/user/CommonApi/common/packages/component-parser:ComponentParser component_parser.wasm wasm32-unknown-unknown)
add_dependencies(CommonApiCommonLib_js ComponentParser)

add_rs_component_workspace(packages/:Plugins 
    accounts
    x-usage
    accounts-query
    aes
    auth-any
    auth-none
    auth-delegate
    auth-multi
    auth-sig
    base64
    kdf
    kvtests
    setcode
    clientdata
    explorer
    invite
    packages
    permissions
    sites
    host-accounts
    host-client
    host-http
    host-db
    host-prompt
    host-types
    login-prompt
    host-auth
    host-login
    host-crypto
    host-vault
    transact
    transact-admin
    transact-query-auth
    config
)

include(GNUInstallDirs)

# Roles (gofractally/psibase#2536): the plugins and terminal sides of auth-multi, roles and auth-sig, put
# where their packages take them from (ROLES_UI_*).
include(packages/system/MultiAuth/ui/roles-ui.cmake)

# auth-delg's `/client/client-plugin.wasm` (packages/system/AuthDelegate/client-plugin: an account owned by the
# person in use, for Home's "New account"). No chain crate in it, so a plain wasm32-unknown-unknown module of
# packages/user's workspace, put where the AuthDelegate package takes it from.
set(AUTH_DELG_CLIENT_PLUGIN_FILE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthDelegate/client-plugin/dist/client/client-plugin.wasm)
ExternalProject_Add(AuthDelegateClientPlugin
    SOURCE_DIR          ${CMAKE_CURRENT_SOURCE_DIR}/packages/user
    CONFIGURE_COMMAND   ""
    BUILD_COMMAND       cargo build -r --target wasm32-unknown-unknown --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET} -p auth-delg-client-plugin
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthDelegate/client-plugin/dist/client
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/auth_delg_client_plugin.wasm ${AUTH_DELG_CLIENT_PLUGIN_FILE}
    BUILD_BYPRODUCTS    ${AUTH_DELG_CLIENT_PLUGIN_FILE}
    BUILD_ALWAYS        1
    INSTALL_COMMAND     ""
)
# (One cargo at a time in packages/user's target directory.)
add_dependencies(AuthDelegateClientPlugin RolesUiClientPlugins)

# Build service packages
include(libraries/psibase/sdk/pack_service.cmake)

set(SERVICE_DIR ${CMAKE_CURRENT_BINARY_DIR}/share/psibase/packages)
# A package that left the tree leaves its .psi in an older build folder: removed here, by name.
include(cmake/RetiredPackages.cmake)

set(PSIBASE_VERSION 0.29)

# (The packages TransactService and AccountsService are declared further
# down, below cargo_psibase_service, which declares a service's Rust form:
# transact and accounts are services of cmake/ServiceForms.cmake.)
psibase_package(
    OUTPUT ${SERVICE_DIR}/Transact.psi
    NAME Transact
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "All transactions enter the chain through this service"
    SERVICE transact
        SITE ${Plugins_OUTPUT_FILE_transact} /plugin.wasm
        SITE ${Plugins_OUTPUT_FILE_transact_admin} /admin.wasm
        SITE ${Plugins_OUTPUT_FILE_transact_query_auth} /query-auth.wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "TransactService(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "ClientData(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Accounts.psi
    NAME Accounts
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "This service facilitates the creation of new accounts"
    SERVICE accounts
        SITE ${Plugins_OUTPUT_FILE_accounts} /plugin.wasm
        SITE ${Plugins_OUTPUT_FILE_accounts_query} /query.wasm
        # accounts' client plugin (packages/system/Accounts/client-plugin): the front of setcode. It builds
        # setcode's `setCode` and asks the person which apps may have it added (one of `ClientPlugins`).
        SITE ${ClientPlugin_FILE_accounts} /client/client-plugin.wasm
        # The account's page (accounts.<network>/, packages/system/Accounts/ui: a view of the client plugin) and
        # its terminal view (packages/system/Accounts/cli-view, one of `ClientPlugins`), kept in Files with the
        # rest of the site. The page's policy is a file of the folder (site-settings/_csp).
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Accounts/ui/dist/* /
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Accounts/client-plugin/dist/cli/cli.wasm /cli/cli.wasm
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Accounts/site-settings/_csp /_csp
        # The page's address names an account and a tab by its path (`/<account>/<tab>`, which Home shows at
        # home.<network>/@accounts/<account>/<tab>): single-page (`_spa`), so that such a path is the page.
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Accounts/site-settings/_spa /_spa
    DEPENDS ${Plugins_DEP} ${Accounts_js_DEP} ClientPlugins
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Base64.psi
    NAME Base64
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Base64 encoding and decoding"
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE base64
        SITE ${Plugins_OUTPUT_FILE_base64} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Kdf.psi
    NAME Kdf
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Key Derivation Function"
    PACKAGE_DEPENDS "Ipfs(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE kdf
        SITE ${Plugins_OUTPUT_FILE_kdf} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Kvtests.psi
    NAME Kvtests
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "KvStore tests"
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "SetCode(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE kvtests
        SITE ${Plugins_OUTPUT_FILE_kvtests} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Aes.psi
    NAME Aes
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "AES encryption"
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Kdf(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE aes
        SITE ${Plugins_OUTPUT_FILE_aes} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/ClientData.psi
    NAME ClientData
    DESCRIPTION "Plugin for enabling simpler interactions with client-side data storage"
    VERSION ${PSIBASE_VERSION}.0
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Supervisor(^${PSIBASE_VERSION}.0)"
    SERVICE clientdata
        SITE ${Plugins_OUTPUT_FILE_clientdata} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Host.psi
    NAME Host
    DESCRIPTION "Plugin that acts as the bridge to the host environment"
    VERSION ${PSIBASE_VERSION}.0
    ACCOUNTS wasi # This name would be overshadowed
    SERVICE host
        DATA ${Plugins_OUTPUT_FILE_host_accounts} /accounts.wasm
        DATA ${Plugins_OUTPUT_FILE_host_client} /client.wasm
        DATA ${Plugins_OUTPUT_FILE_host_http} /http.wasm
        DATA ${Plugins_OUTPUT_FILE_host_db} /db.wasm
        DATA ${Plugins_OUTPUT_FILE_host_prompt} /prompt.wasm
        DATA ${Plugins_OUTPUT_FILE_host_types} /types.wasm
        DATA ${Plugins_OUTPUT_FILE_host_auth} /auth.wasm
        DATA ${Plugins_OUTPUT_FILE_host_login} /login.wasm
        DATA ${Plugins_OUTPUT_FILE_host_crypto} /crypto.wasm
        DATA ${Plugins_OUTPUT_FILE_host_vault} /vault.wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "Aes(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "AuthSig(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/HostLoginPrompt.psi
    NAME HostLoginPrompt
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Login prompt served on the host subdomain"
    SERVICE host
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Host/LoginPrompt/ui/dist/* /
        DATA ${Plugins_OUTPUT_FILE_login_prompt} /login-prompt.wasm
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Host/LoginPrompt/postinstall.json
    DEPENDS ${HostLoginPrompt_js_DEP}
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "AuthSig(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)"
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthDyn.psi
    PATH packages/system/AuthDyn
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Credentials.psi
    PATH packages/system/Credentials
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Profiles.psi
    PATH packages/user/Profiles
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Profiles_js_DEP} ClientPlugins
)

# (Its site, kept in Files, is its client plugin and terminal view: they are built first.)
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Hosts.psi
    PATH packages/user/Hosts
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ClientPlugins
)

# The node-local service a host's node keeps people's sealed files with.
# Not one of a node's default services: a node's owner who registers as a
# host installs it (`psibase install --local XFiles`).
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/XFiles.psi
    PATH packages/local/XFiles/service
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

# The node-local service that wakes a person's devices for events an app
# marked (gofractally/psibase#2854). Not one of a node's default services:
# a node's owner who wants its people told installs it
# (`psibase install --local XNotify`); until then the node hands nothing
# over and contacts no push service.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/XNotify.psi
    PATH packages/local/XNotify/service
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Nft.psi
    PATH packages/user/Nft
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ClientPlugins
)

# Merkle receipts (gofractally/psibase#2447): the `merkle` service a
# service emits its provable events through, and its query service.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Merkle.psi
    PATH packages/user/Merkle
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

# Relay (gofractally/psibase#2448): proven messages between chains. The
# `relay` service, its query service and the verify service `verify-rly`.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Relay.psi
    PATH packages/user/Relay
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Relay_js_DEP} ClientPlugins
)
# Its site holds its page (packages/user/Relay/ui: the networks this one is
# connected to) and its client plugin. cargo_psibase_package takes ONE value
# after DEPENDS, as for the Bridge below.
add_dependencies(Relay_ext ClientPlugins)

# A test service that sends and receives relay messages: in the package
# index, so that a test chain can install it; in no default set.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/RelayTest.psi
    PATH packages/user/Relay/test-service
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Tokens.psi
    PATH packages/user/Tokens
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Tokens_js_DEP} ClientPlugins
)

# The file store on chain (gofractally/psibase#2431): the `ipfs` service, its
# query service, its client plugin and its terminal view (`/cli/cli.wasm`,
# gofractally/psibase#2430). In no default package set yet.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Ipfs.psi
    PATH packages/user/Ipfs
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Ipfs_js_DEP} ClientPlugins
)

# Key roots: the `key-roots` service (each account's two extended public
# keys), its query service and its client plugin, which is its whole site.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/KeyRoots.psi
    PATH packages/user/KeyRoots
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ClientPlugins
)

# The app store (gofractally/psibase#2485): the `appstore` service, its query
# service, its client plugin and its pages. In every default set that has Home.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/AppStore.psi
    PATH packages/user/AppStore
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${AppStore_js_DEP} ClientPlugins
)


# The bridge between chains that run psibase (gofractally/psibase#2449): the
# `bridge` service and its queries, with its page (packages/user/Bridge/ui),
# its client plugin and its terminal view as its site's files. In the
# package index; in no default set.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Bridge.psi
    PATH packages/user/Bridge
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Bridge_js_DEP} ClientPlugins
)
# cargo_psibase_package takes ONE value after DEPENDS (the page's target);
# the rest is dropped. The package takes `/client/client-plugin.wasm` and
# `/cli/cli.wasm` from Bridge/client-plugin/dist, so without this line
# `ninja Bridge` packed whatever plugin an earlier build had left there.
add_dependencies(Bridge_ext ClientPlugins)


# Example and test issuer services for the token ledger's issuer overrides (proxied
# tokens): in the package index, so that a test chain can install them
# (`psibase install TestIssuers`); in no default set and not installed.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/TestIssuers.psi
    PATH packages/user/Tokens/test-issuers
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)


cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Branding.psi
    PATH packages/user/Branding
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/BrotliSvc.psi
    PATH packages/user/BrotliSvc
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/VirtualServer.psi
    PATH packages/system/VirtualServer
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
    DEPENDS ${VServer_js_DEP} VServerClientPlugin
)
# cargo_psibase_package takes ONE value after DEPENDS (the page's target, the
# Resources page of gofractally/psibase#2445); the client plugin and the
# terminal view are taken from VirtualServer/client-plugin/dist, so the
# package waits for them by this line.
add_dependencies(VirtualServer_ext VServerClientPlugin)

# The test service of storage billing (gofractally/psibase#2437): rows of a
# size a test names. In the package index, so that a test chain can install
# it; in no default set and not installed.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/TestStorage.psi
    PATH packages/system/VirtualServer/test-storage
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

# Shared accounts (gofractally/psibase#2536): `roles`, the registry auth
# services publish to; `auth-multi`, the basic auth service of a shared
# account; and the test definer of its tests. Built and in the package
# index, so that a chain can install them; in no default set yet.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Roles.psi
    PATH packages/system/Roles
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
    DEPENDS RolesUiClientPlugins
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/MultiAuth.psi
    PATH packages/system/MultiAuth
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
    DEPENDS RolesUiClientPlugins
)
# Their sites carry modules built outside cargo-psibase (packages/system/MultiAuth/ui/roles-ui.cmake:
# the registry's client plugin; auth-multi's plugin and client plugin), taken from <package>/*/dist. As
# with VirtualServer above, the packages wait for them by these lines.
add_dependencies(Roles_ext RolesUiClientPlugins)
add_dependencies(MultiAuth_ext RolesUiClientPlugins RolesUiAuthMultiPlugin)
add_dependencies(MultiAuth RolesUiAuthMultiPlugin)
# And the "New shared account" page (packages/system/MultiAuth/ui/new, built with the other pages), taken
# from ui/new/dist.
add_dependencies(MultiAuth_ext AuthMultiNew_js)
add_dependencies(MultiAuth AuthMultiNew_js)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/TestDefiner.psi
    PATH packages/system/MultiAuth/test-definer
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Registry.psi
    PATH packages/user/Registry
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/StagedTx.psi
    PATH packages/system/StagedTx
    TARGET_DIR  ${SYSTEM_WORKSPACE_TARGET}
)

# More signature key types (gofractally/psibase#2554). P-384 is an account
# key type (psibase/verifier.hpp) that a chain has only if it installs this
# package: no package names it as a dependency, so the Minimal set is
# without it, and the DevDefault and ProdDefault sets name it themselves, as
# the example of a key type added to a chain. auth-sig refuses a P-384 key
# on a chain that has no verify-384.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/VerifyP384.psi
    PATH packages/system/VerifyP384
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)
# The key type's entry in the App Store, a package of its own beside the
# verify service's (as Accounts is beside AccountsService): VerifyP384
# names no package, so that a small chain installs the verifier alone
# ("Minimal + VerifyP384", rust-node-sign-p384), and THIS one names the
# store and the file store. No code: it gives the account `verify-384` a
# site in Files, which is the listed folder (packages/user/AppStore/STORE.md,
# "A package that lists itself"), with the signer module at its top, where
# the store's door reads it (`/listing/verify-384/signer`), and lists it
# with `appstore.listIfReady` in both scripts. The module's vectors are not
# in the package: the store serves the module only, and the vectors ship
# beside the installed module (VerifyP384Signer, above). `verify-384` serves no pages: nothing answers at its host, and
# nothing makes it public. `signer.wasm` is the module VerifyP384Signer
# builds, the file the tools ship.
set(VERIFY_P384_LISTING ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/VerifyP384/listing)
psibase_package(
    OUTPUT ${SERVICE_DIR}/VerifyP384Listing.psi
    NAME VerifyP384Listing
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "The P-384 key type in the App Store: its listing and its signer module"
    SERVICE verify-384
        SITE ${VERIFY_P384_SIGNER_WASM} /signer.wasm
        SITE ${VERIFY_P384_LISTING}/profile.json /profile.json
        SITE ${VERIFY_P384_LISTING}/appstore /appstore
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/VerifyP384/listing-postinstall.json
        POSTBOOT ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/VerifyP384/listing-postboot.json
    PACKAGE_DEPENDS "VerifyP384(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "AppStore(^${PSIBASE_VERSION}.0)"
    DEPENDS VerifyP384Signer ${VERIFY_P384_SIGNER_WASM}
            ${VERIFY_P384_LISTING}/appstore/listing.md ${VERIFY_P384_LISTING}/appstore/img/icon.svg
)
# The next two are verify services only: nothing names these packages as a
# dependency, and they are in no default set and not in the package index.
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/VerifyFalcon.psi
    PATH packages/system/VerifyFalcon
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)
cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/VerifyMlDsa.psi
    PATH packages/system/VerifyMlDsa
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

# A system service whose Rust build is the one the chain runs
# (gofractally/psibase#3275), for a package that psibase_package puts
# together: the service's module and schema come from its crate
# (packages/system/<Package>/service-rs), and the package keeps its C++ query
# service and everything else as it was.
#
#   cargo_psibase_service(<target> MANIFEST <Cargo.toml> CRATE <name>
#                         WASM <variable> SCHEMA <variable>
#                         [UI_EVENTS <variable>] [QUERY_SCHEMA <variable>])
#
# builds the crate with `cargo-psibase build` and sets the two variables to
# the files that leaves: the module
# (<crate>.wasm) and its schema (<crate>.schema.json). <target> depends on
# both. The package gives the two files as WASM and SCHEMA and names
# <target> in DEPENDS.
#
# The same build leaves two more documents beside those, empty for a
# service that declares nothing of the kind: its UI events
# (<crate>.ui-events.json) and the schema of its queries as text
# (<crate>.query.graphql). UI_EVENTS and QUERY_SCHEMA set a variable to
# each, for the package's keywords of the same names, and make the file
# one of the command's outputs. Name them only for a service that
# declares UI events, or its query root: an empty document is not packed.
#
# - THE COMMAND RUNS IN THE CRATE'S DIRECTORY. That directory is taken from
#   MANIFEST here and cannot be given apart from it. The size of the
#   service's stack, which decides how much memory the service starts with,
#   does not hang on it: it is the crate's `[package.metadata.psibase]
#   stack-size`, which cargo-psibase reads from the manifest and gives to
#   the linker of the module. (It was a `rustflags` of a .cargo/config.toml
#   in the crate, which cargo looks for from the working directory and not
#   from --manifest-path: run anywhere else, the service was linked with
#   the default stack and nothing said so.) RUSTFLAGS and
#   CARGO_ENCODED_RUSTFLAGS are taken out of the command's environment all
#   the same: what the module is built with is what the tree says.
# - rustup starts from the working directory too: these crates are built by
#   the toolchain packages/rust-toolchain.toml names (the toolchain of record
#   for services), unless RUSTUP_TOOLCHAIN names one. The packages that
#   cargo-psibase builds from the build directory get the machine's default.
# - The module is removed first: cargo-psibase keeps
#   a module whose library has not changed, and a module left by an earlier
#   link must not be taken for this one's.
# - ONE TARGET DIRECTORY FOR ALL OF THEM, in the build directory
#   (PSIBASE_RUST_SERVICES_TARGET). Each crate is a workspace of its own
#   with a lock file of its own, and nearly all that one of them compiles,
#   about 240 crates, the next compiles too: with a directory each, every
#   one built all of it again (gofractally/psibase#3523: verify-k1 147 s in
#   an empty directory, 3 s in the one auth-sig was built in, the same
#   bytes). cargo keeps the builds of a directory apart by what each is
#   made from (the crate, its version and features, the profile, the
#   flags), so a crate that two lock files name in different versions is
#   there twice, and cargo-psibase gives a crate the same identity whatever
#   directory it is built in (rust/cargo-psibase/src/rustc_wrapper.rs):
#   tools/check-stored-modules.py builds these crates into one directory
#   too and gets the stored bytes. What a crate leaves is named for the
#   crate (<crate>.wasm), so no two of them may have one name.
# - The lock file is the one checked in (`--locked`, as the build's other
#   cargo commands have it). `cargo-psibase build` hands no argument on to
#   cargo, so the check is the `cargo metadata --locked` that runs first (as
#   tools/check-workspace-hack.sh checks a lock file): it fails where the
#   build would have written the lock file again. Whether cargo may fetch is
#   the environment's to say (CARGO_NET_OFFLINE), as for every other cargo
#   command of the build.
# - The C compiler for wasm32-wasip1 is the one of the wasi-sdk the C++
#   services are built with, set by the three variables that the table of
#   tools/check-stored-modules.py states for VerifyBls/service-rs (blst is
#   C). A crate with no C in it never starts it.
# - What the module is built from is listed as cargo_psibase_package lists a
#   package's (cargo-package-inputs.mjs, _psibase_crate_files): every file
#   of the crate, its manifest among them, and of every crate it
#   depends on by path (rust/psibase, psio, ...), with their workspaces'
#   manifests and lock files; cargo-psibase; and the tester, which writes
#   the schema. So a change in the SDK builds the service again.
# - One of these commands runs at a time (the pool): cargo lets one build
#   at a time into a target directory, and ninja would otherwise start all
#   of them at once, each holding one of its places while it waits.
# - ONCE A MACHINE, where a directory is named for it
#   (-DPSIBASE_CARGO_BUILD_DIR=<directory>, cmake/CargoBuildDir.cmake):
#   cargo then keeps what these builds compile in
#   <directory>/rust-services, for every build directory of the machine,
#   and only what they leave, the modules and their documents, in the
#   target directory above. A second build directory of a checkout then
#   compiles none of the 240 crates again. Not named, all of it is in the
#   target directory.
# tools/build-time/check-rust-services.py holds a configured build to these
# (the ctest entry rust-services-one-target-folder).
include(cmake/CargoBuildDir.cmake)
set_property(GLOBAL APPEND PROPERTY JOB_POOLS cargo_psibase_service=1)
set(PSIBASE_RUST_SERVICES_TARGET ${CMAKE_CURRENT_BINARY_DIR}/packages/system/rust-services-target)
function(cargo_psibase_service target)
    cmake_parse_arguments(PARSE_ARGV 1 ARG "" "MANIFEST;CRATE;WASM;SCHEMA;UI_EVENTS;QUERY_SCHEMA" "")
    if(ARG_UNPARSED_ARGUMENTS OR NOT ARG_MANIFEST OR NOT ARG_CRATE OR NOT ARG_WASM OR NOT ARG_SCHEMA)
        message(FATAL_ERROR "cargo_psibase_service(<target> MANIFEST <Cargo.toml> CRATE <name> WASM <variable> SCHEMA <variable> [UI_EVENTS <variable>] [QUERY_SCHEMA <variable>])")
    endif()
    get_filename_component(manifest ${ARG_MANIFEST} ABSOLUTE BASE_DIR ${CMAKE_CURRENT_SOURCE_DIR})
    get_filename_component(crate-dir ${manifest} DIRECTORY)
    set(target-dir ${PSIBASE_RUST_SERVICES_TARGET})
    set(wasm ${target-dir}/wasm32-wasip1/release/${ARG_CRATE}.wasm)
    set(schema ${target-dir}/wasm32-wasip1/release/${ARG_CRATE}.schema.json)
    # (written again by every run of the command: the module is removed
    # first, and cargo-psibase then writes all it leaves beside it)
    set(documents)
    if(ARG_UI_EVENTS)
        set(ui-events ${target-dir}/wasm32-wasip1/release/${ARG_CRATE}.ui-events.json)
        list(APPEND documents ${ui-events})
    endif()
    if(ARG_QUERY_SCHEMA)
        set(query-schema ${target-dir}/wasm32-wasip1/release/${ARG_CRATE}.query.graphql)
        list(APPEND documents ${query-schema})
    endif()

    find_program(PSIBASE_NODE node REQUIRED)
    get_property(metadata-files GLOBAL PROPERTY PSIBASE_CARGO_METADATA_FILES)
    execute_process(
        COMMAND ${PSIBASE_NODE} ${CMAKE_CURRENT_SOURCE_DIR}/libraries/psibase/sdk/cargo-package-inputs.mjs
            ${manifest} ${CMAKE_CURRENT_BINARY_DIR}/cargo-packages/metadata ${metadata-files}
        OUTPUT_VARIABLE listed
        COMMAND_ERROR_IS_FATAL ANY
    )
    set(inputs)
    string(REPLACE "\n" ";" listed "${listed}")
    foreach(line IN LISTS listed)
        if(line MATCHES "^crate\t(.+)$")
            set(crate ${CMAKE_MATCH_1})
            _psibase_crate_files(${crate} files)
            list(APPEND inputs ${files})
            set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${crate}/Cargo.toml)
        elseif(line MATCHES "^input\t(.+)$")
            list(APPEND inputs ${CMAKE_MATCH_1})
        elseif(line MATCHES "^metadata\t(.+)$")
            set_property(GLOBAL APPEND PROPERTY PSIBASE_CARGO_METADATA_FILES ${CMAKE_MATCH_1})
        endif()
    endforeach()
    list(REMOVE_DUPLICATES inputs)

    set(environment --unset=RUSTFLAGS --unset=CARGO_ENCODED_RUSTFLAGS)
    if(DEFINED WASI_SDK_PREFIX)
        list(APPEND environment
            CC_wasm32_wasip1=${WASI_SDK_PREFIX}/bin/clang
            AR_wasm32_wasip1=${WASI_SDK_PREFIX}/bin/llvm-ar
            CFLAGS_wasm32_wasip1=--sysroot=${WASI_SDK_PREFIX}/share/wasi-sysroot)
    endif()
    # (the directory or OFF, as cmake/CargoBuildDir.cmake left it)
    if(NOT "${PSIBASE_CARGO_BUILD_DIR}" STREQUAL "OFF")
        list(APPEND environment CARGO_BUILD_BUILD_DIR=${PSIBASE_CARGO_BUILD_DIR}/rust-services)
    endif()
    add_custom_command(
        OUTPUT ${wasm} ${schema} ${documents}
        COMMAND cargo metadata --locked --format-version 1 --manifest-path ${manifest} > /dev/null
        COMMAND ${CMAKE_COMMAND} -E rm -f ${wasm}
        COMMAND ${CMAKE_COMMAND} -E env ${environment}
            ${PSIBASE_CARGO_PSIBASE} build
            --manifest-path ${manifest}
            --target-dir ${target-dir}
            --psitest ${PSIBASE_TESTER_EXECUTABLE}
        WORKING_DIRECTORY ${crate-dir}
        DEPENDS ${PSIBASE_CARGO_PSIBASE} cargo-psibase ${PSIBASE_TESTER_EXECUTABLE} psibase-tester ${wasm-deps} ${inputs}
        JOB_POOL cargo_psibase_service
        COMMENT "Building ${ARG_CRATE} (the Rust build of a system service) with cargo-psibase"
        VERBATIM
    )
    add_custom_target(${target} DEPENDS ${wasm} ${schema} ${documents})
    set(${ARG_WASM} ${wasm} PARENT_SCOPE)
    set(${ARG_SCHEMA} ${schema} PARENT_SCOPE)
    if(ARG_UI_EVENTS)
        set(${ARG_UI_EVENTS} ${ui-events} PARENT_SCOPE)
    endif()
    if(ARG_QUERY_SCHEMA)
        set(${ARG_QUERY_SCHEMA} ${query-schema} PARENT_SCOPE)
    endif()
endfunction()

psibase_service_form_module(AuthSig
    WASM AUTH_SIG_WASM
    SCHEMA AUTH_SIG_SCHEMA
    TARGET AUTH_SIG_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthSigService.psi
    NAME AuthSigService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service using Botan to verify signatures"
    SERVICE auth-sig
        WASM ${AUTH_SIG_WASM}
        SCHEMA ${AUTH_SIG_SCHEMA}
        SERVER auth-sig+1
    SERVICE auth-sig+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RAuthSig.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RAuthSig-schema.json
    DEPENDS wasm ${AUTH_SIG_TARGET}
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "VerifyK1(^${PSIBASE_VERSION}.0)" "VerifyR1(^${PSIBASE_VERSION}.0)" "VerifyBr1(^${PSIBASE_VERSION}.0)"
)

# The verifier services. psibase/verifier.hpp says which of them a key may
# use. auth-sig depends on those of the two 256-bit curves, so that an
# account can choose any verifier allowed for such a key. (VerifyP384 is
# not one of its dependencies: above.)
psibase_service_form_module(VerifyK1
    WASM VERIFY_K1_WASM
    SCHEMA VERIFY_K1_SCHEMA
    TARGET VERIFY_K1_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/VerifyK1.psi
    NAME VerifyK1
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Verifies signatures made with secp256k1 keys"
    SERVICE verify-k1
        WASM ${VERIFY_K1_WASM}
        SCHEMA ${VERIFY_K1_SCHEMA}
        FLAGS isVerify
    DEPENDS wasm ${VERIFY_K1_TARGET}
)

psibase_service_form_module(VerifyR1
    WASM VERIFY_R1_WASM
    SCHEMA VERIFY_R1_SCHEMA
    TARGET VERIFY_R1_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/VerifyR1.psi
    NAME VerifyR1
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Verifies signatures made with secp256r1 (P-256) keys, using Botan"
    SERVICE verify-r1
        WASM ${VERIFY_R1_WASM}
        SCHEMA ${VERIFY_R1_SCHEMA}
        FLAGS isVerify
    DEPENDS wasm ${VERIFY_R1_TARGET}
)

# (verify-br1 has no Rust build: its module is the C++ one.)
psibase_package(
    OUTPUT ${SERVICE_DIR}/VerifyBr1.psi
    NAME VerifyBr1
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Verifies signatures made with secp256r1 (P-256) keys, using BearSSL. Accounts opt in."
    SERVICE verify-br1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/VerifyBr1.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/VerifyBr1-schema.json
        FLAGS isVerify
    DEPENDS wasm
)

# Not a dependency of any package: a network that proves finality with one
# aggregated signature (gofractally/psibase#2399) installs it.
psibase_service_form_module(VerifyBls
    WASM VERIFY_BLS_WASM
    SCHEMA VERIFY_BLS_SCHEMA
    TARGET VERIFY_BLS_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/VerifyBls.psi
    NAME VerifyBls
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Verifies BLS12-381 signatures, alone or one signature of several keys"
    SERVICE verify-bls
        WASM ${VERIFY_BLS_WASM}
        SCHEMA ${VERIFY_BLS_SCHEMA}
        FLAGS isVerify
    DEPENDS wasm ${VERIFY_BLS_TARGET}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthSig.psi
    NAME AuthSig
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service using Botan to verify signatures"
    SERVICE auth-sig
        SITE ${Plugins_OUTPUT_FILE_auth_sig} /plugin.wasm
        # The account page (auth-sig.<network>/, opened from Home's account menu): plain files of the
        # folder, nothing to build. (No store listing: it is reached from the account menu.) Its terminal side
        # (AuthSig/client-plugin and AuthSig/cli-view) is built by packages/system/MultiAuth/ui/roles-ui.cmake.
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/index.html /index.html
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/_csp /_csp
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/base.css /base.css
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/shared.css /shared.css
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/page.css /page.css
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/main.js /main.js
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/security-data.js /security-data.js
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/hooks.js /hooks.js
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthSig/ui/site/page-config.js /page-config.js
        SITE ${ROLES_UI_AUTH_SIG_CLIENT} /client/client-plugin.wasm
        SITE ${ROLES_UI_AUTH_SIG_CLI} /cli/cli.wasm
    DEPENDS ${Plugins_DEP} RolesUiClientPlugins
    # (A plugin's imports are resolved to service accounts through the
    # exports of the packages its own package depends on. This plugin
    # imports no billing plugin, and the package names none.)
    PACKAGE_DEPENDS "AuthSigService(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
)

set(COMMON_API ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi)
set(THIRD_SRC ${COMMON_API}/common/resources/thirdParty/src)
set(THIRD_FILES
    ${THIRD_SRC}/htm.module.js
    ${THIRD_SRC}/react-dom.production.min.js
    ${THIRD_SRC}/react.production.min.js)

psibase_package(
    OUTPUT ${SERVICE_DIR}/CommonApi.psi
    NAME CommonApi
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Service that contains the common files and libraries used by apps on psibase"
    SERVICE common-api
        WASM ${CMAKE_CURRENT_BINARY_DIR}/CommonApi.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/CommonApi-schema.json
        SERVER common-api
        SITE      ${COMMON_API}/common/packages/common-lib/dist/common-lib.js common/common-lib.js
        SITE      ${COMMON_API}/common/packages/common-lib/dist/account.js    common/account.js
        SITE      ${COMMON_API}/common/packages/common-lib/dist/preferences.js common/preferences.js
        SITE      ${COMMON_API}/common/packages/common-lib/dist/tapos.js      common/tapos.js
        SITE GLOB ${COMMON_API}/common/resources/*.mjs                        common/
        SITE GLOB ${THIRD_FILES}                                              common
        SITE      ${COMPONENT_BIN_DIR}/${ComponentParser_OUTPUT_FILE}         /common/${ComponentParser_OUTPUT_FILE}
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi/common/packages/plugin-tester/ui/dist/* /common/plugin-tester/
        SITE      ${COMMON_API}/common/default-pages/index.html               /common/default-pages/index.html
        SITE      ${COMMON_API}/common/default-pages/style.css                /common/default-pages/style.css
        SITE      ${COMMON_API}/common/default-pages/page.js                  /common/default-pages/page.js
        # The shared library is kept in Files: the folder `site` of common-api's files (its `/common/...`), which
        # the http service asks on every host (packages/user/Ipfs/SITES.md). The policy of the one page that has
        # its own (the "Nothing here yet" page) is `_csp-paths`, word for word what `sites` was told.
        SITE      ${COMMON_API}/site-settings/_csp-paths                      /_csp-paths
    DEPENDS CommonApiCommonLib_js
    DEPENDS ${ComponentParser_DEP}
    DEPENDS ${PluginTester_js_DEP}
    DEPENDS wasm
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)"
)

# The services that are written in C++ and in Rust
# (cmake/ServiceForms.cmake). psibase_service_form_module gives a package
# the module and the schema of the form this build packs, and declares the
# Rust form only where that is the form. (TransactService and
# AccountsService stand here and not with the packages Transact and
# Accounts above: cargo_psibase_service has to be defined first.)
psibase_service_form_module(Transact
    WASM TRANSACT_WASM
    SCHEMA TRANSACT_SCHEMA
    TARGET TRANSACT_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/TransactService.psi
    NAME TransactService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "All transactions enter the chain through this service"
    SERVICE transact
        WASM ${TRANSACT_WASM}
        SCHEMA ${TRANSACT_SCHEMA}
        FLAGS isPrivileged
        SERVER transact+1
    SERVICE transact+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RTransact.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RTransact-schema.json
        FLAGS isPrivileged
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Transact/src/postinstall.json
    DEPENDS wasm ${TRANSACT_TARGET}
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "CpuLimit(^${PSIBASE_VERSION}.0)" "Db(^${PSIBASE_VERSION}.0)" "EventsService(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_service_form_module(Accounts
    WASM ACCOUNTS_WASM
    SCHEMA ACCOUNTS_SCHEMA
    TARGET ACCOUNTS_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/AccountsService.psi
    NAME AccountsService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "This service facilitates the creation of new accounts"
    SERVICE accounts
        WASM ${ACCOUNTS_WASM}
        SCHEMA ${ACCOUNTS_SCHEMA}
        SERVER accounts+1
        # Starts the service and creates the `guest` account, which uses
        # auth-none (gofractally/psibase#2307; doc/src/default-apps/accounts.md)
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Accounts/postinstall.json
    SERVICE accounts+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RAccounts.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RAccounts-schema.json
    DEPENDS wasm ${ACCOUNTS_TARGET}
    PACKAGE_DEPENDS "AuthDelegateService(^${PSIBASE_VERSION}.0)" "AuthNone(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_service_form_module(AuthDelegate
    WASM AUTH_DELEGATE_WASM
    SCHEMA AUTH_DELEGATE_SCHEMA
    TARGET AUTH_DELEGATE_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthDelegateService.psi
    NAME AuthDelegateService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service that delegates authorization to another account"
    SERVICE auth-delg
        WASM ${AUTH_DELEGATE_WASM}
        SCHEMA ${AUTH_DELEGATE_SCHEMA}
        SERVER auth-delg+1
    SERVICE auth-delg+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RAuthDelegate.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RAuthDelegate-schema.json
    DEPENDS wasm ${AUTH_DELEGATE_TARGET}
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthDelegate.psi
    NAME AuthDelegate
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service that delegates authorization to another account. The owned-account role pieces are an example of how an auth service joins the role system; they are not meant for everyday use."
    SERVICE auth-delg
        SITE ${Plugins_OUTPUT_FILE_auth_delegate} /plugin.wasm
        SITE ${AUTH_DELG_CLIENT_PLUGIN_FILE} /client/client-plugin.wasm
        # The account's own page (auth-delg.<network>/) and "New account" (auth-delg.<network>/new.html), both of
        # packages/system/AuthDelegate/ui (views of the client plugin),
        # kept in Files with the rest of the site. The page's policy is a file of the folder.
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthDelegate/ui/dist/* /
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/AuthDelegate/site-settings/_csp /_csp
        EXPORT auth-delegate
    DEPENDS ${Plugins_DEP} ${AuthDelegate_js_DEP} AuthDelegateClientPlugin
    PACKAGE_DEPENDS "AuthDelegateService(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
)

psibase_service_form_module(AuthAny
    WASM AUTH_ANY_WASM
    SCHEMA AUTH_ANY_SCHEMA
    TARGET AUTH_ANY_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthAny.psi
    NAME AuthAny
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Insecure auth service that allows any access"
    SERVICE auth-any
        WASM ${AUTH_ANY_WASM}
        SCHEMA ${AUTH_ANY_SCHEMA}
        SITE ${Plugins_OUTPUT_FILE_auth_any} /plugin.wasm
    DEPENDS wasm ${AUTH_ANY_TARGET}
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)"
)

psibase_service_form_module(AuthNone
    WASM AUTH_NONE_WASM
    SCHEMA AUTH_NONE_SCHEMA
    TARGET AUTH_NONE_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthNone.psi
    NAME AuthNone
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service that rejects every authorization"
    SERVICE auth-none
        WASM ${AUTH_NONE_WASM}
        SCHEMA ${AUTH_NONE_SCHEMA}
        SITE ${Plugins_OUTPUT_FILE_auth_none} /plugin.wasm
    DEPENDS wasm ${AUTH_NONE_TARGET}
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)"
)

psibase_service_form_module(CpuLimit
    WASM CPU_LIMIT_WASM
    SCHEMA CPU_LIMIT_SCHEMA
    TARGET CPU_LIMIT_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/CpuLimit.psi
    NAME CpuLimit
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Service that manages CPU billing"
    SERVICE cpu-limit
        WASM ${CPU_LIMIT_WASM}
        SCHEMA ${CPU_LIMIT_SCHEMA}
        FLAGS isPrivileged allowSubjectiveMode
    DEPENDS wasm ${CPU_LIMIT_TARGET}
)

psibase_service_form_module(Db
    WASM DB_WASM
    SCHEMA DB_SCHEMA
    TARGET DB_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/Db.psi
    NAME Db
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages service access to the KV database"
    SERVICE db
        WASM ${DB_WASM}
        SCHEMA ${DB_SCHEMA}
        FLAGS isPrivileged
    DEPENDS wasm ${DB_TARGET}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Docs.psi
    NAME Docs
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Psibase documentation"
    SERVICE docs
        # The site is kept in Files (the folder `site` of the account's files; packages/user/Ipfs/SITES.md).
        # Its settings are files of that folder, word for word what `sites` was told in postinstall.
        SITE GLOB ${CMAKE_CURRENT_BINARY_DIR}/book/html/* /
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/doc/site-settings/_csp /_csp
    PACKAGE_DEPENDS "Ipfs(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    DEPENDS doc ${CMAKE_CURRENT_BINARY_DIR}/book/html/index.html
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/DynLd.psi
    NAME DynLd
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Allows services to be installed to different accounts without recompiling"
    SERVICE dyn-ld
        WASM ${CMAKE_CURRENT_BINARY_DIR}/DynLd.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/DynLd-schema.json
        SERVER dyn-ld+1
    SERVICE dyn-ld+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RDynLd.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RDynLd-schema.json
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm
)

# The dock, served at home.<root> (gofractally/psibase#2444, an experiment):
# one top-level page that carries the account and the apps and runs each
# app's page in a frame. Static files only. Development networks only
# (DevDefault): the name is provisional, and an app's page may be framed by
# this host only where the app's own content policy names it.
psibase_package(
    OUTPUT ${SERVICE_DIR}/Home.psi
    NAME Home
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "The dock: your account and your apps on one page, each app in a frame"
    SERVICE home
        # The site is kept in Files (the folder `site` of home's files; packages/user/Ipfs/SITES.md), so that
        # what the dock is made of is under a root the chain proves. Its settings are files of that folder:
        # the policy (`_csp`), the one page that has another (`_csp-paths`: /opener.html), single-page (`_spa`).
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Home/ui/dist/*  /
        # The dock's client plugin: its settings file in the user's own files, through the Files app's plugin.
        SITE ${ClientPlugin_FILE_home} /client/client-plugin.wasm
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Home/site-settings/_csp /_csp
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Home/site-settings/_csp-paths /_csp-paths
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Home/site-settings/_spa /_spa
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Home/site-settings/_routes /_routes
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Home/postinstall.json
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)" "Supervisor(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Vault(^${PSIBASE_VERSION}.0)"
    DEPENDS ${Home_js_DEP} ClientPlugins
)

# The key vault, served at vault.<root> (gofractally/psibase#2334): the
# passkey and every private key live on this origin, apart from Supervisor.
# Static files only; apps reach it through host:vault and Supervisor.
psibase_package(
    OUTPUT ${SERVICE_DIR}/Vault.psi
    NAME Vault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "The key vault: passkey and keys on an origin of their own"
    SERVICE vault
        # The site is kept in Files (packages/user/Ipfs/SITES.md): the vault's pages are under a root the
        # chain proves. The policy of the site (`_csp`) and of each page that has its own (`_csp-paths`:
        # passkey, frame, cli-login, enter) are files of the folder, word for word what `sites` was told.
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Vault/ui/dist/*  /
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Vault/site-settings/_csp /_csp
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Vault/site-settings/_csp-paths /_csp-paths
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Vault/postinstall.json
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Supervisor(^${PSIBASE_VERSION}.0)"
    DEPENDS ${Vault_js_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Nop.psi
    NAME Nop
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Service that does nothing"
    SERVICE nop
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Nop.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Nop-schema.json
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Sites.psi
    NAME Sites
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Provides web hosting to non-service accounts"
    SERVICE sites
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Sites.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Sites-schema.json
        SERVER sites
        DATA ${Plugins_OUTPUT_FILE_sites} /plugin.wasm
        DATA ${ClientPlugin_FILE_sites} /client/client-plugin.wasm
    DEPENDS wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "BrotliSvc(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
)

psibase_service_form_module(Producers
    WASM PRODUCERS_WASM
    SCHEMA PRODUCERS_SCHEMA
    TARGET PRODUCERS_TARGET
    UI_EVENTS PRODUCERS_UI_EVENTS
)
# Its query service is Rust too (the crate beside the service's): pql and
# nothing else. The package carries the schema of its queries as text.
cargo_psibase_service(ProducersQueryRust
    MANIFEST packages/system/Producers/query-service/Cargo.toml
    CRATE r-producers
    WASM PRODUCERS_QUERY_WASM
    SCHEMA PRODUCERS_QUERY_SCHEMA
    QUERY_SCHEMA PRODUCERS_QUERY_TEXT
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/Producers.psi
    NAME Producers
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages the active producers"
    SERVICE producers
        WASM ${PRODUCERS_WASM}
        SCHEMA ${PRODUCERS_SCHEMA}
        UI_EVENTS ${PRODUCERS_UI_EVENTS}
        # The app's client plugin (packages/system/Producers/client-plugin, one of `ClientPlugins`): what a view
        # reads the producers and sends their actions by. The app ships a service, a query service and this
        # plugin. It has no page and no terminal view yet: packages/system/Producers/ui holds only the queries
        # a page will ask, and no line of the build names it.
        SITE ${ClientPlugin_FILE_producers} /client/client-plugin.wasm
        FLAGS isPrivileged
        SERVER producers+1
    SERVICE producers+1
        WASM ${PRODUCERS_QUERY_WASM}
        SCHEMA ${PRODUCERS_QUERY_SCHEMA}
        QUERY_SCHEMA ${PRODUCERS_QUERY_TEXT}
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Producers/src/postinstall.json
    DEPENDS wasm ${PRODUCERS_TARGET} ProducersQueryRust ClientPlugins
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "AccountsService(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION})" "Ipfs(^${PSIBASE_VERSION}.0)" "StagedTx(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "AuthSig(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/HttpServer.psi
    NAME HttpServer
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "The `http` service routes HTTP requests to the appropriate service"
    SERVICE http
        WASM ${CMAKE_CURRENT_BINARY_DIR}/HttpServer.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/HttpServer-schema.json
        SERVER http+1
        FLAGS isPrivileged
    SERVICE http+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RHttpServer.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RHttpServer-schema.json
    # GraphQL text to pql and back, for http's virtual /graphql
    SERVICE http+2
        WASM ${CMAKE_CURRENT_BINARY_DIR}/GraphqlProxy.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/GraphqlProxy-schema.json
    DEPENDS wasm
)

psibase_service_form_module(SetCode
    WASM SETCODE_WASM
    SCHEMA SETCODE_SCHEMA
    TARGET SETCODE_TARGET
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/SetCode.psi
    NAME SetCode
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "All compiled code is uploaded to the chain through this service"
    SERVICE setcode
        WASM ${SETCODE_WASM}
        SCHEMA ${SETCODE_SCHEMA}
        SITE ${Plugins_OUTPUT_FILE_setcode} /plugin.wasm
        FLAGS isPrivileged
        SERVER setcode+1
        INIT
    SERVICE setcode+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RSetCode.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RSetCode-schema.json
    DEPENDS wasm ${SETCODE_TARGET}
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/EventsService.psi
    NAME EventsService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Indexes events and provides querying"
    SERVICE events
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Events.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Events-schema.json
        SERVER events+1
    SERVICE events+2
        WASM ${CMAKE_CURRENT_BINARY_DIR}/EventIndex.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/EventIndex-schema.json
        FLAGS allowCallbackMode
    SERVICE events+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/REvents.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/REvents-schema.json
    DEPENDS wasm
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Events.psi
    NAME Events
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Indexes events and provides querying"
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Events/src/postinstall.json
    DEPENDS wasm
    # FIXME: The existence of this service forces anything that depends
    # on Events to be installed after it. Figure out a way to represent
    # this constraint more directly.
    SERVICE events+3
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Nop.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Nop-schema.json
    PACKAGE_DEPENDS "EventsService(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "TransactService(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Explorer.psi
    NAME Explorer
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Block explorer"
    SERVICE explorer
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Explorer.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Explorer-schema.json
        SERVER explorer
        # The site is kept in Files (the folder `site` of the account's files; packages/user/Ipfs/SITES.md),
        # which the service serves itself (single-page: `_spa`, what `sites.enablespa` was).
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Explorer/ui/dist/* /
        SITE ${Plugins_OUTPUT_FILE_explorer} /plugin.wasm
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Explorer/site-settings/_spa /_spa
    DEPENDS ${Explorer_js_DEP}
    DEPENDS ${Plugins_DEP}
    DEPENDS wasm
    PACKAGE_DEPENDS "Accounts(^${PSIBASE_VERSION}.0)" "AuthDelegate(^${PSIBASE_VERSION}.0)" "AuthDyn(^${PSIBASE_VERSION}.0)" "AuthSig(^${PSIBASE_VERSION}.0)" "Branding(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Packages(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Producers(^${PSIBASE_VERSION}.0)" "Registry(^${PSIBASE_VERSION}.0)" "SetCode(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "VirtualServer(^${PSIBASE_VERSION}.0)"
)

# `invite+2`: the invite service's pql queries, and each invite's own address
# (`/i/<id>`: the document a link preview reads, and its picture). It is a
# Rust service (packages/user/Invite/query-service) beside the two C++ ones,
# in the invite service's own package: `invite+1` hands it `/pql`,
# `/pql-schema` and `/i/`. Built as the query service of Producers is, by
# cargo_psibase_service: its crate is a workspace of its own, with its own
# lock file. The package carries the schema of its queries as text.
cargo_psibase_service(InvitePql
    MANIFEST packages/user/Invite/query-service/Cargo.toml
    CRATE r-invite-pql
    WASM INVITE_PQL_WASM
    SCHEMA INVITE_PQL_SCHEMA
    QUERY_SCHEMA INVITE_PQL_QUERY
)
# The invite SERVICE, without the app: the two C++ services and the query
# service. No default set of the base but DevDefault names it, and Minimal
# never does: a network that wants sign-up by invitation names the package
# in its own set. The app (its page, its client plugin, its terminal view
# and the older plugin) is another package, Invite, below.
psibase_package(
    OUTPUT ${SERVICE_DIR}/InviteService.psi
    NAME InviteService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Create invite links to apps. An invite can facilitate the creation of one or more new accounts."
    # Credentials: the service issues, reads and consumes a credential for
    # every invite (Invite.cpp `to<Credentials>()`); without `cred-sys` no
    # invite can be made or used.
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "Credentials(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Nft(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)"
    SERVICE invite
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Invite.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Invite-schema.json
        SERVER invite+1
        INIT
    SERVICE invite+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RInvite.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RInvite-schema.json
    SERVICE invite+2
        WASM ${INVITE_PQL_WASM}
        SCHEMA ${INVITE_PQL_SCHEMA}
        QUERY_SCHEMA ${INVITE_PQL_QUERY}
    DEPENDS wasm InvitePql
)

# The app: its page and the accept page's script and style (ui/dist), its
# client plugin, its terminal view, and the older plugin. The accept page is
# for somebody who is signed in to nothing: the app is public
# (postinstall.json), and the dock may frame its own page
# (site-settings/_csp).
# THE SITE IS KEPT IN FILES (`SITE`: the folder `site` of `invite`'s files in
# `ipfs`, which the service's server names, RInvite.cpp `serveSite`);
# `sites` is deprecated and nothing is put there
# (packages/user/Ipfs/SITES.md).
# No package of a favor service is named: the base has none. In DevDefault
# only, as InviteService is.
psibase_package(
    OUTPUT ${SERVICE_DIR}/Invite.psi
    NAME Invite
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Create invite links to apps. An invite can facilitate the creation of one or more new accounts."
    PACKAGE_DEPENDS "Accounts(^${PSIBASE_VERSION}.0)" "Aes(^${PSIBASE_VERSION}.0)" "Base64(^${PSIBASE_VERSION}.0)" "Credentials(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "InviteService(^${PSIBASE_VERSION}.0)" "Nft(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Vault(^${PSIBASE_VERSION}.0)" "AppStore(^${PSIBASE_VERSION}.0)"
    SERVICE invite
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/ui/dist/* /
        SITE ${ClientPlugin_FILE_invite} /client/client-plugin.wasm
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/client-plugin/dist/cli/cli.wasm /cli/cli.wasm
        SITE ${Plugins_OUTPUT_FILE_invite} /plugin.wasm
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/site-settings/_csp /_csp
        # The store's listing rides in the site, and the package lists itself (packages/user/AppStore/STORE.md,
        # "A package that lists itself"): `appstore.listIfReady` in BOTH scripts, the words of
        # listing/profile.json. An install lists in the postinstall, a boot in the postboot.
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/listing/profile.json /profile.json
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/listing/appstore /appstore
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/postinstall.json
        POSTBOOT ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/postboot.json
    DEPENDS ${Invite_js_DEP} ${Plugins_DEP} ClientPlugins
            ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/listing/appstore/listing.md ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Invite/listing/appstore/img/icon.svg
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Supervisor.psi
    NAME Supervisor
    VERSION ${PSIBASE_VERSION}.0
    # Vault: every key operation and the passkey sign-in are asked of the
    # vault's frame (ui/src/vault-client.ts, main.ts). Vault names Supervisor
    # in turn; neither's installation calls the other.
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)" "DynLd(^${PSIBASE_VERSION}.0)" "Vault(^${PSIBASE_VERSION}.0)"
    SERVICE supervisor
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Supervisor/ui/dist/* /
        SITE ${SUPERVISOR_WASM} /supervisor.wasm
        # The site is kept in Files (packages/user/Ipfs/SITES.md). The policy of the site (`_csp`) and of each
        # page that has its own (`_csp-paths`) are files of the folder, word for word what `sites` was told.
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Supervisor/site-settings/_csp /_csp
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Supervisor/site-settings/_csp-paths /_csp-paths
    DEPENDS ${Supervisor_js_DEP} SupervisorWasm ${SUPERVISOR_WASM}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Permissions.psi
    NAME Permissions
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Handler for client-side permissions"
    PACKAGE_DEPENDS "Ipfs(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE perms
        # The site is kept in Files (the folder `site` of the account's files; packages/user/Ipfs/SITES.md).
        # Its settings are files of that folder, word for word what `sites` was told in postinstall.
        SITE ${Plugins_OUTPUT_FILE_permissions} /plugin.wasm
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Permissions/ui/dist/* /
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Permissions/site-settings/_csp-paths /_csp-paths
        EXPORT permissions
    DEPENDS ${Permissions_js_DEP}
    DEPENDS ${Plugins_DEP}
)



psibase_package(
    OUTPUT ${SERVICE_DIR}/Config.psi
    NAME Config
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "A dashboard for developers to create and manage apps"
    PACKAGE_DEPENDS
        "Branding(^${PSIBASE_VERSION})"
        "Host(^${PSIBASE_VERSION})"
        "HttpServer(^${PSIBASE_VERSION})"
        "Ipfs(^${PSIBASE_VERSION})" "Sites(^${PSIBASE_VERSION})" 
        "Accounts(^${PSIBASE_VERSION})" 
        "CommonApi(^${PSIBASE_VERSION})" 
        "Registry(^${PSIBASE_VERSION})" 
        "StagedTx(^${PSIBASE_VERSION})" 
        "Packages(^${PSIBASE_VERSION})"
        "StagedTx(^${PSIBASE_VERSION})"
        "Transact(^${PSIBASE_VERSION})"
        "SetCode(^${PSIBASE_VERSION})"
        "Tokens(^${PSIBASE_VERSION})"
        "VirtualServer(^${PSIBASE_VERSION})"
        "ClientData(^${PSIBASE_VERSION})"
        "AppStore(^${PSIBASE_VERSION})"
    SERVICE config
        # The site is kept in Files (the folder `site` of the account's files; packages/user/Ipfs/SITES.md).
        # Its settings are files of that folder, word for word what `sites` was told in postinstall.
        SITE GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/ui/dist/* /
        SITE ${Plugins_OUTPUT_FILE_config} /plugin.wasm
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/site-settings/_csp /_csp
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/site-settings/_spa /_spa
        # The store's listing rides in the site, and the package lists itself (packages/user/AppStore/STORE.md,
        # "A package that lists itself"): `appstore.listIfReady` in BOTH scripts, the words of
        # listing/profile.json. An install lists in the postinstall, a boot in the postboot. Listed, Config is an
        # app Home's dock opens (home.<network>/@config/); `_csp` lets the dock frame it.
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/listing/profile.json /profile.json
        SITE ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/listing/appstore /appstore
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/postinstall.json
        POSTBOOT ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/postboot.json
    DEPENDS ${Config_js_DEP}
    DEPENDS ${Plugins_DEP}
            ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/listing/appstore/listing.md ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/listing/appstore/img/icon.svg
)

# The test accounts: what a test boots when it needs accounts that act. A
# package's postinstall can only act as the package's own accounts, which
# stay under the installer's authority, so the funds are given by the test
# itself after the boot (gofractally/psibase#2428).
psibase_package(
    OUTPUT ${SERVICE_DIR}/TestUsers.psi
    NAME TestUsers
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Creates accounts alice & bob for tests, which fund them on the token ledger (fund_test_users in programs/psinode/tests/psinode.py). Not for production use."
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "AuthAny(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)"
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Tokens/src/TestUsers.json
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Packages.psi
    NAME Packages
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Package manager for psibase apps"
    SERVICE packages
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Packages.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Packages-schema.json
        SERVER packages+1
        SITE ${Plugins_OUTPUT_FILE_packages} /plugin.wasm
    SERVICE packages+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RPackages.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RPackages-schema.json
    DEPENDS wasm ${Plugins_DEP}
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "SetCode(^${PSIBASE_VERSION}.0)" "Ipfs(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "StagedTx(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Nop(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XAdmin.psi
    NAME XAdmin
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Dashboard for node administrators"
    LOCAL
    SERVICE x-admin
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XAdmin.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XAdmin-schema.json
        FLAGS isPrivileged
        SERVER x-admin
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/local/XAdmin/ui/dist/* /
    DEPENDS wasm ${XAdmin_js_DEP}
    PACKAGE_DEPENDS XHttp XSites XCommonApi
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XCommonApi.psi
    NAME XCommonApi
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Service that contains the common files and libraries used by apps on psibase"
    LOCAL
    SERVICE x-common
        WASM ${CMAKE_CURRENT_BINARY_DIR}/CommonApi.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/CommonApi-schema.json
        SERVER x-common
        DATA      ${COMMON_API}/common/packages/common-lib/dist/common-lib.js common/common-lib.js
        DATA      ${COMMON_API}/common/packages/common-lib/dist/account.js    common/account.js
        DATA      ${COMMON_API}/common/packages/common-lib/dist/preferences.js common/preferences.js
        DATA      ${COMMON_API}/common/packages/common-lib/dist/tapos.js      common/tapos.js
        DATA GLOB ${COMMON_API}/common/resources/*.mjs                        common/
        DATA GLOB ${THIRD_FILES}                                              common
        DATA      ${COMPONENT_BIN_DIR}/${ComponentParser_OUTPUT_FILE}         /common/${ComponentParser_OUTPUT_FILE}
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi/common/packages/plugin-tester/ui/dist/* /common/plugin-tester/
    DEPENDS CommonApiCommonLib_js
    DEPENDS ${ComponentParser_DEP}
    DEPENDS ${PluginTester_js_DEP}
    DEPENDS wasm
    PACKAGE_DEPENDS "XHttp(^${PSIBASE_VERSION}.0)" "XSites(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XDb.psi
    NAME XDb
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages access to subjective databases"
    LOCAL
    SERVICE x-db
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XDb.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XDb-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XHttp.psi
    NAME XHttp
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Entry point for HTTP requests"
    LOCAL
    SERVICE x-http
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XHttp.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XHttp-schema.json
        SERVER x-http
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XKeys.psi
    NAME XKeys
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Allows services to manage keys and sign transactions"
    LOCAL
    SERVICE x-keys
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XKeys.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XKeys-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XPackages.psi
    NAME XPackages
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages local packages"
    LOCAL
    SERVICE x-packages
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XPackages.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XPackages-schema.json
        SERVER x-packages
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XPeers.psi
    NAME XPeers
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Mangages p2p connections"
    LOCAL
    SERVICE x-peers
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XPeers.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XPeers-schema.json
        SERVER x-peers
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XProxy.psi
    NAME XProxy
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Simple reverse proxy"
    LOCAL
    SERVICE x-proxy
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XProxy.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XProxy-schema.json
        SERVER x-proxy
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/local/XProxy/ui/dist/* /
    DEPENDS wasm ${XProxy_js_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XIpfs.psi
    NAME XIpfs
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "The node's store for public files, addressed by IPFS content id"
    LOCAL
    SERVICE x-ipfs
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XIpfs.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XIpfs-schema.json
        SERVER x-ipfs
    PACKAGE_DEPENDS XHttp XAdmin
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XSignup.psi
    NAME XSignup
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Turns passkey guests into named accounts after a provider sign-in"
    LOCAL
    SERVICE x-signup
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XSignup.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XSignup-schema.json
        SERVER x-signup
    PACKAGE_DEPENDS XHttp XAdmin XKeys XTimer
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XRun.psi
    NAME XRun
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Wrapper around the host API to dispatch asynchronous tasks"
    LOCAL
    SERVICE x-run
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XRun.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XRun-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XSites.psi
    NAME XSites
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages static content for local services"
    LOCAL
    SERVICE x-sites
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XSites.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XSites-schema.json
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XIndex.psi
    NAME XIndex
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Stores and indexes each block's history events, beside the chain's thread"
    LOCAL
    SERVICE x-index
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XIndex.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XIndex-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XEvents.psi
    NAME XEvents
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Subscribes WebSockets to live UI events"
    LOCAL
    SERVICE x-events
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XEvents.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XEvents-schema.json
        FLAGS isPrivileged
        SERVER x-events
    DEPENDS wasm
)

# The peer introducer. NOT one of XDefault's: a node offers it when its operator installs it
# (`psibase install --local XIntro`).
psibase_package(
    OUTPUT ${SERVICE_DIR}/XIntro.psi
    NAME XIntro
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Introduces two online accounts of one app to each other: passes a small sealed blob between their live connections and keeps nothing"
    LOCAL
    SERVICE x-intro
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XIntro.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XIntro-schema.json
        FLAGS isPrivileged
        SERVER x-intro
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XTimer.psi
    NAME XTimer
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Schedules asyncronous tasks"
    LOCAL
    SERVICE x-timer
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XTimer.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XTimer-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XTransact.psi
    NAME XTransact
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Wrapper around the host API to apply transactions"
    LOCAL
    SERVICE x-transact
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XTransact.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XTransact-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/DevDefault.psi
    NAME DevDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Network initializes with development-only apps, insecure authentication, and no governance."
    # AppStore: Home's welcome and its dock ask the store's client plugin, so
    # a development chain has the store from its boot. Everything the AppStore
    # package depends on (Accounts AuthDelegate AuthSig Events EventsService
    # HttpServer Ipfs Profiles Transact) is in this set already.
    # Roles, MultiAuth (shared accounts, gofractally/psibase#2536):
    # a development chain has them from its boot, as the roles demo does.
    # VerifyP384 and VerifyP384Listing: as in ProdDefault.
    # InviteService and Invite: the invite service and its app, so that a
    # development chain can sign people up by invitation (x-signup makes
    # the invites). In this set ONLY: not in ProdDefault, not in
    # PrivDefault, never in Minimal. A network names the packages in its
    # own set.
    PACKAGE_DEPENDS Accounts Aes AuthAny AuthNone AuthDyn AuthSig AuthDelegate Base64 Branding BrotliSvc ClientData CommonApi Config CpuLimit Credentials Db Merkle Relay
                    Docs Events Explorer Host HostLoginPrompt HttpServer Invite InviteService Ipfs Kdf KeyRoots Nft Packages Permissions Producers Profiles Registry ReservedNames
                    Sites SetCode StagedTx Supervisor Vault Tokens Transact VirtualServer Home AppStore Roles MultiAuth
                    VerifyP384 VerifyP384Listing
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/ProdDefault.psi
    NAME ProdDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Network initializes with production-ready apps, secure authentication, and no governance."
    # KeyRoots (each account's key roots, published on the person's press
    # in the dock's account panel) keeps its site, one client-plugin file,
    # in Files: Ipfs is here for it.
    # Roles and MultiAuth (shared accounts, gofractally/psibase#2536) are
    # here.
    # VerifyP384 (P-384 account keys, gofractally/psibase#2554) is named here
    # and in DevDefault and by no package: it shows how a chain takes one
    # more key type. A chain without it (Minimal, PrivDefault) has no
    # verify-384, and auth-sig refuses a P-384 key there.
    # VerifyP384Listing: the key type's entry in the store, with its signer
    # module. Everything it declares (VerifyP384 Ipfs AppStore) is in this
    # set already.
    # AuthAny is NOT here and must not be: an account on it is anybody's.
    PACKAGE_DEPENDS Accounts Aes AuthNone AuthDyn AuthSig AuthDelegate Base64 Branding BrotliSvc ClientData CommonApi Config CpuLimit Credentials Db
                    Docs Events Explorer Host HostLoginPrompt HttpServer Ipfs Kdf KeyRoots Nft Packages Permissions Producers Profiles Registry ReservedNames
                    Sites SetCode StagedTx Supervisor Vault Tokens Transact VirtualServer Home AppStore Roles MultiAuth
                    VerifyP384 VerifyP384Listing
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/PrivDefault.psi
    NAME PrivDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Network initializes with production-ready apps and secure authentication, for a private network."
    # KeyRoots, and Ipfs for its site, as in ProdDefault, and no AuthAny.
    # The one-time setup of a single-provider private network (the default
    # token, resource billing, a producer set capped at 3) was the package
    # SingleProd, which is not part of the base system. Without it this set
    # is ProdDefault less Roles, MultiAuth and the P-384 key type; a private
    # network adds its own setup package to it.
    PACKAGE_DEPENDS Accounts Aes AuthNone AuthDyn AuthSig AuthDelegate Base64 Branding BrotliSvc ClientData CommonApi Config CpuLimit Credentials Db
                    Docs Events Explorer Host HostLoginPrompt HttpServer Ipfs Kdf KeyRoots Nft Packages Permissions Producers Profiles Registry ReservedNames
                    Sites SetCode StagedTx Supervisor Vault Tokens Transact VirtualServer Home AppStore
)

# BaseNames: THE ACCOUNTS THAT CODE OF THE BASE ANSWERS TO BY NAME. A plugin lets a caller of
# the name through with no question to the person, or a page gives a page at the name
# standing. The name must then be the network's on every chain, the smallest too, whether or
# not the package that serves the account is installed: else whoever registers the name first
# has the standing.
# No service. As with every package, a boot makes each account on auth-delg and gives it the
# owner root; a later install makes it the installer's. Where a package of the same set makes
# the account too (packages and supervisor in Minimal; config, home, explorer, profiles and
# branding in the larger sets) the two agree: the same auth service and the same owner, and
# the second newAccount (matchExisting) changes nothing.
# No look-alike spellings here. The index step gives ReservedNames this package's file with
# the others, so the sets that have ReservedNames hold each of these names and its look-alikes
# through it, and a name here needs no line in rust/reserved-names/generic-names.txt.
# Above each name: who answers to it, as file:line.
# NOT HERE: a name beginning `x-` (the accounts service gives that prefix to nobody who asks),
# and `namemarket` (gofractally/psibase#3441; a line of generic-names.txt). Nor a name that
# nothing in the tree answers to and that a network built on this one will want for an app
# of its own (`contacts`; `www`, the name a front page of a network's own had; `cli`, the
# name a terminal in a page had: no page of the base gives a page at that name standing):
# that is a line of generic-names.txt too. This list stays exact, so that a finding of the
# rule means something.
# HELD BY tools/basesdk/check-tree.py, both ways. caller-apart: a name by which a plugin lets
# a caller through is made by a package that the plugin's own package reaches, or is on this
# list. held-unused: a name on this list is answered to, by a plugin or by a file that the
# lines above it cite and that holds the name between quotes. The rule reads Rust: for a name
# that only pages answer to (TypeScript) it checks no more than that, and the name is here by
# hand. A line `# KEPT: why` keeps a name that nothing answers to any more, by decision.
# held-unlisted: Minimal and the package index name this package.
psibase_package(
    OUTPUT ${SERVICE_DIR}/BaseNames.psi
    NAME BaseNames
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Holds the account names that the base system answers to"
    PACKAGE_DEPENDS Accounts AuthDelegate
    ACCOUNTS
        # The network's settings app. A caller of this name is let through by the plugins at
        #   packages/system/Accounts/plugin/accounts/src/interfaces/admin.rs:94
        #   packages/system/StagedTx/plugin/src/lib.rs:118
        #   packages/system/Transact/plugin/transact/src/lib.rs:276
        #   packages/system/VirtualServer/plugin/src/lib.rs:61
        #   packages/user/Branding/plugin/src/lib.rs:38
        #   packages/user/Packages/plugin/src/lib.rs:211
        config
        # The dock. Let through by the plugins at
        #   packages/system/AuthDelegate/plugin/src/logic.rs:25
        #   packages/system/AuthSig/plugin/src/lib.rs:451
        #   packages/system/MultiAuth/plugin/src/lib.rs:129
        # and the broker's name for the dock, rust/psibase_broker/src/broker.rs:245
        home
        # Let through by the plugins at
        #   packages/system/SetCode/plugin/src/lib.rs:90
        #   packages/system/VirtualServer/plugin/src/lib.rs:181
        explorer
        # Let through by packages/user/Sites/plugin/src/lib.rs:68; named by the dock's page,
        #   packages/user/Home/ui/src/asks.ts:20
        profiles
        # Let through by packages/user/Sites/plugin/src/lib.rs:68
        branding
        # Let through by the plugins at
        #   packages/system/SetCode/plugin/src/lib.rs:52
        #   packages/system/Transact/plugin/transact/src/lib.rs:256
        #   packages/user/Sites/plugin/src/lib.rs:68
        # (made by Packages, which is in this set: none of the three packages names it)
        packages
        # Let through by the plugins at
        #   packages/system/Accounts/plugin/accounts/src/interfaces/admin.rs:29
        #   packages/system/AuthSig/plugin/src/lib.rs:205
        #   packages/system/Transact/plugin/admin/src/lib.rs:56
        #   packages/system/VirtualServer/plugin/src/lib.rs:295
        #   packages/user/Host/plugin/login/src/lib.rs:36
        #   packages/user/Host/LoginPrompt/plugin/src/interfaces/admin.rs:32
        # (made by Supervisor, which this set reaches through two dependency lines only)
        supervisor
        # Pages only: the vault's page opens a channel to the page at this name,
        #   packages/user/Vault/ui/src/passkey/invite.ts:30
        invite
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Minimal.psi
    NAME Minimal
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Minimum packages for a functional chain"
    # NO BILLING SERVICE AND NO WALLET: neither this set nor any package it
    # names, itself or through what that names, installs VirtualServer,
    # Tokens or Nft. A chain of this set bills nothing: the transaction
    # service calls a billing service only where its own row says to, and
    # nothing here sets that row. A network that bills adds the packages.
    PACKAGE_DEPENDS Accounts AuthDelegate AuthAny AuthNone CpuLimit CommonApi Db Packages Producers HttpServer
                    SetCode Transact BaseNames
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/TestDefault.psi
    NAME TestDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Packages used in the tester"
    # VirtualServer, Tokens, Nft: not of the smallest set, and named here
    # one by one. Tests of what a launched network adds are still booted
    # with this set and use them (the wallet's own tests and Relay's use
    # the account `vserver`). VirtualServer was here through Minimal until
    # Minimal stopped naming it: this set installs what it did before.
    PACKAGE_DEPENDS AuthSig BrotliSvc Db Events Minimal Nft Sites StagedTx Supervisor Tokens VirtualServer
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XUsage.psi
    NAME XUsage
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Reports what each connection identity used of this node"
    LOCAL
    SERVICE x-usage
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XUsage.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XUsage-schema.json
        SERVER x-usage
        FLAGS isPrivileged
        DATA ${Plugins_OUTPUT_FILE_x_usage} /plugin.wasm
    DEPENDS wasm ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XDefault.psi
    NAME XDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Default set of local packages to install on a new server"
    LOCAL
    PACKAGE_DEPENDS XHttp XAdmin XDb XEvents XIndex XIpfs XKeys XPackages XPeers XRun XSignup XSites XTimer XTransact XUsage
)

function(write_package_index target dir reserve)
    # The index states each file's IPFS handle, which the command line
    # computes (`psibase files id`): the one rule, not a second one here.
    set(psibase-cli ${CMAKE_CURRENT_BINARY_DIR}/rust/release/psibase)
    set(deps ${CMAKE_CURRENT_SOURCE_DIR}/make_package_index.sh rust ${psibase-cli})
    set(package-files)
    foreach(service IN LISTS ARGN)
        list(APPEND deps ${service} ${dir}/${service}.psi)
        list(APPEND package-files ${dir}/${service}.psi)
    endforeach()
    set(extra-commands)
    set(extra-packages)
    if (reserve)
        set(extra-commands COMMAND ${CMAKE_CURRENT_BINARY_DIR}/rust/release/reserved-names -o ${dir}/ReservedNames.psi --name ReservedNames --version ${PSIBASE_VERSION}.0 --names ${CMAKE_CURRENT_SOURCE_DIR}/rust/reserved-names/generic-names.txt ${package-files})
        set(extra-packages ReservedNames)
        list(APPEND deps reserved-names ${CMAKE_CURRENT_BINARY_DIR}/rust/release/reserved-names ${CMAKE_CURRENT_SOURCE_DIR}/rust/reserved-names/generic-names.txt)
    endif()
    add_custom_command(
        OUTPUT ${dir}/index.json
        DEPENDS ${deps}
        ${extra-commands}
        COMMAND bash ${CMAKE_CURRENT_SOURCE_DIR}/make_package_index.sh ${CMAKE_COMMAND} ${psibase-cli} ${dir} ${ARGN} ${extra-packages} >${dir}/index.json
    )
    add_custom_target(${target} ALL DEPENDS ${dir}/index.json)
endfunction()

# XFiles and XNotify are in no set: the owner of a node installs either by
# its name (`psibase install --local`), and a name is found in this index.
write_package_index(package-index ${SERVICE_DIR} 1
    Accounts AccountsService Aes AuthAny AuthNone AuthDyn AuthDelegate AuthDelegateService AuthSig AuthSigService Base64 BaseNames Branding BrotliSvc ClientData CommonApi CpuLimit Credentials Db DevDefault ProdDefault PrivDefault
    Docs DynLd Events EventsService KeyRoots Explorer Host HostLoginPrompt Invite InviteService Ipfs Kdf Kvtests Merkle MultiAuth Nft Nop Minimal Packages Permissions Producers Profiles Hosts Relay RelayTest TestDefault HttpServer Registry Roles
    Sites SetCode StagedTx Supervisor TestUsers Tokens TestIssuers TestStorage TestDefiner AppStore Bridge Transact TransactService VerifyBls VerifyBr1 VerifyK1 VerifyP384 VerifyP384Listing VerifyR1 VirtualServer Home Vault Config
    XAdmin XCommonApi XDb XDefault XEvents XFiles XIndex XIntro XHttp XIpfs XKeys XNotify XPackages XPeers XProxy XRun XSignup XSites XTimer XTransact XUsage)

install(
    FILES ${SERVICE_DIR}/index.json
          ${SERVICE_DIR}/Accounts.psi
          ${SERVICE_DIR}/AccountsService.psi
          ${SERVICE_DIR}/Aes.psi
          ${SERVICE_DIR}/AuthAny.psi
          ${SERVICE_DIR}/AuthNone.psi
          ${SERVICE_DIR}/AuthDyn.psi
          ${SERVICE_DIR}/AuthDelegate.psi
          ${SERVICE_DIR}/AuthDelegateService.psi
          ${SERVICE_DIR}/MultiAuth.psi
          ${SERVICE_DIR}/Roles.psi
          ${SERVICE_DIR}/AuthSig.psi
          ${SERVICE_DIR}/AuthSigService.psi
          ${SERVICE_DIR}/Base64.psi
          ${SERVICE_DIR}/BaseNames.psi
          ${SERVICE_DIR}/Branding.psi
          ${SERVICE_DIR}/BrotliSvc.psi
          ${SERVICE_DIR}/ClientData.psi
          ${SERVICE_DIR}/CommonApi.psi
          ${SERVICE_DIR}/Credentials.psi
          ${SERVICE_DIR}/DevDefault.psi
          ${SERVICE_DIR}/ProdDefault.psi
          ${SERVICE_DIR}/PrivDefault.psi
          ${SERVICE_DIR}/CpuLimit.psi
          ${SERVICE_DIR}/Db.psi
          ${SERVICE_DIR}/Docs.psi
          ${SERVICE_DIR}/DynLd.psi
          ${SERVICE_DIR}/Events.psi
          ${SERVICE_DIR}/EventsService.psi
          ${SERVICE_DIR}/Explorer.psi
          ${SERVICE_DIR}/Tokens.psi
          ${SERVICE_DIR}/Ipfs.psi
          ${SERVICE_DIR}/AppStore.psi
          ${SERVICE_DIR}/Bridge.psi
          ${SERVICE_DIR}/Host.psi
          ${SERVICE_DIR}/HostLoginPrompt.psi
          ${SERVICE_DIR}/HttpServer.psi
          ${SERVICE_DIR}/Home.psi
          ${SERVICE_DIR}/Vault.psi
          ${SERVICE_DIR}/Invite.psi
          ${SERVICE_DIR}/InviteService.psi
          ${SERVICE_DIR}/Kdf.psi
          ${SERVICE_DIR}/Kvtests.psi
          ${SERVICE_DIR}/Merkle.psi
          ${SERVICE_DIR}/Relay.psi
          ${SERVICE_DIR}/RelayTest.psi
          ${SERVICE_DIR}/Minimal.psi
          ${SERVICE_DIR}/Nft.psi
          ${SERVICE_DIR}/Nop.psi
          ${SERVICE_DIR}/Packages.psi
          ${SERVICE_DIR}/Permissions.psi
          ${SERVICE_DIR}/Producers.psi
          ${SERVICE_DIR}/Profiles.psi
          ${SERVICE_DIR}/KeyRoots.psi
          ${SERVICE_DIR}/Hosts.psi
          ${SERVICE_DIR}/Registry.psi
          ${SERVICE_DIR}/ReservedNames.psi
          ${SERVICE_DIR}/SetCode.psi
          ${SERVICE_DIR}/Sites.psi
          ${SERVICE_DIR}/StagedTx.psi
          ${SERVICE_DIR}/Supervisor.psi
          ${SERVICE_DIR}/TestDefault.psi
          ${SERVICE_DIR}/TestUsers.psi
          ${SERVICE_DIR}/Transact.psi
          ${SERVICE_DIR}/TransactService.psi
          ${SERVICE_DIR}/VerifyBls.psi
          ${SERVICE_DIR}/VerifyBr1.psi
          ${SERVICE_DIR}/VerifyK1.psi
          ${SERVICE_DIR}/VerifyP384.psi
          ${SERVICE_DIR}/VerifyP384Listing.psi
          ${SERVICE_DIR}/VerifyR1.psi
          ${SERVICE_DIR}/VirtualServer.psi
          ${SERVICE_DIR}/Config.psi
          ${SERVICE_DIR}/XAdmin.psi
          ${SERVICE_DIR}/XCommonApi.psi
          ${SERVICE_DIR}/XDb.psi
          ${SERVICE_DIR}/XDefault.psi
          ${SERVICE_DIR}/XEvents.psi
          ${SERVICE_DIR}/XFiles.psi
          ${SERVICE_DIR}/XIntro.psi
          ${SERVICE_DIR}/XIndex.psi
          ${SERVICE_DIR}/XHttp.psi
          ${SERVICE_DIR}/XIpfs.psi
          ${SERVICE_DIR}/XKeys.psi
          ${SERVICE_DIR}/XNotify.psi
          ${SERVICE_DIR}/XPackages.psi
          ${SERVICE_DIR}/XPeers.psi
          ${SERVICE_DIR}/XProxy.psi
          ${SERVICE_DIR}/XRun.psi
          ${SERVICE_DIR}/XSignup.psi
          ${SERVICE_DIR}/XSites.psi
          ${SERVICE_DIR}/XTimer.psi
          ${SERVICE_DIR}/XTransact.psi
          ${SERVICE_DIR}/XUsage.psi
    DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/packages/
    COMPONENT ServerData)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/PSubjective.psi
    NAME PSubjective
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test service for parallel access to the subjective database"
    SERVICE psubj
        WASM ${CMAKE_CURRENT_BINARY_DIR}/PSubjectiveService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/PSubjectiveService-schema.json
        FLAGS isPrivileged
        SERVER psubj
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm-tests-step
)

# With LLVM a service takes seconds to compile, the largest tens of seconds,
# and a node compiles it when it is first installed. Compile every packaged
# service into the native artifact cache here instead, so that the nodes and
# tests this build runs load artifacts rather than compile during a boot.
# (psibase-precompile is a program of the node written in C++, and the
# backend is chosen where that node is configured.)
if(PSIBASE_BUILD_CPP_NODE AND PSIBASE_VM_BACKEND STREQUAL "LLVM_AOT")
    add_custom_command(
        OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/native-aot-cache.stamp
        DEPENDS ${SERVICE_DIR}/index.json psibase-precompile
        COMMAND psibase-precompile ${SERVICE_DIR}
        COMMAND ${CMAKE_COMMAND} -E touch ${CMAKE_CURRENT_BINARY_DIR}/native-aot-cache.stamp
        COMMENT "Compiling packaged services into the native artifact cache"
    )
    add_custom_target(native-aot-cache ALL DEPENDS ${CMAKE_CURRENT_BINARY_DIR}/native-aot-cache.stamp)
endif()

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/Counter.psi
    NAME Counter
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test service than increments a counter"
    SERVICE counter
        WASM ${CMAKE_CURRENT_BINARY_DIR}/CounterService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/CounterService-schema.json
        SERVER counter
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/AsyncQuery.psi
    NAME AsyncQuery
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test service for the various ways to respond to http requests"
    SERVICE as-query
        WASM ${CMAKE_CURRENT_BINARY_DIR}/AsyncQueryService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/AsyncQueryService-schema.json
        SERVER as-query
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/psibase_tests/src/AsyncQueryService.json
        FLAGS isPrivileged
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/SubjectiveCounter.psi
    NAME SubjectiveCounter
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test service that increments a counter in the subjective db"
    SERVICE s-counter
        WASM ${CMAKE_CURRENT_BINARY_DIR}/SubjectiveCounterService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/SubjectiveCounterService-schema.json
        SERVER s-counter
        FLAGS isPrivileged allowSubjectiveMode allowCallbackMode
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/KeepSocket.psi
    NAME KeepSocket
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Accepts HTTP requests, but never returns a response"
    SERVICE s-keepsock
        WASM ${CMAKE_CURRENT_BINARY_DIR}/KeepSocketService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/KeepSocketService-schema.json
        SERVER s-keepsock
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/Loop.psi
    NAME Loop
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "This is the song that never ends"
    SERVICE loop
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Loop.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Loop-schema.json
    DEPENDS wasm-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/XSocketList.psi
    NAME XSocketList
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Lists active sockets"
    LOCAL
    SERVICE x-socklist
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XSocketListService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XSocketListService-schema.json
        SERVER x-socklist
        FLAGS isPrivileged
    DEPENDS wasm-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/UiEmitter.psi
    NAME UiEmitter
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Emits UI events, for tests"
    SERVICE ui-emitter
        WASM ${CMAKE_CURRENT_BINARY_DIR}/UiEmitter.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/UiEmitter-schema.json
    DEPENDS wasm-tests-step
)

# One service under thirteen names: calls nested within one service and
# spread over several (gofractally/psibase#2409, test_call_limits.py, which
# says why twelve copies and no more).
set(NEST_SERVICES)
foreach(name nest nesta nestb nestc nestd neste nestf nestg nesth nesti nestj nestk nestl)
    list(APPEND NEST_SERVICES
        SERVICE ${name}
            WASM ${CMAKE_CURRENT_BINARY_DIR}/Nest.wasm
            SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Nest-schema.json)
endforeach()
psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/Nest.psi
    NAME Nest
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Calls itself and its copies, as deep and as wide as asked, for tests"
    ${NEST_SERVICES}
    DEPENDS wasm-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/WSEcho.psi
    NAME WSEcho
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Accepts websocket connections and echos all messages"
    LOCAL
    SERVICE x-echo
        WASM ${CMAKE_CURRENT_BINARY_DIR}/WSEcho.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/WSEcho-schema.json
        SERVER x-echo
    DEPENDS wasm-node-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/XDelay.psi
    NAME XDelay
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test for XTimer"
    LOCAL
    SERVICE x-delay
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XDelay.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XDelay-schema.json
        SERVER x-delay
    DEPENDS wasm-tests-step
)

# Asks the node's vault what a test hands it (the host function `vault`)
psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/XVaultAsk.psi
    NAME XVaultAsk
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Asks the node's vault, for tests"
    LOCAL
    SERVICE x-vaultask
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XVaultAsk.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XVaultAsk-schema.json
        SERVER x-vaultask
    DEPENDS wasm-tests-step
)

# Keeps files and answers with the send-file header a test asks for
psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/XSendFiles.psi
    NAME XSendFiles
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Sends stretches of its files, for tests"
    LOCAL
    SERVICE x-sendfile
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XSendFiles.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XSendFiles-schema.json
        SERVER x-sendfile
    DEPENDS wasm-tests-step
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/XWithServer.psi
    NAME XWithServer
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Local package with a separate query service"
    LOCAL
    SERVICE x-server
        WASM ${CMAKE_CURRENT_BINARY_DIR}/ServerId.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/ServerId-schema.json
        SERVER x-r-server
    SERVICE x-r-server
        WASM ${CMAKE_CURRENT_BINARY_DIR}/ServerId.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/ServerId-schema.json
        DEPENDS wasm-tests-step
    PACKAGE_DEPENDS "XHttp(^${PSIBASE_VERSION}.0)"
)

# A verify service for tests of evidence in a transaction: it accepts a proof
# that is the claim's bytes in reverse order (packages/psibase_tests,
# VerifyMirror.hpp). The browser host's e2e/client-host.mjs deploys its wasm
# on its test app's account (VERIFY_WASM / VERIFY_SCHEMA).
psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/VerifyMirror.psi
    NAME VerifyMirror
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test verify service: a proof is the claim's bytes in reverse order"
    SERVICE v-mirror
        WASM ${CMAKE_CURRENT_BINARY_DIR}/VerifyMirror.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/VerifyMirror-schema.json
        FLAGS isVerify
    DEPENDS wasm-tests-step
)

# One service under 37 names, which makes the calls a tree describes: the
# service count of a transaction on live nodes (doc/consensus/service-count.md,
# the phase service-count of rust/node/psinode/live/sync_live.py).
set(CALLS_SERVICES)
foreach(name calls callsa callsb callsc callsd callse callsf callsg callsh callsi callsj callsk
             callsl callsm callsn callso callsp callsq callsr callss callst callsu callsv callsw
             callsx callsy callsz callsaa callsab callsac callsad callsae callsaf callsag callsah
             callsai callsaj)
    list(APPEND CALLS_SERVICES
        SERVICE ${name}
            WASM ${CMAKE_CURRENT_BINARY_DIR}/Calls.wasm
            SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Calls-schema.json
            FLAGS allowSubjectiveMode allowCallbackMode)
endforeach()
psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/Calls.psi
    NAME Calls
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Makes the calls a tree describes, in any run mode, for tests"
    ${CALLS_SERVICES}
    DEPENDS wasm-tests-step
)

# The test packages and their index are not part of the default build
# either (gofractally/psibase#3523). The target wasm-tests builds them, and
# with them every test program and test service of the wasm project
# (wasm-tests-step, above). ctest builds it before an entry that reads any
# of these: the entry build-wasm-tests of rust/CMakeLists.txt, the setup of
# the fixture wasm-tests.
set(TEST_PACKAGES PSubjective Counter AsyncQuery SubjectiveCounter KeepSocket Loop XSocketList
    WSEcho XDelay XVaultAsk XSendFiles XWithServer UiEmitter VerifyMirror Nest Calls)
write_package_index(test-index ${CMAKE_CURRENT_BINARY_DIR}/test-packages 0 ${TEST_PACKAGES})
set_target_properties(${TEST_PACKAGES} test-index PROPERTIES EXCLUDE_FROM_ALL ON)
add_custom_target(wasm-tests)
add_dependencies(wasm-tests wasm-tests-step ${TEST_PACKAGES} test-index)
# The target wasm-node-tests builds the few of these that the Rust node's own
# crate tests read (rust/CMakeLists.txt, rust-node-crates), and no test
# program: the test package WSEcho, and MarkedOutletWriter.wasm by the step.
# It is the setup of the fixture of the same name (build-wasm-node-tests).
# wasm-tests builds them too.
add_custom_target(wasm-node-tests)
add_dependencies(wasm-node-tests wasm-node-tests-step WSEcho)
add_dependencies(wasm-tests wasm-node-tests)

ExternalProject_Add(
    reserved-names
    SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/rust
    BUILD_BYPRODUCTS ${CMAKE_CURRENT_BINARY_DIR}/rust/release/reserved-names
    CONFIGURE_COMMAND ""
    BUILD_COMMAND   cargo build -r --bin reserved-names --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/rust
    BUILD_ALWAYS 1
    INSTALL_COMMAND ""
)
# (cargo-psibase is the first built into <build>/rust: see where it is added.)
add_dependencies(reserved-names cargo-psibase)

# `psibase`, and the terminal client `psicl` beside it: one cargo command, so
# what the two share is built once. psicl runs its vault in a process of its
# own from `vault.wasm` BESIDE ITS BINARY (rust/psicl/src/vaultd.rs): the
# vault's module, built for wasm32-unknown-unknown by the second command (as
# rust/psicl/dev-build.sh builds it: cargo's release profile) and copied
# there. The walks that drive a terminal take both from <build>/rust/release
# (packages/local/XAdmin/ui/e2e/production-walk.mjs, `tools.psicl`).
ExternalProject_Add(
    rust
    SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/rust
    BUILD_BYPRODUCTS ${CMAKE_CURRENT_BINARY_DIR}/rust/release/psibase
                     ${CMAKE_CURRENT_BINARY_DIR}/rust/release/psicl
                     ${CMAKE_CURRENT_BINARY_DIR}/rust/release/vault.wasm
    CONFIGURE_COMMAND ""
    BUILD_COMMAND   cargo build -r --bin psibase --bin psicl --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/rust
    COMMAND         cargo build -r -p psibase_vault --target wasm32-unknown-unknown --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/rust/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/rust
    COMMAND         ${CMAKE_COMMAND} -E copy_if_different ${CMAKE_CURRENT_BINARY_DIR}/rust/wasm32-unknown-unknown/release/psibase_vault.wasm ${CMAKE_CURRENT_BINARY_DIR}/rust/release/vault.wasm
    BUILD_ALWAYS 1
    INSTALL_COMMAND ""
)
# (cargo-psibase is the first built into <build>/rust: see where it is added.)
add_dependencies(rust cargo-psibase)
install(PROGRAMS ${CMAKE_CURRENT_BINARY_DIR}/rust/release/psibase TYPE BIN COMPONENT Client)
install(FILES ${VERIFY_P384_SIGNER_SHARE}/signer.wasm ${VERIFY_P384_SIGNER_SHARE}/signer-vectors.json
        DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/signers/verify-384 COMPONENT Client)

option(BUILD_EXAMPLES "Build examples" ON)
if(BUILD_EXAMPLES)
    add_subdirectory(doc/src/development/services/cpp-service doc-examples)
endif()

include(CPackComponent)
cpack_add_component_group(Server DESCRIPTION "The psinode server")
# (ServerBin: the Rust node program and its tools, built for the install by
# the target rust-node-for-install above; with PSIBASE_BUILD_CPP_NODE the
# node program written in C++ beside them.)
cpack_add_component(ServerBin GROUP Server HIDDEN)
cpack_add_component(ServerData GROUP Server HIDDEN)
cpack_add_component(Client DESCRIPTION "The psibase client")
cpack_add_component_group(SDK DESCRIPTION "SDK for developing psibase services")
cpack_add_component(Tester GROUP SDK)
cpack_add_component(WASI GROUP SDK)
cpack_add_component(libpsibase GROUP SDK)

set(CPACK_PACKAGE_NAME psidk)
set(CPACK_PACKAGE_VENDOR "Fractally, LLC")
set(CPACK_PACKAGE_DESCRIPTION)
set(CPACK_PACKAGE_HOMEPAGE_URL https://about.psibase.io)
set(CPACK_GENERATOR TGZ)
include(CPack)

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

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

function(native_test N)
endfunction()

function(add_wasm_test N)
    add_test(
        NAME t-${N}
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND ./psitest -v ${N}.wasm -s
    )
    set_tests_properties(t-${N} PROPERTIES ENVIRONMENT NODE_PATH=dist)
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
        COMMAND ./psitest  ${N}.wasm -s
    )
    set_tests_properties(t-${N} PROPERTIES ENVIRONMENT NODE_PATH=dist)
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
set(WASM_FEATURES -msign-ext -mnontrapping-fptoint -msimd128 -mbulk-memory -mwide-arithmetic)

add_library(wasm-base INTERFACE)
target_compile_options(wasm-base INTERFACE ${WASM_FEATURES} -fno-exceptions -DCOMPILING_WASM -mthread-model single -O3)
target_link_options(wasm-base INTERFACE ${WASM_FEATURES} -B${ROOT_SOURCE_DIR}/libraries/psibase/sdk/psibase- -Wl,--strip-all -O3 -L${ROOT_BINARY_DIR}/wasm/deps/lib)

add_library(wasm-base-debug INTERFACE)
target_compile_options(wasm-base-debug INTERFACE ${WASM_FEATURES} -fno-exceptions -DCOMPILING_WASM -mthread-model single -ggdb)
target_link_options(wasm-base-debug INTERFACE ${WASM_FEATURES} -ggdb -L${ROOT_BINARY_DIR}/wasm/deps/lib)

function(target_mapped_include_directories target type)
    target_include_directories(${target} ${type} ${ARGN})
    foreach(dir IN LISTS ARGN)
        get_filename_component(full_path ${dir} ABSOLUTE)
        target_compile_options(${target} ${type} -ffile-prefix-map=${full_path}=${CMAKE_INSTALL_FULL_INCLUDEDIR})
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

function(download url archive hash)
    if(NOT EXISTS ${archive})
        message("Downloading ${url}")
        file(DOWNLOAD ${url} ${archive}
            STATUS download_status
            EXPECTED_HASH SHA256=${hash}
            TIMEOUT 600
            SHOW_PROGRESS
            TLS_VERIFY ON)
        list(POP_BACK download_status BOOST_DOWNLOAD_STATUS_MSG)
        if(NOT download_status EQUAL 0)
            file(REMOVE ${archive})
            message(FATAL_ERROR "Download ${url} failed. ${BOOST_DOWNLOAD_STATUS_MSG}")
        endif()
    endif()
endfunction()

# The number of jobs of the builds below. "make -j" without a number starts
# every job that is ready at once, which for OpenSSL is some hundreds of
# compilers. It is the number a build was asked to keep to
# (CMAKE_BUILD_PARALLEL_LEVEL), else the number of processors.
include(ProcessorCount)
ProcessorCount(DEP_BUILD_JOBS)
if("$ENV{CMAKE_BUILD_PARALLEL_LEVEL}" MATCHES "^[1-9][0-9]*$")
    set(DEP_BUILD_JOBS $ENV{CMAKE_BUILD_PARALLEL_LEVEL})
elseif(DEP_BUILD_JOBS LESS 1)
    set(DEP_BUILD_JOBS 1)
endif()

# These builds are done at generation time so cmake's find_* commands can find them
if(NOT EXISTS ${DEP_PREFIX}/lib/libz.a)
    download(${DEP_URL}/${ZLIB_ARCHIVE} ${DEP_PREFIX}/${ZLIB_ARCHIVE} ${ZLIB_SHA256})
    message("building zlib")
    execute_process(
        WORKING_DIRECTORY ${DEP_PREFIX}
        COMMAND bash -c "\
               rm -rf ${ZLIB_EXTRACTED}                                             \
            && tar xf ${ZLIB_ARCHIVE}                                               \
            && cd ${ZLIB_EXTRACTED}                                                 \
            && export CC=\"${CMAKE_C_COMPILER_LAUNCHER} ${CMAKE_C_COMPILER}\"       \
            && export CXX=\"${CMAKE_CXX_COMPILER_LAUNCHER} ${CMAKE_CXX_COMPILER}\"  \
            && export AR=${CMAKE_AR}                                                \
            && export RANLIB=${CMAKE_RANLIB}                                        \
            && export CFLAGS=\"--sysroot=${CMAKE_SYSROOT} --target=wasm32-wasip1\"  \
            && export uname=wasi                                                    \
            && ./configure --prefix=${DEP_PREFIX} --static                          \
            && make -j${DEP_BUILD_JOBS}                                             \
            && make -j${DEP_BUILD_JOBS} install                                     \
        "
    )
endif()

if(NOT EXISTS ${DEP_PREFIX}/lib/libgmp.a)
    download(${DEP_URL}/${GMP_ARCHIVE} ${DEP_PREFIX}/${GMP_ARCHIVE} ${GMP_SHA256})
    message("building gmp")
    execute_process(
        WORKING_DIRECTORY ${DEP_PREFIX}
        COMMAND bash -c "\
               rm -rf ${GMP_EXTRACTED}                                                      \
            && tar --zstd -xf ${GMP_ARCHIVE}                                                \
            && cd ${GMP_EXTRACTED}                                                          \
            && ./configure                                                                  \
                CC=\"${CMAKE_C_COMPILER_LAUNCHER} ${CMAKE_C_COMPILER}\"                     \
                AR=${CMAKE_AR}                                                              \
                RANLIB=${CMAKE_RANLIB}                                                      \
                CFLAGS=\"--sysroot=${CMAKE_SYSROOT} -D_WASI_EMULATED_SIGNAL --target=wasm32-wasip1\"               \
                LDFLAGS=-lwasi-emulated-signal                                              \
                --prefix=${DEP_PREFIX}                                                      \
                --host none                                                                 \
                --disable-assembly   \                                                      \
            && make -j${DEP_BUILD_JOBS}                                                     \
            && make -j${DEP_BUILD_JOBS} install                                             \
        "
    )
endif()

if(NOT EXISTS ${DEP_PREFIX}/lib/libssl.a)
    download(${DEP_URL}/${OPENSSL_ARCHIVE} ${DEP_PREFIX}/${OPENSSL_ARCHIVE} ${OPENSSL_SHA256})
    message("building openssl")
    set(OPENSSL_BUILD_FLAGS "--sysroot=${CMAKE_SYSROOT} --target=wasm32-wasip1 -D_WASI_EMULATED_SIGNAL -D_WASI_EMULATED_PROCESS_CLOCKS -DNO_SYSLOG -DOPENSSL_NO_SECURE_MEMORY -Wno-error=implicit-function-declaration")
    execute_process(
        WORKING_DIRECTORY ${DEP_PREFIX}
        COMMAND bash -c "\
               rm -rf ${OPENSSL_EXTRACTED}                                                  \
            && tar xf ${OPENSSL_ARCHIVE}                                                    \
            && cd ${OPENSSL_EXTRACTED}                                                      \
            && ./Configure linux-generic32                                                  \
                --prefix=${DEP_PREFIX}                                                      \
                no-afalgeng no-asm no-autoalginit no-autoerrinit no-autoload-config no-dso no-async no-shared no-sock no-tests no-threads no-ui       \
                CC=\"${CMAKE_C_COMPILER_LAUNCHER} ${CMAKE_C_COMPILER}\"                     \
                CXX=\"${CMAKE_CXX_COMPILER_LAUNCHER} ${CMAKE_CXX_COMPILER}\"                \
                AR=${CMAKE_AR}                                                              \
                RANLIB=${CMAKE_RANLIB}                                                      \
                CFLAGS=\"${OPENSSL_BUILD_FLAGS}\"                                           \
                CXXFLAGS=\"${OPENSSL_BUILD_FLAGS}\"                                         \
            && make -j${DEP_BUILD_JOBS} install_dev install_engines                         \
        "
    )
endif()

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
        COMMAND ./psitest TransferBench-test.wasm -s
    )
    set_tests_properties(t-TransferBench-test-one-pool-slot PROPERTIES
        ENVIRONMENT "NODE_PATH=dist;PSIBASE_WASMTIME_POOL=1")
endif()

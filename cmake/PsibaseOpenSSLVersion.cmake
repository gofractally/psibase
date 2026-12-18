# The OpenSSL headers and the OpenSSL library must be one release.
#
# find_package(OpenSSL) looks for the headers and for the libraries in two
# separate searches and takes OPENSSL_VERSION from the headers alone. On a
# machine with two installations (a package manager's, the system's, one
# under OPENSSL_ROOT_DIR) it can pair the headers of one with the library of
# the other and say nothing. The build then compiles against one release's
# declarations and runs the other's code.
#
# psibase_check_openssl_version() builds and runs one small program against
# OpenSSL::Crypto. The program compares OPENSSL_VERSION_NUMBER of the headers
# it was compiled with to OpenSSL_version_num() of the library it runs with.
# When they differ the configure stops and names both.
#
# Not checked: a build for another machine (the program cannot be run; the
# wasm build makes its own OpenSSL from one archive), and libssl on its own
# (it has no version call of its own; it is looked up beside libcrypto).
function(psibase_check_openssl_version)
    if(CMAKE_CROSSCOMPILING)
        return()
    endif()
    if(NOT TARGET OpenSSL::Crypto)
        message(FATAL_ERROR "psibase_check_openssl_version() must come after find_package(OpenSSL)")
    endif()
    if(CMAKE_C_COMPILER_LOADED)
        set(source "${CMAKE_BINARY_DIR}/CMakeFiles/psibase-openssl-version/check.c")
    else()
        set(source "${CMAKE_BINARY_DIR}/CMakeFiles/psibase-openssl-version/check.cpp")
    endif()
    file(WRITE "${source}" [=[
#include <openssl/crypto.h>
#include <openssl/opensslv.h>
#include <stdio.h>
int main(void)
{
   printf("%s\n%s\n", OPENSSL_VERSION_TEXT, OpenSSL_version(OPENSSL_VERSION));
   return OpenSSL_version_num() == OPENSSL_VERSION_NUMBER ? 0 : 1;
}
]=])
    try_run(PSIBASE_OPENSSL_VERSION_RAN PSIBASE_OPENSSL_VERSION_BUILT
        "${CMAKE_BINARY_DIR}/CMakeFiles/psibase-openssl-version"
        "${source}"
        LINK_LIBRARIES OpenSSL::Crypto
        COMPILE_OUTPUT_VARIABLE build_output
        RUN_OUTPUT_VARIABLE run_output)
    set(where
        "  headers: ${OPENSSL_INCLUDE_DIR}\n"
        "  library: ${OPENSSL_CRYPTO_LIBRARY}\n"
        "Both must come from one installation. Set OPENSSL_ROOT_DIR to it and "
        "configure again in a new build directory (the cache keeps the old pair).")
    if(NOT PSIBASE_OPENSSL_VERSION_BUILT)
        message(FATAL_ERROR
            "OpenSSL: a program that only asks the library for its version does not build "
            "against the headers of OpenSSL ${OPENSSL_VERSION}.\n" ${where} "\n${build_output}")
    endif()
    string(REGEX MATCH "^[^\n]*" from_headers "${run_output}")
    string(REGEX REPLACE "^[^\n]*\n([^\n]*).*$" "\\1" from_library "${run_output}")
    if(NOT PSIBASE_OPENSSL_VERSION_RAN MATCHES "^[0-9]+$")
        message(FATAL_ERROR
            "OpenSSL: the program that asks the library for its version did not run (${PSIBASE_OPENSSL_VERSION_RAN}); "
            "the headers are of OpenSSL ${OPENSSL_VERSION}.\n" ${where} "\n${run_output}")
    endif()
    if(NOT PSIBASE_OPENSSL_VERSION_RAN EQUAL 0)
        message(FATAL_ERROR
            "OpenSSL: the headers and the library are two different releases.\n"
            "  the headers say: ${from_headers}\n"
            "  the library says: ${from_library}\n" ${where})
    endif()
    message(STATUS "OpenSSL headers and library are one release: ${from_library}")
endfunction()

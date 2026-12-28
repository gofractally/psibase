# The libraries of the wasm project that are made when CMake runs: where
# they are kept, and the functions that fetch and build them. The top
# CMakeLists.txt and wasm/CMakeLists.txt include this file, and
# tests/cmake/wasm-deps runs its functions as a script, on a made-up library.

# zlib, gmp and OpenSSL as they are built for wasm, and the sources of Boost,
# are the same in every build directory of a machine, and making them is most
# of the time it takes to configure a new one. They are made once, in a
# directory outside the build directories, and each build directory takes its
# copy from there. The archives of the other wasm libraries are kept in it
# too (wasm_archive in the top CMakeLists.txt).
#
# What is in the directory is never changed once it is whole: a library is
# filed under a hash of what decides its bytes (build_dep below), so another
# version, flag or compiler is another entry beside it, and the directory can
# be removed at any time that no cmake is running. Two build directories
# that are configured at once are safe: whoever makes an entry holds the lock
# of the directory, and an entry without its mark (a run that was cut short)
# is made again.
#
# PSIBASE_WASM_DEPS_DIR says which directory, and this is the one place
# that says what a value means:
#   not set       psibase/wasm-deps under XDG_CACHE_HOME when that is a full
#                 path, else under HOME/.cache
#   OFF           none: each build directory makes its own, in itself
#   a full path   that directory
# After this file the variable is OFF or the directory, for whoever included
# it: the top CMakeLists.txt hands the wasm project what it has then.
set(PSIBASE_WASM_DEPS_DIR "" CACHE PATH
    "The directory where zlib, gmp and OpenSSL for wasm are built and Boost is unpacked once, \
and the archives of the other wasm libraries are kept, for every build directory of the \
machine. Not set: psibase/wasm-deps in the cache directory of the user. OFF: none")
if("${PSIBASE_WASM_DEPS_DIR}" STREQUAL "")
    if(IS_ABSOLUTE "$ENV{XDG_CACHE_HOME}")
        set(PSIBASE_WASM_DEPS_DIR "$ENV{XDG_CACHE_HOME}/psibase/wasm-deps")
    elseif(IS_ABSOLUTE "$ENV{HOME}")
        set(PSIBASE_WASM_DEPS_DIR "$ENV{HOME}/.cache/psibase/wasm-deps")
    else()
        message(FATAL_ERROR
            "There is no directory to keep the wasm libraries in: PSIBASE_WASM_DEPS_DIR is "
            "not set, and neither XDG_CACHE_HOME nor HOME is a full path. Set HOME, or pass "
            "-DPSIBASE_WASM_DEPS_DIR=<a directory, by its full path>, or pass "
            "-DPSIBASE_WASM_DEPS_DIR=OFF to make them in each build directory.")
    endif()
endif()
if(NOT "${PSIBASE_WASM_DEPS_DIR}" STREQUAL "OFF")
    if(NOT IS_ABSOLUTE "${PSIBASE_WASM_DEPS_DIR}")
        message(FATAL_ERROR
            "PSIBASE_WASM_DEPS_DIR=${PSIBASE_WASM_DEPS_DIR} is not a full path. Pass a "
            "directory by its full path, or OFF to make the wasm libraries in each build "
            "directory.")
    endif()
    get_filename_component(PSIBASE_WASM_DEPS_DIR "${PSIBASE_WASM_DEPS_DIR}" ABSOLUTE)
    # The directory is locked and written to, and an entry of it that was cut
    # short is removed: it is a directory for this alone, never the top of
    # the file system and never the home directory itself.
    get_filename_component(wasm_deps_real "${PSIBASE_WASM_DEPS_DIR}" REALPATH)
    set(wasm_deps_home)
    if(IS_ABSOLUTE "$ENV{HOME}")
        get_filename_component(wasm_deps_home "$ENV{HOME}" REALPATH)
    endif()
    if("${wasm_deps_real}" STREQUAL "/" OR "${wasm_deps_real}" STREQUAL "${wasm_deps_home}")
        message(FATAL_ERROR
            "PSIBASE_WASM_DEPS_DIR=${PSIBASE_WASM_DEPS_DIR} is the top of the file system "
            "or the home directory. Pass a directory that is for the wasm libraries alone.")
    endif()
    message(STATUS "The wasm libraries are kept in ${PSIBASE_WASM_DEPS_DIR}")
endif()

function(download url archive hash)
    # An archive that is there and has the hash is not fetched again; one that
    # a download cut short left behind is. (file(DOWNLOAD) looks at the hash.)
    if(NOT EXISTS ${archive})
        message("Downloading ${url}")
    endif()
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
endfunction()

# dep_archive(<variable> <archive> <sha256>)
#
# Fetches an archive of DEP_URL unless it is there, and sets <variable> to
# where it is: in the shared directory if there is one (under its lock), else
# in DEP_PREFIX.
function(dep_archive variable archive sha256)
    if(PSIBASE_WASM_DEPS_DIR)
        set(path ${PSIBASE_WASM_DEPS_DIR}/${archive})
        file(MAKE_DIRECTORY ${PSIBASE_WASM_DEPS_DIR})
        file(LOCK ${PSIBASE_WASM_DEPS_DIR} DIRECTORY GUARD FUNCTION)
    else()
        set(path ${DEP_PREFIX}/${archive})
    endif()
    download(${DEP_URL}/${archive} ${path} ${sha256})
    set(${variable} ${path} PARENT_SCOPE)
endfunction()

# build_dep(<name> <archive> <sha256> <installed file> <script>)
#
# Builds a library from an archive of DEP_URL so that <installed file> is in
# DEP_PREFIX, unless it is there. This is done at generation time so cmake's
# find_* commands can find the library.
#
# <script> is run by bash. In it <ARCHIVE> stands for the archive, <PREFIX>
# for where the library is installed, <CC> and <CXX> for the compilers with
# the launcher of the build, and <JOBS> for the number of jobs.
#
# Without a shared directory the library is built in DEP_PREFIX and installed
# there. With one it is built and installed in a directory of its own there,
# <name>-<hash>, and its lib and include are copied to DEP_PREFIX. The hash
# is over what decides the result: the hash of the archive, the script as it
# is run (so the version, every flag, the compilers' paths and the sysroot)
# apart from the launcher, the number of jobs and the prefix, which is that
# directory; and the compiler's version. A build directory remembers which
# entry it has its copy from, and takes the other one when that changes.
#
# What the caller sets: DEP_URL, DEP_PREFIX, DEP_BUILD_JOBS and
# DEP_COMPILER_VERSION, and the compilers.
function(build_dep name archive sha256 installed script)
    string(REPLACE "<CC>" "${CMAKE_C_COMPILER}" decides "${script}")
    string(REPLACE "<CXX>" "${CMAKE_CXX_COMPILER}" decides "${decides}")
    string(REPLACE "<CC>" "${CMAKE_C_COMPILER_LAUNCHER} ${CMAKE_C_COMPILER}" script "${script}")
    string(REPLACE "<CXX>" "${CMAKE_CXX_COMPILER_LAUNCHER} ${CMAKE_CXX_COMPILER}"
        script "${script}")
    string(REPLACE "<JOBS>" "${DEP_BUILD_JOBS}" script "${script}")

    if(NOT PSIBASE_WASM_DEPS_DIR)
        if(NOT EXISTS ${DEP_PREFIX}/${installed})
            download(${DEP_URL}/${archive} ${DEP_PREFIX}/${archive} ${sha256})
            message("building ${name}")
            string(REPLACE "<ARCHIVE>" "${DEP_PREFIX}/${archive}" script "${script}")
            string(REPLACE "<PREFIX>" "${DEP_PREFIX}" script "${script}")
            execute_process(WORKING_DIRECTORY ${DEP_PREFIX} COMMAND bash -c "${script}")
        endif()
        return()
    endif()

    string(SHA256 key "${sha256}\n${decides}\n${DEP_COMPILER_VERSION}")
    string(SUBSTRING ${key} 0 16 key)
    set(shared ${PSIBASE_WASM_DEPS_DIR}/${name}-${key})
    set(taken_from)
    if(EXISTS ${DEP_PREFIX}/${name}.shared)
        file(READ ${DEP_PREFIX}/${name}.shared taken_from)
    endif()
    if(taken_from STREQUAL shared AND EXISTS ${DEP_PREFIX}/${installed})
        return()
    endif()

    file(MAKE_DIRECTORY ${PSIBASE_WASM_DEPS_DIR})
    file(LOCK ${PSIBASE_WASM_DEPS_DIR} DIRECTORY GUARD FUNCTION)
    if(NOT EXISTS ${shared}/complete)
        file(REMOVE_RECURSE ${shared})
        file(MAKE_DIRECTORY ${shared})
        download(${DEP_URL}/${archive} ${PSIBASE_WASM_DEPS_DIR}/${archive} ${sha256})
        message("building ${name} in ${shared}")
        string(REPLACE "<ARCHIVE>" "${PSIBASE_WASM_DEPS_DIR}/${archive}" script "${script}")
        string(REPLACE "<PREFIX>" "${shared}" script "${script}")
        execute_process(WORKING_DIRECTORY ${shared} COMMAND bash -c "${script}"
            RESULT_VARIABLE result)
        if(NOT result EQUAL 0 OR NOT EXISTS ${shared}/${installed})
            # (as without a shared directory: what needs the library says so)
            message(WARNING "${name} was not built in ${shared} (${result}); "
                "cmake tries again when it runs again")
            return()
        endif()
        # The mark, with what the entry was filed under for whoever looks
        file(WRITE ${shared}/complete "${sha256}\n${decides}\n${DEP_COMPILER_VERSION}")
    endif()
    message("${name}: from ${shared}")
    # (copies with the time of the copy: what was compiled against another
    # entry's headers is compiled again)
    execute_process(
        COMMAND ${CMAKE_COMMAND} -E copy_directory ${shared}/lib ${DEP_PREFIX}/lib)
    execute_process(
        COMMAND ${CMAKE_COMMAND} -E copy_directory ${shared}/include ${DEP_PREFIX}/include)
    file(WRITE ${DEP_PREFIX}/${name}.shared "${shared}")
endfunction()

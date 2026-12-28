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

# PSIBASE_WASM_DEPS_JOBS says how many jobs the build of one wasm library
# runs: zlib, gmp and OpenSSL, which are built when CMake runs (build_dep
# below), and Botan and BearSSL, which the top CMakeLists.txt builds with
# make. ("make -j" without a number starts every job that is ready at once,
# which for OpenSSL is some hundreds of compilers.) This is the one place
# that says what the number is:
#   not set    the number a build was asked to keep to when the build
#              directory was first configured (CMAKE_BUILD_PARALLEL_LEVEL of
#              the environment), else the number of processors
#   a number   that number, 1 or more
# A build directory keeps the number of its first CMake run: the commands of
# its build do not change with the environment of a later run, which would
# build Botan again. The top CMakeLists.txt hands the wasm project its number.
set(PSIBASE_WASM_DEPS_JOBS "" CACHE STRING
    "The number of jobs of the build of one wasm library. Not set: \
CMAKE_BUILD_PARALLEL_LEVEL of the environment when the build directory is first configured, \
else the number of processors")
if("${PSIBASE_WASM_DEPS_JOBS}" STREQUAL "")
    if("$ENV{CMAKE_BUILD_PARALLEL_LEVEL}" MATCHES "^[1-9][0-9]*$")
        set(wasm_deps_jobs $ENV{CMAKE_BUILD_PARALLEL_LEVEL})
    else()
        include(ProcessorCount)
        ProcessorCount(wasm_deps_jobs)
        if(wasm_deps_jobs LESS 1)
            set(wasm_deps_jobs 1)
        endif()
    endif()
    set(PSIBASE_WASM_DEPS_JOBS ${wasm_deps_jobs} CACHE STRING
        "The number of jobs of the build of one wasm library" FORCE)
endif()
if(NOT "${PSIBASE_WASM_DEPS_JOBS}" MATCHES "^[1-9][0-9]*$")
    message(FATAL_ERROR
        "PSIBASE_WASM_DEPS_JOBS=${PSIBASE_WASM_DEPS_JOBS} is not a number of jobs. Pass a "
        "whole number, 1 or more.")
endif()

# download(<url> <archive> <sha256>)
#
# Fetches <url> to the file <archive>, unless that file is there and has the
# hash. What comes is written under another name, <archive>.part, and gets
# the name when all of it is there and it has the hash: a file with the name
# is never written to, so whoever reads one reads a whole archive. When what
# came does not have the hash CMake stops, and nothing is left under either
# name. A file with the name that does not have the hash (left by a run that
# was cut short while it still wrote to the name) is removed and fetched
# again, and so is whatever a run that was cut short left under the other
# name.
function(download url archive hash)
    if(EXISTS ${archive})
        file(SHA256 ${archive} have)
        if(have STREQUAL hash)
            return()
        endif()
        file(REMOVE ${archive})
    endif()
    message("Downloading ${url}")
    file(DOWNLOAD ${url} ${archive}.part
        STATUS status
        TIMEOUT 600
        SHOW_PROGRESS
        TLS_VERIFY ON)
    list(GET status 0 code)
    list(GET status 1 why)
    if(code EQUAL 0)
        file(SHA256 ${archive}.part have)
        if(NOT have STREQUAL hash)
            set(code "the hash")
            set(why "What came has the sha256 ${have}, and the archive has ${hash}.")
        endif()
    endif()
    if(NOT code EQUAL 0)
        file(REMOVE ${archive}.part)
        message(FATAL_ERROR "Download ${url} failed. ${why}")
    endif()
    file(RENAME ${archive}.part ${archive})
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

# run_dep_script(<name> <directory> <installed file> <script> <more words>)
#
# Runs the script of a library with bash in <directory>, which is also where
# <installed file> is to be after it. What the script says goes to the log,
# DEP_PREFIX/<name>-build.log. CMake stops when the script does not end with
# 0 or the file is not there: it names the library and the log, ends with the
# last lines of the log, and adds <more words>. Else it says how many
# seconds the build took. (The clock is `date`: string(TIMESTAMP) is the
# time of SOURCE_DATE_EPOCH where a build sets that.)
function(run_dep_script name directory installed script more)
    set(log ${DEP_PREFIX}/${name}-build.log)
    file(MAKE_DIRECTORY ${DEP_PREFIX})
    execute_process(COMMAND date +%s OUTPUT_VARIABLE began OUTPUT_STRIP_TRAILING_WHITESPACE)
    execute_process(WORKING_DIRECTORY ${directory} COMMAND bash -c "${script}"
        RESULT_VARIABLE result OUTPUT_FILE ${log} ERROR_FILE ${log})
    execute_process(COMMAND date +%s OUTPUT_VARIABLE ended OUTPUT_STRIP_TRAILING_WHITESPACE)
    if(NOT result EQUAL 0 OR NOT EXISTS ${directory}/${installed})
        set(why "its script ended with ${result}")
        if(result EQUAL 0)
            set(why "its script ended well and ${installed} is not in ${directory}")
        endif()
        execute_process(COMMAND tail -n 20 ${log} OUTPUT_VARIABLE last)
        message(FATAL_ERROR
            "${name} was not built: ${why}. What the script said is in ${log}.${more} "
            "The last lines of the log:\n${last}")
    endif()
    math(EXPR seconds "${ended} - ${began}")
    message("${name}: built in ${seconds} s")
endfunction()

# build_dep(<name> <archive> <sha256> <installed file> <script>)
#
# Builds a library from an archive of DEP_URL so that <installed file> is in
# DEP_PREFIX, unless it is there. This is done at generation time so cmake's
# find_* commands can find the library.
#
# <script> is run by bash. In it <ARCHIVE> stands for the archive, <PREFIX>
# for where the library is installed, <CC> and <CXX> for the compilers with
# the launcher of the build, and <JOBS> for the number of jobs
# (PSIBASE_WASM_DEPS_JOBS, above).
#
# What the script says goes to a log, DEP_PREFIX/<name>-build.log, and CMake
# says how many seconds the build took. A build that fails stops CMake: the
# script did not end with 0, or <installed file> is not there after it. The
# words name the library and the log and end with the last lines of the log.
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
# With a shared directory the mark of an entry is written when its build has
# ended well, and not before: an entry without it is what a run that failed
# or was cut short left, and the next run removes it and builds again.
#
# What the caller sets: DEP_URL, DEP_PREFIX and DEP_COMPILER_VERSION, and
# the compilers.
function(build_dep name archive sha256 installed script)
    string(REPLACE "<CC>" "${CMAKE_C_COMPILER}" decides "${script}")
    string(REPLACE "<CXX>" "${CMAKE_CXX_COMPILER}" decides "${decides}")
    string(REPLACE "<CC>" "${CMAKE_C_COMPILER_LAUNCHER} ${CMAKE_C_COMPILER}" script "${script}")
    string(REPLACE "<CXX>" "${CMAKE_CXX_COMPILER_LAUNCHER} ${CMAKE_CXX_COMPILER}"
        script "${script}")
    string(REPLACE "<JOBS>" "${PSIBASE_WASM_DEPS_JOBS}" script "${script}")

    if(NOT PSIBASE_WASM_DEPS_DIR)
        if(NOT EXISTS ${DEP_PREFIX}/${installed})
            file(MAKE_DIRECTORY ${DEP_PREFIX})
            download(${DEP_URL}/${archive} ${DEP_PREFIX}/${archive} ${sha256})
            message("building ${name}")
            string(REPLACE "<ARCHIVE>" "${DEP_PREFIX}/${archive}" script "${script}")
            string(REPLACE "<PREFIX>" "${DEP_PREFIX}" script "${script}")
            run_dep_script(${name} ${DEP_PREFIX} ${installed} "${script}" "")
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
        run_dep_script(${name} ${shared} ${installed} "${script}"
            " What it left is in ${shared}, without the mark of a whole entry, and is \
removed when CMake runs again.")
        # The mark, with what the entry was filed under for whoever looks.
        # (Only here, after a build that ended well.)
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

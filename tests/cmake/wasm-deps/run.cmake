# The directory the wasm libraries are kept in for every build directory of a
# machine (PSIBASE_WASM_DEPS_DIR, cmake/WasmDeps.cmake), tried with a made-up
# library: no compiler runs and nothing is fetched from a network.
#
#   cmake -DWORK=<an existing directory, by its full path> -P run.cmake
#
# Case 1, which directory it is: with nothing set it is under XDG_CACHE_HOME
# when that is a full path, else under HOME/.cache, and with neither cmake
# stops and says what to set; OFF is none, and the library is built in the
# build directory; a full path is that directory; the top of the file system,
# the home directory itself and a value that is not a full path are refused.
# Case 2, two build directories configured at once on a directory that is
# not there yet: the library is built once, and both have it.
# Case 3, a run that is cut short (the cmake that builds the library is
# killed): the entry it leaves has no mark, and the next run builds the
# library again and does not take the half.
# Case 4, a build that fails, or that ends well and has not installed the
# library: cmake stops, names the library and the log, and the log holds what
# the script said; the next run builds again. Without a shared directory too.
# Case 5, an archive that comes half: while it is on its way nothing has its
# name; half an archive from the address stops cmake, and nothing has the
# name then; half an archive that a run of before left is not taken.
# Case 6, the jobs of a build (PSIBASE_WASM_DEPS_JOBS): the number a build
# was asked to keep to, else the number of processors; a build directory
# keeps the number of its first run; another number is the same entry. And
# cmake says how many seconds a library took.
#
# The run makes one directory of its own in WORK, wasm-deps-test-<random>,
# and writes nowhere else: HOME and XDG_CACHE_HOME of every cmake it starts
# are in that directory, or are not set. When every check passes it removes
# that directory, and no other; after a failure the directory is left as it
# is, and named.
cmake_minimum_required(VERSION 3.16.3)

if(NOT IS_ABSOLUTE "${WORK}" OR NOT IS_DIRECTORY "${WORK}")
    message(FATAL_ERROR
        "usage: cmake -DWORK=<an existing directory, by its full path> -P run.cmake")
endif()
set(here ${CMAKE_CURRENT_LIST_DIR})
get_filename_component(tree ${here}/../../.. ABSOLUTE)

string(RANDOM LENGTH 12 ALPHABET 0123456789abcdef tag)
set(own ${WORK}/wasm-deps-test-${tag})
if(EXISTS ${own})
    message(FATAL_ERROR "${own} is there already")
endif()
file(MAKE_DIRECTORY ${own})

# The made-up archive: a library and a header that are two lines of text
file(WRITE ${own}/archives/made-up-1/libmade-up.a "a made-up library\n")
file(WRITE ${own}/archives/made-up-1/made-up.h "// a made-up header\n")
execute_process(
    COMMAND ${CMAKE_COMMAND} -E tar cf made-up-1.tar made-up-1
    WORKING_DIRECTORY ${own}/archives
    RESULT_VARIABLE archived)
if(NOT archived EQUAL 0)
    message(FATAL_ERROR "the made-up archive was not written in ${own}/archives")
endif()

# expect_*(... <what is expected>): one check
function(expect ok what)
    # (the checks are counted as a list: one that fails counts once, whatever
    # is in the words it is given)
    string(REPLACE ";" " " what "${what}")
    set_property(GLOBAL APPEND PROPERTY wasm_deps_checks "${what}")
    if(NOT ok)
        set_property(GLOBAL APPEND PROPERTY wasm_deps_failures "${what}")
        message("  FAILED: ${what}")
    endif()
endfunction()

function(expect_exists path what)
    if(EXISTS "${path}")
        expect(TRUE "${what}")
    else()
        expect(FALSE "${what} (not there: ${path})")
    endif()
endfunction()

function(expect_missing path what)
    if(EXISTS "${path}")
        expect(FALSE "${what} (there: ${path})")
    else()
        expect(TRUE "${what}")
    endif()
endfunction()

function(expect_equal have want what)
    if("${have}" STREQUAL "${want}")
        expect(TRUE "${what}")
    else()
        expect(FALSE "${what} (have [${have}], want [${want}])")
    endif()
endfunction()

# expect_one_entry(<directory> <what>): the made-up library is one entry of
# the directory, and the entry has its mark
function(expect_one_entry directory what)
    file(GLOB entries ${directory}/made-up-1-*)
    list(LENGTH entries count)
    if(count EQUAL 1 AND EXISTS "${entries}/complete")
        expect(TRUE "${what}")
    else()
        expect(FALSE "${what} (${count} in ${directory}, or one without its mark)")
    endif()
endfunction()

# expect_ended_well(<result> <output> <what>): a cmake that ended with 0
function(expect_ended_well result output what)
    if("${result}" STREQUAL "0")
        expect(TRUE "${what}")
    else()
        expect(FALSE "${what} (it ended with ${result})")
        message("${output}")
    endif()
endfunction()

# expect_stopped(<result> <output> <what>): a cmake that stopped, and named
# the variable in what it said
function(expect_stopped result output what)
    if(NOT "${result}" STREQUAL "0" AND "${output}" MATCHES "PSIBASE_WASM_DEPS_DIR")
        expect(TRUE "${what}")
    else()
        expect(FALSE "${what} (it ended with ${result})")
        message("${output}")
    endif()
endfunction()

# expect_stopped_saying(<result> <output> <words> <what>): a cmake that
# stopped, and said the words
function(expect_stopped_saying result output words what)
    string(FIND "${output}" "${words}" at)
    if(NOT "${result}" STREQUAL "0" AND NOT at EQUAL -1)
        expect(TRUE "${what}")
    else()
        expect(FALSE "${what} (it ended with ${result}, and was to say: ${words})")
        message("${output}")
    endif()
endfunction()

# expect_holds(<file> <words> <what>): the file is there and holds the words
function(expect_holds file words what)
    set(content "nothing: it is not there")
    if(EXISTS "${file}")
        file(READ "${file}" content)
    endif()
    string(FIND "${content}" "${words}" at)
    if(at EQUAL -1)
        expect(FALSE "${what} (${file} holds ${content})")
    else()
        expect(TRUE "${what}")
    endif()
endfunction()

# expect_whole_library(<build directory> <what>): the build directory has
# the library of the archive, every byte of it
function(expect_whole_library build what)
    set(have "not there")
    if(EXISTS ${build}/deps/lib/libmade-up.a)
        file(READ ${build}/deps/lib/libmade-up.a have)
    endif()
    expect_equal("${have}" "a made-up library\n" "${what}")
endfunction()

# expect_entry_without_mark(<directory> <what>): the made-up library is one
# entry of the directory, and the entry has no mark
function(expect_entry_without_mark directory what)
    file(GLOB entries ${directory}/made-up-1-*)
    list(LENGTH entries count)
    if(count EQUAL 1 AND NOT EXISTS "${entries}/complete")
        expect(TRUE "${what}")
    else()
        expect(FALSE "${what} (${count} in ${directory}, or one with the mark)")
    endif()
endfunction()

# expect_jobs(<output> <number> <what>): the number of jobs folder.cmake and
# the made-up project say a build is given
function(expect_jobs output number what)
    set(jobs "none said")
    if("${output}" MATCHES "jobs=\\[([^]]*)\\]")
        set(jobs "${CMAKE_MATCH_1}")
    endif()
    expect_equal("${jobs}" "${number}" "${what}")
endfunction()

# expect_folder(<output> <directory> <what>): the directory folder.cmake and
# one-build.cmake say the libraries are kept in
function(expect_folder output directory what)
    set(folder "none said")
    if("${output}" MATCHES "folder=\\[([^]]*)\\]")
        set(folder "${CMAKE_MATCH_1}")
    endif()
    expect_equal("${folder}" "${directory}" "${what}")
endfunction()

# environment(<HOME> <XDG_CACHE_HOME>): of every cmake started after it; ""
# is not set
function(environment home xdg)
    if("${home}" STREQUAL "")
        unset(ENV{HOME})
    else()
        set(ENV{HOME} "${home}")
    endif()
    if("${xdg}" STREQUAL "")
        unset(ENV{XDG_CACHE_HOME})
    else()
        set(ENV{XDG_CACHE_HOME} "${xdg}")
    endif()
endfunction()

# folder(<result variable> <output variable> [-DPSIBASE_WASM_DEPS_DIR=<value>])
#
# Runs folder.cmake, which makes nothing.
function(folder result output)
    execute_process(
        COMMAND ${CMAKE_COMMAND} -DTREE=${tree} ${ARGN} -P ${here}/folder.cmake
        WORKING_DIRECTORY ${own}
        TIMEOUT 120
        RESULT_VARIABLE ended OUTPUT_VARIABLE said ERROR_VARIABLE said)
    set(${result} "${ended}" PARENT_SCOPE)
    set(${output} "${said}" PARENT_SCOPE)
endfunction()

# one_build(<variable> <build directory> <count file> <seconds>
#           [-DPSIBASE_WASM_DEPS_DIR=<value>])
#
# The command of one-build.cmake for a build directory.
function(one_build variable build count seconds)
    set(${variable}
        ${CMAKE_COMMAND} -DTREE=${tree} -DBUILD=${build} -DARCHIVES=${own}/archives
        -DCOUNT=${count} -DSLEEP=${seconds} ${ARGN} -P ${here}/one-build.cmake
        PARENT_SCOPE)
endfunction()

# run(<result variable> <output variable> <command>...): one command, with
# what it wrote to both of its outputs
function(run result output)
    execute_process(
        COMMAND ${ARGN}
        WORKING_DIRECTORY ${own}
        TIMEOUT 120
        RESULT_VARIABLE ended OUTPUT_VARIABLE said ERROR_VARIABLE said)
    set(${result} "${ended}" PARENT_SCOPE)
    set(${output} "${said}" PARENT_SCOPE)
endfunction()

# jobs_given(<variable> <count file>): the number of jobs the made-up script
# was given when it last ran
function(jobs_given variable count)
    set(jobs "none")
    if(EXISTS ${count}.jobs)
        file(READ ${count}.jobs jobs)
        string(STRIP "${jobs}" jobs)
    endif()
    set(${variable} "${jobs}" PARENT_SCOPE)
endfunction()

# times_built(<variable> <count file>): how often the made-up script ran
function(times_built variable count)
    set(lines)
    if(EXISTS ${count})
        file(STRINGS ${count} lines)
    endif()
    list(LENGTH lines times)
    set(${variable} ${times} PARENT_SCOPE)
endfunction()

message("case 1: which directory")
set(case ${own}/case-1)
set(home ${case}/home)
set(xdg ${case}/xdg)
file(MAKE_DIRECTORY ${home} ${xdg})

# Nothing set, XDG_CACHE_HOME a full path: the entry is made under it
environment(${home} ${xdg})
one_build(command ${case}/build ${case}/count 0)
execute_process(
    COMMAND ${command}
    WORKING_DIRECTORY ${own}
    TIMEOUT 120
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE output)
expect_ended_well("${result}" "${output}" "nothing set: cmake ends well")
expect_one_entry(${xdg}/psibase/wasm-deps
    "nothing set: the library is one entry of XDG_CACHE_HOME/psibase/wasm-deps")
expect_exists(${case}/build/deps/lib/libmade-up.a
    "nothing set: the build directory has the library")
expect_missing(${case}/build/deps/made-up-1
    "nothing set: the library was not built in the build directory")
expect_missing(${home}/.cache "nothing set, XDG_CACHE_HOME set: nothing under HOME")

# XDG_CACHE_HOME not set, or not a full path: under HOME/.cache
environment(${home} "")
folder(result output)
expect_ended_well("${result}" "${output}" "no XDG_CACHE_HOME: cmake ends well")
expect_folder("${output}" ${home}/.cache/psibase/wasm-deps
    "no XDG_CACHE_HOME: HOME/.cache/psibase/wasm-deps")
environment(${home} "not/a/full/path")
folder(result output)
expect_folder("${output}" ${home}/.cache/psibase/wasm-deps
    "XDG_CACHE_HOME that is not a full path: HOME/.cache/psibase/wasm-deps")

# Neither: cmake stops and says what to set. (Asked of folder.cmake, which
# makes nothing: a rule that did not stop would have no directory of this
# run to name.)
environment("" "")
folder(result output)
expect_stopped("${result}" "${output}" "no HOME and no XDG_CACHE_HOME: cmake stops")
if("${output}" MATCHES "Set HOME")
    expect(TRUE "no HOME and no XDG_CACHE_HOME: what it says names HOME")
else()
    expect(FALSE "no HOME and no XDG_CACHE_HOME: what it says names HOME")
endif()

# OFF: built in the build directory, and nothing in either cache directory
environment(${case}/home-off ${case}/xdg-off)
one_build(command ${case}/build-off ${case}/count-off 0 -DPSIBASE_WASM_DEPS_DIR=OFF)
execute_process(
    COMMAND ${command}
    WORKING_DIRECTORY ${own}
    TIMEOUT 120
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE output)
expect_ended_well("${result}" "${output}" "OFF: cmake ends well")
expect_exists(${case}/build-off/deps/lib/libmade-up.a "OFF: the build directory has the library")
expect_exists(${case}/build-off/deps/made-up-1/made-up.h
    "OFF: the library was built in the build directory")
expect_missing(${case}/build-off/deps/made-up-1.shared "OFF: no entry is taken")
expect_missing(${case}/xdg-off "OFF: nothing under XDG_CACHE_HOME")
expect_missing(${case}/home-off "OFF: nothing under HOME")

# A full path is that directory. What is refused: the top of the file system
# and the home directory itself (the directory is locked and written to, and
# an entry in it that was cut short is removed), and a value that is neither
# OFF nor a full path (cmake takes NO for a path as it is, so it gets here).
environment(${home} ${xdg})
folder(result output -DPSIBASE_WASM_DEPS_DIR=${case}/given)
expect_ended_well("${result}" "${output}" "a full path: cmake ends well")
expect_folder("${output}" ${case}/given "a full path: that directory")
folder(result output -DPSIBASE_WASM_DEPS_DIR=/)
expect_stopped("${result}" "${output}" "the top of the file system: cmake stops")
folder(result output -DPSIBASE_WASM_DEPS_DIR=${home})
expect_stopped("${result}" "${output}" "the home directory itself: cmake stops")
folder(result output -DPSIBASE_WASM_DEPS_DIR=NO)
expect_stopped("${result}" "${output}" "neither OFF nor a full path: cmake stops")

message("case 2: two build directories at once")
set(case ${own}/case-2)
environment(${case}/home ${case}/xdg)
# (one script for both, so one entry: the count file is in the script)
one_build(first ${case}/build-1 ${case}/count 2 -DPSIBASE_WASM_DEPS_DIR=${case}/shared)
one_build(second ${case}/build-2 ${case}/count 2 -DPSIBASE_WASM_DEPS_DIR=${case}/shared)
# (the commands of one execute_process are started together)
execute_process(
    COMMAND ${first}
    COMMAND ${second}
    WORKING_DIRECTORY ${own}
    TIMEOUT 120
    RESULTS_VARIABLE results OUTPUT_VARIABLE output ERROR_VARIABLE output)
if("${results}" STREQUAL "0;0")
    expect(TRUE "two at once: both end well")
else()
    expect(FALSE "two at once: both end well (they ended with ${results})")
    message("${output}")
endif()
times_built(times ${case}/count)
expect_equal(${times} 1 "two at once: the library is built once")
expect_one_entry(${case}/shared "two at once: one entry of the directory given")
foreach(build build-1 build-2)
    expect_exists(${case}/${build}/deps/lib/libmade-up.a "two at once: ${build} has the library")
    expect_exists(${case}/${build}/deps/include/made-up.h "two at once: ${build} has the header")
endforeach()
expect_missing(${case}/xdg "two at once, a directory given: nothing under XDG_CACHE_HOME")
expect_missing(${case}/home "two at once, a directory given: nothing under HOME")

message("case 3: a run that is cut short")
set(case ${own}/case-3)
environment(${case}/home ${case}/xdg)
one_build(command ${case}/build ${case}/count 0 -DPSIBASE_WASM_DEPS_DIR=${case}/shared)
file(WRITE ${case}/count.cut "")
run(result output ${command})
if("${result}" STREQUAL "0")
    expect(FALSE "cut short: the cmake that ran the script does not end well (it ended with 0)")
    message("${output}")
else()
    expect(TRUE "cut short: the cmake that ran the script does not end well")
endif()
times_built(times ${case}/count)
expect_equal(${times} 1 "cut short: the script ran once")
expect_entry_without_mark(${case}/shared "cut short: the entry is there and has no mark")
file(GLOB entries ${case}/shared/made-up-1-*)
expect_holds("${entries}/lib/libmade-up.a" "half"
    "cut short: the entry holds the half library that the script left")
expect_missing(${case}/build/deps/lib/libmade-up.a "cut short: the build directory has no library")
file(REMOVE ${case}/count.cut)
run(result output ${command})
expect_ended_well("${result}" "${output}" "after a cut: cmake ends well")
times_built(times ${case}/count)
expect_equal(${times} 2 "after a cut: the library is built again")
expect_one_entry(${case}/shared "after a cut: one entry, with its mark")
expect_whole_library(${case}/build "after a cut: the build directory has the whole library")

message("case 4: a build that fails")
set(case ${own}/case-4)
environment(${case}/home ${case}/xdg)
one_build(command ${case}/build ${case}/count 0 -DPSIBASE_WASM_DEPS_DIR=${case}/shared)
set(log ${case}/build/deps/made-up-1-build.log)
file(WRITE ${case}/count.fail "")
run(result output ${command})
expect_stopped_saying("${result}" "${output}" "made-up-1 was not built"
    "a failed build: cmake stops and names the library")
expect_stopped_saying("${result}" "${output}" "${log}"
    "a failed build: what cmake says names the log")
expect_stopped_saying("${result}" "${output}" "the made-up build went wrong"
    "a failed build: what cmake says ends with what the script said")
expect_holds(${log} "the made-up build went wrong"
    "a failed build: the log holds what the script said")
expect_entry_without_mark(${case}/shared "a failed build: the entry has no mark")
expect_missing(${case}/build/deps/lib/libmade-up.a
    "a failed build: the build directory has no library")
file(REMOVE ${case}/count.fail)
run(result output ${command})
expect_ended_well("${result}" "${output}" "after a failed build: cmake ends well")
times_built(times ${case}/count)
expect_equal(${times} 2 "after a failed build: the library is built again")
expect_one_entry(${case}/shared "after a failed build: one entry, with its mark")
expect_whole_library(${case}/build
    "after a failed build: the build directory has the whole library")

# A script that ends well and has not installed the library
one_build(command ${case}/build-empty ${case}/count-empty 0
    -DPSIBASE_WASM_DEPS_DIR=${case}/shared-empty)
file(WRITE ${case}/count-empty.empty "")
run(result output ${command})
expect_stopped_saying("${result}" "${output}" "made-up-1 was not built"
    "nothing installed: cmake stops and names the library")
expect_stopped_saying("${result}" "${output}" "lib/libmade-up.a"
    "nothing installed: what cmake says names the file that is not there")
expect_entry_without_mark(${case}/shared-empty "nothing installed: the entry has no mark")

# Without a shared directory a failed build stops cmake as well
one_build(command ${case}/build-off ${case}/count-off 0 -DPSIBASE_WASM_DEPS_DIR=OFF)
file(WRITE ${case}/count-off.fail "")
run(result output ${command})
expect_stopped_saying("${result}" "${output}" "made-up-1 was not built"
    "OFF, a failed build: cmake stops and names the library")
expect_stopped_saying("${result}" "${output}" "${case}/build-off/deps/made-up-1-build.log"
    "OFF, a failed build: what cmake says names the log")
expect_holds(${case}/build-off/deps/made-up-1-build.log "the made-up build went wrong"
    "OFF, a failed build: the log holds what the script said")

message("case 5: an archive that comes half")
set(case ${own}/case-5)
environment(${case}/home ${case}/xdg)
file(SHA256 ${own}/archives/made-up-1.tar whole)
file(SIZE ${own}/archives/made-up-1.tar size)
math(EXPR half "${size} / 2")
# Half of the archive, as a download that was cut short leaves it; and a
# named pipe, which hands the archive out when hand-out.sh lets it through
file(MAKE_DIRECTORY ${case}/half-address ${case}/pipe-address)
execute_process(
    COMMAND head -c ${half} ${own}/archives/made-up-1.tar
    OUTPUT_FILE ${case}/half-address/made-up-1.tar
    RESULT_VARIABLE halved)
execute_process(COMMAND mkfifo ${case}/pipe-address/made-up-1.tar RESULT_VARIABLE piped)
if(NOT halved EQUAL 0 OR NOT piped EQUAL 0)
    message(FATAL_ERROR "half an archive and a named pipe were not made in ${case}")
endif()

# While the archive is on its way it is written under another name, and
# nothing has its name: whoever reads a file with the name reads all of it
one_build(command ${case}/build-way ${case}/count-way 0
    -DADDRESS=${case}/pipe-address -DPSIBASE_WASM_DEPS_DIR=${case}/shared-way)
execute_process(
    COMMAND bash ${here}/hand-out.sh ${case}/pipe-address/made-up-1.tar
            ${own}/archives/made-up-1.tar ${case}/shared-way ${case}/seen-on-the-way
    COMMAND ${command}
    WORKING_DIRECTORY ${own}
    TIMEOUT 120
    RESULTS_VARIABLE results OUTPUT_VARIABLE output ERROR_VARIABLE output)
if("${results}" STREQUAL "0;0")
    expect(TRUE "on its way: the archive is handed out, and cmake ends well")
else()
    expect(FALSE "on its way: the archive is handed out, and cmake ends well (${results})")
    message("${output}")
endif()
set(seen)
if(EXISTS ${case}/seen-on-the-way)
    file(STRINGS ${case}/seen-on-the-way seen)
endif()
if("made-up-1.tar.part" IN_LIST seen)
    expect(TRUE "on its way: the archive is written under its name with .part")
else()
    expect(FALSE "on its way: the archive is written under its name with .part (there: ${seen})")
endif()
if("made-up-1.tar" IN_LIST seen)
    expect(FALSE "on its way: nothing has the archive's name (there: ${seen})")
else()
    expect(TRUE "on its way: nothing has the archive's name")
endif()
set(have "not there")
if(EXISTS ${case}/shared-way/made-up-1.tar)
    file(SHA256 ${case}/shared-way/made-up-1.tar have)
endif()
expect_equal(${have} ${whole} "arrived: the file with the archive's name has its hash")
expect_missing(${case}/shared-way/made-up-1.tar.part
    "arrived: nothing is left under the other name")
expect_whole_library(${case}/build-way "arrived: the build directory has the whole library")

# The address hands out half an archive: cmake stops, and nothing is left
# under the archive's name or under the other one
one_build(command ${case}/build-half ${case}/count-half 0
    -DADDRESS=${case}/half-address -DPSIBASE_WASM_DEPS_DIR=${case}/shared-half)
run(result output ${command})
# (cmake breaks the lines of what it says: one word of it is looked for)
file(SHA256 ${case}/half-address/made-up-1.tar came)
expect_stopped_saying("${result}" "${output}" "${came}"
    "half from the address: cmake stops and says which hash came")
expect_missing(${case}/shared-half/made-up-1.tar
    "half from the address: nothing has the archive's name")
expect_missing(${case}/shared-half/made-up-1.tar.part
    "half from the address: nothing is left under the other name")
expect_missing(${case}/count-half "half from the address: the script did not run")
expect_missing(${case}/build-half/deps/lib/libmade-up.a
    "half from the address: the build directory has no library")

# Half an archive is there already, under the name and under the other
# name, as runs of before that were cut short left them: neither is taken
file(MAKE_DIRECTORY ${case}/shared-left)
configure_file(${case}/half-address/made-up-1.tar ${case}/shared-left/made-up-1.tar COPYONLY)
configure_file(${case}/half-address/made-up-1.tar ${case}/shared-left/made-up-1.tar.part
    COPYONLY)
one_build(command ${case}/build-left ${case}/count-left 0
    -DPSIBASE_WASM_DEPS_DIR=${case}/shared-left)
run(result output ${command})
expect_ended_well("${result}" "${output}" "a half that was left: cmake ends well")
set(have "not there")
if(EXISTS ${case}/shared-left/made-up-1.tar)
    file(SHA256 ${case}/shared-left/made-up-1.tar have)
endif()
expect_equal(${have} ${whole} "a half that was left: the file with the name has its hash now")
expect_missing(${case}/shared-left/made-up-1.tar.part
    "a half that was left: the one under the other name is gone")
expect_whole_library(${case}/build-left
    "a half that was left: the build directory has the whole library")
times_built(times ${case}/count-left)
expect_equal(${times} 1 "a half that was left: the library is built once")

message("case 6: the jobs of a build, and how long it took")
set(case ${own}/case-6)
environment(${case}/home ${case}/xdg)
include(ProcessorCount)
ProcessorCount(processors)
if(processors LESS 1)
    set(processors 1)
endif()

# Nothing said: the number a build was asked to keep to. (The script waits
# one second, so the time cmake says it took is not none.)
set(ENV{CMAKE_BUILD_PARALLEL_LEVEL} 3)
one_build(command ${case}/build ${case}/count 1 -DPSIBASE_WASM_DEPS_DIR=${case}/shared)
run(result output ${command})
expect_ended_well("${result}" "${output}" "jobs: cmake ends well")
jobs_given(jobs ${case}/count)
expect_equal("${jobs}" 3 "jobs: the script is given CMAKE_BUILD_PARALLEL_LEVEL of the environment")
set(seconds "none said")
if("${output}" MATCHES "made-up-1: built in ([0-9]+) s")
    set(seconds ${CMAKE_MATCH_1})
endif()
if("${seconds}" MATCHES "^[0-9]+$" AND seconds GREATER 0 AND seconds LESS 60)
    expect(TRUE "seconds: cmake says how long the library took to build")
else()
    expect(FALSE "seconds: cmake says how long the library took to build (${seconds})")
    message("${output}")
endif()

# Another number of jobs is the same entry: it is taken, not built again
one_build(command ${case}/build-2 ${case}/count 1
    -DPSIBASE_WASM_DEPS_DIR=${case}/shared -DPSIBASE_WASM_DEPS_JOBS=5)
run(result output ${command})
expect_ended_well("${result}" "${output}" "jobs: with another number cmake ends well")
times_built(times ${case}/count)
expect_equal(${times} 1 "jobs: another number of jobs is the same entry, not built again")
expect_whole_library(${case}/build-2 "jobs: the second build directory has the library")

# The variable is the number, whatever the environment says
one_build(command ${case}/build-off ${case}/count-off 0
    -DPSIBASE_WASM_DEPS_DIR=OFF -DPSIBASE_WASM_DEPS_JOBS=5)
run(result output ${command})
jobs_given(jobs ${case}/count-off)
expect_equal("${jobs}" 5 "jobs: PSIBASE_WASM_DEPS_JOBS is the number the script is given")
folder(result output)
expect_jobs("${output}" 3 "jobs, nothing set: CMAKE_BUILD_PARALLEL_LEVEL of the environment")
set(ENV{CMAKE_BUILD_PARALLEL_LEVEL} many)
folder(result output)
expect_jobs("${output}" ${processors}
    "jobs, CMAKE_BUILD_PARALLEL_LEVEL that is no number: the number of processors")
unset(ENV{CMAKE_BUILD_PARALLEL_LEVEL})
folder(result output)
expect_jobs("${output}" ${processors}
    "jobs, no CMAKE_BUILD_PARALLEL_LEVEL: the number of processors")
folder(result output -DPSIBASE_WASM_DEPS_JOBS=many)
expect_stopped_saying("${result}" "${output}" "PSIBASE_WASM_DEPS_JOBS"
    "jobs, a value that is no number: cmake stops and names the variable")
folder(result output -DPSIBASE_WASM_DEPS_JOBS=0)
expect_stopped_saying("${result}" "${output}" "PSIBASE_WASM_DEPS_JOBS"
    "jobs, none: cmake stops and names the variable")

# A build directory keeps the number of its first cmake run: the commands
# of its build do not change with the environment of a later run. (A
# project with no language; no compiler is looked for.)
set(configure ${CMAKE_COMMAND} -S ${here}/made-up-project -B ${case}/project -DTREE=${tree})
set(ENV{CMAKE_BUILD_PARALLEL_LEVEL} 3)
run(result output ${configure})
expect_ended_well("${result}" "${output}" "a build directory: cmake ends well")
expect_jobs("${output}" 3 "a build directory: the jobs of its first cmake run")
set(ENV{CMAKE_BUILD_PARALLEL_LEVEL} 7)
run(result output ${configure})
expect_jobs("${output}" 3 "a build directory: the number stays when the environment changes")
run(result output ${configure} -DPSIBASE_WASM_DEPS_JOBS=5)
expect_jobs("${output}" 5 "a build directory: PSIBASE_WASM_DEPS_JOBS changes it")
unset(ENV{CMAKE_BUILD_PARALLEL_LEVEL})
expect_missing(${case}/xdg "jobs: nothing under XDG_CACHE_HOME")
expect_missing(${case}/home "jobs: nothing under HOME")

get_property(checks GLOBAL PROPERTY wasm_deps_checks)
get_property(failures GLOBAL PROPERTY wasm_deps_failures)
list(LENGTH checks checks)
if(failures)
    list(LENGTH failures failed)
    message(FATAL_ERROR
        "wasm-deps: ${failed} of ${checks} checks failed; what the run made is left in ${own}")
endif()
# (the directory this run made, by the name it gave it)
file(REMOVE_RECURSE ${WORK}/wasm-deps-test-${tag})
message("wasm-deps: ${checks} checks passed")

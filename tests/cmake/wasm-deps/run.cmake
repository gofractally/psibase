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

# Neither: cmake stops and says what to set, and nothing is built
environment("" "")
one_build(command ${case}/build-nowhere ${case}/count-nowhere 0)
execute_process(
    COMMAND ${command}
    WORKING_DIRECTORY ${own}
    TIMEOUT 120
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE output)
expect_stopped("${result}" "${output}" "no HOME and no XDG_CACHE_HOME: cmake stops")
if("${output}" MATCHES "HOME")
    expect(TRUE "no HOME and no XDG_CACHE_HOME: what it says names HOME")
else()
    expect(FALSE "no HOME and no XDG_CACHE_HOME: what it says names HOME")
endif()
expect_missing(${case}/build-nowhere "no HOME and no XDG_CACHE_HOME: nothing is built")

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

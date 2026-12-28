# The directory cargo keeps what the Rust builds of the system services
# compile in, for every build directory of a machine
# (PSIBASE_CARGO_BUILD_DIR, cmake/CargoBuildDir.cmake): what each value
# means. No cargo runs, and nothing is written anywhere.
#
#   cmake -P run.cmake
#
# Not set and OFF are none. A full path is that directory, and cmake says
# which directory in it the services' builds are given. The top of the file
# system, the home directory itself and a value that is neither OFF nor a
# path (NO) are refused, by the variable's name. A path that is not full
# never gets there: cmake makes it one, from the directory it is started in.
cmake_minimum_required(VERSION 3.16.3)

set(here ${CMAKE_CURRENT_LIST_DIR})
get_filename_component(tree ${here}/../../.. ABSOLUTE)
# (the home directory of every cmake started here: a directory that is
# there, and that nothing is written into)
set(ENV{HOME} ${here})

# value(<what> <none | stops | the directory> [-DPSIBASE_CARGO_BUILD_DIR=<value>])
#
# Runs value.cmake and holds what it says to what is expected.
function(value what expected)
    execute_process(
        COMMAND ${CMAKE_COMMAND} -DTREE=${tree} ${ARGN} -P ${here}/value.cmake
        TIMEOUT 120
        RESULT_VARIABLE ended OUTPUT_VARIABLE said ERROR_VARIABLE said)
    set(directory "none said")
    if("${said}" MATCHES "directory=\\[([^]]*)\\]")
        set(directory "${CMAKE_MATCH_1}")
    endif()
    string(FIND "${said}" "is kept in" told)
    string(FIND "${said}" "is kept in ${expected}/rust-services" told_which)
    if(expected STREQUAL "stops")
        if(NOT "${ended}" STREQUAL "0" AND "${said}" MATCHES "PSIBASE_CARGO_BUILD_DIR")
            set(ok TRUE)
        else()
            set(ok FALSE)
        endif()
    elseif(expected STREQUAL "none")
        if("${ended}" STREQUAL "0" AND directory STREQUAL "OFF" AND told EQUAL -1)
            set(ok TRUE)
        else()
            set(ok FALSE)
        endif()
    elseif("${ended}" STREQUAL "0" AND directory STREQUAL expected AND NOT told_which EQUAL -1)
        set(ok TRUE)
    else()
        set(ok FALSE)
    endif()
    set_property(GLOBAL APPEND PROPERTY cargo_build_dir_checks "${what}")
    if(NOT ok)
        set_property(GLOBAL APPEND PROPERTY cargo_build_dir_failures "${what}")
        message("  FAILED: ${what} (it ended with ${ended}, expected: ${expected})")
        message("${said}")
    endif()
endfunction()

value("not set: none" none)
value("OFF: none" none -DPSIBASE_CARGO_BUILD_DIR=OFF)
value("a full path: that directory" /a/directory/of/the/machine
    -DPSIBASE_CARGO_BUILD_DIR=/a/directory/of/the/machine)
value("a full path that is not written plainly: the same directory" /a/directory
    -DPSIBASE_CARGO_BUILD_DIR=/a/directory/of/../)
value("a directory in the home directory: that directory" ${here}/kept
    -DPSIBASE_CARGO_BUILD_DIR=${here}/kept)
value("the home directory itself: cmake stops" stops -DPSIBASE_CARGO_BUILD_DIR=${here})
value("the top of the file system: cmake stops" stops -DPSIBASE_CARGO_BUILD_DIR=/)
# (cmake takes NO for a path as it is, so it gets here)
value("neither OFF nor a path: cmake stops" stops -DPSIBASE_CARGO_BUILD_DIR=NO)

get_property(checks GLOBAL PROPERTY cargo_build_dir_checks)
get_property(failures GLOBAL PROPERTY cargo_build_dir_failures)
list(LENGTH checks checks)
if(failures)
    list(LENGTH failures failed)
    message(FATAL_ERROR "cargo-build-dir: ${failed} of ${checks} checks failed")
endif()
message("cargo-build-dir: ${checks} checks passed")

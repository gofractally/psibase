# Where cargo keeps what the Rust builds of the system services compile, for
# every build directory of a machine. The top CMakeLists.txt includes this
# file, and tests/cmake/cargo-build-dir runs it as a script.
#
# cargo keeps two things of a build: what it compiles on the way (the
# library of every crate, the build scripts and what they wrote) and what
# the build leaves (a service's module and its documents). Both are in the
# target directory, unless a build directory is named for the first (cargo's
# `build.build-dir`, CARGO_BUILD_BUILD_DIR in the environment). The services
# built by cargo_psibase_service compile about 240 crates, the same ones in
# every build directory, and a new build directory compiled all of them
# again (gofractally/psibase#3523). With a directory named here, they are
# compiled once for the machine:
#
#   seven services, three compilers at a time     seconds   crates compiled
#   into an empty directory                         125          241
#   a second build directory of the same checkout    19            0
#   the same sources checked out at another path     86           11
#
# and every module is the same bytes as without it. cargo knows a crate of
# the tree by the path of its directory, so another checkout compiles the
# crates of the tree again (rust/psibase is most of those seconds) and takes
# the rest, the crates of the registry, as they are.
#
# ONLY WHAT IS COMPILED ON THE WAY IS SHARED. What a build leaves stays in
# the target directory of its own build directory: two checkouts leave a
# module of the same name, and in one directory the later build would have
# written its module over the other's.
#
# WHAT IT COSTS. cargo lets one build at a time compile into a build
# directory: a build that finds another one compiling there waits for it
# ("Blocking waiting for file lock on build directory"). Nothing takes an
# entry out again: the directory grew by about 250 MB for each checkout that
# built into it, from 770 MB for the first. It can be removed at any time
# that no build is running; everything is then compiled once more. And
# cargo goes by the times of files, here as in a target directory: sources
# put at the path of an earlier checkout with older times than its build
# (a copy that keeps times) are not compiled again.
#
# PSIBASE_CARGO_BUILD_DIR says which directory, and this is the one place
# that says what a value means:
#   not set, or OFF   none: all of it is in each build directory
#   a full path       that directory. The services' builds are given
#                     <directory>/rust-services, and nothing else of the
#                     build is given it.
# After this file the variable is OFF or the directory.
set(PSIBASE_CARGO_BUILD_DIR "" CACHE PATH
    "The directory where cargo keeps what the Rust builds of the system services compile, \
for every build directory of the machine. Not set: none, each build directory keeps its own")
if("${PSIBASE_CARGO_BUILD_DIR}" STREQUAL "" OR "${PSIBASE_CARGO_BUILD_DIR}" STREQUAL "OFF")
    set(PSIBASE_CARGO_BUILD_DIR OFF)
else()
    # (a path that is not full, cmake has made full by now, from the
    # directory it was started in: what gets here is a word like NO)
    if(NOT IS_ABSOLUTE "${PSIBASE_CARGO_BUILD_DIR}")
        message(FATAL_ERROR
            "PSIBASE_CARGO_BUILD_DIR=${PSIBASE_CARGO_BUILD_DIR} is neither a directory nor "
            "OFF. Pass a directory by its full path, or OFF: each build directory then keeps "
            "what cargo compiles in itself.")
    endif()
    get_filename_component(PSIBASE_CARGO_BUILD_DIR "${PSIBASE_CARGO_BUILD_DIR}" ABSOLUTE)
    # cargo makes the directory, locks it and writes into it: it is a
    # directory for this alone, never the top of the file system and never
    # the home directory itself.
    get_filename_component(cargo_build_real "${PSIBASE_CARGO_BUILD_DIR}" REALPATH)
    set(cargo_build_home)
    if(IS_ABSOLUTE "$ENV{HOME}")
        get_filename_component(cargo_build_home "$ENV{HOME}" REALPATH)
    endif()
    if("${cargo_build_real}" STREQUAL "/" OR "${cargo_build_real}" STREQUAL "${cargo_build_home}")
        message(FATAL_ERROR
            "PSIBASE_CARGO_BUILD_DIR=${PSIBASE_CARGO_BUILD_DIR} is the top of the file system "
            "or the home directory. Pass a directory that is for cargo's builds alone.")
    endif()
    message(STATUS
        "What the Rust builds of the system services compile is kept in "
        "${PSIBASE_CARGO_BUILD_DIR}/rust-services")
endif()

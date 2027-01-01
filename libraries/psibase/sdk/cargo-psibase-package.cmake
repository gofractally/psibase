# The build step of cargo_psibase_package (pack_service.cmake):
#
#   cmake -DPARAMS=<file> -P cargo-psibase-package.cmake
#
# <file> sets CARGO_PSIBASE, TESTER, MANIFEST, TARGET_DIR, PACKAGE, OUTPUT, STAMP,
# DEPFILE, DEPFILE_TARGET, CRATES, DATA and WITHOUT_MACHINE_PATHS (a command to
# run it through, or nothing). Runs `cargo-psibase package`
# and copies the package it leaves in the target directory (PACKAGE) to
# OUTPUT, if it differs. The copy is made here, in the same step, because
# the target directory is not this step's alone: `cargo-psibase test`
# (the rs-test-* tests) builds and packs into it too, and what a test run
# left there must not be taken for the package.
#
# Then writes for ninja (DEPFILE) what the run read that could not be
# listed before it:
#
# - what rustc read, from cargo's dep-info files of the package's crates
#   (a file a source includes from outside its crate's directory is only
#   known there);
# - every file and directory under the package's data sources (a page's
#   dist/ does not exist before the page is built, and its file names
#   change from build to build; a directory's time changes when a file is
#   added to it or removed).
include(${PARAMS})

execute_process(
    COMMAND ${WITHOUT_MACHINE_PATHS} ${CARGO_PSIBASE} package --manifest-path ${MANIFEST} --target-dir ${TARGET_DIR} --psitest ${TESTER}
    COMMAND_ERROR_IS_FATAL ANY
)
file(COPY_FILE ${PACKAGE} ${OUTPUT} ONLY_IF_DIFFERENT)

# A build script's output is in the target directory and is listed with
# the sources. It is made by the run, not read from outside it.
string(REGEX REPLACE "([][+.*()^$?|\\\\])" "\\\\\\1" target-dir-regex "${TARGET_DIR}")

set(deps "")
foreach(crate IN LISTS CRATES)
    string(REPLACE "-" "_" crate "${crate}")
    foreach(triple wasm32-wasip1 wasm32-unknown-unknown)
        foreach(name ${crate} lib${crate})
            set(dep-info ${TARGET_DIR}/${triple}/release/${name}.d)
            if(EXISTS ${dep-info})
                # `<artifact>: <source> <source> ...`, already escaped as
                # make and ninja read it.
                file(READ ${dep-info} text)
                string(REGEX REPLACE "(^|\n)[^\n]*\\.[a-z]+: " "\\1" text "${text}")
                string(REPLACE "\n" " " text "${text}")
                string(REGEX REPLACE "(^| )${target-dir-regex}/[^ ]*" "" text "${text}")
                string(APPEND deps " \\\n ${text}")
            endif()
        endforeach()
    endforeach()
endforeach()
foreach(data IN LISTS DATA)
    set(entries "")
    if(IS_DIRECTORY ${data})
        file(GLOB_RECURSE entries LIST_DIRECTORIES true ${data}/*)
    endif()
    foreach(entry IN ITEMS ${data} ${entries})
        string(REPLACE " " "\\ " entry "${entry}")
        string(APPEND deps " \\\n ${entry}")
    endforeach()
endforeach()
file(WRITE ${DEPFILE} "${DEPFILE_TARGET}:${deps}\n")
file(TOUCH ${STAMP})

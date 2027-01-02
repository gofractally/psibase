enable_testing()

# The C++ node and the Rust node build against the same psitri and the same
# wasm engine revision (gofractally/psibase#2389).
#
# The engine's revision on the C++ side is read from psizam's sources, which
# only a build of the C++ node fetches (external/psizam-core.cmake). Without
# PSIBASE_BUILD_CPP_NODE a source tree that never fetched them has nothing to
# read: the entry then compares psitri, says that the engine was not checked
# and reads as SKIPPED (exit code 77), never as passed. Where the sources are
# there they are read, whatever this build builds. (gofractally/psibase#3667.)
find_package(Python3 REQUIRED COMPONENTS Interpreter)
set(pins_agree_args)
if(NOT PSIBASE_BUILD_CPP_NODE)
    list(APPEND pins_agree_args --engine-sources-optional)
endif()
add_test(
    NAME pins-agree
    COMMAND ${Python3_EXECUTABLE} ${CMAKE_SOURCE_DIR}/cmake/dependencies/check-pins.py ${pins_agree_args} ${CMAKE_SOURCE_DIR}
)
set_tests_properties(pins-agree PROPERTIES LABELS rust-node SKIP_RETURN_CODE 77)

# A collision can silently dispatch another table's state deltas to the
# wrong validator. Check the two registries before compiling either node.
set(native_table_check ${CMAKE_SOURCE_DIR}/tools/check-native-tables.py)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
    ${native_table_check}
    ${CMAKE_SOURCE_DIR}/rust/psibase/src/native_tables.rs
    ${CMAKE_SOURCE_DIR}/libraries/psibase/common/include/psibase/nativeTables.hpp
)
execute_process(
    COMMAND ${Python3_EXECUTABLE} -I ${native_table_check} ${CMAKE_SOURCE_DIR}
    COMMAND_ERROR_IS_FATAL ANY
)
add_test(
    NAME native-tables-agree
    COMMAND ${Python3_EXECUTABLE} -I ${native_table_check} ${CMAKE_SOURCE_DIR}
)
set_tests_properties(native-tables-agree PROPERTIES LABELS rust-node)

add_test(
    NAME rs-test-psibase-macros
    COMMAND ${PSIBASE_CARGO_PSIBASE} test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/test_psibase_macros/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} --psitest=${PSIBASE_TESTER_EXECUTABLE}
)

add_test(
    NAME rs-subjective-test
    COMMAND ${PSIBASE_CARGO_PSIBASE} test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/test_subjective/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} --psitest=${PSIBASE_TESTER_EXECUTABLE}
)

add_test(
    NAME rs-test-contract
    COMMAND ${PSIBASE_CARGO_PSIBASE} test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/test_contract/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} --psitest=${PSIBASE_TESTER_EXECUTABLE}
)

add_test(
    NAME rs-test-contract-2
    COMMAND ${PSIBASE_CARGO_PSIBASE} test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/test_contract_2/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} --psitest=${PSIBASE_TESTER_EXECUTABLE}
)

add_test(
    NAME rs-test-package
    COMMAND ${PSIBASE_CARGO_PSIBASE} test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/test_package/service/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} --psitest=${PSIBASE_TESTER_EXECUTABLE}
)

add_test(
    NAME rs-test-panic
    COMMAND ${PSIBASE_CARGO_PSIBASE} test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/test_panic/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} --psitest=${PSIBASE_TESTER_EXECUTABLE}
)

# One style for the tree's Rust (rustfmt.toml at the root). Fails when a file
# is not formatted and names it; needs no build. The script says what it
# covers and what it leaves alone; `--write` formats.
add_test(
    NAME rs-test-fmt
    COMMAND ${CMAKE_SOURCE_DIR}/tools/check-rustfmt.sh
)
# Exit 3 is "rustfmt is not installed here": shown as skipped, never as passed.
set_tests_properties(rs-test-fmt PROPERTIES TIMEOUT 300 SKIP_RETURN_CODE 3)

# Every member of the old-style plugins' workspace (packages/Cargo.toml) is
# in the `exclude` list of each workspace above it (packages/system,
# packages/user). Without its line, cargo started from a plugin's own
# manifest takes the nearer workspace for its root and fails; the build
# starts from packages/Cargo.toml and never notices. Reads manifests only;
# needs no build.
add_test(
    NAME plugin-workspace-excludes
    COMMAND python3 -I ${CMAKE_SOURCE_DIR}/tools/check-plugin-workspace-excludes.py ${CMAKE_SOURCE_DIR}
)
# Exit 3 is "this Python has no tomllib": shown as skipped, never as passed.
set_tests_properties(plugin-workspace-excludes PROPERTIES TIMEOUT 60 SKIP_RETURN_CODE 3)

# Every client plugin the build's packages ship imports `psi.send`: none was
# built with the runtime's test host (a workspace-hack crate can turn that
# feature on for every plugin without any crate asking for it).
add_test(
    NAME rs-test-client-plugin-imports
    COMMAND python3 ${CMAKE_SOURCE_DIR}/tools/check-client-plugin-imports.py ${CMAKE_BINARY_DIR}/share/psibase/packages
)
set_tests_properties(rs-test-client-plugin-imports PROPERTIES TIMEOUT 300)

# Every account a package runs a service on, exports, or names `x-...` has a
# coded number, not a hashed one: a hashed number has a second spelling that
# is cheap to find, and the first spelling registered holds the number.
add_test(
    NAME privileged-accounts-coded
    COMMAND python3 -I ${CMAKE_SOURCE_DIR}/tools/check-privileged-accounts-coded.py ${CMAKE_BINARY_DIR}/share/psibase/packages
)
set_tests_properties(privileged-accounts-coded PROPERTIES TIMEOUT 60)

# The vectors that the tests of every language only READ are what the
# programs beside them write: nobody edited a vectors file by hand, and
# nobody changed a program without writing its file again. Each program is
# hashlib and integers, shares no code with what it tests, and checks itself
# against published values first. Reads two files; needs no build.
add_test(
    NAME secret-text-vectors-current
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/libraries/psibase/common/tests/secret-text-vectors.py --check
)
add_test(
    NAME wif-vectors-current
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/libraries/psibase/common/tests/wif-vectors.py --check
)
set_tests_properties(secret-text-vectors-current wif-vectors-current PROPERTIES TIMEOUT 60)

# The client-state compliance audit (tools/client-state/README.md): every
# client plugin of the build's packages, held to the checks of the pattern.
# It reads built artefacts only (the .psi files of the packages directory
# that this build declares, which the root CMakeLists.txt lists in
# declared-packages.txt, and what a package's own chain test wrote under
# client-state/), so it needs the packages built, as every test of a build
# does; it builds nothing and takes about a second. A .psi of the directory
# that this build does not declare is not read and fails the entry: the
# file of a package that left the tree, which cmake/RetiredPackages.cmake
# removes at a configure once the package is in its list. A package's site
# files are brotli-compressed: with no `brotli` program the checks that
# read a plugin's wasm are shown as not run, never as passed.
# -unit is the tool's own tests, on made-up artefacts: it needs no build.
find_program(PSIBASE_BROTLI brotli)
set(CLIENT_STATE_AUDIT_BROTLI)
if(PSIBASE_BROTLI)
    set(CLIENT_STATE_AUDIT_BROTLI --brotli ${PSIBASE_BROTLI})
endif()
add_test(
    NAME client-state-audit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/client-state-audit ${CMAKE_BINARY_DIR} --declared ${CMAKE_BINARY_DIR}/declared-packages.txt ${CLIENT_STATE_AUDIT_BROTLI}
)
add_test(
    NAME client-state-audit-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/client-state/test/test_audit.py
)
set_tests_properties(client-state-audit client-state-audit-unit PROPERTIES TIMEOUT 300)

# The direct-GraphQL check (tools/direct-graphql/README.md): queries go
# through client plugins, and what the sources still hold of a page that
# asks `/graphql` itself, of a plugin that sends GraphQL text and of a
# host's door for a plugin's read is held to the list beside the check: a
# file has exactly the count its line says, and a file without a line has
# none. The list's totals are the numbers of CEILING in the check, so no
# group's total goes up unless the check changes. This entry gives the
# check no older list: a place out of one file and a new one in another
# file of the same group passes here, and only --base refuses that (the
# README's "Only shrink"). It reads source text (in a git checkout, the
# tracked files), so it needs no build; it does not follow a value or a
# call, and its README says what that leaves unseen.
# -unit is the check's own tests, on small source trees it makes.
add_test(
    NAME direct-graphql-check
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-direct-graphql.py ${CMAKE_SOURCE_DIR}
)
add_test(
    NAME direct-graphql-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/direct-graphql/test_check.py
)
set_tests_properties(direct-graphql-check direct-graphql-unit PROPERTIES TIMEOUT 300)

# No PSIBASE_SUBJECTIVE_TX body sends on a socket: a body runs again when
# its socket changes cannot be applied, and a send is not undone
# (gofractally/psibase#2276, #2560). It reads the sources, so it needs no
# build; it does not see a send made by something the body calls.
# -unit is the reader's own cases.
add_test(
    NAME section-bodies-do-not-send
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-section-sends.py ${CMAKE_SOURCE_DIR}/packages ${CMAKE_SOURCE_DIR}/libraries
)
add_test(
    NAME section-bodies-do-not-send-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-section-sends.py --self-test
)
set_tests_properties(section-bodies-do-not-send section-bodies-do-not-send-unit PROPERTIES TIMEOUT 300)

# No tracked file holds a path under a person's home folder (/Users/<name>/,
# /home/<name>/): by pattern, never by a name (gofractally/psibase#3122). The
# script lists what it allows and what it leaves alone. Reads the tracked
# files, so it needs no build. -unit is the pattern's own cases.
add_test(
    NAME no-home-paths
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-no-home-paths.py ${CMAKE_SOURCE_DIR}
)
add_test(
    NAME no-home-paths-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-no-home-paths.py --self-test
)
# Exit 3 is "not a git checkout": shown as skipped, never as passed.
set_tests_properties(no-home-paths no-home-paths-unit PROPERTIES TIMEOUT 120 SKIP_RETURN_CODE 3)

# No module of the build's packages holds such a path either
# (gofractally/psibase#3752): a package publishes its modules, and a compiler
# writes the machine's folders into what it builds unless the build renames
# them (tools/without-machine-paths.sh). The script says what it looks at
# and the three paths it lets through. It reads the packages this build
# declares (declared-packages.txt, as client-state-audit does), so it needs
# them built; it builds nothing. A packed member is read with the `brotli`
# program or with Node: with neither the entry fails, and is never skipped.
# -unit is the rule's own cases, on modules and packages made in memory.
find_program(PSIBASE_NODE node)
set(BUILT_MODULE_PATHS_READERS ${CLIENT_STATE_AUDIT_BROTLI})
if(PSIBASE_NODE)
    list(APPEND BUILT_MODULE_PATHS_READERS --node ${PSIBASE_NODE})
endif()
add_test(
    NAME built-modules-hold-no-home-path
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-built-module-paths.py ${CMAKE_BINARY_DIR}/share/psibase/packages --declared ${CMAKE_BINARY_DIR}/declared-packages.txt ${BUILT_MODULE_PATHS_READERS}
)
add_test(
    NAME built-modules-hold-no-home-path-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-built-module-paths.py --self-test
)
set_tests_properties(built-modules-hold-no-home-path built-modules-hold-no-home-path-unit PROPERTIES TIMEOUT 300)

# A claim names its code by the whole hash, and no file names code by a
# shorter name unseen (gofractally/psibase#3275). The script holds the
# patterns and the list of the files that still hold one, each with its
# keeper, the step that mends it and its kind: a file that is not listed
# fails, and so does a listed file that holds none any more. Reads the
# tracked files, so it needs no build. -unit is the patterns' and the
# list's own cases.
add_test(
    NAME code-is-named-by-its-hash
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-code-by-hash.py ${CMAKE_SOURCE_DIR}
)
add_test(
    NAME code-is-named-by-its-hash-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-code-by-hash.py --self-test
)
# Exit 3 is "not a git checkout": shown as skipped, never as passed.
set_tests_properties(code-is-named-by-its-hash code-is-named-by-its-hash-unit PROPERTIES TIMEOUT 120 SKIP_RETURN_CODE 3)

# The SDK is a part of the library rust/psibase, named by compile switches
# (the head of rust/psibase/src/lib.rs): `--cfg psibase_sdk` leaves in what
# a service or a plugin links, and `--cfg psibase_sdk_tester` with it adds
# the chain a service's tests run on. rust/psibase/sdk/guest.txt is the
# statement of both, one line a module, and this holds the marks in the two
# top files to that list: a module joins or leaves only where its line says
# so, and the switches are named nowhere below those two files. It also
# prints each part's digest, the name a network that pins this tree can
# compare in place of the commit. Reads the sources, so it needs no build;
# the proof by the compiler is the same script with --compile, which is not
# run from here. -unit is the rules' own cases on trees it makes.
add_test(
    NAME guest-sdk-is-as-listed
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-guest-sdk.py ${CMAKE_SOURCE_DIR}
)
add_test(
    NAME guest-sdk-is-as-listed-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-guest-sdk.py --self-test
)
set_tests_properties(guest-sdk-is-as-listed guest-sdk-is-as-listed-unit PROPERTIES TIMEOUT 120)

# No service takes a request's session as it comes: every read of one
# (RTransact getSession, getUser, lookupSession, getBoundSession) in a
# service's source is passed through sessionUser or asks sessionSpeaks (or
# their two twins for a host of the node's own services), is of a token
# alone, or is a place the script names with its reason
# (gofractally/psibase#3386). Reads the tracked
# files, so it needs no build, and it needs git: where the sources are no git
# checkout it FAILS and says so (nothing is checked there, and a check that
# was skipped reads as one that passed). -unit is the rules' own cases, and
# the check run on small checkouts it makes in a temporary folder and removes
# again.
add_test(
    NAME session-readers
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-session-readers.py ${CMAKE_SOURCE_DIR}
)
add_test(
    NAME session-readers-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-session-readers.py --self-test
)
set_tests_properties(session-readers session-readers-unit PROPERTIES TIMEOUT 120)

# No Rust source outside the library and the node names the node's calls
# that give or close a database handle, or the library's ways to a bare one,
# as code or as a link_name: a handle is opened through the library's
# KvHandle, which closes it when it is dropped (gofractally/psibase#2725;
# the names and the folders left out are in the script). Nor does one name
# `callFrame` as code: a service asks its library for the frame of a call
# (psibase_service::call_frame), not `transact` itself. Reads the tracked
# sources, so it needs no build. -unit is the reader's own cases.
add_test(
    NAME service-handles-close
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-service-handles.py ${CMAKE_SOURCE_DIR}
)
add_test(
    NAME service-handles-close-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-service-handles.py --self-test
)
# Exit 3 is "not a git checkout": shown as skipped, never as passed.
set_tests_properties(service-handles-close service-handles-close-unit PROPERTIES TIMEOUT 120 SKIP_RETURN_CODE 3)

# A vector file that a program writes is what that program writes
# (gofractally/psibase#3374): each maker in the script's table is run into
# a folder of its own under the build tree, removed after the run, and what
# it wrote is compared with the file in the source tree, byte for byte. A
# hand edit of such a file fails here, whether or not the nodes agree with
# it. It needs no build. -unit is the comparison's own cases.
add_test(
    NAME vector-files-are-their-makers
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-vector-makers.py ${CMAKE_SOURCE_DIR} ${CMAKE_BINARY_DIR}/vector-makers
)
add_test(
    NAME vector-files-are-their-makers-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/check-vector-makers.py --self-test
)
set_tests_properties(vector-files-are-their-makers vector-files-are-their-makers-unit PROPERTIES TIMEOUT 120)

# The entering page's script (`/common/enter.js`, a string in
# packages/user/CommonApi/src/CommonApi.cpp), run as it is served in a
# stand-in for the browser: an app's own fragment survives the round by the
# sign-in page. No build is needed. (Named as the landing set's tests are,
# so that it runs with them.)
find_program(ENTER_PAGE_TEST_NODE node)
if(ENTER_PAGE_TEST_NODE)
    add_test(
        NAME t-CommonApi-enter-page-test
        COMMAND ${ENTER_PAGE_TEST_NODE} --test ${CMAKE_SOURCE_DIR}/packages/user/CommonApi/test/enter-page.test.mjs
    )
    set_tests_properties(t-CommonApi-enter-page-test PROPERTIES TIMEOUT 300)

    # What a page's build counts among its sources (packages/if-build-needed.mjs),
    # on a made-up tree: a page that takes PSIO's TypeScript by path is built
    # again when the pin of external/psio moves, and a page whose build
    # compiles Rust when a library its crate links by path changes; what a
    # build writes (a folder named as an output, a *.tsbuildinfo file, the
    # bindings a tool generates for a crate) builds nothing. No build is
    # needed.
    add_test(
        NAME page-build-inputs-unit
        COMMAND ${ENTER_PAGE_TEST_NODE} --test ${CMAKE_SOURCE_DIR}/packages/if-build-needed.test.mjs
    )
    set_tests_properties(page-build-inputs-unit PROPERTIES TIMEOUT 300)
endif()

# The tests of tools/schema-docs (the documents of every service's existing
# interface, from its declared schemas: tools/schema-docs/README.md), on a
# made-up package: no build is needed.
add_test(
    NAME schema-docs-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/schema-docs/test/test_schema_docs.py
)
set_tests_properties(schema-docs-unit PROPERTIES TIMEOUT 300)

# The Rust builds of the system services share one target folder and run
# one at a time (gofractally/psibase#3523): the second builds its own crate
# and not, once more, the 240 crates all of them use. And the packages
# `cargo-psibase package` builds into one target folder are packed one at
# a time, in a pool of that folder: started all at once, each would hold
# one of ninja's places while it waits for cargo's lock on the folder.
# tools/build-time/check-rust-services.py says what is held to. It reads
# the build.ninja of the configured build and builds nothing, so the entry
# is there for a build made with ninja. -unit is the rules' own cases, on
# text made up there: no build is needed.
if(CMAKE_GENERATOR STREQUAL "Ninja")
    add_test(
        NAME rust-services-one-target-folder
        COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/check-rust-services.py
                ${CMAKE_BINARY_DIR}
    )
    set_tests_properties(rust-services-one-target-folder PROPERTIES TIMEOUT 300)
endif()
add_test(
    NAME rust-services-one-target-folder-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/check-rust-services.py
            --self-test
)
set_tests_properties(rust-services-one-target-folder-unit PROPERTIES TIMEOUT 300)

# The tests of tools/build-time/set-members.py (one line for every file in
# every package of a folder, so that the packages of two builds are compared
# with `diff`: the judge of a change to the build that must not change what
# is shipped), on made-up packages in a temporary folder the test removes:
# no build is needed.
add_test(
    NAME set-members-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/test/test_set_members.py
)
set_tests_properties(set-members-unit PROPERTIES TIMEOUT 300)

# What only the tests need is built when a test is run and not by the
# default build (gofractally/psibase#3523): the C++ test programs, the test
# services with their schema generators, and the test packages. The target
# wasm-tests (the top CMakeLists.txt) builds them all. This entry builds
# that target, and an entry that reads any of them requires the fixture
# wasm-tests: `ctest` still runs every test with nothing built by hand, and
# `ctest -R <one such entry>` builds the target first. Where the target is
# built the entry finds nothing to do.
# The number of jobs is the one the build is asked for
# (CMAKE_BUILD_PARALLEL_LEVEL in ctest's environment), else the build
# tool's own. It runs alone (RUN_SERIAL): it is a build in the build
# directory, as rust-node-build-cpp-tester and the
# n-psibase-does-not-compile entries are, and two of those at once write
# the same files.
# The wasm project's own test file (`ctest` in <build>/wasm) has no such
# entry: the target wasm-test of the build builds the tests first.
add_test(
    NAME build-wasm-tests
    COMMAND ${CMAKE_COMMAND} --build ${CMAKE_BINARY_DIR} --target wasm-tests
)
set_tests_properties(build-wasm-tests PROPERTIES
    FIXTURES_SETUP wasm-tests
    RUN_SERIAL TRUE
    TIMEOUT 7200
)

# The Rust node's own crate tests (rust-node-crates, below) run no test
# program. Of what only the tests need they read two things by name, the
# test package WSEcho and MarkedOutletWriter.wasm, and for those alone the
# whole of wasm-tests is not built: the target wasm-node-tests builds the
# two, this entry builds that target, and it is the setup of a fixture of
# its own. An entry requires one of the two fixtures, never both.
# It is a build in the build directory, as build-wasm-tests is: alone
# (RUN_SERIAL), with the jobs the build is asked for. Where the default
# build is done it has the two services to compile; the time allowed is
# for a build directory in which it is not.
add_test(
    NAME build-wasm-node-tests
    COMMAND ${CMAKE_COMMAND} --build ${CMAKE_BINARY_DIR} --target wasm-node-tests
)
set_tests_properties(build-wasm-node-tests PROPERTIES
    FIXTURES_SETUP wasm-node-tests
    RUN_SERIAL TRUE
    TIMEOUT 3600
)

# The default build builds nothing of the tests, and an entry that runs a
# test program requires the fixture (tools/build-time/check-default-build.py
# says what is held to). The configured build is asked with
# `ninja -t inputs`, `ninja -t query` and `ctest --show-only` (the lists
# are the same from ninja 1.11 as from a later one): nothing is built, and
# the first build has to have configured the wasm project. Only ninja can be
# asked, so the entry is there for a build made with it. -unit is the
# rules' own cases, on lists made up there: no build is needed.
if(CMAKE_GENERATOR STREQUAL "Ninja")
    add_test(
        NAME default-build-has-no-tests
        COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/check-default-build.py
                ${CMAKE_BINARY_DIR} --ninja ${CMAKE_MAKE_PROGRAM} --ctest ${CMAKE_CTEST_COMMAND}
    )
    set_tests_properties(default-build-has-no-tests PROPERTIES TIMEOUT 300)
endif()
add_test(
    NAME default-build-has-no-tests-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/check-default-build.py
            --self-test
)
set_tests_properties(default-build-has-no-tests-unit PROPERTIES TIMEOUT 300)

# A build packs one form of each service that is written in C++ and in
# Rust, and compiles no other (gofractally/psibase#3523). The list of those
# services and the option of each is cmake/ServiceForms.cmake;
# tools/build-time/check-service-forms.py says what a configured build is
# held to. It reads the list and the options this build folder holds and
# asks the build as the entry above does: nothing is built, the first build
# has to have configured the wasm project, and only ninja can be asked.
# -unit is the rules' own cases, on a build made up there. -option is the
# option itself, on a made-up project that includes the list: what the
# defaults are, that a refused form, a form the list says is not built or
# a value that is no form stops a configure, and where the target of a C++
# form is put. It configures in a temporary folder and compiles nothing.
if(CMAKE_GENERATOR STREQUAL "Ninja")
    add_test(
        NAME one-form-per-service
        COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/check-service-forms.py
                ${CMAKE_BINARY_DIR} --ninja ${CMAKE_MAKE_PROGRAM}
    )
    set_tests_properties(one-form-per-service PROPERTIES TIMEOUT 300)
endif()
add_test(
    NAME one-form-per-service-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/check-service-forms.py
            --self-test
)
set_tests_properties(one-form-per-service-unit PROPERTIES TIMEOUT 300)
add_test(
    NAME one-form-per-service-option
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/test/test_service_forms.py
            --cmake ${CMAKE_COMMAND} --generator ${CMAKE_GENERATOR}
)
set_tests_properties(one-form-per-service-option PROPERTIES TIMEOUT 300)

# A second build with nothing changed starts no step for a reason of its
# own (tools/build-time/check-second-build.py says what is held to, and
# which sub-builds are asked at every build and why). The build that was
# just made is asked with `ninja -n -d explain`: nothing is built. It is
# for a tree as a build left it, so it runs alone and before a source is
# changed. Only ninja can be asked, so the entry is there for a build made
# with it. -unit is the rules' own cases, on output made up there: no build
# is needed.
if(CMAKE_GENERATOR STREQUAL "Ninja")
    add_test(
        NAME second-build-does-nothing
        COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/check-second-build.py
                ${CMAKE_BINARY_DIR} --ninja ${CMAKE_MAKE_PROGRAM}
    )
    set_tests_properties(second-build-does-nothing PROPERTIES RUN_SERIAL TRUE TIMEOUT 300)
endif()
add_test(
    NAME second-build-does-nothing-unit
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/tools/build-time/check-second-build.py
            --self-test
)
set_tests_properties(second-build-does-nothing-unit PROPERTIES TIMEOUT 300)

# The directory the wasm libraries are kept in for every build directory of
# a machine (PSIBASE_WASM_DEPS_DIR, cmake/WasmDeps.cmake): which directory
# it is for each value and environment; that two build directories
# configured at once build a library once; that what a run that was cut
# short or a build that failed left is made again, and a failed build stops
# CMake; that half an archive is never taken; and the jobs of a build
# (PSIBASE_WASM_DEPS_JOBS). A cmake script with a made-up library
# (tests/cmake/wasm-deps/run.cmake): no compiler, no network, no build is
# needed. What it makes is in a directory of its own in the build
# directory, which it removes when every check passes.
add_test(
    NAME wasm-deps-directory
    COMMAND ${CMAKE_COMMAND} -DWORK=${CMAKE_BINARY_DIR}
            -P ${CMAKE_SOURCE_DIR}/tests/cmake/wasm-deps/run.cmake
)
set_tests_properties(wasm-deps-directory PROPERTIES TIMEOUT 300)

# The directory cargo keeps what the Rust builds of the system services
# compile in, for every build directory of a machine
# (PSIBASE_CARGO_BUILD_DIR, cmake/CargoBuildDir.cmake): what each value
# means, and which are refused. A cmake script
# (tests/cmake/cargo-build-dir/run.cmake): no cargo runs and nothing is
# written. That the services' builds are given the directory is held by
# rust-services-one-target-folder above.
add_test(
    NAME cargo-build-directory
    COMMAND ${CMAKE_COMMAND} -P ${CMAKE_SOURCE_DIR}/tests/cmake/cargo-build-dir/run.cmake
)
set_tests_properties(cargo-build-directory PROPERTIES TIMEOUT 300)

# The build step that prepares a page's queries (web-apps.cmake,
# psibase_page_queries), on its example (tools/page-queries-example).
# t-page-queries-example-test: the example page's `tsc` (the generated types
# refuse what src/types.ts marks) and its tests, which hold the generated
# module to a request and an answer Rust wrote. It needs the build (the
# generated module, the run time). rs-test-page-queries-example: the
# example's schema files and recorded bytes are its service's own.
add_test(
    NAME t-page-queries-example-test
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn test
    WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}/tools/page-queries-example/ui
)
add_test(
    NAME rs-test-page-queries-example
    COMMAND cargo test --locked --manifest-path ${CMAKE_SOURCE_DIR}/tools/page-queries-example/service/Cargo.toml --target-dir ${CMAKE_BINARY_DIR}/page-queries-example-target
)
set_tests_properties(t-page-queries-example-test rs-test-page-queries-example PROPERTIES TIMEOUT 600)

# The build step that prepares the queries of a page of plain JavaScript files
# (web-apps.cmake, psibase_plain_page_queries), on its own query
# (tools/plain-page-queries-selftest). It needs the build (the targets
# PlainPageQueriesSelftest and PlainPageQueriesSelftestDist: one writes
# into the build directory, the other into a git-ignored dist directory of
# the source tree). The test imports queries.js and pql-runtime.js from each
# output directory as a page does, and is red when an export or a file is
# missing, or when one of the three files names a module other than by a
# relative path. plain-page-queries-out-rule: where the step may write, on
# paths of this tree; no build is needed.
if(ENTER_PAGE_TEST_NODE)
    add_test(
        NAME plain-page-queries-selftest
        COMMAND ${ENTER_PAGE_TEST_NODE} ${CMAKE_SOURCE_DIR}/tools/plain-page-queries-selftest/selftest.mjs
            ${CMAKE_BINARY_DIR}/plain-page-queries-selftest
            ${CMAKE_SOURCE_DIR}/tools/plain-page-queries-selftest/dist
    )
    set_tests_properties(plain-page-queries-selftest PROPERTIES TIMEOUT 300)
endif()
add_test(
    NAME plain-page-queries-out-rule
    COMMAND ${CMAKE_COMMAND} -DSOURCE_DIR=${CMAKE_SOURCE_DIR} -DBUILD_DIR=${CMAKE_BINARY_DIR}
        -P ${CMAKE_SOURCE_DIR}/tools/plain-page-queries-selftest/out-rule.cmake
)
set_tests_properties(plain-page-queries-out-rule PROPERTIES TIMEOUT 300)

# A package's bytes must not depend on when it was packed: a package is named
# by the IPFS handle of its file, and the index states it
# (gofractally/psibase#2563). The packer of the packages CMake makes
# (libraries/psibase/sdk/pack_psi.py), run twice on the same files staged at
# different times, in different orders and with different modes, must give
# the same bytes, with every entry by the one rule stated there.
# -unit packs a made-up package and needs no build. -package packs a package
# of the build again from its staging directory, and requires the build's own
# file to be those bytes too.
set(pack_psi_test ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/libraries/psibase/sdk/test/test_pack_psi.py)
set(pack_psi ${Python3_EXECUTABLE} -I ${CMAKE_SOURCE_DIR}/libraries/psibase/sdk/pack_psi.py)
add_test(
    NAME pack-psi-unit
    COMMAND ${pack_psi_test} -- ${pack_psi}
)
add_test(
    NAME pack-psi-package
    COMMAND ${pack_psi_test}
        --staging $<TARGET_PROPERTY:AuthAny,PSIBASE_PACKAGE_STAGING>
        --built $<TARGET_PROPERTY:AuthAny,PSIBASE_PACKAGE_FILE>
        --contents $<TARGET_PROPERTY:AuthAny,PSIBASE_PACKAGE_CONTENTS>
        -- ${pack_psi}
    COMMAND_EXPAND_LISTS
)
set_tests_properties(pack-psi-unit pack-psi-package PROPERTIES TIMEOUT 300)

# The chosen tester (PSIBASE_TESTER, the top CMakeLists.txt) and what it needs
# to find the build's packages.
set_tests_properties(rs-test-psibase-macros rs-subjective-test rs-test-contract rs-test-contract-2
    rs-test-package rs-test-panic PROPERTIES ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT}")

# A Rust service is the same module, byte for byte, wherever the source tree
# is (gofractally/psibase#2518): the Rust sources are copied into two
# directories of different length and depth and three services are built in
# each from nothing (a service and its query service from packages/user, and
# test_reproducible, whose graph holds one crate in two versions). The script
# says what it covers and what it does not.
add_test(
    NAME rs-reproducible-wasm
    COMMAND ${CMAKE_CURRENT_SOURCE_DIR}/cargo-psibase/tests/reproducible-wasm.sh ${CMAKE_SOURCE_DIR} ${PSIBASE_CARGO_PSIBASE} ${PSIBASE_TESTER_EXECUTABLE} ${CMAKE_BINARY_DIR}/reproducible-wasm
)
# Its own label, so that it can be chosen or left out by `-L` / `-LE`; the
# landing run chooses tests by name ('^rs-test-|^rs-tests$' among others)
# and this name is in none of its patterns: it builds a tenth of the user
# workspace twice.
set_tests_properties(rs-reproducible-wasm PROPERTIES TIMEOUT 1800 LABELS reproducible)

add_test(
    NAME rs-psif-build
    COMMAND cargo build -r --bin psif --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}
)
add_test(
    NAME rs-psif-section
    COMMAND ${Python3_EXECUTABLE} -I ${CMAKE_CURRENT_SOURCE_DIR}/cargo-psibase/tests/psif-section.py ${CMAKE_SOURCE_DIR} ${PSIBASE_CARGO_PSIBASE} ${PSIBASE_TESTER_EXECUTABLE} ${CMAKE_CURRENT_BINARY_DIR}/release/psif ${CMAKE_BINARY_DIR}/psif-section
)
set_tests_properties(rs-psif-build PROPERTIES TIMEOUT 1800 LABELS psif FIXTURES_SETUP rs-psif-tool)
set_tests_properties(rs-psif-section PROPERTIES TIMEOUT 1800 LABELS psif FIXTURES_REQUIRED rs-psif-tool)

# The PKCS #11 signer test in the psibase crate needs a token; it uses SoftHSM
# when that is installed and skips itself otherwise. These are the cache
# variables the psinode tests use, so -DLIBSOFTHSM2=... applies to both.
find_library(LIBSOFTHSM2 libsofthsm2.so PATH_SUFFIXES softhsm)
find_program(SOFTHSM2_UTIL softhsm2-util)
set(rs_tests_softhsm)
if(LIBSOFTHSM2 AND SOFTHSM2_UTIL)
    set(rs_tests_softhsm PSIBASE_TEST_SOFTHSM2=${LIBSOFTHSM2} PSIBASE_TEST_SOFTHSM2_UTIL=${SOFTHSM2_UTIL})
endif()
# `burst-transfer` is named here because nothing else compiles it: the
# build names its programs one by one and this is none of them, and its
# test stopped compiling unseen when the checker id became 32 bytes.
add_test(
    NAME rs-tests
    COMMAND env PSIBASE_DATADIR=${CMAKE_BINARY_DIR}/share/psibase ${rs_tests_softhsm} cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} -p psibase -p psibase_checker_list -p psibase-cli -p cargo-psibase -p psif -p psibase-macros-lib -p psibase-macros-derive -p psibase_plugin -p burst-transfer
)

# The terminal's own tests (psicl: its driver, vault process, hand-over, views' host) and the crates the keys
# and names come from: the vault module, the app keys, the account names, the reserved names, the load tool.
# NONE of these had an entry: `rs-tests` names six crates and not these, so the gate knew the terminal and the
# key code by the drivers (tools/landing/psicl-drivers.sh) and the walks alone. In the same target folder as `rs-tests`.
# psicl's tests/vault_peer.rs runs the real vault process and needs the vault module the tree builds (the
# `rust` step of the top CMakeLists.txt).
add_test(
    NAME rs-test-terminal
    COMMAND env PSICL_VAULT_WASM=${CMAKE_CURRENT_BINARY_DIR}/wasm32-unknown-unknown/release/psibase_vault.wasm cargo test -r --no-fail-fast --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} -p psicl -p psibase_vault -p psibase_app_keys -p psibase_names -p reserved-names -p psibase-load
)
set_tests_properties(rs-test-terminal PROPERTIES TIMEOUT 1800)

# The signer module of the verify-384 key type (gofractally/psibase#2554)
# and the loader of signer modules outside a browser:
# - the module's code against its published vectors, natively;
# - verify-384's own code accepts every proof of those vectors;
# - the loader runs the module as the build made it (signer.wasm) against
#   the same vectors, and refuses modules that are not signer modules.
execute_process(COMMAND rustc -vV OUTPUT_VARIABLE SIGNER_RUSTC_VERSION ERROR_QUIET)
string(REGEX MATCH "host: ([^\n]+)" _signer_rust_host "${SIGNER_RUSTC_VERSION}")
set(SIGNER_HOST_TRIPLE "${CMAKE_MATCH_1}")
set(P384_SOURCE ${CMAKE_CURRENT_SOURCE_DIR}/../packages/system/VerifyP384)
if(SIGNER_HOST_TRIPLE)
    add_test(
        NAME rs-test-p384-signer-module
        COMMAND cargo test -r --locked --manifest-path ${P384_SOURCE}/signer/Cargo.toml --target-dir ${CMAKE_BINARY_DIR}/verify-p384-signer --target ${SIGNER_HOST_TRIPLE}
    )
    add_test(
        NAME rs-test-p384-signer-vectors
        COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/system/Cargo.toml --target-dir ${CMAKE_BINARY_DIR}/packages/system/target --target ${SIGNER_HOST_TRIPLE} -p verify-p384-core --test signer_vectors
    )
    set_tests_properties(rs-test-p384-signer-module rs-test-p384-signer-vectors PROPERTIES TIMEOUT 1200)
endif()
add_test(
    NAME rs-test-signer-loader
    COMMAND env PSIBASE_P384_SIGNER=${P384_SOURCE}/signer/dist/signer.wasm cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} -p psibase_signer
)
set_tests_properties(rs-test-signer-loader PROPERTIES TIMEOUT 1200)

# The broker's own tests (rust/psibase_broker), natively: no other entry
# runs them, and a list they loop over (the key verifiers) is another
# crate's.
add_test(
    NAME rs-test-broker
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} -p psibase_broker --lib --tests
)
set_tests_properties(rs-test-broker PROPERTIES TIMEOUT 1200)

# The client plugin runtime: its unit tests and the tests beside it (messages,
# the runtime, live queries), run natively.
add_test(
    NAME rs-test-client-plugin-runtime
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR} -p psibase_client_plugin --lib --tests
)
set_tests_properties(rs-test-client-plugin-runtime PROPERTIES TIMEOUT 1200)

# What auth-delg's plugin decides and packs for an owned account (the roles
# hook: level, wrap, render), run natively.
add_test(
    NAME plugin-auth-delegate-tests
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/plugin-tests -p auth-delegate --test logic
)

# What auth-multi's plugin says an action would do, against the record as it is now (the one decoder the
# account page draws: packages/system/MultiAuth/plugin/src/logic.rs `describe`), run natively. And the test
# beside the plugin's glue (`--lib`: the account's own keys as the host's claims, src/lib.rs), which no entry
# ran while only `--test logic` was named.
add_test(
    NAME plugin-auth-multi-tests
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/plugin-tests -p auth-multi --lib --test logic
)

# What auth-sig's plugin says for one of its own actions where a person approves it (packages/system/AuthSig/
# plugin/src/headline.rs), run natively: a method is told by its number, so its sentence is the same whether
# its name comes in the service's spelling or as the number spells it.
add_test(
    NAME plugin-auth-sig-tests
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/plugin-tests -p auth-sig --test headline
)

# auth-delg's client plugin with a played host (packages/system/AuthDelegate/client-plugin): the one action
# `new_account` sends and for whom, who may ask for it, and the facts of a name's rule against its check.
add_test(
    NAME auth-delg-client-plugin-tests
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/auth-delg-client-tests -p auth-delg-client-plugin
)

# auth-multi's client plugin with a played host (packages/system/MultiAuth/client-plugin): what it packs and
# sends for a shared account, and who may call each method (tests/callers.rs).
add_test(
    NAME auth-multi-client-plugin-tests
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/auth-delg-client-tests -p auth-multi-client-plugin
)

# accounts' client plugin with a played host (packages/system/Accounts/client-plugin: what it packs and sends,
# and who may call each method) and its terminal view with a played plugin (packages/system/Accounts/cli-view).
add_test(
    NAME Accounts-client-tests
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/auth-delg-client-tests -p accounts-client-plugin -p accounts-cli-view
)
# profiles' client plugin with a played host (packages/user/Profiles/client-plugin: its live queries, what it
# packs and sends, the picture, who may read) and its terminal view with a played plugin
# (packages/user/Profiles/cli-view).
# With them, the declarations both sides share (packages/user/Profiles/core): every UI event declares a
# bound on its data within the node's limit.
add_test(
    NAME Profiles-client-tests
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/auth-delg-client-tests -p profiles-core -p profiles-client-plugin -p profiles-client-api -p profiles-cli-view
)
# tokens' client plugin with a played host (packages/user/Tokens/client-plugin: its tables kept current by
# the service's events, the wallet's words and forms, what it packs and sends, who may call each method, and
# accounts whose names are hashed: tests/long_names.rs) and its terminal view with a played plugin
# (packages/user/Tokens/cli-view). The plugin's crate also holds what needs no host, with its tests: the
# queries' text, the reading of their answers and the fold of events (src/logic.rs, src/logic/tests.rs),
# the rules of a standing permission (src/standing.rs) and the replay of a recording (tests/replay.rs).
# These were the older plugin's crate's (tokens-plugin) and ran as OlderPlugins-host-tests.
add_test(
    NAME Tokens-client-tests
    COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/auth-delg-client-tests -p tokens-client-plugin -p tokens-client-api -p tokens-cli-view
)
# The five build into one cargo target directory: one at a time there.
set_tests_properties(auth-delg-client-plugin-tests auth-multi-client-plugin-tests Accounts-client-tests Profiles-client-tests Tokens-client-tests PROPERTIES
    RESOURCE_LOCK auth-delg-client-tests-target TIMEOUT 1800)

# The account's page (packages/system/Accounts/ui): its unit tests, with the project's installed packages
# (nothing is fetched).
add_test(
    NAME Accounts-ui-tests
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn vitest run
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/system/Accounts/ui
)
set_tests_properties(Accounts-ui-tests PROPERTIES TIMEOUT 600)

# "New account" (packages/system/AuthDelegate/ui) and "New shared account" (packages/system/MultiAuth/ui/new):
# each page's unit tests, the same way.
add_test(
    NAME AuthDelegate-ui-tests
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn vitest run
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/system/AuthDelegate/ui
)
add_test(
    NAME MultiAuth-new-ui-tests
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn vitest run
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/system/MultiAuth/ui/new
)
# The account page of a shared account (packages/system/AuthSig/ui/site/main.js, plain modules with no package
# of their own): its drawing's unit tests live in MultiAuth/ui/new/account-page and have a config of their own.
add_test(
    NAME MultiAuth-account-ui-tests
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn vitest run --config vitest.account.config.mts
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/system/MultiAuth/ui/new
)
set_tests_properties(AuthDelegate-ui-tests MultiAuth-new-ui-tests MultiAuth-account-ui-tests PROPERTIES TIMEOUT 600)

# The Profile page (packages/user/Profiles/ui): its unit tests, with the project's installed packages (nothing
# is fetched).
add_test(
    NAME Profiles-ui-tests
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn vitest run
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Profiles/ui
)
set_tests_properties(Profiles-ui-tests PROPERTIES TIMEOUT 600)

# The Supervisor's page (packages/user/Supervisor/ui): its whole unit-test suite, in the same form. The two
# files that need built modules (live-wasm, live-node) skip themselves here; Supervisor-live-wasm-test below
# runs the first with its modules given by name.
add_test(
    NAME Supervisor-ui-tests
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn vitest run
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Supervisor/ui
)
set_tests_properties(Supervisor-ui-tests PROPERTIES TIMEOUT 600)

# Home's page (packages/user/Home/ui): its whole unit-test suite, in the same form. It had no entry, so no
# gate, train or nightly ran it; it ran by hand only.
add_test(
    NAME Home-ui-tests
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn vitest run
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Home/ui
)
set_tests_properties(Home-ui-tests PROPERTIES TIMEOUT 600)

# Every other page's unit tests (23 folders): rust/page-unit-tests.cmake.
set(PAGE_UNIT_TESTS_PACKAGES ${CMAKE_CURRENT_SOURCE_DIR}/../packages)
include(${CMAKE_CURRENT_SOURCE_DIR}/page-unit-tests.cmake)

# A page's live query through the `supervisor.wasm` this build ships and a real client plugin of contract 6
# (packages/user/Supervisor/ui/src/host/live-wasm.test.ts). That test skips itself where its modules are not
# built, and no build of the tree makes its plugin (rust/psibase_broker/tests/live-plugin, a workspace of its
# own): the two set-up entries build it, with streams and without, and the test is given the three files
# by name, so that here it runs or fails and is never skipped.
set(LIVE_PLUGIN_SOURCE ${CMAKE_CURRENT_SOURCE_DIR}/psibase_broker/tests/live-plugin)
set(LIVE_PLUGIN_TARGET ${CMAKE_CURRENT_BINARY_DIR}/live-plugin)
add_test(
    NAME Supervisor-live-wasm-build-plugin
    COMMAND cargo build -r --locked --manifest-path ${LIVE_PLUGIN_SOURCE}/Cargo.toml --target wasm32-unknown-unknown --target-dir ${LIVE_PLUGIN_TARGET}/streams
)
add_test(
    NAME Supervisor-live-wasm-build-plugin-no-streams
    COMMAND cargo build -r --locked --manifest-path ${LIVE_PLUGIN_SOURCE}/Cargo.toml --target wasm32-unknown-unknown --target-dir ${LIVE_PLUGIN_TARGET}/no-streams --features no-streams
)
add_test(
    NAME Supervisor-live-wasm-test
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0
            LIVE_WASM_SUPERVISOR=${CMAKE_BINARY_DIR}/components/supervisor.wasm
            LIVE_WASM_PLUGIN=${LIVE_PLUGIN_TARGET}/streams/wasm32-unknown-unknown/release/live_plugin.wasm
            LIVE_WASM_PLUGIN_NO_STREAMS=${LIVE_PLUGIN_TARGET}/no-streams/wasm32-unknown-unknown/release/live_plugin.wasm
            yarn vitest run src/host/live-wasm.test.ts
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Supervisor/ui
)
set_tests_properties(Supervisor-live-wasm-build-plugin Supervisor-live-wasm-build-plugin-no-streams PROPERTIES
    FIXTURES_SETUP live-wasm-plugin TIMEOUT 1200)
set_tests_properties(Supervisor-live-wasm-test PROPERTIES FIXTURES_REQUIRED live-wasm-plugin TIMEOUT 600)

# The machine's own target, for the tests below that need no chain and
# run natively (none is added where rustc does not say it).
execute_process(COMMAND rustc -vV OUTPUT_VARIABLE RUSTC_VERSION_VERBOSE ERROR_QUIET)
string(REGEX MATCH "host: ([^\n]+)" _rust_host "${RUSTC_VERSION_VERBOSE}")
set(RUST_HOST_TRIPLE "${CMAKE_MATCH_1}")

# The maker of transactions the browser's supervisor loads (packages/user/Supervisor/transaction-maker).
# Natively: against the library's vectors and the library called directly. Then the supervisor's own tests of
# it and of the transaction it makes with it, given the module this build ships by name, so that here they run
# or fail and are never skipped.
if(RUST_HOST_TRIPLE)
    add_test(
        NAME transaction-maker-tests
        COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/auth-delg-client-tests --target ${RUST_HOST_TRIPLE} -p transaction-maker
    )
endif()
add_test(
    NAME Supervisor-transaction-maker-test
    COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0
            TRANSACTION_MAKER_WASM=${CMAKE_BINARY_DIR}/components/transaction-maker.wasm
            yarn vitest run src/host/maker.test.ts src/host-submit-made.test.ts src/host/how-signed.test.ts src/host/sequence-kept.test.ts
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Supervisor/ui
)
set_tests_properties(Supervisor-transaction-maker-test PROPERTIES TIMEOUT 600)

# The file store's tests that need no chain, run natively: its format
# against the IPFS tools' vectors (ipfs-core), its client plugin with a
# played host, and its terminal view with a played client and plugin. Its chain tests are rs-test-Ipfs (packages/CMakeLists.txt).
set(ipfs_tests)
if(RUST_HOST_TRIPLE)
    add_test(
        NAME Ipfs-client-tests
        COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/ipfs-tests --target ${RUST_HOST_TRIPLE} -p ipfs-core -p ipfs-client-plugin -p ipfs-cli-view
    )
    set(ipfs_tests Ipfs-client-tests)
endif()

# The app build (rust/app-build) and the reader of app.toml it links (rust/app-reader). Each is a workspace of
# its own with its own lock, so `rs-tests` does not reach them, and neither had an entry: a build ran none of
# their tests. They need nothing of this build. The four of app-build that run the real C++ compiler are left
# out by their own marks (tests/real.rs says what to name to run them).
add_test(
    NAME rs-test-app-reader
    COMMAND cargo test -r --locked --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/app-reader/Cargo.toml --target-dir ${CMAKE_BINARY_DIR}/app-reader-tests
)
add_test(
    NAME rs-test-app-build
    COMMAND cargo test -r --locked --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/app-build/Cargo.toml --target-dir ${CMAKE_BINARY_DIR}/app-build-tests
)
set_tests_properties(rs-test-app-reader rs-test-app-build PROPERTIES TIMEOUT 3600)

include(ProcessorCount)
ProcessorCount(NPROC)
if(NPROC)
    set_tests_properties(rs-tests rs-test-terminal rs-reproducible-wasm rs-test-app-reader rs-test-app-build ${ipfs_tests} PROPERTIES PROCESSORS ${NPROC})
endif()

# NATIVE TESTS THAT HAD NO ENTRY. A count on head 0e403fc8e2 found 195 Rust crates with tests and 86 of them with
# no ctest entry: no gate ran them; the gate ran a service's chain tests (rs-test-<Package>) and not its client
# plugin's, terminal view's or pure crate's own, and a change that broke one was seen only by a hand run.
#   add_user_workspace_tests(<test name> <crate>...)  crates of the workspace packages/user, in one invocation
#   add_client_plugin_tests(<Name> <crate>...)        the same, named <Name>-client-tests
# Both build into the cargo target folder the entries above already use for this workspace
# (auth-delg-client-tests) and hold its lock, so the workspace's dependencies are built ONCE for all of them
# and ctest never runs two cargo processes in that folder. A run after the build is seconds; the build is the cost.
# (--no-fail-fast: one crate's red test does not keep the crates after it from running.)
function(add_user_workspace_tests name)
    set(crates)
    foreach(crate IN LISTS ARGN)
        list(APPEND crates -p ${crate})
    endforeach()
    add_test(
        NAME ${name}
        COMMAND cargo test -r --no-fail-fast --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/auth-delg-client-tests ${crates}
    )
    set_tests_properties(${name} PROPERTIES TIMEOUT 1800 RESOURCE_LOCK auth-delg-client-tests-target)
    if(NPROC)
        set_tests_properties(${name} PROPERTIES PROCESSORS ${NPROC})
    endif()
endfunction()
function(add_client_plugin_tests name)
    add_user_workspace_tests(${name}-client-tests ${ARGN})
endfunction()

# The client plugins' own tests, each with a played host.
add_client_plugin_tests(KeyRoots key-roots-client-plugin)
add_client_plugin_tests(Roles roles-client-plugin)
add_client_plugin_tests(Producers producers-client-plugin)
add_client_plugin_tests(AppStore appstore-client-plugin)
# (auth-sig-record: the one maker of the request for an account's record and the one reader of its answer, which
# both of auth-sig's plugins link, held to packages/system/AuthSig/test/vectors/record-pql.json.)
add_client_plugin_tests(AuthSig auth-sig-client-plugin auth-sig-record)
add_client_plugin_tests(Bridge bridge-client-plugin)
add_client_plugin_tests(Explorer explorer-client-plugin)
add_client_plugin_tests(Hosts hosts-client-plugin)
add_client_plugin_tests(Home home-client-plugin)
add_client_plugin_tests(Nft nft-client-plugin)
add_client_plugin_tests(Relay relay-client-plugin)
if(RUST_HOST_TRIPLE)
    # A crate that is its own workspace: the x-admin page's wasm crate.
    add_test(
        NAME XAdmin-wasm-tests
        COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/local/XAdmin/ui/wasm/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/xadmin-wasm-tests --target ${RUST_HOST_TRIPLE}
    )
    set_tests_properties(XAdmin-wasm-tests PROPERTIES TIMEOUT 1800)
endif()

# The terminal views' own tests (each view with a played client and plugin), in one invocation.
add_user_workspace_tests(TerminalViews-tests
    auth-multi-cli-view auth-sig-cli-view bridge-cli-view hosts-cli-view)
# The crates that hold an app's rules apart from its service and its plugin, and the wire formats.
add_user_workspace_tests(UserCores-tests
    bridge-core event-wire merkle-core
    relay-core tokens-core tokens-terms xfiles-client xfiles-wire xnotify-wire)
# The query services' tests that need no chain (their chain tests are the service's rs-test-<Package>).
add_user_workspace_tests(QueryServices-host-tests r-appstore r-bridge r-nft r-tokens)
# x-files and the node's file store, against stand-ins for the node's calls that can refuse (its chain tests are
# rs-test-XFiles; a chain test cannot make a node's file store refuse).
add_user_workspace_tests(XFiles-host-tests x-files)

# The same for the workspace packages/system (in the target folder of rs-test-p384-signer-vectors): the
# shared account's rules and the two verify services' published vectors.
if(SIGNER_HOST_TRIPLE)
    add_test(
        NAME SystemCores-tests
        COMMAND cargo test -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/system/Cargo.toml --target-dir ${CMAKE_BINARY_DIR}/packages/system/target --target ${SIGNER_HOST_TRIPLE} --no-fail-fast -p auth-multi-core -p verify-falcon-core -p verify-mldsa-core
    )
    # (The folder is also where the system suites' build step works: not beside it.)
    set_tests_properties(SystemCores-tests PROPERTIES TIMEOUT 1800 RESOURCE_LOCK cargo-psibase-system-target)
endif()

# The plugins built as components (workspace packages), their own tests linked for the host, in the target
# folder of plugin-web-crypto-tests. `aes` is named with the workspace's version: `-p aes` alone is ambiguous
# there (a crate of the registry has the name).
# NOT permissions: it does not build for the host, gofractally/psibase#2733.
file(STRINGS ${CMAKE_CURRENT_SOURCE_DIR}/../packages/Cargo.toml packages_workspace_version REGEX "^version *= *\"[^\"]+\"" LIMIT_COUNT 1)
string(REGEX REPLACE "^version *= *\"([^\"]+)\".*" "\\1" packages_workspace_version "${packages_workspace_version}")
if(NOT packages_workspace_version)
    message(FATAL_ERROR "no workspace version in packages/Cargo.toml")
endif()
add_test(
    NAME plugin-components-tests
    COMMAND cargo test -r --no-fail-fast --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/Cargo.toml --target-dir ${CMAKE_CURRENT_BINARY_DIR}/plugin-tests -p aes@${packages_workspace_version} -p auth-sig -p host-db -p host-http -p host-prompt -p transact -p transact-admin
)
set_tests_properties(plugin-components-tests PROPERTIES TIMEOUT 1800)

# The login prompt plugin's own test (packages/user/Host/LoginPrompt/plugin/tests/prompt.rs):
# what `can-create-account`, `create-account` and `connect-account` answer where nobody is logged
# in, a creation or the log-in fails, and the order `connect-account` acts in. It includes
# `src/prompt.rs` and links nothing of the component's bindings, so the one test target is named
# (`--test prompt`). No entry ran it before.
add_test(
    NAME plugin-login-prompt-tests
    COMMAND cargo test -r
        --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/Cargo.toml
        --target-dir ${CMAKE_CURRENT_BINARY_DIR}/plugin-tests
        -p login-prompt --test prompt
)

# host:crypto's own test (packages/user/Host/plugin/crypto/tests/unasked.rs): which callers have
# a digest signed, and a key kept, with no question to the person. It includes `src/unasked.rs`
# and links nothing of the component's bindings, so the one test target is named.
add_test(
    NAME plugin-host-crypto-tests
    COMMAND cargo test -r
        --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/Cargo.toml
        --target-dir ${CMAKE_CURRENT_BINARY_DIR}/plugin-tests
        -p host-crypto --test unasked
)

# host:login's own tests (packages/user/Host/plugin/login/tests). kept_token.rs: a log-in where
# the node no longer takes the token kept for the app (the token dropped, the log-in signed anew
# once), where it refuses the new one too, and where the app's cookie door answers otherwise or
# is not reached; and the giving up of a kept token that the node passed over in a call the
# supervisor made (gofractally/psibase#3440). sign_out.rs: a log-out, a disconnect, the
# forgetting of an account and the login prompt's `remove-account` where the app's cookie could
# not be taken away (an error in words, nothing changed; the several-app calls stop at the first
# such app). adopt.rs: an adoption of an account for an app and the log-in of a known account,
# and that neither is done for one of the node's own services. They include `src/adopt.rs`,
# `src/kept_token.rs`, `src/node_own.rs`, `src/passed_over.rs`, `src/sign_out.rs`, host:auth's
# `src/cookie.rs` and the login prompt's `src/remove_account.rs` and link nothing of the
# components' bindings, so the test targets are named, as for the login prompt above. No entry
# ran either plugin before.
add_test(
    NAME plugin-host-login-tests
    COMMAND cargo test -r
        --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/../packages/Cargo.toml
        --target-dir ${CMAKE_CURRENT_BINARY_DIR}/plugin-tests
        -p host-login --test kept_token --test sign_out --test adopt
)

# ---------------------------------------------------------------------------
# The Rust node (the workspace rust/node) against the C++ build of this
# commit: `ctest -L rust-node`. rust/node/psinode/NOTES.md, section "CI", says
# what each variable is and how to run the same commands by hand.
#
# The tests run with PSINODE_REQUIRE=1: a test that would pass without an
# input (a capture, the C++ build, a service module) fails instead. The
# inputs that have to be generated are ctest fixtures; they go under
# ${CMAKE_BINARY_DIR}/rust-node-fixtures (about 2 GB) and the cleanup entry
# removes that directory when the tests that need it have run.
#
# Cargo writes only below the build directory: rust-node-target for the
# node workspace (rust/node), and a target directory of its own for the
# state-dump tool, in the fixtures directory.
find_package(Python COMPONENTS Interpreter)

set(rust_node_fixtures ${CMAKE_BINARY_DIR}/rust-node-fixtures)
set(rust_node_target ${PSIBASE_RUST_NODE_TARGET})
set(rust_node_tools ${rust_node_target}/release)
set(rust_node_dir ${CMAKE_CURRENT_SOURCE_DIR}/node)
set(rust_node_manifest ${rust_node_dir}/Cargo.toml)
set(rust_node_state_dump ${rust_node_fixtures}/state-dump-target/wasm32-wasip1/release/state-dump.wasm)
set(rust_node_ci ${Python_EXECUTABLE} ${rust_node_dir}/psinode/ci/rust_node_ci.py)
# --tester: the build's own tester (PSIBASE_TESTER, the top CMakeLists.txt)
# runs state-dump.wasm. The scripts take no tester from the build directory.
set(rust_node_ci_inputs --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures} --tools ${rust_node_tools} --state-dump ${rust_node_state_dump} --tester ${PSIBASE_TESTER_EXECUTABLE})

# What every test of the node is told. PSINODE_CPP_BUILD is the one name of
# the C++ build directory; the more specific variables are derived from it.
set(rust_node_env
    PSINODE_REQUIRE=1
    PSINODE_CPP_BUILD=${CMAKE_BINARY_DIR}
    PSINODE_DIFFTEST_CORPUS=${rust_node_fixtures}/corpus
    PSINODE_STORAGE_CPP_CAPTURE=${rust_node_fixtures}/kept
    PSINODE_REPLAY_CAPTURE=${rust_node_fixtures}/kept/out/single
    PSINODE_LOG_CAPTURE=${rust_node_fixtures}/logs
    PSINODE_STATE_DUMP_WASM=${rust_node_state_dump}
    PSINODE_VM_MODULES=${CMAKE_BINARY_DIR}
    PSINODE_ADMISSION_MODULES=${rust_node_fixtures}/modules
    PSINODE_RS_TEST_ARTIFACTS=${rust_node_fixtures}/rust-artifacts
)
# Without PSIBASE_BUILD_CPP_NODE (the top CMakeLists.txt) the build holds no
# program written in C++. The entries below that start one, or that build
# against the native C++ side, are then not registered; every entry that
# tests the Rust node by itself stays. The crate tests are told, so that the
# parts of two of them that run the C++ tester are not run, each with a
# line that says so (psinode-native/tests/cpp_database.rs,
# psinode/tests/create_snapshot.rs).
if(NOT PSIBASE_BUILD_CPP_NODE)
    list(APPEND rust_node_env PSINODE_NO_CPP_PROGRAMS=1)
endif()

# SoftHSM is optional (not every machine has it): with it the PKCS #11
# prover is tested against a token, without it that one test is not built.
set(rust_node_softhsm_env)
set(rust_node_softhsm_features)
if(LIBSOFTHSM2 AND SOFTHSM2_UTIL)
    set(rust_node_softhsm_env PSINODE_PROVER_SOFTHSM_MODULE=${LIBSOFTHSM2})
    set(rust_node_softhsm_features --features psinode-prover/pkcs11)
endif()

# ---- fixtures: the tools --------------------------------------------------

# psinoder, psinoder-load-snapshot, psinoder-create-snapshot,
# psinoder-truncate-block-log, psinoder-verify-store, psinode-replay and
# psitestr. The command is the one the target psibase-tester runs when
# PSIBASE_TESTER is rust (the top CMakeLists.txt): `ninja` has then built
# these already, and this entry finds nothing to do.
add_test(
    NAME rust-node-build-node
    COMMAND ${PSIBASE_RUST_NODE_BUILD_COMMAND}
)
# p2p-tap, ws-relay, snapshot-file and p2p-dump, beside them. A command of
# its own: --bins leaves out what the first command does not need.
add_test(
    NAME rust-node-build-difftest-tools
    COMMAND cargo build -r --locked --manifest-path ${rust_node_manifest} --target-dir ${rust_node_target} -p psinode-difftest --bins
)
# The C++ psitestc, which the snapshot tests run from PSINODE_CPP_BUILD (the
# captures run the build's tester, whichever it is: rust_node_ci_inputs).
# With PSIBASE_TESTER=rust it is not part of `all`
# (programs/psitest/CMakeLists.txt), so a build directory can hold one that is
# days older than the tree: its host functions are then not the tree's, and
# what it runs is refused ("native WASM imports env.kvPut with a signature
# that is not the host function's"). Built here, it is the tree's.
# Only with PSIBASE_BUILD_CPP_NODE: without it there is no such target, and
# the fixture is the two entries above.
set(rust_node_tool_entries rust-node-build-node rust-node-build-difftest-tools)
if(PSIBASE_BUILD_CPP_NODE)
    add_test(
        NAME rust-node-build-cpp-tester
        COMMAND ${CMAKE_COMMAND} --build ${CMAKE_BINARY_DIR} --target psitest
    )
    list(APPEND rust_node_tool_entries rust-node-build-cpp-tester)
endif()
set_tests_properties(${rust_node_tool_entries} PROPERTIES
    FIXTURES_SETUP rust-node-tools
    RESOURCE_LOCK rust-node-target
    LABELS rust-node
    TIMEOUT 7200
)
# state-dump.wasm, which the build's tester runs to dump a node's databases.
add_test(
    NAME rust-node-build-state-dump
    COMMAND cargo build --release --locked --manifest-path ${rust_node_dir}/psinode-difftest/state-dump/Cargo.toml --target wasm32-wasip1 --target-dir ${rust_node_fixtures}/state-dump-target
)
set_tests_properties(rust-node-build-state-dump PROPERTIES
    FIXTURES_SETUP rust-node-state-dump
    LABELS rust-node
    TIMEOUT 1800
)

# ---- fixtures: what nodes of this build did --------------------------------
#
# The captures are of the Rust node (--psinoder): the C++ psinodec is no
# test node (it does not know --insecure-test-mode, which every node of the
# tests is started with), so a capture from it cannot start. What the crate
# tests then hold is that a replay, a second node and the tools agree with
# what a running Rust node did and wrote; the comparison with the C++ node
# comes back with a C++ node that can be a test node.
set(rust_node_capture_node --psinoder ${rust_node_tools}/psinoder)

# The two scenarios of capture_chain.py in full (PSINODE_DIFFTEST_CORPUS):
# about 12 minutes, about 750 MB.
add_test(
    NAME rust-node-capture-corpus
    COMMAND ${rust_node_ci} corpus ${rust_node_ci_inputs} ${rust_node_capture_node}
)
# A capture that kept the directories of its C++ nodes, with every database
# dumped by the build's tester (PSINODE_STORAGE_CPP_CAPTURE, and
# PSINODE_REPLAY_CAPTURE for its traces): about 5 minutes, about 1.2 GB.
add_test(
    NAME rust-node-capture-kept
    COMMAND ${rust_node_ci} kept ${rust_node_ci_inputs} ${rust_node_capture_node}
)
# The log records of a C++ node in every format (PSINODE_LOG_CAPTURE).
add_test(
    NAME rust-node-capture-logs
    COMMAND ${rust_node_ci} logs --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures} ${rust_node_capture_node}
)
# Copies of the build's service modules (PSINODE_ADMISSION_MODULES): the
# admission test walks a directory recursively, and the build directory
# holds much else.
add_test(
    NAME rust-node-capture-modules
    COMMAND ${rust_node_ci} modules --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures}
)
set_tests_properties(rust-node-capture-corpus rust-node-capture-kept PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;rust-node-state-dump"
)
set_tests_properties(rust-node-capture-logs PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
)
# Every module that the build directory holds. It names none: the tests it
# feeds run each module that is there. So it does not have the test
# programs built (it is a setup of what rust-node-crates requires, and the
# whole of wasm-tests is not built for the Rust node's crate tests). In a
# run that builds them all the same, it comes after that (DEPENDS orders
# two entries of one run and asks for nothing), and copies them too.
set_tests_properties(rust-node-capture-modules PROPERTIES
    FIXTURES_REQUIRED "wasm-node-tests"
    DEPENDS build-wasm-tests
)
set_tests_properties(rust-node-capture-corpus rust-node-capture-kept rust-node-capture-logs rust-node-capture-modules PROPERTIES
    FIXTURES_SETUP rust-node-capture
    LABELS rust-node
    TIMEOUT 3600
)
# They start nodes.
set_tests_properties(rust-node-capture-corpus rust-node-capture-kept rust-node-capture-logs PROPERTIES RUN_SERIAL TRUE)

# ---- fixtures: the C++ reference tools ------------------------------------

# The node's admission (PsizamPolicy.cpp of this checkout) and the engine
# stack of the C++ node, each behind a small main(). The scripts take the
# pinned dependencies from external/ of this checkout, where the configure
# step put them, and simdjson, the shim library and the boost and openssl
# include directories from this build directory. They need clang.
#
# Only with PSIBASE_BUILD_CPP_NODE. Both are made from what the native C++
# side's configure and build leave: the checkouts of the wasm engine and of
# the store in external/, the openssl include directory in the cache, and
# (the engine) the shim library the native build links. Without the option
# those are not there, so neither tool is built and the two entries that
# run them (rust-node-admission-live, rust-node-vm-live) are not
# registered.
if(PSIBASE_BUILD_CPP_NODE)
    set(rust_node_reference_cxx)
    if(CMAKE_CXX_COMPILER_ID MATCHES "Clang")
        set(rust_node_reference_cxx CXX=${CMAKE_CXX_COMPILER})
    endif()
    add_test(
        NAME rust-node-build-admission-reference
        COMMAND ${CMAKE_COMMAND} -E env PSINODE_CPP_BUILD=${CMAKE_BINARY_DIR} OUT=${rust_node_fixtures}/admission-reference ${rust_node_reference_cxx}
                bash ${rust_node_dir}/psizam/cpp-reference/admission/build.sh
    )
    set_tests_properties(rust-node-build-admission-reference PROPERTIES
        FIXTURES_SETUP rust-node-admission-reference
        LABELS rust-node
        TIMEOUT 1800
    )
    add_test(
        NAME rust-node-build-vm-reference
        COMMAND ${CMAKE_COMMAND} -E env PSINODE_CPP_BUILD=${CMAKE_BINARY_DIR} OUT=${rust_node_fixtures}/vm-reference ${rust_node_reference_cxx}
                bash ${rust_node_dir}/psizam/cpp-reference/engine/build.sh
    )
    set_tests_properties(rust-node-build-vm-reference PROPERTIES
        FIXTURES_SETUP rust-node-vm-reference
        LABELS rust-node
        TIMEOUT 1800
    )
endif()

# ---- the cleanup -----------------------------------------------------------

# Removes ${CMAKE_BINARY_DIR}/rust-node-fixtures: each directory a step made,
# by name, then the directory itself. It runs after the last test that needs
# any of the fixtures, whether they passed or not.
#
# It also runs at the end of a ctest call that ran only a setup step
# (`ctest -R rust-node-capture-corpus`), so a later call finds nothing and
# the crate tests fail with "the full capture is missing". Run the steps and
# the tests that need them in one call, or keep what a call made with
# `ctest -FC .` (no fixture cleanup).
add_test(
    NAME rust-node-fixtures-clean
    COMMAND ${rust_node_ci} clean --fixtures ${rust_node_fixtures}
)
set_tests_properties(rust-node-fixtures-clean PROPERTIES
    FIXTURES_CLEANUP "rust-node-capture;rust-node-state-dump;rust-node-admission-reference;rust-node-vm-reference"
    LABELS rust-node
    TIMEOUT 600
)

# ---- the tests -------------------------------------------------------------

# The live scripts keep the short link the harness gives a scratch directory
# whose path is long: no node is given a unix socket's path of more than 103
# bytes (macOS). Starts no node.
add_test(
    NAME rust-node-socket-paths
    COMMAND ${rust_node_ci} socket-paths --fixtures ${rust_node_fixtures}
)
set_tests_properties(rust-node-socket-paths PROPERTIES
    LABELS rust-node
    TIMEOUT 60
)

# Every crate of the node workspace. wasm-node-tests: psinode-http's tests
# read test-packages/WSEcho.psi and MarkedOutletWriter.wasm, and that
# fixture builds the two and no test program. psizam's engine tests run
# every module that is directly in the build directory
# (PSINODE_VM_MODULES) and name none: in a run that builds the test
# programs too, this entry comes after that (DEPENDS) and they are among
# the modules; run by itself it has the modules of the default build and
# the two.
add_test(
    NAME rust-node-crates
    COMMAND ${CMAKE_COMMAND} -E env ${rust_node_env} ${rust_node_softhsm_env}
            cargo test -r --locked --manifest-path ${rust_node_manifest} --target-dir ${rust_node_target} --workspace --features psinode/crash-points --no-fail-fast
            ${rust_node_softhsm_features}
)
set_tests_properties(rust-node-crates PROPERTIES
    FIXTURES_REQUIRED "rust-node-capture;rust-node-state-dump;wasm-node-tests"
    DEPENDS build-wasm-tests
    RESOURCE_LOCK rust-node-target
    LABELS rust-node
    TIMEOUT 10800
)

# psizam without features (admission alone) has no dependency, and no file
# of its admission module names a crate other than the standard library's.
# Part of rust-node-crates too; an entry of its own so that it has a name.
add_test(
    NAME rust-node-psizam-no-dependencies
    COMMAND cargo test -r --locked --manifest-path ${rust_node_manifest} --target-dir ${rust_node_target}
            -p psizam --test no_dependencies
)
set_tests_properties(rust-node-psizam-no-dependencies PROPERTIES
    RESOURCE_LOCK rust-node-target
    LABELS rust-node
    TIMEOUT 3600
)

# The consensus simulation (psinode/tests/consensus_sim): several nodes on
# one thread over a network and a clock that the test owns; the cases of the
# C++ libraries/net/test suites, and the fuzzer with its fixed seeds (the
# long run, fuzz_many_seeds, is ignored and is not run here). Part of
# rust-node-crates too; an entry of its own so that it has a name. Its
# chains boot with the MockTransact.wasm stored beside the tests (built
# from the Rust source there), or with MockTransactMarked.wasm, the same
# with a marked UI event in every block (gofractally/psibase#2856).
add_test(
    NAME rust-node-consensus-sim
    COMMAND ${CMAKE_COMMAND} -E env ${rust_node_env}
            cargo test -r --locked --manifest-path ${rust_node_manifest} --target-dir ${rust_node_target}
            -p psinode --features psinode/crash-points --test consensus_sim
)
set_tests_properties(rust-node-consensus-sim PROPERTIES
    RESOURCE_LOCK rust-node-target
    LABELS rust-node
    TIMEOUT 3600
)

# The C++ form of verify-k1 that this build's wasm project makes
# (VerifyK1.wasm, in the build directory) is code the Rust node admits
# for a claim, and a K1 check on it answers: the ignored test
# the_verify_k1_that_is_named_is_admitted_and_answers of
# psinode-native/tests/claim_gas_checkers.rs, with the module named. It is
# admitted, an
# accepted check answers the byte 01, and every refusal is the one the
# stored Rust build gives. No figure is pinned for it. THE ENTRY FAILS WHERE
# THE FILE IS NOT THERE: the test reads it and says so. The default build
# makes the module only where it packs that form of verify-k1
# (-DPSIBASE_FORM_VerifyK1=cpp, cmake/ServiceForms.cmake) or builds the
# node program written in C++, whose tests read it. Everywhere else the
# target wasm-tests makes it, and the entry requires that fixture.
add_test(
    NAME rust-node-cpp-verify-k1
    COMMAND ${CMAKE_COMMAND} -E env ${rust_node_env} CLAIM_GAS_VERIFY_K1=${CMAKE_BINARY_DIR}/VerifyK1.wasm
            cargo test -r --locked --manifest-path ${rust_node_manifest} --target-dir ${rust_node_target}
            -p psinode-native --test claim_gas_checkers
            -- --ignored --exact the_verify_k1_that_is_named_is_admitted_and_answers --nocapture
)
set_tests_properties(rust-node-cpp-verify-k1 PROPERTIES
    RESOURCE_LOCK rust-node-target
    LABELS rust-node
    TIMEOUT 3600
)
if(NOT PSIBASE_FORM_VerifyK1 STREQUAL "cpp" AND NOT PSIBASE_BUILD_CPP_NODE)
    set_property(TEST rust-node-cpp-verify-k1 PROPERTY FIXTURES_REQUIRED wasm-tests)
endif()

# The query service of accounts is written in C++ and has no Rust form
# (RAccounts.wasm, of this build's wasm project), and it reads the rows
# that the Rust form of accounts writes: the ignored test
# the_cpp_query_service_names_a_sub_account_by_its_primarys_row of
# psinode-native/tests/system_services.rs, with the build directory named.
# It runs the stored module of the Rust form of accounts with the built
# RAccounts.wasm and Db.wasm on the Rust node, and holds every answer that
# names a sub-account to the primary's name, from the primary's row, and
# the sub-account's number (gofractally/psibase#3612). THE ENTRY FAILS
# WHERE ONE OF THE TWO FILES IS NOT THERE: the test reads both.
# RAccounts.wasm is of the default build. So is Db.wasm where the build
# packs the C++ form of db (the default, cmake/ServiceForms.cmake); where
# it packs the Rust form (-DPSIBASE_FORM_Db=rust) the target wasm-tests
# makes that module, and the entry requires that fixture.
add_test(
    NAME rust-node-cpp-raccounts
    COMMAND ${CMAKE_COMMAND} -E env ${rust_node_env} PSIBASE_ACCOUNT_WASM=${CMAKE_BINARY_DIR}
            cargo test -r --locked --manifest-path ${rust_node_manifest} --target-dir ${rust_node_target}
            -p psinode-native --test system_services
            -- --ignored --exact the_cpp_query_service_names_a_sub_account_by_its_primarys_row --nocapture
)
set_tests_properties(rust-node-cpp-raccounts PROPERTIES
    RESOURCE_LOCK rust-node-target
    LABELS rust-node
    TIMEOUT 3600
)
if(NOT PSIBASE_FORM_Db STREQUAL "cpp")
    set_property(TEST rust-node-cpp-raccounts PROPERTY FIXTURES_REQUIRED wasm-tests)
endif()

# The three entries below compare the Rust side with a program written in
# C++: registered only with PSIBASE_BUILD_CPP_NODE.
if(PSIBASE_BUILD_CPP_NODE)
    # The ignored tests named live_* of psizam's admission: the C++ admission run
    # on every input, line against line.
    add_test(
        NAME rust-node-admission-live
        COMMAND ${CMAKE_COMMAND} -E env ${rust_node_env} PSINODE_ADMISSION_REFERENCE=${rust_node_fixtures}/admission-reference/admission-reference
                cargo test -r --locked --manifest-path ${rust_node_manifest} --target-dir ${rust_node_target}
                -p psizam --test admission_differential -- --ignored live_
    )
    set_tests_properties(rust-node-admission-live PROPERTIES
        FIXTURES_REQUIRED "rust-node-capture;rust-node-admission-reference"
        RESOURCE_LOCK rust-node-target
        LABELS rust-node
        TIMEOUT 7200
    )
    # KNOWN TO FAIL, gofractally/psibase#3420: the Rust node refuses a module
    # that names externref and the C++ admission accepts it. Take this mark out
    # in the commit that lands it: the case then passes and the mark makes it
    # fail.
    set_tests_properties(rust-node-admission-live PROPERTIES WILL_FAIL TRUE)
    # The ignored test live_reference of psizam's engine (the feature has to be
    # named: -p psizam alone is admission only): the C++ engine stack run on
    # every case of the corpus and on every service module of the build.
    add_test(
        NAME rust-node-vm-live
        COMMAND ${CMAKE_COMMAND} -E env ${rust_node_env} PSINODE_VM_REFERENCE=${rust_node_fixtures}/vm-reference/vm-reference
                cargo test -r --locked --manifest-path ${rust_node_manifest} --target-dir ${rust_node_target}
                -p psizam --features engine --test engine_differential -- --ignored live_reference
    )
    set_tests_properties(rust-node-vm-live PROPERTIES
        FIXTURES_REQUIRED "rust-node-vm-reference;wasm-tests"
        RESOURCE_LOCK rust-node-target
        LABELS rust-node
        TIMEOUT 7200
    )

    # psitestr against the C++ psitestc: every *-test.wasm of the build under
    # both, case by case (rust/node/psitest/NOTES.md). The reports stay in
    # ${CMAKE_BINARY_DIR}/rust-node-psitest-compare.
    add_test(
        NAME rust-node-psitest-compare
        COMMAND ${Python_EXECUTABLE} ${rust_node_dir}/psitest/compare.py --build ${CMAKE_BINARY_DIR}
                --rs ${rust_node_tools}/psitestr --out ${CMAKE_BINARY_DIR}/rust-node-psitest-compare --time-limit 1200
    )
    set_tests_properties(rust-node-psitest-compare PROPERTIES
        FIXTURES_REQUIRED "rust-node-tools;wasm-tests"
        LABELS rust-node
        TIMEOUT 14400
    )
    if(NPROC)
        set_tests_properties(rust-node-psitest-compare PROPERTIES PROCESSORS ${NPROC})
    endif()
endif()

# compare.py's own rule for a case whose report holds the size of a stored
# block, run on reports made by the check (no tester runs): the line for
# Explorer's "pages of large blocks are cut short" is there and makes the
# case equal; without it the case is different; two C++ runs that differ
# make it varying. (On a chain the rule is consulted only when the two
# C++ runs of the case agree.) The same for the cases named as passed by
# the Rust tester only, and for the cases that print a value made anew in
# every run (RUN_DEPENDENT_LINES), each with its own lines.
add_test(
    NAME rust-node-psitest-compare-selftest
    COMMAND ${Python_EXECUTABLE} ${rust_node_dir}/psitest/compare_selftest.py
)
set_tests_properties(rust-node-psitest-compare-selftest PROPERTIES
    LABELS rust-node
    TIMEOUT 120
)

# The service count of a transaction (doc/consensus/service-count.md): the
# shared vectors, doc/consensus/vectors/service-count.json, run by the Rust
# node's tester. (The C++ node's tester runs the same test in
# t-psibase-tests.)
add_test(
    NAME rust-node-service-count
    COMMAND ${Python_EXECUTABLE} ${rust_node_dir}/psitest/run_module.py --build ${CMAKE_BINARY_DIR}
            --rs ${rust_node_tools}/psitestr --out ${CMAKE_BINARY_DIR}/rust-node-service-count
            psibase-tests.wasm "[service-count]"
)
set_tests_properties(rust-node-service-count PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;wasm-tests"
    LABELS rust-node
    PASS_REGULAR_EXPRESSION "All tests passed"
)

# Run modes and database handles (gofractally/psibase#2416): a handle is
# held to the run mode at each use, and a service is called in a run mode
# only if its code row allows it. The same cases, by the Rust node's tester.
# (The C++ node's tester runs them in t-psibase-tests.)
add_test(
    NAME rust-node-handle-mode
    COMMAND ${Python_EXECUTABLE} ${rust_node_dir}/psitest/run_module.py --build ${CMAKE_BINARY_DIR}
            --rs ${rust_node_tools}/psitestr --out ${CMAKE_BINARY_DIR}/rust-node-handle-mode
            psibase-tests.wasm "[handle-mode]"
)
set_tests_properties(rust-node-handle-mode PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;wasm-tests"
    LABELS rust-node
    PASS_REGULAR_EXPRESSION "All tests passed"
)

# psinoder against live C++ nodes of this build: one phase of
# psinode/live/sync_live.py each. The node databases are in a scratch
# directory in <build>/rust-node-work that is removed when the phase ends. The reports and logs
# of a phase are in ${CMAKE_BINARY_DIR}/rust-node-live/<phase>: removed when
# the phase passes (they hold a state dump of every node, hundreds of MB),
# kept when it fails.
# (snapshot-make and storage-full: the snapshot program, block-log truncation
# and the storage-full stop: psinode/SNAPSHOT-AND-BLOCKLOG.md.)
# Every phase starts the node program written in C++: registered only with
# PSIBASE_BUILD_CPP_NODE.
if(PSIBASE_BUILD_CPP_NODE)
    foreach(phase single produce produce-cft produce-bft snapshot run-pool call-limits service-count ui-events snapshot-make storage-full)
        add_test(
            NAME rust-node-live-${phase}
            COMMAND ${rust_node_ci} live ${rust_node_ci_inputs} --psinoder ${rust_node_tools}/psinoder
                    --phase ${phase} --out ${CMAKE_BINARY_DIR}/rust-node-live/${phase} --time-limit 1450
        )
        set_tests_properties(rust-node-live-${phase} PROPERTIES
            FIXTURES_REQUIRED "rust-node-tools;rust-node-state-dump"
            RUN_SERIAL TRUE
            LABELS rust-node
            TIMEOUT 1800
        )
    endforeach()
    # The three phases that install a test package (Nest, Calls, UiEmitter).
    set_tests_properties(
        rust-node-live-call-limits rust-node-live-service-count rust-node-live-ui-events
        PROPERTIES
        FIXTURES_REQUIRED "rust-node-tools;rust-node-state-dump;wasm-tests"
    )
endif()

# The C++ node's Python tests of UI events (programs/psinode/tests/
# test_ui_events.py) with psinoder as the node: the cases it passes, and
# test_block_without_room, the producer's deferral of a transaction the
# block has no room for the events of (gofractally/psibase#2423). The
# interpreter is the one of every Python entry here: it needs the modules of
# programs/psinode/tests/requirements.txt (cryptography, websockets).
set(rust_node_python_test ${rust_node_ci} node-test --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures}
    --psinoder ${rust_node_tools}/psinoder --pythonpath ${PSIBASE_PSIO_SOURCE_DIR}/python/src)
add_test(
    NAME rust-node-ui-events
    COMMAND ${rust_node_python_test} --test test_ui_events --time-limit 1700
            TestUiEvents.test_ui_events
            TestUiEvents.test_query_then_exactly_what_follows
            TestUiEvents.test_subscriber_limit
            TestUiEvents.test_filter_made_before_the_service_has_code_carries_its_events
            TestUiEvents.test_block_in_parts
            TestUiEvents.test_query_over_socket
            TestUiEvents.test_identity_gate
            TestUiEvents.test_cookie_at_the_handshake_is_nobody
            TestUiEvents.test_bearer_header_at_the_handshake_is_nobody
            TestUiEvents.test_token_message_is_the_account_whatever_the_handshake_carried
            TestUiEvents.test_guests_cookie_or_header_at_the_handshake_is_nobody
            TestUiEvents.test_limits
            TestUiEvents.test_block_without_room
)
# A case of that file the Rust node is known to fail
# (gofractally/psibase#2423), as an entry that passes while the case
# fails, so that the one who makes it pass is told to move it up:
#  - test_first_subscriber_reads_again_once: the node keeps UI events when
#    nobody is subscribed and delivers a block whole when it is the head, so
#    a first subscriber is given the block and no EventsReset. It needs
#    events written as they are emitted and not written while nobody wants
#    them, as the C++ ring is.
# It runs with the node's default delivery, a transaction at a time, and
# still fails with it (tried when that became the default, after
# gofractally/psibase#2425).
#
# test_slowest_is_shed was listed with it, as failing for the node's sake.
# As read since, it was the test: its reader "that is behind but reads" was only as slow
# as a small receive buffer made it, which on Linux is not slow at all (0
# of 3 there, now and then elsewhere). The reader now takes a message a
# second. Until a Linux run has shown it green it keeps the label
# unstable and stays outside the label rust-node; then it moves into
# rust-node-ui-events above.
foreach(case test_first_subscriber_reads_again_once test_slowest_is_shed)
    add_test(
        NAME rust-node-ui-events-${case}
        COMMAND ${rust_node_python_test} --test test_ui_events --time-limit 600 TestUiEvents.${case}
    )
endforeach()
# KNOWN TO FAIL, gofractally/psibase#2423: the Rust node gives a first
# subscriber the block whole and no EventsReset (above). Take this mark out
# in the commit that lands it: the case then passes and the mark makes it
# fail.
set_tests_properties(rust-node-ui-events-test_first_subscriber_reads_again_once PROPERTIES WILL_FAIL TRUE)
# A socket's sign-in ends when its token ends (gofractally/psibase#3381):
# the cases of that file that end a token while its socket is open (given
# up from elsewhere, the account's key replaced, expired, a renewed token),
# and the three that hold what a socket whose token has ended is told at
# its next message. An entry of their own: seven more nodes are booted.
add_test(
    NAME rust-node-ui-events-sign-in-ends
    COMMAND ${rust_node_python_test} --test test_ui_events --time-limit 1100
            TestUiEvents.test_log_out_elsewhere_closes_the_tokens_sockets_and_no_event_follows
            TestUiEvents.test_replaced_key_closes_the_accounts_sockets_and_no_event_follows
            TestUiEvents.test_a_close_speaks_of_the_token_the_socket_was_last_given
            TestUiEvents.test_expired_token_ends_its_socket_at_the_next_delivery
            TestUiEvents.test_query_on_a_socket_whose_token_has_ended_closes_it
            TestUiEvents.test_subscribe_on_a_socket_whose_token_has_ended_closes_it
            TestUiEvents.test_a_guests_token_the_node_does_not_take_closes_its_socket_like_an_accounts
)
# A filter lives only as long as the socket is the account that made it
# (gofractally/psibase#3381): what a socket keeps where a message makes it
# somebody else. The token alone, the token with something, the two forms
# of one message by which a socket stayed for ever, and the guest's on a
# node that answers only the identified. Five more nodes are booted.
add_test(
    NAME rust-node-ui-events-filters-of-an-account
    COMMAND ${rust_node_python_test} --test test_ui_events --time-limit 900
            TestUiEvents.test_token_alone_that_changes_who_the_socket_is_drops_its_filters
            TestUiEvents.test_token_of_another_account_drops_the_filters_of_the_last_whatever_comes_with_it
            TestUiEvents.test_a_socket_made_nobody_keeps_no_filter_of_the_account_it_was
            TestUiEvents.test_a_socket_made_another_account_keeps_no_filter_of_the_account_it_was
            TestUiEvents.test_a_guest_made_nobody_keeps_no_filter_on_a_node_that_answers_the_identified
)
# A socket is held to the rule between two apps' hosts as the page's own
# request is (gofractally/psibase#3424). A query from a page of one app's
# host to another app's service is refused, 403, with a token and with
# none; answered from the service's own page, from the supervisor's, and
# from a client that names no page. A subscribe from such a page closes the
# socket, with a token and with none, and a message that is refused is
# refused whole and leaves no filter, also where it names a service the
# page may ask beside the one it may not. And the handshake reads the
# host out of an Origin as the rule does: a text that is another site to
# the rule opens no socket. Eight more nodes are booted.
add_test(
    NAME rust-node-ui-events-between-hosts
    COMMAND ${rust_node_python_test} --test test_ui_events --time-limit 1200
            TestUiEvents.test_query_from_one_apps_page_to_another_apps_service_is_answered_403
            TestUiEvents.test_query_from_the_services_page_or_the_supervisors_is_the_account
            TestUiEvents.test_query_from_one_apps_page_to_another_apps_service_is_refused_with_no_token_too
            TestUiEvents.test_subscribe_from_one_apps_page_to_another_apps_service_closes_the_socket
            TestUiEvents.test_subscribe_from_one_apps_page_with_no_token_closes_the_socket_too
            TestUiEvents.test_a_message_refused_between_hosts_is_refused_whole_and_leaves_no_filter
            TestUiEvents.test_a_message_that_names_an_allowed_service_and_a_refused_one_is_refused_whole
            TestUiEvents.test_origin_is_one_host_to_the_handshake_and_to_the_rule_between_hosts
)
set_tests_properties(rust-node-ui-events
    rust-node-ui-events-test_first_subscriber_reads_again_once
    rust-node-ui-events-sign-in-ends
    rust-node-ui-events-filters-of-an-account
    rust-node-ui-events-between-hosts
    PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;wasm-tests"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 1800
)
set_tests_properties(rust-node-ui-events-test_slowest_is_shed
    PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;wasm-tests"
    RUN_SERIAL TRUE
    LABELS unstable
    TIMEOUT 1800
)

# The sign-up service's roads that act for a guest, against a page of
# another host (gofractally/psibase#3386; programs/psinode/tests/
# test_signup.py, the C++ node's test too), with psinoder as the node: no
# road takes a body a page can send without asking; a guest's cookie on a
# request that names another origin, or that a browser labels as another
# host's page's and that names none, is no guest; and the arrival road
# answers the invite's page by the sign-up's own cookie. Four cases of that
# file; its first (test_own_pages) is not among them: nobody has tried it on
# the Rust node.
add_test(
    NAME rust-node-signup-guest-roads
    COMMAND ${rust_node_python_test} --test test_signup --time-limit 900
            TestSignup.test_guest_roads_from_another_hosts_page
            TestSignup.test_guest_cookie_from_another_hosts_page_is_no_guest
            TestSignup.test_guest_cookie_by_another_hosts_page_that_names_no_origin
            TestSignup.test_arrival_goes_by_the_signups_own_cookie
)
set_tests_properties(rust-node-signup-guest-roads PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 1000
)

# The last step of a sign-in with `ifNoVisitor=1` in its form
# (gofractally/psibase#3532; programs/psinode/tests/test_sites.py, the C++
# node's test too), with psinoder as the node: the visitor's cookie is set
# only where the browser has none that stands, and a 200 means that one
# stands once the answer is taken. One case of that file, and the only entry
# that runs it where the C++ node is not built. No other case of the file is
# among the Rust node's entries. This one was entered by reading, and its
# first run is the first build that registers it.
add_test(
    NAME rust-node-accept-session-if-no-visitor
    COMMAND ${rust_node_python_test} --test test_sites --time-limit 600
            TestSites.test_accept_session_leaves_a_visitor_cookie_that_stands
)
set_tests_properties(rust-node-accept-session-if-no-visitor PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 700
)

# A query that names the block it wants to be answered at or after
# (gofractally/psibase#2425; programs/psinode/tests/test_at_least_block.py):
# held until the block is published or the wait ends, eight at a time for a
# session. The Rust node has it first: the file is not among the C++ node's
# tests until the C++ twin is there.
add_test(
    NAME rust-node-at-least-block
    COMMAND ${rust_node_python_test} --test test_at_least_block --time-limit 600
)
set_tests_properties(rust-node-at-least-block PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 700
)

# One execution's share of sequence numbers (gofractally/psibase#2655;
# programs/psinode/tests/test_sequence_share.py, the C++ node's test too):
# a real transaction through Transact, 1,024 calls applied and 1,025 not.
add_test(
    NAME rust-node-sequence-share
    COMMAND ${rust_node_python_test} --test test_sequence_share --time-limit 300
)
set_tests_properties(rust-node-sequence-share PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

# What a reply is stamped with, and a transaction pushed again byte for
# byte: answered from the record of its application, in the block it is in
# (gofractally/psibase#2368, #2419; programs/psinode/tests/test_block_stamp.py,
# the C++ node's test of the same, against the node's ordinary interface).
# About five minutes on the Rust node.
add_test(
    NAME rust-node-block-stamp
    COMMAND ${rust_node_python_test} --test test_block_stamp --time-limit 600
)
set_tests_properties(rust-node-block-stamp PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;wasm-tests"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 700
)

# Clients that go away with a reset, and a client that reads a large reply
# for longer than the idle time (gofractally/psibase#2440;
# programs/psinode/tests/test_disconnect.py, the C++ node's test of the
# same, written against the node's ordinary interface).
add_test(
    NAME rust-node-disconnect
    COMMAND ${rust_node_python_test} --test test_disconnect --time-limit 600
)
set_tests_properties(rust-node-disconnect PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 700
)

# A clean stop ends between blocks: pushes answered "applied" are in a block
# the node keeps and its peer gets (programs/psinode/tests/test_clean_stop.py,
# written against the node's ordinary interface; doc/consensus/leaving.md).
add_test(
    NAME rust-node-clean-stop
    COMMAND ${rust_node_python_test} --test test_clean_stop --time-limit 600
)
set_tests_properties(rust-node-clean-stop PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 700
)

# A request psinoder holds when it is told to stop is answered 503
# {"outcome":"wait_ended"} (programs/psinode/tests/test_wait_ended.py;
# packages/system/Transact/PUSH-LEVELS.md).
add_test(
    NAME rust-node-wait-ended
    COMMAND ${rust_node_python_test} --test test_wait_ended --time-limit 300
)
set_tests_properties(rust-node-wait-ended PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

# A query sent on receipt of the reply that says a transaction is in a
# block reads that block: psinoder holds what onBlock answers until the
# block is its head, on the producer and on a node that is sent the block
# (programs/psinode/tests/test_block_reply.py;
# packages/system/Transact/PUSH-LEVELS.md, N1). The other outcome of the
# hold, 503 {"outcome":"lost"} for an answer made in a block that never
# became the head, cannot be asked of a running node: it is
# a_reply_from_a_block_that_does_not_become_the_head_is_lost in
# node/psinode-native/tests/fork_db.rs, part of rust-node-crates.
add_test(
    NAME rust-node-block-reply
    COMMAND ${rust_node_python_test} --test test_block_reply --time-limit 300
)
set_tests_properties(rust-node-block-reply PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

# The node's file store (<db>/files, FileStore.hpp): a node-local service
# (x-ipfs) stores a block, it is one file under the service's name with
# the layout the C++ node has, and the reply that names it is sent from
# the file (programs/psinode/tests/test_file_store.py).
add_test(
    NAME rust-node-file-store
    COMMAND ${rust_node_python_test} --test test_file_store --time-limit 300
)
set_tests_properties(rust-node-file-store PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

add_test(
    NAME rust-node-frozen-sign-in
    COMMAND ${rust_node_python_test} --test test_frozen_sign_in --time-limit 600
)
set_tests_properties(rust-node-frozen-sign-in PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 700
)

# The node's vault (node/psinode/VAULT.md): the block-signing key is the
# vault's; the node holds its claim and produces while the vault is
# unlocked, holds none and produces nothing when started locked, and is
# stopped by a secret that does not unlock it. psinoder only: the C++
# node has no vault yet (programs/psinode/tests/test_vault.py).
add_test(
    NAME rust-node-vault
    COMMAND ${rust_node_python_test} --test test_vault --time-limit 300
)
set_tests_properties(rust-node-vault PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

# The host function `vault` as a node-local service calls it, on a node
# whose vault has not been made: the test service x-vaultask hands the
# node byte strings and both nodes answer them alike
# (programs/psinode/tests/test_vault_ask.py, the C++ node's test too).
add_test(
    NAME rust-node-vault-ask
    COMMAND ${rust_node_python_test} --test test_vault_ask --time-limit 300
)
set_tests_properties(rust-node-vault-ask PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;wasm-tests"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

# A reply whose body is stretches of files of the node's file store, sent
# in order as one body: the test service x-sendfile answers with the
# send-file header a test asks for (programs/psinode/tests/test_send_files.py).
add_test(
    NAME rust-node-send-files
    COMMAND ${rust_node_python_test} --test test_send_files --time-limit 300
)
set_tests_properties(rust-node-send-files PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;wasm-tests"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

# A P-384 key made by the command line signs a transaction that the
# verify-384 service accepts, on psinoder, on a chain that names VerifyP384;
# and a chain of the Minimal set has no verify-384 and refuses such a key as
# an account's (gofractally/psibase#2554;
# programs/psinode/tests/test_psibase.py). About 90 s.
add_test(
    NAME rust-node-sign-p384
    COMMAND ${rust_node_python_test} --test test_psibase --time-limit 300
            TestPsibase.test_sign_p384
            TestPsibase.test_p384_needs_its_verifier
)
set_tests_properties(rust-node-sign-p384 PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

# The command line against the node: a package whose file changed at the
# version installed is listed as changed, replaced once by `psibase upgrade`,
# and recorded with the new file's hash (gofractally/psibase#2556;
# programs/psinode/tests/test_psibase.py).
add_test(
    NAME rust-node-psibase-upgrade
    COMMAND ${rust_node_python_test} --test test_psibase --time-limit 300 TestPsibase.test_upgrade_changed_file
)
set_tests_properties(rust-node-psibase-upgrade PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 400
)

# psinoder with file loggers: made to log, its files rotated by size, by
# time and at its end (psinode/live/logging_live.py; psinode/LOGGING.md).
# The node's files are kept in ${CMAKE_BINARY_DIR}/rust-node-live/logging
# when it fails.
add_test(
    NAME rust-node-live-logging
    COMMAND ${rust_node_ci} logging --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures}
            --psinoder ${rust_node_tools}/psinoder --out ${CMAKE_BINARY_DIR}/rust-node-live/logging --time-limit 300
)
set_tests_properties(rust-node-live-logging PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 1800
)

# Mounts and readFile (rust/node/psinode/MOUNTS.md): psinoder with the
# harness's default config and with mounts of the script's own, files read
# through x-admin over HTTP and refused outside the mounts.
# psinode/live/mounts_live.py; its scratch directory is in
# <build>/rust-node-work and removed when it ends.
add_test(
    NAME rust-node-live-mounts
    COMMAND ${rust_node_ci} mounts --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures}
            --psinoder ${rust_node_tools}/psinoder --out ${CMAKE_BINARY_DIR}/rust-node-live/mounts --time-limit 1400
)
set_tests_properties(rust-node-live-mounts PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 1800
)

# A node that joins by state deltas itself (doc/consensus/state-deltas.md,
# section 12, "In the node"): psinoder nodes only, each reached through
# the unix socket in its directory, nothing on TCP.
# psinode/live/delta_join_live.py: one producer and joiners (killed part
# way, far behind, a wrong trusted block, a changed byte), a producer that
# joins, three and seven BFT producers; and phase `s`, a node whose store
# fails under it (PSINODE_RS_STORE_FAULT, the test build's `crash-points`)
# stops with status 1 and starts again. Its scratch directory is in <build>/rust-node-work
# and removed when it ends; the nodes' logs are kept in
# ${CMAKE_BINARY_DIR}/rust-node-live/delta-join when it fails.
add_test(
    NAME rust-node-live-delta-join
    COMMAND ${rust_node_ci} delta-join --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures}
            --psinoder ${rust_node_tools}/psinoder --pythonpath ${PSIBASE_PSIO_SOURCE_DIR}/python/src
            --out ${CMAKE_BINARY_DIR}/rust-node-live/delta-join --time-limit 3000
)
set_tests_properties(rust-node-live-delta-join PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 3300
)

# A chain started from a snapshot file serves the pages the chain it was
# cut from served (gofractally/psibase#3522): psinode/live/image_pages_live.py.
# One psinoder produces a chain booted with Minimal and is asked four
# addresses; psinoder-create-snapshot makes a file of its directory,
# psinoder-load-snapshot loads it into a new one, and a psinoder started
# there must answer the same four with the same bytes, at once and after a
# block of its own; a file made of ITS directory is loaded into a third, which
# must answer the first of them. Nothing on TCP. Its
# scratch directory is in <build>/rust-node-work and removed when it ends;
# the nodes' logs are kept in ${CMAKE_BINARY_DIR}/rust-node-live/image-pages
# when it fails.
add_test(
    NAME rust-node-live-image-pages
    COMMAND ${rust_node_ci} image-pages --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures}
            --psinoder ${rust_node_tools}/psinoder
            --out ${CMAKE_BINARY_DIR}/rust-node-live/image-pages --time-limit 600
)
set_tests_properties(rust-node-live-image-pages PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 900
)

# Attesting delta sets (doc/consensus/delta-set-attestation.md, section 9):
# psinode/live/delta_attest_live.py, psinoder nodes only, nothing on TCP.
# One producer and a follower, then three and seven BFT producers under
# transfers: every checkpoint is attested on every node with the id of the
# node's own set; six of seven still attest. With the attested join: an
# eighth node that trusts the chain's first block alone. Then `rotate`
# (three CFT producers get keys of their own, and then one of them takes
# another by its own takeKey: each producer takes a key at most once in the
# run, one after another, and no action changes every key at once any more,
# as gofractally/psibase#2496 ran it; the checkpoints around the change are
# attested. The phase was turned to this by reading on 27 December 2026 and
# has not run since: its first run is the next Linux build that registers
# this test) and `stopall` (seven BFT
# producers stopped one by one and started: one term, all sign,
# gofractally/psibase#2479); the two take about 3.5 minutes together.
add_test(
    NAME rust-node-live-delta-attest
    COMMAND ${rust_node_ci} delta-attest --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures}
            --psinoder ${rust_node_tools}/psinoder --pythonpath ${PSIBASE_PSIO_SOURCE_DIR}/python/src
            --out ${CMAKE_BINARY_DIR}/rust-node-live/delta-attest --time-limit 3000
)
set_tests_properties(rust-node-live-delta-attest PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 3300
)

# Configuration changes, restart and shutdown through x-admin
# (gofractally/psibase#2389; rust/node/psinode/ADMIN-CONFIG.md): one Rust
# node, no C++ node, psinode/live/admin_config_live.py. It needs the
# node-local services of this build and psinoder, nothing else.
add_test(
    NAME rust-node-live-admin-config
    COMMAND ${rust_node_ci} live ${rust_node_ci_inputs} --psinoder ${rust_node_tools}/psinoder
            --phase admin-config --out ${CMAKE_BINARY_DIR}/rust-node-live/admin-config --time-limit 600
)
# (77: this machine has no development certificate; the phase says so)
set_tests_properties(rust-node-live-admin-config PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools"
    LABELS rust-node
    TIMEOUT 900
    SKIP_RETURN_CODE 77
)

# The terminal client's live drivers (tools/landing/psicl-drivers.sh:
# wallet_test.py, pty_test.py, landing_many_apps.py) have NO entry here.
# The script starts and builds; two of its three drivers (wallet_test.py,
# pty_test.py) then end with "missing: ..." for want of the two modules
# of the app `www`, and this tree has no www crates (rust/psicl/dev-build.sh
# says the same), so an entry could only fail. The script stays for a
# tree that builds them; an entry returns with it, under the label `live`.

# The ignored tests of psinode-net/tests/live.rs, run by
# psinode-net/live/p2p_live.py against a node it boots (the Rust node: see
# the captures above; its plain TCP case is not run then). The script
# builds the test with cargo; the arguments name the target directory.
add_test(
    NAME rust-node-live-p2p
    COMMAND ${rust_node_ci} p2p --build ${CMAKE_BINARY_DIR} --fixtures ${rust_node_fixtures} --tools ${rust_node_tools}
            ${rust_node_capture_node}
            --out ${CMAKE_BINARY_DIR}/rust-node-live/p2p --time-limit 840
            --cargo-arg=--release --cargo-arg=--locked --cargo-arg=--target-dir --cargo-arg=${rust_node_target}
)
set_tests_properties(rust-node-live-p2p PROPERTIES
    FIXTURES_REQUIRED "rust-node-tools;rust-node-state-dump"
    RESOURCE_LOCK rust-node-target
    RUN_SERIAL TRUE
    LABELS rust-node
    TIMEOUT 3600
)

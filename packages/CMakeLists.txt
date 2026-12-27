enable_testing()

# The chain tests of the two package workspaces (`rs-test-<Name>`).
#
# Each workspace has ONE cargo target directory, and two builds into it at
# once can read an artifact the other is replacing. So the building is one
# step for each workspace, which holds that directory's lock:
#
#   rs-build-system-tests, rs-build-user-tests
#       `cargo-psibase test --no-run -p <every suite's crate>`: the
#       packages the suites boot, their test modules, and for each crate the
#       list of what was built (<crate>-tests.json beside the package index).
#
# and a suite is `cargo-psibase test --run-only -p <crate>`, which starts no
# cargo and writes nothing in the target directory: the suites hold no lock
# and run side by side (ctest -j). The build step is a fixture every suite
# requires, so ctest runs it first whichever suites are selected, and a
# suite does not run when it failed.
#
# add_cargo_psibase_test(<system|user> <Name> [manifest, from this directory])
function(add_cargo_psibase_test workspace name)
    if(ARGC GREATER 2)
        set(manifest ${CMAKE_CURRENT_SOURCE_DIR}/${ARGV2})
    else()
        set(manifest ${CMAKE_CURRENT_SOURCE_DIR}/${workspace}/${name}/service/Cargo.toml)
    endif()
    # The crate's name, which is how cargo is told what to build (-p).
    file(STRINGS ${manifest} crate-name REGEX "^name *= *\"[^\"]+\"" LIMIT_COUNT 1)
    string(REGEX REPLACE "^name *= *\"([^\"]+)\".*" "\\1" crate-name "${crate-name}")
    if(NOT crate-name)
        message(FATAL_ERROR "no package name in ${manifest}")
    endif()
    set_property(DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR} APPEND PROPERTY CARGO_PSIBASE_TEST_CRATES_${workspace} ${crate-name})
    if(workspace STREQUAL system)
        set(target-dir ${SYSTEM_WORKSPACE_TARGET})
    else()
        set(target-dir ${USER_WORKSPACE_TARGET})
    endif()
    add_test(
        NAME rs-test-${name}
        COMMAND ${PSIBASE_CARGO_PSIBASE} test --run-only -p ${crate-name} --target-dir ${target-dir} --psitest=${PSIBASE_TESTER_EXECUTABLE}
    )
    set_tests_properties(rs-test-${name} PROPERTIES FIXTURES_REQUIRED cargo-psibase-${workspace}-tests
        ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT}")
endfunction()

function(add_sys_cargo_psibase_test name)
    add_cargo_psibase_test(system ${name})
endfunction()

# The chain tests of a crate that is a WORKSPACE OF ITS OWN (a system
# service in Rust whose release profile and stack are its own:
# packages/system/<Package>/service-rs and what sits beside it). Such a
# crate is in neither package workspace, so one entry builds its test
# module and runs it, in a target directory of its own, whose lock it
# holds. The service a test chain runs is the one of this build's package
# (PSIBASE_DATADIR), not the crate as the entry compiles it.
#
# add_own_cargo_psibase_test(<Name> <manifest, from this directory>)
function(add_own_cargo_psibase_test name manifest)
    set(target-dir ${CMAKE_CURRENT_BINARY_DIR}/rs-test-${name}-target)
    add_test(
        NAME rs-test-${name}
        COMMAND ${PSIBASE_CARGO_PSIBASE} test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/${manifest} --target-dir ${target-dir} --psitest=${PSIBASE_TESTER_EXECUTABLE}
    )
    set_tests_properties(rs-test-${name} PROPERTIES
        RESOURCE_LOCK rs-test-${name}-target
        TIMEOUT 3600
        ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT}")
endfunction()

function(add_usr_cargo_psibase_test name)
    add_cargo_psibase_test(user ${name})
endfunction()

# The build step of a workspace's suites: call it after the last suite of
# that workspace is added. Further arguments are added to its environment
# (what a suite's tests read WHEN THEY ARE COMPILED goes here).
function(add_cargo_psibase_test_build workspace)
    get_property(crates DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR} PROPERTY CARGO_PSIBASE_TEST_CRATES_${workspace})
    set(packages)
    foreach(crate IN LISTS crates)
        list(APPEND packages -p ${crate})
    endforeach()
    if(workspace STREQUAL system)
        set(target-dir ${SYSTEM_WORKSPACE_TARGET})
    else()
        set(target-dir ${USER_WORKSPACE_TARGET})
    endif()
    add_test(
        NAME rs-build-${workspace}-tests
        COMMAND ${PSIBASE_CARGO_PSIBASE} test --no-run --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/${workspace}/Cargo.toml ${packages} --target-dir ${target-dir} --psitest=${PSIBASE_TESTER_EXECUTABLE}
    )
    # One build at a time in each target directory (and a first build of
    # every suite at once is long: its own time limit).
    set_tests_properties(rs-build-${workspace}-tests PROPERTIES
        FIXTURES_SETUP cargo-psibase-${workspace}-tests
        RESOURCE_LOCK cargo-psibase-${workspace}-target
        TIMEOUT 3600
        ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT};${ARGN}")
endfunction()

# The step's stamps, scripts and scratch are in the build directory. The
# file itself is where the packages take it from, beside the sources, and
# two build directories of one source tree share that place:
#
# - when the file is there and its hash is right, it is used as it is:
#   nothing is fetched and nothing is written;
# - when it is not, it is fetched into the build directory, checked, and
#   then put there under another name and renamed, so no build ever reads
#   half a file, whatever runs at the same moment.
#
# With the hash, what is shipped cannot change under a URL.
function(downloadThirdParty depName depUrl depSha256)
    get_filename_component(file ${depUrl} NAME)
    set(shared ${CMAKE_CURRENT_SOURCE_DIR}/common/resources/thirdParty/src/${file})
    set(present)
    if(EXISTS ${shared})
        file(SHA256 ${shared} present)
    endif()
    if(present STREQUAL depSha256)
        set(source ${shared})
        set(place "")
    else()
        set(source ${depUrl})
        set(fetched ${CMAKE_CURRENT_BINARY_DIR}/thirdParty/src/${file})
        string(MD5 build-id "${CMAKE_CURRENT_BINARY_DIR}")
        get_filename_component(shared-dir ${shared} DIRECTORY)
        set(place ${CMAKE_COMMAND} -E make_directory ${shared-dir}
            COMMAND sh -c "cmp -s \"$0\" \"$1\" || ( cp \"$0\" \"$1.$2.tmp\" && mv \"$1.$2.tmp\" \"$1\" )"
                ${fetched} ${shared} ${build-id})
    endif()
    ExternalProject_Add(
        ${depName}
        PREFIX ${CMAKE_CURRENT_BINARY_DIR}/thirdParty
        URL ${source}
        URL_HASH SHA256=${depSha256}
        DOWNLOAD_NO_EXTRACT 1
        CONFIGURE_COMMAND ""
        BUILD_COMMAND ""
        INSTALL_COMMAND "${place}"
        )
endfunction(downloadThirdParty)

add_subdirectory(local)
add_subdirectory(system)
add_subdirectory(user)
add_subdirectory(psibase_tests)

if(DEFINED IS_WASM)
    add_sys_cargo_psibase_test(AuthDyn)
    add_sys_cargo_psibase_test(AuthRecover)
    add_sys_cargo_psibase_test(Credentials)
    add_sys_cargo_psibase_test(StagedTx)
    add_sys_cargo_psibase_test(VirtualServer)
    add_sys_cargo_psibase_test(WsAuth)
    # Shared accounts (gofractally/psibase#2536): the basic auth service
    # (members with levels, proposals, the unsigned send, the definer's
    # door, its queries) and the registry of roles.
    add_sys_cargo_psibase_test(MultiAuth)
    add_sys_cargo_psibase_test(Roles)
    # The producers' own decisions (gofractally/psibase#2484): the tests
    # of the `producers` service (who decides, the counting, how a
    # decision ends, what is said) and of its query service
    # `producers+1` (who is answered what).
    add_own_cargo_psibase_test(Producers system/Producers/service-rs/Cargo.toml)
    add_own_cargo_psibase_test(ProducersQuery system/Producers/query-service/Cargo.toml)
    # More signature key types (gofractally/psibase#2554): each built verify
    # service run in verify mode. (The published vectors run natively:
    # `cargo test -p verify-p384-core --target <host>` in packages/system.)
    add_sys_cargo_psibase_test(VerifyP384)
    add_sys_cargo_psibase_test(VerifyFalcon)
    add_sys_cargo_psibase_test(VerifyMlDsa)

    add_usr_cargo_psibase_test(Branding)
    add_usr_cargo_psibase_test(BrotliSvc)
    add_usr_cargo_psibase_test(Escrow)
    add_usr_cargo_psibase_test(Mining)
    # The bridge on tester chains, with a stand-in for relay (its test package).
    add_usr_cargo_psibase_test(Bridge)
    add_usr_cargo_psibase_test(Evaluations)
    add_usr_cargo_psibase_test(Identity)
    # The file store on chain: handles against the IPFS tools' vectors,
    # reference counts, bounded release, and its query service over HTTP.
    add_usr_cargo_psibase_test(Ipfs)
    # The app store: who is listed, adding and removing, its queries over HTTP.
    add_usr_cargo_psibase_test(AppStore)
    add_usr_cargo_psibase_test(Profiles)
    # psi, the network's token as its issuer runs it, with the real token
    # service: every action and who may send it, the reserves-then-issue
    # order, the events against the queries, and the package's own site and
    # store listing.
    add_usr_cargo_psibase_test(Psi)
    # PowerPlay: a round's program installed and called as ordinary code and
    # compared with its reference, wins and what refuses them, the pot shared
    # by weight, the events against the queries, and the package's own site
    # and store listing.
    add_usr_cargo_psibase_test(PowerPlay)
    add_usr_cargo_psibase_test(Registry)
    add_usr_cargo_psibase_test(Subgroups)
    # The landing page's account: which apps it says are installed.
    add_usr_cargo_psibase_test(Www)
    # The key roots directory: who writes an account's row, its versions,
    # what it refuses, and its queries.
    add_usr_cargo_psibase_test(KeyRoots)
    # Chat's mailbox on chain: key rows, sealed mail, acknowledgements.
    add_usr_cargo_psibase_test(Chat)
    # The registry of hosts (who is one, its listing, domains and key, an
    # account's own list, deposits and notices) and the mailbox's entries
    # at a host. These ran by hand only.
    add_usr_cargo_psibase_test(Hosts)
    add_usr_cargo_psibase_test(Mailbox)
    # Mail's notices on chain: one for a pair, who clears, who is told.
    add_usr_cargo_psibase_test(Mail)
    # Union Vote, the auth service whose members vote by weight
    # (gofractally/psibase#2536) and the second service that writes to the
    # registry of roles: a motion passes by votes held, only members propose
    # and vote, the unsigned send, and what the registry is told. This ran
    # by hand only: no gate or train had it.
    add_usr_cargo_psibase_test(UnionVote)
    # x-files, the node-local file service: its crate is under local/ and
    # is a member of the user workspace, so it is built into that target
    # directory with the user suites.
    add_cargo_psibase_test(user XFiles local/XFiles/service/Cargo.toml)
    # x-notify, the node-local service that wakes devices for marked
    # events (gofractally/psibase#2854): in the user workspace as x-files
    # is. Its wake-ups are written down and their signatures checked: the
    # tester opens no socket.
    add_cargo_psibase_test(user XNotify local/XNotify/service/Cargo.toml)
    # The token ledger held to its model on a simulated chain, its reads
    # for other services, and its history read from a long table.
    add_usr_cargo_psibase_test(Tokens)
    # Their own chain tests, which were run by hand only.
    add_usr_cargo_psibase_test(Nft)
    # Sign-up funding and the network token's creation (two chain tests
    # that no target ran).
    add_usr_cargo_psibase_test(Genesis)
    # Merkle receipts and the range tree (gofractally/psibase#2447, #2448)
    add_usr_cargo_psibase_test(Merkle)
    # Relay between two tester chains (gofractally/psibase#2448): the tests
    # are in the crate of its test service, rly-echo.
    add_cargo_psibase_test(user Relay user/Relay/test-service/echo/Cargo.toml)
    # Favor's chain tests, and with them a gift invite from end to end
    # (invite_tests.rs): the account an invite makes is funded, has its
    # inviter as recovery partner, and only the inviter is told that the
    # invite was used (gofractally/psibase#2532). They were run by hand only.
    # UNLIKE THE OTHERS they are given the service as the build made it, two
    # files the tests read when they are compiled (FAVOR_TEST_SERVICE,
    # FAVOR_TEST_QUERY_SERVICE): favor.wasm and r-favor.wasm of the user
    # workspace's target directory, where the build of the Favor package
    # leaves them. (One more case, the upgrade from a live chain's code, says
    # SKIPPED without FAVOR_TEST_OLD_DIR.) The tests are compiled by the
    # user workspace's build step, so the two are in ITS environment, below.
    add_usr_cargo_psibase_test(Favor)
    # Ex, the new exchange: the shared vectors played on a chain with the
    # real token service, the direct tests (who may do what, custody, the
    # queries) and the index service's (tape, candles, the worst record
    # within its gas). The vector tests are listed when the crate is built
    # (Ex/service/build.rs reads Ex/vectors).
    add_usr_cargo_psibase_test(Ex)
    # Four services whose chain tests had no entry (found by a count of the
    # crates with tests and no ctest entry; they pass under the tester).
    add_usr_cargo_psibase_test(Contacts)
    add_usr_cargo_psibase_test(Forum)
    add_usr_cargo_psibase_test(SingleProd)
    add_usr_cargo_psibase_test(Teams)

    add_cargo_psibase_test_build(system)
    add_cargo_psibase_test_build(user
        FAVOR_TEST_SERVICE=${USER_WORKSPACE_TARGET}/wasm32-wasip1/release/favor.wasm
        FAVOR_TEST_QUERY_SERVICE=${USER_WORKSPACE_TARGET}/wasm32-wasip1/release/r-favor.wasm)

    add_test(
        NAME supervisor-ui-vitest
        COMMAND yarn workspace @psibase/supervisor-ui test
        WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/..
    )
endif()

if(DEFINED IS_WASM)
    install(DIRECTORY system/Accounts/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/AuthAny/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/AuthNone/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/AuthDelegate/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/AuthSig/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/Credentials/service/cpp/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/HttpServer/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/Producers/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/SetCode/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/StagedTx/service/cpp/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/Transact/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/VerifyBr1/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/VerifyK1/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/VerifyR1/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/VirtualServer/service/cpp/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY system/WsAuth/service/cpp/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    
    install(DIRECTORY user/BrotliSvc/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/CommonApi/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Events/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Explorer/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Identity/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Invite/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Nft/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Sites/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Tokens/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
endif()

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

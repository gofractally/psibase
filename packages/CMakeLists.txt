enable_testing()

function(add_sys_cargo_psibase_test name)
    add_test(
        NAME rs-test-${name}
        COMMAND ${ROOT_BINARY_DIR}/rust/release/cargo-psibase test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/system/${name}/service/Cargo.toml --target-dir ${SYSTEM_WORKSPACE_TARGET} --psitest=${PSIBASE_TESTER_EXECUTABLE}
    )
    # These tests build into one cargo target directory. Two of them run
    # at once (ctest -j) build the same crates there, and one can read an
    # artifact the other is replacing: so one at a time in each directory.
    set_tests_properties(rs-test-${name} PROPERTIES RESOURCE_LOCK cargo-psibase-system-target
        ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT}")
endfunction()

function(add_usr_cargo_psibase_test name)
    add_test(
        NAME rs-test-${name}
        COMMAND ${ROOT_BINARY_DIR}/rust/release/cargo-psibase test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/user/${name}/service/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET} --psitest=${PSIBASE_TESTER_EXECUTABLE}
    )
    # One at a time in the user target directory, for the reason above.
    set_tests_properties(rs-test-${name} PROPERTIES RESOURCE_LOCK cargo-psibase-user-target
        ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT}")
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
    # More signature key types (gofractally/psibase#2554): each built verify
    # service run in verify mode. (The published vectors run natively:
    # `cargo test -p verify-p384-core --target <host>` in packages/system.)
    add_sys_cargo_psibase_test(VerifyP384)
    add_sys_cargo_psibase_test(VerifyFalcon)
    add_sys_cargo_psibase_test(VerifyMlDsa)

    add_usr_cargo_psibase_test(Branding)
    add_usr_cargo_psibase_test(BrotliSvc)
    add_usr_cargo_psibase_test(DiffAdjust)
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
    # is a member of the user workspace, so it builds into that target
    # directory and waits its turn there.
    add_test(
        NAME rs-test-XFiles
        COMMAND ${ROOT_BINARY_DIR}/rust/release/cargo-psibase test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/local/XFiles/service/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET} --psitest=${PSIBASE_TESTER_EXECUTABLE}
    )
    set_tests_properties(rs-test-XFiles PROPERTIES RESOURCE_LOCK cargo-psibase-user-target
        ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT}")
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
    add_test(
        NAME rs-test-Relay
        COMMAND ${ROOT_BINARY_DIR}/rust/release/cargo-psibase test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/user/Relay/test-service/echo/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET} --psitest=${PSIBASE_TESTER_EXECUTABLE}
    )
    set_tests_properties(rs-test-Relay PROPERTIES RESOURCE_LOCK cargo-psibase-user-target
        ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT}")
    # Favor's chain tests, and with them a gift invite from end to end
    # (invite_tests.rs): the account an invite makes is funded, has its
    # inviter as recovery partner, and only the inviter is told that the
    # invite was used (gofractally/psibase#2532). They were run by hand only.
    # UNLIKE THE OTHERS they are given the service as the build made it, two
    # files the tests read when they are compiled (FAVOR_TEST_SERVICE,
    # FAVOR_TEST_QUERY_SERVICE): favor.wasm and r-favor.wasm of the user
    # workspace's target directory, where the build of the Favor package
    # leaves them. (One more case, the upgrade from a live chain's code, says
    # SKIPPED without FAVOR_TEST_OLD_DIR.)
    add_usr_cargo_psibase_test(Favor)
    set_property(TEST rs-test-Favor APPEND PROPERTY ENVIRONMENT
        FAVOR_TEST_SERVICE=${USER_WORKSPACE_TARGET}/wasm32-wasip1/release/favor.wasm
        FAVOR_TEST_QUERY_SERVICE=${USER_WORKSPACE_TARGET}/wasm32-wasip1/release/r-favor.wasm)
    # The exchange holds users' funds: its chain tests (custody against the
    # token ledger, the matcher, margin, stops, the seeded sequence that sums
    # its accounts after every action, the first review's cases) run here.
    add_usr_cargo_psibase_test(Exchange)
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

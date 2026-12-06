enable_testing()

function(add_sys_cargo_psibase_test name)
    add_test(
        NAME rs-test-${name}
        COMMAND ${ROOT_BINARY_DIR}/rust/release/cargo-psibase test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/system/${name}/service/Cargo.toml --target-dir ${SYSTEM_WORKSPACE_TARGET} --psitest=${ROOT_BINARY_DIR}/psitest
    )
endfunction()

function(add_usr_cargo_psibase_test name)
    add_test(
        NAME rs-test-${name}
        COMMAND ${ROOT_BINARY_DIR}/rust/release/cargo-psibase test --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/user/${name}/service/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET} --psitest=${ROOT_BINARY_DIR}/psitest
    )
endfunction()

function(downloadThirdParty depName depUrl)
    ExternalProject_Add(
        ${depName}
        PREFIX ${CMAKE_CURRENT_SOURCE_DIR}/common/resources/thirdParty
        URL ${depUrl}
        DOWNLOAD_NO_EXTRACT 1
        CONFIGURE_COMMAND ""
        BUILD_COMMAND ""
        INSTALL_COMMAND ""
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

    add_usr_cargo_psibase_test(Branding)
    add_usr_cargo_psibase_test(BrotliSvc)
    add_usr_cargo_psibase_test(Chainmail)
    add_usr_cargo_psibase_test(DiffAdjust)
    add_usr_cargo_psibase_test(Escrow)
    add_usr_cargo_psibase_test(Evaluations)
    add_usr_cargo_psibase_test(FaucetTok)
    add_usr_cargo_psibase_test(Fractals)
    add_usr_cargo_psibase_test(Guilds)
    add_usr_cargo_psibase_test(Identity)
    # The file store on chain: handles against the IPFS tools' vectors,
    # reference counts, bounded release, and its query service over HTTP.
    add_usr_cargo_psibase_test(Ipfs)
    add_usr_cargo_psibase_test(NameMarket)
    add_usr_cargo_psibase_test(Profiles)
    add_usr_cargo_psibase_test(Registry)
    add_usr_cargo_psibase_test(Subgroups)
    add_usr_cargo_psibase_test(TokenStream)
    add_usr_cargo_psibase_test(TokenSwap)
    add_usr_cargo_psibase_test(Tokens)
    # The token ledger held to its model on a simulated chain, its reads
    # for other services, and its history read from a long table.
    add_usr_cargo_psibase_test(Tokens2)
    # Their own chain tests, which were run by hand only.
    add_usr_cargo_psibase_test(Nft)
    add_usr_cargo_psibase_test(Symbol)
    # Sign-up funding and the network token's creation (two chain tests
    # that no target ran).
    add_usr_cargo_psibase_test(Genesis)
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
    install(DIRECTORY user/Symbol/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Tokens/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY user/Tokens2/include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")
endif()

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

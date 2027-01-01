function(add suffix)
    add_system_service("${suffix}" GetUser GetUser.cpp)
    add_system_service("${suffix}" VerifyFlagsService VerifyFlagsService.cpp)
    add_system_service("${suffix}" PqlOnly PqlOnly.cpp)
    # Services of the tests: built by the target wasm-tests (wasm/CMakeLists.txt)
    wasm_test_only_service(GetUser${suffix})
    wasm_test_only_service(VerifyFlagsService${suffix})
    wasm_test_only_service(PqlOnly${suffix})
endfunction(add)

if(DEFINED IS_WASM)
    conditional_add()
    add_system_test(Transact Transact-test.cpp)
    # Transact-test.cpp holds two files to what the query service answers:
    # ../schema.bin (the schema a reader's queries are prepared against at
    # build time) and vectors/transact-pql.json (the packed request and
    # answer of the read of who bills). The test reads them where they are
    # in the source tree, and a run with PSIO_WRITE_FIXTURES=1 in its
    # environment writes them there.
    foreach(suffix "" "-debug")
        if(TARGET Transact-test${suffix})
            target_compile_definitions(Transact-test${suffix} PRIVATE
                TRANSACT_TEST_DIR="${CMAKE_CURRENT_SOURCE_DIR}")
        endif()
    endforeach()
    # The records of the billing interface, as bytes (the case "The records
    # of the billing interface are the bytes of the vectors"). The Rust
    # reader is rust/psibase/tests/billing_interface_cases.rs.
    configure_file(${ROOT_SOURCE_DIR}/doc/consensus/vectors/billing-interface.json ${ROOT_BINARY_DIR}/billing-interface.json COPYONLY)
endif()

# A callback of r-transact that fails (runs out of memory, traps) leaves
# whoever waits for the transaction without an answer; the node logs it and
# goes on, so no assertion inside a test sees it. This runs the push-level
# cases and the largest transactions a chain accepts, and fails on the log
# line (gofractally/psibase#2419).
if(DEFINED IS_WASM AND BUILD_RELEASE_WASM)
    add_test(
        NAME t-Transact-push-callbacks
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND ${PSIBASE_TESTER_EXECUTABLE} -v Transact-test.wasm "push_transaction*"
    )
    set_tests_properties(t-Transact-push-callbacks PROPERTIES
        ENVIRONMENT "NODE_PATH=dist;${PSIBASE_TESTER_ENVIRONMENT}"
        FAIL_REGULAR_EXPRESSION "onTransaction failed;onBlock failed"
        FIXTURES_REQUIRED wasm-tests)
endif()

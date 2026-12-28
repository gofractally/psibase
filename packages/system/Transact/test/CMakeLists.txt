function(add suffix)
    add_system_service("${suffix}" GetUser GetUser.cpp)
    add_system_service("${suffix}" VerifyFlagsService VerifyFlagsService.cpp)
    # Services of the tests: built by the target wasm-tests (wasm/CMakeLists.txt)
    wasm_test_only_service(GetUser${suffix})
    wasm_test_only_service(VerifyFlagsService${suffix})
endfunction(add)

if(DEFINED IS_WASM)
    conditional_add()
    add_system_test(Transact Transact-test.cpp)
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

function(add suffix)
    add_user_service("${suffix}" Events-TestService TestService.cpp)
    # A service of the tests: built by the target wasm-tests (wasm/CMakeLists.txt)
    wasm_test_only_service(Events-TestService${suffix})
endfunction(add)

conditional_add()

add_user_test(Events EventsTest.cpp)

function(add suffix)
    add_local_service("${suffix}" XKeysCaller XKeysCaller.cpp)
    target_link_libraries(XKeysCaller${suffix} PUBLIC Spki${suffix})
    # A service of the tests: built by the target wasm-tests (wasm/CMakeLists.txt)
    wasm_test_only_service(XKeysCaller${suffix})
endfunction(add)

conditional_add()

add_local_test(XKeys XKeys-test.cpp)

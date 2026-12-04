function(add suffix)
    add_executable(VerifyBls${suffix} src/VerifyBls.cpp)
    target_mapped_include_directories(VerifyBls${suffix} PUBLIC include)
    target_link_libraries(VerifyBls${suffix} PUBLIC services_system${suffix} psibase-service-simple-malloc${suffix})

    # blst only; see the root CMakeLists.txt. The pairing keeps its
    # intermediate values on the stack.
    target_include_directories(VerifyBls${suffix} PUBLIC ${ROOT_BINARY_DIR}/wasm/deps/include)
    target_link_libraries(VerifyBls${suffix} PUBLIC -lblst exception-stub${suffix} -Wl,-z,stack-size=65536)
    set_target_properties(VerifyBls${suffix} PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    psibase_schema(VerifyBls${suffix} OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
endfunction(add)

add_subdirectory(test)

conditional_add()

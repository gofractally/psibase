function(add suffix)
    foreach(stub InviteStub InviteStubRaw)
        add_executable(${stub}${suffix} ${stub}.cpp)
        target_link_libraries(${stub}${suffix} PUBLIC services_system${suffix} services_user${suffix} services_local psibase-service${suffix})
        set_target_properties(${stub}${suffix} PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
        wasm_test_only(${stub}${suffix})
    endforeach()
endfunction(add)

conditional_add()

add_local_test(XSignup XSignup-test.cpp)

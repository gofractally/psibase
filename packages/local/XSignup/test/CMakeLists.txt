function(add suffix)
    add_executable(InviteStub${suffix} InviteStub.cpp)
    target_link_libraries(InviteStub${suffix} PUBLIC services_system${suffix} services_user${suffix} services_local psibase-service${suffix})
    set_target_properties(InviteStub${suffix} PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    wasm_test_only(InviteStub${suffix})
endfunction(add)

conditional_add()

add_local_test(XSignup XSignup-test.cpp)

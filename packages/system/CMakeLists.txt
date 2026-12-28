# A service of the wasm project. Its schema is generated, and the module is
# part of the default build, unless the service is written in Rust too and
# the build packs that form (psibase_cpp_form, wasm/CMakeLists.txt).
function(add_system_service suffix name)
    add_executable(${name}${suffix} ${ARGN})
    target_mapped_include_directories(${name}${suffix} PUBLIC include)
    target_link_libraries(${name}${suffix} PUBLIC services_system${suffix} services_local psibase-service-simple-malloc${suffix})
    set_target_properties(${name}${suffix} PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    psibase_cpp_form(${name}${suffix} ${name})
endfunction()

function(add_system_service_full_malloc suffix name)
    add_executable(${name}${suffix} ${ARGN})
    target_mapped_include_directories(${name}${suffix} PUBLIC include)
    target_link_libraries(${name}${suffix} PUBLIC services_system${suffix} services_local psibase-service${suffix})
    set_target_properties(${name}${suffix} PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    psibase_cpp_form(${name}${suffix} ${name})
endfunction()

function(add_system_test_impl suffix name)
    set(TARGET ${name}-test${suffix})
    add_executable(${TARGET} ${ARGN})
    target_include_directories(${TARGET} PUBLIC
      ../include
     ${CMAKE_CURRENT_LIST_DIR})
    target_link_libraries(${TARGET} services_system${suffix} services_user${suffix} services_test psitestlib${suffix} catch2)
    set_target_properties(${TARGET} PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    # Built by the target wasm-tests, not by the default build (wasm/CMakeLists.txt)
    wasm_test_only(${TARGET})
endfunction()

function(add_system_test_release name)
    if(BUILD_RELEASE_WASM)
        add_system_test_impl("" ${name} ${ARGN})
        add_wasm_test(${name}-test)
    endif()
endfunction()

function(add_system_test_debug name)
    if(BUILD_DEBUG_WASM)
        add_system_test_impl("-debug" ${name} ${ARGN})
    endif()
endfunction()

function(add_system_test name)
    add_system_test_release(${name} ${ARGN})
    add_system_test_debug(${name} ${ARGN})
endfunction()

function(add suffix)
    add_library(services_system${suffix} INTERFACE)
    target_mapped_include_directories(services_system${suffix} INTERFACE
        Accounts/include
        AuthDelegate/include
        AuthAny/include
        AuthNone/include
        AuthSig/include
        CpuLimit/include
        Credentials/service/cpp/include
        Db/include
        Producers/include
        HttpServer/include
        SetCode/include
        StagedTx/service/cpp/include
        Transact/include
        VerifyBls/include
        VerifyBr1/include
        VerifyK1/include
        VerifyR1/include
        VirtualServer/service/cpp/include
    )
endfunction(add)

add("")
add("-debug")

if(DEFINED IS_WASM)
    add_subdirectory(Accounts)
    add_subdirectory(AuthDelegate)
    add_subdirectory(AuthAny)
    add_subdirectory(AuthNone)
    add_subdirectory(AuthSig)
    add_subdirectory(CpuLimit)
    add_subdirectory(Db)
    add_subdirectory(Producers)
    add_subdirectory(HttpServer)
    add_subdirectory(SetCode)
    add_subdirectory(Transact)
    add_subdirectory(VerifyBls)
    add_subdirectory(VerifyBr1)
    add_subdirectory(VerifyK1)
    add_subdirectory(VerifyR1)

    add_subdirectory(Credentials/service/cpp/test)
    add_subdirectory(StagedTx/service/cpp/test)
    add_subdirectory(VirtualServer/service/cpp/test)
endif()

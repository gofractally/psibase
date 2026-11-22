add_compile_options( -Wall -Wstrict-aliasing -fstrict-aliasing )

if(DEFINED IS_NATIVE)
    find_package(Threads REQUIRED)
    add_executable(psio-tests
        graphql.cpp
        test_fracpack.cpp
        test_bool.cpp
        test_char.cpp
        test_int8.cpp
        test_int16.cpp
        test_int32.cpp
        test_int64.cpp
        test_float.cpp
        test_struct.cpp
        test_std_array.cpp
        test_chrono.cpp
        test_view.cpp
        test_schema.cpp
        test_key.cpp
    )
    target_link_libraries(psio-tests psio1 Catch2::Catch2WithMain Threads::Threads )

    add_executable(generate_test_data generate_test_data.cpp)
    target_link_libraries(generate_test_data psio1)
endif()

if(DEFINED IS_WASM)
    add_executable(psio-tests
        graphql.cpp
    )
    target_link_libraries(psio-tests psio1 catch2 boost psitestlib )
endif()

set_target_properties(psio-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})

native_and_wasm_test(psio-tests)

# PSIO1_REFLECT'd types as canonical PSIO records, encoded as PSSZ.
if(DEFINED IS_NATIVE)
    add_executable(psio-canonical-bridge-tests canonical_bridge_tests.cpp)
    target_link_libraries(psio-canonical-bridge-tests psio1 psibase-canonical-psio)
    set_target_properties(psio-canonical-bridge-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    add_test(NAME n-psio-canonical-bridge-tests COMMAND psio-canonical-bridge-tests)
endif()
if(DEFINED IS_WASM)
    add_executable(psio-canonical-bridge-tests canonical_bridge_tests.cpp)
    target_link_libraries(psio-canonical-bridge-tests psio1 psibase-canonical-psio boost psitestlib)
    set_target_properties(psio-canonical-bridge-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    native_and_wasm_test(psio-canonical-bridge-tests)
endif()

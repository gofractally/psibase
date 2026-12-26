function(add suffix)
    add_local_service("${suffix}" XAdmin src/XAdmin.cpp src/AdminLogin.cpp src/Handover.cpp)
    # The direct admin's passkey is checked here, with no other service: the
    # P-256 code of verify-r1, on Botan's fixed-size curve arithmetic. Those
    # headers are Botan's internal ones; see packages/system/VerifyR1.
    target_include_directories(XAdmin${suffix} PRIVATE
        ${ROOT_BINARY_DIR}/wasm/deps/include/botan-3
        ${ROOT_BINARY_DIR}/wasm/deps/include/botan-3-internal)
    # The internal headers include public ones that say, by #pragma message,
    # that they will be made internal.
    target_compile_options(XAdmin${suffix} PRIVATE "-Wno-#pragma-messages")
    # The proof that comes back with a person's keys for the producer's
    # account is checked here too (src/HandoverProof.hpp): secp256k1, on
    # libsecp256k1 as verify-k1 has it; see packages/system/VerifyK1.
    target_include_directories(XAdmin${suffix} PRIVATE ${ROOT_BINARY_DIR}/wasm/deps/include)
    target_compile_definitions(XAdmin${suffix} PRIVATE SECP256K1_STATIC)
    # Setting up the curve needs more stack than a service has by default.
    target_link_libraries(XAdmin${suffix} PUBLIC -lbotan-3 -lsecp256k1 exception-stub${suffix} -Wl,-z,stack-size=32768)
endfunction(add)

conditional_add()

add_subdirectory(test)

install(DIRECTORY include/ TYPE INCLUDE FILES_MATCHING PATTERN "*.hpp")

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

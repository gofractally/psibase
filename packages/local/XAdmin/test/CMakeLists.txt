add_local_test(XAdmin XAdmin-test.cpp)

# The test makes the box an admin passkey's unlock secret travels in
# (VaultBox.hpp): P-256 from Botan's curve arithmetic, as the service's own
# check of a passkey has it.
foreach(suffix "" "-debug")
    if(TARGET XAdmin-test${suffix})
        target_include_directories(XAdmin-test${suffix} PRIVATE
            ${ROOT_BINARY_DIR}/wasm/deps/include/botan-3
            ${ROOT_BINARY_DIR}/wasm/deps/include/botan-3-internal)
        # The internal headers include public ones that say, by #pragma
        # message, that they will be made internal.
        target_compile_options(XAdmin-test${suffix} PRIVATE "-Wno-#pragma-messages")
        # And it checks the proof that comes back with a person's keys as
        # the service does (src/HandoverProof.hpp), on libsecp256k1.
        target_include_directories(XAdmin-test${suffix} PRIVATE ${ROOT_BINARY_DIR}/wasm/deps/include)
        target_compile_definitions(XAdmin-test${suffix} PRIVATE SECP256K1_STATIC)
        target_link_libraries(XAdmin-test${suffix} -lbotan-3 -lsecp256k1)
    endif()
endforeach()

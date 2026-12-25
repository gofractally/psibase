add_local_test(XAdmin XAdmin-test.cpp)

# What is made from an admin's secret key (gofractally/psibase#3019) is read
# from the one vector file, which the node's vault crate writes and the admin
# page's test and the node's read too: the test reads it beside itself.
configure_file(${ROOT_SOURCE_DIR}/rust/node/psinode-vault/admin-key-vectors.json
               ${ROOT_BINARY_DIR}/admin-key-vectors.json COPYONLY)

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

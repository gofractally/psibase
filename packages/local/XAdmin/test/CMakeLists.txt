add_local_test(XAdmin XAdmin-test.cpp)

# The test makes the box an admin passkey's unlock secret travels in
# (VaultBox.hpp): P-256 from Botan's curve arithmetic, as the service's own
# check of a passkey has it.
foreach(suffix "" "-debug")
    if(TARGET XAdmin-test${suffix})
        target_include_directories(XAdmin-test${suffix} PRIVATE
            ${ROOT_BINARY_DIR}/wasm/deps/include/botan-3
            ${ROOT_BINARY_DIR}/wasm/deps/include/botan-3-internal)
        target_link_libraries(XAdmin-test${suffix} -lbotan-3)
    endif()
endforeach()

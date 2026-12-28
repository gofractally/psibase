function(add suffix)
    # The service that runs is the Rust one (service-rs). Its C++ build,
    # src/AuthSig.cpp, is out of the build: it reads a claim's first member
    # as an account, and a claim names its code by the code's hash.
    add_system_service("${suffix}" RAuthSig src/RAuthSig.cpp)
    
    # The public key type. It does not use Botan.
    add_library(Spki${suffix} src/Spki.cpp)
    target_link_libraries(Spki${suffix} PUBLIC services_system${suffix} psibase${suffix} exception-stub${suffix})
    target_include_directories(Spki${suffix} PUBLIC include)
    target_link_options(Spki${suffix} PUBLIC 
        -Wl,-z,stack-size=32768
    )

    add_library(PrivateKeyInfo${suffix} src/PrivateKeyInfo.cpp)
    target_link_libraries(PrivateKeyInfo${suffix} PUBLIC -lbotan-3 services_system${suffix} psibase${suffix} exception-stub${suffix})
    target_include_directories(PrivateKeyInfo${suffix} PUBLIC ${ROOT_BINARY_DIR}/wasm/deps/include/botan-3 include)

    target_link_libraries(RAuthSig${suffix} PUBLIC Spki${suffix})

    install(TARGETS Spki${suffix} PrivateKeyInfo${suffix} ARCHIVE COMPONENT libpsibase)

endfunction(add)

add_subdirectory(test)

conditional_add()

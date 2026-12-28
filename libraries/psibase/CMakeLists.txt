if(BUILD_STATIC)
    set(OPENSSL_USE_STATIC_LIBS TRUE)
    set(ZLIB_USE_STATIC_LIBS)
endif()
find_package(OpenSSL REQUIRED Crypto)
include("${CMAKE_CURRENT_LIST_DIR}/../../cmake/PsibaseOpenSSLVersion.cmake")
psibase_check_openssl_version()
find_package(ZLIB REQUIRED)

function(add suffix)
    add_library(psibase${suffix})
    target_link_libraries(psibase${suffix} PUBLIC psio::psio rapidjson boost OpenSSL::Crypto ZLIB::ZLIB services_system${suffix} services_user${suffix} services_local)
    target_sources(psibase${suffix} PRIVATE
        common/src/api.cpp
        common/src/base64.cpp
        common/src/block.cpp
        common/src/blockStore.cpp
        common/src/crypto.cpp
        common/src/db.cpp
        common/src/indexRequests.cpp
        common/src/KvMerkle.cpp
        common/src/nativeTables.cpp
        common/src/pem.cpp
        common/src/Rpc.cpp
        common/src/SocketInfo.cpp
        common/src/schema.cpp
        common/src/trace.cpp
        common/src/TransactionTree.cpp
        common/src/jwt.cpp
        common/src/serviceEntry.cpp
        common/src/package.cpp
        common/src/siteFiles.cpp
        common/src/semver.cpp
        common/src/zip.cpp
        common/src/fileUtil.cpp
        common/src/WebSocket.cpp
        common/src/HttpHeaders.cpp
        common/src/usage.cpp
        common/src/wif.cpp
    )

    if(DEFINED IS_WASM)
        target_sources(psibase${suffix} PRIVATE common/src/codecAbort.cpp)
        find_package(Catch2 3 REQUIRED)
        target_link_libraries(psibase${suffix} PUBLIC wasm-base${suffix})
        target_mapped_include_directories(psibase${suffix} PUBLIC common/include wasm32-psibase)

        # (The two libraries below are a copy of the SDK's with objects of
        # the tree put in. They depend on the object files themselves: the
        # name of an object library alone only orders the build, and the
        # library was not made again when its object changed.)
        add_library(simple-malloc-objects${suffix} OBJECT service/src/simple_malloc.cpp)
        target_link_libraries(simple-malloc-objects${suffix} PUBLIC wasm-base${suffix})
        add_custom_target(c-simple-malloc${suffix} ALL DEPENDS libc-simple-malloc${suffix}.a)
        add_custom_command(
            OUTPUT libc-simple-malloc${suffix}.a
            DEPENDS simple-malloc-objects${suffix} $<TARGET_OBJECTS:simple-malloc-objects${suffix}>
            COMMAND cp ${WASI_SDK_PREFIX}/share/wasi-sysroot/lib/wasm32-wasip1/libc.a libc-simple-malloc${suffix}.a
            COMMAND ${WASI_SDK_PREFIX}/bin/llvm-ar d libc-simple-malloc${suffix}.a dlmalloc.o
            COMMAND ${WASI_SDK_PREFIX}/bin/llvm-ar rs libc-simple-malloc${suffix}.a $<TARGET_OBJECTS:simple-malloc-objects${suffix}>
            COMMAND_EXPAND_LISTS
        )

        add_library(c++abi-objects${suffix} OBJECT service/src/abort_message.cpp)
        target_link_libraries(c++abi-objects${suffix} PUBLIC wasm-base${suffix})
        add_custom_target(c++abi-replacements${suffix} ALL DEPENDS libc++abi-replacements${suffix}.a)
        add_custom_command(
            OUTPUT libc++abi-replacements${suffix}.a
            DEPENDS c++abi-objects${suffix} $<TARGET_OBJECTS:c++abi-objects${suffix}>
            COMMAND cp ${WASI_SDK_PREFIX}/share/wasi-sysroot/lib/wasm32-wasip1/libc++abi.a libc++abi-replacements${suffix}.a
            # The SDK's own abort message leaves the copy, as dlmalloc leaves
            # the copy of libc: with both in the library the linker takes
            # the first, which is the SDK's, and with it the printf family.
            COMMAND ${WASI_SDK_PREFIX}/bin/llvm-ar d libc++abi-replacements${suffix}.a abort_message.cpp.o
            COMMAND ${WASI_SDK_PREFIX}/bin/llvm-ar rs libc++abi-replacements${suffix}.a $<TARGET_OBJECTS:c++abi-objects${suffix}>
        )

        # libc++'s abort without the printf family (verbose_abort_message.cpp).
        # A library of its own, and not a file of psibase-service-base,
        # because it must stand BEFORE -lc++ on a service's link line:
        # libc++ has a weak definition, and of two libraries that have one
        # the linker takes the first. psibase-service-base does not always
        # stand there: a service that also links a library which links
        # psibase-service-base (events-common) gets it after -lc++.
        add_library(psibase-service-verbose-abort${suffix} service/src/verbose_abort_message.cpp)
        target_link_libraries(psibase-service-verbose-abort${suffix} PUBLIC wasm-base${suffix})

        add_library(psibase-service-wasi-polyfill${suffix})
        target_link_libraries(psibase-service-wasi-polyfill${suffix} PUBLIC wasm-base${suffix})
        target_sources(psibase-service-wasi-polyfill${suffix} PRIVATE
            service/src/ossl.c
            service/src/time.c
            service/src/wasi-polyfill/__wasi_clock_time_get.cpp
            service/src/wasi-polyfill/__wasi_environ_get.cpp
            service/src/wasi-polyfill/__wasi_environ_sizes_get.cpp
            service/src/wasi-polyfill/__wasi_fd_fdstat_get.cpp
            service/src/wasi-polyfill/__wasi_fd_fdstat_set_flags.cpp
            service/src/wasi-polyfill/__wasi_fd_filestat_get.cpp
            service/src/wasi-polyfill/__wasi_fd_prestat_get.cpp
            service/src/wasi-polyfill/__wasi_fd_prestat_dir_name.cpp
            service/src/wasi-polyfill/__wasi_fd_close.cpp
            service/src/wasi-polyfill/__wasi_fd_read.cpp
            service/src/wasi-polyfill/__wasi_fd_readdir.cpp
            service/src/wasi-polyfill/__wasi_fd_seek.cpp
            service/src/wasi-polyfill/__wasi_fd_write.cpp
            service/src/wasi-polyfill/__wasi_path_filestat_get.cpp
            service/src/wasi-polyfill/__wasi_path_open.cpp
            service/src/wasi-polyfill/__wasi_proc_exit.cpp
            service/src/wasi-polyfill/__wasi_random_get.cpp
        )

        add_library(psibase-service-base${suffix})
        target_sources(psibase-service-base${suffix} PRIVATE
            service/src/arguments.cpp
            service/src/callInto.cpp
            service/src/intrinsic.cpp
            service/src/Service.cpp
            service/src/Table.cpp
        )
        target_link_libraries(psibase-service-base${suffix} PUBLIC psibase${suffix})
        target_compile_options(psibase-service-base${suffix} PUBLIC -DCOMPILING_SERVICE)
        target_link_options(psibase-service-base${suffix} PUBLIC
            -Wl,--stack-first
            -Wl,--entry,start
            -Wl,--export=called
            -Wl,--export=psibase_alloc
            -Wl,-z,stack-size=8192
            -Wl,--no-merge-data-segments
            -nostdlib
        )
        target_mapped_include_directories(psibase-service-base${suffix} PUBLIC service/include)

        file(GLOB LIBCLANG_RT_BUILTINS ${WASI_SDK_PREFIX}/lib/clang/*/lib/wasi/libclang_rt.builtins-wasm32.a)
        if ("${LIBCLANG_RT_BUILTINS}" STREQUAL "")
            file(GLOB LIBCLANG_RT_BUILTINS ${WASI_SDK_PREFIX}/lib/clang/*/lib/wasm32-unknown-wasip1/libclang_rt.builtins.a)
        endif()

        # Service with simple malloc/free
        add_library(psibase-service-simple-malloc${suffix} INTERFACE)
        target_link_libraries(psibase-service-simple-malloc${suffix} INTERFACE
            -L${ROOT_BINARY_DIR}/wasm/libraries/psibase
            psibase-service-base${suffix}
            psibase-service-verbose-abort${suffix}
            -lc++
            c++abi-replacements${suffix}
            c-simple-malloc${suffix}
            psibase-service-wasi-polyfill${suffix}
            ${LIBCLANG_RT_BUILTINS}
        )
        # The two copied libraries are named on the link line by -l, which
        # only orders the build: a service was not linked again when one of
        # them was made again, so a change to the allocator did not reach
        # the services of a build directory that existed (seen with
        # gofractally/psibase#2526: its test went on failing until the
        # service was linked again).
        set_property(TARGET psibase-service-simple-malloc${suffix} PROPERTY INTERFACE_LINK_DEPENDS
            ${CMAKE_CURRENT_BINARY_DIR}/libc-simple-malloc${suffix}.a
            ${CMAKE_CURRENT_BINARY_DIR}/libc++abi-replacements${suffix}.a)

        # Service with full malloc/free
        add_library(psibase-service${suffix} INTERFACE)
        target_link_libraries(psibase-service${suffix} INTERFACE
            -L${ROOT_BINARY_DIR}/wasm/libraries/psibase
            psibase-service-base${suffix}
            psibase-service-verbose-abort${suffix}
            -lc++
            c++abi-replacements${suffix}
            -lc
            psibase-service-wasi-polyfill${suffix}
            ${LIBCLANG_RT_BUILTINS}
        )
        set_property(TARGET psibase-service${suffix} PROPERTY INTERFACE_LINK_DEPENDS
            ${CMAKE_CURRENT_BINARY_DIR}/libc++abi-replacements${suffix}.a)

        add_library(exception-stub${suffix})
        target_sources(exception-stub${suffix} PRIVATE service/src/exceptions.cpp)
        target_include_directories(exception-stub${suffix} PRIVATE common/include)
        target_compile_options(exception-stub${suffix} INTERFACE -fexceptions)
        target_link_libraries(exception-stub${suffix} PUBLIC wasm-base${suffix})

        add_library(psitestlib${suffix})
        target_sources(psitestlib${suffix} PRIVATE
            tester/src/tester.cpp
            tester/src/DefaultTestChain.cpp
            tester/src/testUtils.cpp
            tester/src/checkSchema.cpp
            service/src/intrinsic.cpp
            service/src/ossl.c
            service/src/time.c
            tester/src/chain_polyfill.cpp
            tester/src/wasi_polyfill/system.cpp
            tester/src/wasi_polyfill/init_cwd.cpp
            tester/src/Table.cpp
        )
        target_compile_options(psitestlib${suffix} PUBLIC -DCOMPILING_TESTS)
        target_link_libraries(psitestlib${suffix} PUBLIC
            psibase${suffix}
            Spki${suffix}
            PrivateKeyInfo${suffix}
            Catch2::Catch2
            boost
            -lc++
            -lc++abi
            -L${CMAKE_CURRENT_BINARY_DIR}
            -lc
            ${LIBCLANG_RT_BUILTINS}
            ${WASI_SDK_PREFIX}/share/wasi-sysroot/lib/wasm32-wasip1/crt1.o
        )
        target_mapped_include_directories(psitestlib${suffix} PUBLIC
            service/include
            tester/include
            ../../packages/system/Accounts/include
            ../../packages/system/Producers/include
            ../../packages/system/AuthDelegate/include
            ../../packages/system/AuthSig/include
            ../../packages/system/AuthAny/include
            ../../packages/system/AuthNone/include
            ../../packages/system/CpuLimit/include
            ../../packages/system/HttpServer/include
            ../../packages/system/SetCode/include
            ../../packages/system/StagedTx/service/cpp/include
            ../../packages/system/Credentials/service/cpp/include
            ../../packages/system/Transact/include
            ../../packages/system/VirtualServer/service/cpp/include
            ../../packages/user/CommonApi/include
            ../../packages/user/Explorer/include
            ../../packages/user/Nft/include
            ../../packages/user/Packages/include
            ../../packages/user/Sites/include
            ../../packages/user/Tokens/include
        )
        # A test module's own stack. Without --stack-first the linker puts
        # it above the module's data and it grows down into it: a test that
        # used more than it had (test_stack.cpp, 1000 frames deep and then a
        # pushed transaction) overwrote statics and the module trapped in a
        # destructor at exit, after "All tests passed". First in memory, an
        # overflow traps where it happens.
        #
        # The SIZE is not given here: everything that links psitestlib
        # would get it, and a schema generator (`<service>-schema-gen`,
        # sdk/pack_service.cmake) links it with its service's own link
        # options, among them a fixed --initial-memory (VerifyR1: 6
        # pages) that a large stack does not fit in ("initial memory too
        # small"). A test executable gets its stack from the `catch2`
        # target (external/CMakeLists.txt), which the tests link and the
        # generators do not.
        target_link_options(psitestlib${suffix} PUBLIC
            -Wl,--entry,_start
            -nostdlib
            -Wl,--stack-first
        )
    endif()

    if(DEFINED IS_NATIVE)
        find_package(Boost 1.70 CONFIG REQUIRED COMPONENTS filesystem log)

        target_link_libraries(psibase${suffix} PUBLIC psibase-psizam Boost::filesystem Boost::log -ldl)
        target_include_directories(psibase${suffix} PUBLIC
            native/include
            common/include)
        # The engine adapters this build has (external/psizam-core.cmake), and
        # the engine-neutral implementation of ExecutionContext.hpp over them.
        get_property(vm_engine_sources GLOBAL PROPERTY PSIBASE_VM_ENGINE_SOURCES)
        target_sources(psibase${suffix} PRIVATE native/src/VmEngine.cpp ${vm_engine_sources})
        target_sources(psibase${suffix} PRIVATE
            native/src/BlockContext.cpp
            native/src/IndexThreads.cpp
            native/src/ActivityLog.cpp
            native/src/BucketSet.cpp
            native/src/ConfigFile.cpp
            native/src/ForkDb.cpp
            native/src/stateDelta.cpp
            native/src/stateDeltaMerger.cpp
            native/src/stateDeltaJoin.cpp
            native/src/stateDeltaPrune.cpp
            native/src/stateDeltaStream.cpp
            native/src/stateDeltaSync.cpp
            native/src/deltaAttest.cpp
            native/src/deltaProof.cpp
            native/src/log.cpp
            native/src/LogSocket.cpp
            native/src/Mount.cpp
            native/src/FileStore.cpp
            native/src/HealthRecord.cpp
            native/src/HealthRing.cpp
            native/src/HealthSample.cpp
            native/src/HealthSampler.cpp
            native/src/NativeFunctions.cpp
            native/src/PsizamPolicy.cpp
            native/src/NativeAotCache.cpp
            native/src/NativeArtifactCache.cpp
            native/src/NativeAotDatabase.cpp
            native/src/OpenSSLProver.cpp
            native/src/pkcs11.cpp
            native/src/PKCS11Prover.cpp
            native/src/prefix.cpp
            native/src/Prover.cpp
            native/src/proveKey.cpp
            native/src/RunQueue.cpp
            native/src/Secrets.cpp
            native/src/Socket.cpp
            native/src/storedCode.cpp
            native/src/SystemContext.cpp
            native/src/TestVault.cpp
            native/src/TransactionContext.cpp
            native/src/UiEvents.cpp
            native/src/EventIndexer.cpp
            native/src/UsageMeter.cpp
            native/src/usePsitri.cpp
            native/src/psitriStorage.cpp
            native/src/VerifyProver.cpp
            native/src/Watchdog.cpp
        )

        # The one decoder of stored code (doc/consensus/claims.md, section 5):
        # the Rust crate psibase_code behind its C interface, a static
        # library that cargo builds in a target folder of its own. It is
        # linked to the native library only: no wasm links it.
        set(PSIBASE_CODE_C_TARGET ${ROOT_BINARY_DIR}/psibase-code-c-target)
        set(PSIBASE_CODE_C_LIBRARY ${PSIBASE_CODE_C_TARGET}/release/libpsibase_code_c.a)
        add_custom_target(psibase-code-c-build
            COMMAND cargo build -r --locked -p psibase_code_c
                    --manifest-path ${ROOT_SOURCE_DIR}/rust/Cargo.toml
                    --target-dir ${PSIBASE_CODE_C_TARGET}
            BYPRODUCTS ${PSIBASE_CODE_C_LIBRARY}
            COMMENT "Building libpsibase_code_c.a (the decoder of stored code)"
            VERBATIM)
        add_library(psibase-code-c STATIC IMPORTED GLOBAL)
        set_target_properties(psibase-code-c PROPERTIES
            IMPORTED_LOCATION ${PSIBASE_CODE_C_LIBRARY}
            INTERFACE_INCLUDE_DIRECTORIES ${ROOT_SOURCE_DIR}/rust/psibase_code_c/include)
        add_dependencies(psibase-code-c psibase-code-c-build)
        target_link_libraries(psibase${suffix} PUBLIC psibase-code-c)

        include(${ROOT_SOURCE_DIR}/cmake/psitri.cmake)
        psibase_add_psitri()
        target_link_libraries(psibase${suffix} PRIVATE psibase::storage_engine)

        add_subdirectory(native/tests)
        add_subdirectory(common/tests)
    endif()
endfunction()

add("")
if(DEFINED IS_WASM)
    add("-debug")
    add_subdirectory(common/tests)
    # Test programs: built by the target wasm-tests, not by the default
    # build (wasm/CMakeLists.txt). Said here and not in that directory,
    # whose files are shared.
    wasm_test_only_directory(common/tests)
endif()

if(IS_WASM)
    install(DIRECTORY common/include/psibase TYPE INCLUDE COMPONENT libpsibase FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY tester/include/psibase TYPE INCLUDE COMPONENT libpsibase FILES_MATCHING PATTERN "*.hpp")
    install(DIRECTORY wasm32-psibase TYPE INCLUDE COMPONENT libpsibase FILES_MATCHING PATTERN "*.h")
    install(PROGRAMS sdk/psidk-cmake-args TYPE BIN COMPONENT libpsibase)
    install(FILES sdk/psibase-config.cmake DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/psibase COMPONENT libpsibase)
    install(FILES ${CMAKE_CURRENT_BINARY_DIR}/libc++abi-replacements.a ${CMAKE_CURRENT_BINARY_DIR}/libc++abi-replacements-debug.a TYPE LIB COMPONENT libpsibase)
    install(FILES ${CMAKE_CURRENT_BINARY_DIR}/libc-simple-malloc.a ${CMAKE_CURRENT_BINARY_DIR}/libc-simple-malloc-debug.a TYPE LIB COMPONENT libpsibase)
    install(TARGETS psibase psibase-service-base psibase-service-verbose-abort psibase-service-wasi-polyfill psitestlib
        psibase-debug psibase-service-base-debug psibase-service-verbose-abort-debug psibase-service-wasi-polyfill-debug psitestlib-debug
        ARCHIVE COMPONENT libpsibase)
    install(FILES sdk/toolchain.cmake DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/cmake COMPONENT libpsibase)
    install(FILES sdk/WASI.cmake DESTINATION ${CMAKE_INSTALL_DATADIR}/wasi-sysroot/share/cmake/Modules/Platform COMPONENT libpsibase)
    install(PROGRAMS sdk/psibase-wasm-opt DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/cmake COMPONENT libpsibase)
    install(PROGRAMS sdk/nop-wasm-opt DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/cmake COMPONENT libpsibase)
    install(FILES sdk/pack_service.cmake sdk/generate_service_info.cmake sdk/pack_psi.py DESTINATION ${CMAKE_INSTALL_LIBDIR}/cmake/psibase COMPONENT libpsibase)

    configure_file(sdk/psibase-config.cmake.build ${ROOT_BINARY_DIR}/psibase-config.cmake @ONLY)
    configure_file(sdk/psidk-cmake-args.build ${ROOT_BINARY_DIR}/psidk-cmake-args @ONLY)
    configure_file(sdk/toolchain.cmake ${ROOT_BINARY_DIR}/toolchain.cmake COPYONLY)
    configure_file(sdk/WASI.cmake ${ROOT_BINARY_DIR}/cmake/Platform/WASI.cmake COPYONLY)
    configure_file(sdk/psibase-wasm-opt ${ROOT_BINARY_DIR}/psibase-wasm-opt COPYONLY)
    configure_file(sdk/nop-wasm-opt ${ROOT_BINARY_DIR}/nop-wasm-opt COPYONLY)
    configure_file(sdk/pack_service.cmake ${ROOT_BINARY_DIR}/pack_service.cmake COPYONLY)
    configure_file(sdk/generate_service_info.cmake ${ROOT_BINARY_DIR}/generate_service_info.cmake COPYONLY)
    configure_file(sdk/pack_psi.py ${ROOT_BINARY_DIR}/pack_psi.py COPYONLY)
endif()

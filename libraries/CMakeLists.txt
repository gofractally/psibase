enable_testing()

# Canonical PSIO (gofractally/psio) supplies the PSSZ wire format. The in-tree
# psio1 library keeps the reflection grammar, JSON, GraphQL and key code.
if(DEFINED IS_NATIVE)
    include("${CMAKE_CURRENT_LIST_DIR}/../cmake/PsibaseDependencies.cmake")
    # psinode must not pick up an unpinned system simdjson through PSIO.
    set(CMAKE_DISABLE_FIND_PACKAGE_simdjson ON)
    psibase_acquire_dependency(psio)
    # PSIO promotes unused results to errors for its consumers; keep that
    # policy out of psibase's own translation units.
    add_library(psibase-canonical-psio INTERFACE)
    target_include_directories(psibase-canonical-psio SYSTEM INTERFACE
        $<TARGET_PROPERTY:psio::psio,INTERFACE_INCLUDE_DIRECTORIES>)
    target_compile_definitions(psibase-canonical-psio INTERFACE
        $<TARGET_PROPERTY:psio::psio,INTERFACE_COMPILE_DEFINITIONS>)
endif()
if(DEFINED IS_WASM)
    # Guests use the same pinned source the native configure acquired. PSIO is
    # header-only for the codecs used here; its own CMake project is not
    # evaluated for the WASI toolchain. Guests are built without exceptions.
    set(canonical_psio_root "${ROOT_SOURCE_DIR}/external/psio/cpp")
    if(NOT EXISTS "${canonical_psio_root}/include/psio/pssz.hpp")
        message(FATAL_ERROR "Canonical PSIO source is missing at ${canonical_psio_root}")
    endif()
    add_library(psibase-canonical-psio INTERFACE)
    target_include_directories(psibase-canonical-psio SYSTEM INTERFACE
        "${canonical_psio_root}/include" "${canonical_psio_root}/external/xxhash")
    target_compile_definitions(psibase-canonical-psio INTERFACE
        PSIO_EXCEPTIONS_ENABLED=0 PSIO_HAVE_SIMDJSON=0)
endif()

add_subdirectory(psio1)
add_subdirectory(psibase)

if(DEFINED IS_NATIVE)
  add_subdirectory(psibase_http)
  add_subdirectory(net)
endif()

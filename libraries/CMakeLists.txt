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

add_subdirectory(psio1)
add_subdirectory(psibase)

if(DEFINED IS_NATIVE)
  add_subdirectory(psibase_http)
  add_subdirectory(net)
endif()

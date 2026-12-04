find_package(Threads REQUIRED)

add_executable(WatchdogTests WatchdogTests.cpp)
target_link_directories(WatchdogTests PUBLIC ${ICU_LIBRARY_DIR})
target_link_libraries(WatchdogTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME WatchdogTests COMMAND WatchdogTests)

set_tests_properties(WatchdogTests PROPERTIES PROCESSORS 2)

add_executable(CpuAccountingContract storage/cpu_accounting_contract.cpp)
target_link_directories(CpuAccountingContract PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(CpuAccountingContract PRIVATE psibase Threads::Threads)
add_test(NAME CpuAccountingContract COMMAND CpuAccountingContract)
set_tests_properties(CpuAccountingContract PROPERTIES TIMEOUT 30)

add_executable(saturatingTests saturatingTests.cpp)
target_link_directories(saturatingTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(saturatingTests psibase)

add_executable(MountTests MountTests.cpp)
target_compile_definitions(MountTests PUBLIC -DCATCH_CONFIG_ENABLE_ALL_STRINGMAKERS=1)
target_link_directories(MountTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(MountTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME MountTests COMMAND MountTests)

add_executable(SecretsTests SecretsTests.cpp)
target_compile_definitions(SecretsTests PUBLIC -DCATCH_CONFIG_ENABLE_ALL_STRINGMAKERS=1)
target_link_directories(SecretsTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(SecretsTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME SecrestsTests COMMAND SecretsTests)

add_executable(UsageMeterTests UsageMeterTests.cpp)
target_link_directories(UsageMeterTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(UsageMeterTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME UsageMeterTests COMMAND UsageMeterTests)
set_tests_properties(UsageMeterTests PROPERTIES TIMEOUT 60)

# The health record, ring, range and frames (gofractally/psibase#2396) against
# the example files both nodes read (doc/node-files/health-ring.md).
add_executable(HealthTests HealthTests.cpp)
target_compile_definitions(HealthTests PRIVATE
    PSIBASE_HEALTH_VECTORS="${ROOT_SOURCE_DIR}/doc/node-files/vectors/health")
target_link_directories(HealthTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(HealthTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME HealthTests COMMAND HealthTests)
set_tests_properties(HealthTests PROPERTIES TIMEOUT 60)

add_executable(UiEventsTests UiEventsTests.cpp)
target_link_directories(UiEventsTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(UiEventsTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME UiEventsTests COMMAND UiEventsTests)
set_tests_properties(UiEventsTests PROPERTIES TIMEOUT 60)

add_executable(PsitriDatabaseTests PsitriDatabaseTests.cpp)
target_compile_definitions(PsitriDatabaseTests PRIVATE PSIBASE_STORAGE_TEST_ROOT="${ROOT_BINARY_DIR}/storage-contract-databases")
target_link_directories(PsitriDatabaseTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(PsitriDatabaseTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME PsitriDatabaseTests COMMAND PsitriDatabaseTests)
# The databases these cases make are removed whatever happens to the test
# binary: by the binary itself when its run ends (a listener in the source),
# and here by ctest before and after, so that a run that crashed or was
# killed leaves nothing either. They are some hundred megabytes each and
# once filled build directories with hundreds of gigabytes.
add_test(NAME PsitriDatabaseTests-clean-before
         COMMAND ${CMAKE_COMMAND} -E rm -rf "${ROOT_BINARY_DIR}/storage-contract-databases")
add_test(NAME PsitriDatabaseTests-clean-after
         COMMAND ${CMAKE_COMMAND} -E rm -rf "${ROOT_BINARY_DIR}/storage-contract-databases")
set_tests_properties(PsitriDatabaseTests-clean-before PROPERTIES FIXTURES_SETUP psitri_test_databases)
set_tests_properties(PsitriDatabaseTests-clean-after PROPERTIES FIXTURES_CLEANUP psitri_test_databases)
set_tests_properties(PsitriDatabaseTests PROPERTIES FIXTURES_REQUIRED psitri_test_databases)

# Keep the VM's trap handlers in charge; this bounded standalone consumer does
# not install Catch2 fatal-signal handlers over the native runtime.
add_executable(StorageTimeoutTests StorageTimeoutTests.cpp)
target_link_directories(StorageTimeoutTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(StorageTimeoutTests PRIVATE psibase Threads::Threads)
add_test(NAME StorageTimeoutTests COMMAND StorageTimeoutTests)
set_tests_properties(StorageTimeoutTests PROPERTIES TIMEOUT 30 PROCESSORS 2)

# The fixture exercises the actual registered-host ABI and native code writer.
# The assembled modules are checked in next to their .wat sources so the build
# does not need wabt. Where wat2wasm is installed, PsizamFixtureTests
# reassembles the sources and fails if a checked-in module is out of date:
#   wat2wasm psizam-<name>.wat -o psizam-<name>.wasm
set(PSIZAM_POLICY_WASM "${CMAKE_CURRENT_SOURCE_DIR}/psizam-policy.wasm")
set(PSIZAM_SERVICE_WASM "${CMAKE_CURRENT_SOURCE_DIR}/psizam-service.wasm")
find_program(PSIZAM_WAT2WASM NAMES wat2wasm)
if(PSIZAM_WAT2WASM)
    add_test(NAME PsizamFixtureTests
        COMMAND "${CMAKE_COMMAND}"
            "-DWAT2WASM=${PSIZAM_WAT2WASM}"
            "-DSOURCE_DIR=${CMAKE_CURRENT_SOURCE_DIR}"
            "-DWORK_DIR=${CMAKE_CURRENT_BINARY_DIR}/psizam-fixture-check"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/check_psizam_fixtures.cmake")
else()
    message(STATUS "wat2wasm not found: using the checked-in psizam test modules; "
                   "PsizamFixtureTests is not registered")
endif()
add_executable(PsizamTests PsizamTests.cpp)
target_compile_definitions(PsizamTests PRIVATE
    PSIBASE_PSIZAM_POLICY_WASM="${PSIZAM_POLICY_WASM}"
    PSIBASE_PSIZAM_SERVICE_WASM="${PSIZAM_SERVICE_WASM}")
target_link_directories(PsizamTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(PsizamTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME PsizamTests COMMAND PsizamTests "~[limits]")
set_tests_properties(PsizamTests PROPERTIES TIMEOUT 30)
# The wasm limits (VmLimitsTests.inc): modules at the ceilings take seconds
# to build and compile, and up to a few GB while they do.
add_test(NAME VmLimitsTests COMMAND PsizamTests "[limits]")
set_tests_properties(VmLimitsTests PROPERTIES TIMEOUT 600 PROCESSORS 4)

# Which code runs when a service is opened (gofractally/psibase#2402): the
# rows read at an open, in every situation where they change.
add_executable(ServiceOpenTests ServiceOpenTests.cpp)
target_compile_definitions(ServiceOpenTests PRIVATE
    PSIBASE_PSIZAM_SERVICE_WASM="${PSIZAM_SERVICE_WASM}")
target_link_directories(ServiceOpenTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(ServiceOpenTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME ServiceOpenTests COMMAND ServiceOpenTests)
set_tests_properties(ServiceOpenTests PROPERTIES TIMEOUT 120 PROCESSORS 2)
# The same code with a function called between an open's look at the code
# epoch and its reads, which the node's build does not have: ServiceCode.cpp
# is compiled into the test with the hook, and the library's copy of it is
# then not linked.
add_executable(ServiceCodeHookTests ServiceCodeHookTests.cpp ../src/ServiceCode.cpp)
target_compile_definitions(ServiceCodeHookTests PRIVATE PSIBASE_SERVICE_CODE_TEST_HOOK)
target_link_directories(ServiceCodeHookTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(ServiceCodeHookTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME ServiceCodeHookTests COMMAND ServiceCodeHookTests)
set_tests_properties(ServiceCodeHookTests PROPERTIES TIMEOUT 60)

# Service debugging (psinode --debug-services) is the default engine's to
# provide, and that engine is wasmtime. The test links the debugger interface
# the engine defines, so it is built where wasmtime is the default.
set(vm_default_engine "${PSIBASE_VM_BACKEND}")
if(PSIBASE_VM_BACKEND STREQUAL "DYNAMIC")
    list(GET PSIBASE_VM_ENGINES 0 vm_default_engine)
endif()
if(vm_default_engine STREQUAL "WASMTIME")
    add_executable(ServiceDebugTests ServiceDebugTests.cpp)
    target_compile_definitions(ServiceDebugTests PRIVATE
        PSIBASE_PSIZAM_DEBUG_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-debug-service.wasm"
        PSIBASE_PSIZAM_DEBUG_DWARF_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-debug-dwarf-service.wasm")
    target_link_directories(ServiceDebugTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(ServiceDebugTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME ServiceDebugTests COMMAND ServiceDebugTests)
    set_tests_properties(ServiceDebugTests PROPERTIES TIMEOUT 120 PROCESSORS 2)
endif()

find_package(Python3 COMPONENTS Interpreter REQUIRED)
add_test(NAME PsizamAltTimeout
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/run_psizam_alt_timeout.py"
        "$<TARGET_FILE:PsizamTests>")
set_tests_properties(PsizamAltTimeout PROPERTIES TIMEOUT 90 PROCESSORS 2)

# The VmConsensusTests modules are assembled from their .wat sources, so this
# backend needs wabt; the default backend does not.
if(PSIBASE_VM_BACKEND STREQUAL "LLVM_AOT")
    if(NOT PSIZAM_WAT2WASM)
        message(FATAL_ERROR "PSIBASE_VM_BACKEND=LLVM_AOT builds VmConsensusTests, which needs wat2wasm (wabt) on PATH")
    endif()
    set(vm_consensus_wasms)
    set(vm_consensus_definitions)
    foreach(fixture values traps atomics private-atomics relaxed relaxed-math tail dynamic-table secondary-table reentry)
        set(output "${CMAKE_CURRENT_BINARY_DIR}/vm-consensus-${fixture}.wasm")
        add_custom_command(OUTPUT "${output}"
            COMMAND "${PSIZAM_WAT2WASM}" --enable-threads --enable-relaxed-simd --enable-tail-call
                "${CMAKE_CURRENT_SOURCE_DIR}/vm-consensus-${fixture}.wat" -o "${output}"
            DEPENDS "vm-consensus-${fixture}.wat" VERBATIM)
        list(APPEND vm_consensus_wasms "${output}")
        string(REPLACE "-" "_" upper_fixture "${fixture}")
        string(TOUPPER "${upper_fixture}" upper_fixture)
        list(APPEND vm_consensus_definitions "PSIBASE_VM_CONSENSUS_${upper_fixture}_WASM=\"${output}\"")
    endforeach()
    add_executable(VmConsensusTests VmConsensusTests.cpp ${vm_consensus_wasms})
    target_compile_definitions(VmConsensusTests PRIVATE ${vm_consensus_definitions})
    target_link_directories(VmConsensusTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(VmConsensusTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME VmConsensusTests COMMAND VmConsensusTests)
    set_tests_properties(VmConsensusTests PROPERTIES TIMEOUT 120 PROCESSORS 2)
endif()

# An opt-in replay of a captured existing proof-bearing block. Its input must
# include the exact pre-block bytes and recorded subjective data; no fixture is
# generated by this target and no proof timeout is bypassed.
add_executable(VmConsensusReplay VmConsensusReplay.cpp)
target_link_directories(VmConsensusReplay PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(VmConsensusReplay PRIVATE psibase Threads::Threads)

if(PSIBASE_VM_BACKEND STREQUAL "WASMTIME")
    # Reads module files; see the comment in the source for how it is used.
    add_executable(VmAdmissionFuzz VmAdmissionFuzz.cpp)
    target_link_directories(VmAdmissionFuzz PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(VmAdmissionFuzz PRIVATE psibase Threads::Threads)
    # psizam's structured corpus (about 8,200 modules, written at test time
    # by its generator) through the chain's admission and wasmtime's compiler:
    # none may be admitted and refused. See run_vm_admission_corpus.py.
    # The psizam this build compiles, wherever it was acquired from.
    include(FetchContent)
    FetchContent_GetProperties(psizam SOURCE_DIR vm_admission_psizam)
    if(NOT EXISTS "${vm_admission_psizam}/wasmtime/tests/gen_admission_corpus.py")
        message(FATAL_ERROR "psizam at \"${vm_admission_psizam}\" has no admission corpus generator")
    endif()
    add_test(NAME VmAdmissionCorpus
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/run_vm_admission_corpus.py"
            --tool "$<TARGET_FILE:VmAdmissionFuzz>"
            --psizam "${vm_admission_psizam}"
            --dir "${CMAKE_CURRENT_BINARY_DIR}/vm-admission-corpus")
    set_tests_properties(VmAdmissionCorpus PROPERTIES TIMEOUT 300 PROCESSORS 2)
    # What max_branch_local_pairs limits, as admission computes it from
    # psizam's parser, against the same definition written independently
    # (branch_local_pairs.py), for every function of every module admission
    # admits of psizam's corpus and of the compile-cost family
    # (gen_compile_cost_modules.py). Compiles nothing.
    add_test(NAME VmBranchLocalPairs
        COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/branch_local_pairs.py"
            --compare "$<TARGET_FILE:VmAdmissionFuzz>"
            --cost-modules "${CMAKE_CURRENT_SOURCE_DIR}/gen_compile_cost_modules.py"
            --corpus "${vm_admission_psizam}/wasmtime/tests/gen_admission_corpus.py"
            --dir "${CMAKE_CURRENT_BINARY_DIR}/vm-branch-local-pairs")
    set_tests_properties(VmBranchLocalPairs PROPERTIES TIMEOUT 300)
endif()

add_executable(NativeAotCacheTests NativeAotCacheTests.cpp ../src/NativeAotCache.cpp)
target_include_directories(NativeAotCacheTests PRIVATE ../include)
target_compile_definitions(NativeAotCacheTests PRIVATE PSIBASE_NATIVE_AOT_CACHE_TEST_IO)
target_link_libraries(NativeAotCacheTests PRIVATE Threads::Threads)
add_test(NAME NativeAotCacheTests COMMAND NativeAotCacheTests)

# The events reader's conversions of a bound of one numeric type into the
# keys of a column of another (packages/user/Events/src/numericBounds.hpp),
# against exact arithmetic. The header depends on nothing; the reader itself
# is a service (wasm).
set(EVENTS_SERVICE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/../../../../packages/user/Events)
add_executable(EventsNumericBoundsTests ${EVENTS_SERVICE_DIR}/test/numericBoundsTest.cpp)
target_include_directories(EventsNumericBoundsTests PRIVATE ${EVENTS_SERVICE_DIR}/src)
set_target_properties(EventsNumericBoundsTests PROPERTIES CXX_STANDARD 20)
add_test(NAME EventsNumericBoundsTests COMMAND EventsNumericBoundsTests)
set_tests_properties(NativeAotCacheTests PROPERTIES TIMEOUT 30 PROCESSORS 2)

add_executable(NativeAotDatabaseTests NativeAotDatabaseTests.cpp)
target_link_directories(NativeAotDatabaseTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(NativeAotDatabaseTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME NativeAotDatabaseTests COMMAND NativeAotDatabaseTests)
set_tests_properties(NativeAotDatabaseTests PROPERTIES TIMEOUT 120 PROCESSORS 4)

if(PSIBASE_VM_BACKEND STREQUAL "LLVM_AOT")
    add_executable(VmSdkConstructorDiagnostic VmSdkConstructorDiagnostic.cpp)
    target_link_directories(VmSdkConstructorDiagnostic PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(VmSdkConstructorDiagnostic PRIVATE psibase Threads::Threads)
endif()

find_package(Threads REQUIRED)

add_executable(WatchdogTests WatchdogTests.cpp)
target_link_directories(WatchdogTests PUBLIC ${ICU_LIBRARY_DIR})
target_link_libraries(WatchdogTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME WatchdogTests COMMAND WatchdogTests)

set_tests_properties(WatchdogTests PROPERTIES PROCESSORS 2)

# The table of database handles of one instance, and the two handles an
# instance starts with (doc/consensus/host-api.md, "The two handles a
# service starts with").
add_executable(BucketSetTests BucketSetTests.cpp)
target_link_directories(BucketSetTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(BucketSetTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME BucketSetTests COMMAND BucketSetTests)

add_executable(CpuAccountingContract storage/cpu_accounting_contract.cpp)
target_link_directories(CpuAccountingContract PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(CpuAccountingContract PRIVATE psibase Threads::Threads)
add_test(NAME CpuAccountingContract COMMAND CpuAccountingContract)
set_tests_properties(CpuAccountingContract PROPERTIES TIMEOUT 30)

add_executable(saturatingTests saturatingTests.cpp)
target_link_directories(saturatingTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(saturatingTests psibase)

# The store's root numbers and fork-database keys, byte for byte: the Rust
# node's psinode_storage::layout asserts the same hex.
add_executable(StorageLayoutTests StorageLayoutTests.cpp)
target_compile_definitions(StorageLayoutTests PRIVATE
    PSIBASE_STATE_DELTA_REFERENCE_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/state-delta-reference.json")
target_link_directories(StorageLayoutTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(StorageLayoutTests PRIVATE psibase Catch2::Catch2WithMain)
add_test(NAME StorageLayoutTests COMMAND StorageLayoutTests)

add_executable(LightRecordsTests LightRecordsTests.cpp)
target_link_directories(LightRecordsTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(LightRecordsTests PRIVATE psibase Catch2::Catch2WithMain)
add_test(NAME LightRecordsTests COMMAND LightRecordsTests)

# False positives of GCC 15: an append to a std::vector.
set_source_files_properties(StateDeltaTests.cpp IndexRefusalTests.cpp CallbackAbortMarksTests.cpp
    PROPERTIES
    COMPILE_OPTIONS "$<$<CXX_COMPILER_ID:GNU>:-Wno-stringop-overflow>")

# State deltas: the canonical form, the merge, the delta set, the schedule
# (doc/consensus/state-deltas.md and its vectors, which the Rust node reads too).
add_executable(StateDeltaTests StateDeltaTests.cpp StateDeltaPruneTests.cpp)
target_compile_definitions(StateDeltaTests PRIVATE
    PSIBASE_STATE_DELTA_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/state-deltas.json"
    PSIBASE_STATE_DELTA_MERGE_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/state-delta-merge.json")
target_link_directories(StateDeltaTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(StateDeltaTests PRIVATE psibase Catch2::Catch2WithMain)
add_test(NAME StateDeltaTests COMMAND StateDeltaTests)

# Stored code: what a stream is, a stream held to its stated size, a row of
# code and what it counts, over doc/consensus/vectors/stored-code.json (the
# Rust node and library run the same file).
add_executable(StoredCodeVectorsTests StoredCodeVectorsTests.cpp)
target_compile_definitions(StoredCodeVectorsTests PRIVATE
    PSIBASE_STORED_CODE_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/stored-code.json")
target_link_directories(StoredCodeVectorsTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(StoredCodeVectorsTests PRIVATE psibase Catch2::Catch2WithMain)
add_test(NAME StoredCodeVectorsTests COMMAND StoredCodeVectorsTests)

# Attesting a delta set: the rules a block is held to, over the cases of
# doc/consensus/vectors/delta-attest-rules.json (the Rust node runs the
# same file: rust/node/psinode-native/tests/delta_attest_rules.rs).
add_executable(DeltaAttestRulesTests DeltaAttestRulesTests.cpp)
target_compile_definitions(DeltaAttestRulesTests PRIVATE
    PSIBASE_DELTA_ATTEST_RULES_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/delta-attest-rules.json")
target_link_directories(DeltaAttestRulesTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(DeltaAttestRulesTests PRIVATE psibase Catch2::Catch2WithMain)
add_test(NAME DeltaAttestRulesTests COMMAND DeltaAttestRulesTests)

add_executable(MountTests MountTests.cpp)
target_compile_definitions(MountTests PUBLIC -DCATCH_CONFIG_ENABLE_ALL_STRINGMAKERS=1)
# The paths both nodes are tested against; the Rust node reads the same file
# (rust/node/psinode-native/tests/mount.rs).
target_compile_definitions(MountTests PRIVATE
    PSIBASE_MOUNT_CASES="${CMAKE_CURRENT_SOURCE_DIR}/mount-cases.json")
target_link_directories(MountTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(MountTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME MountTests COMMAND MountTests)

# The config file editor (gofractally/psibase#2389): what a rewrite keeps.
add_executable(ConfigFileTests ConfigFileTests.cpp)
target_link_directories(ConfigFileTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(ConfigFileTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME ConfigFileTests COMMAND ConfigFileTests)

add_executable(SecretsTests SecretsTests.cpp)
target_compile_definitions(SecretsTests PUBLIC -DCATCH_CONFIG_ENABLE_ALL_STRINGMAKERS=1)
target_link_directories(SecretsTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(SecretsTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME SecrestsTests COMMAND SecretsTests)

# The vault of a C++ test node (psibase/TestVault.hpp) against the vectors
# and the sentences of the Rust node's vault (rust/node/psinode-vault).
add_executable(TestVaultTests TestVaultTests.cpp)
target_link_directories(TestVaultTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(TestVaultTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME TestVaultTests COMMAND TestVaultTests)
set_tests_properties(TestVaultTests PROPERTIES TIMEOUT 60)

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

# The byte forms of index requests (indexRequests.hpp) against the vectors
# the Rust node writes from its own code (INDEX-THREADS.md, "Vectors").
add_executable(IndexBytesTests IndexBytesTests.cpp)
target_compile_definitions(IndexBytesTests PRIVATE
    PSIBASE_INDEX_BYTES_VECTORS="${ROOT_SOURCE_DIR}/rust/node/psinode-native/tests/data/index-bytes-vectors.txt")
target_link_directories(IndexBytesTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(IndexBytesTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME IndexBytesTests COMMAND IndexBytesTests)
set_tests_properties(IndexBytesTests PROPERTIES TIMEOUT 60)

add_executable(UiEventsTests UiEventsTests.cpp)
target_link_directories(UiEventsTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(UiEventsTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
target_compile_definitions(UiEventsTests PRIVATE
    PSIBASE_EVENTS_OF_BLOCK_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/events-of-block.json")
add_test(NAME UiEventsTests COMMAND UiEventsTests)
set_tests_properties(UiEventsTests PROPERTIES TIMEOUT 60)

# The pool of execution memories against the threads that read it
# (gofractally/psibase#2409): executions of every kind in several contexts
# while the memory statistics are read. `ExecutionMemoriesTests "[.before]"`
# runs how the pool was kept before, which faults.
add_executable(ExecutionMemoriesTests ExecutionMemoriesTests.cpp)
target_link_directories(ExecutionMemoriesTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(ExecutionMemoriesTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME ExecutionMemoriesTests COMMAND ExecutionMemoriesTests)
set_tests_properties(ExecutionMemoriesTests PROPERTIES TIMEOUT 120 PROCESSORS 6)

# The limits a node runs code under and where they are held: what limits
# a table may hold, what a missing row means, the limits a consensus
# announces and those of a snapshot's state
# (doc/consensus/claims-build.md, 4.1 and 4.3).
add_executable(ChainLimitsTests ChainLimitsTests.cpp)
target_link_directories(ChainLimitsTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(ChainLimitsTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME ChainLimitsTests COMMAND ChainLimitsTests)
set_tests_properties(ChainLimitsTests PROPERTIES TIMEOUT 120)

# The claim gas record's row (native table 32) in the node: a service's
# put and its removal, the put that changes the pair, and the row in a
# state delta, over doc/consensus/vectors/claim-gas.json (the Rust node
# runs the same cases; doc/consensus/claims-build.md, 4.2).
add_executable(ClaimGasTableTests ClaimGasTableTests.cpp)
target_link_directories(ClaimGasTableTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(ClaimGasTableTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
target_compile_definitions(ClaimGasTableTests PRIVATE
    PSIBASE_CLAIM_GAS_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/claim-gas.json")
add_test(NAME ClaimGasTableTests COMMAND ClaimGasTableTests)
set_tests_properties(ClaimGasTableTests PROPERTIES TIMEOUT 120)

# What is asked of a transaction's proofs before any code of a claim is
# run: the order of the checks and their words, by the one function that
# asks them, through the one check every door asks and through a node's
# own pre-check of a pushed transaction; and the cases `budget` and
# `inForce` of doc/consensus/vectors/claim-gas.json as far as no run
# decides them (doc/consensus/claims-build.md, 4.3).
add_executable(BeforeRunsTests BeforeRunsTests.cpp)
target_link_directories(BeforeRunsTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(BeforeRunsTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
target_compile_definitions(BeforeRunsTests PRIVATE
    PSIBASE_CLAIM_GAS_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/claim-gas.json")
add_test(NAME BeforeRunsTests COMMAND BeforeRunsTests)
set_tests_properties(BeforeRunsTests PROPERTIES TIMEOUT 120)

# The node's answer to a run of `serve` that failed
# (doc/consensus/host-api.md, section 16).
add_executable(ServeRefusalTests ServeRefusalTests.cpp)
target_link_directories(ServeRefusalTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(ServeRefusalTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME ServeRefusalTests COMMAND ServeRefusalTests)
set_tests_properties(ServeRefusalTests PROPERTIES TIMEOUT 120)

# The record of recent blocks as a node writes it, block by block
# (doc/consensus/claims-build.md, 2.2).
add_executable(RecentBlocksTests RecentBlocksTests.cpp)
target_link_directories(RecentBlocksTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(RecentBlocksTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME RecentBlocksTests COMMAND RecentBlocksTests)
set_tests_properties(RecentBlocksTests PROPERTIES TIMEOUT 120)

# The deployment tree (doc/consensus/deployment-directory.md): the leaf and
# the tree over doc/consensus/vectors/deployment-tree.json (the Rust node
# and library run the same file), a row of the tree in a state delta, and
# the end of a block as a node makes it.
add_executable(DeploymentTreeTests DeploymentTreeTests.cpp)
target_compile_definitions(DeploymentTreeTests PRIVATE
    PSIBASE_DEPLOYMENT_TREE_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/deployment-tree.json")
target_link_directories(DeploymentTreeTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(DeploymentTreeTests PRIVATE psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME DeploymentTreeTests COMMAND DeploymentTreeTests)
set_tests_properties(DeploymentTreeTests PROPERTIES TIMEOUT 300)

add_executable(PsitriDatabaseTests PsitriDatabaseTests.cpp)
target_compile_definitions(PsitriDatabaseTests PRIVATE
    PSIBASE_STATE_DELTA_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/state-deltas.json"
    # The rows of an account's code entries (native table 34), each as a
    # put record of a delta
    PSIBASE_CODE_ENTRIES_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/code-entries.json"
    # `events-root`: the rows of an events database and its root
    PSIBASE_INDEX_BYTES_VECTORS="${ROOT_SOURCE_DIR}/rust/node/psinode-native/tests/data/index-bytes-vectors.txt")
target_link_directories(PsitriDatabaseTests PRIVATE ${ICU_LIBRARY_DIR})
# psibase::storage_engine: for the engine's own header with its testing seam
# (sal::block_allocator::testing_refuse_address_space_above); the library is
# the one psibase links.
target_link_libraries(PsitriDatabaseTests PRIVATE psibase psibase::storage_engine Catch2::Catch2WithMain Threads::Threads)
add_test(NAME PsitriDatabaseTests COMMAND PsitriDatabaseTests)
# The databases these cases make are in one folder in the temporary folder
# ($TMPDIR), which the binary makes when its run starts and removes when it
# ends (a listener in the source). They are some hundred megabytes each. A
# run that is killed leaves that folder: tests/run-suite.sh, which gives the
# whole run its temporary folder, removes it.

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
set(PSIZAM_MEMORY16_SERVICE_WASM "${CMAKE_CURRENT_SOURCE_DIR}/psizam-memory16-service.wasm")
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
    PSIBASE_PSIZAM_SERVICE_WASM="${PSIZAM_SERVICE_WASM}"
    PSIBASE_PSIZAM_MEMORY16_SERVICE_WASM="${PSIZAM_MEMORY16_SERVICE_WASM}"
    PSIBASE_HOST_API_TABLE="${ROOT_SOURCE_DIR}/doc/consensus/host-api.json"
    PSIBASE_STORAGE_BILLING_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/storage-billing.json"
    PSIBASE_DELTA_ATTEST_RULES_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/delta-attest-rules.json"
    # The rows of an account's code entries (native table 34), each as a
    # service's put: the Rust node runs the same file.
    PSIBASE_CODE_ENTRIES_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/code-entries.json"
    # The byte forms of index requests and the known answers of the host
    # function sha256, written by the Rust node's test index_bytes_vectors.
    PSIBASE_INDEX_BYTES_VECTORS="${ROOT_SOURCE_DIR}/rust/node/psinode-native/tests/data/index-bytes-vectors.txt")
target_link_directories(PsizamTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(PsizamTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME PsizamTests COMMAND PsizamTests "~[limits]~[storage-billing]")
# About 7 s by itself, half of it in the system: every case makes a node of
# its own (a database and the engine's reservations mapped and unmapped). It
# stretches to three and four times that beside other tests that do the
# same, so the limit leaves room for a loaded machine.
set_tests_properties(PsizamTests PROPERTIES TIMEOUT 120)
# What kvPut and kvRemove count (gofractally/psibase#2437) against the
# vectors both nodes run (doc/consensus/storage-billing.md).
add_test(NAME StorageBillingTests COMMAND PsizamTests "[storage-billing]")
set_tests_properties(StorageBillingTests PROPERTIES TIMEOUT 120)
# The wasm limits (VmLimitsTests.inc): modules at the ceilings take seconds
# to build and compile, and up to a few GB while they do.
add_test(NAME VmLimitsTests COMMAND PsizamTests "[limits]")
set_tests_properties(VmLimitsTests PROPERTIES TIMEOUT 600 PROCESSORS 4)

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

    # Gas (INDEX-THREADS.md, "Gas is the engine's count of operators"): the
    # node's engine against the vectors the Rust node writes from its own,
    # and a service run by the node with the gas it is given. Only wasmtime
    # counts gas.
    add_executable(GasVectorsTests GasVectorsTests.cpp)
    target_compile_definitions(GasVectorsTests PRIVATE
        PSIBASE_GAS_VECTORS="${ROOT_SOURCE_DIR}/rust/node/psizam/tests/engine-data/gas-vectors.txt"
        PSIBASE_PSIZAM_DEBUG_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-debug-service.wasm")
    target_link_directories(GasVectorsTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(GasVectorsTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME GasVectorsTests COMMAND GasVectorsTests)
    set_tests_properties(GasVectorsTests PROPERTIES TIMEOUT 120 PROCESSORS 2)

    # The table of costs of a claim's run, the node's side of it
    # (doc/consensus/claims-build.md, 4.1): the engines a claim's code is
    # compiled on against the table the Rust node's engine crate writes
    # out whole and against the counts of its recorded cases, that no
    # other engine is given a table, and the table in the key of kept
    # code. Only wasmtime counts gas.
    add_executable(ClaimGasCostsTests ClaimGasCostsTests.cpp)
    target_compile_definitions(ClaimGasCostsTests PRIVATE
        PSIBASE_CLAIM_GAS_COST_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/claim-gas-costs.json"
        PSIBASE_CLAIM_GAS_UNIT_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/claim-gas-unit.json"
        PSIBASE_PSIZAM_DEBUG_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-debug-service.wasm")
    target_link_directories(ClaimGasCostsTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(ClaimGasCostsTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME ClaimGasCostsTests COMMAND ClaimGasCostsTests)
    set_tests_properties(ClaimGasCostsTests PROPERTIES TIMEOUT 120 PROCESSORS 2)

    # The count of a claim's run (doc/consensus/claims-build.md, 4.1 and
    # 4.4), by the node's own functions: what the code runs while it
    # starts and what a code it calls runs, no gas until some is given,
    # what the node takes for its calls (held to the member `node` of
    # claim-gas-costs.json too), the setup of a called code, and what a
    # check by the stored P-384 checker counts, held to the numbers the
    # Rust node program pinned for the same module and signature (both
    # read where the Rust tests and the verify-384 package have them).
    # Only wasmtime counts gas.
    add_executable(ClaimRunCountTests ClaimRunCountTests.cpp)
    target_compile_definitions(ClaimRunCountTests PRIVATE
        PSIBASE_CLAIM_GAS_COST_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/claim-gas-costs.json"
        PSIBASE_VERIFY_384_WASM="${ROOT_SOURCE_DIR}/rust/node/psinode-native/tests/data/verify-384-service.wasm"
        PSIBASE_P384_SIGNER_VECTORS="${ROOT_SOURCE_DIR}/packages/system/VerifyP384/listing/signer-vectors.json")
    target_link_directories(ClaimRunCountTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(ClaimRunCountTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME ClaimRunCountTests COMMAND ClaimRunCountTests)
    set_tests_properties(ClaimRunCountTests PROPERTIES TIMEOUT 120 PROCESSORS 2)

    # The budget of a transaction's proofs, held by what each claim's run
    # used (doc/consensus/claims-build.md, 4.3: B3, B4 and what a check
    # costs a node; 4.5), through the one check every door asks and a
    # node's own pre-check asks: the cases `budget` of
    # doc/consensus/vectors/claim-gas.json with code that uses what a case
    # says, the checks in their order, the work within the budget; and
    # what a check left handed to the run of its transaction (4.2, G6),
    # on a chain whose transactions the conformance service's committed
    # module runs. Only wasmtime counts gas.
    add_executable(ClaimBudgetTests ClaimBudgetTests.cpp)
    target_compile_definitions(ClaimBudgetTests PRIVATE
        PSIBASE_CLAIM_GAS_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/claim-gas.json"
        PSIBASE_CONFORMANCE_WASM="${ROOT_SOURCE_DIR}/rust/node/conformance/native-conformance.wasm")
    target_link_directories(ClaimBudgetTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(ClaimBudgetTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME ClaimBudgetTests COMMAND ClaimBudgetTests)
    set_tests_properties(ClaimBudgetTests PROPERTIES TIMEOUT 120 PROCESSORS 2)

    # Index requests (INDEX-THREADS.md, "Index requests"): which indexEvent
    # calls a node refuses, against the vectors the Rust node writes from
    # its own rule, and the three host functions as a service calls them.
    add_executable(IndexRefusalTests IndexRefusalTests.cpp)
    target_compile_definitions(IndexRefusalTests PRIVATE
        PSIBASE_INDEX_REFUSAL_VECTORS="${ROOT_SOURCE_DIR}/rust/node/psinode-native/tests/data/index-refusal-vectors.txt"
        PSIBASE_PSIZAM_INDEX_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-index-service.wasm"
        PSIBASE_PSIZAM_INDEX_ROOT_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-index-root-service.wasm"
        PSIBASE_PSIZAM_INDEX_SEQUENCE_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-index-sequence-service.wasm")
    target_link_directories(IndexRefusalTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(IndexRefusalTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME IndexRefusalTests COMMAND IndexRefusalTests)
    set_tests_properties(IndexRefusalTests PROPERTIES TIMEOUT 120 PROCESSORS 2)

    # What a privileged service is told by getCalledServices
    # (doc/consensus/service-count.md), over
    # doc/consensus/vectors/called-services.json (the Rust node runs the
    # same file, with the same two modules). Its case of the code a
    # service asks runs the conformance service's committed module, as the
    # Rust node's test of the same does.
    add_executable(CalledServicesVectorsTests CalledServicesVectorsTests.cpp)
    target_compile_definitions(CalledServicesVectorsTests PRIVATE
        PSIBASE_CALLED_SERVICES_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/vectors/called-services.json"
        PSIBASE_CONFORMANCE_WASM="${ROOT_SOURCE_DIR}/rust/node/conformance/native-conformance.wasm"
        PSIBASE_PSIZAM_CALLED_SERVICES_PROBE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-called-services-probe.wasm"
        PSIBASE_PSIZAM_IDLE_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-idle-service.wasm")
    target_link_directories(CalledServicesVectorsTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(CalledServicesVectorsTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME CalledServicesVectorsTests COMMAND CalledServicesVectorsTests)
    set_tests_properties(CalledServicesVectorsTests PROPERTIES TIMEOUT 120 PROCESSORS 2)

    # Index events (INDEX-THREADS.md, "Vectors"): the index requests of a
    # block as an index thread runs them, what each comes to and the gas it
    # uses, against the vectors the Rust node writes from its own run; and
    # what the thread does around them (the record and the table of failed
    # events, its removals, the end of the block, the root).
    add_executable(IndexEventVectorsTests IndexEventVectorsTests.cpp)
    target_compile_definitions(IndexEventVectorsTests PRIVATE
        PSIBASE_INDEX_EVENT_VECTORS="${ROOT_SOURCE_DIR}/rust/node/psinode-native/tests/data/index-event-vectors.txt"
        PSIBASE_PSIZAM_INDEX_ROOT_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-index-root-service.wasm"
        PSIBASE_PSIZAM_INDEX_CALL_SERVICE_WASM="${CMAKE_CURRENT_SOURCE_DIR}/psizam-index-call-service.wasm")
    target_link_directories(IndexEventVectorsTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(IndexEventVectorsTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME IndexEventVectorsTests COMMAND IndexEventVectorsTests)
    set_tests_properties(IndexEventVectorsTests PROPERTIES TIMEOUT 300 PROCESSORS 2)

    # Whole blocks with index requests (the join): the chain of five blocks
    # the Rust node recorded, produced again here and applied to a node
    # that never saw the producer; and what a node that follows refuses of
    # a block's record of failed events.
    add_executable(IndexBlockVectorsTests IndexBlockVectorsTests.cpp)
    target_compile_definitions(IndexBlockVectorsTests PRIVATE
        PSIBASE_INDEX_BLOCK_VECTORS="${ROOT_SOURCE_DIR}/rust/node/psinode-native/tests/data/index-block-vectors.txt")
    target_link_directories(IndexBlockVectorsTests PRIVATE ${ICU_LIBRARY_DIR})
    target_link_libraries(IndexBlockVectorsTests psibase Catch2::Catch2WithMain Threads::Threads)
    add_test(NAME IndexBlockVectorsTests COMMAND IndexBlockVectorsTests)
    set_tests_properties(IndexBlockVectorsTests PROPERTIES TIMEOUT 300 PROCESSORS 2)
endif()

# The host functions against the vectors both nodes answer
# (doc/consensus/host-api-vectors/conformance.json, which the Rust node
# writes: rust/node/psinode-native/tests/native_functions.rs), on every
# engine this build has.
add_executable(HostApiConformanceTests HostApiConformanceTests.cpp)
target_compile_definitions(HostApiConformanceTests PRIVATE
    PSIBASE_CONFORMANCE_SCRIPTS="${ROOT_SOURCE_DIR}/rust/node/psinode-native/tests/data/conformance-scripts.json"
    PSIBASE_CONFORMANCE_VECTORS="${ROOT_SOURCE_DIR}/doc/consensus/host-api-vectors/conformance.json"
    PSIBASE_CONFORMANCE_WASM="${ROOT_SOURCE_DIR}/rust/node/conformance/native-conformance.wasm")
target_link_directories(HostApiConformanceTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(HostApiConformanceTests psibase Catch2::Catch2WithMain Threads::Threads)
if(PSIBASE_VM_BACKEND STREQUAL "DYNAMIC")
    foreach(engine IN LISTS PSIBASE_VM_ENGINES)
        string(TOLOWER "${engine}" engine_name)
        add_test(NAME HostApiConformanceTests-${engine_name} COMMAND HostApiConformanceTests)
        set_tests_properties(HostApiConformanceTests-${engine_name} PROPERTIES
            ENVIRONMENT "PSIBASE_VM_ENGINE=${engine_name}" TIMEOUT 300 PROCESSORS 2)
    endforeach()
else()
    add_test(NAME HostApiConformanceTests COMMAND HostApiConformanceTests)
    set_tests_properties(HostApiConformanceTests PROPERTIES TIMEOUT 300 PROCESSORS 2)
endif()

# A call in the callback mode on a node that applies a block: its dropped
# failure leaves no mark of an abort on the transaction
# (gofractally/psibase#3326). The cases are those of the Rust node's tests
# (rust/node/psinode-native/tests/native_functions.rs, mod callback_mode).
# The services are the psizam-callback-*.wasm modules beside this file,
# which PsizamFixtureTests holds to their .wat sources.
add_executable(CallbackAbortMarksTests CallbackAbortMarksTests.cpp)
# (a check of a std::optional that fails prints its value)
target_compile_definitions(CallbackAbortMarksTests PUBLIC -DCATCH_CONFIG_ENABLE_ALL_STRINGMAKERS=1)
target_compile_definitions(CallbackAbortMarksTests PRIVATE
    PSIBASE_CALLBACK_FIXTURES="${CMAKE_CURRENT_SOURCE_DIR}")
target_link_directories(CallbackAbortMarksTests PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(CallbackAbortMarksTests psibase Catch2::Catch2WithMain Threads::Threads)
add_test(NAME CallbackAbortMarksTests COMMAND CallbackAbortMarksTests)
set_tests_properties(CallbackAbortMarksTests PROPERTIES TIMEOUT 300 PROCESSORS 2)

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

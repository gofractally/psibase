add_compile_options( -Wall -Wstrict-aliasing -fstrict-aliasing )

# False positives of GCC 15: an append to a std::vector, and a std::string
# member of a row that its initializer sets.
set_source_files_properties(block_sections.cpp PROPERTIES
    COMPILE_OPTIONS "$<$<CXX_COMPILER_ID:GNU>:-Wno-stringop-overflow>")
set_source_files_properties(tables.cpp PROPERTIES
    COMPILE_OPTIONS "$<$<CXX_COMPILER_ID:GNU>:-Wno-maybe-uninitialized>")

if(DEFINED IS_NATIVE)
    link_directories(${ICU_LIBRARY_DIR})
    find_package(Threads REQUIRED)
    add_executable(psibase-common-tests
        name.cpp
        account_index.cpp
        token.cpp
        close_payload.cpp
        wif.cpp
        site_files.cpp
        block_header_v2.cpp
        block_time.cpp
        exact_pssz.cpp
        block_sections.cpp
        delta_attest.cpp
        state_checksum.cpp
        transaction_tree.cpp
        transaction_tree_vectors.cpp
        block_tree.cpp
        inclusion_proof.cpp
        push_refusal.cpp
        tx_proof_vectors.cpp
        claims_vectors.cpp
        code_entries_vectors.cpp
        zip.cpp
    )
    # wif.cpp reads the vectors that the Rust, TypeScript and Python tests
    # also read; name.cpp the account names that the Rust coder writes.
    target_compile_definitions(psibase-common-tests PRIVATE
        PSIBASE_WIF_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/wif-vectors.json"
        PSIBASE_ACCOUNT_NAME_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/account-names.json"
        PSIBASE_BLOCK_HEADER_V2_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/block-header-v2.json"
        PSIBASE_BLOCK_SECTIONS_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/block-sections.json"
        PSIBASE_DELTA_ATTEST_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/delta-attest.json"
        PSIBASE_TRANSACTION_TREE_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/transaction-tree.json"
        PSIBASE_INCLUSION_PROOF_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/inclusion-proof.json"
        PSIBASE_TX_PROOF_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../packages/system/Transact/test/tx-proof-vectors.json"
        PSIBASE_CLAIMS_VECTORS_DIR="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors"
        PSIBASE_CODE_ENTRIES_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/code-entries.json"
        PSIBASE_STATE_CHECKSUM_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/vectors/state-checksum.json"
        PSIBASE_FILES_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../../packages/user/Ipfs/vectors"
        PSIBASE_HOST_API_TABLE="${CMAKE_CURRENT_SOURCE_DIR}/../../../../doc/consensus/host-api.json")
    # push_refusal.cpp makes the answer to a refused push with the maker
    # RTransact answers with (a header that calls no host function);
    # inclusion_proof.cpp makes and checks the proof RTransact answers with;
    # tx_proof_vectors.cpp packs the request and the answer of /tx_proof.
    target_include_directories(psibase-common-tests PRIVATE
        ${CMAKE_CURRENT_SOURCE_DIR}/../../../../packages/system/Transact/include
        ${CMAKE_CURRENT_SOURCE_DIR}/../../../../packages/system/Accounts/include)
    target_link_libraries(psibase-common-tests psibase Catch2::Catch2WithMain Threads::Threads )
    set_target_properties(psibase-common-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    native_test(psibase-common-tests)

    # proof_memory.cpp counts what the proofs of a block take from the
    # allocator, by replacing operator new: a program of its own.
    add_executable(psibase-proof-memory-tests proof_memory.cpp)
    target_include_directories(psibase-proof-memory-tests PRIVATE
        ${CMAKE_CURRENT_SOURCE_DIR}/../../../../packages/system/Transact/include)
    target_link_libraries(psibase-proof-memory-tests psibase Catch2::Catch2WithMain Threads::Threads )
    set_target_properties(psibase-proof-memory-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    native_test(psibase-proof-memory-tests)

    # rust_twins.cpp is native only: it compares the fixture that the Rust
    # tests read (rust/psibase/tests/psio_twins.rs) with the C++ declarations.
    add_executable(psibase-psio-tests psio.cpp leaf_types.cpp methods.cpp schema.cpp wrappers.cpp tables.cpp json.cpp graphql.cpp rust_twins.cpp in_place_alloc.cpp trace_depth.cpp)
    target_compile_definitions(psibase-psio-tests PRIVATE
        PSIBASE_RUST_TWINS_FIXTURE="${CMAKE_CURRENT_SOURCE_DIR}/rust-twins.json")
    target_link_libraries(psibase-psio-tests psibase Catch2::Catch2WithMain Threads::Threads )

    # What must not compile (does_not_compile.cpp). A case is an object that
    # only its test builds: the test runs the build of that one target and
    # passes when the compiler stops with the words of the check. The file
    # without a case is built with everything else.
    add_library(psibase-does-compile OBJECT does_not_compile.cpp)
    target_link_libraries(psibase-does-compile psibase)
    function(psibase_does_not_compile case words)
        add_library(psibase-does-not-compile-${case} OBJECT EXCLUDE_FROM_ALL does_not_compile.cpp)
        target_compile_definitions(psibase-does-not-compile-${case} PRIVATE PSIBASE_TEST_${case})
        target_link_libraries(psibase-does-not-compile-${case} psibase)
        add_test(
            NAME n-psibase-does-not-compile-${case}
            COMMAND ${CMAKE_COMMAND} --build ${ROOT_BINARY_DIR} --target psibase-does-not-compile-${case})
        # (one build of the tree at a time)
        set_tests_properties(n-psibase-does-not-compile-${case} PROPERTIES
            PASS_REGULAR_EXPRESSION "${words}"
            RESOURCE_LOCK psibase-does-not-compile)
    endfunction()
    psibase_does_not_compile(TWO_ACTIONS "two names of one type collide under the supplied hash")
    psibase_does_not_compile(TWO_HISTORY_EVENTS "two names of one type collide under the supplied hash")
    psibase_does_not_compile(TWO_MERKLE_EVENTS "two names of one type collide under the supplied hash")
    psibase_does_not_compile(ACTION_WITHOUT_NUMBER "a reflected method has no number")
    psibase_does_not_compile(HISTORY_EVENT_WITHOUT_NUMBER "a reflected method has no number")
    psibase_does_not_compile(MERKLE_EVENT_WITHOUT_NUMBER "a reflected method has no number")
endif()

if(DEFINED IS_WASM)
    add_executable(psibase-psio-tests psio.cpp leaf_types.cpp methods.cpp schema.cpp wrappers.cpp tables.cpp json.cpp graphql.cpp trace_depth.cpp)
    target_link_libraries(psibase-psio-tests psibase catch2 boost psitestlib )
endif()

# PSIO as psibase uses it, natively and in a WASM guest (under psitest).
set_target_properties(psibase-psio-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
native_and_wasm_test(psibase-psio-tests)

add_compile_options( -Wall -Wstrict-aliasing -fstrict-aliasing )

# False positives of GCC 15: an append to a std::vector, and a std::string
# member of a row that its initializer sets.
set_source_files_properties(block_sections.cpp PROPERTIES
    COMPILE_OPTIONS "$<$<CXX_COMPILER_ID:GNU>:-Wno-stringop-overflow>")
set_source_files_properties(tables.cpp PROPERTIES
    COMPILE_OPTIONS "$<$<CXX_COMPILER_ID:GNU>:-Wno-maybe-uninitialized>")

# psibase-common-tests: one list of sources for the native program and the
# wasm program (below). wif.cpp is the native program's alone.
set(psibase_common_tests_sources
    name.cpp
    account_index.cpp
    token.cpp
    close_payload.cpp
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
    checksum256_text_vectors.cpp
    zip.cpp
)

if(DEFINED IS_NATIVE)
    link_directories(${ICU_LIBRARY_DIR})
    find_package(Threads REQUIRED)
    add_executable(psibase-common-tests ${psibase_common_tests_sources} wif.cpp)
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

    # psibase-common-tests as a wasm program that the build's tester runs
    # (gofractally/psibase#3477). The native program above is built only
    # with PSIBASE_BUILD_CPP_NODE; without it this is the C++ program that
    # reads the vector files.
    #
    # Not wif.cpp: it signs with the prover of the native library
    # (psibase/OpenSSLProver.hpp), which a wasm build does not have.
    #
    # The files are read by name from the directory the test runs in, as the
    # other wasm tests read theirs: each is copied, when the build is
    # configured, into psibase-common-tests-vectors/ of the build directory,
    # and the definitions are names under it. No path of the source tree is
    # in the program: it runs wherever that folder is beside it. The test
    # that writes its vector file writes the copy (the last test of
    # tx_proof_vectors.cpp says how the tree's file is made again);
    # inclusion_proof.cpp only reads its file, which its Rust maker writes.
    #
    # A refusal ends a wasm program, which has no exceptions. The lines that
    # expect one are compiled for the native program alone
    # (#ifndef COMPILING_WASM, in nine of the files): this entry holds the
    # code to what the vectors accept, not to what they refuse.
    set(psibase_common_tests_vectors psibase-common-tests-vectors)
    foreach(vector IN ITEMS
            doc/consensus/vectors/account-names.json
            doc/consensus/vectors/block-header-v2.json
            doc/consensus/vectors/block-sections.json
            doc/consensus/vectors/delta-attest.json
            doc/consensus/vectors/transaction-tree.json
            doc/consensus/vectors/inclusion-proof.json
            doc/consensus/vectors/code-entries.json
            doc/consensus/vectors/state-checksum.json
            doc/consensus/vectors/signed-transaction.json
            doc/consensus/vectors/signing-head.json
            doc/consensus/vectors/claim-gas.json
            doc/consensus/vectors/code-hash.json
            doc/consensus/vectors/checksum256-text.json
            doc/consensus/host-api.json
            packages/system/Transact/test/tx-proof-vectors.json)
        get_filename_component(vector_name ${vector} NAME)
        configure_file(${ROOT_SOURCE_DIR}/${vector}
            ${ROOT_BINARY_DIR}/${psibase_common_tests_vectors}/${vector_name} COPYONLY)
    endforeach()
    # (site_files.cpp: the two files of packages/user/Ipfs/vectors it reads)
    foreach(vector_name IN ITEMS vectors.json folders.json)
        configure_file(${ROOT_SOURCE_DIR}/packages/user/Ipfs/vectors/${vector_name}
            ${ROOT_BINARY_DIR}/${psibase_common_tests_vectors}/ipfs/${vector_name} COPYONLY)
    endforeach()

    add_executable(psibase-common-tests ${psibase_common_tests_sources})
    # (PSIBASE_CLAIMS_VECTORS_DIR: signed-transaction.json,
    # signing-head.json, claim-gas.json, code-hash.json and
    # checksum256-text.json are read from it.)
    target_compile_definitions(psibase-common-tests PRIVATE
        PSIBASE_ACCOUNT_NAME_VECTORS="${psibase_common_tests_vectors}/account-names.json"
        PSIBASE_BLOCK_HEADER_V2_VECTORS="${psibase_common_tests_vectors}/block-header-v2.json"
        PSIBASE_BLOCK_SECTIONS_VECTORS="${psibase_common_tests_vectors}/block-sections.json"
        PSIBASE_DELTA_ATTEST_VECTORS="${psibase_common_tests_vectors}/delta-attest.json"
        PSIBASE_TRANSACTION_TREE_VECTORS="${psibase_common_tests_vectors}/transaction-tree.json"
        PSIBASE_INCLUSION_PROOF_VECTORS="${psibase_common_tests_vectors}/inclusion-proof.json"
        PSIBASE_TX_PROOF_VECTORS="${psibase_common_tests_vectors}/tx-proof-vectors.json"
        PSIBASE_CLAIMS_VECTORS_DIR="${psibase_common_tests_vectors}"
        PSIBASE_CODE_ENTRIES_VECTORS="${psibase_common_tests_vectors}/code-entries.json"
        PSIBASE_STATE_CHECKSUM_VECTORS="${psibase_common_tests_vectors}/state-checksum.json"
        PSIBASE_FILES_VECTORS="${psibase_common_tests_vectors}/ipfs"
        PSIBASE_HOST_API_TABLE="${psibase_common_tests_vectors}/host-api.json")
    target_link_libraries(psibase-common-tests psibase catch2 boost psitestlib )
    set_target_properties(psibase-common-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
    # Each test's name and time is printed as it ends (--durations): a run
    # that a refusal ends says by that which test it was in. Not -s, which
    # prints every check of the loops that go through a block byte by byte.
    add_test(
        NAME t-psibase-common-tests
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND ${PSIBASE_TESTER_EXECUTABLE} psibase-common-tests.wasm --durations yes
    )
    set_tests_properties(t-psibase-common-tests PROPERTIES ENVIRONMENT "${PSIBASE_TESTER_ENVIRONMENT}")
endif()

# PSIO as psibase uses it, natively and in a WASM guest (under psitest).
set_target_properties(psibase-psio-tests PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})
native_and_wasm_test(psibase-psio-tests)

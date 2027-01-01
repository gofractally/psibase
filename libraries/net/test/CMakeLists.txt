find_package(Threads REQUIRED)
find_package(Boost CONFIG REQUIRED)

link_directories( ${ICU_LIBRARY_DIR} )

add_executable(test_random_timer test_random_timer.cpp)
target_include_directories(test_random_timer PUBLIC ../include)
target_link_libraries(test_random_timer PUBLIC Catch2::Catch2WithMain Threads::Threads Boost::headers)

add_test(NAME test_random_timer COMMAND test_random_timer)

add_executable(test_mock_timer test_mock_timer.cpp mock_timer.cpp)
target_include_directories(test_mock_timer PUBLIC ../include)
target_link_libraries(test_mock_timer PUBLIC Catch2::Catch2WithMain Threads::Threads Boost::headers)

add_test(NAME test_mock_timer COMMAND test_mock_timer)

add_executable(test_shortest_path_routing test_shortest_path_routing.cpp connection_pair.cpp)
target_include_directories(test_shortest_path_routing PUBLIC ../include)
target_link_libraries(test_shortest_path_routing PUBLIC Catch2::Catch2 psibase Threads::Threads Boost::headers)
add_test(NAME test_shortest_path_routing COMMAND test_shortest_path_routing --log-filter "Severity >= debug")

add_executable(test_consensus test_consensus.cpp test_cft_consensus.cpp test_bft_consensus.cpp test_consensus_record.cpp test_signatures.cpp test_block_parts.cpp test_state_deltas.cpp test_delta_join.cpp test_delta_attest.cpp test_exact_bytes.cpp test_claim_without_service.cpp test_named_block_forks.cpp test_consensus_change.cpp test_code_by_hash.cpp test_producer_message_routing.cpp test_producer_message_claim.cpp test_keys_in_running_chain.cpp test_relay_line.cpp test_snapshot_tools.cpp test_candidate_key.cpp test_snapshot_events.cpp test_unasked_headers.cpp test_block_data.cpp test_printed_bytes.cpp test_block_ahead.cpp test_producer_queue.cpp connection_pair.cpp mock_timer.cpp test_util.cpp main.cpp)
target_include_directories(test_consensus PUBLIC ../include)
# (how a test prints bytes, <psibase/printedBytes.hpp>: one printer for these
# tests and for the test modules of services)
target_include_directories(test_consensus PRIVATE ../../psibase/tester/include)
# (test_delta_join.cpp gives a joiner the HTTP server's own stream session,
# websocket_delta_stream_session.hpp, on a socket of the test's)
target_include_directories(test_consensus PRIVATE ../../psibase_http)
target_link_libraries(test_consensus PUBLIC Catch2::Catch2 psibase psibase_http services_system)

# The ctest entries of test_consensus. An entry runs the cases of one tag,
# and consensus_test() keeps the tag. The last entry, test_consensus-rest,
# runs every case that has none of the tags kept: a case with a new tag, or
# with no tag, is run without a line here, and only an entry that runs a
# tag keeps its cases out of the rest.
set(test_consensus_tags)
macro(consensus_test name tag)
    add_test(
        NAME ${name}
        WORKING_DIRECTORY ${ROOT_BINARY_DIR}
        COMMAND test_consensus "[${tag}]"
    )
    list(APPEND test_consensus_tags ${tag})
endmacro()

consensus_test(test_consensus combined)

consensus_test(test_consensus-cft cft)

consensus_test(test_consensus-bft bft)

# Blocks dated ahead of a node's clock (test_block_ahead.cpp)
consensus_test(test_consensus-ahead ahead)

target_compile_definitions(test_consensus PRIVATE
    PSIBASE_BLOCK_SECTIONS_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/block-sections.json"
    PSIBASE_DELTA_ATTEST_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/delta-attest.json"
    PSIBASE_DELTA_ATTEST_RULES_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/delta-attest-rules.json"
    PSIBASE_CLAIM_WITHOUT_SERVICE_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/claim-without-service.json"
    PSIBASE_CONSENSUS_CHANGE_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/consensus-change.json"
    PSIBASE_JOIN_FALLBACK_VECTOR="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/join-fallback.json"
    PSIBASE_CANDIDATE_KEY_VECTOR="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/candidate-key.json"
    PSIBASE_SNAPSHOT_OWN_ROWS_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/snapshot-own-rows.json")

consensus_test(test_consensus-parts parts)

consensus_test(test_consensus-deltas deltas)

consensus_test(test_consensus-attest delta-attest)

# (nodes with psinode's routing: what a relay does with a service's
# message for the producers)
consensus_test(test_consensus-producer-message producer-message)

consensus_test(test_consensus-keyed-change keyed-change)

# (a change of consensus changes one thing, one at a time:
# doc/consensus/header-v2.md, L5 and L6)
consensus_test(test_consensus-consensus-change consensus-change)

# (the code of a claim is named by its whole hash, and a verify run
# enters an action by hash: doc/consensus/claims-build.md, H.3, H.5, 5.3)
consensus_test(test_consensus-code-by-hash code-by-hash)

# The two entries above read test services (VerifyMirror.wasm,
# VerifyWithCall.wasm, VerifyFlagsService.wasm). Those are built when a test
# is run and not by the default build: the fixture wasm-tests of
# rust/CMakeLists.txt (gofractally/psibase#3523), as the node's entries that
# install a test package have it (programs/psinode/CMakeLists.txt).
set_tests_properties(test_consensus-consensus-change test_consensus-code-by-hash
    PROPERTIES FIXTURES_REQUIRED wasm-tests)

# (the snapshot tools on the directory of a node: the test runs them, wasm
# programs of the wasm part of the build, in processes of the build's tester,
# PSIBASE_TESTER)
add_dependencies(test_consensus psibase-tester)
target_compile_definitions(test_consensus PRIVATE
    PSIBASE_PSITEST_EXECUTABLE="${PSIBASE_TESTER_EXECUTABLE}"
    PSIBASE_SNAPSHOT_TOOLS_DIR="${ROOT_BINARY_DIR}/share/psibase/wasm")
consensus_test(test_consensus-snapshot-tools snapshot-tools)

# (the proof that a node holds a block key, for the account that registers
# it as a candidate: POST /native/admin/keys/prove)
consensus_test(test_consensus-candidate-key candidate-key)

# (two producers that come to a relay after they were connected to each
# other)
consensus_test(test_consensus-relay-line relay-line)

consensus_test(test_consensus-record record)

# A snapshot between nodes: the sender and the loader
consensus_test(test_consensus-snapshot snapshot)

# Every case that the entries above leave out. The filter is exclusions
# alone, and such a filter does not select a hidden case: the cases hidden
# on purpose ([.record-cost], [.record-full-disk]) stay out. A run of no
# case fails ("No tests ran"), here as in the entries above: none of them
# passes on nothing.
set(test_consensus_rest "")
foreach(tag IN LISTS test_consensus_tags)
    string(APPEND test_consensus_rest "~[${tag}]")
endforeach()
add_test(
    NAME test_consensus-rest
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "${test_consensus_rest}"
)

set_tests_properties(
    test_consensus test_consensus-cft test_consensus-bft test_consensus-record
    PROPERTIES TIMEOUT 900
)

# The vectors shared with the Rust node's tests
# (rust/node/psinode-net/tests/golden.rs reads the same file): see
# doc/consensus/vectors/README.md.
add_executable(test_vectors test_vectors.cpp)
target_include_directories(test_vectors PUBLIC ../include)
target_link_libraries(test_vectors PUBLIC Catch2::Catch2WithMain psibase)
target_compile_definitions(test_vectors PRIVATE
    PSIBASE_PEER_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/peer-messages.json"
    PSIBASE_LEAVING_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/leaving.json"
    PSIBASE_RECORD_VECTOR="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/consensus-record.bin"
    PSIBASE_RECORD_VECTOR_LIST="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/consensus-record.json"
    PSIBASE_CONSENSUS_FINALITY_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/consensus-finality.json"
    PSIBASE_SNAPSHOT_THRESHOLD_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/snapshot-signature-threshold.json")

add_test(NAME test_vectors COMMAND test_vectors)

add_executable(bft_fuzz bft_fuzz.cpp test_util.cpp fuzz.cpp)
target_include_directories(bft_fuzz PUBLIC ../include)
target_include_directories(bft_fuzz PRIVATE ../../psibase/tester/include)
target_link_libraries(bft_fuzz PUBLIC Catch2::Catch2WithMain psibase services_system)

add_executable(joint_bft_fuzz joint_bft_fuzz.cpp test_util.cpp fuzz.cpp)
target_include_directories(joint_bft_fuzz PUBLIC ../include)
target_include_directories(joint_bft_fuzz PRIVATE ../../psibase/tester/include)
target_link_libraries(joint_bft_fuzz PUBLIC Catch2::Catch2WithMain psibase services_system)

# What the fuzzers check (that no two nodes commit different blocks, that
# all nodes end on one head) is written with assert, and so are the
# invariants of the consensus code they drive. A Release build defines
# NDEBUG, and the fuzzers would then only find crashes.
foreach(target bft_fuzz joint_bft_fuzz)
    target_compile_options(${target} PRIVATE -UNDEBUG)
endforeach()

set(PSIBASE_FUZZER "None" CACHE STRING "The fuzzer framework to use. Possible values: AFL None")

if (${PSIBASE_FUZZER} STREQUAL "AFL")
    find_program(AFL_CLANG_LTO afl-clang-lto++ REQUIRED)

    configure_file(afl-clang-lto++.in afl-clang-lto++ USE_SOURCE_PERMISSIONS @ONLY)

    foreach(target bft_fuzz joint_bft_fuzz)
        set_property(TARGET ${target} PROPERTY CXX_COMPILER_LAUNCHER /usr/bin/env;AFL_LLVM_ALLOWLIST=${CMAKE_CURRENT_SOURCE_DIR}/bft_fuzz.txt;${CMAKE_CURRENT_BINARY_DIR}/afl-clang-lto++)
        set_property(TARGET ${target} PROPERTY CXX_LINKER_LAUNCHER /usr/bin/env;AFL_LLVM_ALLOWLIST=${CMAKE_CURRENT_SOURCE_DIR}/bft_fuzz.txt;${CMAKE_CURRENT_BINARY_DIR}/afl-clang-lto++)
     endforeach()
endif()

#add_executable(test_direct_routing test_direct_routing.cpp mock_timer.cpp)
#target_include_directories(test_direct_routing PUBLIC ../include)
#target_link_libraries(test_direct_routing PUBLIC Catch2::Catch2WithMain)

#add_executable(test_integrated test_integrated.cpp mock_timer.cpp)
#target_include_directories(test_integrated PUBLIC ../include)
#target_link_libraries(test_integrated PUBLIC Catch2::Catch2WithMain psibase)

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

add_executable(test_consensus test_consensus.cpp test_cft_consensus.cpp test_bft_consensus.cpp test_consensus_record.cpp test_signatures.cpp test_block_parts.cpp test_state_deltas.cpp test_delta_join.cpp test_delta_attest.cpp test_exact_bytes.cpp test_claim_without_service.cpp test_consensus_change.cpp test_producer_message_routing.cpp test_producer_message_claim.cpp test_keys_in_running_chain.cpp test_relay_line.cpp test_snapshot_tools.cpp test_candidate_key.cpp test_snapshot_events.cpp test_unasked_headers.cpp test_block_data.cpp test_printed_bytes.cpp test_block_ahead.cpp connection_pair.cpp mock_timer.cpp test_util.cpp main.cpp)
target_include_directories(test_consensus PUBLIC ../include)
# (test_delta_join.cpp gives a joiner the HTTP server's own stream session,
# websocket_delta_stream_session.hpp, on a socket of the test's)
target_include_directories(test_consensus PRIVATE ../../psibase_http)
target_link_libraries(test_consensus PUBLIC Catch2::Catch2 psibase psibase_http services_system)

add_test(
    NAME test_consensus
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[combined]"
)

add_test(
    NAME test_consensus-cft
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[cft]"
)

add_test(
    NAME test_consensus-bft
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[bft]"
)

# Blocks dated ahead of a node's clock (test_block_ahead.cpp)
add_test(
    NAME test_consensus-ahead
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[ahead]"
)

target_compile_definitions(test_consensus PRIVATE
    PSIBASE_BLOCK_SECTIONS_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/block-sections.json"
    PSIBASE_DELTA_ATTEST_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/delta-attest.json"
    PSIBASE_DELTA_ATTEST_RULES_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/delta-attest-rules.json"
    PSIBASE_CLAIM_WITHOUT_SERVICE_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/claim-without-service.json"
    PSIBASE_CONSENSUS_CHANGE_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/consensus-change.json"
    PSIBASE_JOIN_FALLBACK_VECTOR="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/join-fallback.json"
    PSIBASE_CANDIDATE_KEY_VECTOR="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/candidate-key.json"
    PSIBASE_SNAPSHOT_OWN_ROWS_VECTORS="${CMAKE_CURRENT_SOURCE_DIR}/../../../doc/consensus/vectors/snapshot-own-rows.json")

add_test(
    NAME test_consensus-parts
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[parts]"
)

add_test(
    NAME test_consensus-deltas
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[deltas]"
)

add_test(
    NAME test_consensus-attest
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[delta-attest]"
)

# (nodes with psinode's routing: what a relay does with a service's
# message for the producers)
add_test(
    NAME test_consensus-producer-message
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[producer-message]"
)

add_test(
    NAME test_consensus-keyed-change
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[keyed-change]"
)

# (a change of consensus changes one thing, one at a time:
# doc/consensus/header-v2.md, L5 and L6)
add_test(
    NAME test_consensus-consensus-change
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[consensus-change]"
)

# (the snapshot tools on the directory of a node: the test runs them, wasm
# programs of the wasm part of the build, in processes of the build's tester,
# PSIBASE_TESTER)
add_dependencies(test_consensus psibase-tester)
target_compile_definitions(test_consensus PRIVATE
    PSIBASE_PSITEST_EXECUTABLE="${PSIBASE_TESTER_EXECUTABLE}"
    PSIBASE_SNAPSHOT_TOOLS_DIR="${ROOT_BINARY_DIR}/share/psibase/wasm")
add_test(
    NAME test_consensus-snapshot-tools
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[snapshot-tools]"
)

# (the proof that a node holds a block key, for the account that registers
# it as a candidate: POST /native/admin/keys/prove)
add_test(
    NAME test_consensus-candidate-key
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[candidate-key]"
)

# (two producers that come to a relay after they were connected to each
# other)
add_test(
    NAME test_consensus-relay-line
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[relay-line]"
)

add_test(
    NAME test_consensus-record
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[record]"
)

# A snapshot between nodes: the sender and the loader
add_test(
    NAME test_consensus-snapshot
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "[snapshot]"
)

# Every case that no entry above names by its tag: the cases with another
# tag and the cases with none. A case is run by ctest whatever its tag is;
# a tag that gets an entry of its own is added to this list. (The hidden
# cases, [.record-cost] and [.record-full-disk], stay hidden: a filter of
# exclusions alone does not select them.)
set(TEST_CONSENSUS_TAGS_WITH_AN_ENTRY
    combined cft bft ahead parts deltas delta-attest producer-message keyed-change
    consensus-change snapshot-tools candidate-key relay-line record snapshot)
set(TEST_CONSENSUS_REST "")
foreach(tag IN LISTS TEST_CONSENSUS_TAGS_WITH_AN_ENTRY)
    string(APPEND TEST_CONSENSUS_REST "~[${tag}]")
endforeach()
add_test(
    NAME test_consensus-rest
    WORKING_DIRECTORY ${ROOT_BINARY_DIR}
    COMMAND test_consensus "${TEST_CONSENSUS_REST}"
)

set_tests_properties(
    test_consensus test_consensus-cft test_consensus-bft test_consensus-record
    test_consensus-rest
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
target_link_libraries(bft_fuzz PUBLIC Catch2::Catch2WithMain psibase services_system)

add_executable(joint_bft_fuzz joint_bft_fuzz.cpp test_util.cpp fuzz.cpp)
target_include_directories(joint_bft_fuzz PUBLIC ../include)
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

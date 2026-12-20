add_system_test(Producers src/Producers-test.cpp)

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

# Keep this copy identical to doc/consensus/vectors/candidate-key.json,
# which the Rust node's consensus_sim candidate_key proof test generates.
configure_file(candidate-key.json ${ROOT_BINARY_DIR}/candidate-key.json COPYONLY)

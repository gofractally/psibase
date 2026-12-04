add_system_test(VerifyBls VerifyBls-test.cpp)

# The cases are the shared vectors of doc/consensus/vectors (the Rust reader
# is rust/node/psinode-difftest/tests/bls_vectors.rs). A test reads files
# from the directory it runs in.
configure_file(${ROOT_SOURCE_DIR}/doc/consensus/vectors/bls.json ${ROOT_BINARY_DIR}/bls.json COPYONLY)
configure_file(${ROOT_SOURCE_DIR}/doc/consensus/vectors/bls-published.json ${ROOT_BINARY_DIR}/bls-published.json COPYONLY)

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

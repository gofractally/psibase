add_system_test(Producers src/Producers-test.cpp)

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

# A candidate's proof of its key, as the node makes it. The file is the node
# session's vector, doc/consensus/vectors/candidate-key.json at commit
# 5ac62029d of the branch claude/rs-sync, copied here unchanged; when that
# branch is in, this copy goes and the test reads the one in doc/.
configure_file(candidate-key.json ${ROOT_BINARY_DIR}/candidate-key.json COPYONLY)

add_user_test(CommonApi CommonApi-test.cpp)

# What GET /common/checkers answers (doc/consensus/claims-build.md, 3.4)
configure_file(${ROOT_SOURCE_DIR}/doc/consensus/vectors/checkers.json ${ROOT_BINARY_DIR}/checkers.json COPYONLY)

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

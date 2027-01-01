add_system_test(Accounts src/Accounts-pql-test.cpp src/Accounts-names-test.cpp
                src/Accounts-signout-test.cpp src/Accounts-subaccounts-test.cpp)

# The names of a sub-account, which Accounts-subaccounts-test.cpp holds the
# C++ readers of an account's row to (the Rust wrapper of the service is
# held to the same file)
configure_file(${ROOT_SOURCE_DIR}/doc/consensus/vectors/sub-accounts.json ${ROOT_BINARY_DIR}/sub-accounts.json COPYONLY)

add_system_test(Accounts src/Accounts-pql-test.cpp src/Accounts-names-test.cpp
                src/Accounts-signout-test.cpp src/Accounts-subaccounts-test.cpp
                src/Accounts-recovery-test.cpp)

# Accounts-pql-test.cpp holds two files to what the query service answers:
# ../schema.bin (the schema a reader's queries are prepared against at build
# time) and vectors/accounts-pql.json (the packed request and answer of each
# of its queries). The test reads them where they are in the source tree, and
# a run with PSIO_WRITE_FIXTURES=1 in its environment writes them there.
foreach(suffix "" "-debug")
    if(TARGET Accounts-test${suffix})
        target_compile_definitions(Accounts-test${suffix} PRIVATE
            ACCOUNTS_TEST_DIR="${CMAKE_CURRENT_SOURCE_DIR}")
    endif()
endforeach()

# The names of a sub-account, which Accounts-subaccounts-test.cpp holds the
# C++ readers of an account's row to (the Rust wrapper of the service is
# held to the same file)
configure_file(${ROOT_SOURCE_DIR}/doc/consensus/vectors/sub-accounts.json ${ROOT_BINARY_DIR}/sub-accounts.json COPYONLY)

add_system_test(AuthSig src/AuthSig-test.cpp src/AuthSig-control-test.cpp)

# The query service's pql door, and the two files that are held to what it
# answers: vectors/record-pql.json (the packed request and answer of each
# case, and of each page of a recovery partner's two lists) and ../schema.bin
# (the schema a page's queries are prepared against at build time). The test
# reads them where they are in the source tree, and a run with
# PSIO_WRITE_FIXTURES=1 in its environment writes them there.
add_system_test(AuthSig-pql src/AuthSig-pql-test.cpp)
foreach(suffix "" "-debug")
    if(TARGET AuthSig-pql-test${suffix})
        target_compile_definitions(AuthSig-pql-test${suffix} PRIVATE
            AUTHSIG_TEST_DIR="${CMAKE_CURRENT_SOURCE_DIR}")
    endif()
endforeach()

# The UI event the service emits when what is stored of an account changed,
# and the two files that are held to the running service there:
# vectors/ui-changed.json (the body a subscriber is sent) and
# vectors/partner-actions.json (the name and the packed arguments of the
# five actions of a recovery partner). Read and written where they are in
# the source tree, as the pql test's files are.
add_system_test(AuthSig-events src/AuthSig-events-test.cpp)
foreach(suffix "" "-debug")
    if(TARGET AuthSig-events-test${suffix})
        target_compile_definitions(AuthSig-events-test${suffix} PRIVATE
            AUTHSIG_TEST_DIR="${CMAKE_CURRENT_SOURCE_DIR}")
    endif()
endforeach()

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

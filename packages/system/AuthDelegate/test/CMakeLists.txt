add_system_test(AuthDelegate src/AuthDelegate-test.cpp)

# The query service's pql door, and the two files that are held to what it
# answers: vectors/owner-pql.json (the packed request and answer of one
# query) and ../schema.bin (the schema a reader's queries are prepared
# against at build time). The test reads them where they are in the source
# tree, and a run with PSIO_WRITE_FIXTURES=1 in its environment writes them
# there.
add_system_test(AuthDelegate-pql src/AuthDelegate-pql-test.cpp)
foreach(suffix "" "-debug")
    if(TARGET AuthDelegate-pql-test${suffix})
        target_compile_definitions(AuthDelegate-pql-test${suffix} PRIVATE
            AUTHDELEGATE_TEST_DIR="${CMAKE_CURRENT_SOURCE_DIR}")
    endif()
endforeach()

set(CMAKE_EXPORT_COMPILE_COMMANDS on)

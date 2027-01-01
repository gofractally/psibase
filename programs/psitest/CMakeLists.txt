find_package(Boost 1.75 CONFIG REQUIRED COMPONENTS filesystem)

# The target is psitest; the program it makes is psitestc (the names of the
# programs: the top CMakeLists.txt).
add_executable(psitest main.cpp)
set_target_properties(psitest PROPERTIES OUTPUT_NAME psitestc)
target_include_directories(psitest PRIVATE "${CMAKE_SOURCE_DIR}/libraries/psibase/native/tests")

# The test module runs on wasmtime in every build, whichever engine the node
# (and so the services of a test chain) has: see main.cpp, test_module.
if(APPLE)
    target_link_libraries(psitest
        psibase
        psizam-wasmtime
        ${Boost_LIBRARIES}
    )
elseif(UNIX)
    target_link_libraries(psitest
        psibase
        psizam-wasmtime
        ${Boost_LIBRARIES}
        -static-libgcc
        -static-libstdc++
    )
endif()

target_link_directories(psitest PUBLIC ${ICU_LIBRARY_DIR} )

set_target_properties(psitest PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})

# The C++ tester is the build's tester only with -DPSIBASE_TESTER=cpp (the top
# CMakeLists.txt). With rust it is not part of `all` and is not installed
# (`ninja psitest` still builds it), and its own tests, below, are not
# registered.
if(PSIBASE_TESTER STREQUAL "cpp")
    install(TARGETS psitest RUNTIME COMPONENT Tester)
    psibase_install_program_link(psitest psitestc Tester)
else()
    set_target_properties(psitest PROPERTIES EXCLUDE_FROM_ALL ON)
endif()

# (gdb loads <program>-gdb.py for a program: the copies are named for psitestc.)
configure_file(psitest-gdb.py ${ROOT_BINARY_DIR}/psitestc-gdb.py COPYONLY)
configure_file(psibase.py ${ROOT_BINARY_DIR}/share/psibase/python/psibase.py COPYONLY)

include(GNUInstallDirs)
install(FILES ${CMAKE_CURRENT_SOURCE_DIR}/psitest-gdb.py DESTINATION ${CMAKE_INSTALL_DATADIR}/gdb/auto-load/${CMAKE_INSTALL_FULL_BINDIR} COMPONENT Tester RENAME psitestc-gdb.py)
install(FILES ${CMAKE_CURRENT_SOURCE_DIR}/psibase.py DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/python COMPONENT Tester)
# TODO: find out why this is necessary. Without this,
# psitest, when compiled with gcc, produces
# "longjmp causes uninitialized stack frame"
# when the --subst option is used.
# target_compile_options(psitest PRIVATE -D_FORTIFY_SOURCE=0)

if(NOT PSIBASE_TESTER STREQUAL "cpp")
    return()
endif()

# psitest itself. The modules are WebAssembly text, which the engine reads.
set(psitest_modules "${CMAKE_CURRENT_SOURCE_DIR}/tests")

# The engine the test module runs on. A build that put another engine here
# would change what every t-* and rs-* result means (gofractally/psibase#2231).
add_test(NAME psitest-engine COMMAND psitest --version)
set_tests_properties(psitest-engine PROPERTIES
    PASS_REGULAR_EXPRESSION "test module engine: wasmtime \\(")

add_test(NAME psitest-module-runs COMMAND psitest "${psitest_modules}/exit.wat")
set_tests_properties(psitest-module-runs PROPERTIES
    PASS_REGULAR_EXPRESSION "hello from the test module" TIMEOUT 60)

# A test module that never returns is stopped by --timeout, long before
# ctest's own limit, and the run fails.
add_test(NAME psitest-runaway-module-is-stopped
    COMMAND psitest --timeout 1 "${psitest_modules}/runaway.wat")
set_tests_properties(psitest-runaway-module-is-stopped PROPERTIES
    PASS_REGULAR_EXPRESSION "the test module was stopped: it ran longer than the 1 s"
    TIMEOUT 60)

add_test(NAME psitest-module-trap COMMAND psitest "${psitest_modules}/trap.wat")
set_tests_properties(psitest-module-trap PROPERTIES
    PASS_REGULAR_EXPRESSION "test module trapped: .*unreachable" TIMEOUT 60)

# pushStoredBlock: rows a chain made with the node's library are pushed to a
# tester chain by a module (the twin of rust/node/psitest/tests/stored_block.rs)
add_executable(psitest-stored-block tests/stored_block.cpp)
target_include_directories(psitest-stored-block PRIVATE
    "${CMAKE_SOURCE_DIR}/libraries/psibase/native/tests")
target_link_directories(psitest-stored-block PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(psitest-stored-block PRIVATE psibase Catch2::Catch2WithMain)
add_test(NAME psitest-stored-block COMMAND psitest-stored-block)
set_tests_properties(psitest-stored-block PROPERTIES
    ENVIRONMENT "PSITEST_EXECUTABLE=$<TARGET_FILE:psitest>" TIMEOUT 120)

# A test chain indexes: the chain the Rust node recorded with index requests
# is built by a module, pushed by a module as stored rows, and read back by
# the numbers of the events databases (the twin of
# rust/node/psitest/tests/index.rs)
add_executable(psitest-index tests/index.cpp)
target_include_directories(psitest-index PRIVATE
    "${CMAKE_SOURCE_DIR}/libraries/psibase/native/tests")
target_compile_definitions(psitest-index PRIVATE
    PSIBASE_INDEX_BLOCK_VECTORS="${CMAKE_SOURCE_DIR}/rust/node/psinode-native/tests/data/index-block-vectors.txt")
target_link_directories(psitest-index PRIVATE ${ICU_LIBRARY_DIR})
target_link_libraries(psitest-index PRIVATE psibase Catch2::Catch2WithMain)
add_test(NAME psitest-index COMMAND psitest-index)
set_tests_properties(psitest-index PROPERTIES
    ENVIRONMENT "PSITEST_EXECUTABLE=$<TARGET_FILE:psitest>" TIMEOUT 300)

# Removing is refused: a module that asks for a file and an empty directory
# to be removed is told "not supported" for both, and both are still there
# (the module looks, and exits with 0 only then).
file(MAKE_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/remove-test/empty")
file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/remove-test/file" "kept\n")
add_test(NAME psitest-module-remove-is-refused
    COMMAND psitest "${psitest_modules}/remove.wat"
            "${CMAKE_CURRENT_BINARY_DIR}/remove-test/file"
            "${CMAKE_CURRENT_BINARY_DIR}/remove-test/empty")
set_tests_properties(psitest-module-remove-is-refused PROPERTIES TIMEOUT 60)

# No engine but wasmtime is tried.
add_test(NAME psitest-module-unknown-import
    COMMAND psitest "${psitest_modules}/unknown-import.wat")
set_tests_properties(psitest-module-unknown-import PROPERTIES
    PASS_REGULAR_EXPRESSION "test module failed on wasmtime: .*notATesterFunction" TIMEOUT 60)

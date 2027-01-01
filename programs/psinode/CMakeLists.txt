# The node program written in C++, its two tools, the tests that start it
# and its install line are configured only with PSIBASE_BUILD_CPP_NODE (the
# top CMakeLists.txt). Without it this directory registers the tests of the
# Python helpers that start no node and copies the config template (at the
# end), and nothing else; the Rust node's entries (rust/CMakeLists.txt) run
# the node tests of tests/ on psinoder.
if(PSIBASE_BUILD_CPP_NODE)
    if(ENABLE_SSL)
        if (BUILD_STATIC)
            set(OPENSSL_USE_STATIC_LIBS TRUE)
        endif()
        find_package(OpenSSL REQUIRED SSL)
    endif()

    # The target is psinode; the program it makes is psinodec (the names of
    # the programs: the top CMakeLists.txt).
    add_executable(psinode main.cpp init.cpp)
    set_target_properties(psinode PROPERTIES OUTPUT_NAME psinodec)

    target_link_libraries(psinode
        services_system
        psibase_http
        psibase_net
    )
    target_link_directories( psinode PUBLIC ${ICU_LIBRARY_DIR} )

    if(ENABLE_SSL)
        target_compile_definitions(psinode PUBLIC PSIBASE_ENABLE_SSL)
        target_link_libraries(psinode OpenSSL::SSL)
    endif()

    if(BUILD_STATIC AND UNIX AND NOT APPLE)
        target_link_libraries(psinode -static-libgcc -static-libstdc++)
    endif()

    target_include_directories(psinode PUBLIC
        ../../libraries/psibase/service/include
        ../../packages/psibase_tests)
    set_target_properties(psinode PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})

    # Fills the native artifact cache from package files; see precompile.cpp.
    add_executable(psibase-precompile precompile.cpp)
    target_link_libraries(psibase-precompile psibase)
    target_link_directories(psibase-precompile PUBLIC ${ICU_LIBRARY_DIR})
    set_target_properties(psibase-precompile PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})

    # The merges and delta sets of a chain's state deltas, from a directory of
    # block-delta files; see delta_merge.cpp.
    add_executable(psibase-delta-merge delta_merge.cpp)
    target_link_libraries(psibase-delta-merge psibase)
    target_link_directories(psibase-delta-merge PUBLIC ${ICU_LIBRARY_DIR})
    set_target_properties(psibase-delta-merge PROPERTIES RUNTIME_OUTPUT_DIRECTORY ${ROOT_BINARY_DIR})

    # The process statistics of /native/admin/perf on macOS (MachPerf.hpp),
    # checked against a process that knows what it holds.
    if(APPLE)
        add_executable(psinode-mach-perf tests/mach_perf_main.cpp)
        add_test(NAME psinode_mach_perf COMMAND psinode-mach-perf)
    endif()
endif()

find_package(Python COMPONENTS Interpreter)
if(Python_Interpreter_FOUND)
    # These tests would otherwise fail one by one with ModuleNotFoundError.
    execute_process(
        COMMAND ${Python_EXECUTABLE} -c "import requests, urllib3, websockets, cryptography"
        RESULT_VARIABLE psinode_test_modules_missing OUTPUT_QUIET ERROR_VARIABLE psinode_test_modules_error)
    if(psinode_test_modules_missing)
        string(REGEX MATCH "No module named '[^']+'" psinode_test_module "${psinode_test_modules_error}")
        message(WARNING
            "The psinode tests will fail: ${Python_EXECUTABLE} is missing Python modules "
            "(${psinode_test_module}). Install them with\n"
            "  ${Python_EXECUTABLE} -m pip install -r ${CMAKE_CURRENT_SOURCE_DIR}/tests/requirements.txt\n"
            "or configure with -DPython_EXECUTABLE=<a python that has them>.")
    endif()
    if(PSIBASE_BUILD_CPP_NODE)
        if(NOT LIBSOFTHSM2)
            find_library(LIBSOFTHSM2 libsofthsm2.so PATH_SUFFIXES softhsm)
        endif()
        find_program(SOFTHSM2_UTIL softhsm2-util)
        if(NOT LIBSOFTHSM2 OR NOT SOFTHSM2_UTIL)
            message(WARNING
                "SoftHSM 2 was not found (softhsm2-util and libsofthsm2.so): the psinode tests that "
                "sign with a hardware key (test_crash, test_psibase) will fail.")
        endif()
        find_library(LIBSOFTHSM2 libsofthsm2.so PATH_SUFFIXES softhsm)
        if(LIBSOFTHSM2)
            set(LIBSOFTHSM2_ARG --libsofthsm2=${LIBSOFTHSM2})
        else()
            set(LIBSOFTHSM2_ARG)
        endif()
    endif()
    # The tests pack and read with PSIO's Python package, from the pinned checkout.
    set(PSINODE_TEST_PYTHONPATH ${PSIBASE_PSIO_SOURCE_DIR}/python/src)
    function(add_psinode_test name)
        add_test(
            NAME psinode_${name}
            COMMAND ${Python_EXECUTABLE} ${name}.py --psinode=$<TARGET_FILE:psinode> ${ARGN}
            WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
        set_tests_properties(psinode_${name} PROPERTIES
            ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH})
    endfunction()
    # THE CASES OF A TEST FILE BUT FOR THOSE KNOWN TO FAIL: `out` gets
    # `<class>.<case>` of every case of tests/<name>.py that is not among
    # the arguments after `class`, for the entry of the file. A case that
    # cannot pass on this node program until a row of
    # doc/consensus/cpp-follows.md is built is an entry of its own that is
    # expected to fail (the `foreach` where this is called: the mark and
    # its comment are written out there, where tools/check-known-failures.py
    # reads them), and the entry of the file runs every other case. So a
    # mark covers no case that passes, and a case that turns red later is
    # not read as known. The cases are read from the file: one that is added
    # there is run without being named here, and a case named here that the
    # file no longer has stops the configuration.
    function(psinode_cases_but out name class)
        set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
            ${CMAKE_CURRENT_SOURCE_DIR}/tests/${name}.py)
        file(STRINGS ${CMAKE_CURRENT_SOURCE_DIR}/tests/${name}.py lines
            REGEX "^    (async )?def test_[A-Za-z0-9_]+\\(")
        set(cases)
        set(marked)
        foreach(line IN LISTS lines)
            string(REGEX REPLACE "^.*def (test_[A-Za-z0-9_]+)\\(.*$" "\\1" case "${line}")
            if(case IN_LIST ARGN)
                list(APPEND marked ${case})
            else()
                list(APPEND cases ${class}.${case})
            endif()
        endforeach()
        list(LENGTH ARGN known_n)
        list(LENGTH marked marked_n)
        if(NOT marked_n EQUAL known_n)
            message(FATAL_ERROR
                "tests/${name}.py: its cases were not read as expected: "
                "${marked_n} of the ${known_n} that are known to fail")
        endif()
        set(${out} ${cases} PARENT_SCOPE)
    endfunction()
    add_test(
        NAME py_test_name
        COMMAND ${Python_EXECUTABLE} test_name.py
        WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
    set_tests_properties(py_test_name PROPERTIES
        ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH})
    add_test(
        NAME py_test_psibase_types
        COMMAND ${Python_EXECUTABLE} test_psibase_types.py
        WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
    set_tests_properties(py_test_psibase_types PROPERTIES
        ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH})
    add_test(
        NAME py_test_wif
        COMMAND ${Python_EXECUTABLE} test_wif.py
        WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
    set_tests_properties(py_test_wif PROPERTIES
        ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH})
    # The one case in which the tests' HTTP helper sends a request again
    # (a node's idle close meeting the request), and the dropped
    # connections it must not take for it. No node is started.
    add_test(
        NAME py_test_keepalive_retry
        COMMAND ${Python_EXECUTABLE} test_keepalive_retry.py
        WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
    set_tests_properties(py_test_keepalive_retry PROPERTIES
        ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH})
    # What the tests' signer puts in a transaction's claim: the id of the
    # code that checks the key, read from the node's list of checkers. No
    # node is started.
    add_test(
        NAME py_test_signer_claims
        COMMAND ${Python_EXECUTABLE} test_signer_claims.py
        WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
    set_tests_properties(py_test_signer_claims PROPERTIES
        ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH})
    if(PSIBASE_BUILD_CPP_NODE)
        add_psinode_test(test_connect)
        add_psinode_test(test_routing)
        set_tests_properties(psinode_test_routing PROPERTIES PROCESSORS 7)
        add_psinode_test(test_crash ${LIBSOFTHSM2_ARG})
        set_tests_properties(psinode_test_crash PROPERTIES PROCESSORS 4)
        add_psinode_test(test_consensus_record)
        set_tests_properties(psinode_test_consensus_record PROPERTIES PROCESSORS 4)
        add_psinode_test(test_psibase ${LIBSOFTHSM2_ARG})
        add_psinode_test(test_subjective)
        set_tests_properties(psinode_test_subjective PROPERTIES PROCESSORS 4)
        add_psinode_test(test_txqueue)
        add_psinode_test(test_query)
        # THE ONE CASE OF THE FILE STORE (tests/test_file_store.py) cannot
        # pass on this node program until it sends a reply that is a list of
        # files (the row of doc/consensus/cpp-follows.md). The file has no
        # other case, so its entry is the case's and is expected to fail; a
        # case that is added there stops the configuration until the entry is
        # split as that of test_block_signing is.
        set(file_store_known_to_fail
            test_a_block_is_stored_and_sent_from_its_file)
        psinode_cases_but(file_store_cases test_file_store TestFileStore
            ${file_store_known_to_fail})
        if(file_store_cases)
            message(FATAL_ERROR
                "tests/test_file_store.py has a case beside the one that is known to fail "
                "(${file_store_cases}): give the file's entry those and the marked case its own")
        endif()
        add_psinode_test(test_file_store)
        # KNOWN TO FAIL, gofractally/psibase#2809: this node program refuses
        # the flag of a reply that is a list of files. Take this mark out in
        # the commit that lands it: the case then passes and the mark makes it
        # fail.
        set_tests_properties(psinode_test_file_store PROPERTIES WILL_FAIL TRUE)
        add_psinode_test(test_block_stamp)
        add_psinode_test(test_wait_ended)
        add_psinode_test(test_block_reply)
        add_psinode_test(test_sites)
        add_psinode_test(test_signup)
        add_psinode_test(test_proxy)
        add_psinode_test(test_shutdown)
        add_psinode_test(test_disconnect)
        add_psinode_test(test_at_least_block)
        add_psinode_test(test_snapshot)
        set_tests_properties(psinode_test_snapshot PROPERTIES PROCESSORS 4)
        # THE CASES OF BLOCK SIGNING (tests/test_block_signing.py). One of
        # them cannot pass on this node program: the chain its tool writes
        # has a proof whose code calls a service by its account as the verify
        # service, which code entered by its hash may not (the row of
        # doc/consensus/cpp-follows.md on a node's own pre-check). Where the
        # build's tester is the one written in C++ it is an entry of its own
        # that is expected to fail, and the entry of the file runs every
        # other case. A build with the Rust tester has no psitest beside the
        # node, and the file's two cases that run a test program look for it
        # there and on the path (tests/testutil.py, run_test_wasm): where
        # they do not find it neither can start, which is no failure a mark
        # is for, so the entry of the file is whole there.
        set(block_signing_known_to_fail
            test_verify_wasm_config_pass)
        if(PSIBASE_TESTER STREQUAL "cpp")
            psinode_cases_but(block_signing_cases test_block_signing TestBlockSigning
                ${block_signing_known_to_fail})
            add_psinode_test(test_block_signing ${block_signing_cases})
            foreach(case IN LISTS block_signing_known_to_fail)
                add_test(
                    NAME psinode_test_block_signing-${case}
                    COMMAND ${Python_EXECUTABLE} test_block_signing.py
                            --psinode=$<TARGET_FILE:psinode> TestBlockSigning.${case}
                    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
                # KNOWN TO FAIL, gofractally/psibase#2599: the proof of the chain
                # the case's tool writes makes a call that code entered by its
                # hash may not. Take this mark out in the commit that lands it:
                # the case then passes and the mark makes it fail.
                set_tests_properties(psinode_test_block_signing-${case} PROPERTIES
                    ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH}
                    PROCESSORS 4
                    FIXTURES_REQUIRED wasm-tests
                    WILL_FAIL TRUE)
            endforeach()
        else()
            add_psinode_test(test_block_signing)
        endif()
        set_tests_properties(psinode_test_block_signing PROPERTIES PROCESSORS 4)
        add_psinode_test(test_config)
        # THE CASES OF THE ADMIN'S SIGN-IN (tests/test_admin_login.py). Three
        # of them cannot pass on this node program until it has a vault that
        # is locked and unlocked while it runs: each asks for the answer of a
        # node whose vault is locked (the row of doc/consensus/cpp-follows.md
        # on an unlock of the node's vault). Each is an entry of its own that
        # is expected to fail, and the entry of the file runs every other
        # case.
        set(admin_login_known_to_fail
            test_passkey_and_reset
            test_vault
            test_vault_made_at_enrolment)
        psinode_cases_but(admin_login_cases test_admin_login TestAdminLogin
            ${admin_login_known_to_fail})
        add_psinode_test(test_admin_login ${admin_login_cases})
        foreach(case IN LISTS admin_login_known_to_fail)
            add_test(
                NAME psinode_test_admin_login-${case}
                COMMAND ${Python_EXECUTABLE} test_admin_login.py --psinode=$<TARGET_FILE:psinode>
                        TestAdminLogin.${case}
                WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
            # KNOWN TO FAIL, gofractally/psibase#3474, #3003 and #2809: this node
            # program has no vault that is locked while it runs. Take this mark
            # out in the commit that lands it: the case then passes and the mark
            # makes it fail.
            set_tests_properties(psinode_test_admin_login-${case} PROPERTIES
                ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH}
                WILL_FAIL TRUE)
        endforeach()
        add_psinode_test(test_fetch)
        add_psinode_test(test_websocket)
        # THE CASES OF UI EVENTS (tests/test_ui_events.py). Two of them cannot
        # pass on this node program until its event hub holds a socket to the
        # end of its sign-in (gofractally/psibase#3381; the row of
        # doc/consensus/cpp-follows.md): each is an entry of its own that is
        # expected to fail, and the entry of the file runs every other case.
        # The cases are read from the file, so one that is added there is run
        # without being named here.
        set(ui_events_known_to_fail
            test_replaced_key_closes_the_accounts_sockets_and_no_event_follows
            test_expired_token_ends_its_socket_at_the_next_delivery)
        set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
            ${CMAKE_CURRENT_SOURCE_DIR}/tests/test_ui_events.py)
        file(STRINGS ${CMAKE_CURRENT_SOURCE_DIR}/tests/test_ui_events.py ui_events_lines
            REGEX "async def test_[A-Za-z0-9_]+\\(")
        set(ui_events_cases)
        set(ui_events_marked)
        foreach(line IN LISTS ui_events_lines)
            string(REGEX REPLACE "^.*async def (test_[A-Za-z0-9_]+)\\(.*$" "\\1" case "${line}")
            if(case IN_LIST ui_events_known_to_fail)
                list(APPEND ui_events_marked ${case})
            else()
                list(APPEND ui_events_cases TestUiEvents.${case})
            endif()
        endforeach()
        list(LENGTH ui_events_cases ui_events_cases_n)
        list(LENGTH ui_events_marked ui_events_marked_n)
        if(NOT ui_events_marked_n EQUAL 2 OR ui_events_cases_n LESS 20)
            message(FATAL_ERROR
                "tests/test_ui_events.py: its cases were not read as expected: "
                "${ui_events_cases_n} to run, ${ui_events_marked_n} of the 2 that are known to fail")
        endif()
        add_psinode_test(test_ui_events ${ui_events_cases})
        foreach(case IN LISTS ui_events_known_to_fail)
            add_test(
                NAME psinode_test_ui_events-${case}
                COMMAND ${Python_EXECUTABLE} test_ui_events.py --psinode=$<TARGET_FILE:psinode>
                        TestUiEvents.${case}
                WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
            # KNOWN TO FAIL, gofractally/psibase#3381: the event hub of this node
            # program holds no socket to the end of its sign-in. Take this mark
            # out in the commit that lands it: the case then passes and the mark
            # makes it fail.
            set_tests_properties(psinode_test_ui_events-${case} PROPERTIES
                ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH}
                FIXTURES_REQUIRED wasm-tests
                WILL_FAIL TRUE)
        endforeach()
        add_psinode_test(test_call_limits)
        set_tests_properties(psinode_test_call_limits PROPERTIES PROCESSORS 2)
        add_psinode_test(test_tokens_live)
        add_psinode_test(test_timer)
        # The host function `vault` as a node-local service calls it
        add_psinode_test(test_vault_ask)
        add_psinode_test(test_usage)
        # Database health (gofractally/psibase#2396): the recorder, a range and
        # the stream of a running node. It waits for real seconds.
        add_psinode_test(test_health)
        set_tests_properties(psinode_test_health PROPERTIES TIMEOUT 300)
        set_tests_properties(psinode_test_usage PROPERTIES PROCESSORS 4)
        # The log at the default filter (gofractally/psibase#2401): blocks,
        # transactions and requests are counted, not told; one line an interval
        # says what the node did.
        add_psinode_test(test_quiet_log)
        # A producer that is told to stop finishes its open block and sends it
        # before it closes its connections.
        add_psinode_test(test_clean_stop)
        # One execution's share of sequence numbers (gofractally/psibase#2655),
        # with a real transaction on a running node.
        add_psinode_test(test_sequence_share)
        # The entries that install a test package or run a test program
        # (the known-to-fail entries of test_ui_events and test_block_signing
        # say it above). Those are built when a test is run and not by the
        # default build: the fixture wasm-tests of rust/CMakeLists.txt
        # (gofractally/psibase#3523).
        set_tests_properties(
            psinode_test_psibase psinode_test_subjective psinode_test_txqueue psinode_test_query
            psinode_test_block_stamp psinode_test_shutdown psinode_test_block_signing
            psinode_test_fetch psinode_test_websocket psinode_test_ui_events
            psinode_test_call_limits psinode_test_timer psinode_test_vault_ask psinode_test_usage
            PROPERTIES FIXTURES_REQUIRED wasm-tests)
    endif()
endif()

# The config template is copied and installed either way: it is data, and
# the Rust node program reads the same file (share/psibase/config.in under
# its installation, rust/node/psinode-options/src/options.rs) for a database
# that has no config file yet.
configure_file(config.in ${ROOT_BINARY_DIR}/share/psibase/config.in COPYONLY)

include(GNUInstallDirs)
install(FILES config.in DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase COMPONENT ServerData)
if(PSIBASE_BUILD_CPP_NODE)
    install(TARGETS psinode RUNTIME COMPONENT ServerBin)
    if(PSIBASE_DEFAULT_NODE STREQUAL "cpp")
        psibase_install_program_link(psinode psinodec ServerBin)
    endif()
endif()

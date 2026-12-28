if(ENABLE_SSL)
    if (BUILD_STATIC)
        set(OPENSSL_USE_STATIC_LIBS TRUE)
    endif()
    find_package(OpenSSL REQUIRED SSL)
endif()

add_executable(psinode main.cpp init.cpp)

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
    add_psinode_test(test_file_store)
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
    add_psinode_test(test_block_signing)
    set_tests_properties(psinode_test_block_signing PROPERTIES PROCESSORS 4)
    add_psinode_test(test_config)
    add_psinode_test(test_admin_login)
    add_psinode_test(test_fetch)
    add_psinode_test(test_websocket)
    # THE CASES OF UI EVENTS (tests/test_ui_events.py). Ten of them cannot
    # pass on this node program yet, for three causes with an issue each
    # (the rows of doc/consensus/cpp-follows.md):
    #  - gofractally/psibase#3381, two: its event hub holds no socket to the
    #    end of its sign-in. The first of the two signs in under a key, so
    #    today it stops at /login as the seven do;
    #  - gofractally/psibase#3275, seven: it does not take `call` in the run
    #    mode verify, so it answers a sign-in under a key, an account's
    #    (POST /login) or a guest's (POST /guest-login), with 500;
    #  - gofractally/psibase#3424, one: no node program answers a query for
    #    /common/whoami over the events socket. That case fails on the Rust
    #    node program too, where no entry runs it.
    # Each of the ten is an entry of its own that is expected to fail, and
    # the entry of the file runs every other case. The cases are read from
    # the file, so one that is added there is run without being named here.
    set(ui_events_wait_for_3381
        test_replaced_key_closes_the_accounts_sockets_and_no_event_follows
        test_expired_token_ends_its_socket_at_the_next_delivery)
    set(ui_events_wait_for_3275
        test_guests_cookie_or_header_at_the_handshake_is_nobody
        test_a_guest_made_nobody_keeps_no_filter_on_a_node_that_answers_the_identified
        test_query_on_a_socket_whose_token_has_ended_closes_it
        test_subscribe_on_a_socket_whose_token_has_ended_closes_it
        test_token_message_the_node_does_not_take_closes_with_invalid_token
        test_a_socket_made_nobody_keeps_no_filter_of_the_account_it_was
        test_a_socket_made_another_account_keeps_no_filter_of_the_account_it_was)
    set(ui_events_wait_for_3424
        test_query_with_a_token_the_node_does_not_take_is_answered_401)
    set(ui_events_known_to_fail
        ${ui_events_wait_for_3381}
        ${ui_events_wait_for_3275}
        ${ui_events_wait_for_3424})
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
    if(NOT ui_events_marked_n EQUAL 10 OR ui_events_cases_n LESS 20)
        message(FATAL_ERROR
            "tests/test_ui_events.py: its cases were not read as expected: "
            "${ui_events_cases_n} to run, ${ui_events_marked_n} of the 10 that are known to fail")
    endif()
    add_psinode_test(test_ui_events ${ui_events_cases})
    function(add_ui_events_case case)
        add_test(
            NAME psinode_test_ui_events-${case}
            COMMAND ${Python_EXECUTABLE} test_ui_events.py --psinode=$<TARGET_FILE:psinode>
                    TestUiEvents.${case}
            WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/tests)
        set_tests_properties(psinode_test_ui_events-${case} PROPERTIES
            ENVIRONMENT PYTHONPATH=${PSINODE_TEST_PYTHONPATH})
    endfunction()
    foreach(case IN LISTS ui_events_wait_for_3381)
        add_ui_events_case(${case})
        # KNOWN TO FAIL, gofractally/psibase#3381: the event hub of this node
        # program holds no socket to the end of its sign-in. Take this mark
        # out in the commit that lands it: the case then passes and the mark
        # makes it fail.
        set_tests_properties(psinode_test_ui_events-${case} PROPERTIES WILL_FAIL TRUE)
    endforeach()
    foreach(case IN LISTS ui_events_wait_for_3275)
        add_ui_events_case(${case})
        # KNOWN TO FAIL, gofractally/psibase#3275: this node program takes no
        # `call` in the run mode verify and answers a sign-in under a key 500.
        # Take this mark out in the commit that lands it: the case then
        # passes and the mark makes it fail.
        set_tests_properties(psinode_test_ui_events-${case} PROPERTIES WILL_FAIL TRUE)
    endforeach()
    foreach(case IN LISTS ui_events_wait_for_3424)
        add_ui_events_case(${case})
        # KNOWN TO FAIL, gofractally/psibase#3424: no node program answers a
        # query for /common/whoami over the events socket. Take this mark out
        # in the commit that lands it: the case then passes and the mark
        # makes it fail.
        set_tests_properties(psinode_test_ui_events-${case} PROPERTIES WILL_FAIL TRUE)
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
endif()

configure_file(config.in ${ROOT_BINARY_DIR}/share/psibase/config.in COPYONLY)

include(GNUInstallDirs)
install(FILES config.in DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase COMPONENT ServerData)
install(TARGETS psinode RUNTIME COMPONENT ServerBin)

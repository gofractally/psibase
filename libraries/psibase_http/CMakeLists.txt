if(ENABLE_SSL)
    if (BUILD_STATIC)
        set(OPENSSL_USE_STATIC_LIBS TRUE)
    endif()
    find_package(OpenSSL REQUIRED SSL)
endif()

add_library(psibase_http
    http.cpp
    close.cpp
    handle_request.cpp
    query_parking.cpp
    rows_reply.cpp
    http_session_base.cpp
    tcp_http_session.cpp
    tls_http_session.cpp
    unix_http_session.cpp
    websocket_log_session.cpp
    websocket_health_session.cpp
    websocket_delta_stream_session.cpp
    delta_join.cpp
    send_request.cpp
    websocket.cpp)
target_include_directories(psibase_http PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/include")
target_link_libraries(psibase_http PUBLIC psibase psibase_net)
# A false positive of GCC 15 in Boost.Asio (basic_resolver_results): it copies
# an address only after it has refused a length over 128.
set_source_files_properties(delta_join.cpp send_request.cpp PROPERTIES
    COMPILE_OPTIONS "$<$<CXX_COMPILER_ID:GNU>:-Wno-stringop-overflow>")

if(ENABLE_SSL)
    target_compile_definitions(psibase_http PUBLIC PSIBASE_ENABLE_SSL)
    target_link_libraries(psibase_http PUBLIC OpenSSL::SSL)
endif()

# The plan of a reply whose body is rows of the state (rows_reply.hpp): the
# cases of the Rust node's rust/node/psinode-http/src/rows.rs.
if(DEFINED IS_NATIVE)
    add_executable(test_rows_reply test/test_rows_reply.cpp rows_reply.cpp)
    target_link_libraries(test_rows_reply PUBLIC Catch2::Catch2WithMain psibase)
    target_link_directories(test_rows_reply PUBLIC ${ICU_LIBRARY_DIR})
    add_test(NAME test_rows_reply COMMAND test_rows_reply)
    # The page a reply is for (psibase/siblingPage.hpp): the cases of the Rust
    # node's sibling_page tests, rust/node/psinode-http/src/handle_request.rs.
    add_executable(test_sibling_page test/test_sibling_page.cpp)
    target_link_libraries(test_sibling_page PUBLIC Catch2::Catch2WithMain psibase)
    target_include_directories(test_sibling_page PRIVATE include)
    target_link_directories(test_sibling_page PUBLIC ${ICU_LIBRARY_DIR})
    add_test(NAME test_sibling_page COMMAND test_sibling_page)
endif()

# `--insecure-test-mode`: where the node refuses it (psibase/testMode.hpp),
# the Rust node's rule and sentences (rust/node/psinode/src/run.rs).
if(DEFINED IS_NATIVE)
    add_executable(test_test_mode test/test_test_mode.cpp)
    target_link_libraries(test_test_mode PUBLIC Catch2::Catch2WithMain psibase)
    target_include_directories(test_test_mode PRIVATE include)
    target_link_directories(test_test_mode PUBLIC ${ICU_LIBRARY_DIR})
    add_test(NAME test_test_mode COMMAND test_test_mode)
endif()

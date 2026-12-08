psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/PSubjective.psi
    NAME PSubjective
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test service for parallel access to the subjective database"
    SERVICE psubj
        WASM ${CMAKE_CURRENT_BINARY_DIR}/PSubjectiveService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/PSubjectiveService-schema.json
        FLAGS isPrivileged
        SERVER psubj
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/Counter.psi
    NAME Counter
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test service than increments a counter"
    SERVICE counter
        WASM ${CMAKE_CURRENT_BINARY_DIR}/CounterService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/CounterService-schema.json
        SERVER counter
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/AsyncQuery.psi
    NAME AsyncQuery
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test service for the various ways to respond to http requests"
    SERVICE as-query
        WASM ${CMAKE_CURRENT_BINARY_DIR}/AsyncQueryService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/AsyncQueryService-schema.json
        SERVER as-query
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/psibase_tests/src/AsyncQueryService.json
        FLAGS isPrivileged
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/SubjectiveCounter.psi
    NAME SubjectiveCounter
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test service that increments a counter in the subjective db"
    SERVICE s-counter
        WASM ${CMAKE_CURRENT_BINARY_DIR}/SubjectiveCounterService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/SubjectiveCounterService-schema.json
        SERVER s-counter
        FLAGS isPrivileged
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/KeepSocket.psi
    NAME KeepSocket
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Accepts HTTP requests, but never returns a response"
    SERVICE s-keepsock
        WASM ${CMAKE_CURRENT_BINARY_DIR}/KeepSocketService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/KeepSocketService-schema.json
        SERVER s-keepsock
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/Loop.psi
    NAME Loop
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "This is the song that never ends"
    SERVICE loop
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Loop.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Loop-schema.json
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/XSocketList.psi
    NAME XSocketList
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Lists active sockets"
    LOCAL
    SERVICE x-socklist
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XSocketListService.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XSocketListService-schema.json
        SERVER x-socklist
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/WSEcho.psi
    NAME WSEcho
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Accepts websocket connections and echos all messages"
    LOCAL
    SERVICE x-echo
        WASM ${CMAKE_CURRENT_BINARY_DIR}/WSEcho.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/WSEcho-schema.json
        SERVER x-echo
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/XDelay.psi
    NAME XDelay
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Test for XTimer"
    LOCAL
    SERVICE x-delay
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XDelay.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XDelay-schema.json
        SERVER x-delay
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${CMAKE_CURRENT_BINARY_DIR}/test-packages/XWithServer.psi
    NAME XWithServer
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Local package with a separate query service"
    LOCAL
    SERVICE x-server
        WASM ${CMAKE_CURRENT_BINARY_DIR}/ServerId.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/ServerId-schema.json
        SERVER x-r-server
    SERVICE x-r-server
        WASM ${CMAKE_CURRENT_BINARY_DIR}/ServerId.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/ServerId-schema.json
        DEPENDS wasm
    PACKAGE_DEPENDS "XHttp(^${PSIBASE_VERSION}.0)"
)

write_package_index(test-index ${CMAKE_CURRENT_BINARY_DIR}/test-packages 0 PSubjective Counter AsyncQuery SubjectiveCounter KeepSocket Loop XSocketList WSEcho XDelay XWithServer)

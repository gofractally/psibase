psibase_package(
    OUTPUT ${SERVICE_DIR}/XAdmin.psi
    NAME XAdmin
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Dashboard for node administrators"
    LOCAL
    SERVICE x-admin
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XAdmin.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XAdmin-schema.json
        FLAGS isPrivileged
        SERVER x-admin
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/local/XAdmin/ui/dist/* /
    DEPENDS wasm ${XAdmin_js_DEP}
    PACKAGE_DEPENDS XHttp XSites XBasic XCommonApi
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XBasic.psi
    NAME XBasic
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Supports HTTP Basic Authentication"
    LOCAL
    SERVICE x-basic
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XBasic.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XBasic-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XCommonApi.psi
    NAME XCommonApi
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Service that contains the common files and libraries used by apps on psibase"
    LOCAL
    SERVICE x-common
        WASM ${CMAKE_CURRENT_BINARY_DIR}/CommonApi.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/CommonApi-schema.json
        SERVER x-common
        DATA      ${COMMON_API}/common/packages/common-lib/dist/common-lib.js common/common-lib.js
        DATA GLOB ${COMMON_API}/common/resources/*.mjs                        common/
        DATA GLOB ${THIRD_FILES}                                              common
        DATA      ${COMPONENT_BIN_DIR}/${ComponentParser_OUTPUT_FILE}         /common/${ComponentParser_OUTPUT_FILE}
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi/common/packages/plugin-tester/ui/dist/* /common/plugin-tester/
    DEPENDS CommonApiCommonLib_js
    DEPENDS ${ComponentParser_DEP}
    DEPENDS ${PluginTester_js_DEP}
    DEPENDS wasm
    PACKAGE_DEPENDS "XHttp(^${PSIBASE_VERSION}.0)" "XSites(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XDb.psi
    NAME XDb
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages access to subjective databases"
    LOCAL
    SERVICE x-db
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XDb.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XDb-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XHttp.psi
    NAME XHttp
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Entry point for HTTP requests"
    LOCAL
    SERVICE x-http
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XHttp.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XHttp-schema.json
        SERVER x-http
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XKeys.psi
    NAME XKeys
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Allows services to manage keys and sign transactions"
    LOCAL
    SERVICE x-keys
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XKeys.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XKeys-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XPackages.psi
    NAME XPackages
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages local packages"
    LOCAL
    SERVICE x-packages
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XPackages.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XPackages-schema.json
        SERVER x-packages
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XPeers.psi
    NAME XPeers
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Mangages p2p connections"
    LOCAL
    SERVICE x-peers
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XPeers.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XPeers-schema.json
        SERVER x-peers
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XProxy.psi
    NAME XProxy
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Simple reverse proxy"
    LOCAL
    SERVICE x-proxy
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XProxy.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XProxy-schema.json
        SERVER x-proxy
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/local/XProxy/ui/dist/* /
    DEPENDS wasm ${XProxy_js_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XRun.psi
    NAME XRun
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Wrapper around the host API to dispatch asynchronous tasks"
    LOCAL
    SERVICE x-run
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XRun.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XRun-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XSites.psi
    NAME XSites
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages static content for local services"
    LOCAL
    SERVICE x-sites
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XSites.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XSites-schema.json
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XTimer.psi
    NAME XTimer
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Schedules asyncronous tasks"
    LOCAL
    SERVICE x-timer
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XTimer.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XTimer-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XTransact.psi
    NAME XTransact
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Wrapper around the host API to apply transactions"
    LOCAL
    SERVICE x-transact
        WASM ${CMAKE_CURRENT_BINARY_DIR}/XTransact.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/XTransact-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

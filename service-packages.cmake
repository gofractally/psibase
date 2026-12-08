psibase_package(
    OUTPUT ${SERVICE_DIR}/TransactService.psi
    NAME TransactService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "All transactions enter the chain through this service"
    SERVICE transact
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Transact.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Transact-schema.json
        FLAGS isPrivileged
        SERVER transact+1
    SERVICE transact+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RTransact.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RTransact-schema.json
        FLAGS isPrivileged
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Transact/src/postinstall.json
    DEPENDS wasm
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "CpuLimit(^${PSIBASE_VERSION}.0)" "Db(^${PSIBASE_VERSION}.0)" "EventsService(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Transact.psi
    NAME Transact
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "All transactions enter the chain through this service"
    SERVICE transact
        DATA ${Plugins_OUTPUT_FILE_transact} /plugin.wasm
        DATA ${Plugins_OUTPUT_FILE_transact_admin} /admin.wasm
        DATA ${Plugins_OUTPUT_FILE_transact_query_auth} /query-auth.wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "TransactService(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "ClientData(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "VirtualServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AccountsService.psi
    NAME AccountsService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "This service facilitates the creation of new accounts"
    SERVICE accounts
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Accounts.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Accounts-schema.json
        SERVER accounts+1
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Accounts/postinstall.json
    SERVICE accounts+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RAccounts.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RAccounts-schema.json
    DEPENDS wasm
    PACKAGE_DEPENDS "AuthDelegateService(^${PSIBASE_VERSION}.0)" "AuthNone(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Accounts.psi
    NAME Accounts
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "This service facilitates the creation of new accounts"
    SERVICE accounts
        DATA ${Plugins_OUTPUT_FILE_accounts} /plugin.wasm
        DATA ${Plugins_OUTPUT_FILE_accounts_query} /query.wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Base64.psi
    NAME Base64
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Base64 encoding and decoding"
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE base64
        DATA ${Plugins_OUTPUT_FILE_base64} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/BrotliCodec.psi
    NAME BrotliCodec
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Brotli compression/decompression plugin"
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE brotli
        DATA ${Plugins_OUTPUT_FILE_brotli_codec} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Kdf.psi
    NAME Kdf
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Key Derivation Function"
    PACKAGE_DEPENDS "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE kdf
        DATA ${Plugins_OUTPUT_FILE_kdf} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Kvtests.psi
    NAME Kvtests
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "KvStore tests"
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Chainmail(^${PSIBASE_VERSION}.0)" "SetCode(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE kvtests
        DATA ${Plugins_OUTPUT_FILE_kvtests} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Aes.psi
    NAME Aes
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "AES encryption"
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Kdf(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    SERVICE aes
        DATA ${Plugins_OUTPUT_FILE_aes} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/ClientData.psi
    NAME ClientData
    DESCRIPTION "Plugin for enabling simpler interactions with client-side data storage"
    VERSION ${PSIBASE_VERSION}.0
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Supervisor(^${PSIBASE_VERSION}.0)"
    SERVICE clientdata
        DATA ${Plugins_OUTPUT_FILE_clientdata} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/WebCrypto.psi
    NAME WebCrypto
    DESCRIPTION "Plugin that provides a shim for browser's SubtleCrypto api"
    VERSION ${PSIBASE_VERSION}.0
    SERVICE webcrypto
        DATA ${Plugins_OUTPUT_FILE_web_crypto} /plugin.wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "ClientData(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
)
psibase_package(
    OUTPUT ${SERVICE_DIR}/Host.psi
    NAME Host
    DESCRIPTION "Plugin that acts as the bridge to the host environment"
    VERSION ${PSIBASE_VERSION}.0
    ACCOUNTS wasi # This name would be overshadowed
    SERVICE host
        DATA ${Plugins_OUTPUT_FILE_host_accounts} /accounts.wasm
        DATA ${Plugins_OUTPUT_FILE_host_client} /client.wasm
        DATA ${Plugins_OUTPUT_FILE_host_http} /http.wasm
        DATA ${Plugins_OUTPUT_FILE_host_db} /db.wasm
        DATA ${Plugins_OUTPUT_FILE_host_prompt} /prompt.wasm
        DATA ${Plugins_OUTPUT_FILE_host_types} /types.wasm
        DATA ${Plugins_OUTPUT_FILE_host_auth} /auth.wasm
        DATA ${Plugins_OUTPUT_FILE_host_login} /login.wasm
        DATA ${Plugins_OUTPUT_FILE_host_crypto} /crypto.wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "Aes(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/HostLoginPrompt.psi
    NAME HostLoginPrompt
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Login prompt served on the host subdomain"
    SERVICE host
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Host/LoginPrompt/ui/dist/* /
        DATA ${Plugins_OUTPUT_FILE_login_prompt} /login-prompt.wasm
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Host/LoginPrompt/postinstall.json
    DEPENDS ${HostLoginPrompt_js_DEP}
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "AuthAny(^${PSIBASE_VERSION}.0)" "AuthNone(^${PSIBASE_VERSION}.0)" "AuthRecover(^${PSIBASE_VERSION}.0)" "AuthSig(^${PSIBASE_VERSION}.0)" "NameMarket(^${PSIBASE_VERSION}.0)" "Invite(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)"
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthDyn.psi
    PATH packages/system/AuthDyn
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthRecover.psi
    PATH packages/system/AuthRecover
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Chainmail.psi
    PATH packages/user/Chainmail
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Symbol.psi
    PATH packages/user/Symbol
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Credentials.psi
    PATH packages/system/Credentials
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/TokenStream.psi
    PATH packages/user/TokenStream
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${TokenStream_js_DEP}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/TokenSwap.psi
    PATH packages/user/TokenSwap
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/DiffAdjust.psi
    PATH packages/user/DiffAdjust
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Profiles.psi
    PATH packages/user/Profiles
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Evaluations.psi
    PATH packages/user/Evaluations
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Evaluations_js_DEP}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Nft.psi
    PATH packages/user/Nft
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Tokens.psi
    PATH packages/user/Tokens
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)


cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Fractals.psi
    PATH packages/user/Fractals
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Fractals_js_DEP}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/FractalGen.psi
    PATH packages/user/FractalGen
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/SingleProd.psi
    PATH packages/user/SingleProd
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Guilds.psi
    PATH packages/user/Guilds
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/FractalTester.psi
    PATH packages/user/FractalTester
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Branding.psi
    PATH packages/user/Branding
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/BrotliSvc.psi
    PATH packages/user/BrotliSvc
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/FaucetTok.psi
    PATH packages/user/FaucetTok
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/VirtualServer.psi
    PATH packages/system/VirtualServer
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Registry.psi
    PATH packages/user/Registry
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/StagedTx.psi
    PATH packages/system/StagedTx
    TARGET_DIR  ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/WsAuth.psi
    PATH packages/system/WsAuth
    TARGET_DIR ${SYSTEM_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Subgroups.psi
    PATH packages/user/Subgroups
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/HostDb.psi
    PATH packages/user/HostDb
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthSigService.psi
    NAME AuthSigService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service using Botan to verify signatures"
    SERVICE auth-sig
        WASM ${CMAKE_CURRENT_BINARY_DIR}/AuthSig.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/AuthSig-schema.json
        SERVER auth-sig+1
    SERVICE auth-sig+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RAuthSig.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RAuthSig-schema.json
    SERVICE verify-sig
        WASM ${CMAKE_CURRENT_BINARY_DIR}/VerifySig.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/VerifySig-schema.json
        FLAGS isVerify
    DEPENDS wasm
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthSig.psi
    NAME AuthSig
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service using Botan to verify signatures"
    SERVICE auth-sig
        DATA ${Plugins_OUTPUT_FILE_auth_sig} /plugin.wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "AuthSigService(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
)

set(COMMON_API ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi)
set(THIRD_SRC ${COMMON_API}/common/resources/thirdParty/src)
set(THIRD_FILES
    ${THIRD_SRC}/htm.module.js
    ${THIRD_SRC}/react-dom.production.min.js
    ${THIRD_SRC}/react.production.min.js)

psibase_package(
    OUTPUT ${SERVICE_DIR}/CommonApi.psi
    NAME CommonApi
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Service that contains the common files and libraries used by apps on psibase"
    SERVICE common-api
        WASM ${CMAKE_CURRENT_BINARY_DIR}/CommonApi.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/CommonApi-schema.json
        SERVER common-api
        DATA      ${COMMON_API}/common/packages/common-lib/dist/common-lib.js common/common-lib.js
        DATA GLOB ${COMMON_API}/common/resources/*.mjs                        common/
        DATA GLOB ${THIRD_FILES}                                              common
        DATA      ${COMPONENT_BIN_DIR}/${ComponentParser_OUTPUT_FILE}         /common/${ComponentParser_OUTPUT_FILE}
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi/common/packages/plugin-tester/ui/dist/* /common/plugin-tester/
        DATA      ${COMMON_API}/common/default-pages/index.html               /common/default-pages/index.html
        DATA      ${COMMON_API}/common/default-pages/style.css                /common/default-pages/style.css
        DATA      ${COMMON_API}/common/default-pages/page.js                  /common/default-pages/page.js
    POSTINSTALL ${COMMON_API}/postinstall.json
    DEPENDS CommonApiCommonLib_js
    DEPENDS ${ComponentParser_DEP}
    DEPENDS ${PluginTester_js_DEP}
    DEPENDS wasm
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthDelegateService.psi
    NAME AuthDelegateService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service that delegates authorization to another account"
    SERVICE auth-delg
        WASM ${CMAKE_CURRENT_BINARY_DIR}/AuthDelegate.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/AuthDelegate-schema.json
        SERVER auth-delg+1
    SERVICE auth-delg+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RAuthDelegate.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RAuthDelegate-schema.json
    DEPENDS wasm
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthDelegate.psi
    NAME AuthDelegate
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service that delegates authorization to another account"
    SERVICE auth-delg
        DATA ${Plugins_OUTPUT_FILE_auth_delegate} /plugin.wasm
        EXPORT auth-delegate
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "AuthDelegateService(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthAny.psi
    NAME AuthAny
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Insecure auth service that allows any access"
    SERVICE auth-any
        WASM ${CMAKE_CURRENT_BINARY_DIR}/AuthAny.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/AuthAny-schema.json
        DATA ${Plugins_OUTPUT_FILE_auth_any} /plugin.wasm
    DEPENDS wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/AuthNone.psi
    NAME AuthNone
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Auth service that rejects every authorization"
    SERVICE auth-none
        WASM ${CMAKE_CURRENT_BINARY_DIR}/AuthNone.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/AuthNone-schema.json
        DATA ${Plugins_OUTPUT_FILE_auth_none} /plugin.wasm
    DEPENDS wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "Host(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/CpuLimit.psi
    NAME CpuLimit
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Service that manages CPU billing"
    SERVICE cpu-limit
        WASM ${CMAKE_CURRENT_BINARY_DIR}/CpuLimit.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/CpuLimit-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Db.psi
    NAME Db
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages service access to the KV database"
    SERVICE db
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Db.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Db-schema.json
        FLAGS isPrivileged
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Docs.psi
    NAME Docs
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Psibase documentation"
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/doc/postinstall.json
    SERVICE docs
        DATA ${CMAKE_CURRENT_BINARY_DIR}/book/html /
    PACKAGE_DEPENDS "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    DEPENDS doc ${CMAKE_CURRENT_BINARY_DIR}/book/html/index.html
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/DynLd.psi
    NAME DynLd
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Allows services to be installed to different accounts without recompiling"
    SERVICE dyn-ld
        WASM ${CMAKE_CURRENT_BINARY_DIR}/DynLd.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/DynLd-schema.json
        SERVER dyn-ld+1
    SERVICE dyn-ld+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RDynLd.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RDynLd-schema.json
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Homepage.psi
    NAME Homepage
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Network homepage"
    SERVICE homepage
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Homepage/ui/dist/*  /
        DATA ${Plugins_OUTPUT_FILE_homepage} /plugin.wasm
        DATA ${Plugins_OUTPUT_FILE_homepage_explorer} /explorer.wasm
        POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Homepage/postinstall.json
    PACKAGE_DEPENDS "DynLd(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "AccountsService(^${PSIBASE_VERSION}.0)" "Profiles(^${PSIBASE_VERSION}.0)" "Branding(^${PSIBASE_VERSION}.0)" "NameMarket(^${PSIBASE_VERSION}.0)" "AuthSig(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "HostLoginPrompt(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)" "Chainmail(^${PSIBASE_VERSION}.0)" "Invite(^${PSIBASE_VERSION}.0)" "VirtualServer(^${PSIBASE_VERSION}.0)" "TokenSwap(^${PSIBASE_VERSION}.0)"
    DEPENDS ${Homepage_js_DEP}
    DEPENDS ${Plugins_DEP}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/Identity.psi
    PATH packages/user/Identity
    TARGET_DIR ${USER_WORKSPACE_TARGET}
    DEPENDS ${Identity_js_DEP}
)

cargo_psibase_package(
    OUTPUT ${SERVICE_DIR}/NameMarket.psi
    PATH packages/user/NameMarket
    TARGET_DIR ${USER_WORKSPACE_TARGET}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Nop.psi
    NAME Nop
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Service that does nothing"
    SERVICE nop
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Nop.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Nop-schema.json
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Sites.psi
    NAME Sites
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Provides web hosting to non-service accounts"
    SERVICE sites
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Sites.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Sites-schema.json
        SERVER sites
        DATA ${Plugins_OUTPUT_FILE_sites} /plugin.wasm
    DEPENDS wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "BrotliSvc(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Producers.psi
    NAME Producers
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Manages the active producers"
    SERVICE producers
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Producers.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Producers-schema.json
        DATA ${Plugins_OUTPUT_FILE_producers} /plugin.wasm
        FLAGS isPrivileged
        SERVER producers+1
    SERVICE producers+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RProducers.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RProducers-schema.json
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/Producers/src/postinstall.json
    DEPENDS wasm
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "AccountsService(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION})" "Sites(^${PSIBASE_VERSION}.0)" "StagedTx(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "AuthSig(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/HttpServer.psi
    NAME HttpServer
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "The `http` service routes HTTP requests to the appropriate service"
    SERVICE http
        WASM ${CMAKE_CURRENT_BINARY_DIR}/HttpServer.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/HttpServer-schema.json
        SERVER http+1
        FLAGS isPrivileged
    SERVICE http+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RHttpServer.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RHttpServer-schema.json
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/SetCode.psi
    NAME SetCode
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "All compiled code is uploaded to the chain through this service"
    SERVICE setcode
        WASM ${CMAKE_CURRENT_BINARY_DIR}/SetCode.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/SetCode-schema.json
        DATA ${Plugins_OUTPUT_FILE_setcode} /plugin.wasm
        FLAGS isPrivileged
        SERVER setcode+1
        INIT
    SERVICE setcode+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RSetCode.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RSetCode-schema.json
    DEPENDS wasm
    DEPENDS ${Plugins_DEP}
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/EventsService.psi
    NAME EventsService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Indexes events and provides querying"
    SERVICE events
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Events.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Events-schema.json
        SERVER events+1
    SERVICE events+2
        WASM ${CMAKE_CURRENT_BINARY_DIR}/EventIndex.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/EventIndex-schema.json
    SERVICE events+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/REvents.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/REvents-schema.json
    DEPENDS wasm
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Events.psi
    NAME Events
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Indexes events and provides querying"
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Events/src/postinstall.json
    DEPENDS wasm
    # FIXME: The existence of this service forces anything that depends
    # on Events to be installed after it. Figure out a way to represent
    # this constraint more directly.
    SERVICE events+3
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Nop.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Nop-schema.json
    PACKAGE_DEPENDS "EventsService(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "TransactService(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Explorer.psi
    NAME Explorer
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Block explorer"
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Explorer/postinstall.json
    SERVICE explorer
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Explorer.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Explorer-schema.json
        SERVER explorer
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Explorer/ui/dist/* /
        DATA ${Plugins_OUTPUT_FILE_explorer} /plugin.wasm
    DEPENDS ${Explorer_js_DEP}
    DEPENDS ${Plugins_DEP}
    DEPENDS wasm
    PACKAGE_DEPENDS "Accounts(^${PSIBASE_VERSION}.0)" "AuthDelegate(^${PSIBASE_VERSION}.0)" "AuthDyn(^${PSIBASE_VERSION}.0)" "AuthSig(^${PSIBASE_VERSION}.0)" "Branding(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Packages(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Producers(^${PSIBASE_VERSION}.0)" "Registry(^${PSIBASE_VERSION}.0)" "SetCode(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "VirtualServer(^${PSIBASE_VERSION}.0)"
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/InviteService.psi
    NAME InviteService
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Create invite links to apps. An invite can facilitate the creation of one or more new accounts."
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Nft(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)"
    SERVICE invite
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Invite.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Invite-schema.json
        SERVER invite+1
        INIT
    SERVICE invite+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RInvite.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RInvite-schema.json
    DEPENDS wasm
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Invite.psi
    NAME Invite
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Create invite links to apps. An invite can facilitate the creation of one or more new accounts."
    PACKAGE_DEPENDS "Accounts(^${PSIBASE_VERSION}.0)" "Aes(^${PSIBASE_VERSION}.0)" "Base64(^${PSIBASE_VERSION}.0)" "Credentials(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "InviteService(^${PSIBASE_VERSION}.0)" "Nft(^${PSIBASE_VERSION}.0)" "Permissions(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)"
    SERVICE invite
        DATA ${Plugins_OUTPUT_FILE_invite} /plugin.wasm
    DEPENDS ${Plugins_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Supervisor.psi
    NAME Supervisor
    VERSION ${PSIBASE_VERSION}.0
    PACKAGE_DEPENDS "Nft(^${PSIBASE_VERSION}.0)" "HttpServer(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)" "DynLd(^${PSIBASE_VERSION}.0)" "HostDb(^${PSIBASE_VERSION}.0)"
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Supervisor/postinstall.json
    SERVICE supervisor
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Supervisor/ui/dist/* /
    DEPENDS ${Supervisor_js_DEP}
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Permissions.psi
    NAME Permissions
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Handler for client-side permissions"
    PACKAGE_DEPENDS "Sites(^${PSIBASE_VERSION}.0)" "CommonApi(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)"
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Permissions/postinstall.json
    SERVICE perms
        DATA ${Plugins_OUTPUT_FILE_permissions} /plugin.wasm
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Permissions/ui/dist/* /
        EXPORT permissions
    DEPENDS ${Permissions_js_DEP}
    DEPENDS ${Plugins_DEP}
)



psibase_package(
    OUTPUT ${SERVICE_DIR}/Workshop.psi
    NAME Workshop
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "A dashboard for developers to create and manage apps"
    PACKAGE_DEPENDS 
        "AuthDelegate(^${PSIBASE_VERSION}.0)"
        "Host(^${PSIBASE_VERSION}.0)"
        "HttpServer(^${PSIBASE_VERSION}.0)" 
        "Sites(^${PSIBASE_VERSION}.0)" 
        "Accounts(^${PSIBASE_VERSION}.0)" 
        "CommonApi(^${PSIBASE_VERSION}.0)" 
        "Registry(^${PSIBASE_VERSION}.0)" 
        "StagedTx(^${PSIBASE_VERSION}.0)" 
        "Transact(^${PSIBASE_VERSION}.0)"
        "SetCode(^${PSIBASE_VERSION}.0)"
        "Chainmail(^${PSIBASE_VERSION}.0)"
        "ClientData(^${PSIBASE_VERSION}.0)"
        "Permissions(^${PSIBASE_VERSION}.0)"
    SERVICE workshop
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Workshop/ui/dist/* /
        DATA ${Plugins_OUTPUT_FILE_workshop} /plugin.wasm
    DEPENDS ${Workshop_js_DEP}
    DEPENDS ${Plugins_DEP}
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Workshop/postinstall.json
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Config.psi
    NAME Config
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "A dashboard for developers to create and manage apps"
    PACKAGE_DEPENDS
        "Branding(^${PSIBASE_VERSION})"
        "Host(^${PSIBASE_VERSION})"
        "HttpServer(^${PSIBASE_VERSION})"
        "Sites(^${PSIBASE_VERSION})" 
        "Accounts(^${PSIBASE_VERSION})" 
        "CommonApi(^${PSIBASE_VERSION})" 
        "Registry(^${PSIBASE_VERSION})" 
        "StagedTx(^${PSIBASE_VERSION})" 
        "Packages(^${PSIBASE_VERSION})"
        "NameMarket(^${PSIBASE_VERSION})"
        "Producers(^${PSIBASE_VERSION})"
        "StagedTx(^${PSIBASE_VERSION})"
        "Transact(^${PSIBASE_VERSION})"
        "SetCode(^${PSIBASE_VERSION})"
        "Symbol(^${PSIBASE_VERSION})"
        "Tokens(^${PSIBASE_VERSION})"
        "VirtualServer(^${PSIBASE_VERSION})"
        "Chainmail(^${PSIBASE_VERSION})"
        "ClientData(^${PSIBASE_VERSION})"
    SERVICE config
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/ui/dist/* /
        DATA ${Plugins_OUTPUT_FILE_config} /plugin.wasm
    DEPENDS ${Config_js_DEP}
    DEPENDS ${Plugins_DEP}
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Config/postinstall.json
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/FractalCore.psi
    NAME FractalCore
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Vanilla fractal instance deployment"
    PACKAGE_DEPENDS 
        "Guilds(^${PSIBASE_VERSION})"
        "Host(^${PSIBASE_VERSION})"
        "HttpServer(^${PSIBASE_VERSION})" 
        "Sites(^${PSIBASE_VERSION})" 
        "Accounts(^${PSIBASE_VERSION})" 
        "CommonApi(^${PSIBASE_VERSION})" 
        "Permissions(^${PSIBASE_VERSION})"
        "StagedTx(^${PSIBASE_VERSION})" 
        "Transact(^${PSIBASE_VERSION})"
        "Fractals(^${PSIBASE_VERSION})"
    SERVICE fractal-cr
        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/FractalCore/ui/dist/* /
        DATA ${Plugins_OUTPUT_FILE_fractal_core} /plugin.wasm
    DEPENDS ${FractalCore_js_DEP}
    DEPENDS ${Plugins_DEP}
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/FractalCore/postinstall.json
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/TokenUsers.psi
    NAME TokenUsers
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Creates accounts alice & bob, and gives each some system tokens. Not for production use."
    PACKAGE_DEPENDS "AccountsService(^${PSIBASE_VERSION}.0)" "FaucetTok(^${PSIBASE_VERSION}.0)" "Tokens(^${PSIBASE_VERSION}.0)" 
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Tokens/src/TokenUsers.json
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/DevNameMarkets.psi
    NAME DevNameMarkets
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Creates the default name markets. Not for production use."
    PACKAGE_DEPENDS "NameMarket(^${PSIBASE_VERSION}.0)" "FaucetTok(^${PSIBASE_VERSION}.0)"
    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/NameMarket/src/DevNameMarkets.json
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Packages.psi
    NAME Packages
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Package manager for psibase apps"
    SERVICE packages
        WASM ${CMAKE_CURRENT_BINARY_DIR}/Packages.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/Packages-schema.json
        SERVER packages+1
        DATA ${Plugins_OUTPUT_FILE_packages} /plugin.wasm
    SERVICE packages+1
        WASM ${CMAKE_CURRENT_BINARY_DIR}/RPackages.wasm
        SCHEMA ${CMAKE_CURRENT_BINARY_DIR}/RPackages-schema.json
    DEPENDS wasm ${Plugins_DEP}
    PACKAGE_DEPENDS "HttpServer(^${PSIBASE_VERSION}.0)" "Accounts(^${PSIBASE_VERSION}.0)" "Host(^${PSIBASE_VERSION}.0)" "SetCode(^${PSIBASE_VERSION}.0)" "Sites(^${PSIBASE_VERSION}.0)" "StagedTx(^${PSIBASE_VERSION}.0)" "Transact(^${PSIBASE_VERSION}.0)" "Nop(^${PSIBASE_VERSION}.0)"
)

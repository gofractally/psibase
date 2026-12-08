psibase_package(
    OUTPUT ${SERVICE_DIR}/DevDefault.psi
    NAME DevDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Network initializes with development-only apps, insecure authentication, and no governance."
    PACKAGE_DEPENDS Accounts Aes AuthAny AuthNone AuthDyn AuthSig AuthDelegate Base64 Branding BrotliCodec BrotliSvc Chainmail ClientData CommonApi Config CpuLimit Credentials Db
                    Docs DiffAdjust Evaluations Events Fractals FractalCore Guilds Explorer Homepage Host HostDb HostLoginPrompt HttpServer Identity Invite Kdf Nft Packages Permissions Producers Profiles Registry ReservedNames
                    Sites SetCode StagedTx Subgroups Supervisor Symbol Tokens NameMarket TokenStream TokenSwap Transact VirtualServer WebCrypto Workshop WsAuth
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/ProdDefault.psi
    NAME ProdDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Network initializes with production-ready apps, secure authentication, and no governance."
    PACKAGE_DEPENDS Accounts Aes AuthNone AuthDyn AuthSig AuthDelegate Base64 Branding BrotliCodec BrotliSvc Chainmail ClientData CommonApi Config CpuLimit Credentials Db
                    Docs DiffAdjust Evaluations Events Explorer Fractals FractalCore Guilds Homepage Host HostDb HostLoginPrompt HttpServer Invite Kdf Nft Packages Permissions Producers Profiles Registry ReservedNames
                    Sites SetCode StagedTx Subgroups Supervisor Symbol Tokens NameMarket TokenStream TokenSwap Transact VirtualServer WebCrypto Workshop WsAuth
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/ProdWithFG.psi
    NAME ProdWithFG
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Network initializes with production-ready apps, secure authentication, and \"fractal\" network governance."
    PACKAGE_DEPENDS ProdDefault FractalGen
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/PrivDefault.psi
    NAME PrivDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Network initializes with production-ready apps and a single-provider private system token."
    PACKAGE_DEPENDS Accounts Aes AuthNone AuthDyn AuthSig AuthDelegate Base64 Branding BrotliCodec BrotliSvc Chainmail ClientData CommonApi Config CpuLimit Credentials Db
                    Docs DiffAdjust Events Explorer Homepage Host HostDb HostLoginPrompt HttpServer Invite Kdf Nft Packages Permissions Producers Profiles Registry ReservedNames
                    Sites SetCode StagedTx Supervisor Symbol Tokens NameMarket TokenSwap Transact VirtualServer WebCrypto Workshop WsAuth SingleProd
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/Minimal.psi
    NAME Minimal
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Minimum packages for a functional chain"
    PACKAGE_DEPENDS Accounts AuthDelegate AuthAny AuthNone CpuLimit CommonApi Db Packages Producers HttpServer
                    SetCode Transact VirtualServer
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/TestDefault.psi
    NAME TestDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Packages used in the tester"
    PACKAGE_DEPENDS AuthSig BrotliCodec BrotliSvc Db Events Minimal Nft Sites StagedTx Supervisor Symbol Tokens
)

psibase_package(
    OUTPUT ${SERVICE_DIR}/XDefault.psi
    NAME XDefault
    VERSION ${PSIBASE_VERSION}.0
    DESCRIPTION "Default set of local packages to install on a new server"
    LOCAL
    PACKAGE_DEPENDS XHttp XAdmin XDb XKeys XPackages XPeers XRun XSites XTimer XTransact
)

function(write_package_index target dir reserve)
    set(deps ${CMAKE_CURRENT_SOURCE_DIR}/make_package_index.sh)
    set(package-files)
    foreach(service IN LISTS ARGN)
        list(APPEND deps ${service} ${dir}/${service}.psi)
        list(APPEND package-files ${dir}/${service}.psi)
    endforeach()
    set(extra-commands)
    set(extra-packages)
    if (reserve)
        set(extra-commands COMMAND ${CMAKE_CURRENT_BINARY_DIR}/rust/release/reserved-names -o ${dir}/ReservedNames.psi --name ReservedNames --version ${PSIBASE_VERSION}.0 --names ${CMAKE_CURRENT_SOURCE_DIR}/rust/reserved-names/generic-names.txt ${package-files})
        set(extra-packages ReservedNames)
        list(APPEND deps reserved-names ${CMAKE_CURRENT_BINARY_DIR}/rust/release/reserved-names ${CMAKE_CURRENT_SOURCE_DIR}/rust/reserved-names/generic-names.txt)
    endif()
    add_custom_command(
        OUTPUT ${dir}/index.json
        DEPENDS ${deps}
        ${extra-commands}
        COMMAND bash ${CMAKE_CURRENT_SOURCE_DIR}/make_package_index.sh ${CMAKE_COMMAND} ${dir} ${ARGN} ${extra-packages} >${dir}/index.json
    )
    add_custom_target(${target} ALL DEPENDS ${dir}/index.json)
endfunction()

write_package_index(package-index ${SERVICE_DIR} 1
    Accounts AccountsService Aes AuthAny AuthNone AuthDyn AuthDelegate AuthDelegateService AuthRecover AuthSig AuthSigService Base64 Branding BrotliCodec BrotliSvc Chainmail ClientData CommonApi CpuLimit Credentials Db DevDefault ProdDefault ProdWithFG PrivDefault
    Docs DiffAdjust DynLd Events EventsService Evaluations FaucetTok Fractals FractalCore FractalGen FractalTester Guilds Explorer Host HostDb HostLoginPrompt Identity Invite InviteService Kdf Kvtests Nft Nop Minimal Packages Permissions Producers Profiles SingleProd TestDefault HttpServer Registry
    Sites SetCode StagedTx Subgroups Supervisor Symbol TokenUsers Tokens TokenStream TokenSwap NameMarket Transact TransactService Homepage VirtualServer WebCrypto Workshop WsAuth Config
    XAdmin XBasic XCommonApi XDb XDefault XHttp XKeys XPackages XPeers XProxy XRun XSites XTimer XTransact)

install(
    FILES ${SERVICE_DIR}/index.json
          ${SERVICE_DIR}/Accounts.psi
          ${SERVICE_DIR}/AccountsService.psi
          ${SERVICE_DIR}/Aes.psi
          ${SERVICE_DIR}/AuthAny.psi
          ${SERVICE_DIR}/AuthNone.psi
          ${SERVICE_DIR}/AuthDyn.psi
          ${SERVICE_DIR}/AuthDelegate.psi
          ${SERVICE_DIR}/AuthDelegateService.psi
          ${SERVICE_DIR}/AuthRecover.psi
          ${SERVICE_DIR}/AuthSig.psi
          ${SERVICE_DIR}/AuthSigService.psi
          ${SERVICE_DIR}/Base64.psi
          ${SERVICE_DIR}/Branding.psi
          ${SERVICE_DIR}/BrotliCodec.psi
          ${SERVICE_DIR}/BrotliSvc.psi
          ${SERVICE_DIR}/Chainmail.psi
          ${SERVICE_DIR}/ClientData.psi
          ${SERVICE_DIR}/CommonApi.psi
          ${SERVICE_DIR}/Credentials.psi
          ${SERVICE_DIR}/DevDefault.psi
          ${SERVICE_DIR}/DiffAdjust.psi
          ${SERVICE_DIR}/ProdDefault.psi
          ${SERVICE_DIR}/ProdWithFG.psi
          ${SERVICE_DIR}/PrivDefault.psi
          ${SERVICE_DIR}/CpuLimit.psi
          ${SERVICE_DIR}/Db.psi
          ${SERVICE_DIR}/Docs.psi
          ${SERVICE_DIR}/DynLd.psi
          ${SERVICE_DIR}/Events.psi
          ${SERVICE_DIR}/EventsService.psi
          ${SERVICE_DIR}/Evaluations.psi
          ${SERVICE_DIR}/Explorer.psi
          ${SERVICE_DIR}/FaucetTok.psi
          ${SERVICE_DIR}/Fractals.psi
          ${SERVICE_DIR}/Guilds.psi
          ${SERVICE_DIR}/FractalCore.psi
          ${SERVICE_DIR}/FractalGen.psi
          ${SERVICE_DIR}/FractalTester.psi
          ${SERVICE_DIR}/Host.psi
          ${SERVICE_DIR}/HostDb.psi
          ${SERVICE_DIR}/HostLoginPrompt.psi
          ${SERVICE_DIR}/HttpServer.psi
          ${SERVICE_DIR}/Homepage.psi
          ${SERVICE_DIR}/Identity.psi
          ${SERVICE_DIR}/Invite.psi
          ${SERVICE_DIR}/InviteService.psi
          ${SERVICE_DIR}/Kdf.psi
          ${SERVICE_DIR}/Kvtests.psi
          ${SERVICE_DIR}/Minimal.psi
          ${SERVICE_DIR}/Nft.psi
          ${SERVICE_DIR}/Nop.psi
          ${SERVICE_DIR}/Packages.psi
          ${SERVICE_DIR}/Permissions.psi
          ${SERVICE_DIR}/NameMarket.psi
          ${SERVICE_DIR}/DevNameMarkets.psi
          ${SERVICE_DIR}/Producers.psi
          ${SERVICE_DIR}/Profiles.psi
          ${SERVICE_DIR}/Registry.psi
          ${SERVICE_DIR}/ReservedNames.psi
          ${SERVICE_DIR}/SetCode.psi
          ${SERVICE_DIR}/SingleProd.psi
          ${SERVICE_DIR}/Sites.psi
          ${SERVICE_DIR}/StagedTx.psi
          ${SERVICE_DIR}/Subgroups.psi
          ${SERVICE_DIR}/Supervisor.psi
          ${SERVICE_DIR}/Symbol.psi
          ${SERVICE_DIR}/TestDefault.psi
          ${SERVICE_DIR}/Tokens.psi
          ${SERVICE_DIR}/TokenStream.psi
          ${SERVICE_DIR}/TokenSwap.psi
          ${SERVICE_DIR}/TokenUsers.psi
          ${SERVICE_DIR}/Transact.psi
          ${SERVICE_DIR}/TransactService.psi
          ${SERVICE_DIR}/VirtualServer.psi
          ${SERVICE_DIR}/WebCrypto.psi
          ${SERVICE_DIR}/Workshop.psi
          ${SERVICE_DIR}/WsAuth.psi
          ${SERVICE_DIR}/Config.psi
          ${SERVICE_DIR}/XAdmin.psi
          ${SERVICE_DIR}/XBasic.psi
          ${SERVICE_DIR}/XCommonApi.psi
          ${SERVICE_DIR}/XDb.psi
          ${SERVICE_DIR}/XDefault.psi
          ${SERVICE_DIR}/XHttp.psi
          ${SERVICE_DIR}/XKeys.psi
          ${SERVICE_DIR}/XPackages.psi
          ${SERVICE_DIR}/XPeers.psi
          ${SERVICE_DIR}/XProxy.psi
          ${SERVICE_DIR}/XRun.psi
          ${SERVICE_DIR}/XSites.psi
          ${SERVICE_DIR}/XTimer.psi
          ${SERVICE_DIR}/XTransact.psi
    DESTINATION ${CMAKE_INSTALL_DATADIR}/psibase/packages/
    COMPONENT ServerData)

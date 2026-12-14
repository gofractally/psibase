# The pages and plugins of roles (gofractally/psibase#2536) that are not chain code, put where their packages
# take their site's files from. Included by the top CMakeLists.txt after `Plugins` and `ClientPlugins`.
#
#   auth-multi   /plugin.wasm                  packages/system/MultiAuth/plugin (a component, built with `Plugins`)
#                /client/client-plugin.wasm    packages/system/MultiAuth/client-plugin (wasm32-wasip1: it packs
#                                              the service's actions, so it has the `psibase` crate in it)
#                /cli/cli.wasm                 packages/system/MultiAuth/cli-view
#   roles        /client/client-plugin.wasm    packages/system/Roles/client-plugin (no chain crate in it)
#   auth-sig     /client/client-plugin.wasm    packages/system/AuthSig/client-plugin (no chain crate in it)
#                /cli/cli.wasm                 packages/system/AuthSig/cli-view
#
# MultiAuth.psi and Roles.psi are packed by cargo-psibase, which takes a site's files from directories named
# in the service crate's manifest (`data`): the modules are copied to <package>/{plugin,client-plugin}/dist.
# AuthSig.psi is packed by psibase_package, which is given the files themselves (ROLES_UI_AUTH_SIG_*).
#
# THE LISTING. "Shared accounts" is listed in the store by MultiAuth's postboot (`appstore::list`, the words of
# packages/system/MultiAuth/ui/site/profile.json). The store lists only an app whose site is stored, and an
# install by the tester stores sites after the postinstall actions, so the package cannot list itself in its
# postinstall; after `psibase install MultiAuth` on a running chain the listing is sent by hand
# (`psibase files list packages/system/MultiAuth/ui/site -S auth-multi --to /site`) until auth-multi has an
# action of its own that lists when its site is there (as union-vote's `listInStore`).
#
# Sets ROLES_UI_FILES (every file made here) for the packages to depend on.

set(ROLES_UI_SYSTEM ${CMAKE_CURRENT_SOURCE_DIR}/packages/system)
set(ROLES_UI_AUTH_MULTI_PLUGIN ${ROLES_UI_SYSTEM}/MultiAuth/plugin/dist/plugin.wasm)
set(ROLES_UI_AUTH_MULTI_CLIENT ${ROLES_UI_SYSTEM}/MultiAuth/client-plugin/dist/client/client-plugin.wasm)
set(ROLES_UI_AUTH_MULTI_CLI ${ROLES_UI_SYSTEM}/MultiAuth/client-plugin/dist/cli/cli.wasm)
set(ROLES_UI_ROLES_CLIENT ${ROLES_UI_SYSTEM}/Roles/client-plugin/dist/client/client-plugin.wasm)
set(ROLES_UI_AUTH_SIG_CLIENT ${ROLES_UI_SYSTEM}/AuthSig/client-plugin/dist/client/client-plugin.wasm)
set(ROLES_UI_AUTH_SIG_CLI ${ROLES_UI_SYSTEM}/AuthSig/client-plugin/dist/cli/cli.wasm)

set(ROLES_UI_CARGO cargo build -r --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET})
ExternalProject_Add(RolesUiClientPlugins
    SOURCE_DIR          ${CMAKE_CURRENT_SOURCE_DIR}/packages/user
    CONFIGURE_COMMAND   ""
    BUILD_COMMAND       ${ROLES_UI_CARGO} --target wasm32-wasip1 -p auth-multi-client-plugin
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${ROLES_UI_SYSTEM}/MultiAuth/client-plugin/dist/client
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-wasip1/release/auth_multi_client_plugin.wasm ${ROLES_UI_AUTH_MULTI_CLIENT}
    COMMAND             ${ROLES_UI_CARGO} --target wasm32-unknown-unknown -p roles-client-plugin -p auth-sig-client-plugin -p auth-sig-cli-view -p auth-multi-cli-view
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${ROLES_UI_SYSTEM}/MultiAuth/client-plugin/dist/cli
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/auth_multi_cli_view.wasm ${ROLES_UI_AUTH_MULTI_CLI}
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${ROLES_UI_SYSTEM}/Roles/client-plugin/dist/client
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/roles_client_plugin.wasm ${ROLES_UI_ROLES_CLIENT}
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${ROLES_UI_SYSTEM}/AuthSig/client-plugin/dist/client ${ROLES_UI_SYSTEM}/AuthSig/client-plugin/dist/cli
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/auth_sig_client_plugin.wasm ${ROLES_UI_AUTH_SIG_CLIENT}
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/auth_sig_cli_view.wasm ${ROLES_UI_AUTH_SIG_CLI}
    BUILD_BYPRODUCTS    ${ROLES_UI_AUTH_MULTI_CLIENT} ${ROLES_UI_AUTH_MULTI_CLI} ${ROLES_UI_ROLES_CLIENT} ${ROLES_UI_AUTH_SIG_CLIENT} ${ROLES_UI_AUTH_SIG_CLI}
    BUILD_ALWAYS        1
    INSTALL_COMMAND     ""
)
# (One cargo at a time in packages/user's target directory.)
add_dependencies(RolesUiClientPlugins ClientPlugins)

# auth-multi's plugin is one of `Plugins` (the list in the top CMakeLists.txt); cargo-psibase wants it in a
# directory of the package.
add_custom_command(
    OUTPUT ${ROLES_UI_AUTH_MULTI_PLUGIN}
    COMMAND ${CMAKE_COMMAND} -E make_directory ${ROLES_UI_SYSTEM}/MultiAuth/plugin/dist
    COMMAND ${CMAKE_COMMAND} -E copy_if_different ${Plugins_OUTPUT_FILE_auth_multi} ${ROLES_UI_AUTH_MULTI_PLUGIN}
    DEPENDS ${Plugins_OUTPUT_FILE_auth_multi} ${Plugins_DEP}
    VERBATIM
)
add_custom_target(RolesUiAuthMultiPlugin DEPENDS ${ROLES_UI_AUTH_MULTI_PLUGIN})

set(ROLES_UI_FILES ${ROLES_UI_AUTH_MULTI_PLUGIN} ${ROLES_UI_AUTH_MULTI_CLI} ${ROLES_UI_AUTH_MULTI_CLIENT} ${ROLES_UI_ROLES_CLIENT} ${ROLES_UI_AUTH_SIG_CLIENT} ${ROLES_UI_AUTH_SIG_CLI})
set(ROLES_UI_DEP RolesUiClientPlugins RolesUiAuthMultiPlugin)

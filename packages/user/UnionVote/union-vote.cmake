# Union Vote (gofractally/psibase#2536): the three modules of its site that are not chain code, put where its
# package takes its site's files from (packages/user/UnionVote/service/Cargo.toml `data`). Included by the top
# CMakeLists.txt after `ClientPlugins` and roles-ui.cmake.
#
#   union-vote   /plugin.wasm                  packages/user/UnionVote/plugin (a component: cargo component,
#                                              wasm32-wasip1; it is in packages/user's workspace, not in `Plugins`)
#                /client/client-plugin.wasm    packages/user/UnionVote/client-plugin (no chain crate in it)
#                /cli/cli.wasm                 packages/user/UnionVote/cli-view
#
# UnionVote.psi is packed by cargo-psibase. "Union Vote" is listed in the store by the package's own scripts
# (`appstore::listIfReady`), as MultiAuth is.
#
# UNBUILT: written beside the demo's packing script (which runs these same commands by hand) and not yet run
# by a CMake build.

set(UNION_VOTE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/UnionVote)
set(UNION_VOTE_PLUGIN ${UNION_VOTE_DIR}/plugin/dist/plugin.wasm)
set(UNION_VOTE_CLIENT ${UNION_VOTE_DIR}/client-plugin/dist/client/client-plugin.wasm)
set(UNION_VOTE_CLI ${UNION_VOTE_DIR}/client-plugin/dist/cli/cli.wasm)

ExternalProject_Add(UnionVoteUi
    SOURCE_DIR          ${CMAKE_CURRENT_SOURCE_DIR}/packages/user
    CONFIGURE_COMMAND   ""
    BUILD_COMMAND       cargo component build -r --target wasm32-wasip1 --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET} -p union-vote-plugin
    COMMAND             ${CMAKE_COMMAND} -E make_directory ${UNION_VOTE_DIR}/plugin/dist ${UNION_VOTE_DIR}/client-plugin/dist/client ${UNION_VOTE_DIR}/client-plugin/dist/cli
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-wasip1/release/union_vote_plugin.wasm ${UNION_VOTE_PLUGIN}
    COMMAND             cargo build -r --target wasm32-unknown-unknown --manifest-path ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Cargo.toml --target-dir ${USER_WORKSPACE_TARGET} -p union-vote-client-plugin -p union-vote-cli-view
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/union_vote_client_plugin.wasm ${UNION_VOTE_CLIENT}
    COMMAND             ${CMAKE_COMMAND} -E copy_if_different ${USER_WORKSPACE_TARGET}/wasm32-unknown-unknown/release/union_vote_cli_view.wasm ${UNION_VOTE_CLI}
    BUILD_BYPRODUCTS    ${UNION_VOTE_PLUGIN} ${UNION_VOTE_CLIENT} ${UNION_VOTE_CLI}
    BUILD_ALWAYS        1
    INSTALL_COMMAND     ""
)
# (One cargo at a time in packages/user's target directory.)
add_dependencies(UnionVoteUi RolesUiClientPlugins)

# The web UIs are built with Yarn's Plug'n'Play loader, which is tied to the Node
# release it runs under. Under Node 25 the pinned Yarn (4.18) gives ESLint a
# `require` without a cache and every UI build fails deep inside lint with
# "Cannot convert undefined or null to object". Say so here instead.
# .nvmrc names the supported release.
find_program(PSIBASE_NODE node)
if(PSIBASE_NODE)
    execute_process(COMMAND "${PSIBASE_NODE}" --version
        OUTPUT_VARIABLE psibase_node_version OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
    string(REGEX MATCH "^v([0-9]+)" psibase_node_match "${psibase_node_version}")
    option(PSIBASE_ALLOW_UNTESTED_NODE "Build the web UIs with a Node release newer than the supported one" OFF)
    if(CMAKE_MATCH_1 AND CMAKE_MATCH_1 GREATER 24 AND NOT PSIBASE_ALLOW_UNTESTED_NODE)
        message(FATAL_ERROR
            "Node ${psibase_node_version} (${PSIBASE_NODE}) cannot build the web UIs: the pinned Yarn "
            "Plug'n'Play loader does not support it. Put Node 22 first on PATH (see .nvmrc; "
            "with Homebrew: PATH=\"$(brew --prefix node@22)/bin:$PATH\") and configure again, "
            "or pass -DPSIBASE_ALLOW_UNTESTED_NODE=ON to try anyway.")
    endif()
endif()

# Static (not built) resource dependencies
file(GLOB common-misc-resources LIST_DIRECTORIES false ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi/common/resources/*)

# What a build step of a page leaves in the build directory: a stamp and the
# list of the step's inputs. The pages themselves (dist/) stay beside their
# sources, where the packages take them from.
set(WEB_APPS_DIR ${CMAKE_CURRENT_BINARY_DIR}/web-apps)
file(MAKE_DIRECTORY ${WEB_APPS_DIR})

# `yarn` (install) for the one yarn project, whose root is the repository's.
# What is installed is decided by the project's package.json, its lockfile
# and settings, and by the package.json of every workspace: the step runs
# again when one of them changes and at no other time.
set(YARN_INSTALL_STAMP ${WEB_APPS_DIR}/yarn-install.stamp)
set(yarn-install-inputs
    ${CMAKE_CURRENT_SOURCE_DIR}/package.json
    ${CMAKE_CURRENT_SOURCE_DIR}/yarn.lock
    ${CMAKE_CURRENT_SOURCE_DIR}/.yarnrc.yml
)
# The list of workspaces is read here, so a change to it must configure again.
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${CMAKE_CURRENT_SOURCE_DIR}/package.json)
file(READ ${CMAKE_CURRENT_SOURCE_DIR}/package.json yarn-project)
string(JSON yarn-workspace-count LENGTH "${yarn-project}" workspaces packages)
math(EXPR yarn-workspace-last "${yarn-workspace-count} - 1")
foreach(i RANGE ${yarn-workspace-last})
    string(JSON yarn-workspace GET "${yarn-project}" workspaces packages ${i})
    # A workspace that is listed and absent is yarn's to report.
    if(EXISTS ${CMAKE_CURRENT_SOURCE_DIR}/${yarn-workspace}/package.json)
        list(APPEND yarn-install-inputs ${CMAKE_CURRENT_SOURCE_DIR}/${yarn-workspace}/package.json)
    endif()
endforeach()
add_custom_command(
    OUTPUT ${YARN_INSTALL_STAMP}
    COMMAND yarn --version
    COMMAND yarn
    COMMAND ${CMAKE_COMMAND} -E touch ${YARN_INSTALL_STAMP}
    WORKING_DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}
    DEPENDS ${yarn-install-inputs}
    COMMENT "Installing yarn dependencies"
    VERBATIM
)
add_custom_target(YarnInstall DEPENDS ${YARN_INSTALL_STAMP})

# Adds the target <target>, which builds the page in <dir> into <dir>/dist.
#
#   add_page_build(<target> <dir> [BYPRODUCTS <file>...] [DEPENDS <dep>...] COMMAND <command>...)
#
# The command must go through packages/if-build-needed.mjs. That script
# knows what a page is built from: it writes the list for ninja (the
# depfile), so the step starts again only when one of those files or
# directories changes, and it builds only when one differs by content from
# the last build, so a second build directory of the same source tree, or a
# checkout that only changes file times, leaves dist/ as it is.
function(add_page_build TARGET_NAME DIR)
    cmake_parse_arguments(PARSE_ARGV 2 ARG "" "" "BYPRODUCTS;DEPENDS;COMMAND")
    set(stamp ${WEB_APPS_DIR}/${TARGET_NAME}.stamp)
    file(RELATIVE_PATH depfile-target ${CMAKE_CURRENT_BINARY_DIR} ${stamp})
    add_custom_command(
        OUTPUT ${stamp}
        BYPRODUCTS ${DIR}/dist ${ARG_BYPRODUCTS}
        COMMAND ${CMAKE_COMMAND} -E env
            PSIBASE_BUILD_DEPFILE=${stamp}.d
            PSIBASE_BUILD_DEPFILE_TARGET=${depfile-target}
            ${ARG_COMMAND}
        COMMAND ${CMAKE_COMMAND} -E touch ${stamp}
        WORKING_DIRECTORY ${DIR}
        DEPFILE ${stamp}.d
        DEPENDS ${ARG_DEPENDS}
        COMMENT "Building the page ${TARGET_NAME}"
        VERBATIM
    )
    add_custom_target(${TARGET_NAME} ALL DEPENDS ${stamp})
endfunction()

# Common library that other UIs depend on
set(COMMON_LIB_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/CommonApi/common/packages/common-lib)
add_page_build(CommonApiCommonLib_js ${COMMON_LIB_DIR}
    BYPRODUCTS
        ${COMMON_LIB_DIR}/dist/common-lib.js
        ${COMMON_LIB_DIR}/dist/account.js
        ${COMMON_LIB_DIR}/dist/preferences.js
        ${COMMON_LIB_DIR}/dist/common-lib.umd.cjs
        ${COMMON_LIB_DIR}/dist/index.d.ts
    DEPENDS ${YARN_INSTALL_STAMP}
    COMMAND yarn build
)

# Define all UI projects
set(UI_PROJECTS
    user/Host/LoginPrompt/ui:HostLoginPrompt_js
    user/Evaluations/ui:Evaluations_js
    user/Tokens/ui:Tokens_js
    user/Escrow/ui:Escrow_js
    user/Ipfs/ui:Ipfs_js
    user/AppStore/ui:AppStore_js
    user/Bridge/ui:Bridge_js
    user/Relay/ui:Relay_js
    user/Contacts/ui:Contacts_js
    user/Invite/ui:Invite_js
    user/Mining/ui:Mining_js
    system/VirtualServer/ui:VServer_js
    system/Accounts/ui:Accounts_js
    system/AuthDelegate/ui:AuthDelegate_js
    user/Profiles/ui:Profiles_js
    user/Forum/ui:Forum_js
    user/Chat/ui:Chat_js
    user/Mail/ui:Mail_js
    user/Www/ui:Www_js
    user/Cli/ui:Cli_js
    user/Home/ui:Home_js
    user/Vault/ui:Vault_js
    user/CommonApi/common/packages/plugin-tester/ui:PluginTester_js
    user/Explorer/ui:Explorer_js
    user/Identity/ui:Identity_js
    user/Permissions/ui:Permissions_js
    user/Supervisor/ui:Supervisor_js
    user/Workshop/ui:Workshop_js
    user/Config/ui:Config_js
    local/XAdmin/ui:XAdmin_js
    local/XProxy/ui:XProxy_js
)

message(STATUS "common-misc-resources: ${common-misc-resources}")
# One page build for each UI. A page is built from common-lib's dist, so
# common-lib is built first; whether the page is built again after a change
# to common-lib is decided, as for its own sources, by the list its build
# script writes (common-lib's sources are on it).
foreach(UI ${UI_PROJECTS})
    string(REGEX REPLACE "^([^:]+):([^:]+)$" \\1 PATH ${UI})
    string(REGEX REPLACE "^([^:]+):([^:]+)$" \\2 TARGET_NAME ${UI})
    set(OUTPUT_FILEPATH ${CMAKE_CURRENT_SOURCE_DIR}/packages/${PATH}/dist/index.html)
    add_page_build(${TARGET_NAME} ${CMAKE_CURRENT_SOURCE_DIR}/packages/${PATH}
        BYPRODUCTS ${OUTPUT_FILEPATH}
        DEPENDS ${YARN_INSTALL_STAMP} CommonApiCommonLib_js
        COMMAND yarn build
    )
    set(${TARGET_NAME}_DEP ${TARGET_NAME} ${OUTPUT_FILEPATH})
endforeach()

# auth-multi's "New shared account" page (packages/system/MultiAuth/ui/new): a page of the yarn project as the
# ones above, whose one file is new.html (the site's index is the page of one shared account, ../site).
add_page_build(AuthMultiNew_js ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/MultiAuth/ui/new
    BYPRODUCTS ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/MultiAuth/ui/new/dist/new.html
    DEPENDS ${YARN_INSTALL_STAMP} CommonApiCommonLib_js
    COMMAND yarn build
)
set(AuthMultiNew_js_DEP AuthMultiNew_js ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/MultiAuth/ui/new/dist/new.html)

# The pages outside the yarn project. Each is built from its own directory
# alone (--own-sources).
set(IF_BUILD_NEEDED ${PSIBASE_NODE} ${CMAKE_CURRENT_SOURCE_DIR}/packages/if-build-needed.mjs --own-sources)

# Favor keeps its npm lockfile and dependencies local to its UI workspace.
add_page_build(Favor_js ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Favor/ui
    BYPRODUCTS ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Favor/ui/dist/index.html
    COMMAND ${IF_BUILD_NEEDED} "node build.mjs"
)
set(Favor_js_DEP Favor_js ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Favor/ui/dist/index.html)

# The Exchange's page: plain files copied by Node alone (no Yarn, no
# dependencies); a view of the exchange's client plugin.
add_page_build(Exchange_js ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Exchange/ui
    BYPRODUCTS ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Exchange/ui/dist/index.html
    COMMAND ${IF_BUILD_NEEDED} "node build.mjs"
)
set(Exchange_js_DEP Exchange_js ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Exchange/ui/dist/index.html)

# The symbol app's page: plain files copied by Node alone, as the
# Exchange's.
add_page_build(Symbol_js ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Symbol/ui
    BYPRODUCTS ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Symbol/ui/dist/index.html
    COMMAND ${IF_BUILD_NEEDED} "node build.mjs"
)

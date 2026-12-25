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
    user/Psi/ui:Psi_js
    user/PowerPlay/ui:PowerPlay_js
    user/Tickets/ui:Tickets_js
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

# PSIO's JavaScript (the pinned external/psio/js), built once for the build
# directory: what prepares a page's queries (tools/pql-prepare.mjs and the
# compiler it imports, dist/pql-prepare.js) and what a page ships to send
# and read them (dist/pql-runtime.js and the error classes it imports).
#
# external/psio is a clean FetchContent clone and stays one: its js/ is
# copied into the build directory and built there (`npm ci`, `npm run
# build`, as PSIO's own instructions say). The step runs again when a file
# of external/psio/js changes, which is when the pin moves, and at no other
# time.
#
# The run time alone is then copied (when it differs) to
# packages/psio-pql-runtime/dist: the yarn workspace `psio`, whose one
# export is `psio/pql-runtime`. A page reaches nothing else of PSIO's
# JavaScript, so no page can bundle the compiler.
find_program(PSIBASE_NPM npm)
set(PSIO_JS_SOURCE ${CMAKE_CURRENT_SOURCE_DIR}/external/psio/js)
set(PSIO_JS_DIR ${CMAKE_CURRENT_BINARY_DIR}/psio-js)
# The step below runs in this directory: it has to be there before the
# step's first command (a make build stops at the `cd` otherwise).
file(MAKE_DIRECTORY ${PSIO_JS_DIR})
set(PSIO_PQL_PREPARE ${PSIO_JS_DIR}/tools/pql-prepare.mjs)
set(PSIO_PQL_RUNTIME_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/psio-pql-runtime)
file(GLOB_RECURSE psio-js-inputs LIST_DIRECTORIES false ${PSIO_JS_SOURCE}/src/*.ts ${PSIO_JS_SOURCE}/tools/*.mjs)
list(APPEND psio-js-inputs
    ${PSIO_JS_SOURCE}/package.json
    ${PSIO_JS_SOURCE}/package-lock.json
    ${PSIO_JS_SOURCE}/tsconfig.json
)
set(PSIO_JS_OUTPUTS
    ${PSIO_JS_DIR}/dist/pql-runtime.js
    ${PSIO_JS_DIR}/dist/pql-errors.js
    ${PSIO_JS_DIR}/dist/pql-prepare.js
    ${PSIO_PQL_PREPARE}
)
# (The .js.map files: each .js names its own, and a test runner that finds none says so at every run.)
set(psio-pql-runtime-files pql-runtime.js pql-runtime.js.map pql-runtime.d.ts pql-errors.js pql-errors.js.map pql-errors.d.ts)
set(psio-pql-runtime-copies "")
set(psio-pql-runtime-dist "")
foreach(file ${psio-pql-runtime-files})
    list(APPEND psio-pql-runtime-copies
        COMMAND ${CMAKE_COMMAND} -E copy_if_different ${PSIO_JS_DIR}/dist/${file} ${PSIO_PQL_RUNTIME_DIR}/dist/${file})
    list(APPEND psio-pql-runtime-dist ${PSIO_PQL_RUNTIME_DIR}/dist/${file})
endforeach()
add_custom_command(
    OUTPUT ${PSIO_JS_OUTPUTS}
    BYPRODUCTS ${psio-pql-runtime-dist}
    COMMAND ${CMAKE_COMMAND} -E rm -rf ${PSIO_JS_DIR}/src ${PSIO_JS_DIR}/tools ${PSIO_JS_DIR}/dist
    COMMAND ${CMAKE_COMMAND} -E copy_directory ${PSIO_JS_SOURCE}/src ${PSIO_JS_DIR}/src
    COMMAND ${CMAKE_COMMAND} -E copy_directory ${PSIO_JS_SOURCE}/tools ${PSIO_JS_DIR}/tools
    COMMAND ${CMAKE_COMMAND} -E copy
        ${PSIO_JS_SOURCE}/package.json ${PSIO_JS_SOURCE}/package-lock.json ${PSIO_JS_SOURCE}/tsconfig.json
        ${PSIO_JS_DIR}
    COMMAND ${PSIBASE_NPM} ci --no-audit --no-fund
    COMMAND ${PSIBASE_NPM} run build
    # (A copied file can keep its source's time: the tool is an output of
    # this step and is as new as the rest.)
    COMMAND ${CMAKE_COMMAND} -E touch ${PSIO_PQL_PREPARE}
    COMMAND ${CMAKE_COMMAND} -E make_directory ${PSIO_PQL_RUNTIME_DIR}/dist
    ${psio-pql-runtime-copies}
    WORKING_DIRECTORY ${PSIO_JS_DIR}
    DEPENDS ${psio-js-inputs}
    COMMENT "Building PSIO's JavaScript (the query compiler and the pages' run time)"
    VERBATIM
)
add_custom_target(psio_js DEPENDS ${PSIO_JS_OUTPUTS})

# Prepares the queries of the page <target> (a target of add_page_build)
# before the page is built.
#
#   psibase_page_queries(<target>
#       SCHEMA <schema.bin>         the schema the app's client plugin (or service) publishes
#       [SDL <schema.graphql>]      the same schema as text: its descriptions become the types' comments
#       QUERIES <dir>               the page's query files: every <name>.graphql of it
#       OUT <dir>                   where <name>.pql.ts is written
#       [SCALARS <Id>=<type>...]    the TypeScript type of a scalar the page reads with a function of its own
#       [DEPENDS <dep>...])         what makes the schema file, when a build step does
#
# The page imports `./<OUT>/<name>.pql` (the query as `<name>Query`, the
# types `<Name>Variables` and `<Name>Data`) and depends on the workspace
# `psio` ("psio": "workspace:*") for the run time the module imports. The
# generated files are build outputs (ignored by name: *.pql.ts).
#
# What runs when: this step when the schema, the SDL, the compiler, or a
# query file changes (a file added to or removed from QUERIES included:
# the step lists the directory itself, in its depfile). It writes a file
# only when its content differs, and the page is built again when a file
# under its directory differs (packages/if-build-needed.mjs), so a schema
# change rebuilds exactly the pages whose queries it changes; a page left
# stale would be answered "other definitions". A no-change build runs
# neither step.
function(psibase_page_queries TARGET_NAME)
    cmake_parse_arguments(PARSE_ARGV 1 ARG "" "SCHEMA;SDL;QUERIES;OUT" "SCALARS;DEPENDS")
    foreach(needed SCHEMA QUERIES OUT)
        if(NOT ARG_${needed})
            message(FATAL_ERROR "psibase_page_queries(${TARGET_NAME}): ${needed} is not given")
        endif()
    endforeach()
    if(NOT TARGET ${TARGET_NAME})
        message(FATAL_ERROR "psibase_page_queries(${TARGET_NAME}): no such page (add_page_build comes first)")
    endif()
    set(stamp ${WEB_APPS_DIR}/${TARGET_NAME}.queries.stamp)
    file(RELATIVE_PATH depfile-target ${CMAKE_BINARY_DIR} ${stamp})
    set(optional "")
    if(ARG_SDL)
        list(APPEND optional --sdl ${ARG_SDL})
    endif()
    foreach(scalar ${ARG_SCALARS})
        list(APPEND optional --scalar ${scalar})
    endforeach()
    set(prepare ${CMAKE_SOURCE_DIR}/packages/prepare-page-queries.mjs)
    add_custom_command(
        OUTPUT ${stamp}
        COMMAND ${PSIBASE_NODE} ${prepare}
            --tool ${PSIO_PQL_PREPARE}
            --schema ${ARG_SCHEMA}
            --queries ${ARG_QUERIES}
            --out ${ARG_OUT}
            --stamp ${stamp}
            --depfile ${stamp}.d
            --depfile-target ${depfile-target}
            ${optional}
        DEPFILE ${stamp}.d
        DEPENDS ${ARG_SCHEMA} ${ARG_SDL} ${prepare} ${PSIO_JS_OUTPUTS} ${ARG_DEPENDS}
        COMMENT "Preparing the queries of the page ${TARGET_NAME}"
        VERBATIM
    )
    # The page's own step waits for it.
    add_custom_command(OUTPUT ${WEB_APPS_DIR}/${TARGET_NAME}.stamp APPEND DEPENDS ${stamp})
endfunction()

# Prepares the queries of a page made of plain JavaScript files: one with no
# build of its own, no bundler and no import map, whose files are served as
# they are from a package's `data`. Adds the target <target>.
#
#   psibase_plain_page_queries(<target>
#       SCHEMA <schema.bin>         the schema the app's client plugin (or service) publishes
#       QUERIES <dir>               the page's query files: every <name>.graphql of it
#       OUT <dir>                   where the three files are written (see below)
#       [DEPENDS <dep>...])         what makes the schema file, when a build step does
#
# It writes, into OUT, all a page needs beside its own files:
#
#   queries.js       `export const <name> = "...";` for each <name>.graphql
#                    (`my-rows.graphql`: myRows): the prepared query, as
#                    `pqlQuery` of the run time takes it (its bytes in base64)
#   pql-runtime.js   PSIO's run time, as the target psio_js built it
#   pql-errors.js    the error classes the run time imports
#
# and the page, which is given the three side by side, imports them by
# relative path:
#
#   import { pqlQuery } from './pql-runtime.js';
#   import { myRows } from './queries.js';
#   const query = pqlQuery(myRows);       // query.request(variables), query.read(answer)
#
# queries.js imports nothing and the run time imports only ./pql-errors.js:
# the step refuses a run time that names a module any other way than by a
# relative path. The target's property PSIBASE_PLAIN_PAGE_QUERIES_FILES
# lists the three files.
#
# The three files are build outputs and none is in git: OUT must be under
# the build directory or a git-ignored dist directory (a directory named
# `dist` that `git check-ignore` accepts; cmake/PlainPageQueriesOut.cmake).
# A package takes them from a dist directory, since its `data` names a
# directory relative to its service crate, in the source tree:
#
#   psibase_plain_page_queries(UnionVoteQueries
#       SCHEMA ${dir}/client-plugin/api/schema.bin
#       QUERIES ${dir}/queries
#       OUT ${dir}/generated/dist)
#
#   data = [{ src = "../site", dst = "/" }, { src = "../generated/dist", dst = "/" }]
#
# and the target that packs the package must depend on <target>: the files
# are not there before its step has run.
#
# What runs when: the one step, when the schema, the compiler, the run time
# or a query file changes (a file added to or removed from QUERIES included:
# the step lists the directory itself, in its depfile). It writes a file
# only when its content differs, so what is made from the three files is
# made again only when one of them changes. A no-change build runs nothing.
include(${CMAKE_CURRENT_LIST_DIR}/cmake/PlainPageQueriesOut.cmake)
function(psibase_plain_page_queries TARGET_NAME)
    cmake_parse_arguments(PARSE_ARGV 1 ARG "" "SCHEMA;QUERIES;OUT" "DEPENDS")
    foreach(needed SCHEMA QUERIES OUT)
        if(NOT ARG_${needed})
            message(FATAL_ERROR "psibase_plain_page_queries(${TARGET_NAME}): ${needed} is not given")
        endif()
    endforeach()
    if(ARG_UNPARSED_ARGUMENTS)
        message(FATAL_ERROR "psibase_plain_page_queries(${TARGET_NAME}): unknown argument ${ARG_UNPARSED_ARGUMENTS}")
    endif()
    get_filename_component(out ${ARG_OUT} ABSOLUTE)
    cmake_path(NORMAL_PATH out)
    psibase_plain_page_queries_out_refusal(refusal "${out}" "${CMAKE_SOURCE_DIR}" "${CMAKE_BINARY_DIR}")
    if(refusal)
        message(FATAL_ERROR "psibase_plain_page_queries(${TARGET_NAME}): ${refusal}")
    endif()
    set(stamp ${WEB_APPS_DIR}/${TARGET_NAME}.plain-queries.stamp)
    file(RELATIVE_PATH depfile-target ${CMAKE_BINARY_DIR} ${stamp})
    set(prepare ${CMAKE_SOURCE_DIR}/packages/prepare-plain-page-queries.mjs)
    set(files ${out}/queries.js ${out}/pql-runtime.js ${out}/pql-errors.js)
    add_custom_command(
        OUTPUT ${stamp}
        BYPRODUCTS ${files}
        COMMAND ${PSIBASE_NODE} ${prepare}
            --tool ${PSIO_PQL_PREPARE}
            --schema ${ARG_SCHEMA}
            --queries ${ARG_QUERIES}
            --runtime ${PSIO_JS_DIR}/dist
            --out ${out}
            --stamp ${stamp}
            --depfile ${stamp}.d
            --depfile-target ${depfile-target}
        DEPFILE ${stamp}.d
        DEPENDS ${ARG_SCHEMA} ${prepare} ${PSIO_JS_OUTPUTS} ${ARG_DEPENDS}
        COMMENT "Preparing the queries of the plain page ${TARGET_NAME}"
        VERBATIM
    )
    add_custom_target(${TARGET_NAME} ALL DEPENDS ${stamp})
    set_target_properties(${TARGET_NAME} PROPERTIES PSIBASE_PLAIN_PAGE_QUERIES_FILES "${files}")
endfunction()

# The wallet's page: its live queries (packages/user/Tokens/ui/src/queries),
# prepared against the schema the wallet's client plugin publishes.
set(TOKENS_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Tokens)
psibase_page_queries(Tokens_js
    SCHEMA ${TOKENS_DIR}/client-plugin/api/schema.bin
    SDL ${TOKENS_DIR}/client-plugin/api/schema.graphql
    QUERIES ${TOKENS_DIR}/ui/src/queries
    OUT ${TOKENS_DIR}/ui/src/generated
)

# The Resources page: its live queries (packages/system/VirtualServer/ui/src/queries),
# prepared against the schema vserver's client plugin publishes.
set(VSERVER_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/system/VirtualServer)
psibase_page_queries(VServer_js
    SCHEMA ${VSERVER_DIR}/client-plugin/schema.bin
    SDL ${VSERVER_DIR}/client-plugin/schema.graphql
    QUERIES ${VSERVER_DIR}/ui/src/queries
    OUT ${VSERVER_DIR}/ui/src/generated
)

# The App Store's page: its live queries (packages/user/AppStore/ui/src/queries),
# each prepared against the schema its app's client plugin publishes. (The
# Contacts page prepares its own when it is built: its pql-prepared.vite.ts.)
set(APPSTORE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/AppStore)
psibase_page_queries(AppStore_js
    SCHEMA ${APPSTORE_DIR}/client-plugin/api/schema.bin
    SDL ${APPSTORE_DIR}/client-plugin/api/schema.graphql
    QUERIES ${APPSTORE_DIR}/ui/src/queries
    OUT ${APPSTORE_DIR}/ui/src/generated
)
# psi's page: its live queries (packages/user/Psi/ui/src/queries), prepared the
# same way against the schema psi's client plugin publishes.
set(PSI_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Psi)
psibase_page_queries(Psi_js
    SCHEMA ${PSI_DIR}/client-plugin/api/schema.bin
    SDL ${PSI_DIR}/client-plugin/api/schema.graphql
    QUERIES ${PSI_DIR}/ui/src/queries
    OUT ${PSI_DIR}/ui/src/generated
)
# PowerPlay's page: its two live queries (packages/user/PowerPlay/ui/src/queries),
# prepared the same way against the schema PowerPlay's client plugin publishes.
set(POWERPLAY_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/PowerPlay)
psibase_page_queries(PowerPlay_js
    SCHEMA ${POWERPLAY_DIR}/client-plugin/api/schema.bin
    SDL ${POWERPLAY_DIR}/client-plugin/api/schema.graphql
    QUERIES ${POWERPLAY_DIR}/ui/src/queries
    OUT ${POWERPLAY_DIR}/ui/src/generated
)

set(TICKETS_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Tickets)
psibase_page_queries(Tickets_js
    SCHEMA ${TICKETS_DIR}/client-plugin/api/schema.bin
    SDL ${TICKETS_DIR}/client-plugin/api/schema.graphql
    QUERIES ${TICKETS_DIR}/ui/src/queries
    OUT ${TICKETS_DIR}/ui/src/generated
)

# The example and test of the step above (tools/page-queries-example): a
# page built as every yarn page is, with one prepared query. It is in no
# package. Its tests are t-page-queries-example-test and
# rs-test-page-queries-example (rust/CMakeLists.txt).
set(PAGE_QUERIES_EXAMPLE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/tools/page-queries-example)
add_page_build(PageQueriesExample_js ${PAGE_QUERIES_EXAMPLE_DIR}/ui
    BYPRODUCTS ${PAGE_QUERIES_EXAMPLE_DIR}/ui/dist/index.html
    DEPENDS ${YARN_INSTALL_STAMP} CommonApiCommonLib_js
    COMMAND yarn build
)
psibase_page_queries(PageQueriesExample_js
    SCHEMA ${PAGE_QUERIES_EXAMPLE_DIR}/schema.bin
    SDL ${PAGE_QUERIES_EXAMPLE_DIR}/schema.graphql
    QUERIES ${PAGE_QUERIES_EXAMPLE_DIR}/queries
    OUT ${PAGE_QUERIES_EXAMPLE_DIR}/ui/src/generated
)

# The test of psibase_plain_page_queries (tools/plain-page-queries-selftest):
# one query against the example's schema, prepared twice: into the build
# directory, and into a git-ignored dist directory of the source tree, where
# a package's `data` would take it. No page calls the function for it and it
# is in no package. Its test is plain-page-queries-selftest
# (rust/CMakeLists.txt), which reads the three files from each directory as
# a page would. PLAIN_PAGE_QUERIES_SELFTEST_OUT (not set in any build) is
# for seeing an OUT refused by hand:
#   cmake -DPLAIN_PAGE_QUERIES_SELFTEST_OUT=tools/plain-page-queries-selftest/generated <build>
# (and `cmake -UPLAIN_PAGE_QUERIES_SELFTEST_OUT <build>` after: it stays in the cache).
psibase_plain_page_queries(PlainPageQueriesSelftest
    SCHEMA ${PAGE_QUERIES_EXAMPLE_DIR}/schema.bin
    QUERIES ${CMAKE_CURRENT_SOURCE_DIR}/tools/plain-page-queries-selftest/queries
    OUT ${CMAKE_CURRENT_BINARY_DIR}/plain-page-queries-selftest
)
psibase_plain_page_queries(PlainPageQueriesSelftestDist
    SCHEMA ${PAGE_QUERIES_EXAMPLE_DIR}/schema.bin
    QUERIES ${CMAKE_CURRENT_SOURCE_DIR}/tools/plain-page-queries-selftest/queries
    OUT ${CMAKE_CURRENT_SOURCE_DIR}/tools/plain-page-queries-selftest/dist
)
if(PLAIN_PAGE_QUERIES_SELFTEST_OUT)
    psibase_plain_page_queries(PlainPageQueriesSelftestRefused
        SCHEMA ${PAGE_QUERIES_EXAMPLE_DIR}/schema.bin
        QUERIES ${CMAKE_CURRENT_SOURCE_DIR}/tools/plain-page-queries-selftest/queries
        OUT ${PLAIN_PAGE_QUERIES_SELFTEST_OUT}
    )
endif()

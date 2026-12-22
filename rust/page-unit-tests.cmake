# The unit tests of the pages that had no entry: no gate, train or nightly ran
# them; they ran by hand only. Each is the folder's own `test` script, with the
# project's installed packages (nothing is fetched), and is run from the
# folder, as a person runs it.
#
# All of them passed on the gate machine at f4f4d366e5 (19 Dec) before they
# were entered here. A page whose tests need a built module finds it where the
# build leaves it, as the entries before these do: they run after the build.
#
# PAGE_UNIT_TESTS_PACKAGES: the `packages` folder (set by rust/CMakeLists.txt).

# A folder that is a workspace of the repository's yarn project: `yarn test`.
function(add_page_unit_tests name dir)
    add_test(
        NAME ${name}
        COMMAND ${CMAKE_COMMAND} -E env YARN_ENABLE_NETWORK=0 yarn test
        WORKING_DIRECTORY ${PAGE_UNIT_TESTS_PACKAGES}/${dir}
    )
    set_tests_properties(${name} PROPERTIES TIMEOUT 600)
endfunction()

# A folder that is NOT a workspace of the yarn project (yarn refuses to run a
# script there), or that has no `test` script: its test command itself.
function(add_page_node_tests name dir)
    add_test(
        NAME ${name}
        COMMAND node ${ARGN}
        WORKING_DIRECTORY ${PAGE_UNIT_TESTS_PACKAGES}/${dir}
    )
    set_tests_properties(${name} PROPERTIES TIMEOUT 600)
endfunction()

add_page_unit_tests(common-lib-tests       user/CommonApi/common/packages/common-lib)
add_page_unit_tests(XAdmin-ui-tests        local/XAdmin/ui)
add_page_unit_tests(XProxy-ui-tests        local/XProxy/ui)
add_page_unit_tests(VirtualServer-ui-tests system/VirtualServer/ui)
add_page_unit_tests(AppStore-ui-tests      user/AppStore/ui)
add_page_unit_tests(Bridge-ui-tests        user/Bridge/ui)
add_page_unit_tests(Chat-ui-tests          user/Chat/ui)
add_page_unit_tests(Cli-ui-tests           user/Cli/ui)
add_page_unit_tests(Config-ui-tests        user/Config/ui)
add_page_unit_tests(Escrow-ui-tests        user/Escrow/ui)
add_page_unit_tests(Forum-ui-tests         user/Forum/ui)
add_page_unit_tests(Invite-ui-tests        user/Invite/ui)
add_page_unit_tests(Ipfs-ui-tests          user/Ipfs/ui)
add_page_unit_tests(Mail-ui-tests          user/Mail/ui)
add_page_unit_tests(Mining-ui-tests        user/Mining/ui)
add_page_unit_tests(Relay-ui-tests         user/Relay/ui)
add_page_unit_tests(Tokens-ui-tests        user/Tokens/ui)
add_page_unit_tests(Vault-ui-tests         user/Vault/ui)
add_page_unit_tests(Www-ui-tests           user/Www/ui)

# Explorer, Evaluations and the Workshop have node's own tests (no vitest):
# their `test` script runs every test/*.test.mjs, with the project's packages
# (a page's entry is compiled with its own `typescript`).
add_page_unit_tests(Explorer-ui-tests      user/Explorer/ui)
add_page_unit_tests(Evaluations-ui-tests   user/Evaluations/ui)
add_page_unit_tests(Workshop-ui-tests      user/Workshop/ui)
# The old prompt's body (packages/user/Host/LoginPrompt/ui): node's own test of its entry, likewise.
add_page_unit_tests(HostLoginPrompt-ui-tests user/Host/LoginPrompt/ui)

# The sign-up page and Favor's page are outside the yarn project.
add_page_node_tests(XSignup-ui-tests  local/XSignup/ui --test test/words.test.mjs)
add_page_node_tests(Favor-ui-tests    user/Favor/ui    test/run.mjs)

# Teams' and Activity's pages are plain files (packages/user/<App>/site: no
# bundler, no yarn project). Their tests are node's own, in the package's
# `tests` folder, and need no build: every file there named *.test.* (the
# pattern is node's to read, 21 or later; an older node fails on it).
add_page_node_tests(Teams-ui-tests    user/Teams    --test "tests/*.test.*")
add_page_node_tests(Activity-ui-tests user/Activity --test "tests/*.test.*")
# Key notes' page is a plain file too (packages/user/KeyNotes/site); its tests
# are in the package's `test` folder.
add_page_node_tests(KeyNotes-ui-tests user/KeyNotes --test "test/*.test.mjs")
# The account page (packages/system/AuthSig/ui/site): plain files; the test is of its first script.
add_page_node_tests(AuthSig-ui-tests  system/AuthSig/ui --test "test/*.test.mjs")
# The shared account's pages (packages/system/MultiAuth/ui/site) and Union Vote's (packages/user/UnionVote/site):
# plain files; the tests are of each document's first script.
add_page_node_tests(MultiAuth-site-tests system/MultiAuth/ui --test "test/*.test.mjs")
add_page_node_tests(UnionVote-site-tests user/UnionVote      --test "test/*.test.mjs")

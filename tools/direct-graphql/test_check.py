#!/usr/bin/env python3
"""The direct-GraphQL check's own tests: the check run on small source trees made here.

    python3 -I tools/direct-graphql/test_check.py

Each test makes its tree and its list in a folder of its own (tempfile.mkdtemp) and removes that folder
when it ends. No source of the real tree is read: what the real tree holds is the check's own run
(ctest `direct-graphql-check`). One test reads the list beside the check, and that file alone, to hold
the check's CEILING to its totals.
"""
import contextlib
import importlib.util
import io
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("check_direct_graphql", os.path.join(os.path.dirname(HERE), "check-direct-graphql.py"))
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

PAGE = "packages/user/Shop/ui/src/main.ts"
CALLER = "packages/user/Shop/ui/src/rows.ts"
PLUGIN = "packages/user/Shop/plugin/src/lib.rs"
CLIENT = "packages/user/Shop/client-plugin/src/lib.rs"
DOOR = "rust/psicl/src/node.rs"

# A page that asks /graphql itself: the address, once.
PAGE_TEXT = """import { siblingUrl } from "@psibase/common-lib";

export const names = async (query: string) => {
    const reply = await fetch(siblingUrl(null, "shop", "/graphql"), {
        method: "POST",
        headers: { "Content-Type": "application/graphql" },
        body: query,
    });
    return reply.json();
};
"""
ONE_MORE_FETCH = """
export const prices = async () => (await fetch(`${origin}/graphql`, { method: "POST", body: "{ prices }" })).json();
"""
# A page that asks through a helper: one call.
CALLER_TEXT = """import { graphql } from "@shared/lib/graphql";

export const rows = () => graphql<{ rows: string[] }>("{ rows }", { service: "shop" });
"""
# An old plugin that sends GraphQL text: two calls (its `use` line, its comment and its tests are none).
PLUGIN_TEXT = """use crate::bindings::host::http::api::post_graphql_get_json;

fn rows() -> Result<String, Error> {
    post_graphql_get_json("query { rows }")
}

fn row(id: u32) -> Result<String, Error> {
    // post_graphql_get_json("query { old }") was asked here before.
    Server::post_graphql_get_json(&format!("query {{ row(id: {id}) }}"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn asks() {
        super::post_graphql_get_json("query { rows }").unwrap();
    }
}
"""
ONE_CALL_LESS = """use crate::bindings::host::http::api::post_graphql_get_json;

fn rows() -> Result<String, Error> {
    post_graphql_get_json("query { rows }")
}
"""
# A client plugin that reads through the host: nothing of it is counted.
CLIENT_TEXT = """use psibase_client_plugin::host;

pub async fn rows() -> Result<String> {
    host::query("{ rows }").await
}
"""
# A plugin that posts to the address itself: once.
POSTS = """pub async fn other() -> Result<Vec<u8>> {
    ask(Request { path: "/graphql".to_string(), body }).await
}
"""
# A host's door for a plugin's read: the address, once.
DOOR_TEXT = """async fn send_query(&self, service: &str, content_type: &str, body: Vec<u8>) -> Result<Stamped> {
    self.client.post(self.url(service, "/graphql")?).header("Content-Type", content_type).body(body)
}
"""
KNOWN = "# what the tree holds\n%s 1\n%s 1\n%s 2\n%s 1\n" % (PAGE, CALLER, PLUGIN, DOOR)
TOTAL = "TOTAL 5: pages that ask /graphql themselves 2 (the address 1, calls of helpers 1); plugins that send GraphQL text 2; a host's door for a plugin's read 1"


class Check(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.tree = os.path.join(self.folder, "tree")
        self.known = os.path.join(self.folder, "known.txt")
        for path, text in ((PAGE, PAGE_TEXT), (CALLER, CALLER_TEXT), (PLUGIN, PLUGIN_TEXT), (CLIENT, CLIENT_TEXT), (DOOR, DOOR_TEXT)):
            self.put(path, text)
        self.listed(KNOWN)

    def tearDown(self):
        shutil.rmtree(self.folder)

    def put(self, path, text):
        file = os.path.join(self.tree, path)
        os.makedirs(os.path.dirname(file), exist_ok=True)
        with open(file, "w", encoding="utf-8") as f:
            f.write(text)

    def listed(self, text, file=None):
        with open(file or self.known, "w", encoding="utf-8") as f:
            f.write(text)

    def run_check(self, *more, known=True):
        """(exit status, everything printed) of the check on the tree."""
        said = io.StringIO()
        with contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
            status = check.main([self.tree] + (["--known", self.known] if known else []) + list(more))
        return status, said.getvalue()

    def git(self, *arguments, at=None):
        """What git printed, run in the tree made here (or in the folder `at`). It is not handed what
        would make it answer for, or write into, a checkout these tests were started in."""
        env = {name: value for name, value in os.environ.items()
               if name not in ("GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_COMMON_DIR")}
        done = subprocess.run(["git", "-C", at or self.tree] + list(arguments), stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env)
        self.assertEqual(done.returncode, 0, done.stderr.decode("utf-8", "replace"))
        return done.stdout.decode("utf-8", "replace")

    def no_ceiling(self):
        """The words for a list that is not the one beside the check: they name the one that is."""
        return "NO CEILING (it is of the check's own list, %s, and --known gave another)" % check.OWN_LIST

    def own_list_is(self, file, ceiling):
        """Makes `file` the list beside the check, and `ceiling` its ceiling, until the test ends."""
        self.addCleanup(setattr, check, "OWN_LIST", check.OWN_LIST)
        self.addCleanup(setattr, check, "CEILING", check.CEILING)
        check.OWN_LIST, check.CEILING = file, ceiling

    def holds(self, *more):
        status, said = self.run_check(*more)
        self.assertEqual(status, 0, said)
        self.assertIn("RESULT: the result rule holds", said)
        return said

    def broken(self, *sentences, more=()):
        status, said = self.run_check(*more)
        self.assertEqual(status, 1, said)
        for sentence in sentences:
            self.assertIn(sentence, said)
        return said

    # -- the result rule

    def test_a_tree_that_holds_what_its_list_says_passes(self):
        said = self.holds()
        self.assertIn(TOTAL, said)
        self.assertIn("NOT CHECKED AGAINST A BASE", said)

    def test_a_new_page_fetch_fails(self):
        self.put("packages/user/Shop/ui/src/prices.ts", ONE_MORE_FETCH)
        self.broken("1 thing(s) break", "packages/user/Shop/ui/src/prices.ts is not on the list and holds 1: a file that is not listed has none (line 2 the address)")

    def test_one_more_fetch_in_a_listed_page_fails(self):
        self.put(PAGE, PAGE_TEXT + ONE_MORE_FETCH)
        self.broken("1 thing(s) break", PAGE + " holds 2 and its line says 1: more than the list says (line 4 the address, 12 the address)")

    def test_a_new_plugin_send_fails(self):
        self.put("packages/user/Cart/plugin/src/lib.rs", "fn total() -> Result<String, Error> {\n    server::post_graphql_get_json(\"{ total }\")\n}\n")
        self.put(PLUGIN, PLUGIN_TEXT.replace("fn rows()", "fn more() -> Result<String, Error> {\n    post_graphql_get_json(\"{ more }\")\n}\n\nfn rows()"))
        self.broken(
            "2 thing(s) break",
            "packages/user/Cart/plugin/src/lib.rs is not on the list and holds 1: a file that is not listed has none (line 2 a call of post_graphql_get_json)",
            PLUGIN + " holds 3 and its line says 2: more than the list says")

    def test_a_plugin_that_makes_the_body_or_spells_the_address_sends_too(self):
        self.put("packages/user/Cart/plugin/src/lib.rs", (
            "fn a() { do_post(sender, \"graphql\".to_string(), BodyTypes::Graphql(text)) }\n"
            "fn b() { home::ask(Request { target: \"/graphql\".to_string(), body }) }\n"
            "fn c(body: BodyTypes) -> &str { match body { BodyTypes::Graphql(_) => \"application/graphql\", _ => \"\" } }\n"))
        self.broken(
            "packages/user/Cart/plugin/src/lib.rs is not on the list and holds 3: a file that is not listed has none "
            "(line 1 a body made as GraphQL text, 1 the string \"graphql\", 2 the address)")

    def test_a_removed_place_fails_until_the_list_is_lowered(self):
        self.put(PAGE, "export const names = () => [];\n")
        self.put(PLUGIN, ONE_CALL_LESS)
        self.broken(
            "2 thing(s) break",
            PAGE + " holds 0 and its line says 1: fewer than the list says, so lower the list (delete its line)",
            PLUGIN + " holds 1 and its line says 2: fewer than the list says, so lower the list (its line becomes `%s 1`)" % PLUGIN)
        # The list lowered as the sentences say: it holds.
        self.listed("%s 1\n%s 1\n%s 1\n" % (CALLER, PLUGIN, DOOR))
        said = self.holds()
        self.assertIn("TOTAL 3: pages that ask /graphql themselves 1 (the address 0, calls of helpers 1); plugins that send GraphQL text 1;", said)

    def test_a_file_that_is_gone_fails_until_its_line_is_deleted(self):
        os.remove(os.path.join(self.tree, CALLER))
        self.broken(CALLER + " holds 0 and its line says 1: fewer than the list says, so lower the list (delete its line)")

    def test_a_line_for_a_file_the_check_does_not_read_fails(self):
        self.listed(KNOWN + "doc/queries.md 1\n")
        self.broken("doc/queries.md is on the list, and the check does not read such a file: delete its line")

    # -- what is not counted

    def test_a_comment_and_a_test_file_are_not_counted(self):
        self.put(PAGE, (
            "// const reply = await fetch(siblingUrl(null, \"shop\", \"/graphql\"));\n"
            "/**\n * Asks `fetch(\"/proxy/shop/graphql\")` no more.\n */\n"
            "/* fetch(\"/graphql\") */\n"
            "const kept = 1; // as fetch(\"/graphql\") was\n") + PAGE_TEXT)
        self.put(CALLER, "// graphql(\"{ rows }\") asks through the helper.\n" + CALLER_TEXT)
        self.put(PLUGIN, "/// `post_graphql_get_json(text)` posts to \"/graphql\".\n" + PLUGIN_TEXT)
        for test_file in ("ui/src/main.test.ts", "ui/src/main.spec.tsx", "ui/e2e/walk.mjs", "ui/test/asks.ts", "ui/src/__tests__/asks.ts", "ui/fixtures/answer.js"):
            self.put("packages/user/Shop/" + test_file, ONE_MORE_FETCH)
        for test_file in ("plugin/tests/logic.rs", "plugin/src/tests.rs", "plugin/src/ask_tests.rs"):
            self.put("packages/user/Shop/" + test_file, "fn asks() { post_graphql_get_json(\"{ rows }\"); }\n")
        self.assertIn(TOTAL, self.holds())

    def test_code_after_the_end_of_a_comment_is_read(self):
        self.put(PAGE, "/* the shop's */ const a = fetch(\"/graphql\");\n/* one\n   fetch(\"/graphql\")\n two */ const b = fetch(\"/graphql\");\n" + PAGE_TEXT)
        self.broken(PAGE + " holds 3 and its line says 1: more than the list says (line 1 the address, 4 the address, 8 the address)")

    def test_two_slashes_inside_a_string_do_not_begin_a_comment(self):
        self.put(PAGE, "const site = \"https://shop.example/graphql\"; // the shop's\n" + PAGE_TEXT)
        self.broken(PAGE + " holds 2 and its line says 1: more than the list says (line 1 the address, 5 the address)")

    def test_what_is_built_or_fetched_is_not_read(self):
        for left_out in ("ui/node_modules/lib/index.js", "ui/dist/assets/main.js", "ui/src/env.d.ts", "archived/ui/src/main.ts", "plugin/target/debug/lib.rs"):
            self.put("packages/user/Shop/" + left_out, ONE_MORE_FETCH + "fn a() { post_graphql_get_json(\"{ a }\"); }\n")
        self.put("external/lib/plugin/src/lib.rs", "fn a() { post_graphql_get_json(\"{ a }\"); }\n")
        # Neither a page nor a plugin nor a host: a service that answers the address, a tool that asks it.
        self.put("packages/user/Shop/query-service/src/lib.rs", "fn serve() { route(\"/graphql\") }\n")
        self.put("tools/shop-demo/ask.mjs", ONE_MORE_FETCH)
        self.put("doc/queries.md", "`fetch(\"/graphql\")`\n")
        self.assertIn(TOTAL, self.holds())

    def test_a_build_folder_inside_the_tree_is_not_entered(self):
        # (A plugin is known by its folder's name wherever it lies, so a copy in a build folder would be read.)
        copy = "made/packages/user/Shop/plugin/src/lib.rs"
        self.put("made/CMakeCache.txt", "CMAKE_BUILD_TYPE:STRING=Release\n")
        self.put(copy, PLUGIN_TEXT)
        self.assertIn(TOTAL, self.holds())
        # The same folder without the file that marks it: its sources are read as any are.
        os.remove(os.path.join(self.tree, "made", "CMakeCache.txt"))
        self.broken("1 thing(s) break", copy + " is not on the list and holds 2: a file that is not listed has none")

    def test_a_hidden_folder_is_not_entered(self):
        # (As with a build folder: a plugin is known by its folder's name wherever it lies.)
        self.put(".cache/packages/user/Shop/plugin/src/lib.rs", PLUGIN_TEXT)
        self.put("packages/user/Shop/.turbo/plugin/src/lib.rs", PLUGIN_TEXT)
        self.assertIn(TOTAL, self.holds())
        # The same sources in a folder whose name begins with no dot are read.
        self.put("cache/packages/user/Shop/plugin/src/lib.rs", PLUGIN_TEXT)
        self.broken("1 thing(s) break", "cache/packages/user/Shop/plugin/src/lib.rs is not on the list and holds 2")

    def test_every_name_a_file_is_known_by(self):
        page, door = (check.PAGES, "a page"), (check.DOORS, "a host")
        old, client = (check.PLUGINS, "an old plugin"), (check.PLUGINS, "a client plugin")
        for path, kind in (
                # Pages: each of the three folders, and no other.
                ("packages/user/Shop/ui/src/a.ts", page), ("examples/todo/ui/src/a.ts", page), ("package-templates/basic-01/ui/src/a.ts", page),
                ("rust/psicl/ui/a.ts", None), ("tools/shop/a.ts", None), ("doc/a.ts", None), ("a.ts", None),
                # The page host's doors, each by its file; the files beside them are pages.
                ("packages/user/Supervisor/ui/src/host/deps.ts", door), ("packages/user/Supervisor/ui/src/host/events.ts", door),
                ("packages/user/Supervisor/ui/src/host/pql.ts", door), ("packages/user/Supervisor/ui/src/host/host.ts", page),
                ("packages/user/Shop/ui/src/host/deps.ts", page),
                # Hosts in Rust: the terminal client's and the broker, by folder.
                ("rust/psicl/src/node.rs", door), ("rust/psicl/src/host/plugin/a.rs", door), ("rust/psibase_broker/src/lib.rs", door),
                ("rust/psinode/src/lib.rs", None), ("rust/psibase/src/lib.rs", None),
                # The two libraries.
                ("rust/psibase_plugin/src/wasm/host.rs", (check.PLUGINS, "the old plugin library")),
                ("rust/psibase_client_plugin/src/host.rs", (check.PLUGINS, "the client plugin library")),
                # A client plugin: the two folder names, the two endings, the one folder by its path.
                ("packages/user/Shop/client-plugin/src/lib.rs", client), ("packages/user/Shop/cli-view/src/lib.rs", client),
                ("rust/shop-client-plugin/src/lib.rs", client), ("rust/shop-cli-view/src/lib.rs", client),
                ("packages/local/XFiles/client/src/lib.rs", client), ("packages/local/XFiles/clients/src/lib.rs", None),
                ("packages/local/Shop/client/src/lib.rs", None), ("packages/user/Shop/cli/src/lib.rs", None),
                # An old plugin: a folder named exactly `plugin`.
                ("packages/user/Shop/plugin/src/lib.rs", old), ("packages/user/Shop/plugin/http/src/lib.rs", old),
                ("packages/user/Shop/plugins/src/lib.rs", None), ("packages/user/Shop/echo-plugin/src/lib.rs", None),
                ("packages/user/Shop/plugin-tools/src/lib.rs", None), ("packages/user/Shop/service/src/plugin.rs", None),
                # Neither a page source nor Rust.
                ("packages/user/Shop/plugin/src/lib.ts", page), ("packages/user/Shop/plugin/wit/world.wit", None),
                ("packages/user/Shop/ui/index.html", None)):
            self.assertEqual(check.kind_of(path), kind, path)
        # Never read: a folder of each of these names, above a page and above a plugin.
        built = ("node_modules", "dist", "build", "target", "external", "archived", "vendor", "vendored", "third_party", "generated", "pkg")
        tests = ("test", "tests", "e2e", "__tests__", "fixtures", "__fixtures__", "mocks", "__mocks__")
        self.assertEqual(sorted(built), sorted(check.LEFT_OUT_FOLDERS))
        self.assertEqual(sorted(tests), sorted(check.TEST_FOLDERS))
        for folder in built + tests:
            self.assertIsNone(check.kind_of("packages/user/Shop/ui/%s/a.ts" % folder), folder)
            self.assertIsNone(check.kind_of("packages/user/Shop/plugin/%s/lib.rs" % folder), folder)
            self.assertIsNone(check.kind_of("%s/packages/user/Shop/plugin/src/lib.rs" % folder), folder)
            # A folder whose name only holds the word is read.
            self.assertEqual(check.kind_of("packages/user/Shop/ui/%s-kept/a.ts" % folder), page, folder)
            self.assertEqual(check.kind_of("packages/user/Shop/plugin/my%s/lib.rs" % folder), old, folder)
        # Never read: a file of each of these names. A name that only looks so is read.
        for name in ("a.test.ts", "a.spec.tsx", "a.test.mjs", "a.d.ts", "a.min.js", ".pnp.cjs", ".pnp.loader.mjs"):
            self.assertIsNone(check.kind_of("packages/user/Shop/ui/src/" + name), name)
        for name in ("tests.rs", "test.rs", "ask_test.rs", "ask_tests.rs", "bindings.rs"):
            self.assertIsNone(check.kind_of("packages/user/Shop/plugin/src/" + name), name)
        for name in ("a.testing.ts", "test.ts", "spec.ts", "a.d.tsx", "admin.js", "a.mini.js", "pnp.cjs", "a.pnp.cjs"):
            self.assertEqual(check.kind_of("packages/user/Shop/ui/src/" + name), page, name)
        for name in ("latest.rs", "contest.rs", "attests.rs", "testing.rs", "test_asks.rs", "my_bindings.rs", "bindings_of.rs"):
            self.assertEqual(check.kind_of("packages/user/Shop/plugin/src/" + name), old, name)

    def test_a_string_that_is_not_the_address_of_a_request_is_not_counted(self):
        self.put("packages/user/Shop/ui/src/kinds.ts", (
            "import { type GraphQLUrlOptions } from \"../lib/graphql\";\n"
            "const isQuery = (path: string) => path.endsWith(\"/graphql\") || path === \"/graphql\";\n"
            "const type = { \"Content-Type\": \"application/graphql\" };\n"
            "const label = \"x-peers /graphql, peers\";\n"
            "const other = import(\"./lib/graphql\");\n"))
        self.put("packages/user/Shop/plugin/src/kinds.rs", (
            "fn is_query(path: &str) -> bool { path.ends_with(\"/graphql\") || path == \"/graphql\" }\n"
            "fn is_other(path: &str) -> bool { path != \"/graphql\" && !path.contains(\"/graphql\") && !path.starts_with(\"/graphql\") }\n"
            "fn door(path: &str) -> u8 { match path { \"/graphql\" => 1, _ => 0 } }\n"
            "pub const GRAPHQL: &str = \"application/graphql\";\n"))
        self.assertIn(TOTAL, self.holds())

    def test_the_string_graphql_alone_is_the_address_without_its_slash(self):
        # A helper that makes an address puts the slash itself; an old plugin's function is called by the name.
        self.put("packages/user/Shop/ui/src/asks.ts", (
            "export const a = (q: string) => fetch(siblingUrl(null, \"shop\", \"graphql\"), { method: \"POST\", body: q });\n"
            "export const b = (q: string) => fetch(new URL('graphql', base), { method: \"POST\", body: q });\n"
            "export const c = (q: string) => supervisor.functionCall({ service: \"shop\", method: \"graphql\", params: [q] });\n"
            "class Authorized extends PluginInterface {\n    get graphql() {\n        return this._call<[query: string], string>(`graphql`);\n    }\n}\n"))
        self.put("packages/user/Cart/plugin/src/lib.rs", (
            "fn total(text: String) -> Result<String, Error> {\n"
            "    server::post(PostRequest { endpoint: \"graphql\".to_string(), body: BodyTypes::Json(text) })\n}\n"))
        self.put("rust/psicl/src/ask.rs", "fn door(&self, app: &str) -> Result<Url> {\n    self.url(app, \"graphql\")\n}\n")
        said = self.broken(
            "3 thing(s) break",
            "packages/user/Shop/ui/src/asks.ts is not on the list and holds 4: a file that is not listed has none "
            "(line 1 the string \"graphql\", 2 the string \"graphql\", 3 the string \"graphql\", 6 the string \"graphql\")",
            "packages/user/Cart/plugin/src/lib.rs is not on the list and holds 1: a file that is not listed has none (line 2 the string \"graphql\")",
            "rust/psicl/src/ask.rs is not on the list and holds 1: a file that is not listed has none (line 2 the string \"graphql\")",
            more=["--places"])
        # In the table and the totals it is counted with the address; the counted lines say which it is.
        self.assertIn("TOTAL 11: pages that ask /graphql themselves 6 (the address 5, calls of helpers 1); plugins that send GraphQL text 3; a host's door for a plugin's read 2", said)
        self.assertIn("\npackages/user/Shop/ui/src/asks.ts:6: the string \"graphql\"\n", said)

    def test_the_string_graphql_is_not_counted_where_it_is_compared_or_is_not_the_whole_string(self):
        self.put("packages/user/Shop/ui/src/kinds.ts", (
            "import { parse } from \"graphql\";\n"
            "const parser = require(\"graphql\");\n"
            "const isQuery = (kind: string) => kind === \"graphql\" || \"graphql\" == kind || kind !== \"graphql\";\n"
            "const known = (kinds: string[]) => kinds.includes(\"graphql\");\n"
            "const label = \"a graphql query\";\n"
            "const socket = \"graphql-ws\";\n"
            "const file = \"rows.graphql\";\n"
            "const word = \"graphqls\";\n"
            "const upper = \"GraphQL\";\n"
            "// fetch(siblingUrl(null, \"shop\", \"graphql\")) was asked here before.\n"))
        self.put("packages/user/Shop/plugin/src/kinds.rs", (
            "fn is_query(kind: &str) -> bool { kind == \"graphql\" || kind.starts_with(\"graphql\") }\n"
            "fn door(kind: &str) -> u8 { match kind { \"graphql\" => 1, _ => 0 } }\n"
            "/// The endpoint `\"graphql\"` was posted to here.\n"
            "pub const NAME: &str = \"graphql query\";\n"))
        self.assertIn(TOTAL, self.holds())

    def test_what_follows_the_address_in_its_string_does_not_hide_it(self):
        self.put("packages/user/Shop/ui/src/asks.ts", (
            "export const a = (q: string) => fetch(\"/graphql?query=\" + encodeURIComponent(q));\n"
            "export const b = (q: string) => fetch(`${origin}/graphql?query=${encodeURIComponent(q)}`);\n"
            "export const c = (q: string) => fetch(\"/graphql/\", { method: \"POST\", body: q });\n"
            "export const d = (q: string) => fetch('/proxy/shop/graphql#' + q);\n"
            "export const e = (q: string) => fetch(`${origin}/graphql?query=${names[\"rows\"]}`);\n"))
        self.put("packages/user/Cart/plugin/src/lib.rs", "fn total() -> Result<String, Error> {\n    get(&format!(\"{}/graphql?query={}\", host, text))\n}\n")
        self.broken(
            "2 thing(s) break",
            "packages/user/Shop/ui/src/asks.ts is not on the list and holds 5: a file that is not listed has none "
            "(line 1 the address, 2 the address, 3 the address, 4 the address, 5 the address)",
            "packages/user/Cart/plugin/src/lib.rs is not on the list and holds 1: a file that is not listed has none (line 2 the address)")
        # Not the address of a request: compared, a module's address, or a longer word.
        self.put("packages/user/Shop/ui/src/asks.ts", (
            "import { graphqlAuth } from \"@shared/lib/graphql/graphql-auth\";\n"
            "const other = import(\"./lib/graphql/index\");\n"
            "const isQuery = (path: string) => path.startsWith(\"/graphql?\") || path === \"/graphql/\";\n"
            "const socket = \"/graphql-ws\";\n"
            "const page = \"/graphql.html\";\n"
            "const type = \"application/graphql; charset=utf-8\";\n"
            "const other_type = \"application/graphql/\";\n"))
        self.put("packages/user/Cart/plugin/src/lib.rs", "fn is_query(path: &str) -> bool { path.starts_with(\"/graphql?\") }\n")
        self.assertIn(TOTAL, self.holds())

    def test_a_comparison_the_formatter_wrapped_and_a_case_label_are_not_counted(self):
        kinds = "packages/user/Shop/ui/src/kinds.ts"
        self.put(kinds, (
            "const isQuery = (path: string) =>\n"
            "    path.endsWith(\n"
            "        \"/graphql\",\n"
            "    ) ||\n"
            "    path ===\n"
            "        \"graphql\";\n"
            "const door = (path: string) => {\n"
            "    switch (path) {\n"
            "        case \"/graphql\":\n"
            "        case \"graphql\":\n"
            "            return true;\n"
            "    }\n"
            "};\n"
            "const other = (path: string) =>\n"
            "    path.startsWith(\n"
            "        // the query door, and a line of comment and a blank one do not part them\n"
            "\n"
            "        \"/graphql?\",\n"
            "    );\n"))
        self.put("packages/user/Shop/plugin/src/kinds.rs", "fn is_query(path: &str) -> bool {\n    path.ends_with(\n        \"/graphql\",\n    )\n}\n")
        self.assertIn(TOTAL, self.holds())
        # A request wrapped the same way is counted still: what ends the line before is no comparison.
        self.put(kinds, (
            "const reply = await fetch(\n    \"/graphql\",\n    { method: \"POST\", body: query },\n);\n"
            "const url = siblingUrl(\n    null,\n    \"shop\",\n    \"graphql\",\n);\n"))
        self.broken("1 thing(s) break", kinds + " is not on the list and holds 2: a file that is not listed has none (line 2 the address, 8 the string \"graphql\")")

    def test_the_ways_the_readme_gives_to_write_a_line_that_asks_nothing(self):
        # Each pair: counted as the first is written, not counted as the second is.
        for n, (file, counted, not_counted) in enumerate((
                ("ui/src/way.ts", "const known = [\"/graphql\", \"/pql\"].includes(path);", "const known = path === \"/graphql\" || path === \"/pql\";"),
                ("ui/src/way.ts", "const same = url === base + \"/graphql\";", "const same = url.endsWith(\"/graphql\");"),
                ("ui/src/way.ts", "throw new Error(\"no answer at /graphql\");", "throw new Error(\"no answer at /graphql of the service\");"),
                ("plugin/src/way.rs",
                 "fn text(body: &BodyTypes) -> Option<&str> {\n    if let BodyTypes::Graphql(text) = body { Some(text) } else { None }\n}",
                 "fn text(body: &BodyTypes) -> Option<&str> {\n    match body {\n        BodyTypes::Graphql(text) => Some(text),\n        _ => None,\n    }\n}"))):
            file = "packages/user/Shop/" + file
            self.put(file, counted + "\n")
            self.broken("1 thing(s) break", file + " is not on the list and holds 1")
            self.put(file, not_counted + "\n")
            self.assertIn(TOTAL, self.holds())
        # Test support: read in a folder named `testing`, not read in one named `test` or in a file named as a test.
        self.put("packages/user/Shop/ui/src/testing/fake.ts", ONE_MORE_FETCH)
        self.broken("1 thing(s) break", "packages/user/Shop/ui/src/testing/fake.ts is not on the list and holds 1")
        os.remove(os.path.join(self.tree, "packages/user/Shop/ui/src/testing/fake.ts"))
        self.put("packages/user/Shop/ui/src/test/fake.ts", ONE_MORE_FETCH)
        self.put("packages/user/Shop/ui/src/testing/fake.test.ts", ONE_MORE_FETCH)
        self.assertIn(TOTAL, self.holds())
        # What the README says cannot be written otherwise is counted: it goes on the list, with its reason.
        self.put("packages/user/Shop/ui/src/way.ts", (
            "type Door = \"/graphql\" | \"/pql\";\n"
            "const newer = (text: string) => text.replace(\"/graphql\", \"/pql\");\n"
            "const label = <span title=\"POST /graphql\" />;\n"
            "interface Asks {\n    queryOwnService(query: string): Promise<string>;\n}\n"))
        self.broken("1 thing(s) break", "packages/user/Shop/ui/src/way.ts is not on the list and holds 4: a file that is not listed has none "
                    "(line 1 the address, 2 the address, 3 the address, 5 a call of queryOwnService)")

    def test_a_renamed_file_is_carried_by_renaming_its_line_and_the_bases_line_too(self):
        older = os.path.join(self.folder, "older.txt")
        self.listed(KNOWN, older)
        renamed = "packages/user/Shop/ui/src/lines.ts"
        os.rename(os.path.join(self.tree, CALLER), os.path.join(self.tree, renamed))
        # Until the line is renamed: the old path has a line and no place, the new one a place and no line.
        self.broken("2 thing(s) break", CALLER + " holds 0 and its line says 1: fewer than the list says, so lower the list (delete its line)",
                    renamed + " is not on the list and holds 1")
        self.listed(KNOWN.replace(CALLER, renamed))
        self.holds()
        # The base has the old path: the renamed line is a new one to it, until the base's copy is renamed too.
        self.broken("1 thing(s) break", renamed + " was added to the list: it is not in the base's list, and the list only shrinks", more=["--base", older])
        self.listed(KNOWN.replace(CALLER, renamed), older)
        self.holds("--base", older)

    def test_a_comment_after_code_on_its_line_does_not_hide_the_code(self):
        self.put(PAGE, PAGE_TEXT + "const prices = fetch(\"/graphql\"); /* the shop's */\nconst more = fetch(\"/graphql\"); /* one\n   more */\n")
        self.broken(PAGE + " holds 3 and its line says 1: more than the list says (line 4 the address, 11 the address, 12 the address)")

    def test_cfg_test_over_what_is_no_module_leaves_nothing_out(self):
        # `#[cfg(test)]` over a `use`, a function, a constant: the product code that follows is read.
        self.put(PLUGIN, (
            "#[cfg(test)]\nuse crate::fakes::fake_host;\n\n"
            "#[cfg(test)]\nconst FAKE: &str = \"{ rows }\";\n\n"
            "#[cfg(test)]\nfn fake() -> Result<String, Error> {\n    post_graphql_get_json(\"{ fake }\")\n}\n\n") + PLUGIN_TEXT)
        self.broken("1 thing(s) break", PLUGIN + " holds 3 and its line says 2: more than the list says (line 9 a call of post_graphql_get_json, "
                    "15 a call of post_graphql_get_json, 20 a call of post_graphql_get_json)")

    def test_a_rust_test_module_is_not_read_and_what_follows_it_is(self):
        self.put(PLUGIN, PLUGIN_TEXT + "\nfn after() -> Result<String, Error> {\n    post_graphql_get_json(\"{ after }\")\n}\n")
        self.broken(PLUGIN + " holds 3 and its line says 2: more than the list says (line 4 a call of post_graphql_get_json, 9 a call of post_graphql_get_json, 21 a call of post_graphql_get_json)")

    def test_a_rust_test_module_ends_where_its_braces_close(self):
        after = "\nfn after() -> Result<String, Error> {\n    post_graphql_get_json(\"{ after }\")\n}\n"
        # However its last line is written: a comment after the brace, another indent, two braces on a line.
        for closing in ("    }\n} // mod tests\n", "    }\n} /* mod tests */\n", "    }\n    }\n", "    } }\n"):
            text = PLUGIN_TEXT.replace("    }\n}\n", closing)
            self.assertNotEqual(text, PLUGIN_TEXT)
            self.put(PLUGIN, text)
            self.assertIn(TOTAL, self.holds())
            self.put(PLUGIN, text + after)
            self.broken("1 thing(s) break", PLUGIN + " holds 3 and its line says 2: more than the list says (line 4 a call of post_graphql_get_json, "
                        "9 a call of post_graphql_get_json, %d a call of post_graphql_get_json)" % (19 + closing.count("\n")))
        # What stands after the closing brace on its own line is read as any line is: a comment is none,
        self.put(PLUGIN, PLUGIN_TEXT.replace("    }\n}\n", "    }\n} /* it posted to \"/graphql\" before,\n   and to \"graphql\" */\n"))
        self.assertIn(TOTAL, self.holds())
        # and code is code again.
        self.put(PLUGIN, PLUGIN_TEXT.replace("    }\n}\n", "    }\n} fn after() { post_graphql_get_json(\"{ after }\"); } // as it was\n"))
        self.broken(PLUGIN + " holds 3 and its line says 2: more than the list says (line 4 a call of post_graphql_get_json, "
                    "9 a call of post_graphql_get_json, 18 a call of post_graphql_get_json)")
        # Another test module may begin there: its attribute stands in code, after the first one's brace.
        self.put(PLUGIN, PLUGIN_TEXT.replace("    }\n}\n", "    }\n} #[cfg(test)]\nmod more {\n    fn asks() {\n        super::post_graphql_get_json(\"{ more }\").unwrap();\n    }\n}\n"))
        self.assertIn(TOTAL, self.holds())

    def test_every_way_the_lines_that_begin_a_rust_test_module_are_written(self):
        # Between `#[cfg(test)]` and `mod`: another attribute, a blank line, both. The two on one line.
        # `pub mod`, `pub(crate) mod`. Each is a test module: the call in it is not read, the one after is.
        after = "\nfn after() -> Result<String, Error> {\n    post_graphql_get_json(\"{ after }\")\n}\n"
        for opening in (
                "#[cfg(test)]\n#[allow(unused)]\nmod tests {\n",
                "#[cfg(test)]\n\nmod tests {\n",
                "#[cfg(test)]\n#[allow(unused)]\n\n#[rustfmt::skip]\nmod tests {\n",
                "#[cfg(test)] mod tests {\n",
                "#[cfg(test)]\npub mod tests {\n",
                "#[cfg(test)]\npub(crate) mod tests {\n",
                "#[cfg(test)] pub(crate) mod tests {\n"):
            text = PLUGIN_TEXT.replace("#[cfg(test)]\nmod tests {\n", opening)
            self.assertNotEqual(text, PLUGIN_TEXT)
            self.put(PLUGIN, text)
            self.assertIn(TOTAL, self.holds())
            self.put(PLUGIN, text + after)
            self.broken("1 thing(s) break", PLUGIN + " holds 3 and its line says 2: more than the list says (line 4 a call of post_graphql_get_json, "
                        "9 a call of post_graphql_get_json, %d a call of post_graphql_get_json)" % (19 + opening.count("\n")))

    def test_a_brace_that_is_not_code_does_not_close_a_rust_test_module(self):
        # Braces in a raw string (a line of it is only `}`), a string, a character, a comment; a lifetime.
        module = (
            "#[cfg(test)]\n"
            "mod tests {\n"
            "    const ROWS: &str = r#\"\nquery {\n    rows { id \"}\" }\n}\n\"#;\n"
            "    const OPEN: &str = \"{ \\\" {\";\n"
            "    const PLAIN: &str = r\"\\{\";\n"
            # (A backslash escapes nothing in a raw string, so each of these two ends at its first quote;
            # a string runs on over the end of its line; an escaped character is four marks long.)
            "    const BACK: &str = r\"\\\"; const OPENS: &str = \"{\";\n"
            "    const BYTES: &[u8] = br\"}\\\"; const CLOSES: &[u8] = b\"}\";\n"
            "    const LINES: &str = \"one\n    } two\";\n"
            "    const PAIR: (char, char) = ('\\'','{');\n"
            "    // An open { in a comment, and /* one { in another kind */ too.\n"
            "    /* {\n     * {\n     */\n"
            "    /* one comment /* inside another */ { is the outer one still */\n"
            "    const QUOTE: char = '\\\"';\n"
            "    #[test]\n"
            "    fn asks<'a>(text: &'a str) {\n"
            "        assert!(text.starts_with('{') && !text.ends_with('\\'') && text != \"}\" && text != b\"{\");\n"
            "        super::post_graphql_get_json(ROWS).unwrap();\n"
            "    }\n"
            "}\n")
        after = "\nfn after() -> Result<String, Error> {\n    post_graphql_get_json(\"{ after }\")\n}\n"
        self.put(PLUGIN, ONE_CALL_LESS + "\n" + module)
        self.listed(KNOWN.replace("%s 2" % PLUGIN, "%s 1" % PLUGIN))
        self.holds()
        self.put(PLUGIN, ONE_CALL_LESS + "\n" + module + after)
        self.broken("1 thing(s) break", PLUGIN + " holds 2 and its line says 1: more than the list says (line 4 a call of post_graphql_get_json, "
                    "%d a call of post_graphql_get_json)" % (ONE_CALL_LESS.count("\n") + 1 + module.count("\n") + 3))

    def test_a_raw_c_string_in_a_rust_test_module_is_a_raw_string(self):
        # `cr"\"` is a raw string, whose backslash escapes nothing. Read as a plain one it runs on to the
        # next quote, past the module's own brace, and the `}` of a later string closes the module: the
        # call between is hidden. (The source compiles, and its test passes.)
        source = (
            "use std::ffi::CStr;\n"
            "\n"
            "pub fn post_graphql_get_json(_text: &str) -> Result<String, ()> {\n"
            "    Ok(String::new())\n"
            "}\n"
            "\n"
            "#[cfg(test)]\n"
            "mod tests {\n"
            "    use super::*;\n"
            "    const SEP: &CStr = cr\"\\\";\n"
            "    #[test]\n"
            "    fn inside() {\n"
            "        assert_eq!(SEP.to_bytes(), b\"\\\\\");\n"
            "    }\n"
            "}\n"
            "\n"
            "pub fn after() -> Result<String, ()> {\n"
            "    post_graphql_get_json(\"query { after }\")\n"
            "}\n"
            "\n"
            "pub fn tail() -> &'static str {\n"
            "    \"}\"\n"
            "}\n"
            "\n"
            "pub fn more() -> Result<String, ()> {\n"
            "    post_graphql_get_json(\"query { more }\")\n"
            "}\n")
        self.put(PLUGIN, source)
        said = self.holds("--places")
        self.assertIn(PLUGIN + ":18: a call of post_graphql_get_json\n", said)
        self.assertIn(PLUGIN + ":26: a call of post_graphql_get_json\n", said)
        # With hashes, and holding a quote and a brace: it ends at its own `"#`, and the module at its own
        # brace, so the call inside is not read (read as a plain string, the module is read as product).
        # A C string that is not raw, `c"..."`, is a string like any other: a backslash escapes there.
        self.put(PLUGIN, source.replace(
            "    const SEP: &CStr = cr\"\\\";\n",
            "    const ONE: &CStr = cr#\"a\"}\"#;\n"
            "    const TWO: &CStr = c\"{\\\"\";\n"
            "    fn asks() -> Result<String, ()> {\n"
            "        post_graphql_get_json(\"query { inside }\")\n"
            "    }\n").replace(
            "        assert_eq!(SEP.to_bytes(), b\"\\\\\");\n",
            "        assert_eq!(ONE.to_bytes(), b\"a\\\"}\");\n"
            "        assert_eq!(TWO.to_bytes(), b\"{\\\"\");\n"
            "        assert!(asks().is_ok());\n"))
        said = self.holds("--places")
        self.assertIn(PLUGIN + ":24: a call of post_graphql_get_json\n", said)
        self.assertIn(PLUGIN + ":32: a call of post_graphql_get_json\n", said)
        self.assertNotIn(PLUGIN + ":13: ", said)

    def test_words_that_only_look_like_a_rust_test_module_begin_none(self):
        declared = "pub fn post_graphql_get_json(_text: &str) -> Result<String, ()> {\n    Ok(String::new())\n}\n\n"
        # In a raw string over several lines: a crate that writes the first lines of a test module. There
        # is no test module in the file, and a `}` in a later string is no module's close. (It compiles.)
        self.put(PLUGIN, declared + (
            "/// The first lines of a test module this crate writes for a new app.\n"
            "pub const HEAD: &str = r#\"\n"
            "#[cfg(test)]\n"
            "mod tests {\n"
            "    use super::*;\n"
            "\"#;\n"
            "\n"
            "pub fn after() -> Result<String, ()> {\n"
            "    post_graphql_get_json(\"query { after }\")\n"
            "}\n"
            "\n"
            "/// Its last line.\n"
            "pub const TAIL: &str = \"}\";\n"
            "\n"
            "pub fn more() -> Result<String, ()> {\n"
            "    post_graphql_get_json(\"query { more }\")\n"
            "}\n"))
        said = self.holds("--places")
        self.assertIn(PLUGIN + ":13: a call of post_graphql_get_json\n", said)
        self.assertIn(PLUGIN + ":20: a call of post_graphql_get_json\n", said)
        # In a comment that began after code, inside a module: the module's own `}` is no test module's.
        self.put(PLUGIN, declared + (
            "pub mod shop {\n"
            "    use super::*;\n"
            "\n"
            "    pub fn first() {} /* A test module of an app begins so:\n"
            "    #[cfg(test)]\n"
            "    mod tests {\n"
            "        use super::*;\n"
            "    and it ends with a brace. */\n"
            "\n"
            "    pub fn after() -> Result<String, ()> {\n"
            "        post_graphql_get_json(\"query { after }\")\n"
            "    }\n"
            "}\n"
            "\n"
            "pub fn more() -> Result<String, ()> {\n"
            "    post_graphql_get_json(\"query { more }\")\n"
            "}\n"))
        said = self.holds("--places")
        self.assertIn(PLUGIN + ":15: a call of post_graphql_get_json\n", said)
        self.assertIn(PLUGIN + ":20: a call of post_graphql_get_json\n", said)
        # The attribute in code and the `mod` line in a comment: the attribute is over the `use`, there
        # is no test module, and what follows is read.
        self.put(PLUGIN, declared + (
            "pub mod shop {\n"
            "    #[cfg(test)]\n"
            "    #[allow(unused_imports)] /* the module it stood over began so, by [1]\n"
            "    mod tests {\n"
            "    */\n"
            "    use super::*;\n"
            "\n"
            "    pub fn after() -> Result<String, ()> {\n"
            "        super::post_graphql_get_json(\"query { after }\")\n"
            "    }\n"
            "}\n"
            "\n"
            "pub fn more() -> Result<String, ()> {\n"
            "    post_graphql_get_json(\"query { more }\")\n"
            "}\n"))
        said = self.holds("--places")
        self.assertIn(PLUGIN + ":13: a call of post_graphql_get_json\n", said)
        self.assertIn(PLUGIN + ":18: a call of post_graphql_get_json\n", said)
        # Both on one line, in a comment that began after code: the one line is no test module either.
        self.put(PLUGIN, declared + (
            "pub mod shop {\n"
            "    pub fn first() {} /* One line begins a test module, as some write it:\n"
            "    #[cfg(test)] mod tests {\n"
            "    and no more of it is here. */\n"
            "\n"
            "    pub fn after() -> Result<String, ()> {\n"
            "        super::post_graphql_get_json(\"query { after }\")\n"
            "    }\n"
            "}\n"
            "\n"
            "pub fn more() -> Result<String, ()> {\n"
            "    post_graphql_get_json(\"query { more }\")\n"
            "}\n"))
        said = self.holds("--places")
        self.assertIn(PLUGIN + ":11: a call of post_graphql_get_json\n", said)
        self.assertIn(PLUGIN + ":16: a call of post_graphql_get_json\n", said)
        # In a plain string over several lines, inside a module: a string is one from the line it opens
        # on to the line it closes on, so the two lines in it are no code.
        self.put(PLUGIN, declared + (
            "pub mod shop {\n"
            "    pub const HEAD: &str = \"\n"
            "#[cfg(test)]\n"
            "mod tests {\n"
            "\";\n"
            "\n"
            "    pub fn after() -> Result<String, ()> {\n"
            "        super::post_graphql_get_json(\"query { after }\")\n"
            "    }\n"
            "}\n"
            "\n"
            "pub fn more() -> Result<String, ()> {\n"
            "    post_graphql_get_json(\"query { more }\")\n"
            "}\n"))
        said = self.holds("--places")
        self.assertIn(PLUGIN + ":12: a call of post_graphql_get_json\n", said)
        self.assertIn(PLUGIN + ":17: a call of post_graphql_get_json\n", said)

    def test_a_rust_test_module_whose_braces_never_close_hides_nothing(self):
        # The text ends inside the module: nothing of it is left out, and its call is counted as product.
        cut = PLUGIN_TEXT[:-len("}\n")]
        self.assertEqual(cut + "}\n", PLUGIN_TEXT)
        self.put(PLUGIN, cut)
        self.broken("1 thing(s) break", PLUGIN + " holds 3 and its line says 2: more than the list says (line 4 a call of post_graphql_get_json, "
                    "9 a call of post_graphql_get_json, 16 a call of post_graphql_get_json)")

    # -- the helpers

    def test_the_callers_of_a_helper_are_counted(self):
        self.put("packages/user/Shop/ui/src/asks.ts", (
            "import { postGraphQLGetJson } from \"@psibase/common-lib\";\n"
            "import { adminGraphql } from \"@/lib/admin-graphql\";\n"
            "import { shopAddress } from \"./addresses\";\n"
            "export const a = () => postGraphQLGetJson<{ data: { a: string } }>(shopAddress, \"{ a }\");\n"
            "export const b = () => adminGraphql<{\n    b: { c: string } | null;\n}>(\"{ b { c } }\");\n"
            "export const c = (s: Supervisor) => s.queryOwnService(\"{ c }\");\n"
            "export const d = () => keysOnChain(block, adminGraphql);\n"))
        self.broken(
            "1 thing(s) break",
            "packages/user/Shop/ui/src/asks.ts is not on the list and holds 3: a file that is not listed has none "
            "(line 4 a call of postGraphQLGetJson, 5 a call of adminGraphql, 8 a call of queryOwnService)")

    def test_every_helper_the_check_knows_is_counted_where_it_is_called(self):
        everywhere = [name for name, where, _ in check.PAGE_HELPERS if where == check.ANY]
        self.assertEqual(everywhere, [
            "postGraphQL", "postGraphQLGetJson", "queryOwnService", "useGraphQLQuery", "useGraphQLPagedQuery",
            "graphqlAuth", "askPicture", "adminGraphql", "adminPostGraphQL"])
        self.assertEqual(len(check.PAGE_HELPERS), 12)
        # A call of each, one a line, in a source that imports none of them by a name the check looks for.
        self.put("packages/user/Shop/ui/src/asks.ts", "".join("export const a%d = () => %s(\"{ a }\");\n" % (n, name) for n, name in enumerate(everywhere)))
        self.broken(
            "1 thing(s) break",
            "packages/user/Shop/ui/src/asks.ts is not on the list and holds 9: a file that is not listed has none (line %s)" % ", ".join(
                "%d a call of %s" % (n + 1, name) for n, name in enumerate(everywhere)))
        os.remove(os.path.join(self.tree, "packages/user/Shop/ui/src/asks.ts"))
        # The two of one file each, and the one known by its module: the other three of the twelve.
        own = "const %s = async (service, query) => send(service, query);\nexport const a = () => %s(\"shop\", \"{ a }\");\nexport const b = () => %s(\"shop\", \"{ b }\");\n"
        self.put("packages/user/CommonApi/common/default-pages/page.js", own % (("graphql",) * 3))
        self.put("packages/user/Home/ui/src/roles-hooks.ts", own % (("asked",) * 3))
        self.put("packages/user/Shop/ui/src/page.js", own % (("graphql",) * 3))
        self.put("packages/user/Shop/ui/src/more.ts", "import { graphql } from \"@shared/lib/graphql\";\nexport const c = () => graphql(\"{ c }\");\n")
        said = self.broken(
            "3 thing(s) break",
            "packages/user/CommonApi/common/default-pages/page.js is not on the list and holds 2: a file that is not listed has none (line 2 a call of graphql, 3 a call of graphql)",
            "packages/user/Home/ui/src/roles-hooks.ts is not on the list and holds 2: a file that is not listed has none (line 2 a call of asked, 3 a call of asked)",
            "packages/user/Shop/ui/src/more.ts is not on the list and holds 1: a file that is not listed has none (line 2 a call of graphql)")
        self.assertNotIn("Shop/ui/src/page.js", said)

    def test_a_call_with_type_arguments_is_a_call(self):
        self.put("packages/user/Shop/ui/src/asks.ts", (
            "export const a = () => postGraphQLGetJson<Row[]>(url, \"{ a }\");\n"
            "export const b = () => postGraphQLGetJson<Map<string, Row[]>>(url, \"{ b }\");\n"
            "export const c = () => adminGraphql<{\n    c: Array<{ d: string }> | null;\n}>(\"{ c { d } }\");\n"
            "export const d = () => useGraphQLQuery <Row> (url, \"{ d }\");\n"
            # However deep, and with the type of a function or a string among them.
            "export const e = () => postGraphQL<Record<string, Array<Map<string, number>>>>(url, \"{ e }\");\n"
            "export const f = () => askPicture<{ f: (x: number) => void }>(\"{ f }\");\n"
            "export const g = () => queryOwnService<\"a>b\" | 'c<d'>(\"{ g }\");\n"))
        self.broken("packages/user/Shop/ui/src/asks.ts is not on the list and holds 7: a file that is not listed has none "
                    "(line 1 a call of postGraphQLGetJson, 2 a call of postGraphQLGetJson, 3 a call of adminGraphql, 6 a call of useGraphQLQuery, "
                    "7 a call of postGraphQL, 8 a call of askPicture, 9 a call of queryOwnService)")
        # No call: the name compared, with a call of something else further on; type arguments and no call after.
        self.put("packages/user/Shop/ui/src/asks.ts", (
            "export const a = (postGraphQL: number) => postGraphQL < limit && other > (limit);\n"
            "export const b = (askPicture: number) => askPicture < limit || other > (limit);\n"
            "export type C = typeof postGraphQLGetJson<Row>;\n"
            "export const d = postGraphQL<Row>;\n"))
        self.assertIn(TOTAL, self.holds())

    def test_a_helper_being_declared_is_not_a_call_of_it(self):
        self.put("packages/user/Shop/ui/src/lib.ts", (
            "export async function postGraphQL(url: string, text: string) {\n    return send(url, text);\n}\n"
            "export async function postGraphQLGetJson<T>(url: string, text: string): Promise<T> {\n"
            "    return (await postGraphQL(url, text)).json();\n}\n"
            "class Supervisor {\n    public queryOwnService(query: string) {}\n}\n"
            "class Client {\n"
            "    private postGraphQL(url: string) {}\n"
            "    protected postGraphQLGetJson(url: string) {}\n"
            "    static queryOwnService(query: string) {}\n"
            "    async askPicture(query: string) {}\n"
            "    get graphqlAuth() {\n        return this.auth;\n    }\n"
            "    set adminGraphql(value: string) {}\n"
            "}\n"
            "declare function adminPostGraphQL(url: string): void;\n"))
        self.broken("packages/user/Shop/ui/src/lib.ts is not on the list and holds 1: a file that is not listed has none (line 5 a call of postGraphQL)")
        # A longer word that ends as a declaring word does declares nothing: the call after it is one.
        self.put("packages/user/Shop/ui/src/lib.ts", (
            "const kept = widget\npostGraphQL(url, \"{ a }\")\n"
            "const more = offset\nqueryOwnService(\"{ b }\")\n"
            "const last = $get\naskPicture(\"{ c }\")\n"))
        self.broken("packages/user/Shop/ui/src/lib.ts is not on the list and holds 3: a file that is not listed has none "
                    "(line 2 a call of postGraphQL, 4 a call of queryOwnService, 6 a call of askPicture)")
        self.put("packages/user/Shop/ui/src/lib.ts", "export {};\n")
        # In a plugin the sender's own declaration is no call of it, whatever stands before `fn`.
        self.put("packages/user/Cart/plugin/src/lib.rs", (
            "impl Api for Http {\n"
            "    fn post_graphql_get_json(text: String) -> Result<String, Error> {\n        send(text)\n    }\n}\n"
            "pub fn  post_graphql_get_json(text: String) -> Result<String, Error> {\n    send(text)\n}\n"))
        self.assertIn(TOTAL, self.holds())

    def test_a_helper_of_a_common_name_is_counted_where_it_is_imported_and_nowhere_else(self):
        # Not the helper: a function of the file's own, a member of another thing, a word of a string.
        self.put("packages/user/Shop/ui/src/own.ts", (
            "const graphql = (text: string) => text.trim();\n"
            "export const a = graphql(\"{ a }\");\n"
            "export const b = plugin.authorized.graphql(\"{ b }\");\n"
            "export const c = call(\"a graphql query\");\n"))
        self.assertIn(TOTAL, self.holds())
        self.put("packages/user/Shop/ui/src/own.ts", (
            "import {\n    type GraphQLUrlOptions,\n    graphql,\n} from \"../../../shared-ui/lib/graphql\";\n"
            "export const a = graphql(\"{ a }\");\n"
            "export const b = plugin.authorized.graphql(\"{ b }\");\n"))
        self.broken("packages/user/Shop/ui/src/own.ts is not on the list and holds 1: a file that is not listed has none (line 5 a call of graphql)")

    def test_the_graphql_helper_is_known_by_the_name_of_its_module_file(self):
        # However the source reaches the file named `graphql`: beside it, with the ending, after a default import.
        for n, imported in enumerate((
                "import { graphql } from \"./graphql\";\n",
                "import { graphql } from \"@shared/lib/graphql.ts\";\n",
                "import helpers, { type GraphQLUrlOptions, graphql } from \"../lib/graphql.js\";\n")):
            self.put("packages/user/Shop/ui/src/by%d.ts" % n, imported + "export const a = () => graphql(\"{ a }\");\n")
        self.broken("3 thing(s) break", *[
            "packages/user/Shop/ui/src/by%d.ts is not on the list and holds 1: a file that is not listed has none (line 2 a call of graphql)" % n
            for n in range(3)])
        # Not that file: the package of the name, a module whose name only ends so, another name from it.
        for n, imported in enumerate((
                "import { graphql } from \"graphql\";\n",
                "import { graphql } from \"@/lib/admin-graphql\";\n",
                "import { type GraphQLUrlOptions } from \"./graphql\";\nconst graphql = (text: string) => text.trim();\n")):
            self.put("packages/user/Shop/ui/src/by%d.ts" % n, imported + "export const a = () => graphql(\"{ a }\");\n")
        self.assertIn(TOTAL, self.holds())

    def test_every_ending_of_a_page_source_is_read(self):
        for ending in ("ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts"):
            self.assertEqual(check.kind_of("packages/user/Shop/ui/src/asks." + ending), (check.PAGES, "a page"), ending)
            self.put("packages/user/Shop/ui/src/asks." + ending, ONE_MORE_FETCH)
        # Not a page source the check can read: other languages, and what only looks like an ending.
        for ending in ("vue", "svelte", "html", "json", "md", "tsx.txt", "ts~"):
            self.assertIsNone(check.kind_of("packages/user/Shop/ui/src/asks." + ending), ending)
            self.put("packages/user/Shop/ui/src/asks." + ending, ONE_MORE_FETCH)
        said = self.broken("8 thing(s) break")
        self.assertIn("TOTAL 13: pages that ask /graphql themselves 10 (the address 9, calls of helpers 1);", said)

    def test_a_helper_of_one_file_is_counted_in_that_file_alone(self):
        asks = "const asked = async (service, query) => send(service, query);\nexport const a = () => asked(\"shop\", \"{ a }\");\n"
        self.put("packages/user/Shop/ui/src/roles-hooks.ts", asks)
        self.assertIn(TOTAL, self.holds())
        self.put("packages/user/Home/ui/src/roles-hooks.ts", asks)
        self.broken("packages/user/Home/ui/src/roles-hooks.ts is not on the list and holds 1: a file that is not listed has none (line 2 a call of asked)")

    def test_a_helper_the_check_does_not_know_fails_where_it_spells_the_address(self):
        # It posts to /graphql for its callers: a new place in its own file, whatever it is called.
        self.put("packages/shared-ui/lib/chain-ask.ts", (
            "export const chainAsk = async (service: string, text: string) =>\n"
            "    (await fetch(`${siblingUrl(null, service)}/graphql`, { method: \"POST\", body: text })).json();\n"))
        self.put("packages/user/Shop/ui/src/uses.ts", "import { chainAsk } from \"@shared/lib/chain-ask\";\nexport const a = () => chainAsk(\"shop\", \"{ a }\");\n")
        said = self.broken("1 thing(s) break", "packages/shared-ui/lib/chain-ask.ts is not on the list and holds 1: a file that is not listed has none (line 2 the address)")
        self.assertNotIn("uses.ts", said)

    def test_a_helper_that_is_handed_its_address_fails_at_the_caller_that_spells_it(self):
        self.put("packages/shared-ui/lib/send-text.ts", (
            "export const sendText = async (address: string, text: string) =>\n"
            "    (await fetch(address, { method: \"POST\", headers: { \"Content-Type\": \"application/graphql\" }, body: text })).json();\n"))
        self.put("packages/user/Shop/ui/src/uses.ts", "export const a = () => sendText(siblingUrl(null, \"shop\", \"/graphql\"), \"{ a }\");\n")
        said = self.broken("1 thing(s) break", "packages/user/Shop/ui/src/uses.ts is not on the list and holds 1: a file that is not listed has none (line 1 the address)")
        self.assertNotIn("send-text.ts", said)

    # -- the groups

    def test_a_client_plugin_that_reads_through_the_host_has_none_and_one_that_posts_fails(self):
        self.assertNotIn("client-plugin", self.holds())
        self.put(CLIENT, CLIENT_TEXT + (
            "\npub async fn other(host_name: &str) -> Result<Vec<u8>> {\n"
            "    host::outside(host_name, host::OutsideRequest {\n"
            "        method: \"POST\".to_string(),\n"
            "        path: \"/graphql\".to_string(),\n"
            "        content_type: \"application/graphql\".to_string(),\n"
            "        body: b\"query { chainId }\".to_vec(),\n"
            "    }).await\n}\n"))
        said = self.broken(CLIENT + " is not on the list and holds 1: a file that is not listed has none (line 10 the address)")
        self.assertIn("  packages/user/Shop (a client plugin)\n    client-plugin/src/lib.rs", said)

    def test_a_folder_whose_name_ends_as_a_client_plugins_does_is_one(self):
        # Read through the host: none. Posted by the plugin itself: counted, as a client plugin's.
        self.put("rust/shop-client-plugin/src/lib.rs", CLIENT_TEXT)
        self.put("rust/shop-cli-view/src/lib.rs", CLIENT_TEXT)
        # Not such a name: it does not END so, or it is no folder's name.
        self.put("rust/shop-client-plugin-notes/src/lib.rs", POSTS)
        self.put("rust/shopclient-pluginx/src/shop-client-plugin.rs", POSTS)
        self.assertIn(TOTAL, self.holds())
        self.put("rust/shop-client-plugin/src/lib.rs", CLIENT_TEXT + POSTS)
        self.put("rust/shop-cli-view/src/lib.rs", POSTS)
        # (A folder named `plugin` inside one is the client plugin's still, not an old plugin.)
        self.put("apps/shop-client-plugin/plugin/src/lib.rs", "fn a() -> Result<String, Error> {\n    post_graphql_get_json(\"{ a }\")\n}\n")
        said = self.broken(
            "3 thing(s) break",
            "rust/shop-client-plugin/src/lib.rs is not on the list and holds 1: a file that is not listed has none (line 7 the address)",
            "rust/shop-cli-view/src/lib.rs is not on the list and holds 1: a file that is not listed has none (line 2 the address)",
            "apps/shop-client-plugin/plugin/src/lib.rs is not on the list and holds 1: a file that is not listed has none (line 2 a call of post_graphql_get_json)")
        for owner in ("rust/shop-client-plugin", "rust/shop-cli-view", "apps/shop-client-plugin"):
            self.assertIn("  %s (a client plugin)\n" % owner, said)
        self.assertNotIn("shop-client-plugin (an old plugin)", said)

    def test_a_host_door_is_a_group_of_its_own(self):
        said = self.holds()
        pages, plugins, doors = (said.index("== %s ==" % check.TITLE[group]) for group in check.GROUPS)
        self.assertTrue(pages < said.index("ui/src/main.ts") < plugins < said.index("plugin/src/lib.rs") < doors < said.index("src/node.rs"), said)
        # The page host's door is known by its file; the file beside it is a page source.
        self.put("packages/user/Supervisor/ui/src/host/deps.ts", "const res = await fetch(env.sibling(app, to?.path ?? \"/graphql\"), init);\n")
        self.put("packages/user/Supervisor/ui/src/host/frame.ts", "const answer = await fetch(siblingUrl(null, service, \"/graphql\"), init);\n")
        self.put("rust/psicl/src/driver.rs", "fn target() -> &'static str {\n    \"/graphql\"\n}\n")
        self.listed(KNOWN + "packages/user/Supervisor/ui/src/host/deps.ts 1\npackages/user/Supervisor/ui/src/host/frame.ts 1\n")
        said = self.broken("1 thing(s) break", "rust/psicl/src/driver.rs is not on the list and holds 1: a file that is not listed has none (line 2 the address)")
        self.assertIn("TOTAL 8: pages that ask /graphql themselves 3 (the address 2, calls of helpers 1); plugins that send GraphQL text 2; a host's door for a plugin's read 3", said)
        self.assertEqual(check.kind_of("packages/user/Supervisor/ui/src/host/deps.ts"), (check.DOORS, "a host"))
        self.assertEqual(check.kind_of("packages/user/Supervisor/ui/src/host/frame.ts"), (check.PAGES, "a page"))

    # -- a tree laid out otherwise: the switches

    def test_with_no_switch_only_the_built_in_folders_are_read(self):
        self.assertEqual(check.PAGE_ROOTS, ("packages/", "examples/", "package-templates/"))
        self.assertEqual(check.NOTHING_MORE, check.Also((), (), ()))
        for page in ("packages/user/Shop/ui/src/a.ts", "examples/todo/ui/a.ts", "package-templates/basic-01/ui/src/a.ts"):
            self.assertEqual(check.kind_of(page), (check.PAGES, "a page"), page)
        # Pages of another layout and a client plugin under another name: none is read.
        for elsewhere in ("home/ui/src/main.ts", "ui/main.ts", "src/app.tsx", "pwa/sw.js", "main.js"):
            self.put(elsewhere, ONE_MORE_FETCH)
            self.assertIsNone(check.kind_of(elsewhere), elsewhere)
        self.put("rust/client/src/lib.rs", POSTS)
        self.assertIsNone(check.kind_of("rust/client/src/lib.rs"))
        # A folder named `site` is not among what is never read: here it holds sources.
        self.assertEqual(check.kind_of("packages/user/Shop/ui/site/main.js"), (check.PAGES, "a page"))
        said = self.holds()
        self.assertIn(TOTAL, said)
        # (Nothing is said of a switch where none was given.)
        self.assertEqual(said.split("\n")[:2], ["direct GraphQL use, read from every file under it but hidden folders and build folders (not the top of a git checkout)", ""])
        self.assertNotIn("also ", said)

    def test_pages_names_a_folder_read_as_page_sources(self):
        for page in ("home/ui/src/main.ts", "fuel/ui/src/main.ts"):
            self.put(page, ONE_MORE_FETCH)
        # Still not read there: a test, what was fetched, what is no page source, a folder whose name only begins so.
        for not_read in ("home/ui/src/main.test.ts", "home/ui/node_modules/lib/index.js", "home/ui/e2e/walk.mjs", "home/uix/src/main.ts"):
            self.put(not_read, ONE_MORE_FETCH)
        self.put("home/ui/service/src/lib.rs", POSTS)
        said = self.broken(
            "1 thing(s) break",
            "home/ui/src/main.ts is not on the list and holds 1: a file that is not listed has none (line 2 the address)",
            more=["--pages", "home/ui"])
        self.assertIn("\n  also read as page sources: home/ui\n\n", said)
        self.assertIn("  home/ui (a page)\n    src/main.ts ", said)
        self.assertIn("TOTAL 6: pages that ask /graphql themselves 3 (the address 2, calls of helpers 1); plugins that send GraphQL text 2;", said)
        # Given twice, and spelled as a shell may leave it.
        said = self.broken(
            "2 thing(s) break", "fuel/ui/src/main.ts is not on the list and holds 1", "home/ui/src/main.ts is not on the list and holds 1",
            more=["--pages", "home/ui", "--pages", "./fuel/ui/"])
        self.assertIn("\n  also read as page sources: home/ui, fuel/ui\n\n", said)

    def test_pages_dot_is_the_whole_tree(self):
        pages = ("main.js", "ui/main.ts", "src/app.tsx", "client/a.mjs", "pwa/sw.js", "shared/lib.ts")
        for page in pages:
            self.put(page, ONE_MORE_FETCH)
        for not_read in ("node_modules/lib/index.js", "dist/main.js", "e2e/walk.mjs", "ui/main.test.ts", "ui/env.d.ts"):
            self.put(not_read, ONE_MORE_FETCH)
        said = self.broken("6 thing(s) break", *["\n  %s is not on the list and holds 1: " % page for page in pages], more=["--pages", "."])
        self.assertIn("\n  also read as page sources: . (the whole tree)\n\n", said)
        # A file at the top of the tree is shown by its whole name.
        self.assertIn("  . (a page)\n    main.js ", said)
        # What is a plugin or a host's door stays one.
        self.assertIn("TOTAL 11: pages that ask /graphql themselves 8 (the address 7, calls of helpers 1); plugins that send GraphQL text 2; a host's door for a plugin's read 1", said)

    def test_built_names_one_more_folder_that_is_never_read(self):
        bundle = "packages/user/Shop/ui/site/bundle.js"
        kept = "packages/user/Shop/plugin/out/lib.rs"
        self.put(bundle, ONE_MORE_FETCH)
        self.put(kept, "fn a() -> Result<String, Error> {\n    post_graphql_get_json(\"{ a }\")\n}\n")
        # With no switch both are sources like any other.
        self.broken("2 thing(s) break", bundle + " is not on the list and holds 1", kept + " is not on the list and holds 1")
        said = self.broken("1 thing(s) break", kept + " is not on the list and holds 1", more=["--built", "site"])
        self.assertIn("\n  also never read: a folder named site\n\n", said)
        self.assertNotIn("bundle.js", said)
        said = self.holds("--built", "site", "--built", "out")
        self.assertIn(TOTAL, said)
        self.assertIn("\n  also never read: a folder named site or out\n\n", said)

    def test_client_plugins_names_a_folder_read_as_a_client_plugin(self):
        self.put("rust/client/src/lib.rs", CLIENT_TEXT + POSTS)
        self.put("rust/clients/src/lib.rs", POSTS)
        self.put("rust/view/plugin/src/lib.rs", "fn a() -> Result<String, Error> {\n    post_graphql_get_json(\"{ a }\")\n}\n")
        # With no switch: the first two are read as nothing, the third as an old plugin.
        said = self.broken("1 thing(s) break", "rust/view/plugin/src/lib.rs is not on the list and holds 1")
        self.assertIn("  rust/view (an old plugin)\n", said)
        said = self.broken(
            "2 thing(s) break",
            "rust/client/src/lib.rs is not on the list and holds 1: a file that is not listed has none (line 7 the address)",
            "rust/view/plugin/src/lib.rs is not on the list and holds 1",
            more=["--client-plugins", "rust/client"])
        self.assertIn("\n  also read as client plugins: rust/client\n\n", said)
        self.assertIn("  rust/client (a client plugin)\n", said)
        self.assertNotIn("rust/clients", said)
        # Given twice: the second folder's sources are a client plugin's now, its `plugin` folder and all.
        said = self.broken("2 thing(s) break", more=["--client-plugins", "rust/client", "--client-plugins", "rust/view"])
        self.assertIn("\n  also read as client plugins: rust/client, rust/view\n\n", said)
        self.assertIn("  rust/view (a client plugin)\n", said)
        self.assertNotIn("rust/view (an old plugin)", said)

    def test_a_list_written_with_switches_says_them_and_holds_with_them(self):
        self.put("main.js", ONE_MORE_FETCH)
        self.put("site/bundle.js", ONE_MORE_FETCH)
        self.put("rust/client/src/lib.rs", POSTS)
        made = os.path.join(self.folder, "made.txt")
        switches = ["--pages", ".", "--built", "site", "--client-plugins", "rust/client"]
        status, said = self.run_check("--write-known", made, *switches, known=False)
        self.assertEqual(status, 0, said)
        with open(made, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("\n# Read with --pages . --built site --client-plugins rust/client: a tree is held to this list with the same switches.\n", text)
        self.assertEqual([line for line in text.split("\n") if line and not line.startswith("#")], [
            "main.js 1", "%s 1" % PAGE, "%s 1" % CALLER, "%s 2" % PLUGIN, "rust/client/src/lib.rs 1", "%s 1" % DOOR])
        status, said = self.run_check("--known", made, *switches, known=False)
        self.assertEqual(status, 0, said)
        # Without the switches the list names files the check does not read.
        status, said = self.run_check("--known", made, known=False)
        self.assertEqual(status, 1, said)
        self.assertIn("2 thing(s) break", said)
        self.assertIn("main.js is on the list, and the check does not read such a file: delete its line", said)
        self.assertIn("rust/client/src/lib.rs is on the list, and the check does not read such a file: delete its line", said)

    def test_a_switch_that_names_no_folder_of_the_tree_is_2(self):
        def status(*arguments):
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                return check.main([self.tree, "--known", self.known] + list(arguments))
        self.put("home/ui/src/main.ts", "export {};\n")
        self.assertEqual(status("--pages", "home/ui", "--client-plugins", "home", "--built", "no-folder-has-this-name"), 0)
        for not_read in (
                ["--pages", "home/nowhere"], ["--pages", os.path.join(self.tree, "home", "ui")], ["--pages", "../tree/home/ui"],
                ["--pages", "home/ui/src/main.ts"], ["--pages", ""], ["--pages"],
                ["--client-plugins", "rust/nowhere"], ["--client-plugins", ""], ["--client-plugins"],
                ["--built", "ui/site"], ["--built", ".."], ["--built", ""], ["--built"]):
            self.assertEqual(status(*not_read), 2, not_read)
        # A path that leaves the tree, and one given from the top of the file system, are no folder of
        # the tree: said so, and not taken for a folder of it that is spelled otherwise.
        for given in ("../tree/home/ui", "home/../home/ui", os.path.join(self.tree, "home", "ui")):
            exit_status, said = self.run_check("--pages", given)
            self.assertEqual(exit_status, 2, said)
            self.assertIn("`%s` is not a folder of the tree, by its path from the top of %s\n" % (given, self.tree), said)

    def test_a_folder_under_which_nothing_would_be_read_is_2_and_says_why(self):
        def refused(*arguments):
            status, said = self.run_check(*arguments)
            self.assertEqual(status, 2, said)
            self.assertNotIn("RESULT", said)
            return said

        nothing = "`%s` is a folder under which nothing would be read: "
        self.put("home/ui/src/main.ts", ONE_MORE_FETCH)
        self.put("rust/client/src/lib.rs", POSTS)
        # Given as the folders are spelled, both are read.
        self.broken("2 thing(s) break", "home/ui/src/main.ts is not on the list and holds 1", "rust/client/src/lib.rs is not on the list and holds 1",
                    more=["--pages", "home/ui", "--client-plugins", "rust/client"])
        # IN ANOTHER LETTER CASE. A file system that does not tell letter case finds the folder, and no
        # path of the tree begins so. (One that does tell finds no such folder, which is 2 as well.)
        for switch, given, part, own in (("--pages", "Home/ui", "Home", "home"), ("--pages", "home/UI/", "UI", "ui"), ("--client-plugins", "RUST/client", "RUST", "rust")):
            said = refused(switch, given)
            if os.path.isdir(os.path.join(self.tree, *given.split("/"))):
                self.assertIn((nothing + "`%s` is not how the folder is spelled (it is `%s`), and files are read by their paths") % (given, part, own), said)
            else:
                self.assertIn("`%s` is not a folder of the tree" % given, said)
        # A LINK to a folder of the tree, and a folder reached through one.
        os.symlink(os.path.join(self.tree, "home"), os.path.join(self.tree, "linked"))
        os.symlink(os.path.join(self.tree, "rust", "client"), os.path.join(self.tree, "rust", "other"))
        for switch, given, part in (("--pages", "linked", "linked"), ("--pages", "linked/ui", "linked"), ("--client-plugins", "rust/other", "other")):
            self.assertIn((nothing + "`%s` is a link, and no file is read through a link") % (given, part), refused(switch, given))
        # A NAME THAT IS NEVER READ: the folder itself, or one above it.
        self.put("pkg/ui/src/main.ts", ONE_MORE_FETCH)
        self.put("home/ui/test/main.ts", ONE_MORE_FETCH)
        self.put("rust/target/client/src/lib.rs", POSTS)
        for switch, given, name in (("--pages", "pkg/ui", "pkg"), ("--pages", "pkg", "pkg"), ("--pages", "home/ui/test", "test"), ("--client-plugins", "rust/target/client", "target")):
            self.assertIn((nothing + "a folder named `%s` is never read") % (given, name), refused(switch, given))
        # A name given with --built is one: until it is given the folder is read.
        self.put("home/site/main.js", ONE_MORE_FETCH)
        self.broken("1 thing(s) break", "home/site/main.js is not on the list and holds 1", more=["--pages", "home/site"])
        self.assertIn((nothing + "a folder named `site` is never read") % "home/site", refused("--pages", "home/site", "--built", "site"))
        self.put("rust/out/client/src/lib.rs", POSTS)
        self.broken("1 thing(s) break", "rust/out/client/src/lib.rs is not on the list and holds 1", more=["--client-plugins", "rust/out/client"])
        self.assertIn((nothing + "a folder named `out` is never read") % "rust/out/client", refused("--client-plugins", "rust/out/client", "--built", "out"))
        # Where the tree is no git checkout: a hidden folder and a build folder, which are not entered.
        self.put(".tools/ui/main.ts", ONE_MORE_FETCH)
        self.put("out/CMakeCache.txt", "")
        self.put("out/ui/main.ts", ONE_MORE_FETCH)
        for given, part in ((".tools/ui", ".tools"), ("out/ui", "out"), ("out", "out")):
            self.assertIn((nothing + "`%s` is a hidden folder or a build folder, and the tree is no git checkout") % (given, part), refused("--pages", given))

    # -- only shrink

    def test_a_base_refuses_a_new_line_and_a_raised_one(self):
        older = os.path.join(self.folder, "older.txt")
        self.listed("%s 1\n%s 1\n%s 1\n" % (PAGE, PLUGIN, DOOR), older)
        said = self.broken(
            "2 thing(s) break",
            CALLER + " was added to the list: it is not in the base's list, and the list only shrinks",
            PLUGIN + " went from 1 to 2 on the list: higher than in the base's list, and the list only shrinks",
            more=["--base", older])
        # The words over the sentences say what was found: the base is what broke, and no ceiling was asked.
        self.assertIn("\nonly shrink: %s; NOT WITHIN THE BASE GIVEN (below)\n" % self.no_ceiling(), said)

    def test_a_base_passes_the_same_list_and_a_shorter_one(self):
        older = os.path.join(self.folder, "older.txt")
        self.listed(KNOWN.replace("%s 2" % PLUGIN, "%s 5" % PLUGIN) + "packages/user/Cart/ui/src/main.ts 3\n", older)
        status, said = self.run_check("--base", older)
        self.assertEqual(status, 0, said)
        self.assertIn("only shrink: %s; within the base given" % self.no_ceiling(), said)

    def test_a_list_over_the_ceiling_fails(self):
        found = {PAGE: [(4, "the address")], CALLER: [(3, "a call of graphql")]}
        known = {PAGE: 1, CALLER: 1}
        self.assertEqual(check.judge(found, known, {check.PAGES: 2, check.PLUGINS: 0, check.DOORS: 0}), [])
        self.assertEqual(
            check.judge(found, known, {check.PAGES: 1, check.PLUGINS: 0, check.DOORS: 0}),
            ["the list totals 2 of pages that ask /graphql themselves: more than the check's CEILING of 1, and the list only shrinks"])
        self.assertEqual(
            check.judge(found, known, {check.PAGES: 3, check.PLUGINS: 0, check.DOORS: 0}),
            ["the list totals 2 of pages that ask /graphql themselves: fewer than the check's CEILING of 3: lower CEILING to 2 in the same change"])

    def test_the_ceiling_is_of_the_list_beside_the_check_and_of_no_other(self):
        # The list beside the check is this tree's, and the ceiling its totals: both made small here.
        self.own_list_is(self.known, {check.PAGES: 2, check.PLUGINS: 2, check.DOORS: 1})
        status, said = self.run_check(known=False)
        self.assertEqual(status, 0, said)
        self.assertIn("only shrink: within the check's CEILING; NOT CHECKED AGAINST A BASE (no --base)", said)
        check.CEILING = {check.PAGES: 1, check.PLUGINS: 2, check.DOORS: 1}
        status, said = self.run_check(known=False)
        self.assertEqual(status, 1, said)
        self.assertIn("1 thing(s) break", said)
        self.assertIn("the list totals 2 of pages that ask /graphql themselves: more than the check's CEILING of 1, and the list only shrinks", said)
        # The words over the sentences say so too, and say "within" only where the ceiling holds.
        self.assertIn("\nonly shrink: NOT THE CHECK'S CEILING (below); NOT CHECKED AGAINST A BASE (no --base)\n", said)
        self.assertNotIn("within the check's CEILING", said)
        # Named with --known it is the same list still.
        status, said = self.run_check()
        self.assertEqual(status, 1, said)
        self.assertIn("more than the check's CEILING of 1", said)
        # Another list, of another tree: the same lines in another file have no ceiling here.
        other = os.path.join(self.folder, "other.txt")
        self.listed(KNOWN, other)
        status, said = self.run_check("--known", other, known=False)
        self.assertEqual(status, 0, said)
        self.assertIn("only shrink: %s; NOT CHECKED AGAINST A BASE (no --base)" % self.no_ceiling(), said)
        # The words name the list the check looked for, the one beside it: not the one it was given.
        self.assertEqual(check.OWN_LIST, self.known)
        self.assertIn("NO CEILING (it is of the check's own list, %s, and --known gave another)" % self.known, said)
        self.assertNotIn(other + ",", said)
        # The own list given in another letter case, where the file system finds it so: the check knows
        # its list by the path, so this too has no ceiling, and the words show the two names.
        shouted = os.path.join(self.folder, "KNOWN.TXT")
        if os.path.exists(shouted):
            status, said = self.run_check("--known", shouted, known=False)
            self.assertEqual(status, 0, said)
            self.assertIn("only shrink: NO CEILING (it is of the check's own list, %s, and --known gave another)" % self.known, said)

    def test_a_list_under_the_ceiling_fails_until_the_ceiling_is_lowered(self):
        self.own_list_is(self.known, {check.PAGES: 2, check.PLUGINS: 2, check.DOORS: 1})
        self.assertEqual(self.run_check(known=False)[0], 0)
        # A place goes, and its line with it: the list totals fewer than the ceiling says.
        without = KNOWN.replace("%s 1\n" % PAGE, "")
        self.put(PAGE, "export const names = () => [];\n")
        self.listed(without)
        status, said = self.run_check(known=False)
        self.assertEqual(status, 1, said)
        self.assertIn("1 thing(s) break", said)
        self.assertIn("the list totals 1 of pages that ask /graphql themselves: fewer than the check's CEILING of 2: lower CEILING to 1 in the same change", said)
        # The ceiling lowered as the sentence says: it holds.
        check.CEILING = {check.PAGES: 1, check.PLUGINS: 2, check.DOORS: 1}
        status, said = self.run_check(known=False)
        self.assertEqual(status, 0, said)
        # (Something else broken, and the ceiling not: the words over the sentences say the ceiling holds.)
        self.put("packages/user/Shop/ui/src/extra.ts", ONE_MORE_FETCH)
        status, said = self.run_check(known=False)
        self.assertEqual(status, 1, said)
        self.assertIn("\nonly shrink: within the check's CEILING; NOT CHECKED AGAINST A BASE (no --base)\n", said)
        os.remove(os.path.join(self.tree, "packages/user/Shop/ui/src/extra.ts"))
        # So the place cannot come back later, here or in another file, with the list raised for it.
        self.put("packages/user/Shop/ui/src/prices.ts", ONE_MORE_FETCH)
        self.listed(without + "packages/user/Shop/ui/src/prices.ts 1\n")
        status, said = self.run_check(known=False)
        self.assertEqual(status, 1, said)
        self.assertIn("1 thing(s) break", said)
        self.assertIn("the list totals 2 of pages that ask /graphql themselves: more than the check's CEILING of 1, and the list only shrinks", said)

    def test_the_ceiling_is_the_totals_of_the_list_beside_the_check(self):
        # The list of the real tree, and no source of it: the three numbers are the list's, no more and no fewer.
        listed = check.totals(check.read_known(check.OWN_LIST))
        self.assertEqual(sorted(listed), sorted(check.GROUPS))
        self.assertEqual(check.CEILING, listed)

    def test_a_swap_inside_a_group_passes_the_ceiling_and_only_a_base_refuses_it(self):
        # WHAT THE CEILING DOES NOT HOLD. One place out of one file and a new one in another file of the
        # same group, the list changed with them: the group totals what it did.
        self.own_list_is(self.known, {check.PAGES: 2, check.PLUGINS: 2, check.DOORS: 1})
        older = os.path.join(self.folder, "older.txt")
        self.listed(KNOWN, older)
        new = "packages/user/Shop/ui/src/prices.ts"
        self.put(PAGE, "export const names = () => [];\n")
        self.put(new, ONE_MORE_FETCH)
        self.listed(KNOWN.replace("%s 1\n" % PAGE, "%s 1\n" % new))
        status, said = self.run_check(known=False)
        self.assertEqual(status, 0, said)
        self.assertIn("only shrink: within the check's CEILING; NOT CHECKED AGAINST A BASE (no --base)", said)
        status, said = self.run_check("--base", older, known=False)
        self.assertEqual(status, 1, said)
        self.assertIn("1 thing(s) break", said)
        self.assertIn(new + " was added to the list: it is not in the base's list, and the list only shrinks", said)
        # One place out and another in, in the SAME file: its count is what it was, and no base sees it.
        self.put(new, "export {};\n")
        self.put(PAGE, ONE_MORE_FETCH)
        self.listed(KNOWN)
        status, said = self.run_check("--base", older, known=False)
        self.assertEqual(status, 0, said)

    def test_an_empty_list_lists_every_place_of_a_tree(self):
        self.listed("")
        said = self.broken(
            "4 thing(s) break",
            PAGE + " is not on the list and holds 1: a file that is not listed has none (line 4 the address)",
            CALLER + " is not on the list and holds 1: a file that is not listed has none (line 3 a call of graphql)",
            PLUGIN + " is not on the list and holds 2: a file that is not listed has none (line 4 a call of post_graphql_get_json, 9 a call of post_graphql_get_json)",
            DOOR + " is not on the list and holds 1: a file that is not listed has none (line 2 the address)")
        self.assertIn(TOTAL, said)

    # -- the list and the arguments

    def test_the_list_it_writes_is_the_list_the_tree_holds_to(self):
        template = "package-templates/basic-01/{{project-name | upper_camel_case}}/plugin/src/lib.rs"
        self.put(template, "fn a() -> Result<String, Error> {\n    CommonServer::post_graphql_get_json(\"{ a }\")\n}\n")
        made = os.path.join(self.folder, "made.txt")
        status, said = self.run_check("--write-known", made, known=False)
        self.assertEqual(status, 0, said)
        self.assertIn("nothing was judged", said)
        with open(made, encoding="utf-8") as f:
            text = f.read()
        self.assertEqual([line for line in text.split("\n") if line and not line.startswith("#")], [
            "%s 1" % PAGE, "%s 1" % CALLER, "%s 1" % template, "%s 2" % PLUGIN, "%s 1" % DOOR])
        for group in check.GROUPS:
            self.assertIn("# == %s ==" % check.TITLE[group], text)
        self.assertNotIn("# Read with", text)
        self.assertIn("# NOT a page that went round its client plugin.", text)
        status, said = self.run_check("--known", made, known=False)
        self.assertEqual(status, 0, said)
        self.assertIn("RESULT: the result rule holds", said)

    def test_the_list_says_what_one_place_of_a_file_is(self):
        driver = "rust/psicl/src/driver.rs"
        self.assertIn(driver, check.SAID_OF_A_FILE)
        self.put(driver, "fn target() -> &'static str {\n    \"/graphql\"\n}\n")
        made = os.path.join(self.folder, "made.txt")
        status, said = self.run_check("--write-known", made, known=False)
        self.assertEqual(status, 0, said)
        with open(made, encoding="utf-8") as f:
            lines = f.read().split("\n")
        # Its words stand right over its line, as comment; no other file has any.
        at = lines.index(driver + " 1")
        said_of_it = ["# " + said for said in check.SAID_OF_A_FILE[driver]]
        self.assertEqual(lines[at - len(said_of_it):at], said_of_it)
        self.assertIn("the development switch `to_break`", "\n".join(said_of_it))
        self.assertEqual(sum(1 for line in lines if line.startswith("# (")), 1)
        # A list with such words is read as any list is.
        status, said = self.run_check("--known", made, known=False)
        self.assertEqual(status, 0, said)
        # And a file that holds no place has no words, as it has no line.
        os.remove(os.path.join(self.tree, driver))
        status, said = self.run_check("--write-known", made, known=False)
        with open(made, encoding="utf-8") as f:
            self.assertNotIn("to_break", f.read())

    def test_a_checkout_git_cannot_list_is_2_and_says_so(self):
        # A checkout by its `.git`, and a git that cannot be run, or fails: the check stops and says which.
        os.makedirs(os.path.join(self.tree, ".git"))
        with mock.patch.object(check.subprocess, "run", side_effect=FileNotFoundError(2, "No such file or directory", "git")):
            status, said = self.run_check()
        self.assertEqual(status, 2, said)
        self.assertIn("is a git checkout, and the check reads a checkout's tracked files: git could not be run (", said)
        self.assertNotIn("RESULT", said)
        failed = subprocess.CompletedProcess(["git"], 128, b"", b"fatal: not a git repository\n")
        with mock.patch.object(check.subprocess, "run", return_value=failed):
            status, said = self.run_check()
        self.assertEqual(status, 2, said)
        self.assertIn("is a git checkout, and the check reads a checkout's tracked files: `git ls-files` failed there (fatal: not a git repository)", said)
        self.assertNotIn("RESULT", said)

    def test_what_it_cannot_read_is_2(self):
        def status(*arguments):
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                return check.main(list(arguments))
        self.assertEqual(status(self.tree, "--known", self.known), 0)
        self.assertEqual(status(), 2)
        self.assertEqual(status(self.tree, self.tree), 2)
        self.assertEqual(status(self.tree, "--known"), 2)
        self.assertEqual(status(self.tree, "--known", self.known, "--other"), 2)
        self.assertEqual(status(os.path.join(self.folder, "no-tree"), "--known", self.known), 2)
        self.assertEqual(status(self.tree, "--known", os.path.join(self.folder, "no-list.txt")), 2)
        self.assertEqual(status(self.tree, "--known", self.known, "--base", os.path.join(self.folder, "no-list.txt")), 2)
        for not_a_list in (PAGE + "\n", PAGE + " 0\n", PAGE + " one\n", PAGE + " 1\n" + PAGE + " 1\n"):
            self.listed(not_a_list)
            self.assertEqual(status(self.tree, "--known", self.known), 2, not_a_list)

    def test_the_counted_lines_are_printed_when_asked(self):
        status, said = self.run_check("--places")
        self.assertEqual(status, 0, said)
        for place in (PAGE + ":4: the address", CALLER + ":3: a call of graphql", PLUGIN + ":4: a call of post_graphql_get_json", PLUGIN + ":9: a call of post_graphql_get_json", DOOR + ":2: the address"):
            self.assertIn(place, said)

    # -- a git checkout

    def test_in_a_git_checkout_only_tracked_files_are_read(self):
        if not shutil.which("git"):
            self.skipTest("git is not installed")
        self.git("init", "-q")
        self.git("add", "--", "packages", "rust")
        self.put("packages/user/Shop/ui/src/prices.ts", ONE_MORE_FETCH)
        self.assertIn("read from the tracked files", self.holds())
        self.git("add", "--", "packages/user/Shop/ui/src/prices.ts")
        self.broken("packages/user/Shop/ui/src/prices.ts is not on the list and holds 1")

    def test_in_a_git_checkout_a_hidden_folder_that_is_tracked_may_be_given(self):
        if not shutil.which("git"):
            self.skipTest("git is not installed")
        # A checkout's tracked files are read wherever they lie, so a hidden folder of one is a folder
        # like any other. (Where the tree is walked it is not entered, and giving it is 2.)
        self.put(".tools/ui/main.ts", ONE_MORE_FETCH)
        status, said = self.run_check("--pages", ".tools/ui")
        self.assertEqual(status, 2, said)
        self.git("init", "-q")
        self.git("add", "--", "packages", "rust", ".tools")
        self.broken("1 thing(s) break", ".tools/ui/main.ts is not on the list and holds 1", more=["--pages", ".tools/ui"])

    def test_a_tracked_file_that_is_gone_from_the_folder_is_passed_over(self):
        if not shutil.which("git"):
            self.skipTest("git is not installed")
        self.git("init", "-q")
        self.git("add", "--", "packages", "rust")
        # Removed from the folder and tracked still: it holds none, and the check does not stop on it.
        os.remove(os.path.join(self.tree, CLIENT))
        self.assertIn("read from the tracked files", self.holds())
        os.remove(os.path.join(self.tree, CALLER))
        self.broken("1 thing(s) break", CALLER + " holds 0 and its line says 1: fewer than the list says, so lower the list (delete its line)")

    def test_a_checkout_the_check_was_started_in_is_neither_read_nor_written(self):
        if not shutil.which("git"):
            self.skipTest("git is not installed")
        # Another checkout, with one tracked file; and the tree made here, a checkout of its own.
        other = os.path.join(self.folder, "other")
        os.makedirs(other)
        with open(os.path.join(other, "kept.txt"), "w", encoding="utf-8") as f:
            f.write("kept\n")
        self.git("init", "-q", at=other)
        self.git("add", "--", "kept.txt", at=other)
        self.git("init", "-q")
        self.git("add", "--", "packages", "rust")
        its_git = os.path.join(other, ".git")

        def its_objects():
            return sorted(os.path.join(folder, name) for folder, _, names in os.walk(os.path.join(its_git, "objects")) for name in names)

        held = its_objects()
        self.assertTrue(held)
        nowhere = os.path.join(self.folder, "nowhere")
        # What git hands to a hook, and to a command it starts, in that other checkout; then what names
        # that checkout's store of objects; then a store that is not there, with which git, handed it,
        # does not run in the tree made here.
        for n, started_in in enumerate((
                {"GIT_DIR": its_git},
                {"GIT_DIR": its_git, "GIT_WORK_TREE": other, "GIT_INDEX_FILE": os.path.join(its_git, "index")},
                {"GIT_OBJECT_DIRECTORY": os.path.join(its_git, "objects")},
                {"GIT_COMMON_DIR": its_git},
                {"GIT_OBJECT_DIRECTORY": nowhere},
                {"GIT_COMMON_DIR": nowhere})):
            with mock.patch.dict(os.environ, started_in):
                # The check reads the tree it was handed: that tree's tracked files, and its list holds.
                self.assertIn("read from the tracked files", self.holds())
                # And the git of these tests writes into the tree it names: a new tracked file is seen.
                new = "packages/user/Shop/ui/src/prices%d.ts" % n
                self.put(new, ONE_MORE_FETCH)
                self.assertIn(TOTAL, self.holds())
                self.git("add", "--", new)
                self.broken("1 thing(s) break", new + " is not on the list and holds 1")
                self.git("rm", "-q", "--cached", "--", new)
            # Nothing was written into the other checkout: its index holds the one file it held, and
            # its store the objects it held.
            self.assertEqual(self.git("ls-files", at=other), "kept.txt\n")
            self.assertEqual(its_objects(), held, started_in)


if __name__ == "__main__":
    unittest.main()

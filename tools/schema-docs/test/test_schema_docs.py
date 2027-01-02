#!/usr/bin/env python3
"""Unit tests of tools/schema-docs/schema-docs, on a made-up package written here as a build writes one.

    python3 -I tools/schema-docs/test/test_schema_docs.py
"""
import atexit
import importlib.machinery
import importlib.util
import json
import os
import shutil
import sys
import tempfile
import unittest
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
loader = importlib.machinery.SourceFileLoader("schema_docs", os.path.join(HERE, "..", "schema-docs"))
docs = importlib.util.module_from_spec(importlib.util.spec_from_loader("schema_docs", loader))
sys.dont_write_bytecode = True
loader.exec_module(docs)


def node(kind, **body):
    return {"value": {kind: body}}


U8, U32, U64 = (node("Int", bits=b, isSigned=False) for b in (8, 32, 64))
TEXT = node("Custom", type=node("List", type=U8), id="utf8")


def named(name):
    return node("Type", type=name)


def record(**members):
    return node("Object", members=[{"name": n, "type": t, "attributes": []} for n, t in members.items()], attributes=[])


def schema(service, types, actions, history=None, ui=None, rows=None):
    return {"schema": {
        "service": service,
        "types": {"types": [{"name": n, "type": t, "attributes": []} for n, t in types.items()]},
        "actions": actions, "history": history or {}, "merkle": {}, "ui": ui or {},
        "database": {"service": [{"table": i, "name": n, "type": t} for i, (n, t) in enumerate((rows or {}).items())]},
    }}


# Two services, each with a type called `Amount`, of DIFFERENT definitions: a reference resolves in its own schema.
BANK = schema("bank", {"Amount": record(units=U64), "@0": record(to=U64, amount=named("Amount"), memo=TEXT)},
              {"pay": {"params": named("@0"), "result": named("Amount")}, "close": {"params": record(), "result": None}},
              history={"paid": record(amount=named("Amount"))}, rows={"Balances": record(owner=U64, amount=named("Amount"))})
SHOP = schema("shop", {"Amount": record(count=U32, each=U32)}, {"buy": {"params": record(amount=named("Amount")), "result": None}})
QUERY = schema("bank+1", {}, {"serveSys": {"params": record(), "result": None}})


def build(packages):
    """A made-up build directory. packages: {package name: {file in the .psi: bytes or JSON}}."""
    top = tempfile.mkdtemp(prefix="schema-docs-test-")
    atexit.register(shutil.rmtree, top, True)
    directory = os.path.join(top, "share", "psibase", "packages")
    os.makedirs(directory)
    for name, files in packages.items():
        with zipfile.ZipFile(os.path.join(directory, name + ".psi"), "w") as z:
            for file, content in files.items():
                z.writestr(file, content if isinstance(content, bytes) else json.dumps(content))
    return top


def generate(top, **options):
    readers = docs.Readers({"--brotli": None, "--node": None, "--wasm-tools": None, **options})
    readers.brotli = readers.node = readers.wasm_tools = None
    return {r.service.account: r for r in docs.generate(docs.Build(top), readers)}


BUILD = {
    "Bank": {"meta.json": {"name": "Bank", "version": "1.2.3", "scope": "network", "depends": [{"name": "Shop", "version": "1"}]},
             "service/bank.json": BANK, "service/bank.wasm": b"", "service/bank/1.json": QUERY},
    "Shop": {"meta.json": {"name": "Shop", "version": "0.1.0", "scope": "network", "depends": []}, "service/shop.json": SHOP},
}


class Documents(unittest.TestCase):
    def setUp(self):
        self.results = generate(build(BUILD))
        self.bank = "\n".join(self.results["bank"].lines)
        self.shop = "\n".join(self.results["shop"].lines)

    def test_every_action_of_the_schema_is_in_the_document_with_its_arguments_and_result(self):
        # (The fault: an action left out; an argument left out; a result dropped.)
        self.assertIn("### `pay(to, amount, memo)` returns `Amount`", self.bank)
        self.assertIn("### `close()`", self.bank)
        self.assertIn("| `to` | u64 | fixed, 8 bytes |", self.bank)
        self.assertIn("| `amount` | `Amount` | fixed, 8 bytes |", self.bank)
        self.assertIn("| `memo` | text | variable, no bound declared |", self.bank)
        self.assertEqual(self.results["bank"].facts["actions"], 2)
        actions = self.bank.split("## 2. Actions", 1)[1].split("## 3. Queries", 1)[0]
        self.assertEqual(actions.count("\n### `"), 2)

    def test_a_type_reference_is_resolved_in_its_own_schema(self):
        # (The fault: `Amount` of one service written with the definition another service gives that name.)
        bank_types = self.bank.split("## Types", 1)[1]
        shop_types = self.shop.split("## Types", 1)[1]
        self.assertIn("#### `Amount`", bank_types)
        self.assertIn("{ units: u64 }. Packed: fixed, 8 bytes.", bank_types)
        self.assertNotIn("count", bank_types)
        self.assertIn("{ count: u32, each: u32 }. Packed: fixed, 8 bytes.", shop_types)
        self.assertNotIn("units", shop_types)

    def test_a_reference_to_a_name_the_schema_does_not_define_is_said_and_not_guessed(self):
        odd = schema("odd", {}, {"go": {"params": record(x=named("Elsewhere")), "result": None}})
        text = "\n".join(generate(build({"Odd": {"meta.json": {"name": "Odd"}, "service/odd.json": odd}}))["odd"].lines)
        self.assertIn("`Elsewhere` (a name this schema does not define)", text)

    def test_the_header_is_the_packages_meta_and_dependents_are_the_packages_that_name_it(self):
        self.assertIn("| version | 1.2.3 |", self.bank)
        self.assertIn("| the package depends on | `Shop` |", self.bank)
        self.assertIn("| packages that depend on it | `Bank` |", self.shop)
        self.assertIn("| packages that depend on it | none |", self.bank)
        # (No Rust build output names it, and the package does not say: not declared, not guessed.)
        self.assertIn("| language | not declared", self.bank)

    def test_events_and_tables_are_the_schemas_and_what_it_does_not_declare_is_said(self):
        self.assertIn("#### `paid`", self.bank)
        self.assertIn("Undeclared: the package carries no `ui-events.json` for this account and the schema declares no UI event.", self.bank)
        self.assertIn("### `Balances` (database `service`, table 0)", self.bank)
        self.assertIn("**Implementation detail, not a contract.**", self.bank)
        self.assertIn("The schema declares no table.", self.shop)
        self.assertIn("Doc comments: not declared", self.bank)

    def test_queries_are_a_file_that_was_extracted_or_said_to_be_not_extracted_and_http_is_in_no_schema(self):
        self.assertIn("Query schema: not yet extracted", self.bank)
        self.assertIn("`bank+1` answers HTTP requests (the `serveSys` action). The routes are **not in a schema**", self.bank)
        self.assertIn(("3. Queries", "query schema: not yet extracted: no extraction was run (`--extract-queries`)"), self.results["bank"].missing)
        self.assertIn("HTTP: no service of this account declares `serveSys`.", self.shop)
        top = build(BUILD)
        queries = os.path.join(top, "queries")
        os.makedirs(queries)
        with open(os.path.join(queries, "bank.graphql"), "w") as f:
            f.write("type Query {\n  balance(owner: String!): Amount\n  total: Amount\n}\n\ntype Amount {\n  units: String!\n}\n")
        result = generate(top, **{"--queries": queries})["bank"]
        text = "\n".join(result.lines)
        self.assertIn("balance(owner: String!): Amount", text)
        self.assertNotIn("not yet extracted", text)
        self.assertEqual(result.facts["queries"], 2)

    def test_the_files_the_build_writes_into_the_package_are_preferred_and_the_document_says_its_source(self):
        ui = {"service": "bank", "types": {"types": [{"name": "Amount", "type": record(cents=U32), "attributes": []}]},
              "events": [{"bit": 0, "name": "Paid", "type": record(amount=named("Amount"))}, {"bit": 3, "name": "Closed", "type": record()}]}
        packages = dict(BUILD)
        packages["Bank"] = {**BUILD["Bank"], "service/bank/1.query.graphql": b"type Query {\n  fromPackage: Int\n}\n", "service/bank.ui-events.json": ui}
        top = build(packages)
        queries = os.path.join(top, "queries")
        os.makedirs(queries)
        with open(os.path.join(queries, "bank.graphql"), "w") as f:
            f.write("type Query {\n  fromTester: Int\n  alsoFromTester: Int\n}\n")
        result = generate(top, **{"--queries": queries})["bank"]
        text = "\n".join(result.lines)
        # (The fault: what was asked of a running service shown where the build's own declaration is in the package.)
        self.assertIn("Source: `service/bank/1.query.graphql` in `Bank.psi`", text)
        self.assertIn("fromPackage: Int", text)
        self.assertNotIn("fromTester", text)
        self.assertEqual(result.facts["queries"], 1)
        # The UI events are the package's document, with their bits, and their types resolve in ITS types.
        self.assertIn("Declared. Source: `service/bank.ui-events.json` in `Bank.psi`", text)
        self.assertIn("#### `Paid` (bit 0)", text)
        self.assertIn("#### `Closed` (bit 3)", text)
        self.assertIn("{ cents: u32 }. Packed: fixed, 4 bytes.", text)
        self.assertNotIn("Undeclared", text)
        self.assertEqual(result.facts["events"]["ui"], 2)
        # Without them: the tester's answer, said to be that.
        fallback = "\n".join(generate(build(BUILD), **{"--queries": queries})["bank"].lines)
        self.assertIn("under the tester", fallback)
        self.assertIn("fromTester: Int", fallback)

    def test_the_default_boot_is_every_network_package_by_name_and_no_other_set(self):
        packages = dict(BUILD)
        for name, scope in (("DevDefault", "network"), ("ProdDefault", "network"), ("XLocal", "local")):
            packages[name] = {"meta.json": {"name": name, "scope": scope}}
        self.assertEqual(docs.default_boot(docs.Build(build(packages))), ["DevDefault", "Bank", "Shop"])

    def test_the_root_fields_counted_are_those_of_the_type_the_schema_names_as_its_query_root(self):
        # (The fault: a schema whose root is not called `Query` read as "no query schema".)
        self.assertEqual(docs.root_fields("schema {\n  query: Apps\n}\n\ntype Apps {\n  a(x: Int!): Int\n  b: Int\n  c: [Int!]!\n}\n\ntype Query {\n  no: Int\n}\n"), 3)
        self.assertEqual(docs.root_fields("type Query {\n  one: Int\n}\n\ntype Other {\n  x: Int\n  y: Int\n}\n"), 1)
        self.assertEqual(docs.root_fields("scalar Only\n"), "extracted")

    def test_a_plugin_whose_schema_cannot_be_read_is_said_and_listed_never_left_out(self):
        packages = dict(BUILD)
        packages["Shop"] = {**BUILD["Shop"], "data/shop/client/client-plugin.wasm": b"\0asm\x01\0\0\0", "data/bank/plugin.wasm": b"\0asm\x0d\0\x01\0"}
        results = generate(build(packages))
        shop, bank = "\n".join(results["shop"].lines), "\n".join(results["bank"].lines)
        self.assertEqual(results["shop"].facts["plugin"], "new")
        self.assertIn("Its interface: not extracted", shop)
        self.assertTrue(any(section == "6. Client plugin" for section, _ in results["shop"].missing))
        self.assertEqual(results["bank"].facts["plugin"], "legacy")
        self.assertIn("Legacy plugin (WIT): `data/bank/plugin.wasm`", bank)
        self.assertIn("Its WIT: not extracted", bank)
        self.assertIn("No client plugin", "\n".join(generate(build(BUILD))["shop"].lines))

    def test_the_typed_api_findings_name_the_action_and_the_member(self):
        text = self.bank.split("### Typed-API findings", 1)[1].split("## Types", 1)[0]
        self.assertIn("action `pay`, `memo` (text)", text)
        self.assertNotIn("`to`", text)
        self.assertEqual(self.results["bank"].facts["findings"], 1)

    def test_the_index_is_in_the_refactor_order_and_lists_what_could_not_be_generated(self):
        packages = dict(BUILD)
        packages["Tokens"] = {"meta.json": {"name": "Tokens"}, "service/tokens.json": schema("tokens", {}, {})}
        packages["Accounts"] = {"meta.json": {"name": "Accounts"}, "service/accounts.json": schema("accounts", {}, {})}
        top = build(packages)
        results = list(generate(top).values())
        for r in results:
            r.file = r.service.account + ".md"
        lines = docs.index(results, docs.Build(top))
        rows = [l.split("`")[1] for l in lines if l.startswith("| [`")]
        self.assertEqual(rows, ["tokens", "accounts", "bank", "shop"])
        text = "\n".join(lines)
        self.assertIn("## Sections that could not be generated", text)
        self.assertIn("query schema: not yet extracted", text)
        self.assertIn("`bank`, `shop`", text)

    def test_the_two_spellings_of_a_type_node_are_one(self):
        # (A plugin's schema, as the JavaScript library decodes it, writes a node `{type, value}`.)
        spelled = {"value": {"type": "List", "value": {"type": {"value": {"type": "Int", "value": {"bits": 8, "isSigned": False}}}}}}
        self.assertEqual(docs.normal(spelled), node("List", type=U8))
        self.assertEqual(docs.normal(node("List", type=U8)), node("List", type=U8))


TREE = os.path.abspath(os.path.join(HERE, "..", "..", ".."))


class SourceTable(unittest.TestCase):
    """tools/schema-docs/source-sites.json against the tree it describes: the table cannot rot silently."""

    @classmethod
    def setUpClass(cls):
        cls.tree = docs.source_tree.Tree(TREE)
        cls.sites = docs.source_tree.read_sites(docs.SITES)

    def test_every_entry_names_a_line_that_still_holds_its_symbol(self):
        # (The fault: a document quoting, as "the emit site", whatever now stands at a line the code moved from.)
        for e in self.sites:
            lines = self.tree.lines(e["path"])
            self.assertTrue(0 < e["line"] <= len(lines), "%s:%d is past the end of the file" % (e["path"], e["line"]))
            self.assertIn(e["symbol"], lines[e["line"] - 1], "%s:%d no longer holds `%s`" % (e["path"], e["line"], e["symbol"]))

    def test_every_service_with_an_emit_call_in_its_source_is_in_the_table(self):
        # (The fault: a service that began to emit UI events, written up as "emits no UI events".)
        described = {e["service"] for e in self.sites}
        for names in (self.tree.rust, self.tree.cpp):
            for name in names:
                for impl in self.tree.implementations(name, [name]):
                    if impl.interface or "/test" in impl.dir or impl.dir.startswith(("rust/", "packages/psibase_tests", "packages/deprecated")):
                        continue
                    calls = self.tree.emit_calls(impl)
                    self.assertTrue(not calls or name.split("+")[0] in described, "`%s` emits at %s and has no entry in source-sites.json" % (name, calls[:2]))


class SourceReading(unittest.TestCase):
    """What is read from source, on a made-up tree."""

    def setUp(self):
        self.top = tempfile.mkdtemp(prefix="schema-docs-src-")
        atexit.register(shutil.rmtree, self.top, True)

    def write(self, path, text):
        full = os.path.join(self.top, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w") as f:
            f.write(text)

    def test_both_implementations_are_found_and_the_build_files_say_which_is_shipped(self):
        self.write("CMakeLists.txt", "psibase_package(\n  NAME Bank\n  SERVICE bank\n    WASM ${CMAKE_CURRENT_BINARY_DIR}/Bank.wasm\n)\n")
        self.write("packages/Bank/include/services/Bank.hpp", "struct Bank {\n   static constexpr auto service = psibase::AccountNumber{\"bank\"};\n   /// Pays.\n   /// Twice.\n   void pay(int amount);\n   void close();\n};\nPSIO_REFLECT(Bank, method(pay, amount), method(close))\nstruct Events { void paid(); };\nPSIO_REFLECT(Events, method(paid))\n")
        self.write("packages/Bank/src/Bank.cpp", "PSIBASE_DISPATCH(Bank)\n")
        self.write("packages/Bank/service-rs/Cargo.toml", "[package]\nname = \"bank\"\n")
        self.write("packages/Bank/service-rs/src/lib.rs", "#[psibase::service(name = \"bank\")]\nmod service {\n    /// Pays, in Rust.\n    #[action]\n    fn pay(amount: u32) {}\n    #[action]\n    fn close() {}\n    #[action]\n    fn extra() {}\n}\n")
        self.write("rust/psibase/src/services/bank.rs", "#[crate::service(name = \"bank\", dispatch = false)]\nmod service {}\n")
        tree = docs.source_tree.Tree(self.top)
        impls = tree.implementations("bank", ["bank"])
        real = [i for i in impls if not i.interface]
        self.assertEqual(sorted((i.language, i.shipped) for i in real), [("C++", True), ("Rust", False)])
        # (The fault: the calls other code makes, a `dispatch = false` module, counted as a second implementation.)
        self.assertEqual([i.path for i in impls if i.interface], ["rust/psibase/src/services/bank.rs"])
        cpp = next(i for i in real if i.language == "C++")
        actions = tree.actions(cpp)
        # (The fault: the events a header reflects taken for actions of the service.)
        self.assertEqual(sorted(actions), ["close", "pay"])
        self.assertEqual(actions["pay"], ("packages/Bank/include/services/Bank.hpp", 5, ["Pays.", "Twice."]))
        self.assertEqual(actions["close"][2], [])
        rust = next(i for i in real if i.language == "Rust")
        self.assertEqual(sorted(tree.actions(rust)), ["close", "extra", "pay"])
        self.assertEqual(tree.actions(rust)["pay"][2], ["Pays, in Rust."])

    def test_a_document_quotes_the_comment_with_its_place_and_lists_what_source_and_schema_disagree_on(self):
        self.write("CMakeLists.txt", "cargo_psibase_package(\n  OUTPUT x\n  PATH packages/Bank\n)\n")
        self.write("packages/Bank/service/Cargo.toml", "[package]\nname = \"bank\"\n")
        self.write("packages/Bank/service/src/lib.rs", "#[psibase::service(name = \"bank\")]\nmod service {\n    /// Moves the amount.\n    #[action]\n    fn pay(to: u64) {}\n    #[action]\n    fn gone() {}\n}\n")
        result = generate(build(BUILD), **{"--source": self.top})["bank"]
        text = "\n".join(result.lines)
        self.assertIn("> Moves the amount.", text)
        self.assertIn("(from source: `packages/Bank/service/src/lib.rs:5`)", text)
        self.assertIn("| language | Rust (`packages/Bank/service/src/lib.rs:1`; shipped: `cargo_psibase_package(PATH packages/Bank)`", text)
        self.assertEqual(result.facts["language"], "Rust")
        self.assertIn("comments", result.facts["gaps"])
        # `close` is in the schema and not in this source; `gone` in the source and not in the schema.
        self.assertIn("In the schema and not in this source: `close`.", text)
        self.assertIn("In this source and not in the schema: `gone`.", text)
        self.assertEqual(len(result.facts["disagree"]), 1)
        self.assertIn("Emits no UI events (no emit call in source", text)

    def write_a_service_in_three_crates(self):
        self.write("CMakeLists.txt", "cargo_psibase_package(\n  OUTPUT x\n  PATH packages/Bank\n)\n")
        self.write("packages/Bank/interface/Cargo.toml", "[package]\nname = \"bank-interface\"\n")
        self.write("packages/Bank/interface/src/lib.rs", "#[psibase::service(name = \"bank\", dispatch = false)]\npub mod service {\n    /// Moves the amount.\n    #[action]\n    fn pay(to: u64) {\n        unimplemented!()\n    }\n    #[action]\n    fn close() {\n        unimplemented!()\n    }\n}\n")
        self.write("packages/Bank/service/Cargo.toml", "[package]\nname = \"bank\"\n")
        self.write("packages/Bank/service/src/lib.rs", "#[psibase::service(\n    name = \"bank\",\n    interface = \"bank_interface::service\",\n)]\nmod service {\n    #[action]\n    fn pay(to: u64) {}\n    #[action]\n    fn close() {}\n}\n")

    def test_an_actions_comment_is_the_one_in_the_interface_the_shipped_implementation_names(self):
        self.write_a_service_in_three_crates()
        tree = docs.source_tree.Tree(self.top)
        shipped = next(i for i in tree.implementations("bank", ["bank"]) if i.shipped)
        self.assertEqual(shipped.path, "packages/Bank/service/src/lib.rs")
        self.assertEqual(tree.actions(shipped)["pay"], ("packages/Bank/interface/src/lib.rs", 5, ["Moves the amount."]))
        text = "\n".join(generate(build(BUILD), **{"--source": self.top})["bank"].lines)
        self.assertIn("> Moves the amount.", text)
        self.assertIn("(from source: `packages/Bank/interface/src/lib.rs:5`)", text)
        self.assertIn("quoted from the module the Rust implementation names as its `interface` (`packages/Bank/interface/src/lib.rs:1`)", text)

    def test_a_module_that_names_its_interface_is_not_a_second_declaration_of_the_service(self):
        self.write_a_service_in_three_crates()
        result = generate(build(BUILD), **{"--source": self.top})["bank"]
        compared = [line for line in result.lines if line.startswith("- Rust at ")]
        self.assertEqual(compared, ["- Rust at `packages/Bank/interface/src/lib.rs` (interface only): the same 2 actions."])
        self.assertIn("shipped: `cargo_psibase_package(PATH packages/Bank)` builds it into the package; its actions are declared by the `interface` it names, `packages/Bank/interface/src/lib.rs:1`", "\n".join(result.lines))

    def test_an_implementation_whose_interface_is_not_in_the_tree_is_read_itself(self):
        self.write("rust/library/Cargo.toml", "[package]\nname = \"library\"\n")
        self.write("rust/library/src/bank.rs", "#[crate::service(name = \"bank\", dispatch = false)]\nmod service {\n    /// Pays, as the library says it.\n    #[action]\n    fn pay(to: u64) {}\n}\n")
        self.write("packages/Bank/service/Cargo.toml", "[package]\nname = \"bank\"\n")
        self.write("packages/Bank/service/src/lib.rs", "#[psibase::service(name = \"bank\", interface = \"elsewhere::service\")]\nmod service {\n    /// Pays.\n    #[action]\n    fn pay(to: u64) {}\n}\n")
        tree = docs.source_tree.Tree(self.top)
        impl = next(i for i in tree.implementations("bank", ["bank"]) if not i.interface)
        self.assertIsNone(impl.declared_at)
        self.assertEqual(tree.actions(impl)["pay"], ("packages/Bank/service/src/lib.rs", 5, ["Pays."]))

    def test_a_service_attribute_in_a_comment_declares_nothing(self):
        self.write("packages/Bank/service/Cargo.toml", "[package]\nname = \"bank\"\n")
        self.write("packages/Bank/service/src/lib.rs", "#[psibase::service(name = \"bank\")]\nmod service {}\n")
        self.write("rust/macros/src/lib.rs", "/// ```ignore\n/// #[psibase::service(\n///     name = \"bank\",\n///     interface = \"bank_interface::service\",\n/// )]\n/// mod service {}\n/// ```\n    // #[psibase::service(name = \"bank\")]\n//! #[psibase::service(name = \"bank\")]\npub fn service() {}\n")
        tree = docs.source_tree.Tree(self.top)
        self.assertEqual(tree.rust, {"bank": [("packages/Bank/service/src/lib.rs", 1)]})

    def test_routes_are_the_path_texts_of_the_dispatcher_with_their_lines(self):
        self.write("packages/Web/service/Cargo.toml", "[package]\nname = \"web\"\n")
        self.write("packages/Web/service/src/lib.rs", "#[psibase::service(name = \"web\")]\nmod service {\n    fn serve(target: &str, method: &str) {\n        match (target, method) {\n            // The list of things.\n            (\"/things\", \"GET\") => {}\n            (\"/thing\", \"POST\") => {}\n            _ => {}\n        }\n    }\n}\n")
        tree = docs.source_tree.Tree(self.top)
        impl = tree.implementations("web", ["web"])[0]
        self.assertEqual(tree.routes(impl), [
            ("/things", ["GET", "POST"], "packages/Web/service/src/lib.rs", 6, ["The list of things."]),
            ("/thing", ["POST"], "packages/Web/service/src/lib.rs", 7, []),
        ])


if __name__ == "__main__":
    unittest.main()

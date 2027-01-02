#!/usr/bin/env python3
"""Unit tests of tools/client-state-audit: for each check, a made-up built artefact that must fail it and
one that must pass (fixtures/, written by make-fixtures.py); and the result rule, case by case.

    python3 -I tools/client-state/test/test_audit.py
"""
import atexit
import importlib.machinery
import importlib.util
import io
import json
import os
import shutil
import sys
import tempfile
import unittest
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "fixtures")
TOOL = os.path.join(HERE, "..", "..", "client-state-audit")
loader = importlib.machinery.SourceFileLoader("client_state_audit", TOOL)
audit = importlib.util.module_from_spec(importlib.util.spec_from_loader("client_state_audit", loader))
sys.dont_write_bytecode = True
loader.exec_module(audit)


def fixture(name):
    with open(os.path.join(FIXTURES, name), "rb") as f:
        return f.read()


class Build:
    """A made-up build directory: packages as a build writes them (.psi), each from fixtures."""

    def __init__(self):
        self.dir = tempfile.mkdtemp(prefix="client-state-audit-test-")
        atexit.register(shutil.rmtree, self.dir, True)
        self.packages = os.path.join(self.dir, "share", "psibase", "packages")
        os.makedirs(self.packages)

    def package(self, name, account, schema=None, wasm="plugin-host-only.bin", compressed=False, service_wasm=b"", ui="beside"):
        """`ui`: the service's UI-events file. "beside": the fixture beside the schema, if there is one (as a
        build writes it for a service that declares events); bytes: that content; None: no file."""
        with zipfile.ZipFile(os.path.join(self.packages, name + ".psi"), "w") as z:
            z.writestr("meta.json", json.dumps({"name": name}))
            if schema:
                z.writestr("service/%s.json" % account, fixture(schema))
                z.writestr("service/%s.wasm" % account, service_wasm)
                beside = schema[:-len(".json")] + ".ui-events.json"
                if ui == "beside" and os.path.exists(os.path.join(FIXTURES, beside)):
                    ui = fixture(beside)
                if isinstance(ui, bytes):
                    z.writestr("service/%s.ui-events.json" % account, ui)
            if wasm:
                # (Uncompressed under data/, as Profiles' and Sites' plugins are packaged; `.br` under site/.)
                z.writestr(("site/%s/client/client-plugin.wasm.br" if compressed else "data/%s/client/client-plugin.wasm") % account, fixture(wasm))
        return self

    def declared(self, content):
        path = os.path.join(self.dir, "declared-packages.txt")
        with open(path, "w") as f:
            f.write(content)
        return path

    def result(self, package, content):
        os.makedirs(os.path.join(self.dir, "client-state"), exist_ok=True)
        with open(os.path.join(self.dir, "client-state", package + ".json"), "w") as f:
            json.dump(content, f)
        return self

    def cells(self, allowed=None, brotli=None):
        plugins, _legacy = audit.read_packages(self.packages, brotli)
        return audit.audit(plugins, audit.Context(self.dir, allowed or {}))

    def cell(self, account, check, **how):
        return self.cells(**how)[account][check]


class Checks(unittest.TestCase):
    def test_S1_fails_an_action_that_takes_a_decimal_amount_as_text(self):
        value, words = Build().package("TextAmt", "textamt", "amount-as-text.json").cell("textamt", "S1")
        self.assertEqual(value, "F")
        self.assertIn("textamt action pay amount", words)

    def test_S1_passes_a_service_whose_values_are_numbers_accounts_and_bytes(self):
        self.assertEqual(Build().package("Typed", "typed", "typed.json").cell("typed", "S1")[0], "P")

    def test_S1_passes_text_the_packages_allow_file_names_as_real_text_and_no_other(self):
        build = Build().package("Memo", "memo", "memo.json")
        self.assertEqual(build.cell("memo", "S1")[0], "F")
        self.assertEqual(build.cell("memo", "S1", allowed={"Memo": {"memo action pay memo"}})[0], "P")
        # (An allow-file of another package, or naming another leaf, allows nothing here.)
        self.assertEqual(build.cell("memo", "S1", allowed={"Other": {"memo action pay memo"}})[0], "F")
        self.assertEqual(build.cell("memo", "S1", allowed={"Memo": {"memo action pay to"}})[0], "F")

    def test_S2_reports_an_amount_beside_a_bare_token_id_and_never_fails_it(self):
        value, words = Build().package("Pair", "pair", "amount-beside-token.json").cell("pair", "S2")
        self.assertEqual(value, "r")
        self.assertIn("pair action transfer (amount beside token_id)", words)
        self.assertEqual(Build().package("Typed", "typed", "typed.json").cell("typed", "S2"), ("r", "none"))

    def test_S3_fails_a_32_byte_hash_declared_as_text(self):
        value, words = Build().package("TextHash", "texthash", "hash-as-text.json").cell("texthash", "S3")
        self.assertEqual(value, "F")
        self.assertIn("texthash action anchor hash", words)

    def test_S3_passes_bytes_declared_as_bytes_and_text_that_is_an_amount_is_S1s_not_S3s(self):
        self.assertEqual(Build().package("Typed", "typed", "typed.json").cell("typed", "S3")[0], "P")
        self.assertEqual(Build().package("TextAmt", "textamt", "amount-as-text.json").cell("textamt", "S3")[0], "P")

    def test_S4_fails_a_plugin_that_imports_a_fetch_or_a_storage_call(self):
        value, words = Build().package("Reach", "reach", wasm="plugin-imports-fetch.bin").cell("reach", "S4")
        self.assertEqual(value, "F")
        self.assertIn("env.fetch", words)
        self.assertIn("wasi_snapshot_preview1.path_open", words)

    def test_S4_fails_a_plugin_that_is_a_component_with_component_imports(self):
        value, words = Build().package("Comp", "comp", wasm="plugin-component.bin").cell("comp", "S4")
        self.assertEqual(value, "F")
        self.assertIn("component", words)

    def test_S4_passes_a_plugin_that_imports_the_hosts_psi_and_the_inert_wasi_calls_only(self):
        self.assertEqual(Build().package("Host", "host", wasm="plugin-host-only.bin").cell("host", "S4")[0], "P")

    def test_S4_is_not_run_and_not_passed_when_the_packaged_wasm_cannot_be_unpacked(self):
        value, words = Build().package("Packed", "packed", wasm="plugin-host-only.bin", compressed=True).cell("packed", "S4")
        self.assertEqual(value, "-")
        self.assertIn("brotli", words)

    def test_S5_fails_a_UI_event_with_an_unbounded_memo(self):
        value, words = Build().package("UiOpen", "uiopen", "ui-unbounded.json").cell("uiopen", "S5")
        self.assertEqual(value, "F")
        self.assertIn("uiopen paid (no bound)", words)

    def test_S5_fails_a_bounded_UI_event_larger_than_the_node_takes(self):
        value, words = Build().package("UiBig", "uibig", "ui-too-big.json").cell("uibig", "S5")
        self.assertEqual(value, "F")
        self.assertIn("uibig batch (up to 2404 bytes)", words)

    def test_S5_passes_UI_events_of_fixed_size_and_bounded_ones_within_the_limit(self):
        self.assertEqual(Build().package("Typed", "typed", "typed.json").cell("typed", "S5")[0], "P")
        self.assertEqual(Build().package("UiOk", "uiok", "ui-bounded.json").cell("uiok", "S5")[0], "P")

    def test_S5_does_not_apply_to_a_service_that_declares_no_UI_event(self):
        self.assertEqual(Build().package("Memo", "memo", "memo.json").cell("memo", "S5")[0], ".")

    def test_UI_events_are_read_from_the_file_a_build_writes_beside_the_schema(self):
        # (The fault: reading a `ui` member of the service schema, which no build writes: S5 and the
        # sizes blank for every package.)
        build = Build().package("Typed", "typed", "typed.json")
        plugins, _legacy = audit.read_packages(build.packages, None)
        (service,) = plugins[0].services
        self.assertEqual(sorted(service.events("ui")), ["moved", "paid"])
        self.assertEqual(sorted(size for _, _, size in audit.ui_event_sizes(plugins[0])), [16, 24])
        self.assertEqual(build.cell("typed", "S5")[0], "P")
        row = [line for line in audit.table(plugins, build.cells(), [])[1:] if line.startswith("typed ")][0].split()
        self.assertEqual(row[-2:], ["24", "2/0/0"])

    def test_S5_holds_an_event_of_the_UI_events_file_to_the_limit(self):
        said = Build().package("UiOpen", "uiopen", "ui-unbounded.json").cell("uiopen", "S5")
        self.assertEqual(said[0], "F")
        self.assertIn("uiopen paid (no bound)", said[1])

    def test_a_service_with_no_UI_events_file_or_an_empty_one_declares_none(self):
        for ui in (None, b"", b"\n"):
            build = Build().package("Typed", "typed", "typed.json", ui=ui)
            plugins, _legacy = audit.read_packages(build.packages, None)
            self.assertEqual(plugins[0].services[0].events("ui"), {})
            self.assertEqual(build.cell("typed", "S5"), (".", "no UI event is declared"))
            self.assertEqual([s.name for s in plugins[0].services], ["typed"])

    def test_S6_is_not_built_for_anyone_which_is_neither_a_pass_nor_not_run(self):
        self.assertEqual(Build().package("Typed", "typed", "typed.json").cell("typed", "S6")[0], "n")

    def test_a_plugin_packaged_apart_from_its_service_is_held_to_that_services_schema(self):
        # (The fault: a plugin whose service is in another package reading as "no schema: nothing to check".)
        build = Build().package("TextAmtService", "elsewhere", "amount-as-text.json", wasm=None).package("TextAmt", "textamt", wasm="plugin-host-only.bin")
        self.assertEqual(build.cell("textamt", "S1")[0], "F")
        self.assertEqual(Build().package("Alone", "alone").cell("alone", "S1")[0], ".")

    def test_a_dynamic_check_is_what_the_packages_chain_test_wrote_and_not_run_without_it(self):
        build = Build().package("Typed", "typed", "typed.json")
        # (The fault: a missing result read as a pass.)
        for check in audit.DYNAMIC:
            value, words = build.cell("typed", check)
            self.assertEqual(value, "-", check)
            self.assertIn("needs the harness", words)
        build.result("Typed", {"D1": "pass", "D2": "bob: balance 5, the query service says 7", "D3": "not-run"})
        cells = build.cells()["typed"]
        self.assertEqual(cells["D1"], ("P", ""))
        self.assertEqual(cells["D2"], ("F", "bob: balance 5, the query service says 7"))
        self.assertEqual(cells["D3"][0], "-")
        self.assertEqual(cells["D8"][0], "-")

    def test_d9_is_the_hosts_word_of_the_plugins_answers(self):
        build = Build().package("Typed", "typed", "typed.json")
        # (The fault: a difference the host found read as a pass, or as not run.)
        build.result("Typed", {"D9": "the host found 2 of 40 answers from the picture that are not the query service's"})
        self.assertEqual(build.cell("typed", "D9"), ("F", "the host found 2 of 40 answers from the picture that are not the query service's"))
        build = Build().package("Typed", "typed", "typed.json")
        build.result("Typed", {"D9": "pass"})
        self.assertEqual(build.cell("typed", "D9"), ("P", ""))

    def test_d10_is_the_hosts_word_that_no_entry_was_answered_inside(self):
        build = Build().package("Typed", "typed", "typed.json")
        # (The fault: an answer given inside an entry read as a pass.)
        build.result("Typed", {"D10": "as alice: the host answered 1 times inside an entry into the plugin"})
        self.assertEqual(build.cell("typed", "D10")[0], "F")
        build = Build().package("Typed", "typed", "typed.json")
        build.result("Typed", {"D10": "pass"})
        self.assertEqual(build.cell("typed", "D10"), ("P", ""))


def rows(**plugins):
    """{plugin: {check: value}}: every check P but the ones given, as `tokens={"S1": "F"}`."""
    return {name: {**{c: "P" for c in audit.CHECKS}, **cells} for name, cells in plugins.items()}


class ResultRule(unittest.TestCase):
    def test_holds_for_a_clean_compliant_plugin_a_known_plugin_failing_what_its_line_names_and_a_clean_new_one(self):
        self.assertEqual(audit.judge(rows(a={}, b={"S1": "F", "D2": "-"}, c={"D1": "-"}), ["a"], {"b": ["S1"]}), [])

    def test_fails_when_a_plugin_on_compliant_txt_fails_a_check(self):
        broken = audit.judge(rows(a={"S4": "F"}), ["a"], {})
        self.assertEqual(len(broken), 1)
        self.assertIn("a is in compliant.txt and does not pass S4", broken[0])

    def test_fails_when_a_plugin_on_compliant_txt_has_a_check_that_was_not_run(self):
        broken = audit.judge(rows(a={"D3": "-"}), ["a"], {})
        self.assertEqual(len(broken), 1)
        self.assertIn("does not pass D3", broken[0])

    def test_a_check_that_is_not_built_for_anyone_does_not_block_a_compliant_plugin(self):
        self.assertEqual(audit.judge(rows(a={"S6": "n"}), ["a"], {}), [])

    def test_a_check_blocks_a_compliant_plugin_again_once_it_has_a_runner(self):
        # (The day S6 is built it answers P, F or -: a plugin it was not run for leaves the file.)
        for said in ("-", "F"):
            broken = audit.judge(rows(a={"S6": said}), ["a"], {})
            self.assertEqual(len(broken), 1)
            self.assertIn("a is in compliant.txt and does not pass S6", broken[0])

    def test_fails_when_a_plugin_on_neither_list_has_a_failure(self):
        broken = audit.judge(rows(new={"S1": "F", "S6": "n"}), [], {})
        self.assertEqual(len(broken), 1)
        self.assertIn("new is a new plugin (on neither list) and fails S1", broken[0])

    def test_fails_when_a_listed_plugin_fails_a_check_that_is_not_recorded_for_it(self):
        broken = audit.judge(rows(b={"S1": "F", "S3": "F"}), [], {"b": ["S1"]})
        self.assertEqual(len(broken), 1)
        self.assertIn("b now fails S3", broken[0])
        self.assertIn("got worse", broken[0])

    def test_fails_when_a_listed_plugin_passes_a_check_recorded_as_failing_and_says_what_to_delete(self):
        broken = audit.judge(rows(b={"S1": "F"}), [], {"b": ["S1", "S3"]})
        self.assertEqual(len(broken), 1)
        self.assertIn("b no longer fails S3: delete S3 from its line", broken[0])
        self.assertIn("the line becomes `b: S1`", broken[0])
        # The last check a line names: the whole line goes.
        broken = audit.judge(rows(b={}), [], {"b": ["S1"]})
        self.assertEqual(len(broken), 1)
        self.assertIn("delete the whole line `b: ...`", broken[0])

    def test_a_recorded_check_that_was_not_run_is_neither_better_nor_worse(self):
        self.assertEqual(audit.judge(rows(b={"S1": "F", "D5": "-"}), [], {"b": ["S1", "D5"]}), [])

    def test_fails_for_a_name_on_both_lists_and_for_a_name_no_package_holds(self):
        broken = audit.judge(rows(a={}), ["a", "gone"], {"a": ["S1"]})
        self.assertTrue(any("a is in compliant.txt and in known-noncompliant.txt" in b for b in broken))
        self.assertTrue(any("gone is listed, and no package" in b for b in broken))

    def test_only_shrink_fails_a_name_or_a_check_added_beyond_the_ceiling(self):
        cells = rows(b={"S1": "F", "S3": "F"}, n={"S1": "F"})
        # (The fault: a new plugin's failures written into the known list instead of being fixed.)
        broken = audit.judge(cells, [], {"b": ["S1", "S3"], "n": ["S1"]}, ceiling={"b": ["S1"]})
        self.assertEqual(len(broken), 2)
        self.assertTrue(any("b gained S3" in b and "CEILING" in b for b in broken))
        self.assertTrue(any("n was added" in b and "CEILING" in b for b in broken))
        self.assertEqual(audit.judge(cells, [], {"b": ["S1", "S3"], "n": ["S1"]}, ceiling={"b": ["S1", "S3"], "n": ["S1"]}), [])

    def test_only_shrink_fails_a_line_that_is_not_in_the_base_given(self):
        cells = rows(b={"S1": "F"})
        # (The fault the ceiling cannot see: a name deleted last week and put back.)
        broken = audit.judge(cells, [], {"b": ["S1"]}, ceiling={"b": ["S1"]}, base={})
        self.assertEqual(len(broken), 1)
        self.assertIn("b was added", broken[0])
        self.assertIn("the base", broken[0])
        self.assertEqual(audit.judge(cells, [], {"b": ["S1"]}, ceiling={"b": ["S1"]}, base={"b": ["S1", "S3"]}), [])

    def test_the_checked_in_list_is_within_the_ceiling(self):
        known = audit.read_known(os.path.join(HERE, "..", "known-noncompliant.txt"))
        for name, checks in known.items():
            self.assertIn(name, audit.CEILING)
            self.assertLessEqual(set(checks), set(audit.CEILING[name]), name)

    def test_a_line_of_the_known_list_that_is_not_name_and_checks_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            for bad in ("tokens", "tokens:", "tokens: S9", "a: S1\na: S3"):
                path = os.path.join(tmp, "known.txt")
                with open(path, "w") as f:
                    f.write(bad + "\n")
                with self.assertRaises(ValueError, msg=bad):
                    audit.read_known(path)


class Run(unittest.TestCase):
    """The tool as it is run: its exit code is the result rule's."""

    def run_tool(self, build, compliant="", known="", extra=()):
        lists = os.path.join(build.dir, "lists")
        os.makedirs(lists, exist_ok=True)
        for file, content in (("compliant.txt", compliant), ("known-noncompliant.txt", known)):
            with open(os.path.join(lists, file), "w") as f:
                f.write(content)
        out, sys.stdout = sys.stdout, open(os.path.join(build.dir, "out.txt"), "w")
        try:
            code = audit.main([build.dir, "--lists", lists, *extra])
        finally:
            sys.stdout.close()
            sys.stdout = out
        with open(os.path.join(build.dir, "out.txt")) as f:
            return code, f.read()

    def test_exit_0_and_the_table_for_a_clean_new_plugin(self):
        build = Build().package("Typed", "typed", "typed.json")
        code, said = self.run_tool(build)
        self.assertEqual(code, 0, said)
        self.assertIn("RESULT: the result rule holds", said)
        self.assertIn("NOT CHECKED AGAINST A BASE", said)
        self.assertTrue(os.path.exists(os.path.join(build.dir, "client-state", "report.md")))
        row = [line for line in said.splitlines() if line.startswith("typed ")][0].split()
        self.assertEqual(row[:9], ["typed", "Typed", "none", "P", "r", "P", "P", "P", "n"])

    def test_exit_1_for_a_new_plugin_that_fails_and_for_a_name_beyond_the_ceiling(self):
        build = Build().package("TextAmt", "textamt", "amount-as-text.json")
        code, said = self.run_tool(build)
        self.assertEqual(code, 1, said)
        self.assertIn("textamt is a new plugin (on neither list) and fails S1", said)
        # Writing it into the known list does not make it pass: the list only shrinks.
        code, said = self.run_tool(build, known="textamt: S1\n")
        self.assertEqual(code, 1, said)
        self.assertIn("textamt was added to known-noncompliant.txt", said)

    def test_exit_1_for_a_compliant_plugin_while_any_check_is_not_run(self):
        code, said = self.run_tool(Build().package("Typed", "typed", "typed.json"), compliant="typed\n")
        self.assertEqual(code, 1, said)
        self.assertIn("typed is in compliant.txt and does not pass D1", said)

    def test_exit_0_for_a_compliant_plugin_whose_only_unrun_check_is_not_built_for_anyone(self):
        build = Build().package("Typed", "typed", "typed.json").result("Typed", {check: "pass" for check in audit.DYNAMIC})
        code, said = self.run_tool(build, compliant="typed\n")
        self.assertEqual(code, 0, said)
        row = [line for line in said.splitlines() if line.startswith("typed ")][0].split()
        self.assertEqual(row[2], "picture")
        self.assertEqual(row[8], "n")

    def test_a_package_file_the_build_does_not_declare_fails_by_name_with_its_cure_and_is_not_read(self):
        build = Build().package("Typed", "typed", "typed.json").package("TextAmt", "textamt", "amount-as-text.json")
        code, said = self.run_tool(build)
        self.assertEqual(code, 1, said)
        self.assertIn("textamt is a new plugin (on neither list) and fails S1", said)
        declared = build.declared("Typed.psi\n")
        code, said = self.run_tool(build, extra=("--declared", declared))
        self.assertEqual(code, 1, said)
        self.assertIn("RESULT: 1 thing(s) break the result rule", said)
        self.assertIn(
            "TextAmt.psi is in the packages folder and this build does not declare it. A package that left the tree is "
            "added to cmake/RetiredPackages.cmake, which removes the file at the next configure.", said)
        self.assertNotIn("textamt", said)
        os.remove(os.path.join(build.packages, "TextAmt.psi"))
        code, said = self.run_tool(build, extra=("--declared", declared))
        self.assertEqual(code, 0, said)

    def test_exit_1_and_the_name_for_a_declared_package_file_the_build_did_not_make(self):
        build = Build().package("Typed", "typed", "typed.json")
        code, said = self.run_tool(build, extra=("--declared", build.declared("Absent.psi\nTyped.psi\n")))
        self.assertEqual(code, 1, said)
        self.assertIn("Absent.psi is declared by this build and is not in", said)
        code, said = self.run_tool(build, extra=("--declared", build.declared("Typed.psi\n")))
        self.assertEqual(code, 0, said)

    def test_the_declared_list_may_hold_blank_lines_and_end_with_or_without_a_newline(self):
        build = Build().package("Typed", "typed", "typed.json")
        for content in ("Typed.psi\nOther.psi\n", "Typed.psi\nOther.psi", "\nTyped.psi\n\n  \nOther.psi\n\n"):
            self.assertEqual(audit.read_declared(build.declared(content)), ["Typed.psi", "Other.psi"], repr(content))
        self.assertEqual(audit.read_declared(build.declared("")), [])
        code, said = self.run_tool(build, extra=("--declared", build.declared("\nTyped.psi\n\n")))
        self.assertEqual(code, 0, said)
        self.assertEqual([line.split()[0] for line in said.splitlines() if line.startswith("typed ")], ["typed"])

    def test_a_line_of_the_declared_list_that_is_not_a_plain_package_file_name_is_refused(self):
        build = Build().package("Typed", "typed", "typed.json")
        for bad in ("../Typed.psi", "sub/Typed.psi", "/abs/Typed.psi", "..", "..psi", ".psi", "Typed", "Typed.psi Other.psi", "# Typed.psi"):
            path = build.declared("Typed.psi\n" + bad + "\n")
            with self.assertRaises(ValueError, msg=bad) as refused:
                audit.read_declared(path)
            self.assertIn("line 2 is not the plain name of a package file", str(refused.exception))
            self.assertIn(bad, str(refused.exception))
            err, sys.stderr = sys.stderr, io.StringIO()
            try:
                code, said = self.run_tool(build, extra=("--declared", path))
                message = sys.stderr.getvalue()
            finally:
                sys.stderr = err
            self.assertEqual((code, said), (2, ""), bad)
            self.assertIn("not the plain name of a package file", message)


if __name__ == "__main__":
    unittest.main()

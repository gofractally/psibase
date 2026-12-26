#!/usr/bin/env python3
"""A check of compare.py's own rule for a case whose report holds the size
of a stored block (`STORED_BYTES_DIFFER`) and for a case named as passed by
the Rust tester only (`RUST_ONLY`), by a run of the rules on reports made
here. No tester is run.

On a chain the rule is consulted only when the two C++ runs of the case
agree, and for "pages of large blocks are cut short" they mostly do not
(the C++ number moves with the times in the block), so the comparison of
the build's modules does not show whether the line for that case is there
and does what it says. This does: the case's report with the C++ size the
same in both runs and the Rust size another (the left side of
`> 7340032`, Explorer-test.cpp:410) is

  * equal, and listed as allowed, with the line;
  * different without the line;
  * varying (and not looked up) when the two C++ runs differ.

A case named in `RUST_ONLY` is counted as named when the Rust tester passes
it and the C++ tester, in both runs, does not; it is different when the C++
tester passes it (the line is to go), when the Rust tester does not pass
it, and, without the line, as any case whose verdicts differ.

A case named in `RUN_DEPENDENT_LINES` prints a value the test makes anew in
every run (a count over keys it draws, a time it measures, an id). Its line
of the named form may differ between the C++ and the Rust run when the two
C++ runs happened to agree on it; a line of any other form may not, nor
the verdict, nor the number of lines. The three cases of the list are
checked with their own lines as the testers wrote them (issues 2773, 3077).

    compare_selftest.py

Exit status: 0 if all of it holds, 1 otherwise.
"""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import compare  # noqa: E402

MODULE = "Explorer-test.wasm"
CASE = "pages of large blocks are cut short"


def report(size):
    """What a tester writes for the case (Catch2's XML reporter with
    successes shown), with `size` the stored size of the large block."""
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<Catch2TestRun name="Explorer-test.wasm">
  <TestCase name="{CASE}" tags="[explorer]" filename="Explorer-test.cpp" line="372">
    <Expression success="true" type="CHECK" filename="Explorer-test.cpp" line="410">
      <Original>
        huge.edges.front().node.size &gt; 7 * payloadSize
      </Original>
      <Expanded>
        {size} &gt; 7340032
      </Expanded>
    </Expression>
    <OverallResult success="true"/>
  </TestCase>
</Catch2TestRun>
"""


def verdicts(cpp, cpp2, rs, rust_only):
    """The rule for one case that the testers said `cpp`, `cpp2` and `rs`
    of ("pass", "fail", "cut", or None for a tester it did not run under)."""
    by_name = {CASE: {t: (v, [f"<{v}>"]) for t, v in (("cpp", cpp), ("cpp2", cpp2), ("rs", rs)) if v}}
    return compare.classify(MODULE, [CASE], by_name, None, rust_only)


def classify(cpp, cpp2, rs, stored_bytes_differ=None):
    by_name = {}
    order = []
    for tester, size in (("cpp", cpp), ("cpp2", cpp2), ("rs", rs)):
        for name, verdict, lines in compare.cases(report(size)):
            if name not in by_name:
                by_name[name] = {}
                order.append(name)
            by_name[name][tester] = (verdict, lines)
    assert order == [CASE], order
    return compare.classify(MODULE, order, by_name, stored_bytes_differ)[:4]


def main():
    failures = []

    def check(ok, text):
        print(("ok    " if ok else "FAIL  ") + text, flush=True)
        if not ok:
            failures.append(text)

    # the reports are read as different where the sizes are
    same = classify(7340930, 7340930, 7340930)
    check(same == (1, [], [], 0), f"the same size under every tester: equal, nothing allowed ({same})")

    equal, different, allowed, varying = classify(7340930, 7340930, 7341010)
    check((MODULE, CASE) in compare.STORED_BYTES_DIFFER, "STORED_BYTES_DIFFER has the line for the case")
    check(equal == 1 and different == [] and varying == 0 and [a["case"] for a in allowed] == [CASE],
          f"C++ 7340930 twice, Rust 7341010, with the line: equal and allowed (equal {equal}, different {different}, allowed {allowed}, varying {varying})")
    check(bool(allowed) and "7340930" in allowed[0]["first"]["cpp"] and "7341010" in allowed[0]["first"]["rs"],
          "and what is allowed is the line of the two sizes")

    without = compare.STORED_BYTES_DIFFER - {(MODULE, CASE)}
    equal, different, allowed, varying = classify(7340930, 7340930, 7341010, without)
    check(equal == 0 and allowed == [] and varying == 0 and [d["case"] for d in different] == [CASE],
          f"the same without the line: different (equal {equal}, different {different}, allowed {allowed}, varying {varying})")

    for stored in (None, without):
        equal, different, allowed, varying = classify(7340930, 7340941, 7341010, stored)
        check(varying == 1 and equal == 1 and different == [] and allowed == [],
              f"the two C++ runs differ ({'with' if stored is None else 'without'} the line): varying, the line that varies is not compared "
              f"(equal {equal}, different {different}, allowed {allowed}, varying {varying})")

    # the cases named as passed by the Rust tester only
    named = {(MODULE, CASE): "a reason"}
    for cpp, cpp2 in (("fail", "fail"), ("cut", "cut"), ("fail", "cut")):
        equal, different, allowed, varying, only = verdicts(cpp, cpp2, "pass", named)
        check(equal == 0 and different == [] and allowed == [] and varying == 0
              and [(d["case"], d["reason"], d["rs"]) for d in only] == [(CASE, "a reason", "pass")],
              f"named, C++ {cpp} and {cpp2}, Rust pass: named with its reason, in no other count "
              f"(equal {equal}, different {different}, named {only})")
    for cpp, cpp2, rs, why in (("pass", "pass", "pass", "the C++ tester passes it"),
                               ("pass", "fail", "pass", "one C++ run passes it"),
                               ("fail", "fail", "fail", "the Rust tester fails it"),
                               ("cut", "cut", "cut", "the Rust tester stops in it"),
                               ("fail", "fail", None, "the Rust tester did not run it"),
                               (None, None, "pass", "the C++ tester did not run it")):
        equal, different, allowed, varying, only = verdicts(cpp, cpp2, rs, named)
        check(equal == 0 and only == [] and [d["case"] for d in different] == [CASE],
              f"named, and {why}: different (equal {equal}, different {different}, named {only})")
    equal, different, allowed, varying, only = verdicts("fail", "fail", "pass", {})
    check(equal == 0 and only == [] and [d["case"] for d in different] == [CASE],
          f"C++ fail, Rust pass, without the line: different (equal {equal}, different {different}, named {only})")
    equal, different, allowed, varying, only = verdicts("pass", "pass", "pass", {})
    check(equal == 1 and only == [] and different == [],
          f"passed by all, without the line: equal (equal {equal}, different {different}, named {only})")
    check(all(reason.strip() for reason in compare.RUST_ONLY.values()), "every line of RUST_ONLY has its reason")
    check(not (set(compare.RUST_ONLY) & compare.STORED_BYTES_DIFFER), "no case is in both lists")

    # a case whose report holds values made from the vault's random key
    def keyed(cpp, cpp2, rs, random_key_differ):
        by_name = {CASE: {"cpp": cpp, "cpp2": cpp2, "rs": rs}}
        return compare.classify(MODULE, [CASE], by_name, set(), {}, random_key_differ)
    random_key = {(MODULE, CASE): "what"}
    a, b, c = ("pass", ["k1", "-10", "x"]), ("pass", ["k2", "-10", "x"]), ("pass", ["k3", "-104", "x"])
    equal, different, allowed, varying, only = keyed(a, b, c, random_key)
    check(equal == 1 and different == [] and varying == 1 and [d["case"] for d in allowed] == [CASE]
          and "what" in allowed[0].get("why", "") and allowed[0]["first"]["cpp"] == "-10",
          f"a value the same in both C++ runs and another in the Rust run, with the line: allowed, with why "
          f"(equal {equal}, different {different}, allowed {allowed})")
    equal, different, allowed, varying, only = keyed(a, b, c, {})
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"the same without the line: different (equal {equal}, different {different})")
    equal, different, allowed, varying, only = keyed(a, b, ("fail", c[1]), random_key)
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"with the line and another verdict: different (equal {equal}, different {different})")
    equal, different, allowed, varying, only = keyed(a, b, ("pass", c[1] + ["more"]), random_key)
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"with the line and a report of another length: different (equal {equal}, different {different})")

    # a case whose report holds a value the test makes anew in every run:
    # its lines of the named form may differ, and no other line
    def run_dependent(cpp, cpp2, rs, lines, module=MODULE, case=CASE, verdict="pass"):
        by_name = {case: {"cpp": ("pass", cpp), "cpp2": ("pass", cpp2), "rs": (verdict, rs)}}
        return compare.classify(module, [case], by_name, set(), {}, {}, lines)
    form = {(MODULE, CASE): (r"count x\d+", "what moves")}
    a, c = ["a", "count x999", "z"], ["a", "count x1010", "z"]
    equal, different, allowed, varying, only = run_dependent(a, a, c, form)
    check(equal == 1 and different == [] and varying == 0 and [d["case"] for d in allowed] == [CASE]
          and "what moves" in allowed[0].get("why", "") and allowed[0]["first"]["cpp"] == "count x999"
          and allowed[0]["first"]["rs"] == "count x1010",
          f"a count the same in both C++ runs and another in the Rust run, with the line: allowed, with why "
          f"(equal {equal}, different {different}, allowed {allowed})")
    equal, different, allowed, varying, only = run_dependent(a, a, c, {})
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"the same without the line: different (equal {equal}, different {different})")
    equal, different, allowed, varying, only = run_dependent(a, a, ["a", "count x1010", "y"], form)
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE]
          and different[0]["first"] == {"line": 2, "cpp": "z", "rs": "y"},
          f"with the line, and a line of another form differs too: different, and that line is named "
          f"(equal {equal}, different {different})")
    equal, different, allowed, varying, only = run_dependent(a, a, ["a", "count many", "z"], form)
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"with the line, and the Rust line is not of the form: different (equal {equal}, different {different})")
    equal, different, allowed, varying, only = run_dependent(["a", "count many", "z"], ["a", "count many", "z"], c, form)
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"with the line, and the C++ line is not of the form: different (equal {equal}, different {different})")
    equal, different, allowed, varying, only = run_dependent(a, a, ["a", "count x1010 and more", "z"], form)
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"with the line, and the form is only the start of the Rust line: different (equal {equal}, different {different})")
    equal, different, allowed, varying, only = run_dependent(a, a, c, form, verdict="fail")
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"with the line and another verdict: different (equal {equal}, different {different})")
    equal, different, allowed, varying, only = run_dependent(a, a, c + ["more"], form)
    check(equal == 0 and allowed == [] and [d["case"] for d in different] == [CASE],
          f"with the line and a report of another length: different (equal {equal}, different {different})")
    equal, different, allowed, varying, only = run_dependent(a, ["a", "count x1003", "z"], c, form)
    check(equal == 1 and different == [] and allowed == [] and varying == 1,
          f"the two C++ runs differ in the count: varying, the line is not compared and nothing is allowed "
          f"(equal {equal}, different {different}, allowed {allowed}, varying {varying})")
    equal, different, allowed, varying, only = run_dependent(a, a, a, form)
    check(equal == 1 and different == [] and allowed == [] and varying == 0,
          f"the same count under every tester: equal, nothing allowed (equal {equal}, allowed {allowed})")

    # the three cases of the list, each with its own lines as the testers
    # wrote them: (module, case, C++ line of both runs, Rust line, a line of
    # the case that is not of the form, the same line with another value)
    seen = [
        ("psibase-tests.wasm", "P-256 verifiers agree: generated cases",
         'reasons given by verify-r1: "invalid public key" x999 "signature invalid" x3481',
         'reasons given by verify-r1: "invalid public key" x1010 "signature invalid" x3470',
         "compressed point with an arbitrary x: 0 accepted, 160 rejected",
         "compressed point with an arbitrary x: 1 accepted, 159 rejected"),
        ("psibase-tests.wasm", "P-256 verifiers agree: generated cases",
         'reasons given by verify-br1: "invalid public key" x367 "signature invalid" x4113',
         'reasons given by verify-br1: "invalid public key" x378 "signature invalid" x4102',
         "generated P-256 cases: 4480 cases, 80 accepted by both, 4400 rejected by both, 0 disagreements, 0 unexpected decisions",
         "generated P-256 cases: 4480 cases, 80 accepted by both, 4399 rejected by both, 1 disagreements, 0 unexpected decisions"),
        ("psibase-tests.wasm", "verifiers: time of one verification in its own transaction",
         "verify-k1                                   236      252",
         "verify-k1                                   229      244",
         "one verification in its own transaction, microseconds, 300 interleaved rounds",
         "one verification in its own transaction, microseconds, 200 interleaved rounds"),
        ("psibase-tests.wasm", "verifiers: time of one verification in its own transaction",
         "verify-r1 code, not pre-initialized        1590     1627",
         "verify-r1 code, not pre-initialized        1594     1633",
         '<OverallResult success="true"/>',
         '<OverallResult success="true" skips="1"/>'),
        ("psibase-tests.wasm", "verifiers: time of one verification in its own transaction",
         "564 &lt; 1590",
         "559 &lt; 1594",
         "ready.front() &lt; unprepared.front()",
         "ready.front() &lt; unprepared.back()"),
        ("Transact-test.wasm", "push_transaction: a transaction this node knows to be in a block is answered at once",
         '"4b4f2407e6127ec2063135185e4bb951765af1db48f12e47ae97384540555724"',
         '"79ca021f62a81a8747b344fc2e34debe016a8faafab419325e82a322475c17e2"',
         'answer-&gt;outcome == "ok"',
         'answer-&gt;outcome == "failed"'),
    ]
    for module, case, cpp_line, rs_line, other, other_changed in seen:
        check((module, case) in compare.RUN_DEPENDENT_LINES, f"RUN_DEPENDENT_LINES has the line for {case!r}")
        a, c = ["<first>", cpp_line, other], ["<first>", rs_line, other]
        equal, different, allowed, varying, only = run_dependent(a, a, c, None, module, case)
        check(equal == 1 and different == [] and [d["case"] for d in allowed] == [case]
              and allowed[0]["first"] == {"line": 1, "cpp": cpp_line, "rs": rs_line} and allowed[0].get("why", "").strip() != "",
              f"{case!r}: {cpp_line!r} in both C++ runs and {rs_line!r} in the Rust run: allowed, with why "
              f"(equal {equal}, different {different}, allowed {allowed})")
        equal, different, allowed, varying, only = run_dependent(a, a, ["<first>", rs_line, other_changed], None, module, case)
        check(equal == 0 and allowed == [] and [d["case"] for d in different] == [case]
              and different[0]["first"] == {"line": 2, "cpp": other, "rs": other_changed},
              f"{case!r}: and {other!r} against {other_changed!r}: different, that line named "
              f"(equal {equal}, different {different})")
    check({(m, c) for m, c, *_ in seen} == set(compare.RUN_DEPENDENT_LINES),
          "every case of RUN_DEPENDENT_LINES is checked here with a line of its own")
    check(all(form.strip() and what.strip() for form, what in compare.RUN_DEPENDENT_LINES.values()),
          "every line of RUN_DEPENDENT_LINES has its form and what moves")
    lists = [set(compare.RUN_DEPENDENT_LINES), set(compare.RANDOM_KEY_DIFFER), set(compare.RUST_ONLY),
             set(compare.STORED_BYTES_DIFFER)]
    check(sum(len(x) for x in lists) == len(set().union(*lists)), "no case is in two of the four lists")

    print("PASSED" if not failures else f"FAILED: {len(failures)}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

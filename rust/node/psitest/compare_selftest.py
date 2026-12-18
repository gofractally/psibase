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

    print("PASSED" if not failures else f"FAILED: {len(failures)}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())

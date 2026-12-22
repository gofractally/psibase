#!/usr/bin/env python3
"""Runs test modules under two testers and compares them per Catch2 test case.

The differential acceptance test of plan T30: every `*-test.wasm` and
`psibase-tests.wasm` of a C++ build directory is run under the C++ `psitest`
of that build and under `psitest-rs`, with the same arguments, and the two
runs are compared:

* per test case: pass / fail must be equal, and the case's report equal up to
  timings and addresses. The report is Catch2's XML (`-r xml -s`): every
  assertion with its expansion, every section, every message.
* per module: the exit status, and the tester's own log on standard error
  (`-v`, as CTest runs the modules), up to time stamps and durations.

A case that fails under both testers the same way is equal.

Some tests are not deterministic themselves (they make keys from the
system's random numbers, measure a time, or print a value made from
something the tester draws at random). Such a case is compared by name and
by nothing else: it is in one of the lists below, each line with its reason,
and for a listed case the verdict must be equal and the lines of the report
may differ.

* `STORED_BYTES_DIFFER`: the report holds the size of a block log row.
* `RANDOM_KEY_DIFFER`: the report holds values made from the vault's random
  key (the reports must also be of the same length).
* `VARIES`: the report is another in every run of one tester for the reason
  the line gives (a measured time, say).

The C++ tester still runs every module twice, and what the two runs show is
a report and decides nothing in a case's favour: a case whose report differs
between the two C++ runs and is in no list is DIFFERENT, with the line that
varied and the entry to add ("name it in VARIES with its reason, or make the
test print the same in every run"). A line is never left out of the
comparison because the two C++ runs happened to differ on it: before, a
value that varies was compared whenever the two C++ runs happened to print
the same and the Rust run another, and the result was red by chance
(gofractally/psibase#3077). `varying` counts the cases whose two C++ reports
differ, listed or not.

The build directory is never written to: each tester runs in a scratch
directory that mirrors it with symbolic links, and the Rust tester is copied
there next to a link to the build's `share` (a tester finds the packages a
test chain boots from under its own executable's directory).

    compare.py --build "$PSINODE_CPP_BUILD" \
        --rs rust/node/target/release/psitest-rs \
        --out /tmp/psitest-rs-cmp [--time-limit 1200] [module.wasm ...]

Exit status: 0 if every case of every module is equal, 1 otherwise.
"""

import argparse
import html
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time


# Cases whose report holds the size of a row of the block log. The stored
# block is a format and not consensus (doc/consensus/block-sections.md,
# section 11): the bytes a node stores for a block, and so their number,
# need not be the same between the two implementations. For exactly these
# cases the verdict must still be equal; the lines of the report may differ.
# (Module, case.)
STORED_BYTES_DIFFER = {
    ("Explorer-test.wasm", "a block's header, id and sizes"),
    ("Explorer-test.wasm", "every block of the chain in one query"),
    # A block of seven 1 MiB transactions: its subjectiveData part (144
    # bytes) is deflated by the C++ tester's writer and stored as it is by
    # the Rust tester's, about 80 bytes apart; the C++ number also moves
    # from run to run with the times in that part.
    ("Explorer-test.wasm", "pages of large blocks are cut short"),
    ("Db-test.wasm", "the header of a row is read without its body"),
}


# Cases whose report holds values made from the key of the chain's vault.
# Each tester draws that key at random for each chain, so these values are
# another in every run. For exactly these cases the verdict must be equal
# and the reports of the same length; their lines may differ.
# (Module, case) -> what in the report is made from the key.
RANDOM_KEY_DIFFER = {
    ("XKeys-test.wasm", "a node-local service signs as an account with its key in the node's vault"):
        "the key, and for each of 128 signatures the result of memcmp(s, half the order) (XKeys-test.cpp:107)",
}

# Cases whose report is another in every run of the same tester, each with
# what in it varies. For exactly these cases the verdict must be equal; the
# lines of the report are not compared. This list, and not whether two runs
# happened to differ, is what lets a report vary: a case that varies between
# the two C++ runs and is not named here (or in one of the two lists above)
# is different (gofractally/psibase#3077). A test that can print the same in
# every run should be made to, and not be named here.
# (Module, case) -> what varies.
VARIES = {
    ("psibase-tests.wasm", "verifiers: time of one verification in its own transaction"):
        "the measured microseconds of each verifier, printed and in the expansions of the two CHECKs "
        "that compare them (test_verifier_differential.cpp)",
}

# Cases the Rust tester passes and the C++ tester is known not to, each with
# why. For exactly these cases the verdicts are to be as the list says: pass
# under psitest-rs, and not pass (failed, or stopped at a REQUIRE) under the
# C++ tester in both of its runs. Their reports are not compared. A case of
# the list that the C++ tester passes is reported as different, so that the
# line is taken out when what it waits on is there; a case the Rust tester
# does not pass is different as any other.
# (Module, case) -> reason.
PASSKEY_VAULT = ("Rust only: the case enrols or signs in with a passkey, which makes or unlocks "
                 "the node's vault; the C++ tester's test vault has no passkeys (TestVault.hpp)")
FILES_REPLY = ("waits on the C++ files reply (paused): the C++ HttpSocket takes no reply that is "
               "a file of the store (\"Invalid flags for HttpSocket: 2\"), as psinode_test_file_store")
RUST_ONLY = {
    ("XAdmin-test.wasm", "x-admin: where a request comes from makes it an admin's only on a test node's socket"): PASSKEY_VAULT,
    ("XAdmin-test.wasm", 'x-admin login: a node that listens on TCP starts only with a passkey or the means to enrol one'): PASSKEY_VAULT,
    ("XAdmin-test.wasm", 'x-admin login: whether visitors must sign in is set by the admin page and nobody else'): PASSKEY_VAULT,
    ("XAdmin-test.wasm", 'x-http: with nothing set visitors must sign in, except on a test node; what an admin sets is what counts on both'): PASSKEY_VAULT,
    ("XAdmin-test.wasm", "x-admin login: the admin's cookie counts only on a request of the admin page's own"): PASSKEY_VAULT,
    ("XAdmin-test.wasm", 'x-admin login: a sign-in that was begun is finished, however many others begin after it'): PASSKEY_VAULT,
    ("XAdmin-test.wasm", "x-http: x-admin's own server is not taken away or pointed elsewhere"): PASSKEY_VAULT,
    ("XAdmin-test.wasm", 'x-admin hand-over: the touch is spent at the begin, and the keys are taken only with a proof for this request'): PASSKEY_VAULT,
    ("XAdmin-test.wasm", "x-admin vault: a grant is not made or redeemed by a browser's request"): PASSKEY_VAULT,
    ("XAdmin-test.wasm", "x-admin vault: a sign-in with the passkey unlocks the node's vault"): PASSKEY_VAULT,
    ("XAdmin-test.wasm", 'x-admin vault: a second passkey waits until a passkey that unlocks the vault approves it'): PASSKEY_VAULT,
    ("XAdmin-test.wasm", "x-admin vault: a chain account appointed as admin reads the vault's state and nothing more"): PASSKEY_VAULT,
    ("XAdmin-test.wasm", 'x-admin vault: a passkey that gives its secret when it is made unlocks the vault with the enrolment, in one touch'): PASSKEY_VAULT,
    ("XAdmin-test.wasm", 'x-admin vault: an enrolment the vault refuses still enrols, and says what the vault said'): PASSKEY_VAULT,
    ("XAdmin-test.wasm", "x-admin vault: a service's secret is set and removed with a touch of the passkey, and is never said back"): PASSKEY_VAULT,
    ("XIpfs-test.wasm", 'x-ipfs: a block is stored only under the id of its bytes'): FILES_REPLY,
    ("XIpfs-test.wasm", 'x-ipfs: a larger file is uploaded in parts, in order, each checked'): FILES_REPLY,
    ("XIpfs-test.wasm", 'x-ipfs: files and directories are served from the file store'): FILES_REPLY,
    ("XIpfs-test.wasm", 'x-ipfs: a file of more than 1024 parts is the tree the IPFS tools build'): FILES_REPLY,
    ("XIpfs-test.wasm", "x-ipfs: what it serves never runs as a page of the node's host"): FILES_REPLY,
    ("XIpfs-test.wasm", "x-ipfs: the node's administrator stores, and nobody else until storing is charged for"): FILES_REPLY,
}


def mirror(build, where):
    """A directory with a link to every entry of the build directory."""
    os.makedirs(where, exist_ok=True)
    for name in os.listdir(build):
        link = os.path.join(where, name)
        if not os.path.lexists(link):
            os.symlink(os.path.join(build, name), link)
    return where


def run(command, cwd, out, err, limit, env):
    """Runs one tester. Returns (exit status or 'timeout', seconds)."""
    start = time.time()
    with open(out, "wb") as o, open(err, "wb") as e:
        child = subprocess.Popen(command, cwd=cwd, stdout=o, stderr=e, env=env,
                                 stdin=subprocess.DEVNULL, start_new_session=True)
        try:
            status = child.wait(timeout=limit)
        except subprocess.TimeoutExpired:
            # Only this child and what it started (its own session).
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            child.wait()
            status = "timeout"
    return status, time.time() - start


NORMALIZE = [
    (re.compile(r'durationInSeconds="[^"]*"'), 'durationInSeconds="T"'),
    (re.compile(r"\b0x[0-9a-fA-F]{6,}\b"), "0xADDR"),
    (re.compile(r"\b\d+(\.\d+)? ?(µs|us|ms|ns)\b"), "N us"),
    (re.compile(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?Z"), "TIME"),
    # A temporary chain's directory
    (re.compile(r"/(tmp|var/folders)/[^\s\"<]*"), "/TMP"),
]


def normalize(text):
    for pattern, replacement in NORMALIZE:
        text = pattern.sub(replacement, text)
    return text


CASE = re.compile(r'<TestCase name="([^"]*)"')
RESULT = re.compile(r'<OverallResult success="(true|false)"')


def cases(xml):
    """[(name, 'pass' | 'fail' | 'cut', normalized lines)] in order.

    Read by line, not with an XML parser: a run that ends in the middle of a
    case (the tester stopped) leaves a document that is not well formed, and
    the case it stopped in is what matters then."""
    found = []
    name, lines, result = None, [], None
    for line in xml.splitlines():
        start = CASE.search(line)
        if start and name is None:
            name, lines, result = start.group(1), [], None
        if name is not None:
            lines.append(normalize(line.strip()))
            done = RESULT.search(line)
            if done and line.strip().startswith("<OverallResult "):
                result = "pass" if done.group(1) == "true" else "fail"
            if "</TestCase>" in line:
                found.append((name, result or "cut", lines))
                name = None
    if name is not None:
        found.append((name, "cut", lines))
    return found


def first_difference(a, b):
    for i, (x, y) in enumerate(zip(a, b)):
        if x != y:
            return i, x, y
    if len(a) != len(b):
        i = min(len(a), len(b))
        return i, a[i] if i < len(a) else "<end>", b[i] if i < len(b) else "<end>"
    return None


def log_lines(text):
    return [normalize(line) for line in text.splitlines()]


HASH = re.compile(r"\b[0-9A-Fa-f]{64}\b")


def compare_logs(cpp, cpp2, rs):
    """The testers' own logs (standard error).

    A block's id depends on what its producer measured (the CPU time of a
    transaction is in the block), so from the first block a test makes, ids
    differ between any two runs, of the same tester too. Two measures that
    do not depend on that:

    * `log_prefix`: how many leading lines are equal, ids included (the
      blocks that boot a chain have nothing measured in them);
    * `log_records`: the records as a multiset, with every hash replaced:
      which record kinds one tester wrote and the other did not, and how
      many of each. The same is computed between the two C++ runs: a kind
      that varies there (a record of another thread, whose timing decides
      whether it is written) is the C++ tool's own variation."""
    def prefix(a, b):
        n = 0
        for x, y in zip(a, b):
            if x != y:
                break
            n += 1
        return n

    def kinds(lines):
        counts = {}
        for line in lines:
            kind = HASH.sub("HASH", line)
            # What follows a block's id is its header: all hashes and times.
            kind = re.sub(r"(Produced block HASH).*", r"\1", kind)
            counts[kind] = counts.get(kind, 0) + 1
        return counts

    def multiset_difference(a, b):
        only = []
        for kind in sorted(set(a) | set(b)):
            if a.get(kind, 0) != b.get(kind, 0):
                only.append({"record": kind[:300], "cpp": a.get(kind, 0), "other": b.get(kind, 0)})
        return only

    k_cpp, k_cpp2, k_rs = kinds(cpp), kinds(cpp2), kinds(rs)
    against_rs = multiset_difference(k_cpp, k_rs)
    own = multiset_difference(k_cpp, k_cpp2)
    own_kinds = {d["record"] for d in own}
    return {
        "log_lines": {"cpp": len(cpp), "cpp2": len(cpp2), "rs": len(rs)},
        "log_prefix": {"cpp_rs": prefix(cpp, rs), "cpp_cpp2": prefix(cpp, cpp2)},
        "log_equal": not against_rs,
        "log_records_different": against_rs,
        "log_records_cpp_varies": sorted(own_kinds),
    }


def spec_of(case_name):
    """The Catch2 test specification that selects exactly this case."""
    text = html.unescape(case_name)
    return "".join("\\" + c if c in ',[]\\"' else c for c in text)


def run_testers(name, args, tag, opts, env, reuse):
    """Runs the three testers. Returns ({tester: (status, seconds)},
    {tester: (cases, log lines, raw log)})."""
    runs, outputs = {}, {}
    for tester, binary, cwd in (("cpp", opts.cpp, opts.cpp_cwd), ("cpp2", opts.cpp, opts.cpp_cwd),
                                ("rs", opts.rs_bin, opts.rs_cwd)):
        out = os.path.join(opts.out, f"{name}{tag}.{tester}.out")
        err = os.path.join(opts.out, f"{name}{tag}.{tester}.err")
        if reuse and tester != "rs" and os.path.exists(out + ".status"):
            status, seconds = json.load(open(out + ".status"))
        else:
            command = [binary] + opts.tester_args + [name] + args
            status, seconds = run(command, cwd, out, err, opts.time_limit, env)
            json.dump([status, seconds], open(out + ".status", "w"))
        runs[tester] = {"status": status, "seconds": round(seconds, 1)}
        with open(out, errors="replace") as f:
            xml = f.read()
        with open(err, errors="replace") as f:
            log = f.read()
        outputs[tester] = (cases(xml), log_lines(log), log)
    return runs, outputs


def first_difference_of(cpp, cpp2, rs):
    """The first difference between the C++ report and the Rust report; of
    a line the two C++ runs agree on, if there is one (that is the line a
    list is there for when the rest varies anyway)."""
    same = cpp2 is not None and len(cpp) == len(cpp2)
    for i, (x, y) in enumerate(zip(cpp, rs)):
        if x != y and same and cpp2[i] == x:
            return i, x, y
    return first_difference(cpp, rs)


def classify(name, order, by_name, stored_bytes_differ=None, rust_only=None, random_key_differ=None, varies=None):
    """The cases of module `name`, each with what every tester said of it
    (`by_name[case][tester] = (verdict, lines)`): how many are equal, which
    differ, which differ and are allowed to by a list, how many vary between
    the two C++ runs, and which are as `rust_only` (by default RUST_ONLY)
    names them: passed by the Rust tester and not by the C++ tester. Those
    are in no other count.

    A report may differ only for a case of a list: `stored_bytes_differ`
    (by default STORED_BYTES_DIFFER), `random_key_differ` (RANDOM_KEY_DIFFER;
    the reports must be of the same length) or `varies` (VARIES). The
    verdicts of such a case must still be equal. What the two C++ runs say
    of each other lets nothing pass: a case whose two C++ reports differ and
    that is in no list is different, whatever the Rust tester printed."""
    if stored_bytes_differ is None:
        stored_bytes_differ = STORED_BYTES_DIFFER
    if rust_only is None:
        rust_only = RUST_ONLY
    if random_key_differ is None:
        random_key_differ = RANDOM_KEY_DIFFER
    if varies is None:
        varies = VARIES
    equal, different, varying = 0, [], 0
    allowed = []
    named = []
    for key in order:
        cpp = by_name[key].get("cpp")
        cpp2 = by_name[key].get("cpp2")
        rs = by_name[key].get("rs")
        if (name, key) in rust_only:
            said = {t: (v[0] if v else "absent") for t, v in (("cpp", cpp), ("cpp2", cpp2), ("rs", rs))}
            cpp_said = said["cpp"] if said["cpp"] == said["cpp2"] else f"{said['cpp']} / {said['cpp2']}"
            if said["rs"] == "pass" and said["cpp"] in ("fail", "cut") and said["cpp2"] in ("fail", "cut"):
                named.append({"case": key, "cpp": cpp_said, "rs": said["rs"], "reason": rust_only[(name, key)]})
            elif said["rs"] == "pass" and "pass" in (said["cpp"], said["cpp2"]):
                different.append({"case": key, "cpp": cpp_said, "rs": said["rs"],
                                  "first": "the case is named as one the C++ tester does not pass (RUST_ONLY), "
                                           "and it passes: take its line out"})
            else:
                different.append({"case": key, "cpp": cpp_said, "rs": said["rs"],
                                  "first": "the case is named as one only the Rust tester passes (RUST_ONLY), "
                                           "and that is not what the testers said"})
            continue
        if cpp is None or rs is None:
            different.append({"case": key, "cpp": cpp[0] if cpp else "absent",
                              "rs": rs[0] if rs else "absent",
                              "first": "the case ran under one tester only"})
            continue
        # What the two C++ runs say of each other: a report, kept with the
        # case's record. It makes no case equal.
        cpp_runs = None
        if cpp2 is not None and cpp[1] != cpp2[1]:
            varying += 1
            own = first_difference(cpp[1], cpp2[1])
            cpp_runs = {"line": own[0], "cpp": own[1], "cpp2": own[2]}
        if cpp2 is not None and cpp[0] != cpp2[0]:
            different.append({"case": key, "cpp": f"{cpp[0]} / {cpp2[0]} (varies)", "rs": rs[0],
                              "first": "the C++ tester's two runs of this case differ in verdict",
                              "cpp_runs": cpp_runs})
            continue
        if cpp[0] != rs[0]:
            diff = first_difference(cpp[1], rs[1])
            different.append({"case": key, "cpp": cpp[0], "rs": rs[0],
                              "first": {"line": diff[0], "cpp": diff[1], "rs": diff[2]} if diff else None})
            continue
        if cpp[1] == rs[1] and cpp_runs is None:
            equal += 1
            continue
        # The same verdict, and a report that differs: between the testers,
        # between the two C++ runs, or both. Equal only by a list.
        why = None
        if (name, key) in stored_bytes_differ:
            # (see STORED_BYTES_DIFFER; main() has the words for it)
            why = ""
        elif ((name, key) in random_key_differ and len(cpp[1]) == len(rs[1])
              and (cpp2 is None or len(cpp[1]) == len(cpp2[1]))):
            why = "made from the vault's random key: " + random_key_differ[(name, key)]
        elif (name, key) in varies:
            why = "varies in every run: " + varies[(name, key)]
        if why is not None:
            diff = first_difference_of(cpp[1], cpp2[1] if cpp2 else None, rs[1])
            entry = {"case": key,
                     "first": {"line": diff[0], "cpp": diff[1], "rs": diff[2]} if diff else None}
            if why:
                entry["why"] = why
            if cpp_runs is not None:
                entry["cpp_runs"] = cpp_runs
            allowed.append(entry)
            equal += 1
        elif cpp_runs is not None:
            different.append({"case": key, "cpp": cpp[0], "rs": rs[0],
                              "first": f"the report of this case varies between the two C++ runs (line {cpp_runs['line']}) "
                                       "and the case is in no list: name it in VARIES with its reason, or make the "
                                       f"test print the same in every run. The entry: ({name!r}, {key!r}): \"<what varies>\",",
                              "cpp_runs": cpp_runs})
        else:
            diff = first_difference(cpp[1], rs[1])
            different.append({"case": key, "cpp": cpp[0], "rs": rs[0],
                              "first": {"line": diff[0], "cpp": diff[1], "rs": diff[2]}})
    return equal, different, allowed, varying, named


def compare_module(module, args, opts, env):
    name = os.path.basename(module)
    result = {"module": name}
    result["runs"], outputs = run_testers(name, args, "", opts, env, opts.reuse)

    cpp_cases, cpp_log, cpp_raw = outputs["cpp"]
    cpp2_cases, cpp2_log, _ = outputs["cpp2"]
    rs_cases, rs_log, rs_raw = outputs["rs"]
    by_name = {}
    order = []
    for tester, found in (("cpp", cpp_cases), ("cpp2", cpp2_cases), ("rs", rs_cases)):
        seen = {}
        for case_name, verdict, lines in found:
            # (Catch2 allows the same name once per tag set; number repeats.)
            n = seen.get(case_name, 0)
            seen[case_name] = n + 1
            key = case_name if n == 0 else f"{case_name} #{n + 1}"
            if key not in by_name:
                by_name[key] = {}
                order.append(key)
            by_name[key][tester] = (verdict, lines)

    # A test module ends at its first failed REQUIRE (it is built without
    # exceptions): the cases after it did not run. Each case a tester did
    # not get to is run by itself, under all testers, so that every case has
    # a result of its own.
    alone = [key for key in order
             if any(by_name[key].get(t, ("cut",))[0] == "cut" or t not in by_name[key] for t in ("cpp", "rs"))
             and " #" not in key]
    cut_at = [key for key in order
              if any(by_name[key].get(t, (None,))[0] == "cut" for t in ("cpp", "rs"))]
    result["cut_at"] = cut_at
    result["alone"] = []
    for index, key in enumerate(alone):
        if key in cut_at:
            # The case a run stopped in has its result: it is what stopped
            # the run.
            continue
        _, single = run_testers(name, [spec_of(key)] + args, f".case{index}", opts, env, False)
        for tester in ("cpp", "cpp2", "rs"):
            found = [c for c in single[tester][0] if c[0] == key]
            if found:
                by_name[key][tester] = (found[0][1], found[0][2])
            else:
                by_name[key].pop(tester, None)
        result["alone"].append(key)

    equal, different, allowed, varying, named = classify(name, order, by_name)
    result["cases"] = len(order)
    result["equal"] = equal
    result["different"] = different
    result["allowed"] = allowed
    result["varying"] = varying
    result["rust_only"] = named
    # The two testers end with the same status; or the Rust tester with 0
    # and the C++ tester not, where a case named Rust-only is why.
    result["status_equal"] = (result["runs"]["cpp"]["status"] == result["runs"]["rs"]["status"]
                              or (bool(named) and result["runs"]["rs"]["status"] == 0
                                  and result["runs"]["cpp"]["status"] != 0))
    result.update(compare_logs(cpp_log, cpp2_log, rs_log))
    # What a tester said last, if it did not end with status 0: the reason
    # a run stopped is there.
    for tester, raw in (("cpp", cpp_raw), ("rs", rs_raw)):
        if result["runs"][tester]["status"] != 0:
            tail = [line for line in raw.splitlines() if line.strip()][-3:]
            result["runs"][tester]["last"] = [line[:300] for line in tail]
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--build", required=True, help="the C++ build directory (read only)")
    parser.add_argument("--cpp", help="the C++ psitest (default: BUILD/psitest)")
    parser.add_argument("--rs", required=True, help="psitest-rs")
    parser.add_argument("--out", required=True, help="a scratch directory for outputs")
    parser.add_argument("--time-limit", type=float, default=1200, help="seconds per run (default 1200)")
    parser.add_argument("--tester-arg", action="append", default=None,
                        help="an option of the tester itself (default: -v, as CTest)")
    parser.add_argument("--reuse", action="store_true",
                        help="keep the C++ runs already in --out")
    parser.add_argument("--case", help="run only this Catch2 test specification")
    parser.add_argument("modules", nargs="*", help="modules (default: every *-test.wasm and psibase-tests.wasm)")
    opts = parser.parse_args()

    opts.build = os.path.abspath(os.path.expanduser(opts.build))
    opts.out = os.path.abspath(os.path.expanduser(opts.out))
    opts.cpp = os.path.abspath(os.path.expanduser(opts.cpp)) if opts.cpp else os.path.join(opts.build, "psitest")
    opts.tester_args = opts.tester_arg if opts.tester_arg is not None else ["-v"]
    os.makedirs(opts.out, exist_ok=True)
    opts.cpp_cwd = mirror(opts.build, os.path.join(opts.out, "cwd-cpp"))
    opts.rs_cwd = mirror(opts.build, os.path.join(opts.out, "cwd-rs"))
    # The Rust tester next to a link to the build's share/.
    home = os.path.join(opts.out, "rs-home")
    os.makedirs(home, exist_ok=True)
    opts.rs_bin = os.path.join(home, "psitest-rs")
    shutil.copy2(os.path.expanduser(opts.rs), opts.rs_bin)
    share = os.path.join(home, "share")
    if not os.path.lexists(share):
        os.symlink(os.path.join(opts.build, "share"), share)

    modules = opts.modules
    if not modules:
        modules = sorted(name for name in os.listdir(opts.build)
                         if name.endswith("-test.wasm") or name == "psibase-tests.wasm")
    # The same arguments for both: the XML report with every assertion, a
    # fixed seed (Catch2 prints it and shuffles nothing by default).
    args = ["-s", "-r", "xml", "--rng-seed", "1"]
    if opts.case:
        args = [opts.case] + args
    env = dict(os.environ)

    results = []
    all_equal = True
    print(f"{'module':28} {'cases':>5} {'equal':>5} {'diff':>4} {'vary':>4} {'rs only':>7}  status cpp/rs    seconds cpp/rs  log")
    for module in modules:
        result = compare_module(module, args, opts, env)
        results.append(result)
        runs = result["runs"]
        ok = not result["different"] and result["status_equal"]
        all_equal = all_equal and ok
        print(f"{result['module']:28} {result['cases']:5} {result['equal']:5} {len(result['different']):4} {result['varying']:4} "
              f"{len(result['rust_only']):7}  "
              f"{str(runs['cpp']['status']):>7}/{str(runs['rs']['status']):<7} "
              f"{runs['cpp']['seconds']:7}/{runs['rs']['seconds']:<7} "
              f"{'equal' if result['log_equal'] else str(len(result['log_records_different'])) + ' kinds differ'}"
              f" (prefix {result['log_prefix']['cpp_rs']}/{result['log_lines']['cpp']})", flush=True)
        for d in result["log_records_different"][:6]:
            varies = " (varies between C++ runs too)" if d["record"] in result["log_records_cpp_varies"] else ""
            print(f"    log: cpp {d['cpp']} rs {d['other']}{varies}: {d['record'][:200]}")
        for d in result["different"]:
            print(f"    DIFFERENT {d['case']!r}: cpp {d['cpp']}, rs {d['rs']}")
            first = d.get("first")
            if isinstance(first, dict):
                print(f"        line {first['line']}\n        cpp: {first['cpp'][:300]}\n        rs:  {first['rs'][:300]}")
            elif first:
                print(f"        {first}")
            own = d.get("cpp_runs")
            if own:
                print(f"        the two C++ runs, line {own['line']}\n        cpp:  {own['cpp'][:300]}\n        cpp2: {own['cpp2'][:300]}")
        for d in result["allowed"]:
            why = d.get("why", "the size of a stored block, block-sections.md section 11")
            where = f"line {d['first']['line']}" if d["first"] else "the testers' reports are equal"
            own = d.get("cpp_runs")
            print(f"    allowed ({why}) {d['case']!r}: {where}"
                  + (f"; the two C++ runs differ from line {own['line']}" if own else ""))
        reasons = []
        for d in result["rust_only"]:
            if d["reason"] not in reasons:
                reasons.append(d["reason"])
        for reason in reasons:
            cases_of = [d for d in result["rust_only"] if d["reason"] == reason]
            print(f"    Rust only, by name (RUST_ONLY), {len(cases_of)} cases: {reason}")
            for d in cases_of:
                print(f"        {d['case']!r}: cpp {d['cpp']}, rs {d['rs']}")
        for tester in ("cpp", "rs"):
            for line in runs[tester].get("last", []):
                print(f"    {tester} last: {line}")
        if result["alone"]:
            print(f"    a run stopped in {result['cut_at']}; {len(result['alone'])} cases after it were run one by one")
    json.dump(results, open(os.path.join(opts.out, "results.json"), "w"), indent=1)
    total = sum(r["cases"] for r in results)
    equal = sum(r["equal"] for r in results)
    allowed = sum(len(r["allowed"]) for r in results)
    named = sum(len(r["rust_only"]) for r in results)
    print(f"\n{len(results)} modules, {total} cases, {equal} equal ({allowed} of them allowed to differ in their report), "
          f"{named} named as passed by the Rust tester only, {total - equal - named} different; "
          f"details in {os.path.join(opts.out, 'results.json')}")
    return 0 if all_equal else 1


if __name__ == "__main__":
    sys.exit(main())

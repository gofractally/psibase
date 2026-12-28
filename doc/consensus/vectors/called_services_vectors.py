#!/usr/bin/env python3
"""What a privileged service is told by the host function `getCalledServices`
(../service-count.md, "What a privileged service is told"; ../host-api.md, section 10;
gofractally/psibase#3275), and the maker of the vector file beside it:

    called-services.json   sequences of calls in one execution, and for each the bytes the
                           asking service is told, or the words it is refused with

    called_services_vectors.py OUTPUT_DIRECTORY
    called_services_vectors.py --check [DIRECTORY]

It works the answers out from the rule as it is written below, not from a node program (it
imports no node's code): the file is a further reading of the rule, and each node's test makes
the calls of a case on a chain and compares what the service was told. `--check` writes
nothing: it compares what it would write with the file in DIRECTORY (the directory of this
program where none is given), byte for byte, and exits 1 where they differ.

Python 3, standard library only.
"""
import json
import os
import sys

FILE = "called-services.json"

# ---------------------------------------------------------------------------------------------
# The accounts
# ---------------------------------------------------------------------------------------------

PROBE = "probe"   # code that makes the calls a case gives it, and asks where the case says so
IDLE = "idle"     # code that does nothing when it is called

PRIVILEGED = "isPrivileged"
SUBJECTIVE = "allowSubjectiveMode"
CALLBACK = "allowCallbackMode"

ASKER = 0x0000000100000000
PLAIN = 0x0000000200000000
ASKER_IN_MODES = 0x0000000300000000
HIGH = 0xFF00000000000001
# (the second is below the first as a number and above it byte by byte: ff 00 against 00 01)
LOW = 0x0000000000000100
LOWER = 0x00000000000000FF
IN_MODES = 0x0000000000000300
INSIDE = 0x0000000000000400
MIDDLE = 0x0000000080000000
# 63 accounts more, for the execution that calls as many as any may
MANY = [0x0000000000001000 + n for n in range(63)]

# (number, code, the flags of its code row)
ACCOUNTS = [
    (ASKER, PROBE, [PRIVILEGED]),
    (PLAIN, PROBE, []),
    (ASKER_IN_MODES, PROBE, [PRIVILEGED, SUBJECTIVE, CALLBACK]),
    (HIGH, IDLE, []),
    (LOW, IDLE, []),
    (LOWER, IDLE, []),
    (IN_MODES, PROBE, [SUBJECTIVE, CALLBACK]),
    (INSIDE, IDLE, []),
    (MIDDLE, PROBE, []),
] + [(number, IDLE, []) for number in MANY]

# The limit of the chain the cases run on: the largest a chain may have.
LIMIT = 64

NO_PRIVILEGE = "getCalledServices requires privileges"
INDEX_SERVICE = "an index service cannot call getCalledServices"

# ---------------------------------------------------------------------------------------------
# The cases
# ---------------------------------------------------------------------------------------------

NONE, RPC, CALLBACK_MODE, VERIFY = 0, 1, 2, 3


def call(service, flags=NONE, calls=(), asks=False):
    """A call of `service` with these flags; the service then makes `calls`, and asks if
    `asks`."""
    return {"service": service, "flags": flags, "calls": list(calls), "asks": asks}


def code():
    """A call with the flag value 3: the idle code is asked by its hash."""
    return {"code": IDLE, "flags": VERIFY}


# (name, the root call's service, whether the root asks, the calls the root makes)
CASES = [
    ("the lowest number first, each name once, the asking service's own among them",
     ASKER, True, [call(HIGH), call(LOW), call(ASKER), call(LOWER), call(LOWER)]),
    ("an execution that called nothing more: the name of its root call",
     ASKER, True, []),
    ("a service called in the RPC run mode is not told, nor what it calls there",
     ASKER, True, [call(LOW), call(IN_MODES, RPC, [call(INSIDE)])]),
    ("the callback run mode: the same",
     ASKER, True, [call(LOW), call(IN_MODES, CALLBACK_MODE, [call(INSIDE)])]),
    ("a service called in both ways is told, and what it called in the other run mode is not",
     ASKER, True, [call(IN_MODES, RPC, [call(LOW)]), call(IN_MODES)]),
    ("what a callee calls is told",
     ASKER, True, [call(MIDDLE, NONE, [call(HIGH), call(LOWER)])]),
    ("code asked by its hash is not told",
     ASKER, True, [call(LOW), code()]),
    ("asked by a callee: the root call's name and what was called before the callee",
     PLAIN, False, [call(HIGH), call(ASKER, NONE, [call(LOW)], asks=True)]),
    ("asked from inside the RPC run mode: the names of the execution's own count, and so not "
     "the asking service's",
     PLAIN, False, [call(LOW), call(ASKER_IN_MODES, RPC, [call(INSIDE)], asks=True)]),
    ("asked from inside the callback run mode: the same",
     PLAIN, False, [call(LOW), call(ASKER_IN_MODES, CALLBACK_MODE, [call(INSIDE)], asks=True)]),
    ("asked from inside the RPC run mode by a service that was also called with no flag",
     PLAIN, False, [call(ASKER_IN_MODES), call(ASKER_IN_MODES, RPC, asks=True)]),
    ("as many names as an execution may call: 64, in 512 bytes",
     ASKER, True, [call(number) for number in MANY]),
    ("a service without the privilege is refused",
     PLAIN, True, []),
    ("a service without the privilege is refused, also where a privileged one called it",
     ASKER, False, [call(PLAIN, asks=True)]),
]

# ---------------------------------------------------------------------------------------------
# The rule
# ---------------------------------------------------------------------------------------------

FLAGS_OF = {number: flags for number, _, flags in ACCOUNTS}
CODE_OF = {number: held for number, held, _ in ACCOUNTS}


def outcome(root, root_asks, calls):
    """What the one asking service of a case is told, as bytes, or the words it is refused
    with: ("answer", bytes) or ("refused", text).

    The execution has two counts. Its own: the root call's name, and every name called with
    no flag from a service that runs in the execution's own run mode. The other run modes':
    the name a call with the flag value 1 or 2 names, and every name called inside such a
    call. A call with the flag value 3 names code by its hash: no name. A privileged service
    that asks is told the names of the execution's own count as it stands, the lowest number
    first, 8 bytes each with the low byte first."""
    own, other, codes = set(), set(), set()
    told = []

    def ask(service):
        if PRIVILEGED not in FLAGS_OF[service]:
            told.append(("refused", NO_PRIVILEGE))
        else:
            told.append(("answer", b"".join(n.to_bytes(8, "little") for n in sorted(own))))

    def make(caller, calls, in_other):
        for made in calls:
            # (what makes calls is the probe's code)
            assert CODE_OF[caller] == PROBE
            if made["flags"] == VERIFY:
                codes.add(made["code"])
                continue
            service = made["service"]
            if made["flags"] == NONE:
                inside = in_other
            else:
                # a run mode is asked for from the execution's own run mode only, of a
                # service whose code row allows it
                assert not in_other
                assert {RPC: SUBJECTIVE, CALLBACK_MODE: CALLBACK}[made["flags"]] in FLAGS_OF[service]
                inside = True
            (other if inside else own).add(service)
            make(service, made["calls"], inside)
            if made["asks"]:
                ask(service)
            if told and told[-1][0] == "refused":
                return

    own.add(root)
    make(root, calls, False)
    if root_asks and not (told and told[-1][0] == "refused"):
        ask(root)
    # each count within the chain's limit, the codes a service asked counted with the names
    assert len(own) + len(codes) <= LIMIT and len(other) <= LIMIT
    # one service asks in a case: the root, or the service of the root's last call
    assert len(told) == 1
    assert root_asks or calls[-1].get("asks")
    return told[0]


# ---------------------------------------------------------------------------------------------
# The file
# ---------------------------------------------------------------------------------------------

DEFINITION = ("doc/consensus/service-count.md, \"What a privileged service is told\": the host "
              "function getCalledServices(dest, destSize) -> i64 tells a privileged service "
              "the names its execution has counted so far in its own count, 8 bytes each with "
              "the low byte first, the lowest number first.")

NOTE = [
    "An account's number is written as 16 hexadecimal digits, the most significant first. "
    "`answer` is the bytes the service is told, in hexadecimal: each number as 8 bytes, the "
    "least significant first.",
    "`accounts`: what the chain holds. `code` \"probe\": code that makes the calls a case "
    "gives it and asks where the case says so; \"idle\": code that does nothing when it is "
    "called. `flags`: the flags of the account's code row.",
    "A case is one execution: a root call of `root`, sent by `root`, in the run mode of a "
    "transaction, on a node that produces the block (a node that applies a block does not "
    "make the calls in another run mode as the producer did, which is why their names are "
    "not told). `calls` are the calls a service makes, in their order, each as "
    "itself: `service` and the flag value of `call` (0 none, 1 the RPC run mode, 2 the "
    "callback run mode), and the calls the called service makes in its turn; or `code` with "
    "the flag value 3, which asks the idle code by its hash.",
    "One service asks in each case, after it has made its own calls: the root where "
    "`rootAsks` is true, else the service of the root's last call, which has `asks`. It is "
    "told `answer`, or it is refused with the words of `refused`, which end the execution.",
    "`maxServicesPerTransaction` is the chain's limit in every case, and `texts` are the "
    "words of the two refusals: of code without the privilege (a service, and code named by "
    "its hash, which has no flag), and of an index service.",
]


def number(value):
    return "%016x" % value


def shown(made):
    if "code" in made:
        return {"code": made["code"], "flags": made["flags"]}
    entry = {"service": number(made["service"]), "flags": made["flags"]}
    if made["calls"]:
        entry["calls"] = [shown(inner) for inner in made["calls"]]
    if made["asks"]:
        entry["asks"] = True
    return entry


def file_bytes():
    accounts = [{"number": number(value), "code": held, "flags": flags}
                for value, held, flags in ACCOUNTS]
    cases = []
    for name, root, root_asks, calls in CASES:
        kind, value = outcome(root, root_asks, calls)
        case = {"name": name, "root": number(root), "rootAsks": root_asks,
                "calls": [shown(made) for made in calls]}
        case[kind] = value.hex() if kind == "answer" else value
        cases.append(case)
    members = [
        ("definition", DEFINITION),
        ("note", NOTE),
        ("maxServicesPerTransaction", LIMIT),
        ("texts", {"noPrivilege": NO_PRIVILEGE, "indexService": INDEX_SERVICE}),
        ("accounts", accounts),
        ("cases", cases),
    ]
    lines = ["{"]
    for at, (name, value) in enumerate(members):
        end = "," if at + 1 < len(members) else ""
        if isinstance(value, list):
            lines.append(" %s: [" % json.dumps(name))
            lines += ["  %s%s" % (json.dumps(entry), "," if n + 1 < len(value) else "")
                      for n, entry in enumerate(value)]
            lines.append(" ]%s" % end)
        else:
            lines.append(" %s: %s%s" % (json.dumps(name), json.dumps(value), end))
    lines.append("}")
    text = "\n".join(lines) + "\n"
    assert json.loads(text) == dict(members)
    return text.encode("ascii")


def main():
    arguments = sys.argv[1:]
    check = arguments[:1] == ["--check"]
    if len(arguments) != 1 and not (check and len(arguments) == 2):
        sys.exit("usage: called_services_vectors.py OUTPUT_DIRECTORY | "
                 "called_services_vectors.py --check [DIRECTORY]")
    made = file_bytes()
    if not check:
        # (written as the bytes the check compares: no platform's line ending is put in)
        with open(os.path.join(arguments[0], FILE), "wb") as f:
            f.write(made)
        return
    directory = arguments[1] if len(arguments) == 2 else os.path.dirname(os.path.abspath(__file__))
    path = os.path.join(directory, FILE)
    with open(path, "rb") as f:
        stored = f.read()
    if stored != made:
        at = next((i for i, (a, b) in enumerate(zip(stored, made)) if a != b),
                  min(len(stored), len(made)))
        sys.exit("%s is not what called_services_vectors.py writes: they first differ at "
                 "byte %d (line %d)" % (path, at, stored[:at].count(b"\n") + 1))


if __name__ == "__main__":
    main()

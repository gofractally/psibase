"""Refresh the host API script inputs before recording their outputs."""

import argparse
import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
SCRIPTS = ROOT / "rust/node/psinode-native/tests/data/conformance-scripts.json"
sys.path[:0] = [str(ROOT / "external/psio/python/src"), str(ROOT / "programs/psinode/tests")]

from name import account_to_number
from psio import method_to_number


def refresh(scripts):
    # Read the old IDs from named examples, so a retune needs no old codec.
    # PSICONF v2 opcode 9 is followed by the sender, service and method.
    data = {s["name"]: bytes.fromhex(s["data"]) for s in scripts}

    def field(case, offset):
        buf = data["call: " + case]
        if not buf.startswith(b"PSICONF\x02\x09\0\0\0") or len(buf) < 36:
            raise ValueError(f"Unexpected call layout in {case}")
        return buf[offset:offset + 8]

    old = {
        "alice": field("as another sender", 12),
        "conformcap": field("as another sender", 20),
        "missingsvc": field("missing service", 20),
        "transact": field("run mode rpc, the callee does not allow it", 20),
    }
    new = {name: account_to_number(name).to_bytes(8, "little") for name in old}
    old_run = field("missing service", 28)
    run = method_to_number("run").to_bytes(8, "little")
    if len(set(old.values())) != len(old) or len(set(new.values())) != len(new):
        raise ValueError("Expected four distinct accounts")

    # Only rewrite complete call headers, including the nested calls. The
    # service prefix of kvOpen and the native code row key are big-endian.
    calls, opens = {}, {}
    for sender, service in [("alice", "conformcap")] + [
        ("conformcap", name) for name in ("conformcap", "missingsvc", "transact")
    ]:
        op = (9).to_bytes(4, "little")
        calls[op + old[sender] + old[service] + old_run] = (
            op + new[sender] + new[service] + run
        )
    for db, length in [(0, 10), (0, 11), (1, 8), (1, 10)]:
        op = b"".join(x.to_bytes(4, "little") for x in (11, db, length))
        opens[op + old["conformcap"][::-1]] = op + new["conformcap"][::-1]
    key = bytes.fromhex("0B000000000200")
    code = {key + old["conformcap"][::-1]: key + new["conformcap"][::-1]}

    # A changed script layout needs a review before baselining new answers.
    for group, expected, kind in [(calls, 21, "calls"), (opens, 29, "opens"), (code, 1, "code row")]:
        matches = 0
        for script in scripts:
            buf = data[script["name"]]
            for before, after in group.items():
                matches += buf.count(before)
                buf = buf.replace(before, after)
            data[script["name"]] = buf
        if matches != expected:
            raise ValueError(f"Expected {expected} {kind}, found {matches}")
    for script in scripts:
        script["data"] = data[script["name"]].hex().upper()
    return scripts


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="update the script inputs")
    args = parser.parse_args()
    current = SCRIPTS.read_text()
    updated = json.dumps(refresh(json.loads(current)), indent=1) + "\n"
    if args.write:
        SCRIPTS.write_text(updated)
    elif current != updated:
        sys.exit("Stale host API scripts. Run with --write and regenerate the host vectors.")

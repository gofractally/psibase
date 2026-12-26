#!/usr/bin/env python3
"""Reproduce the native Tickets test oracle against the selected package directory.

Run from a compatible Psibase checkout with cargo-psibase, psitest-rs and
the matching Psibase data directory. The compiled-in fixture is checked by
default. Only --update replaces it.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

SOURCE = Path(__file__).resolve().parent
KIT = Path("packages/user/PsiDE/test-chain/kit")
TESTS = Path("packages/user/Tickets/tests/tickets.rs")


def capture(header=None):
    # Reuse the app's own signed-pass and transaction builders. This code is
    # attached only to the tests of a local development checkout. Never add
    # a dependency on PsiDE to the deployable Tickets service.
    marker = ("\n#[path = " + json.dumps(str(SOURCE / "generate.rs"), ensure_ascii=False)
              + "]\nmod pside_export;\n").encode()
    old = TESTS.read_bytes()
    if b"mod pside_export;" in old:
        raise ValueError("The test module is already attached. Check for another export.")
    cmd = ["cargo", "psibase", "test", "--manifest-path",
           str(TESTS.parent.parent / "service/Cargo.toml"),
           "--target-dir", os.environ.get("CARGO_TARGET_DIR", "build/target"),
           "--psitest", os.environ.get("PSITEST", "psitest-rs"),
           "-p", "tickets", "pside_scenario"]
    try:
        with TESTS.open("ab") as f:
            f.write(marker)
        env = os.environ.copy()
        env.pop("PSIDE_TEST_HEADER", None)
        if header:
            env["PSIDE_TEST_HEADER"] = str(header.resolve())
        result = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, env=env)
    finally:
        current = TESTS.read_bytes()
        if current.count(marker) == 1:
            TESTS.write_bytes(current.replace(marker, b"", 1))
        elif current != old:
            raise RuntimeError("Tests changed during export. Review " + str(TESTS))
    output = result.stdout
    if result.returncode or output.count(b"PSIDE_JSON_START") != 1:
        sys.stderr.buffer.write(output)
        raise RuntimeError("Native Tickets scenario failed")
    if header and output.count(b"PSIDE_CHECKED_HEADER") != 1:
        raise ValueError("The native test did not verify both block headers")
    return json.loads(output.split(b"PSIDE_JSON_START")[1].split(b"PSIDE_JSON_END")[0])


def verify(fixture, manifest):
    # This enforces the same exact service set even if two packages have the
    # same version or Cargo happened to regenerate one of the service modules.
    hashes = {x['account']: x['sha256'] for x in manifest['services']}
    # generate.rs checks every stored stream against its native code row
    # before comparing the inflated service with the package's raw Wasm.
    stored = fixture["storedCodeHashes"]
    if hashes.keys() != stored.keys() or any(len(bytes.fromhex(h)) != 32 for h in stored.values()):
        raise ValueError("Missing or malformed stored code hashes")
    if hashes != fixture['codeHashes']:
        names = sorted(set(hashes) | set(fixture['codeHashes']))
        changed = [n for n in names if hashes.get(n) != fixture['codeHashes'].get(n)]
        raise ValueError('Package and native code hashes differ for ' + ', '.join(changed))
    steps = fixture['steps']
    if len(steps) != len({s['transaction'] for s in steps}):
        raise ValueError('Duplicate packed transaction')
    if len(bytes.fromhex(fixture['pass'])) != 72:
        raise ValueError('Unexpected admission payload size')
    if any(s.get('error') and s['expect'] for s in steps):
        raise ValueError('Rejected transactions must leave no row changes')
    checks = [q for s in steps for q in s.get('queries', [])]
    # Require the native run to prove the expected visibility and outcomes
    # before accepting a refreshed reference file.
    data = {q["name"]: q["answer"]["data"] for q in checks}
    ticket = fixture["nft"]
    owner = data["Holder sees their ticket"]["desk"]["tickets"]
    private = data["Other accounts cannot see the ticket"]["desk"]["tickets"]
    visible = data["Organizer can read the roster"]["roster"]
    hidden = data["Usher cannot read the roster"]["roster"]
    if ([t["owner"] for t in owner] != ["bob"] or owner[0]["id"] != ticket
            or private or visible != [{"account": "door"}] or hidden):
        raise ValueError("Native ticket ownership or visibility check failed")
    if (data["Read the pinned brochure"]["brochure"] != "# Main hall"
            or data["Listing is public"]["desk"]["listings"][0]["id"] != ticket):
        raise ValueError("Published listing or brochure changed")
    binding = data["Usher can check the binding"]["scan"]
    restricted = {"scan": None, "receipt": None}
    if (not binding["eligible"] or len(binding["key"]) != 32 or len(binding["context"]) != 32
            or data["Stranger cannot check the binding"] != restricted
            or data["Stranger cannot read the receipt"] != restricted):
        raise ValueError("Native admission visibility check failed")
    final = data["Winning usher can read the receipt"]
    consumed = data["Holder sees the consumed ticket"]["desk"]["tickets"][0]
    if (final["receipt"] != {"id": ticket, "usher": "door", "scan": 7,
                              "used": fixture["clock"], "block": fixture["block"]}
            or final["scan"]["eligible"] or final["scan"]["key"]
            or consumed["used"] != fixture["clock"] or consumed["id"] != ticket
            or data["Organizer counts one admission"]["desk"]["stats"][0]["admitted"] != 1):
        raise ValueError("Native receipt or consumption check failed")
    results = {
        'services': len(hashes),
        'rows': len(fixture['seed']),
        'transactions': len(steps),
        'refusals': sum('error' in s for s in steps),
        'oracleDeltas': sum(len(s['expect']) for s in steps),
        'events': len(fixture['events']),
        'pqlChecks': len(checks),
    }
    if min(results.values()) == 0:
        raise ValueError('Unexpectedly empty scenario')
    return results


def app_view(fixture):
    """The head id is in status, no longer in Transact or transaction bytes."""
    rows = [row for row in fixture["seed"] if row[:2] != [2, "000100"]]
    return {**fixture, "seed": rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--update", action="store_true",
                        help="Replace the pinned oracle after successful verification")
    parser.add_argument("--output", type=Path, default=KIT / "native.json",
                        help="A different oracle file for either operation")
    args = parser.parse_args()
    if not os.environ.get("PSIBASE_DATADIR"):
        parser.error("Set PSIBASE_DATADIR to the folder containing packages/index.json")
    manifest = json.loads((KIT / "services.json").read_bytes())
    if args.update:
        fixture = capture()
    else:
        pinned = json.loads(args.output.read_bytes())
        if pinned.get("transactionFormat") != "SignedHead":
            parser.error("A legacy fixture requires its original checkout for native capture. "
                         "Use --update with a matching current network kit to upgrade.")
        # Only the two header inputs are available to the native test. The
        # driver compares all other rows and outputs after execution.
        summary = int(pinned["accounts"]["transact"]).to_bytes(8, "big").hex() + "000200"
        rows = {(db, key): value for db, key, value in pinned["seed"]}
        with tempfile.TemporaryDirectory() as directory:
            header = Path(directory) / "header.json"
            header.write_text(json.dumps([rows[2, "000100"], rows[0, summary]]))
            fixture = capture(header)
    counts = verify(fixture, manifest)
    data = (json.dumps(fixture, indent=2) + "\n").encode()
    if args.update:
        args.output.write_bytes(data)
        print("Saved", args.output)
    elif app_view(pinned) != app_view(fixture):
        raise ValueError("Native replay differs from the pinned fixture")
    else:
        print("Native replay matches", args.output)
    print(json.dumps(counts, sort_keys=True))


if __name__ == "__main__":
    main()

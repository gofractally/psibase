#!/usr/bin/env python3
"""Check the browser's Rust transaction vectors against PSIO. Use --write
after retuning MethodNumber to repack those fields, keeping all other bytes.
"""
import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]
FIXTURE = HERE.parent / "src/host/transaction.fixture.json"
sys.path[:0] = [str(ROOT / "external/psio/python/src"), str(ROOT / "programs/psinode/tests")]

import psio
from psibase import MethodNumber, SignedTransaction, Transaction


def refresh(data):
    signed = psio.from_pssz(SignedTransaction, bytes.fromhex(data["signed"]))
    if signed.transaction.hex() != data["tx"]:
        raise ValueError("Signed transaction does not contain the fixture transaction")
    methods = {name: MethodNumber.parse(name) for name in data["methods"]}
    if not all(m.value for m in methods.values()) or len(set(methods.values())) != len(methods):
        raise ValueError("Invalid or duplicate method ID")
    for key, names in (("tx", ["transfer", "refresh_res", "create"]), ("tx_min", ["burn"])):
        tx = psio.from_pssz(Transaction, bytes.fromhex(data[key]))
        for action, name in zip(tx.actions, names, strict=True):
            if str(action.method.value) != data["methods"][name]:
                raise ValueError(f"Inconsistent transaction fixture for {name}")
            action.method = methods[name]
        data[key] = psio.to_pssz(tx).hex()
    signed.transaction = bytes.fromhex(data["tx"])
    data["signed"] = psio.to_pssz(signed).hex()
    data["methods"] = {name: str(method.value) for name, method in methods.items()}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    original = FIXTURE.read_text()
    data = json.loads(original)
    refresh(data)
    if args.write:
        FIXTURE.write_text(json.dumps(data, indent=1))
    elif data != json.loads(original):
        raise SystemExit("Stale method IDs. Run refresh-methods.py --write.")

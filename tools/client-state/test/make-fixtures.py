#!/usr/bin/env python3
"""Writes the made-up artefacts of fixtures/ (run once; the files are checked in): service schemas in the
form a built package holds them (service/<account>.json), and wasm modules of a few bytes (plugin-*.bin).

    python3 -I make-fixtures.py
"""
import json
import os

HERE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures")


def node(kind, **body):
    return {"value": {kind: body}}


U8, U32, U64 = (node("Int", bits=b, isSigned=False) for b in (8, 32, 64))
TEXT = node("Custom", type=node("List", type=U8), id="utf8")
BYTES32 = node("Custom", type=node("Array", type=U8, len=32), id="hex")
ACCOUNT = node("Custom", type=U64, id="AccountNumber")


def record(**members):
    return node("Object", members=[{"name": n, "type": t, "attributes": []} for n, t in members.items()], attributes=[])


def schema(name, actions=None, ui=None, rows=None):
    return {"schema": {
        "service": name,
        "types": {"types": [{"name": "Quantity", "type": node("Custom", type=U64, id="Quantity"), "attributes": []}]},
        "actions": {a: {"params": p} for a, p in (actions or {}).items()},
        "ui": ui or {}, "history": {}, "merkle": {},
        "database": {"service": [{"table": i, "name": n, "type": t} for i, (n, t) in enumerate((rows or {}).items())]},
    }}


QUANTITY = node("Type", type="Quantity")
SCHEMAS = {
    # Passes S1, S3 and S5: numbers, an account, bytes as bytes, and a UI event of fixed size.
    "typed": schema("typed", {"pay": record(to=ACCOUNT, amount=QUANTITY, proof=BYTES32)}, ui={"paid": record(to=ACCOUNT, amount=QUANTITY)}),
    # S1: an action that takes a decimal amount as text.
    "amount-as-text": schema("textamt", {"pay": record(to=ACCOUNT, amount=TEXT)}),
    # S3 (and S1): a 32-byte hash declared as text.
    "hash-as-text": schema("texthash", {"anchor": record(hash=TEXT)}),
    # S1 passes WITH the allow-file that names the memo as real text, and fails without it.
    "memo": schema("memo", {"pay": record(to=ACCOUNT, amount=QUANTITY, memo=TEXT)}),
    # S5: a UI event with a memo that has no bound.
    "ui-unbounded": schema("uiopen", ui={"paid": record(to=ACCOUNT, memo=node("List", type=U8))}),
    # S5: a UI event that is bounded, and larger than the node takes (4 + 300 * 8 bytes).
    "ui-too-big": schema("uibig", ui={"batch": record(amounts=node("BoundedList", type=U64, maxCount=300))}),
    # S5 passes: a bounded list within the limit (4 + 64 * 8 bytes).
    "ui-bounded": schema("uiok", ui={"batch": record(amounts=node("BoundedList", type=U64, maxCount=64))}),
    # S2 (reported): an amount beside a bare token id.
    "amount-beside-token": schema("pair", {"transfer": record(token_id=U32, amount=QUANTITY)}),
}


def leb(n):
    out = b""
    while True:
        byte, n = n & 0x7F, n >> 7
        out += bytes([byte | (0x80 if n else 0)])
        if not n:
            return out


def name(text):
    return leb(len(text)) + text.encode()


def module(imports):
    """A core wasm module with one function type and these function imports."""
    types = leb(1) + b"\x60\x00\x00"
    body = leb(len(imports)) + b"".join(name(m) + name(f) + b"\x00\x00" for m, f in imports)
    return b"\0asm\x01\0\0\0" + b"\x01" + leb(len(types)) + types + b"\x02" + leb(len(body)) + body


WASM = {
    # S4 passes: the host's three calls and an inert WASI import.
    "plugin-host-only": module([("psi", "send"), ("psi", "log"), ("psi", "now_ms"), ("wasi_snapshot_preview1", "fd_write")]),
    # S4: a plugin that reaches something else (a fetch of its own; storage).
    "plugin-imports-fetch": module([("psi", "send"), ("env", "fetch"), ("wasi_snapshot_preview1", "path_open")]),
    # S4: a wasm component (its imports are component imports), not a core module.
    "plugin-component": b"\0asm\x0d\0\x01\0",
}

os.makedirs(HERE, exist_ok=True)
for file, content in SCHEMAS.items():
    with open(os.path.join(HERE, file + ".json"), "w", encoding="utf-8") as f:
        json.dump(content, f, indent=1)
        f.write("\n")
for file, content in WASM.items():
    # (`.bin`: the tree's .gitignore leaves every .wasm out, as a build's output.)
    with open(os.path.join(HERE, file + ".bin"), "wb") as f:
        f.write(content)

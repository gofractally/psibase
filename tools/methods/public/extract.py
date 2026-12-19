#!/usr/bin/env python3
"""Recreate and check the frozen public method list with Python 3 and curl."""
import argparse
import csv
import hashlib
import io
import json
import re
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
IDENTIFIER = re.compile(r"[a-zA-Z_][a-zA-Z0-9_]*")
PATTERNS = {
    "bitcoin": r'\bRPCMethod\s*[{(]\s*"([^"]+)"',
    "ethereum": r'^- name: +(\w+)\s*$',
    "solana": r'^\s*#\[(?:rpc|pubsub)\([^]]*?\bname\s*=\s*"([^"]+)"',
    "cometbft": r'^\s*"([^"]+)":\s+rpc\.New(?:WS)?RPCFunc\(',
    "octokit": r'^    (\w+): \[',
    "protobuf": r'^\s*rpc\s+(\w+)\s*\(',
}


def identifiers(kind, raw):
    text = raw.decode("utf-8-sig")
    if kind == "botocore":
        return set(json.loads(text)["operations"])
    if kind == "openapi":
        return {op["operationId"] for path in json.loads(text)["paths"].values()
                for op in path.values() if isinstance(op, dict) and "operationId" in op}
    return set(re.findall(PATTERNS[kind], text, re.MULTILINE))


def fetch(item):
    source, path, digest = item
    url = f"https://raw.githubusercontent.com/{source['repo']}/{source['commit']}/{path}"
    raw = subprocess.check_output(["curl", "-fsSL", "--max-time", "60", "--retry", "2", url])
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError(f"Source bytes changed at {url}")
    names = identifiers(source["kind"], raw)
    if source["kind"] == "bitcoin":
        names.discard("rpc.discover")  # The period is outside the MethodNumber alphabet.
    invalid = sorted(n for n in names if not IDENTIFIER.fullmatch(n))
    if not names or invalid:
        raise ValueError(f"Empty response or non-identifier at {url}: {invalid}")
    return {(source["provider"], source["family"], name) for name in names}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true", help="replace names.csv after extraction")
    args = parser.parse_args()
    sources = json.loads((HERE / "sources.json").read_text())
    inputs = [(s, p, digest) for s in sources for p, digest in s["files"].items()]
    with ThreadPoolExecutor(max_workers=6) as pool:
        rows = set().union(*pool.map(fetch, inputs))
    buf = io.StringIO()
    writer = csv.writer(buf, lineterminator="\n")
    writer.writerow(["provider", "family", "name"])
    writer.writerows(sorted(rows))
    result = buf.getvalue().encode("ascii")
    output = HERE / "names.csv"
    if args.write:
        output.write_bytes(result)
    elif output.read_bytes() != result:
        raise SystemExit("Mismatch in names.csv")
    print(len(rows), "rows,", len(inputs), "source files, SHA-256", hashlib.sha256(result).hexdigest())


if __name__ == "__main__":
    main()

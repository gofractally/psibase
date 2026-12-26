#!/usr/bin/env python3
"""Run real, isolated P-256 producer chains with and without deployment commitments.

Designed for programs/psinode/tests. The default workload has 10,000 account
creations, then 10,000 deployments. Each uses 100 transactions of 100 actions
in groups of four submitted together. Test accounts have no funds; each
deployment transaction begins with a keep-existing root action for billing.
The measured sites share Accounts' installed folder. This isolates index growth
from arbitrary differences in the size and compressibility of site content.

Use --work on a fresh short path. Two disposable databases are kept there.
Run only on a test host. No TCP listeners, keychain or pre-existing keys.
This is a developer test chain, open for transactions to local socket users.
The ephemeral block key signs real blocks. It does not sign user transactions.
"""
import argparse
import base64
import concurrent.futures
import gzip
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import socket
import statistics
import subprocess
import sys
import time

import requests

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[2] / "external/psio/python/src")]
from name import account_to_number, number_to_account
from psinode import Action, API, ChainPackContext, Transaction, _LocalAdapter

HOST = "load.localhost"
N = 10000
BATCH = 100
PARALLEL = 4
WARMUP = N + 1
DEPLOYMENT_TABLE = 33  # psibase::DEPLOYMENT_TABLE, native keys start with the big-endian u16
FLAGS = ["PSIBASE_DEPLOYMENT_GENESIS", "PSIBASE_DEPLOYMENT_METRICS",
         "PSIBASE_DEPLOYMENT_PROOFS"]


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def write(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")


def sha(data):
    return hashlib.sha256(data).digest()


def account(i):
    return "sites" + "".join(chr(97 + (i // 26 ** n) % 26) for n in (2, 1, 0))


def stats(values):
    values = sorted(values)
    return {"mean": statistics.fmean(values), "min": values[0], "max": values[-1],
            **{f"p{k}": values[len(values) * k // 100] for k in [50, 95, 99]}}


def disk(folder):
    def allocated(path):
        if path.is_file():
            return path.stat().st_blocks * 512
        return sum(f.stat().st_blocks * 512 for f in path.rglob("*") if f.is_file())

    state = folder / "db/state"
    return {"db": allocated(folder / "db"), "state": allocated(state),
            "deltas": allocated(state / "state-deltas"), "segs": allocated(state / "segs")}


def wait_for(test, timeout=30):
    deadline = time.monotonic() + timeout
    while not test():
        if time.monotonic() >= deadline:
            raise TimeoutError("node did not reach expected state")
        time.sleep(.15)


def client(folder):
    session = requests.Session()
    session.trust_env = False
    session.mount("http://", _LocalAdapter(str(folder / "x")))
    api = API("http://" + HOST, session=session)
    api.pack_transaction = ChainPackContext(api).pack_transaction
    return api


def prepare(folder, active):
    folder.mkdir(mode=0o700)
    require(len(os.fsencode(folder / "x")) < 100, "choose a shorter --work directory")
    (folder / "db").mkdir()
    private = subprocess.check_output(["openssl", "genpkey", "-algorithm", "EC",
                                       "-pkeyopt", "ec_paramgen_curve:prime256v1"])
    subprocess.run(["openssl", "pkey", "-pubout", "-out", folder / "producer.pub"],
                   check=True, input=private)
    der = subprocess.check_output(["openssl", "pkey", "-outform", "der"], input=private)
    key = json.dumps({"service": "verify-r1", "rawData": der.hex()})
    (folder / "db/config").write_text("key = " + json.dumps(key) +
                                      "\n[logger.stderr]\ntype = console\nfilter = Severity >= info\n")
    env = {k: v for k, v in os.environ.items() if k not in FLAGS + [
        "PSIBASE_TOKEN", "PSINODE_URL", "PSIBASE_CA", "PSIBASE_ADMIN_ENROLL_PASSWORD"]}
    if active:
        env.update(dict.fromkeys(FLAGS, "1"))
    return env


def boot(args, folder, node, api, env):
    def ready():
        require(node.poll() is None, "node exited, see node.log")
        if not (folder / "x").is_socket():
            return False
        return "needgenesis" in api.get("/native/admin/status", service="x-admin").text

    wait_for(ready)
    with (folder / "boot.log").open("wb") as log:
        subprocess.run([args.cli, "boot", "-a", "http://" + HOST + "/", "--proxy", "unix:x",
                        "-p", "lab", "--block-key", "./producer.pub", "--package-source",
                        args.packages, "DevDefault", "TestUsers", "VerifyR1"],
                       cwd=folder, env=env, stdout=log, stderr=log, timeout=480, check=True)
    wait_for(lambda: "boot is complete" in (folder / "node.log").read_text(), 60)
    producers = api.graphql("producers", "{producers{name auth {service rawData}}}")["producers"]
    expected = subprocess.check_output(["openssl", "pkey", "-pubin", "-outform", "der",
                                        "-in", folder / "producer.pub"])
    require(len(producers) == 1 and producers[0]["name"] == "lab" and
            producers[0]["auth"]["service"] == "verify-r1" and
            bytes.fromhex(producers[0]["auth"]["rawData"]) == expected,
            "wrong producer or missing signing key")
    return {"producer": producers, "chain": api.get("/common/chainid").json(),
            "cid": resolve(api, "accounts")}


def head(api):
    return int(api.graphql("explorer", "{head{blockNum}}")["head"]["blockNum"])


def resolve(api, name):
    q = '{resolve(account:"' + name + '",folder:"",path:"/site"){handle}}'
    return (api.graphql("ipfs", q)["resolve"] or {}).get("handle")


def blocks(api, start, end):
    rows = []
    for i in range(start, end + 1, 50):
        count = min(50, end + 1 - i)
        q = "{blocks(ge:%d first:%d){edges{node{size headerSize header{blockNum previousDelta{size}}}}}}" % (i, count)
        rows.extend(row["node"] for row in api.graphql("explorer", q)["blocks"]["edges"])
    require([row["header"]["blockNum"] for row in rows] == list(range(start, end + 1)),
            "Explorer response incomplete")
    return rows


def new_account(i, mode=2):
    return Action("root", "accounts", "newAccount",
                  {"name": account(i), "authService": "auth-any", "mode": mode})


def set_site(i, cid):
    if cid is None:
        return Action(account(i), "ipfs", "unpin", {"path": "/site"})
    return Action(account(i), "ipfs", "setPath", {"path": "/site", "id": cid})


def submit(api, phase, start, count, cid):
    indices = range(start, start + count)
    if phase == "accounts":
        actions = [new_account(i) for i in indices]
    else:
        actions = [new_account(start, 0)] + [set_site(i, cid) for i in indices]
    tx = api.pack_signed_transaction(Transaction(api.get_tapos(), actions=actions, claims=[]))
    begin = time.monotonic()
    response = api.post("/push_transaction?wait_for=block", service="transact", timeout=45,
                        headers={"Content-Type": "application/octet-stream"}, data=tx)
    elapsed = time.monotonic() - begin
    response.raise_for_status()
    result = response.json()
    trace = result.get("trace") or {}
    require(result["outcome"] == "ok" and result["block"],
            f"{phase} {start} failed {trace.get('error')}")
    traces = trace.get("actionTraces") or []
    return dict(phase=phase, start=start, count=count, block=result["block"], elapsed=elapsed,
                txbytes=len(tx), replybytes=len(response.content),
                traceNs=traces[0]["totalTime"] if traces else None)


def bulk(folder, api, phase, cid):
    before = disk(folder)
    tx = []
    start = time.monotonic()
    stride = BATCH * PARALLEL
    with concurrent.futures.ThreadPoolExecutor(max_workers=PARALLEL) as executor, \
            (folder / (phase + ".jsonl")).open("x") as report:
        workers = [client(folder) for _ in range(PARALLEL)]
        for group in range(0, N, stride):
            jobs = [executor.submit(submit, worker, phase, group + j * BATCH, BATCH, cid)
                    for j, worker in enumerate(workers)]
            for job in jobs:
                item = job.result()
                tx.append(item)
                print(json.dumps(item), file=report, flush=True)
            if (group + stride) % 2000 == 0:
                print(folder.name, phase, group + stride, flush=True)
    elapsed = time.monotonic() - start
    used = {row["block"]["number"] for row in tx}
    wait_for(lambda: head(api) > max(used))
    after = disk(folder)
    rows = blocks(api, min(used), max(used) + 1)
    delta = sum(int(row["header"]["previousDelta"]["size"]) for row in rows
                if row["header"]["blockNum"] - 1 in used)
    ntrace = sum(t["traceNs"] is not None for t in tx)
    return dict(elapsed=elapsed, before=before, after=after,
                diskGrowth={k: after[k] - before[k] for k in before},
                count=len(tx), txBlocks=len(used), stateDeltaBytes=delta, blocks=rows,
                blockBytes=sum(r["size"] for r in rows if r["header"]["blockNum"] in used),
                traceCount=ntrace, **{k: sum(t[k] or 0 for t in tx)
                                     for k in ["txbytes", "replybytes", "traceNs"]})


def verify_signature(folder, block_id, signature):
    # Psibase gives the raw signature. OpenSSL expects ASN.1 integers.
    def integer(buf):
        buf = buf.lstrip(b"\0")
        if not buf or buf[0] & 128:
            buf = b"\0" + buf
        return bytes([2, len(buf)]) + buf

    require(len(signature) == 64, "missing producer signature")
    pair = integer(signature[:32]) + integer(signature[32:])
    der = folder / "signature.der"
    der.write_bytes(bytes([48, len(pair)]) + pair)
    subprocess.run(["openssl", "dgst", "-sha256", "-verify", folder / "producer.pub",
                    "-signature", der], input=bytes.fromhex("00cea842") + block_id,
                   stdout=subprocess.PIPE, check=True)


def block_id(header):
    # Used only on ordinary, post-boot blocks without an auth-code section.
    return header[36:40][::-1] + sha(header)[4:]


def signed_root(data, chain):
    h = bytes.fromhex(data["header"])
    require(data["chain"].lower() == chain.lower() and int.from_bytes(h[172:176], "little") == len(h)-36
            and int.from_bytes(h[:4], "little") == 172, "missing deployment commitment")
    return h[-32:]


def verify_membership(data, name, cid, chain):
    root = signed_root(data, chain)
    proof = data["proof"]
    value = proof["deployment"]
    key = account_to_number(name)
    site = base64.b32decode(cid[1:].upper() + "======")
    require(key == int(value["account"]) and bytes(value["site"]) == site[4:],
            f"wrong account or site for {name}")
    leaf = (b"@" + key.to_bytes(8, "little") + bytes(value["site"])
            + bytes(value["code"]) + bytes(value["vm"]))
    require(len(leaf) == 75, "invalid leaf")
    current = sha(leaf)
    mask = int(proof["mask"])
    for sibling in proof["siblings"]:
        bit = (mask & -mask).bit_length() - 1
        require(0 <= bit < 64 and len(sibling) == 32, "malformed proof")
        mask &= mask - 1
        pair = bytes(sibling) + current if key & (1 << bit) else current + bytes(sibling)
        current = sha(bytes([0x41, bit]) + pair)
    require(not mask and current == root, f"proof failed for {name}")
    return len(proof["siblings"])


def check_sites(api, cid):
    start = time.monotonic()
    for offset in range(0, N, 50):
        group = range(offset, offset + 50)
        query = " ".join('a%d:resolve(account:"%s",folder:"",path:"/site"){handle}'
                         % (i, account(i)) for i in group)
        data = api.graphql("ipfs", "{" + query + "}")
        for i in group:
            require(data[f"a{i}"]["handle"] == cid, f"{account(i)} has wrong CID")
    return {"verified": N, "elapsed": time.monotonic() - start}


class Local(http.client.HTTPConnection):
    def __init__(self, folder):
        super().__init__(HOST)
        self.path = str(folder / "x")

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(10)
        self.sock.connect(self.path)

    def get(self, host, path, binary=False):
        headers = {"Host": host, "Accept-Encoding": "br"}
        if binary:
            headers["Accept"] = "application/pssz"

        start = time.perf_counter_ns()
        self.request("GET", path, headers=headers)
        res = self.getresponse()
        body = res.read()
        elapsed_ms = (time.perf_counter_ns() - start) * 1e-6
        require(res.status == 200, f"{host}{path} returned {res.status}")
        return res, body, elapsed_ms


def wire_proof(data):
    # The current Envelope and WireProof layout in psinode-http. Require
    # exactly the fixed offsets and sibling count before reading the fields.
    def offset(pos):
        return 4 + int.from_bytes(data[pos:pos + 4], "little")

    header, signature, proof = offset(36), offset(40), offset(44)
    require(offset(0) == header == 48 and header < signature and
            signature + 64 == proof and proof + 86 <= len(data), "bad envelope")
    leaf = data[proof:]
    mask = int.from_bytes(leaf[74:82], "little")
    require(int.from_bytes(leaf[82:86], "little") == 86 and
            len(leaf) == 86 + 32 * mask.bit_count(), "bad wire proof")
    return {
        "chain": data[4:36].hex(),
        "header": data[header:signature].hex(),
        "signature": data[signature:proof].hex(),
        "proof": {
            "deployment": {"account": int.from_bytes(leaf[:8], "little"),
                           "site": leaf[8:40], "code": leaf[40:72], "vm": leaf[72:74]},
            "mask": mask,
            "siblings": [leaf[i:i + 32] for i in range(86, len(leaf), 32)],
        },
    }


def deliver(folder, report, signed=False, binary=False):
    # Connection reuse, serial reads. Latency excludes verification and gzip.
    conn = Local(folder)
    lengths, times, headers, depths, compressed = [], [], [], [], []
    seen = set()
    _, expected, _ = conn.get("accounts." + HOST, "/")
    try:
        for i in range(N):
            name = account(i)
            if signed:
                res, body, ms = conn.get(HOST, "/native/deployments/" + name, binary)
                if binary:
                    require(res.getheader("Content-Type") == "application/pssz", "expected PSSZ")
                data = wire_proof(body) if binary else json.loads(body)
                depths.append(verify_membership(data, name, report["cid"], report["chain"]))
                seen.add((data["header"], data["signature"]))
                compressed.append(len(gzip.compress(body, compresslevel=6, mtime=0)))
                if i in (0, 42, N - 1):
                    suffix = ".pssz" if binary else ".json"
                    (folder / ("proof-" + name + suffix)).write_bytes(body)
            else:
                res, body, ms = conn.get(name + "." + HOST, "/")
                require(res.getheader("Psibase-Site-Version") == report["cid"]
                        and body == expected, f"bad response from {name}")
            lengths.append(len(body))
            times.append(ms)
            headers.append(len("HTTP/1.1 200 OK\r\n\r\n") +
                           sum(4 + len(k) + len(v) for k, v in res.getheaders()))
    finally:
        conn.close()
    data = dict(requests=N, elapsed=sum(times) * .001, bodyBytes=stats(lengths),
                responseHeaderBytesEstimated=stats(headers), latencyMs=stats(times))
    if signed:
        for packed, signature in seen:
            verify_signature(folder, block_id(bytes.fromhex(packed)), bytes.fromhex(signature))
        data.update(depth=stats(depths), gzip6Bytes=stats(compressed), signatures=len(seen))
    return data


def directory_head(folder, api, chain, label):
    res = api.get("/native/deployments")
    res.raise_for_status()
    data = res.json()
    (folder / (label + "-head.json")).write_bytes(res.content)
    verify_signature(folder, block_id(bytes.fromhex(data["header"])),
                     bytes.fromhex(data["signature"]))
    return signed_root(data, chain)


def change_test(folder, api, report, active):
    # Use a warm-up account so the measured 10,000 sites stay unchanged.
    result = {}
    original = report["cid"]
    replacement = resolve(api, "home")
    require(original != replacement and replacement, "need a different site")
    if active:
        initial = directory_head(folder, api, report["chain"], "before")
    for label, cid in [("changed", replacement), ("replaced", original),
                       ("removed", None), ("restored", original)]:
        tx = submit(api, label, WARMUP, 1, cid)
        n = tx["block"]["number"]
        wait_for(lambda: head(api) > n)
        rows = blocks(api, n, n + 1)
        tx["blockBytes"] = rows[0]["size"]
        tx["stateDeltaBytes"] = rows[1]["header"]["previousDelta"]["size"]
        name = account(WARMUP)
        require(resolve(api, name) == cid, f"{label} did not take effect")
        if active:
            root = directory_head(folder, api, report["chain"], label)
            require((root == initial) == (cid == original), "root not restored exactly")
            tx["root"] = root.hex()
            response = api.get("/native/deployments/" + name)
            tx["status"] = response.status_code
            if cid is not None:
                data = response.json()
                tx["depth"] = verify_membership(data, name, cid, report["chain"])
                require(signed_root(data, report["chain"]) == root, "stale proof")
            else:
                require(response.status_code == 404, "removed entry still served")
        result[label] = tx
    return result


def dump_rows(path):
    with path.open("rb") as src:
        src.read(8)
        while encoded := src.read(4):
            db = int.from_bytes(encoded, "little")
            key = src.read(int.from_bytes(src.read(4), "little"))
            value = src.read(int.from_bytes(src.read(4), "little"))
            yield db, key, value


def audit_disk(folder, phases):
    ids = {}
    for phase in phases:
        txs = (folder / (phase + ".jsonl")).read_text().splitlines()
        for line in txs:
            block = json.loads(line)["block"]
            ids[block["number"]] = phase, bytes.fromhex(block["id"])
    headers, blocks_by_number, signatures = {}, {}, {}
    rows, logical_bytes = 0, 0
    prefix = DEPLOYMENT_TABLE.to_bytes(2, "big")
    for db, key, value in dump_rows(folder / "state.dump"):
        num = int.from_bytes(key, "big")
        if db == 2 and key.startswith(prefix):
            rows += 1
            logical_bytes += len(key) + len(value)
        if num in ids and db == 3:
            # PSSZ block body: the first two offsets bracket the header.
            start = 4 + int.from_bytes(value[4:8], "little")
            end = 4 + int.from_bytes(value[8:12], "little")
            headers[num] = value[start:end]
            blocks_by_number[num] = len(value)
        if num in ids and db == 4:
            signatures[num] = value
    require(ids.keys() == signatures.keys() == headers.keys(), "incomplete signed block dump")
    for n, (_, expected) in ids.items():
        require(block_id(headers[n]) == expected, f"block {n} does not match push result")
        verify_signature(folder, expected, signatures[n])
    result = {f"table{DEPLOYMENT_TABLE}": {"rows": rows, "logicalBytes": logical_bytes}}
    for phase in phases:
        used = [n for n, (kind, _) in ids.items() if kind == phase]
        result[phase] = dict(signed=len(used), packedBlockBytes=sum(blocks_by_number[n] for n in used),
                             packedHeaderBytes=sum(len(headers[n]) for n in used),
                             sigBytes=sum(len(signatures[n]) for n in used))
    return result


def run_chain(args, active):
    folder = args.work / ("on" if active else "off")
    env = prepare(folder, active)
    flags = [args.node, "db", "-l", folder / "x", "-p", "lab", "--host", HOST,
             "--insecure-test-mode"]
    api = client(folder)
    phases = ["accounts", "sites"]
    with (folder / "node.log").open("wb") as log:
        node = subprocess.Popen(flags, cwd=folder, env=env, stdout=log, stderr=log)
        try:
            result = boot(args, folder, node, api, env)
            result.update(active=active, nodeSha256=sha(args.node.read_bytes()).hex())
            for phase in phases:
                submit(api, phase, WARMUP, 1, result["cid"])
                submit(api, phase, WARMUP + 1, BATCH, result["cid"])
            for phase in phases:
                result[phase] = bulk(folder, api, phase, result["cid"])
                write(folder / "result.json", result)
            result["verification"] = check_sites(api, result["cid"])
            result["html"] = deliver(folder, result)
            if active:
                result["proof"] = deliver(folder, result, signed=True)
                if args.pssz:
                    result["pssz"] = deliver(folder, result, signed=True, binary=True)
            result["changes"] = change_test(folder, api, result, active)
            write(folder / "result.json", result)
        finally:
            node.terminate()
            try:
                node.wait(timeout=40)
            except subprocess.TimeoutExpired:
                node.kill()
                node.wait()
                raise
    with (folder / "dump.log").open("wb") as log:
        subprocess.run([args.node, "db", "--dump-state", "state.dump", "--dump-dbs=2,3,4",
                        "--insecure-test-mode"], cwd=folder, env=env, stdout=log, stderr=log,
                       timeout=120, check=True)
    result["storage"] = audit_disk(folder, phases)
    require((result["storage"][f"table{DEPLOYMENT_TABLE}"]["rows"] > 0) == active,
            "unexpected state after stop")
    if active:
        wanted = {json.loads(line)["block"]["number"]
                  for line in (folder / "sites.jsonl").read_text().splitlines()}
        metrics = {}
        for line in (folder / "node.log").read_text().splitlines():
            if "DEPLOYMENT block=" in line:
                data = {k: int(v) for k, v in re.findall(r"([a-z_]+)=(-?[0-9]+)", line)}
                metrics[data["block"]] = data
        require(wanted.issubset(metrics), "node did not report deployment metrics")
        result["directory"] = {k: sum(metrics[n][k] for n in wanted)
                               for k in ("changed", "added_bytes", "write_bytes", "writes", "reads", "us")}
        result["directory"]["max_depth"] = max(metrics[n]["max_depth"] for n in wanted)
        result["directory"]["usStats"] = stats([metrics[n]["us"] for n in wanted])
        result["directory"]["single"] = {name: metrics[tx["block"]["number"]]
                                          for name, tx in result["changes"].items()}
        require(result["directory"]["changed"] == N, "wrong number of changed deployments")
    write(folder / "result.json", result)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pssz", action="store_true", help="also fetch all binary proofs")
    parser.add_argument("--node", type=Path, required=True)
    parser.add_argument("--cli", type=Path, required=True)
    parser.add_argument("--packages", type=Path, required=True)
    parser.add_argument("--work", type=Path, required=True, help="new, empty path")
    args = parser.parse_args()
    os.umask(0o077)
    args.work = args.work.resolve()
    args.work.mkdir(mode=0o700, parents=True, exist_ok=False)
    for field in ("node", "cli", "packages"):
        setattr(args, field, getattr(args, field).resolve(strict=True))
    # psinode finds node-local service packages relative to the executable.
    staged = args.work / "bin/psinode-rs"
    staged.parent.mkdir()
    staged.write_bytes(args.node.read_bytes())
    staged.chmod(0o700)
    args.node = staged
    link = args.work / "share/psibase/packages"
    link.parent.mkdir(parents=True)
    link.symlink_to(args.packages, target_is_directory=True)
    for i in range(WARMUP + BATCH + 1):
        require(number_to_account(account_to_number(account(i))) == account(i), "bad test name")
    control = run_chain(args, False)
    candidate = run_chain(args, True)
    require(control["nodeSha256"] == candidate["nodeSha256"] and control["cid"] == candidate["cid"],
            "control and candidate used different binaries or sites")
    write(args.work / "report.json", dict(control=control, candidate=candidate))
    print("Wrote", args.work / "report.json")


if __name__ == "__main__":
    main()

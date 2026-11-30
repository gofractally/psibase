#!/usr/bin/env python3
"""Tests of psibase-wasi-run (gofractally/psibase#2320).

Usage: test_wasi_run.py <build directory>

Builds tool.rs for WASI, fills a throwaway file store, and runs commands over
it. Content ids are worked out here independently of the runner (the IPFS
rules: CIDv1, sha2-256, raw leaves, 1 MiB parts), so what the runner writes is
checked against a second implementation, not against itself.
"""
import base64
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
BUILD = os.path.abspath(sys.argv.pop(1)) if len(sys.argv) > 1 else os.getcwd()
RUNNER = os.path.join(BUILD, "psibase-wasi-run")
PART = 1 << 20


def varint(n):
    out = b""
    while n >= 0x80:
        out += bytes([n & 0x7F | 0x80])
        n >>= 7
    return out + bytes([n])


def cid_text(codec, digest):
    return "b" + base64.b32encode(bytes([1, codec, 0x12, 0x20]) + digest).decode().lower().rstrip("=")


def cid_bytes(cid):
    text = cid[1:].upper()
    return base64.b32decode(text + "=" * (-len(text) % 8))


def pb_field(number, data):
    return varint((number << 3) | 2) + varint(len(data)) + data


def dag_pb(links, data):
    out = b""
    for name, cid, size in links:
        inner = pb_field(1, cid_bytes(cid)) + pb_field(2, name.encode()) + varint(3 << 3) + varint(size)
        out += pb_field(2, inner)
    return out + pb_field(1, data)


class Store:
    """The node's file store on disk, as x-ipfs lays it out."""

    def __init__(self, root):
        self.root = root

    def path(self, name):
        return os.path.join(self.root, "x-ipfs", "files", name[:2], name)

    def has(self, name):
        return os.path.exists(self.path(name))

    def write(self, name, data):
        os.makedirs(os.path.dirname(self.path(name)), exist_ok=True)
        with open(self.path(name), "wb") as f:
            f.write(data)

    def read(self, name):
        with open(self.path(name), "rb") as f:
            return f.read()

    def add_file(self, data):
        """Returns (cid, size a link to it carries)."""
        if len(data) <= PART:
            digest = hashlib.sha256(data).digest()
            self.write("f" + digest.hex(), data)
            return cid_text(0x55, digest), len(data)
        parts = [data[i:i + PART] for i in range(0, len(data), PART)]
        links = [("", cid_text(0x55, hashlib.sha256(p).digest()), len(p)) for p in parts]
        ufs = varint(1 << 3) + varint(2) + varint(3 << 3) + varint(len(data))
        ufs += b"".join(varint(4 << 3) + varint(len(p)) for p in parts)
        node = dag_pb(links, ufs)
        digest = hashlib.sha256(node).digest()
        self.write("n" + digest.hex(), node)
        self.write("f" + digest.hex(), data)
        return cid_text(0x70, digest), len(data) + len(node)

    def add_dir(self, tree):
        """tree: name -> bytes (a file) or dict (a directory). Returns (cid, size)."""
        links = []
        for name in sorted(tree):
            value = tree[name]
            cid, size = self.add_dir(value) if isinstance(value, dict) else self.add_file(value)
            links.append((name, cid, size))
        node = dag_pb(links, varint(1 << 3) + varint(1))
        digest = hashlib.sha256(node).digest()
        self.write("n" + digest.hex(), node)
        return cid_text(0x70, digest), len(node) + sum(l[2] for l in links)


class WasiRun(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.mkdtemp(prefix="wasi-run-test-")
        wasm = os.path.join(cls.tmp, "tool.wasm")
        subprocess.run(["rustc", "--target", "wasm32-wasip1", "-O", "-o", wasm,
                        os.path.join(HERE, "tool.rs")], check=True)
        cls.base = Store(os.path.join(cls.tmp, "base"))
        with open(wasm, "rb") as f:
            cls.tool, _ = cls.base.add_file(f.read())
        cls.text = b"one two three\nfour five\n"
        cls.home, cls.home_size = cls.base.add_dir({
            "notes": {"a.txt": cls.text, "b.txt": b"second file\n"},
            "readme.md": b"# home\n",
            "zeta.txt": b"last\n",
        })

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def setUp(self):
        # Each test gets a store of its own, so what one run leaves there
        # cannot be mistaken for another's.
        self.store = Store(tempfile.mkdtemp(prefix="store-", dir=self.tmp))
        shutil.copytree(self.base.root, self.store.root, dirs_exist_ok=True)

    def run_job(self, args, root=None, keep=(), env=(), extra=()):
        """Runs one command. Returns (result, console)."""
        scratch = tempfile.mkdtemp(prefix="job-", dir=self.tmp)
        result = os.path.join(self.tmp, "result-%s.json" % os.path.basename(scratch))
        cmd = [RUNNER, "--store", self.store.root, "--scratch", scratch, "--result", result,
               "--wasm", self.tool]
        if root:
            cmd += ["--root", root]
        for glob in keep:
            cmd += ["--keep", glob]
        for item in env:
            cmd += ["--env", item]
        cmd += list(extra) + ["--", "tool"] + list(args)
        done = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=120)
        self.assertEqual(done.returncode, 0, done.stdout.decode())
        self.assertFalse(os.path.exists(scratch), "the scratch folder is removed")
        with open(result) as f:
            return json.load(f), done.stdout.decode()

    def test_output_is_the_input_plus_what_was_kept(self):
        result, console = self.run_job(["count", "/notes/a.txt", "/out/count.txt"], root=self.home,
                                       keep=["out/**"], env=["GREETING=hello"])
        self.assertEqual(result["status"], "exited")
        self.assertEqual(result["exitCode"], 0)
        self.assertFalse(result["clockUsed"])
        self.assertFalse(result["randomUsed"])
        # The listing comes back in name order, whatever the disk's order is
        self.assertEqual(console.splitlines()[0], "notes out readme.md tmp zeta.txt")
        self.assertIn("GREETING=hello", console)

        counted = b"2 5 %d\n" % len(self.text)
        expected, size = Store(os.path.join(self.tmp, "check")).add_dir({
            "notes": {"a.txt": self.text, "b.txt": b"second file\n"},
            "out": {"count.txt": counted},
            "readme.md": b"# home\n",
            "zeta.txt": b"last\n",
        })
        self.assertEqual(result["outputRoot"], expected)
        self.assertEqual(result["outputSize"], size)
        self.assertEqual([(c["path"], c["change"]) for c in result["changes"]], [("out/count.txt", "added")])
        change = result["changes"][0]
        self.assertEqual(change["sha256"], hashlib.sha256(counted).hexdigest())
        self.assertEqual(change["size"], len(counted))
        # The temporary file is not in the store; the kept one is
        self.assertFalse(self.store.has("f" + hashlib.sha256(b"not worth keeping\n").hexdigest()))
        self.assertEqual(self.store.read("f" + change["sha256"]), counted)

    def test_the_same_job_gives_the_same_result(self):
        first, console1 = self.run_job(["count", "/notes/a.txt", "/out/count.txt"], root=self.home)
        again, console2 = self.run_job(["count", "/notes/a.txt", "/out/count.txt"], root=self.home)
        self.assertEqual(first["outputRoot"], again["outputRoot"])
        self.assertEqual(first["changes"], again["changes"])
        self.assertEqual(console1, console2)

    def test_no_keep_filter_keeps_everything(self):
        result, _ = self.run_job(["count", "/notes/a.txt", "/count.txt"], root=self.home)
        self.assertEqual(sorted(c["path"] for c in result["changes"]), ["count.txt", "tmp/scratch.txt"])

    def test_clock_and_random_are_the_requests(self):
        a, out_a = self.run_job(["time"], extra=["--clock", "1700000000000000000", "--seed", "abc"])
        b, out_b = self.run_job(["time"], extra=["--clock", "1700000000000000000", "--seed", "abc"])
        c, out_c = self.run_job(["time"], extra=["--clock", "1700000000000000000", "--seed", "xyz"])
        self.assertTrue(a["clockUsed"] and a["randomUsed"])
        self.assertEqual(out_a, out_b)
        self.assertEqual(out_a.split()[0], "1700000000000000000")
        self.assertNotEqual(out_a, out_c)

    def test_a_large_output_is_stored_in_parts(self):
        size = 3 * PART + 4321
        result, _ = self.run_job(["big", "/big.bin", str(size)])
        change = result["changes"][0]
        self.assertEqual(change["size"], size)
        data = self.store.read("f" + cid_bytes(change["cid"])[4:].hex())
        self.assertEqual(len(data), size)
        self.assertEqual(change["sha256"], hashlib.sha256(data).hexdigest())
        check = Store(os.path.join(self.tmp, "check-big"))
        cid, linked = check.add_file(data)
        self.assertEqual(change["cid"], cid)
        expected, total = check.add_dir({"big.bin": data})
        self.assertEqual(result["outputRoot"], expected)
        self.assertEqual(result["outputSize"], total)

    def test_removing_a_file(self):
        result, _ = self.run_job(["rm", "/zeta.txt"], root=self.home)
        self.assertEqual(result["changes"], [{"path": "zeta.txt", "change": "removed"}])
        expected, _ = Store(os.path.join(self.tmp, "check-rm")).add_dir({
            "notes": {"a.txt": self.text, "b.txt": b"second file\n"},
            "readme.md": b"# home\n",
        })
        self.assertEqual(result["outputRoot"], expected)
        # Outside the filter, the removal is not applied
        untouched, _ = self.run_job(["rm", "/zeta.txt"], root=self.home, keep=["out/**"])
        self.assertEqual(untouched["outputRoot"], self.home)
        self.assertEqual(untouched["changes"], [])

    def test_nothing_changed_gives_the_input_root(self):
        result, _ = self.run_job(["escape", "/notes/a.txt"], root=self.home)
        self.assertEqual(result["outputRoot"], self.home)
        self.assertEqual(result["outputSize"], self.home_size)

    def test_the_folder_is_all_there_is(self):
        for path in ["/../../../etc/hosts", "/etc/hosts", "../" * 12 + "etc/hosts"]:
            _, console = self.run_job(["escape", path], root=self.home)
            self.assertIn("refused", console, path)

    def test_a_failing_command(self):
        result, console = self.run_job(["fail"], root=self.home)
        self.assertEqual((result["status"], result["exitCode"]), ("exited", 3))
        self.assertIn("it did not work", console)
        self.assertEqual(result["outputRoot"], self.home)

    def test_time_limit(self):
        result, _ = self.run_job(["spin"], extra=["--time-limit", "500"])
        self.assertEqual(result["status"], "time-limit")
        self.assertLess(result["elapsedNs"], 5_000_000_000)

    def test_memory_limit(self):
        result, _ = self.run_job(["grow"], extra=["--memory", str(64 << 20), "--time-limit", "20000"])
        self.assertNotEqual((result["status"], result["exitCode"]), ("exited", 0))

    def test_not_wasm(self):
        junk, _ = self.store.add_file(b"this is not a program")
        scratch = tempfile.mkdtemp(prefix="job-", dir=self.tmp)
        result = os.path.join(self.tmp, "result-junk.json")
        done = subprocess.run([RUNNER, "--store", self.store.root, "--scratch", scratch,
                               "--result", result, "--wasm", junk, "--", "x"],
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        self.assertEqual(done.returncode, 0, done.stdout.decode())
        with open(result) as f:
            self.assertEqual(json.load(f)["status"], "refused")


if __name__ == "__main__":
    unittest.main(verbosity=2)

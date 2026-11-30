#!/usr/bin/env python3
"""Fills a local node's file store with compilers built for WebAssembly and
prints the directory to offer as the provider's tools.

Usage: toolbox.py <store directory>
       (the node's file store, e.g. ~/psibase-local/chain/state/files)

The directory it makes:

    bin/clang.wasm  bin/wasm-ld.wasm  bin/rustc.wasm
    cxx/share/wasi-sysroot/...   cxx/lib/clang/<version>/...
    rust/lib/rustlib/wasm32-wasip1/lib/...
    psibase/include  psibase/boost  psibase/sysroot  psibase/lib
                                 (what a C++ psibase service builds against)

Where the pieces come from is set by environment variables; a piece whose
source is missing is left out, and the page then offers what is there.

    CLANG_WASM, WASM_LD_WASM   the two LLVM tools as WASI programs
    WASI_SDK                   a wasi-sdk (for its sysroot and clang headers)
    RUSTC_WASM                 rustc as a WASI program
    RUST_SYSROOT               its sysroot (lib/rustlib/wasm32-wasip1/lib)
    PSIBASE_SRC, PSIBASE_BUILD a psibase source tree and its build directory

It writes straight into the store's directory, which is quick and only
possible on the node's own machine. Formats are IPFS's: CIDv1, sha2-256, raw
leaves, parts of exactly 1 MiB. The last line printed is "<content id> <size>".
"""
import base64
import hashlib
import os
import sys

PART = 1 << 20
HOME = os.path.expanduser("~")
SOURCES = {
    "CLANG_WASM": HOME + "/gofractally/psizam/build/bootstrap-2026-09-16/stage1/clang.wasm",
    "WASM_LD_WASM": HOME + "/gofractally/psizam/build/bootstrap-2026-09-16/stage1/wasm-ld.wasm",
    "WASI_SDK": HOME + "/wasi-sdk",
    "RUSTC_WASM": HOME + "/psiserve/build/rust-wasi/toolchain/bin/rustc.wasm",
    "RUST_SYSROOT": HOME + "/psiserve/build/rust-wasi/toolchain",
}


def source(name):
    path = os.environ.get(name, SOURCES[name])
    return path if os.path.exists(path) else None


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


def field(number, data):
    return varint((number << 3) | 2) + varint(len(data)) + data


def dag_pb(links, data):
    out = b""
    for name, cid, size in links:
        out += field(2, field(1, cid_bytes(cid)) + field(2, name.encode()) + varint(3 << 3) + varint(size))
    return out + field(1, data)


class Store:
    def __init__(self, root, service="x-ipfs"):
        self.dir = os.path.join(root, service, "files")

    def write(self, name, data):
        path = os.path.join(self.dir, name[:2], name)
        if os.path.exists(path):
            return
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path + ".part", "wb") as f:
            f.write(data)
        os.replace(path + ".part", path)

    def add_file(self, path):
        """Returns (content id, the size a link to it carries)."""
        with open(path, "rb") as f:
            data = f.read()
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
        """tree: name -> path of a file, or dict. Returns (content id, size)."""
        links = []
        for name in sorted(tree):
            value = tree[name]
            cid, size = self.add_dir(value) if isinstance(value, dict) else self.add_file(value)
            links.append((name, cid, size))
        node = dag_pb(links, varint(1 << 3) + varint(1))
        digest = hashlib.sha256(node).digest()
        self.write("n" + digest.hex(), node)
        return cid_text(0x70, digest), len(node) + sum(link[2] for link in links)


def tree(path, keep=lambda name: True):
    out = {}
    for name in sorted(os.listdir(path)):
        full = os.path.join(path, name)
        if os.path.islink(full) or not keep(name):
            continue
        if os.path.isdir(full):
            out[name] = tree(full)
        elif os.path.getsize(full) > 0:
            out[name] = full
    return out


def merge(into, more, where=""):
    """Adds the tree `more` to `into`; the same file at the same path must be the same file."""
    for name, value in more.items():
        if isinstance(value, dict):
            merge(into.setdefault(name, {}), value, where + name + "/")
        elif name in into and into[name] != value:
            with open(into[name], "rb") as a, open(value, "rb") as b:
                if a.read() != b.read():
                    raise SystemExit(f"two different headers at {where}{name}: {into[name]} and {value}")
        else:
            into[name] = value


def psibase_sdk():
    """What a C++ psibase service is compiled and linked against, from a
    source tree and its build: the headers, the libraries, and the C and C++
    library the libraries were built with.

        psibase/include        psibase, psio and every service's headers
        psibase/boost/boost    Boost headers
        psibase/sysroot        the build's wasi sysroot (wasm32-wasip1)
        psibase/lib            static libraries a service links
    """
    src = os.environ.get("PSIBASE_SRC", HOME + "/psibase-verify-lean")
    build = os.environ.get("PSIBASE_BUILD", HOME + "/psibase-verify-lean-build")
    commands = os.path.join(build, "wasm", "compile_commands.json")
    if not os.path.exists(commands):
        return None
    import json
    import shlex
    entry = next((c for c in json.load(open(commands)) if c["file"].endswith("/AuthAny/src/AuthAny.cpp")), None)
    if not entry:
        return None
    args = shlex.split(entry["command"])
    sysroot = next(a.split("=", 1)[1] for a in args if a.startswith("--sysroot="))
    dirs = [a[2:] for a in args if a.startswith("-I")]
    dirs += [args[i + 1] for i, a in enumerate(args) if a == "-isystem"]
    include, boost = {}, None
    for d in dirs:
        if d.rstrip("/").endswith("/boost"):
            boost = {"boost": tree(os.path.realpath(os.path.join(d, "boost")))}
        elif os.path.isdir(d):
            merge(include, tree(d))
    lib = {}
    for name in ("libpsibase-service-base.a", "libpsibase.a", "libc++abi-replacements.a",
                 "libc-simple-malloc.a", "libpsibase-service-wasi-polyfill.a"):
        lib[name] = os.path.join(build, "wasm", "libraries", "psibase", name)
    for name in ("libcrypto.a", "libz.a"):
        lib[name] = os.path.join(build, "wasm", "deps", "lib", name)
    if not boost or not all(os.path.exists(p) for p in lib.values()):
        return None
    root = {"include": {"wasm32-wasip1": tree(sysroot + "/include/wasm32-wasip1")},
            # Static libraries only: nothing links the LTO or shared variants
            "lib": {"wasm32-wasip1": tree(sysroot + "/lib/wasm32-wasip1", lambda n: n.endswith((".a", ".o")))}}
    if os.path.isdir(sysroot + "/include/c++"):
        root["include"]["c++"] = tree(sysroot + "/include/c++")
    return {"include": include, "boost": boost, "sysroot": root, "lib": lib}


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    store = Store(os.path.expanduser(sys.argv[1]))
    tools = {"bin": {}}
    for env, name in (("CLANG_WASM", "clang.wasm"), ("WASM_LD_WASM", "wasm-ld.wasm"), ("RUSTC_WASM", "rustc.wasm")):
        path = source(env)
        if path:
            tools["bin"][name] = path
        else:
            print(f"leaving out {name}: set {env}", file=sys.stderr)
    sdk = source("WASI_SDK")
    if sdk and "clang.wasm" in tools["bin"]:
        sysroot = os.path.join(sdk, "share", "wasi-sysroot")
        clang = os.path.join(sdk, "lib", "clang")
        tools["cxx"] = {
            "share": {"wasi-sysroot": {
                "include": {"wasm32-wasip1": tree(sysroot + "/include/wasm32-wasip1"), "c++": tree(sysroot + "/include/c++")},
                "lib": {"wasm32-wasip1": tree(sysroot + "/lib/wasm32-wasip1")}}},
            "lib": {"clang": {v: tree(os.path.join(clang, v)) for v in sorted(os.listdir(clang))}},
        }
    rust = source("RUST_SYSROOT")
    if rust and "rustc.wasm" in tools["bin"]:
        lib = os.path.join(rust, "lib", "rustlib", "wasm32-wasip1", "lib")
        # The standard library's archives, each with its metadata beside it
        archives = {n[:-5] for n in os.listdir(lib) if n.endswith(".rlib")}
        libs = {n: os.path.join(lib, n) for n in sorted(os.listdir(lib)) if n.rsplit(".", 1)[0] in archives}
        libs["self-contained"] = {n: os.path.join(lib, "self-contained", n) for n in ("crt1-command.o", "libc.a")}
        tools["rust"] = {"lib": {"rustlib": {"wasm32-wasip1": {"lib": libs}}}}
    sdk = psibase_sdk()
    if sdk and "clang.wasm" in tools["bin"]:
        tools["psibase"] = sdk
    else:
        print("leaving out the psibase service SDK: set PSIBASE_SRC, PSIBASE_BUILD", file=sys.stderr)
    cid, size = store.add_dir(tools)
    print("programs:", ", ".join(sorted(tools["bin"])) or "none", file=sys.stderr)
    print(cid, size)


if __name__ == "__main__":
    main()

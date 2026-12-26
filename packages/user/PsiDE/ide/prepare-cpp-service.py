#!/usr/bin/env python3
"""Build the pinned C++ service SDK pack. Only SDK maintainers run this.

Use a PSIDK with LLVM 21, a matching Wasm OpenSSL install, a prepared
Psiserve LLVM/WASI build and the same source checkout as the chain.
Run after prepare-cpp.mjs and before lock-sdk.mjs.
"""
import argparse
import gzip
import os
from pathlib import Path
import shlex
import shutil
import struct
import subprocess
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
for name in ("checkout", "psidk", "openssl", "llvm-wasi", "destination"):
    parser.add_argument("--" + name, type=Path, required=True)
args = parser.parse_args()
repo, sdk, ssl, llvm, dest = [p.resolve() for p in vars(args).values()]
sysroot = sdk / "share/wasi-sysroot"
clang = sdk / "lib/clang/21"
users = sorted(p for section in ("system", "local", "user")
               for p in (repo / "packages" / section).glob("*/include"))
common = repo / "libraries/psibase/common"
service = repo / "libraries/psibase/service/src"
inc = [common / "include", repo / "external/psio/cpp/include", *users]
env = {**os.environ, "SOURCE_DATE_EPOCH": "946684800", "LC_ALL": "C"}
dest.mkdir(exist_ok=True, parents=True)

def run(*argv, cwd):
    subprocess.run(argv, check=True, cwd=cwd, env=env)

def prepare(tmp):
    # The default Clang driver stack is too small for PSIO reflection.
    driver = llvm / "clang-wasi-build/tools/clang/tools/driver"
    link = shlex.split((driver / "CMakeFiles/clang.dir/link.txt").read_text())
    link[link.index("-o") + 1] = str(tmp / "clang.wasm")
    run(*link, "-Wl,-z,stack-size=8388608", cwd=driver)
    ar = sdk / "bin/llvm-ar"
    flags = ["--no-default-config", "--target=wasm32-wasip1",
             "--sysroot=" + str(sysroot), "-O1", "-ffile-prefix-map=" + str(repo) + "=/sdk"]
    cxx = [sdk / "bin/clang++", *flags, "-std=c++23", "-fno-exceptions",
           "-msimd128", "-mbulk-memory", "-DCOMPILING_WASM", "-DCOMPILING_SERVICE",
           "-DPSIO_CODEC_ABORT_HANDLER=psibase_psio_codec_abort",
           *["-I" + str(p) for p in inc + [ssl / "include"]]]
    libs = sysroot / "lib/wasm32-wasip1"
    archives = {
        "libpsibase-service-base.a": [service / (f + ".cpp") for f in
            ("Service", "Table", "arguments", "intrinsic", "callInto")],
        "libpsibase-service-verbose-abort.a": [service / "verbose_abort_message.cpp"],
        "libpsibase-service-wasi-polyfill.a": [
            *sorted((service / "wasi-polyfill").glob("*.cpp")), service / "time.c", service / "ossl.c"],
        # Match the Wasm common library in libraries/psibase/CMakeLists.txt.
        # Exclude fileUtil and package, which read packages from a host filesystem.
        "libpsibase.a": [common / "src" / (f + ".cpp") for f in (
            "HttpHeaders", "KvMerkle", "Rpc", "SocketInfo", "TransactionTree",
            "WebSocket", "api", "base64", "block", "blockStore", "codecAbort",
            "crypto", "db", "indexRequests", "jwt", "nativeTables", "pem",
            "schema", "semver", "serviceEntry", "siteFiles", "trace", "usage",
            "wif", "zip",
        )],
        "libc-simple-malloc.a": [service / "simple_malloc.cpp"],
        "libc++abi-replacements.a": [service / "abort_message.cpp"],
    }
    for out, original, drop in [("libc-simple-malloc.a", "libc.a", "dlmalloc.o"),
                                ("libc++abi-replacements.a", "libc++abi.a", "abort_message.cpp.o")]:
        shutil.copyfile(libs / original, tmp / out)
        run(ar, "d", out, drop, cwd=tmp)
    for name, sources in archives.items():
        objects = []
        for src in sources:
            obj = src.name + ".o"
            tool = cxx if src.suffix == ".cpp" else [sdk / "bin/clang", *flags]
            run(*tool, "-c", src, "-o", obj, cwd=tmp)
            objects.append(obj)
        run(ar, "rcsD", name, *objects, cwd=tmp)
    files = {"lib/" + lib: tmp / lib for lib in archives}
    files.update({"lib/libc++.a": libs / "libc++.a", "lib/libcrypto.a": sysroot / "lib/libcrypto.a",
                  "lib/rt.a": clang / "lib/wasm32-unknown-wasip1/libclang_rt.builtins.a"})
    files["lib/libz.a"] = sysroot / "lib/libz.a"
    def tree(source, name):
        if not source.is_dir():
            raise ValueError("Missing headers " + str(source))
        for p in source.rglob("*"):
            if p.is_file() and not p.name.startswith("."):
                path = name + "/" + p.relative_to(source).as_posix()
                if path in files and files[path].read_bytes() != p.read_bytes():
                    raise ValueError("Conflicting SDK header " + path)
                files[path] = p
    for folder in ["wasm32-wasip1", "rapidjson", "boost"]:
        tree(sysroot / "include" / folder, "include/" + folder)
    tree(clang / "include", "clang")
    for path in inc:
        tree(path, "include")
    # Stable byte order and virtual filenames. The uncompressed stream is
    # simple enough to mount without a ZIP library in an offline worker.
    with (tmp / "service.pack").open("wb") as target, gzip.GzipFile(
            filename="", fileobj=target, mode="wb", compresslevel=5, mtime=0) as pack:
        for path, file in sorted(files.items()):
            name, data = path.encode(), file.read_bytes()
            pack.write(struct.pack("<II", len(name), len(data)) + name + data)
    for name in ("service.pack", "clang.wasm"):
        shutil.copyfile(tmp / name, dest / name)
    print(len(files), "inputs,", (dest / "service.pack").stat().st_size, "compressed bytes")

with tempfile.TemporaryDirectory() as work:
    env["TMPDIR"] = work
    prepare(Path(work))

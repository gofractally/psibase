#!/usr/bin/env python3
"""The C++ node and the Rust node build against the same psitri and the same
wasm engine (gofractally/psibase#2389). Both are consensus: a store one node
writes the other reads, and a module compiles to the same costs. Nothing
keeps the pins in step but this check.

  check-pins.py <psibase source dir> [<psizam source dir>]

psizam's directory defaults to <source>/external/psizam, where the build
fetches it. Prints every pin it compared; exits 1 on any difference or on
anything it could not read.
"""
import re
import sys
from pathlib import Path


def fail(problems):
    for p in problems:
        print('MISMATCH: ' + p)
    sys.exit(1)


def one(pattern, path, what):
    found = re.findall(pattern, path.read_text(), re.S)
    if len(set(found)) != 1:
        fail(['%s: expected one %s, found %s' % (path, what, sorted(set(found)) or 'none')])
    return found[0]


def main():
    if len(sys.argv) not in (2, 3):
        print(__doc__)
        sys.exit(2)
    src = Path(sys.argv[1])
    psizam = Path(sys.argv[2]) if len(sys.argv) == 3 else src / 'external' / 'psizam'
    problems = []

    deps = src / 'cmake' / 'PsibaseDependencies.cmake'
    cpp_psitri = one(r'FetchContent_Declare\(psitri\b.*?GIT_TAG\s+([0-9a-f]{40})', deps, 'psitri GIT_TAG')
    cpp_psizam = one(r'FetchContent_Declare\(psizam\b.*?GIT_TAG\s+([0-9a-f]{40})', deps, 'psizam GIT_TAG')
    print('C++   psitri   %s  (%s)' % (cpp_psitri, deps.relative_to(src)))
    print('C++   psizam   %s' % cpp_psizam)

    # psitri: the revision the Rust crate asks for, and what each lock file resolved it to
    manifest = src / 'rust' / 'node' / 'psinode-storage' / 'Cargo.toml'
    asked = one(r'psitri\s*=\s*\{[^}]*rev\s*=\s*"([0-9a-f]+)"', manifest, 'psitri rev')
    print('Rust  psitri   %s  (%s)' % (asked, manifest.relative_to(src)))
    if not cpp_psitri.startswith(asked):
        problems.append('psitri: C++ pins %s, %s asks for %s' % (cpp_psitri, manifest.relative_to(src), asked))
    # The node workspace is rust/node; the SDK workspace (rust/) has no psitri.
    node_lock = src / 'rust' / 'node' / 'Cargo.lock'
    for lock in [node_lock]:
        got = set(re.findall(r'gofractally/psitri\.git\?[^#"]*#([0-9a-f]{40})', lock.read_text()))
        print('Rust  psitri   %s  (%s)' % (' '.join(sorted(got)) or 'none', lock.relative_to(src)))
        if got != {cpp_psitri}:
            problems.append('psitri: C++ pins %s, %s has %s' % (cpp_psitri, lock.relative_to(src), sorted(got) or 'none'))

    # The wasm engine: the C++ node's is whatever the pinned psizam's shim names
    shim = psizam / 'wasmtime' / 'shim' / 'Cargo.toml'
    if not shim.is_file():
        fail(problems + ['%s is not there: cannot read the C++ node\'s wasmtime revision' % shim])
    engine = r'(?m)^wasmtime\s*=\s*\{[^}]*rev\s*=\s*"([0-9a-f]{40})"'
    cpp_wasmtime = one(engine, shim, 'wasmtime rev')
    print('C++   wasmtime %s  (psizam wasmtime/shim/Cargo.toml)' % cpp_wasmtime)
    for manifest in [src / 'rust' / 'node' / 'psinode-vm' / 'Cargo.toml', src / 'rust' / 'node' / 'psitest' / 'Cargo.toml']:
        got = one(engine, manifest, 'wasmtime rev')
        print('Rust  wasmtime %s  (%s)' % (got, manifest.relative_to(src)))
        if got != cpp_wasmtime:
            problems.append('wasmtime: psizam\'s shim pins %s, %s pins %s' % (cpp_wasmtime, manifest.relative_to(src), got))
    lock = node_lock
    got = set(re.findall(r'gofractally/wasmtime\?[^#"]*#([0-9a-f]{40})', lock.read_text()))
    print('Rust  wasmtime %s  (%s)' % (' '.join(sorted(got)) or 'none', lock.relative_to(src)))
    if got != {cpp_wasmtime}:
        problems.append('wasmtime: psizam\'s shim pins %s, %s has %s' % (cpp_wasmtime, lock.relative_to(src), sorted(got) or 'none'))

    if problems:
        fail(problems)
    print('pins agree')


if __name__ == '__main__':
    main()

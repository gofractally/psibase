#!/usr/bin/env python3
"""Compares the node-local databases and `writeOnly` of a C++ node with the
Rust node's (plan T18/T19, acceptance "subjective state and callbacks").

    compare_subjective.py CPP.statedump RUST.dump

CPP.statedump: `psitest state-dump.wasm <node dir> <out> 1 64 65` on the
stopped C++ node (rust/node/psinode-difftest/state-dump). RUST.dump: what
`psinode-http-serve` writes with PSINODE_HTTP_DUMP.

Rows are grouped by database and by the service or native table that owns
them, and each group is reported: rows equal, rows that differ, rows only
one node has. Nothing is hidden; whether a group is deterministic is said
in rust/node/psinode-http/NOTES.md, not decided here.
"""
import struct
import sys

NAMES = {1: 'writeOnly', 64: 'subjective', 65: 'nativeSubjective'}
CHARS = '-0123456789abcdefghijklmnopqrstuvwxyz+'  # for a readable guess only


def read_cpp(path):
    data = open(path, 'rb').read()
    pos = 8
    rows = {}
    while pos < len(data):
        db, klen = struct.unpack_from('<II', data, pos)
        pos += 8
        key = data[pos:pos + klen]
        pos += klen
        vlen, = struct.unpack_from('<I', data, pos)
        pos += 4
        rows[(db, key)] = data[pos:pos + vlen]
        pos += vlen
    return rows


def read_rust(path):
    rows = {}
    for line in open(path):
        db, key, value = (line.rstrip('\n').split(' ') + [''])[:3]
        rows[(int(db), bytes.fromhex(key))] = bytes.fromhex(value)
    return rows


def account(value):
    """An AccountNumber as text, by the compression-free alphabet when it is one, else hex."""
    try:
        sys.path.insert(0, __import__('os').path.join(__import__('os').path.dirname(__file__), '..', '..', '..', '..',
                                                      'programs', 'psinode', 'tests'))
        import name
        return name.number_to_account(value)
    except Exception:
        return hex(value)


def owner(db, key):
    if db == 65:
        # native tables: table u16 big-endian, index u8
        return 'table %d' % struct.unpack('>H', key[:2])[0] if len(key) >= 2 else 'short key'
    if len(key) >= 8:
        return 'service ' + account(struct.unpack('>Q', key[:8])[0])
    return 'short key'


def main():
    cpp, rust = read_cpp(sys.argv[1]), read_rust(sys.argv[2])
    groups = {}
    for (db, key) in set(cpp) | set(rust):
        if db not in NAMES:
            continue
        g = groups.setdefault((db, owner(db, key)), {'equal': 0, 'different': [], 'cpp': [], 'rust': []})
        a, b = cpp.get((db, key)), rust.get((db, key))
        if a is None:
            g['rust'].append(key)
        elif b is None:
            g['cpp'].append(key)
        elif a == b:
            g['equal'] += 1
        else:
            g['different'].append(key)
    total = {'equal': 0, 'different': 0, 'cpp': 0, 'rust': 0}
    for (db, who), g in sorted(groups.items()):
        print('%-16s %-28s equal %5d  different %4d  only C++ %5d  only Rust %5d' % (
            NAMES[db], who, g['equal'], len(g['different']), len(g['cpp']), len(g['rust'])))
        total['equal'] += g['equal']
        for k in ('different', 'cpp', 'rust'):
            total[k] += len(g[k])
        show = int(sys.argv[3]) if len(sys.argv) > 3 else 3
        for kind in ('different', 'cpp', 'rust'):
            for key in sorted(g[kind])[:show]:
                a, b = cpp.get((db, key)), rust.get((db, key))
                print('    %-9s key %s' % (kind, key.hex()[:100]))
                if a is not None:
                    print('        C++  (%d bytes) %s' % (len(a), a[:60].hex()))
                if b is not None:
                    print('        Rust (%d bytes) %s' % (len(b), b[:60].hex()))
    print('total: equal %(equal)d, different %(different)d, only C++ %(cpp)d, only Rust %(rust)d' % total)


if __name__ == '__main__':
    main()

#!/usr/bin/env python3
"""Packs a directory tree of .wasm files into one file for tests/admission-data.

    tools/pack.py DIR OUT.pack

Format: the line "psinode-admission corpus 1\\n", then for each module, sorted
by its path relative to DIR: u16 LE length of the path, the path (UTF-8), u32
LE length of the module, the module. Standard library only.
"""
import os
import struct
import sys

root, out = sys.argv[1], sys.argv[2]
entries = []
for directory, _, files in os.walk(root):
    for name in files:
        if name.endswith(".wasm"):
            path = os.path.join(directory, name)
            entries.append((os.path.relpath(path, root), path))
entries.sort()
with open(out, "wb") as f:
    f.write(b"psinode-admission corpus 1\n")
    for rel, path in entries:
        data = open(path, "rb").read()
        rel = rel.encode()
        f.write(struct.pack("<H", len(rel)) + rel + struct.pack("<I", len(data)) + data)
print("%d modules, %d bytes" % (len(entries), os.path.getsize(out)))

#!/usr/bin/env python3
"""Check the Rust and C++ native table number registries before a build.

Some tables are only used by one node. Each number must name just one
table, and the same name (e.g. CODE_BY_HASH_TABLE and codeByHashTable)
must have the same number on both sides.
"""
import re
import sys
from pathlib import Path


def check(root):
    registries = {
        'rust/psibase/src/native_tables.rs':
            r'^\s*pub\s+const\s+(\w+)\s*:\s*NativeTable\s*=\s*([^;]+);',
        'libraries/psibase/common/include/psibase/nativeTables.hpp':
            r'^\s*static\s+constexpr\s+NativeTableNum\s+(\w+)\s*=\s*([^;]+);',
    }
    by_number = {}
    by_name = {}
    for path, pattern in registries.items():
        entries = re.findall(pattern, (root / path).read_text(), re.MULTILINE)
        if not entries:
            sys.exit(f'{path}: no native table declarations found')
        local = {}
        for name, literal in entries:
            if name == 'FAILED_INDEX_EVENT_TABLE':  # DbId::events, a separate namespace
                continue
            number = int(literal, 0)
            key = name.replace('_', '').lower()
            if number in local:
                sys.exit(f'{path}: native table {number} assigned to both {local[number]} and {name}')
            local[number] = name
            if by_number.setdefault(number, key) != key:
                sys.exit(f'{path}: native table {number} conflicts with {by_number[number]} in Rust')
            if by_name.setdefault(key, number) != number:
                sys.exit(f'{path}: {name} is {number} here but {by_name[key]} in Rust')


if __name__ == '__main__':
    check(Path(sys.argv[1]))

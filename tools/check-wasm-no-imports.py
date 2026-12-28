#!/usr/bin/env python3
"""A module that is to reach nothing: it has no imports, and its exports are the ones named.

    check-wasm-no-imports.py [--exports NAME,NAME,...] FILE.wasm

Reads the module's import section and its export section, and prints each export with its kind.
Exit 0 when the module imports nothing and, where --exports is given, exports exactly those names;
1 when it imports anything (each import is printed) or its exports are others; 2 when the file is
not there or is not a core WebAssembly module.

The reader of app.toml is built as such a module (rust/app-reader/module.sh): with no import, the
only thing it can do is answer from the bytes it is given. Its exports are
memory, cargo, input, output, plan.

Python standard library only.
"""
import sys

KIND = {0: 'function', 1: 'table', 2: 'memory', 3: 'global', 4: 'tag'}


class Bad(Exception):
    pass


class Reader:
    def __init__(self, data, at, end):
        self.data, self.at, self.end = data, at, end

    def byte(self):
        if self.at >= self.end:
            raise Bad('it ends in the middle of a section')
        self.at += 1
        return self.data[self.at - 1]

    def number(self):
        value = shift = 0
        while True:
            byte = self.byte()
            value |= (byte & 0x7f) << shift
            if not byte & 0x80:
                return value
            shift += 7
            if shift > 63:
                raise Bad('a number is too long')

    def name(self):
        size = self.number()
        if self.at + size > self.end:
            raise Bad('it ends in the middle of a name')
        self.at += size
        return self.data[self.at - size:self.at].decode('utf-8', 'replace')

    def limits(self):
        flags = self.byte()
        self.number()
        if flags & 1:
            self.number()


def read(data):
    """the imports (module.name, kind) and the exports (name, kind) of a core module"""
    if data[:4] != b'\0asm':
        raise Bad('it is not WebAssembly')
    if data[4:8] != b'\x01\0\0\0':
        raise Bad('it is a component, not a core module')
    imports, exports = [], []
    at = 8
    while at < len(data):
        head = Reader(data, at, len(data))
        section, size = head.byte(), head.number()
        body = Reader(data, head.at, head.at + size)
        if body.end > len(data):
            raise Bad('it ends in the middle of a section')
        at = body.end
        if section == 2:
            for _ in range(body.number()):
                name = body.name() + '.' + body.name()
                kind = body.byte()
                if kind == 0:
                    body.number()
                elif kind == 1:
                    body.byte()
                    body.limits()
                elif kind == 2:
                    body.limits()
                elif kind == 3:
                    body.byte()
                    body.byte()
                elif kind == 4:
                    body.byte()
                    body.number()
                else:
                    raise Bad('an import of kind %d' % kind)
                imports.append((name, KIND[kind]))
        elif section == 7:
            for _ in range(body.number()):
                name = body.name()
                kind = body.byte()
                body.number()
                exports.append((name, KIND.get(kind, 'kind %d' % kind)))
    return imports, exports


def main(args):
    wanted = None
    if args[:1] == ['--exports']:
        if len(args) < 2:
            print(__doc__)
            return 2
        wanted, args = sorted(args[1].split(',')), args[2:]
    if len(args) != 1:
        print(__doc__)
        return 2
    try:
        with open(args[0], 'rb') as f:
            data = f.read()
        imports, exports = read(data)
    except (OSError, Bad) as why:
        print('%s: %s' % (args[0], why))
        return 2
    print('%s: %d bytes, %d imports, %d exports' % (args[0], len(data), len(imports), len(exports)))
    for name, kind in exports:
        print('  exports %s, a %s' % (name, kind))
    failed = 0
    for name, kind in imports:
        print('  IMPORTS %s, a %s' % (name, kind))
        failed = 1
    if imports:
        print('the module has %d imports, and it is to have none' % len(imports))
    names = sorted(name for name, _ in exports)
    if wanted is not None and names != wanted:
        print('the module exports %s, and it is to export %s' % (', '.join(names), ', '.join(wanted)))
        failed = 1
    if not failed:
        print('no import' + ('' if wanted is None else ', and the exports are the ones named'))
    return failed


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))

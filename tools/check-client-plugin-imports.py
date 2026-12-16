#!/usr/bin/env python3
"""Every client plugin a package ships can reach its host.

  tools/check-client-plugin-imports.py <directory of .psi files>

A client plugin (`client/client-plugin.wasm` in a package) talks to its host
through the import `psi.send`. The runtime's `test-host` feature replaces
that with a played host for tests in the chain tester; a module built with
it loads in a browser and never answers. A feature can be turned on for
every crate of a workspace by its workspace-hack crate, without any crate
asking, so the built files are what is checked.

The packages read are those of the directory's index.json (every .psi file
where there is none). Exits 1 and names each plugin that does not import `psi.send`. Packages
store the file compressed (`.br`): that needs the `brotli` Python module or
the `brotli` command; with neither the exit is 3 and nothing was checked.
"""
import json
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path


def leb(data, pos):
    result = shift = 0
    while True:
        byte = data[pos]
        pos += 1
        result |= (byte & 0x7F) << shift
        shift += 7
        if not byte & 0x80:
            return result, pos


def name(data, pos):
    size, pos = leb(data, pos)
    return data[pos:pos + size].decode(), pos + size


def imports(wasm):
    """The (module, name) pairs of a core wasm module's import section"""
    if wasm[:8] != b'\0asm\1\0\0\0':
        raise ValueError('not a core wasm module')
    pos = 8
    while pos < len(wasm):
        section = wasm[pos]
        size, pos = leb(wasm, pos + 1)
        if section != 2:
            pos += size
            continue
        result = []
        count, pos = leb(wasm, pos)
        for _ in range(count):
            module, pos = name(wasm, pos)
            field, pos = name(wasm, pos)
            kind = wasm[pos]
            pos += 1
            if kind == 0:  # function: its type
                _, pos = leb(wasm, pos)
            elif kind == 1:  # table: element type, limits
                pos += 1
                flags, pos = leb(wasm, pos)
                _, pos = leb(wasm, pos)
                if flags & 1:
                    _, pos = leb(wasm, pos)
            elif kind == 2:  # memory: limits
                flags, pos = leb(wasm, pos)
                _, pos = leb(wasm, pos)
                if flags & 1:
                    _, pos = leb(wasm, pos)
            elif kind == 3:  # global: type, mutability
                pos += 2
            else:
                raise ValueError('unknown kind of import %d' % kind)
            result.append((module, field))
        return result
    return []


def unbrotli(data):
    try:
        import brotli
        return brotli.decompress(data)
    except ImportError:
        pass
    tool = shutil.which('brotli')
    if tool is None:
        print('neither the brotli module nor the brotli command is here: not checked')
        sys.exit(3)
    return subprocess.run([tool, '-dc'], input=data, stdout=subprocess.PIPE, check=True).stdout


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    directory = Path(sys.argv[1])
    index = directory / 'index.json'
    if index.exists():
        # The packages of this build: a build directory that is used again
        # keeps the files of packages that are no longer built.
        with open(index) as f:
            packages = sorted(directory / entry['file'] for entry in json.load(f))
    else:
        packages = sorted(directory.glob('*.psi'))
    if not packages:
        sys.exit('no packages in %s' % sys.argv[1])
    checked = 0
    bad = []
    for package in packages:
        with zipfile.ZipFile(package) as archive:
            for entry in archive.namelist():
                if not entry.endswith(('client/client-plugin.wasm', 'client/client-plugin.wasm.br')):
                    continue
                checked += 1
                try:
                    data = archive.read(entry)
                    found = imports(unbrotli(data) if entry.endswith('.br') else data)
                except (ValueError, IndexError) as e:
                    bad.append('%s: %s: %s' % (package.name, entry, e))
                    continue
                if ('psi', 'send') not in found:
                    bad.append('%s: %s does not import psi.send (built with the test host?)'
                               % (package.name, entry))
    for line in bad:
        print(line)
    print('%d client plugins checked, %d cannot reach a host' % (checked, len(bad)))
    if checked == 0:
        sys.exit('no client plugin was found: nothing was checked')
    sys.exit(1 if bad else 0)


if __name__ == '__main__':
    main()

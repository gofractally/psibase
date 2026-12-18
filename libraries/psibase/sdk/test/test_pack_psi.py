#!/usr/bin/env python3
"""A package's bytes must not depend on when it was packed.

A package (.psi) is named by the IPFS handle of its file, so packing the same
contents twice must give the same bytes (gofractally/psibase#2563). The fault
this fails on: an archive that carries anything of the moment or the machine
it was packed on: the files' times, their modes, their owner, the order the
directory lists them in.

    test_pack_psi.py [--staging <dir> --built <file.psi> --contents <path>...]
                     -- <packer> [<arg>...]

The packer is run as `<packer> <arg>... <output> <directory> <path>...`.

Without --staging: a made-up package. With it: the staging directory of a
package of the build, packed again twice and compared with each other and with
the file the build wrote.
"""

import os
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile

FIXED_TIME = (1980, 1, 1, 0, 0, 0)
FIXED_ATTR = 0o100644 << 16

MADE_UP = {
    "meta.json": b'{"name":"MadeUp","version":"1.0.0"}',
    "service/made-up.wasm": b"\0asm\1\0\0\0" + bytes(range(256)) * 64,
    "service/made-up.json": b'{"flags":[]}',
    "service/made-up/1.wasm": b"\0asm\1\0\0\0",
    "data/made-up/index.html": b"<!doctype html><title>made up</title>" * 40,
    "data/made-up/assets/b.js": b"export const b = 2;\n",
    "data/made-up/assets/a.js": b"export const a = 1;\n",
    "data/made-up/assets/deep/z.css": b"body { margin: 0 }\n",
    "data/made-up/Zed.txt": b"upper case sorts before lower case\n",
    "script/postinstall.json": b"[]",
}
MADE_UP_CONTENTS = ["meta.json", "service", "data/made-up", "script/postinstall.json"]

failures = []


def check(ok, message):
    if not ok:
        failures.append(message)
        print("FAIL: " + message)


def files_of(directory):
    found = {}
    for base, _dirs, names in os.walk(directory):
        for name in names:
            path = os.path.join(base, name)
            with open(path, "rb") as f:
                found[os.path.relpath(path, directory).replace(os.sep, "/")] = f.read()
    return found


def stage(directory, files, order, mode, mtime):
    """Writes the files in the given order, with the given mode and time."""
    for name in order:
        path = os.path.join(directory, *name.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(files[name])
        os.chmod(path, mode)
    for base, dirs, names in os.walk(directory):
        for name in dirs + names:
            os.utime(os.path.join(base, name), (mtime, mtime))


def pack(packer, output, directory, contents):
    subprocess.run(packer + [output, directory] + contents, check=True)
    with open(output, "rb") as f:
        return f.read()


def pack_twice(packer, work, files, contents):
    """The same files staged twice: written in opposite orders, with different
    modes, dated years apart, and packed some seconds apart (a zip's time has
    a resolution of two seconds)."""
    first, second = os.path.join(work, "first"), os.path.join(work, "second")
    names = sorted(files)
    stage(first, files, names, 0o644, 1_000_000_000)
    a = pack(packer, os.path.join(work, "first.psi"), first, contents)
    time.sleep(3)
    stage(second, files, list(reversed(names)), 0o755, 1_700_000_000)
    b = pack(packer, os.path.join(work, "second.psi"), second, contents)
    check(a == b, "a package's bytes depend on when it was packed: the same files, "
          "staged and packed twice, gave two different archives")
    return os.path.join(work, "first.psi")


def check_entries(path, files):
    """The archive holds exactly the files, by the one rule of pack_psi.py."""
    with zipfile.ZipFile(path) as archive:
        entries = archive.infolist()
        names = [e.filename for e in entries]
        check(names == sorted(names, key=lambda n: n.encode("utf-8")),
              "the entries are not in the order of their names: %s" % names)
        check(sorted(names) == sorted(files),
              "the entries are not the package's files: %s, not %s" % (sorted(names), sorted(files)))
        for e in entries:
            where = "%s: %s" % (os.path.basename(path), e.filename)
            check(e.date_time == FIXED_TIME, "%s is dated %s, not %s" % (where, e.date_time, FIXED_TIME))
            check(e.external_attr == FIXED_ATTR,
                  "%s has the attributes %#x, not %#x" % (where, e.external_attr, FIXED_ATTR))
            check(e.create_system == 3, "%s: made on system %d, not 3" % (where, e.create_system))
            check(e.extra == b"", "%s carries an extra field: %r" % (where, e.extra))
            check(e.comment == b"", "%s carries a comment" % where)
            check(e.compress_type == zipfile.ZIP_DEFLATED,
                  "%s is stored by method %d, not Deflate" % (where, e.compress_type))
            check(e.flag_bits & ~0x800 == 0, "%s has the flags %#x" % (where, e.flag_bits))
            if e.filename in files:
                check(archive.read(e) == files[e.filename], "%s does not hold the file's bytes" % where)
        check(archive.comment == b"", "the archive carries a comment")


def main(argv):
    if "--" not in argv:
        raise SystemExit(__doc__)
    split = argv.index("--")
    options, packer = argv[1:split], argv[split + 1:]
    staging = built = None
    contents = MADE_UP_CONTENTS
    if options:
        if options[0] != "--staging" or options[2] != "--built" or options[4] != "--contents":
            raise SystemExit(__doc__)
        staging, built, contents = options[1], options[3], options[5:]

    work = tempfile.mkdtemp(prefix="pack-psi-test-")
    try:
        if staging is None:
            files = MADE_UP
            packed = pack_twice(packer, work, files, contents)
            check_entries(packed, files)
            # And the bytes do follow the contents.
            changed = dict(files)
            changed["data/made-up/assets/a.js"] = b"export const a = 3;\n"
            other = os.path.join(work, "changed")
            stage(other, changed, sorted(changed), 0o644, 1_000_000_000)
            with open(packed, "rb") as f:
                check(pack(packer, os.path.join(work, "changed.psi"), other, contents) != f.read(),
                      "a changed file gave the same archive")
        else:
            everything = files_of(staging)
            files = {}
            for name, content in everything.items():
                if any(name == c or name.startswith(c.rstrip("/") + "/") for c in contents):
                    files[name] = content
            check(files, "the staging directory %s holds none of %s" % (staging, contents))
            packed = pack_twice(packer, work, files, contents)
            check_entries(packed, files)
            check_entries(built, files)
            with open(packed, "rb") as a, open(built, "rb") as b:
                check(a.read() == b.read(),
                      "%s is not what packing its staged files again gives" % built)
    finally:
        shutil.rmtree(work)

    if failures:
        print("%d failure(s)" % len(failures))
        return 1
    print("ok")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))

#!/usr/bin/env python3
"""Writes a package file (.psi, a zip) whose bytes depend only on its contents.

    pack_psi.py <output.psi> <directory> <path>...

Each <path> is a file or a directory under <directory>; a directory stands for
every file below it. A package is named by the IPFS handle of its file
(make_package_index.sh), so the same contents must give the same bytes whenever
and wherever they are packed (gofractally/psibase#2563). The rule, which is the
one cargo-psibase's own packer follows for an entry
(`zip::write::SimpleFileOptions::DEFAULT`, rust/cargo-psibase/src/package.rs):

  - time:        every entry is dated 1980-01-01 00:00:00 (the zip epoch); the
                 time of the file on disk is not read
  - attributes:  made on Unix (3), a regular file of mode 0644, whatever the
                 mode of the file on disk
  - extra field: none (no uid/gid, no extended times); no comment
  - compression: Deflate at the library's default level (6), for every entry
  - entries:     files only, no entry for a directory
  - order:       by name, as bytes (UTF-8), ascending. (cargo-psibase writes
                 meta.json, then the services, then the data files, then the
                 scripts; its order is fixed by the package's declaration, this
                 one by the names alone.)

Only the standard library is used. Python 3.7 or later (`compresslevel` of
`ZipFile.writestr`).
"""

import os
import sys
import zipfile

# The zip epoch: what `zip::DateTime::DEFAULT` is.
FIXED_TIME = (1980, 1, 1, 0, 0, 0)
# S_IFREG | 0644, in the high half of the external attributes.
FIXED_ATTR = 0o100644 << 16
MADE_ON_UNIX = 3
DEFLATE_LEVEL = 6


def files_below(directory, paths):
    """name in the archive -> path on disk, for every file the paths stand for"""
    found = {}

    def add(name):
        path = os.path.join(directory, *name.split("/"))
        if os.path.isdir(path):
            for child in os.listdir(path):
                add(name + "/" + child)
        elif os.path.isfile(path):
            found[name] = path
        else:
            raise SystemExit("pack_psi.py: no such file: " + path)

    for given in paths:
        name = given.replace(os.sep, "/").strip("/")
        if not name or os.path.isabs(given) or ".." in name.split("/"):
            raise SystemExit("pack_psi.py: not a path inside the package: " + given)
        add(name)
    return found


def pack(output, directory, paths):
    found = files_below(directory, paths)
    partial = output + ".partial"
    with zipfile.ZipFile(partial, "w") as archive:
        for name in sorted(found, key=lambda n: n.encode("utf-8")):
            with open(found[name], "rb") as source:
                content = source.read()
            entry = zipfile.ZipInfo(name, date_time=FIXED_TIME)
            entry.create_system = MADE_ON_UNIX
            entry.external_attr = FIXED_ATTR
            entry.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(entry, content, zipfile.ZIP_DEFLATED, DEFLATE_LEVEL)
    os.replace(partial, output)


def main(argv):
    if len(argv) < 4:
        raise SystemExit(__doc__)
    pack(argv[1], argv[2], argv[3:])


if __name__ == "__main__":
    main(sys.argv)

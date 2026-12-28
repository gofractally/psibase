#!/usr/bin/env python3
"""What a folder of packages holds: one line for every file in every package.

A package (`<name>.psi`) is a zip archive. For every `.psi` directly in DIR,
and for every member of that archive, this prints

    <package>/<member> <bytes> <sha256>

where <package> is the file's name without `.psi`, <bytes> the member's
length as it is unpacked and <sha256> the hash of those bytes, in hex. The
lines are sorted (by code point, so the order is the same in every locale)
and written as UTF-8.

It is the judge of a change to the build that must not change what is
shipped: run it on the packages of the build before and of the build after
and compare the two outputs with `diff`. No line differs exactly when
every package holds the same members with the same bytes.

What it does not look at, on purpose: the archive's own bytes, the order of
its members, their dates and how each is compressed. Two archives that
unpack to the same files give the same lines.

A member's name may hold spaces: the length and the hash are the last two
words of a line. A member listed twice in one archive gives two lines.

With --exactly it is also the judge of a target that is to build a few
packages and no other (the target wasm-node-tests builds the test package
WSEcho alone, gofractally/psibase#3523): DIR is to hold exactly the packages
named, each of them and no other. Then the lines are printed as without it;
else nothing is printed, and the standard error names what is more and what
is missing.

usage: set-members.py [--exactly NAME[,NAME...]] DIR

Exit 1, with nothing on the standard output: --exactly, and DIR does not
hold exactly those packages.
Exit 2, with nothing on the standard output: DIR holds no `.psi`, a `.psi`
cannot be read as a zip archive, or a member's name holds a line break. (An
empty answer would compare equal to another empty answer.)

Python's standard library only.
"""
import hashlib
import os
import sys
import zipfile

ENDING = '.psi'
BLOCK = 1 << 20


class Refused(Exception):
    """The folder cannot be answered for: the message says why."""


def member_line(package, archive, info):
    if '\n' in info.filename or '\r' in info.filename:
        raise Refused(f'{package}{ENDING}: a member name holds a line break: {info.filename!r}')
    digest = hashlib.sha256()
    length = 0
    with archive.open(info) as member:
        while True:
            block = member.read(BLOCK)
            if not block:
                break
            digest.update(block)
            length += len(block)
    return f'{package}/{info.filename} {length} {digest.hexdigest()}'


class NotExactly(Exception):
    """The folder does not hold exactly the packages named: the message says what differs."""


def set_members(directory, exactly=None):
    """The sorted lines of every member of every package directly in `directory`.

    exactly: the packages the folder is to hold, by name, or None for whatever it holds.
    """
    try:
        names = sorted(name for name in os.listdir(directory) if name.endswith(ENDING))
    except OSError as error:
        raise Refused(f'{directory}: {error.strerror}')
    if not names:
        raise Refused(f'{directory}: no {ENDING} file here')
    if exactly is not None:
        held = {name[:-len(ENDING)] for name in names}
        more, missing = sorted(held - set(exactly)), sorted(set(exactly) - held)
        if more or missing:
            raise NotExactly(
                f'{directory} holds {len(held)} packages and is to hold exactly '
                f"{len(set(exactly))} ({' '.join(sorted(set(exactly)))})"
                + (f"; more: {' '.join(more)}" if more else '')
                + (f"; missing: {' '.join(missing)}" if missing else ''))
    lines = []
    for name in names:
        package = name[:-len(ENDING)]
        try:
            with zipfile.ZipFile(os.path.join(directory, name)) as archive:
                for info in archive.infolist():
                    lines.append(member_line(package, archive, info))
        except (OSError, zipfile.BadZipFile) as error:
            raise Refused(f'{os.path.join(directory, name)}: not a readable zip archive: {error}')
    lines.sort()
    return lines


def main(arguments):
    exactly = None
    if len(arguments) == 3 and arguments[0] == '--exactly':
        exactly = [name for name in arguments[1].split(',') if name]
        arguments = arguments[2:] if exactly else []
    if len(arguments) != 1 or arguments[0].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    try:
        lines = set_members(arguments[0], exactly)
    except NotExactly as differs:
        sys.stderr.write(f'set-members: {differs}\n')
        return 1
    except Refused as refused:
        sys.stderr.write(f'set-members: {refused}\n')
        return 2
    sys.stdout.buffer.write(''.join(line + '\n' for line in lines).encode('utf-8'))
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))

#!/usr/bin/env python3
"""Whether a vector file in the tree is what its maker writes.

Some files of doc/consensus/vectors are written by a program that stands beside them: a
reading of a rule by itself, which both node programs are then held to. Nothing tied such a
file to its program. A hand edit of the file that the nodes agree with passed every test, and
the file was no longer that program's reading of the rule.

This runs each maker of the table below into a folder of its own, made for the run inside
SCRATCH_DIR and removed after it, and compares what the maker wrote with the file in the tree,
byte for byte. A maker that writes a file the table does not name, or does not write one it
names, fails too. Nothing in the tree is written.

usage: check-vector-makers.py SOURCE_DIR SCRATCH_DIR
       check-vector-makers.py --self-test      the comparison, on bytes made here

SCRATCH_DIR is a folder inside the build tree (made if it is not there, and removed again if
this made it).

Exit 0: every file is what its maker writes. Exit 1: one is not; it is named, with where the
two first differ. The mend is to change the maker, run it, and commit the file it writes:

    python3 -I doc/consensus/vectors/<maker> doc/consensus/vectors

Python 3, standard library only.
"""
import os
import shutil
import subprocess
import sys
import tempfile

VECTORS = 'doc/consensus/vectors'

# A maker (a program in VECTORS that takes the folder to write into) and the files it writes.
# A maker is put here once it is known to write its files again byte for byte.
MAKERS = [
    ('code_entries_vectors.py', ['code-entries.json']),
    ('claim_code_vectors.py', ['claim-code.json']),
    ('claim_without_service_vectors.py', ['claim-without-service.json']),
    ('called_services_vectors.py', ['called-services.json']),
    ('claim_vectors.py', ['signed-transaction.json', 'claim-gas.json', 'code-hash.json',
                          'stored-code.json', 'code-window.json', 'checkers.json']),
    ('p256_checker_vectors.py', ['p256-checkers.json']),
    ('sub_account_vectors.py', ['sub-accounts.json']),
    ('checksum256_text_vectors.py', ['checksum256-text.json']),
    ('owner_change_vectors.py', ['owner-change.json']),
]

SECONDS = 100


def difference(stored, made):
    """None where the two are the same bytes, else where they first differ, in words."""
    if stored == made:
        return None
    at = next((i for i, (a, b) in enumerate(zip(stored, made)) if a != b),
              min(len(stored), len(made)))
    line = stored[:at].count(b'\n') + 1
    if at == len(stored):
        return 'the file in the tree ends at byte %d (line %d) and the maker goes on' % (at, line)
    if at == len(made):
        return 'the maker ends at byte %d (line %d) and the file in the tree goes on' % (at, line)
    return 'they first differ at byte %d (line %d of the file in the tree)' % (at, line)


def check(source, scratch):
    made_scratch = not os.path.isdir(scratch)
    os.makedirs(scratch, exist_ok=True)
    failed = 0
    try:
        for maker, files in MAKERS:
            folder = tempfile.mkdtemp(prefix=maker + '.', dir=scratch)
            try:
                program = os.path.join(source, VECTORS, maker)
                try:
                    run = subprocess.run([sys.executable, '-I', program, folder],
                                         stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                         timeout=SECONDS)
                except subprocess.TimeoutExpired:
                    print('%s: not done after %d seconds' % (maker, SECONDS))
                    failed += 1
                    continue
                if run.returncode != 0:
                    print('%s: the maker failed (exit %d):' % (maker, run.returncode))
                    print(run.stdout.decode(errors='replace')[-2000:])
                    failed += 1
                    continue
                wrote = sorted(os.listdir(folder))
                if wrote != sorted(files):
                    print('%s: wrote %s, and the table names %s' % (maker, wrote, sorted(files)))
                    failed += 1
                    continue
                for name in files:
                    with open(os.path.join(folder, name), 'rb') as f:
                        made = f.read()
                    stored_path = os.path.join(source, VECTORS, name)
                    stored = None
                    if os.path.isfile(stored_path):
                        with open(stored_path, 'rb') as f:
                            stored = f.read()
                    if stored is None:
                        print('%s/%s: not in the tree; %s writes it' % (VECTORS, name, maker))
                        failed += 1
                        continue
                    why = difference(stored, made)
                    if why is None:
                        print('%s/%s: what %s writes (%d bytes)' % (VECTORS, name, maker,
                                                                    len(made)))
                    else:
                        print('%s/%s is NOT what %s writes: %s. Change the maker, run it, and '
                              'commit the file it writes; the file is not edited by hand'
                              % (VECTORS, name, maker, why))
                        failed += 1
            finally:
                shutil.rmtree(folder)
    finally:
        if made_scratch and not os.listdir(scratch):
            os.rmdir(scratch)
    if failed:
        print('check-vector-makers: %d not as made' % failed)
        return 1
    print('check-vector-makers: every file named is what its maker writes')
    return 0


def self_test():
    cases = [
        (b'', b'', None),
        (b'a\nb\n', b'a\nb\n', None),
        (b'a\nb\n', b'a\nc\n', 'they first differ at byte 2 (line 2 of the file in the tree)'),
        (b'xa\n', b'ya\n', 'they first differ at byte 0 (line 1 of the file in the tree)'),
        (b'a\n', b'a\nb\n', 'the file in the tree ends at byte 2 (line 2) and the maker goes on'),
        (b'a\nb\n', b'a\n', 'the maker ends at byte 2 (line 2) and the file in the tree goes on'),
        (b'a\n', b'', 'the maker ends at byte 0 (line 1) and the file in the tree goes on'),
        (b'a', b'a\n', 'the file in the tree ends at byte 1 (line 1) and the maker goes on'),
    ]
    wrong = 0
    for stored, made, expected in cases:
        said = difference(stored, made)
        if said != expected:
            print('self-test: %r against %r: %r, expected %r' % (stored, made, said, expected))
            wrong += 1
    if wrong:
        return 1
    print('check-vector-makers: self-test passed (%d cases)' % len(cases))
    return 0


def main(argv):
    if len(argv) == 2 and argv[1] == '--self-test':
        return self_test()
    if len(argv) != 3 or argv[1].startswith('-'):
        print(__doc__)
        return 2
    return check(argv[1], argv[2])


if __name__ == '__main__':
    sys.exit(main(sys.argv))

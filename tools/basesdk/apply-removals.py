#!/usr/bin/env python3
"""Removes every path of tools/basesdk/removed-paths.txt that git still tracks.

For each listed path that has tracked files, in the list's order:

    git rm -r -q --ignore-unmatch -- <path>

and one line that says what was removed. A path with no tracked file is passed over, so
a second run removes nothing and says so. Files git does not track (build output left in
a removed folder) are not touched.

usage: apply-removals.py [--dry-run] [--force] [--list FILE]

  --dry-run   say what would be removed and remove nothing
  --force     give git rm its -f: needed for a path that a merge has just brought back
              (it is new in the index) or left in conflict. merge-from.py uses it; by hand
              leave it out, and a file with changes of yours is refused, not removed.
  --list      another list file (the tools' own tests)

Run it anywhere inside the checkout. Nothing is committed.
Exit: 0 done (also when there was nothing to remove), 1 git refused a path or the list
names a folder as a file (or the other way round), 2 usage or a list not in its format.
"""
import os
import subprocess
import sys

sys.dont_write_bytecode = True        # no __pycache__ beside the tools
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import removedlist  # noqa: E402


def main(argv):
    dry = force = False
    list_file = None
    arguments = argv[1:]
    while arguments:
        argument = arguments.pop(0)
        if argument == '--dry-run':
            dry = True
        elif argument == '--force':
            force = True
        elif argument == '--list' and arguments:
            list_file = arguments.pop(0)
        else:
            sys.stderr.write(__doc__)
            return 2
    try:
        entries = removedlist.load(list_file)
        top = removedlist.toplevel()
    except (removedlist.ListError, RuntimeError, OSError) as error:
        print('apply-removals: %s' % error)
        return 2

    removed_files = removed_paths = gone = 0
    failed = False
    for entry in entries:
        files = removedlist.tracked_under(top, entry)
        if not files:
            # (A folder written without its "/" matches nothing above: say so, do not pass.)
            under = removedlist.git(top, 'ls-files', '-z', '--', ':(literal,top)' + entry.path)
            if under.strip('\0'):
                print('apply-removals: line %d: %s is a folder: end it with "/"'
                      % (entry.line, entry.path))
                failed = True
            else:
                gone += 1
            continue
        if entry.folder and files == [entry.path]:
            print('apply-removals: line %d: %s is a file: write it without the "/"'
                  % (entry.line, entry.text))
            failed = True
            continue
        if dry:
            print('would remove %s (%d %s)'
                  % (entry.text, len(files), 'file' if len(files) == 1 else 'files'))
        else:
            command = ['git', '-C', top, 'rm', '-r', '-q', '--ignore-unmatch']
            if force:
                command.append('-f')
            done = subprocess.run(command + ['--', entry.path],
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            if done.returncode != 0:
                print('apply-removals: git rm refused %s: %s'
                      % (entry.text, done.stderr.decode('utf-8', 'replace').strip()))
                failed = True
                continue
            print('removed %s (%d %s) -> %s'
                  % (entry.text, len(files), 'file' if len(files) == 1 else 'files',
                     entry.destination))
        removed_files += len(files)
        removed_paths += 1
    print('apply-removals: %s %d files under %d listed paths; %d listed paths had nothing tracked'
          % ('would remove' if dry else 'removed', removed_files, removed_paths, gone))
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

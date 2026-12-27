#!/usr/bin/env python3
"""Takes a later commit of the tree this branch is made from, and removes again what
tools/basesdk/removed-paths.txt lists.

    git merge --no-ff --no-commit <commit>

then, in this order:

  1. every listed path that the merge brought back, or left in conflict (changed there,
     removed here), is removed again, by the list (apply-removals.py --force);
  2. if a conflict is left OUTSIDE the listed paths, the script stops: it prints those
     paths and leaves the merge open. It resolves none of them;
  3. otherwise check-tree.py runs and its findings are printed. A kept list that names a
     removed thing again is to be expected after a merge (a new test entry, a new member
     of a workspace): the findings are printed, and nothing is edited;
  4. with --commit, and only when there was no conflict left and the check is clean, the
     merge is committed with the message in the file given.

Without --commit nothing is ever committed: the merge is left open, staged, to be looked
at. To give a merge up: git merge --abort.

usage: merge-from.py <commit> [--commit MESSAGE-FILE] [--list FILE]
       merge-from.py --resume [--commit MESSAGE-FILE] [--list FILE]

  <commit>     what to merge: anything git reads as a commit
  --resume     no new merge: steps 1 to 4 on the merge that is open (after the conflicts
               of step 2 were resolved and added by hand, or the lists of step 3 mended)
  --commit     commit when both are clean; the file holds the whole commit message
               (it is given to `git commit -F`, so it is read from the file, not typed)
  --list       another list file (the tools' own tests)

The checkout has to be clean when a merge is started: no change to a tracked file, staged
or not. Run it anywhere inside the checkout.

Exit: 0 nothing is left to do by hand (the merge is clean and the check passes; committed
        if --commit was given, else left open and staged);
      1 conflicts outside the listed paths: the merge is left open;
      2 usage, a list not in its format, or the merge could not be started;
      3 the check has findings: the merge is left open, staged and not committed.
"""
import os
import subprocess
import sys

sys.dont_write_bytecode = True        # no __pycache__ beside the tools
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import removedlist  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))


def run(command, top):
    """A command in the checkout; (exit code, what it printed on both streams)."""
    done = subprocess.run(command, cwd=top, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return done.returncode, done.stdout.decode('utf-8', 'replace')


def tool(name, top, *arguments):
    return run([sys.executable, '-I', os.path.join(HERE, name)] + list(arguments), top)


def merge_head(top):
    return removedlist.git(top, 'rev-parse', '-q', '--verify', 'MERGE_HEAD', check=False).strip()


def unmerged(top):
    """The paths the index holds in conflict."""
    paths = []
    for record in removedlist.git(top, 'ls-files', '-u', '-z').split('\0'):
        if '\t' in record:
            path = record.split('\t', 1)[1]
            if path not in paths:
                paths.append(path)
    return paths


def indent(text):
    if not text.strip():
        return ''
    return ''.join('    %s\n' % line for line in text.rstrip('\n').split('\n'))


def main(argv):
    arguments = argv[1:]
    commit = message = list_file = None
    resume = False
    while arguments:
        argument = arguments.pop(0)
        if argument == '--resume':
            resume = True
        elif argument == '--commit' and arguments:
            message = arguments.pop(0)
        elif argument == '--list' and arguments:
            list_file = arguments.pop(0)
        elif not argument.startswith('-') and commit is None:
            commit = argument
        else:
            sys.stderr.write(__doc__)
            return 2
    if resume == (commit is not None):
        sys.stderr.write(__doc__)
        return 2
    extra = ['--list', os.path.abspath(list_file)] if list_file else []
    try:
        top = removedlist.toplevel()
        entries = removedlist.load(list_file)
    except (removedlist.ListError, RuntimeError, OSError) as error:
        print('merge-from: %s' % error)
        return 2
    if message is not None:
        message = os.path.abspath(message)
        try:
            with open(message, encoding='utf-8') as handle:
                if not handle.read().strip():
                    print('merge-from: the message file is empty: %s' % message)
                    return 2
        except OSError as error:
            print('merge-from: the message file cannot be read: %s' % error)
            return 2

    if resume:
        if not merge_head(top):
            print('merge-from: --resume, and no merge is open')
            return 2
        print('merge-from: going on with the open merge of %s' % merge_head(top)[:10])
    else:
        if merge_head(top):
            print('merge-from: a merge is open already (--resume goes on with it; '
                  'git merge --abort gives it up)')
            return 2
        code, _ = run(['git', 'rev-parse', '-q', '--verify', commit + '^{commit}'], top)
        if code != 0:
            print('merge-from: not a commit: %s' % commit)
            return 2
        dirty = removedlist.git(top, 'status', '--porcelain', '--untracked-files=no').strip()
        if dirty:
            print('merge-from: the checkout has changes to tracked files; commit them or '
                  'put them aside first:')
            sys.stdout.write(indent(dirty))
            return 2
        code, out = run(['git', 'merge', '--no-ff', '--no-commit', commit], top)
        if not merge_head(top):
            if code == 0:
                print('merge-from: %s is in this branch already: nothing to merge' % commit)
                return 0
            print('merge-from: git could not start the merge:')
            sys.stdout.write(indent(out))
            return 2
        print('merge-from: merging %s (%s)' % (commit, merge_head(top)[:10]))

    # 1. What the merge brought back under a listed path, or left in conflict there.
    conflicts = unmerged(top)
    inside = [path for path in conflicts if removedlist.covering(entries, path)]
    back = 0
    for entry in entries:
        back += len(removedlist.tracked_under(top, entry))
    if back:
        print('merge-from: %d files under the listed paths are back (%d of them in conflict: '
              'changed there, removed here); removing them again' % (back, len(inside)))
        code, out = tool('apply-removals.py', top, '--force', *extra)
        sys.stdout.write(indent(out))
        if code != 0:
            print('merge-from: apply-removals.py failed (exit %d); the merge is left open'
                  % code)
            return 2
    else:
        print('merge-from: the merge brought nothing back under the listed paths')
    left_over = []
    for entry in entries:
        others = removedlist.git(top, 'ls-files', '-z', '--others', '--exclude-standard', '--',
                                 ':(literal,top)' + entry.path).split('\0')
        left_over += [name for name in others if name]
    if left_over:
        print('merge-from: note: %d files git does not track are left under the listed paths '
              '(not touched): %s%s' % (len(left_over), ', '.join(left_over[:5]),
                                       ' ...' if len(left_over) > 5 else ''))

    # 2. Conflicts outside the listed paths are a person's to resolve.
    outside = unmerged(top)
    if outside:
        print('merge-from: %d conflicts outside the listed paths; the merge is left open:'
              % len(outside))
        for path in outside:
            print('    %s' % path)
        print('merge-from: resolve them, git add them, then: merge-from.py --resume')
        return 1
    print('merge-from: no conflict is left')

    # 3. The check. Its findings are printed; nothing is edited.
    code, out = tool('check-tree.py', top, *extra)
    if code not in (0, 1):
        print('merge-from: check-tree.py could not run (exit %d):' % code)
        sys.stdout.write(indent(out))
        return 2
    sys.stdout.write(indent(out))
    if code == 1:
        print('merge-from: the check has findings: the lists above name removed things again. '
              'The merge is left open, staged and not committed. Mend the lists, git add '
              'them, then: merge-from.py --resume')
        return 3

    # 4. Commit, if asked.
    if message is None:
        print('merge-from: clean. Not committed (no --commit): the merge is open and staged')
        return 0
    code, out = run(['git', 'commit', '-q', '-F', message], top)
    if code != 0:
        print('merge-from: git commit failed:')
        sys.stdout.write(indent(out))
        return 2
    print('merge-from: committed %s'
          % removedlist.git(top, 'log', '-1', '--format=%h %s').strip())
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

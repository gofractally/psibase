#!/usr/bin/env python3
"""Names the commits of a range that change consensus code in one language
only (gofractally/psibase#2389). doc/consensus/paths.txt says which paths
are consensus and on which side.

  tools/check-consensus-twins.py <base>..<tip>

A commit passes if it touches no consensus path, touches both sides, or
says why it has no twin on a line `Consensus-twin: none, <why>`. Exits 1
if any commit does not pass. Run before a push to the integration line.

A commit that reached the integration line without its reason (the line is
not rewritten) has it recorded afterwards in doc/consensus/reasons.txt:
`<full hash> <why>`.
"""
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def git(*args):
    return subprocess.run(['git', '-C', str(ROOT)] + list(args), check=True,
                          capture_output=True, text=True).stdout


def load_paths():
    rules = []
    for line in (ROOT / 'doc' / 'consensus' / 'paths.txt').read_text().splitlines():
        line = line.split('#')[0].strip()
        if line:
            side, prefix = line.split()
            assert side in ('cpp', 'rust', 'both', 'none'), line
            rules.append((prefix, side))
    return rules


def load_reasons():
    reasons = {}
    path = ROOT / 'doc' / 'consensus' / 'reasons.txt'
    if path.exists():
        for line in path.read_text().splitlines():
            line = line.split('#')[0].strip()
            if line:
                commit, why = line.split(None, 1)
                assert len(commit) == 40, line
                reasons[commit] = why
    return reasons


def side_of(path, rules):
    best = None
    for prefix, side in rules:
        if path.startswith(prefix) and (best is None or len(prefix) > len(best[0])):
            best = (prefix, side)
    return best[1] if best else 'none'


def main():
    if len(sys.argv) != 2 or '..' not in sys.argv[1]:
        print(__doc__)
        sys.exit(2)
    rules = load_paths()
    recorded = load_reasons()
    failed = 0
    for commit in git('rev-list', '--reverse', '--no-merges', sys.argv[1]).split():
        files = git('show', '--name-only', '--format=', commit).split('\n')
        sides = {}
        for f in filter(None, files):
            sides.setdefault(side_of(f, rules), []).append(f)
        cpp, rust = sides.get('cpp', []), sides.get('rust', [])
        if bool(cpp) == bool(rust):
            continue
        message = git('show', '-s', '--format=%B', commit)
        reason = [l for l in message.splitlines() if l.lower().startswith('consensus-twin:')]
        subject = git('show', '-s', '--format=%h %s', commit).strip()
        if not reason and commit in recorded:
            reason = ['recorded afterwards: ' + recorded[commit]]
        if reason:
            print('one side, with a reason: %s\n    %s' % (subject, reason[0]))
            continue
        failed += 1
        only, files = ('C++', cpp) if cpp else ('Rust', rust)
        print('ONE SIDE ONLY (%s): %s' % (only, subject))
        for f in files[:8]:
            print('    ' + f)
        if len(files) > 8:
            print('    ... and %d more' % (len(files) - 8))
    if failed:
        print('%d commit(s) change consensus code in one language with no twin and no reason' % failed)
        sys.exit(1)
    print('every consensus commit in the range has its twin or its reason')


if __name__ == '__main__':
    main()

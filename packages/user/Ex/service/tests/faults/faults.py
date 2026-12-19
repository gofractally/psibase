#!/usr/bin/env python3
"""Plants one fault at a time in the Ex service of the tree this script is in, runs the test named for it
(tests/run.sh <filter>: one build and one filtered run of psitest) and writes whether the test went red and
with what words. The faults are fault_list.py's.

  faults.py --check          plants nothing: says which faults' texts are not in the tree EXACTLY ONCE
  faults.py --list           the ids, in the order they run
  faults.py                  every fault
  faults.py Q17 MV3          those named
  faults.py --todo           fault_list.TODO: what has not run on the tree with 2f (see there)

  --out FILE       where the results go, appended, a line a fault as it ends (default: build/runs/faults.txt
                   of the tree; build/ is not tracked)
  --nice N         the niceness of a build and its test (default 10)
  --max-load X     before a fault: wait while the 1-minute load is over X, at most 20 minutes (default: no wait)

EVERY PLANT IS FOUND EXACTLY ONCE, OR NOTHING RUNS. Before the first fault the whole list is looked at
(fault_list.FAULTS, also when only some are named, and the changes kept as EQUIVALENT): the text a fault names
must be in its file exactly once, each edit in the file as the edits before it left it. A text that is not
there, or is there twice, is a FAILURE of the run, never a fault passed over: its line says PLANT NOT FOUND or
PLANT FOUND n TIMES, the last line says FAILED, the script exits 2 and no fault has been planted. An id that
two faults share fails the run the same way (ID GIVEN TWICE).

THE TREE MUST BE COMMITTED where a fault writes: the script refuses a fault whose file differs from HEAD. Every
file is put back as it was read, also when the script is stopped (SIGTERM, SIGINT), and the last line says
what `git status` shows of packages/user/Ex: it must say clean.

WHAT IT NEEDS is what tests/run.sh needs, which takes its tools from the file build/env.sh of the tree (not
tracked; a build directory made by cmake in <tree>/build has all of it, and env-cmake-build.sh, beside this
script, is that file for such a directory: copy it to build/env.sh). The variables: EX_TREE (the tree),
EX_CARGO_PSIBASE, EX_PSITEST, EX_TARGET (cargo's target directory for the package), PSIBASE_DATADIR (whose
packages/ holds what a test chain boots with: Tokens, VirtualServer, StagedTx and what they need).
The package's page must be there too (packages/user/Ex/ui/dist; ../site.sh builds it with yarn, without the
network, when it is older than its sources).
THE UPGRADE's faults (Q48, UP1 to UP5) need stage 1's package: EX_STAGE1_PACKAGES, a folder with Ex.psi and
its index.json built at 03d5b4f492 (tests/upgrade.sh says how), or <tree>/build/stage1-fixture. Without it
their line says TEST DID NOT RUN, never GREEN.

A RESULT LINE:  id | RED or GREEN (NOT CAUGHT) or DID NOT BUILD or TEST DID NOT RUN or NOT PLANTED |
                tests run | seconds | what the fault is | the filter | the first failure's words
                (NOT PLANTED: the fault's file is not as committed.)
The last line:  DONE n faults: ... | git status of packages/user/Ex: clean
IT EXITS 0 only when every fault it ran is RED and the tree is clean after it; 1 otherwise; 2 for a plant
that is not found exactly once.
"""
import os, re, signal, subprocess, sys, time

sys.dont_write_bytecode = True  # (no __pycache__ beside the list: the tree stays as it is)
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import fault_list  # noqa: E402

EX = os.path.normpath(os.path.join(HERE, '..', '..', '..'))        # packages/user/Ex
TREE = os.path.normpath(os.path.join(EX, '..', '..', '..'))
LOG = os.path.join(TREE, 'build', 'runs', 'ex-tests.log')         # where tests/run.sh writes the whole output
UPGRADE = ('a_stage_1_chain_upgrades', 'upgrade::')            # the filters of the upgrade test


def git(*args):
    return subprocess.run(['git', '-C', TREE] + list(args), capture_output=True, text=True)


def wait_for_load(most):
    if most is None:
        return
    for _ in range(20):
        if os.getloadavg()[0] <= most:
            return
        time.sleep(60)


def suite(only, nice):
    """(the result, the tests run, seconds, the first failure's words)."""
    t = time.time()
    os.makedirs(os.path.dirname(LOG), exist_ok=True)
    # (The log is emptied first: a run that stops before the tests must not be read as the run before it.)
    open(LOG, 'w').close()
    # (A group of its own: when this script is stopped, the build it started is stopped with it.)
    run = subprocess.Popen(['nice', '-n', str(nice), 'bash', os.path.join(EX, 'tests', 'run.sh'), only], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    try:
        run.wait()
    except KeyboardInterrupt:
        os.killpg(run.pid, signal.SIGTERM)
        run.wait()
        raise
    # (Without the colours a compiler's lines come with.)
    log = re.sub(r'\x1b\[[0-9;]*m', '', open(LOG, errors='replace').read())
    secs = round(time.time() - t)
    if 'running ' not in log:
        errors = ' '.join(e[:200] for e in re.findall(r'^error[^\n]*', log, re.M)[:2])
        return 'DID NOT BUILD', '?', secs, errors
    ran = re.findall(r'^running (\d+) tests?', log, re.M)
    result = re.findall(r'test result: (.*?);', log)
    red = not (result and result[0].startswith('ok'))
    words = ''
    for m in re.finditer(r"panicked at ([^\n]*)\n((?:[^\n]*\n){1,6})", log):
        words = (m.group(1)[-60:] + ' ' + ' '.join(m.group(2).split()))[:520]
        break
    if not red and only in UPGRADE and not re.search(r'^upgrade: RUN', log, re.M):
        return 'TEST DID NOT RUN', ran[0] if ran else '?', secs, 'no stage 1 package: see EX_STAGE1_PACKAGES'
    return ('RED' if red else 'GREEN (NOT CAUGHT)'), ran[0] if ran else '?', secs, words


def planted_texts(edits):
    """(every file as it is, every file as planted or None, why not). A text is planted where it is found
    EXACTLY ONCE: in its file as the fault's edits before it left it."""
    texts, planted = {}, {}
    for edit in edits:
        full = os.path.join(EX, edit[0])
        if full not in texts:
            texts[full] = open(full).read()
    for edit in edits:
        if len(edit) != 3:
            return texts, None, f'PLANT OF {len(edit)} PARTS, not (file, the text there, the text planted)'
        old, new = edit[1], edit[2]
        full = os.path.join(EX, edit[0])
        now = planted.get(full, texts[full])
        if now.count(old) != 1:
            found = 'NOT FOUND' if now.count(old) == 0 else f'FOUND {now.count(old)} TIMES'
            return texts, None, f'PLANT {found} in {edit[0]}: {old[:80]!r}'
        if old == new:
            return texts, None, f'PLANT CHANGES NOTHING in {edit[0]}: {old[:80]!r}'
        planted[full] = now.replace(old, new)
    return texts, planted, None


def unsound():
    """The plants of the whole list that are not found exactly once, and the ids that two faults share (a
    fault named by such an id would be only one of them): (id, why)."""
    bad = []
    seen = set()
    for fault in list(fault_list.FAULTS) + list(fault_list.EQUIVALENT):
        if fault[0] in seen:
            bad.append((fault[0], 'ID GIVEN TWICE'))
        seen.add(fault[0])
        _, planted, why = planted_texts(fault[2])
        if planted is None:
            bad.append((fault[0], why))
    return bad


def stopped(signum, frame):
    raise KeyboardInterrupt


def main():
    args = sys.argv[1:]
    out_path, nice, most, ids, mode = os.path.join(TREE, 'build', 'runs', 'faults.txt'), 10, None, [], 'run'
    while args:
        a = args.pop(0)
        if a == '--out':
            out_path = args.pop(0)
        elif a == '--nice':
            nice = int(args.pop(0))
        elif a == '--max-load':
            most = float(args.pop(0))
        elif a == '--todo':
            ids += fault_list.TODO
        elif a in ('--check', '--list'):
            mode = a
        elif a.startswith('-'):
            sys.exit(f'faults.py: no option {a}\n' + __doc__)
        else:
            ids.append(a)
    by_id = {f[0]: f for f in fault_list.FAULTS}
    unknown = [i for i in ids if i not in by_id]
    if unknown:
        sys.exit('faults.py: no fault ' + ', '.join(unknown))
    faults = [by_id[i] for i in ids] if ids else fault_list.FAULTS

    if mode == '--list':
        print(' '.join(f[0] for f in faults))
        return
    bad = unsound()
    if mode == '--check':
        for ident, why in bad:
            print(ident, why)
        print(len(fault_list.FAULTS), 'faults and', len(fault_list.EQUIVALENT), 'equivalent changes;', len(bad), 'whose text is not there exactly once or whose id is given twice')
        sys.exit(2 if bad else 0)

    signal.signal(signal.SIGTERM, stopped)
    os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)
    out = open(out_path, 'a')

    def say(*parts):
        print(' | '.join(str(p) for p in parts), file=out)
        out.flush()

    if bad:
        for ident, why in bad:
            say(ident, why)
        say(f'FAILED: {len(bad)} of the list\'s plants not found exactly once; no fault was planted')
        sys.exit(2)

    tally = {}
    try:
        for ident, name, edits, test in faults:
            texts, planted, why = planted_texts(edits)
            if planted is None:
                result = ('NOT PLANTED', '?', 0, why)
            else:
                dirty = [e[0] for e in edits if git('diff', '--quiet', 'HEAD', '--', os.path.join(EX, e[0])).returncode != 0]
                if dirty:
                    result = ('NOT PLANTED', '?', 0, 'not as committed: ' + ', '.join(sorted(set(dirty))))
                else:
                    wait_for_load(most)
                    try:
                        for full, text in planted.items():
                            open(full, 'w').write(text)
                        result = suite(test, nice)
                    finally:
                        for full, text in texts.items():
                            open(full, 'w').write(text)
            tally[result[0]] = tally.get(result[0], 0) + 1
            say(ident, result[0], 'ran ' + str(result[1]), str(result[2]) + ' s', name, test, result[3])
    except KeyboardInterrupt:
        say('STOPPED', 'every file was put back')
    status = git('status', '--porcelain', '--', EX).stdout.strip()
    say('DONE ' + str(sum(tally.values())) + ' faults: ' + ', '.join(f'{n} {what}' for what, n in sorted(tally.items())),
        'git status of packages/user/Ex: ' + ('clean' if not status else 'NOT CLEAN: ' + ' '.join(status.split())))
    sys.exit(0 if set(tally) <= {'RED'} and tally and not status else 1)


main()

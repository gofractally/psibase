#!/usr/bin/env python3
"""The generated inputs of the Rust node's tests in CI, and the live phases.

The ctest entries of rust/CMakeLists.txt (label `rust-node`) call this, one
step per entry. Every step can also be run by hand; rust/node/psinode/NOTES.md,
section "CI", has the commands.

  rust_node_ci.py corpus  --build B --fixtures F --tools T --state-dump W
                          [--tester X]
  rust_node_ci.py kept    --build B --fixtures F --tools T --state-dump W
                          --tester X
  rust_node_ci.py logs    --build B --fixtures F
  rust_node_ci.py modules --build B --fixtures F
  rust_node_ci.py live    --build B --fixtures F --tools T --state-dump W
                          --tester X --psinode-rs P --phase PHASE --out DIR
                          [options of sync_live.py]
  rust_node_ci.py p2p     --build B --fixtures F --tools T --out DIR
                          [options of p2p_live.py]
  rust_node_ci.py node-test --build B --fixtures F --psinode-rs P --test NAME
                          [--pythonpath DIR] [cases and options of the test]
  rust_node_ci.py clean   --fixtures F

B is the C++ build directory (the CMake build directory of this commit:
psinode, share/psibase/packages, rust/release/psibase). Nothing is
written to it except below F, which CMake puts at B/rust-node-fixtures.
T holds p2p-tap, ws-relay, snapshot-file and p2p-dump (and, for `live`,
psinode-replay; psinode-rs-load-snapshot and the other psinode-rs-* tools
are beside P). W is state-dump.wasm. X is the tester that runs it: the
build's own (CMake: PSIBASE_TESTER_EXECUTABLE), whichever tester the build
chose. No step looks for a tester in B. `corpus` needs X only when it
captures from the C++ node (a Rust node dumps its own state).

What each step writes below F, and the variable that names it to the tests:

  corpus   F/corpus          PSINODE_DIFFTEST_CORPUS
           the two scenarios of capture_chain.py, in full (about 12 minutes,
           about 750 MB)
  kept     F/kept            PSINODE_STORAGE_CPP_CAPTURE
           F/kept/out/single PSINODE_REPLAY_CAPTURE
           a `single` capture that kept the directories of its two C++
           nodes (F/kept/work/single/{a,1}), with every database of both
           dumped by the tester X (about 5 minutes, about 1.2 GB)
  logs     F/logs            PSINODE_LOG_CAPTURE
           log_capture.py: the log records of a C++ node in every format
  modules  F/modules         PSINODE_ADMISSION_MODULES
           copies of the *.wasm files directly in B (the admission test
           walks a directory recursively and B holds much else)

Every step's scratch directory is made under --work-root, which is
rust-node-work beside F unless --work-root or $PSINODE_RS_CI_WORK_ROOT names
another place: a build's tests write nothing outside its build directory.
Nodes listen on unix sockets, whose paths are short; when the scratch
directory's path leaves no room for one, the step is given a symbolic link
/tmp/rsci-<hash of the root>-<random> to it, and the files stay under the
root.

`live` runs one phase of live/sync_live.py with its scratch directory
as above and its reports in --out; the scratch directory is removed when the phase ends, however it
ends. --out is removed when the phase passes (the reports hold a state dump
of every node, hundreds of MB) and kept when it fails.

The phase `admin-config` is a script of its own, live/admin_config_live.py
(one Rust node, no C++ node: configuration changes, restart and shutdown
through x-admin); it needs only the build and psinode-rs.

`p2p` runs psinode-net/live/p2p_live.py the same way: the ignored tests of
psinode-net/tests/live.rs against a C++ node it boots; its report is
--out/report.txt.

`node-test` runs one of the C++ node's Python tests
(programs/psinode/tests/NAME.py) with the Rust node P as its node: the same
interpreter as this script (it needs the modules of that directory's
requirements.txt), the installation of B (PSINODE_RS_PREFIX), B's psibase
command line tool first on PATH and B's test packages. --pythonpath is
where PSIO's Python package is (CMake: the pinned checkout).

`logging` runs psinode/live/logging_live.py: one psinode-rs with file
loggers, made to log, its files rotated by size, by time and at its end
(LOGGING.md). Its scratch directory is under --work-root; on a failure the node's
directory (the log files) is copied to --out.

`mounts` runs live/mounts_live.py the same way: psinode-rs with mounts,
files read through x-admin over HTTP, and refused outside them
(psinode/MOUNTS.md); its report is --out/report.txt.

`image-pages` runs live/image_pages_live.py: a chain started from a
snapshot file serves the pages the chain it was cut from served
(gofractally/psibase#3522), goes on with the chain, and gives an image a
third node serves a page from. Three psinode-rs, one after the other, and
the two snapshot programs beside P; nothing on TCP. On a failure the
nodes' logs are copied to --out.

`clean` removes what the steps wrote: each directory by its name, then F
itself. A directory it does not know is left, and reported.

Every capture runs under its own time limit and under a second one here.
Nodes listen on unix sockets; the live phases add a loopback port to some
(peers over TCP). Such a node starts only with an admin passkey or a
one-time password to enrol one (x-admin, gofractally/psibase#2395): the
scripts give it PSIBASE_ADMIN_ENROLL_PASSWORD themselves
(`capture_chain.admin_env`) and do everything an administrator does over
the node's socket, so nothing is set here. The capture scripts kill their
children by PID and fail if one is left.
"""
import argparse
import hashlib
import os
import shutil
import stat
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
NODE = os.path.abspath(os.path.join(HERE, '..', '..'))
CAPTURE = os.path.join(NODE, 'psinode-difftest', 'capture', 'capture_chain.py')
LOG_CAPTURE = os.path.join(NODE, 'psinode-config', 'capture', 'log_capture.py')
SYNC_LIVE = os.path.join(NODE, 'psinode', 'live', 'sync_live.py')
ADMIN_CONFIG_LIVE = os.path.join(NODE, 'psinode', 'live', 'admin_config_live.py')
P2P_LIVE = os.path.join(NODE, 'psinode-net', 'live', 'p2p_live.py')
NODE_TESTS = os.path.abspath(os.path.join(NODE, '..', '..', 'programs', 'psinode', 'tests'))
LOGGING_LIVE = os.path.join(NODE, 'psinode', 'live', 'logging_live.py')
MOUNTS_LIVE = os.path.join(NODE, 'psinode', 'live', 'mounts_live.py')
DELTA_JOIN_LIVE = os.path.join(NODE, 'psinode', 'live', 'delta_join_live.py')
DELTA_ATTEST_LIVE = os.path.join(NODE, 'psinode', 'live', 'delta_attest_live.py')
IMAGE_PAGES_LIVE = os.path.join(NODE, 'psinode', 'live', 'image_pages_live.py')

# Everything a step or a ctest entry puts below the fixtures directory.
# `clean` removes these and nothing else.
KNOWN = ['corpus', 'kept', 'logs', 'modules', 'aot-cache', 'rust-artifacts', 'state-dump-target',
         'admission-reference', 'vm-reference']

# The databases of a node, by number (psibase::DbId).
DATABASES = [0, 1, 2, 3, 4, 5, 64, 65]


def run(argv, limit, env=None):
    print('+ ' + ' '.join(argv), flush=True)
    try:
        status = subprocess.run(argv, timeout=limit, env=env).returncode
    except subprocess.TimeoutExpired:
        raise SystemExit('no result after %d s: %s' % (limit, argv[0]))
    if status != 0:
        raise SystemExit('exit status %d: %s' % (status, ' '.join(argv)))


def need(path, what):
    if not os.path.exists(path):
        raise SystemExit('%s is missing: %s' % (what, path))


def check_build(build, psinode=True):
    """What a step needs of the build directory. A step that starts no C++
    node says so: a build without the node program written in C++ has
    none. No step takes a tester from the build directory: the one that
    runs state-dump.wasm is named by --tester."""
    if psinode:
        need(os.path.join(build, 'psinode'), 'the C++ psinode (is --build the CMake build directory?)')
    need(os.path.join(build, 'rust', 'release', 'psibase'), 'the psibase command line tool')
    need(os.path.join(build, 'share', 'psibase', 'packages', 'index.json'), 'the package index')


def check_tools(tools, names=('p2p-tap', 'ws-relay', 'snapshot-file', 'p2p-dump')):
    for name in names:
        need(os.path.join(tools, name),
             'the tool %s (cargo build -p psinode-difftest --bins, and for the node tools -p psinode -p psinode-replay)' % name)


def fresh(path):
    """An empty directory at `path`: a step starts from nothing."""
    if os.path.lexists(path):
        shutil.rmtree(path)
    os.makedirs(path)


# Where the scratch directories are made: main() sets it from --work-root,
# $PSINODE_RS_CI_WORK_ROOT, or the directory beside --fixtures (in a CMake
# build, <build>/rust-node-work). Nothing a step writes is outside it.
WORK_ROOT = None

# A unix socket's path is limited to 104 bytes on macOS and 108 on Linux,
# and a node's socket is at most 45 bytes below its scratch directory
# (<scenario>/<node>/socket, with room to spare).
SOCKET_PATH_LIMIT = 104
SOCKET_PATH_BELOW = 45

# scratch directory under WORK_ROOT -> its short name in /tmp, when it has one
ALIASES = {}


def scratch(prefix):
    """A new directory under WORK_ROOT. When its path leaves no room for a
    socket's path, the steps are given a short symbolic link to it in /tmp
    instead: the files are still under WORK_ROOT, and the link's name carries
    eight hex digits of the root's hash, so that two builds' links differ."""
    os.makedirs(WORK_ROOT, exist_ok=True)
    real = tempfile.mkdtemp(prefix=prefix, dir=WORK_ROOT)
    if len(os.fsencode(real)) + 1 + SOCKET_PATH_BELOW <= SOCKET_PATH_LIMIT:
        return real
    tag = hashlib.sha256(os.fsencode(WORK_ROOT)).hexdigest()[:8]
    while True:
        link = '/tmp/rsci-%s-%s' % (tag, os.urandom(3).hex())
        try:
            os.symlink(real, link)
            break
        except FileExistsError:
            continue
    ALIASES[link] = real
    print('scratch: %s is %s (a short name for the unix sockets)' % (link, real), flush=True)
    return link


def remove_scratch(path):
    real = ALIASES.pop(path, None)
    if real is not None:
        os.unlink(path)
        path = real
    shutil.rmtree(path, ignore_errors=True)
    if os.path.lexists(path):
        print('could not remove %s' % path, flush=True)
    try:
        os.rmdir(WORK_ROOT)     # only when nothing else is in it
    except OSError:
        pass


def capture(args, out, scenario, extra, work, keep=False):
    argv = [sys.executable, CAPTURE, '--build', args.build, '--out', out, '--scenario', scenario,
            '--work', work, '--tools', args.tools, '--state-dump', args.state_dump,
            '--aot-cache', os.path.join(args.fixtures, 'aot-cache'), '--time-limit', '820'] + extra
    if keep:
        argv.append('--keep')
    if args.psinode_rs:
        argv += ['--psinode-rs', args.psinode_rs]
    if args.tester:
        argv += ['--tester', args.tester]
    run(argv, 880)


def copy_regular_files(source, target):
    """`source` as `target`, regular files and directories only: a stopped
    node leaves its socket behind, which is not part of its database."""
    for root, dirs, files in os.walk(source):
        to = os.path.join(target, os.path.relpath(root, source))
        os.makedirs(to, exist_ok=True)
        for name in files:
            path = os.path.join(root, name)
            if stat.S_ISREG(os.lstat(path).st_mode):
                shutil.copy2(path, os.path.join(to, name))


def step_corpus(args):
    check_build(args.build, psinode=not args.psinode_rs)
    check_tools(args.tools)
    need(args.state_dump, 'state-dump.wasm')
    if not args.psinode_rs:
        need(args.tester, 'the tester (--tester)')
    out = os.path.join(args.fixtures, 'corpus')
    fresh(out)
    # One scenario at a time, as rust/node/psinode-difftest/NOTES.md runs them.
    for scenario, extra in (('cluster', []), ('single', ['--follow-seconds', '170'])):
        work = scratch('psinode-rs-ci-')
        try:
            capture(args, out, scenario, extra, work)
        finally:
            remove_scratch(work)
    for name in ('single/a.snapshot', 'single/tap-a.p2pcap', 'cluster/a.snapshot', 'cluster/relay-g-e.p2pcap'):
        need(os.path.join(out, name), 'a file of the capture')
    if args.psinode_rs:
        # What the Rust program said when it made no file of the node that joined by a peer's
        # snapshot (capture_chain.py, the step 'create-snapshot g is refused'). Without it the
        # capture did not get that far, or the program made a file: tests/snapshot.rs reads it.
        need(os.path.join(out, 'cluster/g.create-snapshot.refused.txt'), 'a file of the capture')
    print('PSINODE_DIFFTEST_CORPUS=%s' % out, flush=True)


def step_kept(args):
    check_build(args.build, psinode=not args.psinode_rs)
    check_tools(args.tools)
    need(args.state_dump, 'state-dump.wasm')
    need(args.tester, 'the tester (--tester)')
    kept = os.path.join(args.fixtures, 'kept')
    fresh(kept)
    out = os.path.join(kept, 'out')
    work = scratch('psinode-rs-ci-')
    try:
        capture(args, out, 'single', ['--follow-seconds', '20'], work, keep=True)
        # The node directories, out of the scratch directory and without their sockets.
        for node in ('a', '1'):
            source = os.path.join(work, 'single', node)
            need(os.path.join(source, 'state'), 'the store of the stopped C++ node %s' % node)
            copy_regular_files(source, os.path.join(kept, 'work', 'single', node))
    finally:
        remove_scratch(work)
    # Every database of both nodes as the build's tester reads it
    # (--tester: state-dump.wasm run under it). One file each and absolute
    # paths: what the C++ psitest needs, kept so that either tester can
    # be the build's.
    env = dict(os.environ, PSIBASE_NATIVE_AOT_CACHE=os.path.join(args.fixtures, 'aot-cache'))
    for node in ('a', '1'):
        for db in DATABASES:
            dump = os.path.join(out, 'single', '%s.db%d.statedump' % (node, db))
            run([args.tester, os.path.abspath(args.state_dump), os.path.join(kept, 'work', 'single', node), dump, str(db)],
                100, env=env)
            need(dump, 'a database dump')
    need(os.path.join(out, 'single', 'traces.jsonl'), 'the traces of the capture')
    print('PSINODE_STORAGE_CPP_CAPTURE=%s' % kept, flush=True)
    print('PSINODE_REPLAY_CAPTURE=%s' % os.path.join(out, 'single'), flush=True)


def step_logs(args):
    check_build(args.build, psinode=not args.psinode_rs)
    out = os.path.join(args.fixtures, 'logs')
    fresh(out)
    work = scratch('psinode-rs-ci-')
    try:
        run([sys.executable, LOG_CAPTURE, '--build', args.build, '--out', out, '--work', work,
             '--aot-cache', os.path.join(args.fixtures, 'aot-cache'), '--time-limit', '560']
            + (['--psinode-rs', args.psinode_rs] if args.psinode_rs else []), 600)
    finally:
        remove_scratch(work)
    need(os.path.join(out, 'meta.json'), 'the description of the log capture')
    print('PSINODE_LOG_CAPTURE=%s' % out, flush=True)


def step_modules(args):
    out = os.path.join(args.fixtures, 'modules')
    fresh(out)
    count = 0
    for name in sorted(os.listdir(args.build)):
        path = os.path.join(args.build, name)
        if name.endswith('.wasm') and os.path.isfile(path):
            shutil.copy2(path, os.path.join(out, name))
            count += 1
    if count == 0:
        raise SystemExit('no *.wasm directly in %s (is --build the CMake build directory?)' % args.build)
    print('%d modules; PSINODE_ADMISSION_MODULES=%s' % (count, out), flush=True)


def passed(out):
    """A live run that passed keeps nothing: its reports hold the state dumps
    of every node (about 260 MB for `single`). One that failed keeps them,
    for whoever reads the failure; the next run of the phase replaces them."""
    shutil.rmtree(out)
    print('passed; removed %s' % out, flush=True)


def step_admin_config(args):
    """The live phase `admin-config`: live/admin_config_live.py, one Rust node
    and no C++ node (configuration changes, restart and shutdown through
    x-admin)."""
    # It starts no C++ program: the build need not hold the C++ psinode.
    check_build(args.build, psinode=False)
    need(args.psinode_rs, 'psinode-rs')
    # Its nodes listen on https with the development CA's certificate
    # (admin_config_live.py, DEV_CA). A machine without one cannot run the
    # phase: that is said, and the phase is skipped (ctest: SKIP_RETURN_CODE),
    # not failed in words that read like a refusal of the node's.
    ca = os.environ.get('PSIBASE_CA') or os.path.expanduser('~/.psibase-dev-ca')
    missing = [name for name in ('psibase.localhost.pem', 'psibase.localhost.key')
               if not os.path.isfile(os.path.join(ca, name))]
    if missing:
        print('SKIPPED: admin-config needs the development certificate for psibase.localhost; '
              '%s has no %s (PSIBASE_CA names the directory)' % (ca, ' and no '.join(missing)), flush=True)
        sys.exit(77)
    fresh(args.out)
    work = scratch('psinode-rs-ci-')
    try:
        run([sys.executable, ADMIN_CONFIG_LIVE, '--build', args.build, '--psinode-rs', args.psinode_rs,
             '--work', work, '--out', args.out, '--artifacts', os.path.join(work, 'artifacts'),
             '--time-limit', str(args.time_limit)] + args.rest, args.time_limit + 60)
    finally:
        remove_scratch(work)
    passed(args.out)


def step_live(args):
    if args.phase == 'admin-config':
        return step_admin_config(args)
    check_build(args.build)
    check_tools(args.tools, ('p2p-tap', 'ws-relay', 'snapshot-file', 'p2p-dump', 'psinode-replay'))
    need(args.psinode_rs, 'psinode-rs')
    # sync_live.py takes it from beside the node.
    for tool in ('psinode-rs-load-snapshot', 'psinode-rs-create-snapshot', 'psinode-rs-truncate-block-log',
                 'psinode-rs-verify-store'):
        need(os.path.join(os.path.dirname(args.psinode_rs), tool), tool)
    need(args.state_dump, 'state-dump.wasm')
    need(args.tester, 'the tester (--tester)')
    fresh(args.out)
    work = scratch('psinode-rs-ci-')
    try:
        run([sys.executable, SYNC_LIVE, '--build', args.build, '--phase', args.phase,
             '--psinode-rs', args.psinode_rs, '--tools', args.tools, '--state-dump', args.state_dump,
             '--tester', args.tester, '--work', work, '--out', args.out, '--aot-cache', os.path.join(args.fixtures, 'aot-cache'),
             '--time-limit', str(args.time_limit)] + args.rest, args.time_limit + 60)
    finally:
        remove_scratch(work)
    passed(args.out)


def step_p2p(args):
    check_build(args.build, psinode=not args.psinode_rs)
    check_tools(args.tools, ('ws-relay',))
    fresh(args.out)
    work = scratch('psinode-rs-ci-')
    try:
        run([sys.executable, P2P_LIVE, '--build', args.build, '--tools', args.tools, '--work', work,
             '--aot-seed', os.path.join(args.fixtures, 'aot-cache'), '--report', os.path.join(args.out, 'report.txt'),
             '--time-limit', str(args.time_limit)]
            + (['--psinode-rs', os.path.abspath(args.psinode_rs)] if args.psinode_rs else [])
            + args.rest, args.time_limit + 1860)
    finally:
        # The logs of its nodes are in its scratch directory.
        if os.path.isdir(os.path.join(work, 'out')):
            copy_regular_files(os.path.join(work, 'out'), os.path.join(args.out, 'out'))
        remove_scratch(work)
    passed(args.out)


def step_node_test(args):
    check_build(args.build, psinode=False)
    need(args.psinode_rs, 'psinode-rs')
    script = os.path.join(NODE_TESTS, args.test + '.py')
    need(script, 'the test')
    env = dict(os.environ)
    env['PSINODE_RS_PREFIX'] = args.build
    env['PATH'] = os.path.join(args.build, 'rust', 'release') + os.pathsep + env.get('PATH', '')
    if args.pythonpath:
        env['PYTHONPATH'] = os.pathsep.join([args.pythonpath] + ([env['PYTHONPATH']] if env.get('PYTHONPATH') else []))
    argv = [sys.executable, script, '--psinode=' + args.psinode_rs,
            '--test-packages=' + os.path.join(args.build, 'test-packages')] + args.rest
    print('+ ' + ' '.join(argv), flush=True)
    # The tests name their modules and data relative to their directory
    try:
        status = subprocess.run(argv, timeout=args.time_limit, env=env, cwd=NODE_TESTS).returncode
    except subprocess.TimeoutExpired:
        raise SystemExit('no result after %d s: %s' % (args.time_limit, args.test))
    if status != 0:
        raise SystemExit('exit status %d: %s' % (status, args.test))


def step_logging(args):
    need(args.psinode_rs, 'psinode-rs')
    need(os.path.join(args.build, 'share', 'psibase', 'packages', 'index.json'), 'the package index')
    fresh(args.out)
    work = scratch('psinode-rs-ci-')
    try:
        try:
            run([sys.executable, LOGGING_LIVE, '--build', args.build, '--psinode-rs', args.psinode_rs,
                 '--work', work, '--time-limit', str(args.time_limit)], args.time_limit + 1300)
        except SystemExit:
            if os.path.isdir(os.path.join(work, 'node')):
                shutil.copytree(os.path.join(work, 'node'), os.path.join(args.out, 'node'),
                                ignore=shutil.ignore_patterns('socket', 'db', 'data'), symlinks=True,
                                ignore_dangling_symlinks=True)
            raise
    finally:
        remove_scratch(work)
    passed(args.out)


def step_mounts(args):
    need(os.path.join(args.build, 'share', 'psibase', 'packages', 'index.json'), 'the package index')
    need(args.psinode_rs, 'psinode-rs')
    fresh(args.out)
    work = scratch('psinode-rs-ci-')
    try:
        run([sys.executable, MOUNTS_LIVE, '--build', args.build, '--node', args.psinode_rs,
             '--work', os.path.join(work, 'w'), '--out', args.out, '--artifacts', os.path.join(work, 'rs-artifacts')],
            args.time_limit)
    finally:
        remove_scratch(work)
    passed(args.out)


def step_delta_join(args, script=DELTA_JOIN_LIVE):
    need(os.path.join(args.build, 'share', 'psibase', 'packages', 'index.json'), 'the package index')
    need(args.psinode_rs, 'psinode-rs')
    fresh(args.out)
    work = scratch('psinode-rs-ci-')
    argv = [sys.executable, script, '--build', args.build, '--psinode-rs', args.psinode_rs,
            '--work', os.path.join(work, 'w')]
    if args.pythonpath:
        argv += ['--pythonpath', args.pythonpath]
    try:
        try:
            run(argv + args.rest, args.time_limit)
        except SystemExit:
            # the nodes' logs, not their databases
            if os.path.isdir(os.path.join(work, 'w')):
                shutil.copytree(os.path.join(work, 'w'), os.path.join(args.out, 'nodes'),
                                ignore=shutil.ignore_patterns('socket', 'state', 'artifacts', 'health.ring', 'consensus-record*'), symlinks=True,
                                ignore_dangling_symlinks=True)
            raise
    finally:
        remove_scratch(work)
    passed(args.out)


def step_delta_attest(args):
    step_delta_join(args, DELTA_ATTEST_LIVE)


def step_image_pages(args):
    """live/image_pages_live.py: psinode-rs and, beside it, the programs
    that make a snapshot file and load one."""
    check_build(args.build, psinode=False)
    tools = os.path.dirname(args.psinode_rs)
    for name in ('psinode-rs', 'psinode-rs-create-snapshot', 'psinode-rs-load-snapshot'):
        need(os.path.join(tools, name), name)
    fresh(args.out)
    work = scratch('psinode-rs-ci-')
    try:
        try:
            run([sys.executable, IMAGE_PAGES_LIVE, '--build', args.build, '--tools', tools,
                 '--work', os.path.join(work, 'w')], args.time_limit)
        except SystemExit:
            # the nodes' logs, not their databases and not the file
            if os.path.isdir(os.path.join(work, 'w')):
                for name in sorted(os.listdir(os.path.join(work, 'w'))):
                    if name.endswith('.log'):
                        shutil.copy(os.path.join(work, 'w', name), os.path.join(args.out, name))
            raise
    finally:
        remove_scratch(work)
    passed(args.out)


def step_socket_paths(args):
    """With a scratch directory whose path is long, no node of a live script
    is given a unix socket's path that is too long: the scripts keep the
    short link (a script that resolved its --work to the real path gave
    the scenarios with the longest names a path of more than 103 bytes,
    and the node refused its --listen). Starts no node."""
    global WORK_ROOT
    live = os.path.join(NODE, 'psinode', 'live')
    sys.path.insert(0, live)
    import socket_paths
    failures = []

    def check(ok, text):
        print(('ok    ' if ok else 'FAIL  ') + text, flush=True)
        if not ok:
            failures.append(text)
    root = WORK_ROOT
    WORK_ROOT = os.path.join(root, 'a-work-root-whose-path-is-long-' + 'x' * 40)
    work = scratch('psinode-rs-ci-')
    try:
        real = ALIASES.get(work)
        check(real is not None, 'a scratch directory under a long root is given as a short link: %s' % work)
        used = socket_paths.work_path(work)
        check(real is not None and socket_paths.aliased(work, real, os.path.join(real, 'n', 'socket')) == os.path.join(work, 'n', 'socket'),
              'a script that keeps the real path gives a socket the path through the link')
        check(used == work, 'a live script keeps the link as its --work (it used to resolve it): %s' % used)
        # The longest names there are: <scenario>/<node>/socket.
        longest = os.path.join(used, 'x' * (socket_paths.SOCKET_PATH_BELOW - len('/socket')), 'socket')
        try:
            socket_paths.socket_path(longest)
            fits = True
        except SystemExit:
            fits = False
        check(fits, 'a socket %d bytes below it fits (%d bytes of %d)' % (socket_paths.SOCKET_PATH_BELOW, len(longest), socket_paths.SOCKET_PATH_LIMIT))
        try:
            socket_paths.socket_path(os.path.join(real or work, 'run-pool-serial', 'a', 'socket'))
            refused = None
        except SystemExit as e:
            refused = str(e)
        check(refused is not None and 'unix socket' in refused, 'a socket at the real path is refused before a node is started, with the reason: %s' % (refused or '')[:120])
        short = tempfile.mkdtemp(prefix='rsci-short-', dir='/tmp')
        try:
            check(socket_paths.work_path(short) == os.path.realpath(short), 'a --work whose real path has room is resolved as before')
        finally:
            os.rmdir(short)
        # Every script that gives a node its socket goes through these.
        # (and the two scripts beside them that start C++ nodes behind a
        # relay, whose socket a node is told to connect to)
        others = [os.path.join(NODE, 'psinode-difftest', 'capture', 'capture_chain.py'),
                  os.path.join(NODE, 'psinode-net', 'live', 'p2p_live.py')]
        for path in [os.path.join(live, name) for name in sorted(os.listdir(live))] + others:
            name = os.path.basename(path)
            if not name.endswith('.py') or name == 'socket_paths.py':
                continue
            with open(path) as f:
                text = f.read()
            check('realpath(args.work)' not in text or 'socket_paths.aliased(self.args.work' in text,
                  '%s does not resolve --work by itself, or gives its sockets the path through --work as given' % name)
            for line in text.splitlines():
                if "'socket')" in line and ('self.socket' in line or 'sock =' in line) and 'tps_bench' not in name:
                    check('socket_paths.socket_path(' in line, '%s: a node\'s socket path is checked: %s' % (name, line.strip()))
    finally:
        remove_scratch(work)
        WORK_ROOT = root
        for path in (os.path.join(root, os.path.basename(os.path.dirname(real))) if real else None, root):
            try:
                if path:
                    os.rmdir(path)
            except OSError:
                pass
    if failures:
        raise SystemExit('%d check(s) failed' % len(failures))


def step_clean(args):
    if not os.path.isdir(args.fixtures):
        print('nothing to remove: %s' % args.fixtures, flush=True)
        return
    for name in KNOWN:
        path = os.path.join(args.fixtures, name)
        if os.path.lexists(path):
            shutil.rmtree(path)
            print('removed %s' % path, flush=True)
    left = sorted(os.listdir(args.fixtures))
    if left:
        raise SystemExit('%s holds what no step made, left as it is: %s' % (args.fixtures, ', '.join(left)))
    os.rmdir(args.fixtures)
    print('removed %s' % args.fixtures, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('step', choices=['corpus', 'kept', 'logs', 'modules', 'live', 'p2p', 'node-test', 'logging', 'mounts', 'delta-join', 'delta-attest', 'image-pages', 'socket-paths', 'clean'])
    parser.add_argument('--build', default=os.environ.get('PSINODE_CPP_BUILD'),
                        help='the C++ build directory (default: $PSINODE_CPP_BUILD; there is no other default)')
    parser.add_argument('--fixtures', required=True, help='where the generated inputs go (CMake: <build>/rust-node-fixtures)')
    parser.add_argument('--tools', help='the directory of p2p-tap, ws-relay, snapshot-file, p2p-dump')
    parser.add_argument('--state-dump', help='state-dump.wasm')
    parser.add_argument('--tester', help="kept, live; corpus of the C++ node: the tester that runs state-dump.wasm, "
                                         "the build's own (CMake: PSIBASE_TESTER_EXECUTABLE)")
    parser.add_argument('--psinode-rs', help='live, node-test, logging, mounts: the Rust node; corpus, kept, logs: capture from it instead of the C++ node')
    parser.add_argument('--test', help='node-test: the test of programs/psinode/tests, without .py')
    parser.add_argument('--pythonpath', help="node-test, delta-join, delta-attest: where PSIO's Python package is")
    parser.add_argument('--phase', help='live: the phase of sync_live.py')
    parser.add_argument('--out', help='live, p2p, mounts, delta-join, delta-attest: where the reports and logs go')
    parser.add_argument('--work-root', default=os.environ.get('PSINODE_RS_CI_WORK_ROOT'),
                        help='where the scratch directories are made (default: $PSINODE_RS_CI_WORK_ROOT, '
                             'else rust-node-work beside --fixtures, which in a CMake build is in the build directory)')
    parser.add_argument('--time-limit', type=int, default=1400, help='live, p2p, mounts: seconds')
    # live, p2p: options this script does not know go to the live script as
    # they are.
    args, args.rest = parser.parse_known_args()
    if args.rest and args.step not in ('live', 'p2p', 'node-test', 'delta-join', 'delta-attest'):
        parser.error('unknown arguments: %s' % ' '.join(args.rest))
    args.fixtures = os.path.abspath(args.fixtures)
    global WORK_ROOT
    WORK_ROOT = os.path.abspath(args.work_root or os.path.join(os.path.dirname(args.fixtures), 'rust-node-work'))
    if args.step == 'clean':
        return step_clean(args)
    if args.step == 'socket-paths':
        return step_socket_paths(args)

    def required(*names):
        for name in names:
            if not getattr(args, name):
                parser.error('%s needs --%s' % (args.step, name.replace('_', '-')))
    if not args.build:
        parser.error('the C++ build directory is not named: pass --build <dir> or set PSINODE_CPP_BUILD')
    args.build = os.path.abspath(args.build)
    if args.step in ('corpus', 'kept'):
        required('tools', 'state_dump')
    if args.step == 'kept' or (args.step == 'corpus' and not args.psinode_rs):
        required('tester')
    # With --psinode-rs the captures are of the Rust node (the C++ node
    # is no test node: it does not know --insecure-test-mode).
    if args.step in ('corpus', 'kept', 'logs') and args.psinode_rs:
        args.psinode_rs = os.path.abspath(args.psinode_rs)
    if args.step == 'live':
        required('tools', 'state_dump', 'psinode_rs', 'phase', 'out')
        if args.phase != 'admin-config':
            required('tester')
        args.out = os.path.abspath(args.out)
        args.psinode_rs = os.path.abspath(args.psinode_rs)
    if args.step == 'node-test':
        required('psinode_rs', 'test')
        args.psinode_rs = os.path.abspath(args.psinode_rs)
        return step_node_test(args)
    if args.step == 'p2p':
        required('tools', 'out')
        args.out = os.path.abspath(args.out)
    if args.step in ('logging', 'mounts', 'delta-join', 'delta-attest', 'image-pages'):
        required('psinode_rs', 'out')
        args.out = os.path.abspath(args.out)
        args.psinode_rs = os.path.abspath(args.psinode_rs)
    if args.tools:
        args.tools = os.path.abspath(args.tools)
    if args.state_dump:
        args.state_dump = os.path.abspath(args.state_dump)
    if args.tester:
        args.tester = os.path.abspath(args.tester)
    # (`mounts` uses no fixture: it must not leave one behind after `clean`.)
    if args.step not in ('mounts', 'delta-join', 'delta-attest', 'image-pages'):
        os.makedirs(os.path.join(args.fixtures, 'aot-cache'), exist_ok=True)
    {'corpus': step_corpus, 'kept': step_kept, 'logs': step_logs, 'modules': step_modules,
     'live': step_live, 'p2p': step_p2p, 'logging': step_logging, 'mounts': step_mounts, 'delta-join': step_delta_join,
     'delta-attest': step_delta_attest, 'image-pages': step_image_pages}[args.step](args)


if __name__ == '__main__':
    main()

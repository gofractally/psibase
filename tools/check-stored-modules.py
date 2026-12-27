#!/usr/bin/env python3
"""Whether each stored service module is what this tree builds.

The node's tests run service modules that are stored in the tree
(rust/node/psinode-native/tests/data/*.wasm). Each was built once, by its
service's own build.sh, and stored. When the service's source or a library it
is built from moves, the stored file stays as it was, and nothing said so: a
test then runs a module the tree no longer builds. This tool builds every one
of them again, by the command of its own build.sh, and says for each whether
the stored file is those bytes.

THE ANSWER IS OF THE TOOLCHAIN THE TOOL FINDS, and it says first what it
found: the compilers, the build tool, the checkout of external/psio and what of
the environment a build reads. A module's bytes depend on the compiler that
built it (packages/rust-toolchain.toml, gofractally/psibase#2518). "Not the
same" says the stored file is not what that toolchain builds from this tree;
read it beside what the tool says has moved since the stored file last
changed.

EACH BUILD IS RUN FROM INSIDE ITS SERVICE'S FOLDER, as its build.sh runs it.
A CRATE OF THE TABLE MAY HOLD NO SETTINGS FILE OF CARGO in its own folder
(.cargo/config.toml, or .cargo/config): cargo reads that file only when a
build is started there, so what it says would be in the module built from
inside the folder and not in the module built from anywhere else, and nothing
would say so. The tool refuses such a file by its name before anything is
built. The size of a service's stack is said in its Cargo.toml
(`[package.metadata.psibase] stack-size`), which cargo-psibase reads wherever
it is started.

Nothing is stored by this tool. A module is built where its build.sh builds it
(the service's own target folder, which git ignores), with the module an
earlier build left there removed first, as build.sh does; the built module is
then copied to SCRATCH_DIR/<name>.wasm and the build's output is kept in
SCRATCH_DIR/<name>.log. The stored files are only read.

usage: check-stored-modules.py SOURCE_DIR SCRATCH_DIR [--only NAME]... [--timeout SECONDS]
       check-stored-modules.py SOURCE_DIR --list     the table, held to each build.sh; nothing built
       check-stored-modules.py --self-test           the comparison, on modules made here; a build
                                                     started in a tree made here; a settings file
                                                     of cargo refused in a tree made here

SCRATCH_DIR is a folder inside the build tree (made if it is not there).
--only NAME: one row of the table (the stored file's name without ".wasm"); may be given again.
--timeout:   the most seconds one build may take (1800 if not given); a build that takes longer
             is stopped and its row is "not built".

Needs: git, cargo, rustc, and rust/target/release/cargo-psibase built from this tree
(`cargo build --release -p cargo-psibase` in rust/). No network: cargo is told to fetch
nothing (CARGO_NET_OFFLINE), so a build that would need a download is "not built".

Exit 0: every row that was built is the same bytes as its stored file.
Exit 1: a row is not the same, or was not built though it can be built here.
Exit 2: wrong use, the table below no longer says what a build.sh does, or a crate of the
        table holds a settings file of cargo.
Exit 3: nothing was compared (no cargo-psibase, not a git checkout, or only rows that cannot
        be built here were asked for): a caller shows that as skipped, never as passed.
"""
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time

STORED = 'rust/node/psinode-native/tests/data'
BUILDER = 'rust/target/release/cargo-psibase'
# What every build.sh runs in its own folder, after removing the module an
# earlier build left: `<top>/rust/target/release/cargo-psibase build`. Its
# last step writes the schema with the tester and fails where no tester is
# named (CARGO_PSIBASE_PSITEST); the module is built before that, so, as in
# build.sh, the command's own result is not what says the build worked: the
# module being there is.
COMMAND = ['build']

# THE TABLE. One row for each stored module:
#   name     the stored file is STORED/<name>.wasm
#   folder   where its build.sh is, and where the command is run, as build.sh runs it. It
#            holds none of SETTINGS (`table_errors` refuses one)
#   module   what the command leaves, from that folder (the path build.sh copies)
#   needs    environment the build.sh asks for; a row whose needs are not met is not built
# Read from each build.sh, and held to it at every run (`agrees`).
TABLE = [
    ('accounts-service',    'packages/system/Accounts/service-rs',
     'target/wasm32-wasip1/release/accounts-service.wasm', []),
    ('asker-rs',            'rust/node/conformance/asker',
     'target/wasm32-wasip1/release/asker-service.wasm', []),
    ('auth-any-service',    'packages/system/AuthAny/service-rs',
     'target/wasm32-wasip1/release/auth-any-service.wasm', []),
    ('auth-delg-service',   'packages/system/AuthDelegate/service-rs',
     'target/wasm32-wasip1/release/auth-delg-service.wasm', []),
    ('auth-multi-service',  'packages/system/MultiAuth/service',
     '../../target/wasm32-wasip1/release/auth-multi.wasm', []),
    ('auth-none-service',   'packages/system/AuthNone/service-rs',
     'target/wasm32-wasip1/release/auth-none-service.wasm', []),
    ('auth-sig-service',    'packages/system/AuthSig/service-rs',
     'target/wasm32-wasip1/release/auth-sig-service.wasm', []),
    ('cpu-limit-service',   'packages/system/CpuLimit/service-rs',
     'target/wasm32-wasip1/release/cpu-limit-service.wasm', []),
    ('credentials-service', 'packages/system/Credentials/service',
     '../../target/wasm32-wasip1/release/credentials.wasm', []),
    ('db-service',          'packages/system/Db/service-rs',
     'target/wasm32-wasip1/release/db-service.wasm', []),
    ('producers-service',   'packages/system/Producers/service-rs',
     'target/wasm32-wasip1/release/producers-service.wasm', []),
    ('sdkconform-rs',       'rust/node/conformance/sdk',
     'target/wasm32-wasip1/release/sdkconform-service.wasm', []),
    ('setcode-service',     'packages/system/SetCode/service-rs',
     'target/wasm32-wasip1/release/setcode-service.wasm', []),
    ('transact-service',    'packages/system/Transact/service-rs',
     'target/wasm32-wasip1/release/transact-service.wasm', []),
    ('verify-384-service',  'packages/system/VerifyP384/service',
     '../../target/wasm32-wasip1/release/verify-p384.wasm', []),
    # blst is C: its crate compiles it with the C compiler of a wasi-sdk.
    ('verify-bls-service',  'packages/system/VerifyBls/service-rs',
     'target/wasm32-wasip1/release/verify-bls-service.wasm', ['WASI_SDK_PREFIX']),
    ('verify-k1-service',   'packages/system/VerifyK1/service-rs',
     'target/wasm32-wasip1/release/verify-k1-service.wasm', []),
    ('verify-r1-service',   'packages/system/VerifyR1/service-rs',
     'target/wasm32-wasip1/release/verify-r1-service.wasm', []),
]

# The settings files cargo reads from the folder a build is started in (and from each folder
# above it), and never from the folder of a manifest it is given. No crate of the table has
# one of its own.
SETTINGS = ('.cargo/config.toml', '.cargo/config')

# Stored modules this tool does not build, and why. (name, how it is built: lines)
NOT_BUILT_HERE = [
    ('sdkconform-cpp',
     ['written in C++: the CMake build makes it (packages/psibase_tests, SdkConform.wasm)',
      'and it is copied by hand (tools/methods/README.md, "Refresh the node fixtures")']),
]

SECTION_NAMES = {0: 'custom', 1: 'type', 2: 'import', 3: 'function', 4: 'table', 5: 'memory',
                 6: 'global', 7: 'export', 8: 'start', 9: 'element', 10: 'code', 11: 'data',
                 12: 'data count'}


def say(text=''):
    print(text)
    sys.stdout.flush()


def leb(data, at):
    """An unsigned LEB128 number of `data` at `at`: (the number, where the next thing is)."""
    number = 0
    shift = 0
    while True:
        byte = data[at]
        at += 1
        number |= (byte & 0x7f) << shift
        shift += 7
        if byte < 0x80:
            return number, at


def sections(module):
    """The sections of a wasm module in their order: (name, bytes)."""
    if module[:8] != b'\0asm\x01\0\0\0':
        raise ValueError('not a wasm module of version 1')
    out = []
    at = 8
    while at < len(module):
        kind = module[at]
        size, at = leb(module, at + 1)
        body = module[at:at + size]
        if len(body) != size:
            raise ValueError('a section is cut short')
        name = SECTION_NAMES.get(kind, 'section %d' % kind)
        if kind == 0:
            length, start = leb(body, 0)
            name = 'custom "%s"' % body[start:start + length].decode('utf-8', 'replace')
        out.append((name, body))
        at += size
    return out


def bodies(code):
    """The function bodies of a code section."""
    count, at = leb(code, 0)
    out = []
    for _ in range(count):
        size, at = leb(code, at)
        out.append(code[at:at + size])
        at += size
    return out


def differing(left, right):
    return sum(1 for a, b in zip(left, right) if a != b)


def difference(stored, built):
    """In words, where two modules differ: one line for each section that does."""
    try:
        old, new = sections(stored), sections(built)
    except (ValueError, IndexError) as error:
        return ['(the sections could not be read: %s)' % error]
    if [name for name, _ in old] != [name for name, _ in new]:
        return ['the sections themselves differ: stored has %s; built has %s'
                % (', '.join(name for name, _ in old), ', '.join(name for name, _ in new))]
    lines = []
    for (name, a), (_, b) in zip(old, new):
        if a == b:
            continue
        if len(a) == len(b):
            lines.append('%s: the same length (%d bytes), %d bytes differ'
                         % (name, len(a), differing(a, b)))
        else:
            lines.append('%s: %d bytes stored, %d built' % (name, len(a), len(b)))
        if name == 'code':
            try:
                fa, fb = bodies(a), bodies(b)
            except IndexError:
                continue
            if len(fa) != len(fb):
                lines.append('      %d functions stored, %d built' % (len(fa), len(fb)))
            else:
                other_length = sum(1 for x, y in zip(fa, fb) if len(x) != len(y))
                other_bytes = sum(1 for x, y in zip(fa, fb) if len(x) == len(y) and x != y)
                lines.append('      %d functions: %d of another length, %d of the same length with '
                             'other bytes' % (len(fa), other_length, other_bytes))
    return lines


def agrees(script, name, module):
    """Whether a build.sh's text is the build this table says: what the row is missing, or []."""
    missing = []
    if 'rm -f ' + module not in script:
        missing.append('`rm -f %s`' % module)
    if 'cargo-psibase build' not in script and 'cargo-psibase" build' not in script:
        missing.append('`cargo-psibase build`')
    if 'cp ' + module not in script:
        missing.append('`cp %s`' % module)
    if 'tests/data/%s.wasm' % name not in script:
        missing.append('tests/data/%s.wasm' % name)
    return missing


def run(command, cwd, env=None):
    """A short command's output as text, or None."""
    try:
        done = subprocess.run(command, cwd=cwd, env=env, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL)
    except OSError:
        return None
    if done.returncode != 0:
        return None
    return done.stdout.decode('utf-8', 'replace').strip()


def table_errors(top):
    """What is wrong between the table, the build.sh files and the stored folder, and each
    settings file of cargo in a crate's own folder."""
    errors = []
    listed = set(name for name, _, _, _ in TABLE) | set(name for name, _ in NOT_BUILT_HERE)
    tracked = run(['git', '-C', top, 'ls-files', '--', STORED], None) or ''
    for path in tracked.splitlines():
        base = os.path.basename(path)
        if base.endswith('.wasm') and base[:-5] not in listed:
            errors.append('%s is stored and has no row in the table' % path)
    for name in sorted(listed):
        if not os.path.isfile(os.path.join(top, STORED, name + '.wasm')):
            errors.append('%s/%s.wasm is in the table and is not there' % (STORED, name))
    for name, folder, module, _ in TABLE:
        script = os.path.join(top, folder, 'build.sh')
        try:
            with open(script, encoding='utf-8') as file:
                text = file.read()
        except OSError:
            errors.append('%s/build.sh is not there' % folder)
            continue
        missing = agrees(text, name, module)
        if missing:
            errors.append('%s/build.sh does not hold %s: the table no longer says what it does'
                          % (folder, ', '.join(missing)))
    for _, folder, _, _ in TABLE:
        for settings in SETTINGS:
            if os.path.lexists(os.path.join(top, folder, settings)):
                errors.append('%s/%s is there: cargo reads it only when a build is started in '
                              'that folder, so the module would hang on where its build is '
                              'started. Say the size of the stack in the crate\'s Cargo.toml '
                              '(`[package.metadata.psibase] stack-size`) and remove the file'
                              % (folder, settings))
    return errors


def toolchain(top, rows):
    """Says what this machine builds with."""
    say('toolchain found:')
    host = None
    seen = {}
    for folder in sorted(set(folder for _, folder, _, _ in rows)):
        text = run(['rustc', '-vV'], os.path.join(top, folder))
        if text is None:
            seen.setdefault('(rustc did not answer)', []).append(folder)
            continue
        fields = dict(line.split(': ', 1) for line in text.splitlines()[1:] if ': ' in line)
        host = fields.get('host', host)
        key = '%s, LLVM %s' % (text.splitlines()[0], fields.get('LLVM version', '?'))
        seen.setdefault(key, []).append(folder)
    say('  system          %s' % (host or '(not known)'))
    for key, folders in seen.items():
        where = 'in every folder built' if len(seen) == 1 else 'in ' + ', '.join(folders)
        say('  rustc           %s (%s)' % (key, where))
    record = run(['sed', '-n', 's/^channel = "\\(.*\\)"$/\\1/p', 'packages/rust-toolchain.toml'], top)
    say('  rustc of record %s (packages/rust-toolchain.toml)' % (record or '(not read)'))
    say('  cargo           %s' % (run(['cargo', '-V'], os.path.join(top, 'rust')) or '(did not answer)'))
    builder = os.path.join(top, BUILDER)
    say('  cargo-psibase   %s (%s; binaryen is compiled into it)'
        % (run([builder, '--version'], top) or '(did not answer)', BUILDER))
    newest = run(['git', '-C', top, 'log', '-1', '--format=%ct', '--', 'rust/cargo-psibase'], None)
    if newest and newest.isdigit() and os.path.getmtime(builder) < int(newest):
        say('                  WARNING: it was built before the last commit to rust/cargo-psibase;')
        say('                  build it again first, or the answers are of an older tool')
    pin = run(['git', '-C', os.path.join(top, 'external/psio'), 'rev-parse', 'HEAD'], None)
    say('  external/psio   %s' % (pin or '(not a git checkout)'))
    for variable in ('WASI_SDK_PREFIX', 'CARGO_PSIBASE_PSITEST', 'RUSTUP_TOOLCHAIN', 'RUSTFLAGS',
                     'CARGO_TARGET_WASM32_WASIP1_RUSTFLAGS', 'CARGO_TARGET_DIR', 'RUSTC_WRAPPER'):
        if variable in os.environ:
            say('  %s is set: %s' % (variable, os.environ[variable]))
        elif variable in ('WASI_SDK_PREFIX', 'CARGO_PSIBASE_PSITEST'):
            say('  %s is not set' % variable)
    say()


def build(top, name, folder, module, scratch, limit):
    """Builds one module as its build.sh does. The built bytes, or (None, why)."""
    where = os.path.join(top, folder)
    product = os.path.join(where, module)
    env = dict(os.environ)
    env['CARGO_NET_OFFLINE'] = 'true'
    if name == 'verify-bls-service':
        # As packages/system/VerifyBls/service-rs/build.sh sets them.
        sdk = env['WASI_SDK_PREFIX']
        env['CC_wasm32_wasip1'] = sdk + '/bin/clang'
        env['AR_wasm32_wasip1'] = sdk + '/bin/llvm-ar'
        env['CFLAGS_wasm32_wasip1'] = '--sysroot=' + sdk + '/share/wasi-sysroot'
    if os.path.exists(product):
        os.remove(product)
    log = os.path.join(scratch, name + '.log')
    with open(log, 'wb') as out:
        # A session of its own, so that a build that takes too long is stopped whole.
        child = subprocess.Popen([os.path.join(top, BUILDER)] + COMMAND, cwd=where, env=env,
                                 stdout=out, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            child.wait(timeout=limit)
        except subprocess.TimeoutExpired:
            os.killpg(child.pid, signal.SIGTERM)
            try:
                child.wait(timeout=20)
            except subprocess.TimeoutExpired:
                os.killpg(child.pid, signal.SIGKILL)
                child.wait()
            return None, 'the build took more than %d seconds and was stopped (%s)' % (limit, log)
    if not os.path.isfile(product):
        return None, 'the build left no module (its output: %s)' % log
    kept = os.path.join(scratch, name + '.wasm')
    shutil.copyfile(product, kept)
    with open(kept, 'rb') as file:
        return file.read(), None


def moved(top, name, folder):
    """In lines: what the module is built from that has commits since its stored file last
    changed. (A commit to a folder is counted whatever it changed there: a pointer to where to
    look, not a proof that the module's own source moved.)"""
    stored = '%s/%s.wasm' % (STORED, name)
    last = run(['git', '-C', top, 'log', '-1', '--format=%H %h %cs', '--', stored], None)
    if not last:
        return ['(git does not know when the stored file last changed)']
    commit, short, day = last.split()
    where = os.path.join(top, folder)
    answer = run(['cargo', 'metadata', '--format-version', '1', '--offline', '--locked'], where)
    if answer is None:
        return ['stored file last changed at %s (%s); cargo did not say what it is built from'
                % (short, day)]
    data = json.loads(answer)
    packages = dict((package['id'], package) for package in data['packages'])
    nodes = dict((node['id'], node) for node in data['resolve']['nodes'])
    manifest = os.path.realpath(os.path.join(where, 'Cargo.toml'))
    todo = [key for key, package in packages.items()
            if os.path.realpath(package['manifest_path']) == manifest]
    reached = set()
    while todo:
        key = todo.pop()
        if key in reached:
            continue
        reached.add(key)
        for dep in nodes[key]['deps']:
            # (what the tests alone are built from is not what the module is built from)
            if any(kind.get('kind') != 'dev' for kind in dep.get('dep_kinds', [{}])):
                todo.append(dep['pkg'])
    real_top = os.path.realpath(top)
    paths = set(['rust/cargo-psibase'])
    workspace = os.path.realpath(data['workspace_root'])
    paths.add(os.path.relpath(os.path.join(workspace, 'Cargo.lock'), real_top))
    for key in reached:
        if packages[key].get('source') is not None:
            continue
        manifest = os.path.realpath(packages[key]['manifest_path'])
        local = os.path.relpath(os.path.dirname(manifest), real_top)
        if local.startswith('..'):
            continue
        # external/psio is a checkout of its own; the tree holds its pin.
        paths.add('cmake/PsibaseDependencies.cmake' if local.startswith('external/psio') else local)
    counts = []
    for path in sorted(paths):
        spec = [path]
        if os.path.isdir(os.path.join(top, path)):
            # (a crate's tests are not what the module is built from)
            spec += [':(exclude)%s/%s' % (path, tests) for tests in ('tests', 'src/tests', 'src/tests.rs')]
        count = run(['git', '-C', top, 'rev-list', '--count', '%s..HEAD' % commit, '--'] + spec, None)
        if count and count != '0':
            label = "external/psio's pin (%s)" % path if path.startswith('cmake/') else path
            counts.append((int(count), label))
    if not counts:
        return ['stored file last changed at %s (%s); nothing it is built from has a commit since:'
                % (short, day),
                '    another toolchain built it, or another state of the tree']
    lines = ['stored file last changed at %s (%s); commits since then in what it is built from:'
             % (short, day)]
    for count, label in sorted(counts, key=lambda item: (-item[0], item[1])):
        lines.append('    %3d in %s' % (count, label))
    return lines


def sum_of(data):
    return hashlib.sha256(data).hexdigest()


def top_of(given):
    """SOURCE_DIR as a whole path. The builder is started inside each module's folder, where
    a path given from the place the tool was called at (".") would name nothing."""
    return os.path.realpath(given)


def self_test():
    def module(parts):
        out = b'\0asm\x01\0\0\0'
        for kind, body in parts:
            out += bytes([kind, len(body)]) + body
        return out

    one = bytes([2, 3, 0, 0x41, 0x0b, 2, 0, 0x0b])  # two function bodies
    other = bytes([2, 3, 0, 0x42, 0x0b, 2, 0, 0x0b])  # the same lengths, one byte of the first
    longer = bytes([2, 4, 0, 0x41, 0x41, 0x0b, 2, 0, 0x0b])
    a = module([(10, one), (11, b'abcd')])
    cases = [
        (a, a, []),
        (a, module([(10, one), (11, b'abXd')]),
         ['data: the same length (4 bytes), 1 bytes differ']),
        (a, module([(10, other), (11, b'abcd')]),
         ['code: the same length (8 bytes), 1 bytes differ',
          '      2 functions: 0 of another length, 1 of the same length with other bytes']),
        (a, module([(10, longer), (11, b'abcd')]),
         ['code: 8 bytes stored, 9 built',
          '      2 functions: 1 of another length, 0 of the same length with other bytes']),
        (a, module([(10, one)]),
         ['the sections themselves differ: stored has code, data; built has code']),
    ]
    failed = 0
    for stored, built, expected in cases:
        got = difference(stored, built)
        if got != expected:
            failed += 1
            say('self-test: wrong words for a difference: %r, not %r' % (got, expected))
    script = ('rm -f target/wasm32-wasip1/release/x-service.wasm\n'
              '../../../../rust/target/release/cargo-psibase build >/dev/null 2>&1 || true\n'
              'cp target/wasm32-wasip1/release/x-service.wasm \\\n'
              '   ../../../../rust/node/psinode-native/tests/data/x-service.wasm\n')
    module_path = 'target/wasm32-wasip1/release/x-service.wasm'
    if agrees(script, 'x-service', module_path) != []:
        failed += 1
        say('self-test: a build.sh that is the table\'s build was refused')
    for gone in ('rm -f', 'cargo-psibase build', 'cp target', 'tests/data/x-service.wasm'):
        if agrees(script.replace(gone, 'no'), 'x-service', module_path) == []:
            failed += 1
            say('self-test: a build.sh without "%s" was taken for the table\'s build' % gone)
    if not os.path.isabs(os.path.join(top_of('.'), BUILDER)):
        failed += 1
        say('self-test: a SOURCE_DIR given as "." leaves the builder\'s path relative; started '
            'inside a module\'s folder it would not be found')
    # A BUILD IS STARTED, with SOURCE_DIR given three ways from a folder that is not the
    # tree's top: a small tree whose builder writes a module, built by the step that builds
    # every row. Each way must find the builder, start it inside the module's folder of
    # that tree and bring the module's bytes back.
    given_ways = 0
    here = os.getcwd()
    with tempfile.TemporaryDirectory() as root:
        tree = os.path.join(root, 'tree')
        os.makedirs(os.path.join(tree, os.path.dirname(BUILDER)))
        os.makedirs(os.path.join(tree, 'service'))
        with open(os.path.join(tree, BUILDER), 'w', encoding='utf-8') as file:
            file.write('#!/bin/sh\nmkdir -p out && printf module > out/x.wasm\n')
        os.chmod(os.path.join(tree, BUILDER), 0o755)
        os.chdir(root)
        try:
            for given in ('tree', os.path.join('.', 'tree'), tree):
                given_ways += 1
                try:
                    built, why = build(top_of(given), 'x', 'service', 'out/x.wasm', root, 60)
                except OSError as error:
                    built, why = None, 'the builder was not started: %s' % error
                if built != b'module':
                    failed += 1
                    say('self-test: no build with SOURCE_DIR given as "%s": %s' % (given, why))
        finally:
            os.chdir(here)
    # A CRATE OF THE TABLE WITH A SETTINGS FILE OF CARGO IN ITS OWN FOLDER IS REFUSED, and the
    # file is named. A tree made here holds every row's build.sh and every stored file, and
    # nothing is wrong with it; then one crate is given the file, under each name cargo reads.
    settings_names = 0
    with tempfile.TemporaryDirectory() as tree:
        os.makedirs(os.path.join(tree, STORED))
        for name in [name for name, _, _, _ in TABLE] + [name for name, _ in NOT_BUILT_HERE]:
            with open(os.path.join(tree, STORED, name + '.wasm'), 'wb'):
                pass
        for name, folder, module, _ in TABLE:
            os.makedirs(os.path.join(tree, folder))
            with open(os.path.join(tree, folder, 'build.sh'), 'w', encoding='utf-8') as file:
                file.write('rm -f %s\ncargo-psibase build\ncp %s tests/data/%s.wasm\n'
                           % (module, module, name))
        wrong = table_errors(tree)
        if wrong:
            failed += 1
            say('self-test: a tree made to the table was refused: %r' % wrong)
        folder = TABLE[0][1]
        os.makedirs(os.path.join(tree, folder, '.cargo'))
        for settings in ('.cargo/config.toml', '.cargo/config'):
            settings_names += 1
            named = '%s/%s' % (folder, settings)
            with open(os.path.join(tree, named), 'w', encoding='utf-8') as file:
                file.write('[target.wasm32-wasip1]\n'
                           'rustflags = ["-C", "link-arg=-zstack-size=16384"]\n')
            wrong = table_errors(tree)
            os.remove(os.path.join(tree, named))
            if len(wrong) != 1 or wrong[0].split(' ', 1)[0] != named:
                failed += 1
                say('self-test: %s was not refused by its name: %r' % (named, wrong))
    if failed:
        return 1
    say('check-stored-modules: self-test passed (%d differences worded, 5 build scripts judged, '
        'a relative SOURCE_DIR made whole, a build started with SOURCE_DIR given %d ways, '
        'a settings file of cargo in a crate\'s folder refused under %d names)'
        % (len(cases), given_ways, settings_names))
    return 0


def main(argv):
    if argv[1:] == ['--self-test']:
        return self_test()
    only = []
    limit = 1800
    listing = False
    plain = []
    args = argv[1:]
    while args:
        arg = args.pop(0)
        if arg == '--only' and args:
            only.append(args.pop(0))
        elif arg == '--timeout' and args and args[0].isdigit():
            limit = int(args.pop(0))
        elif arg == '--list':
            listing = True
        elif arg.startswith('-'):
            sys.stderr.write(__doc__)
            return 2
        else:
            plain.append(arg)
    if len(plain) != (1 if listing else 2):
        sys.stderr.write(__doc__)
        return 2
    top = top_of(plain[0])
    if run(['git', '-C', top, 'rev-parse', '--is-inside-work-tree'], None) != 'true':
        say('check-stored-modules: %s is not a git checkout, or git is not installed; nothing was '
            'checked' % top)
        return 3
    names = [name for name, _, _, _ in TABLE] + [name for name, _ in NOT_BUILT_HERE]
    for name in only:
        if name not in names:
            say('check-stored-modules: no row "%s" in the table. The rows: %s'
                % (name, ', '.join(names)))
            return 2
    errors = table_errors(top)
    for error in errors:
        say('check-stored-modules: %s' % error)
    if errors:
        return 2
    if listing:
        say('stored in %s, each built by `<top>/%s %s` run inside its folder:'
            % (STORED, BUILDER, ' '.join(COMMAND)))
        for name, folder, module, needs in TABLE:
            say('  %-20s %s' % (name, folder))
            say('  %-20s   leaves %s%s' % ('', module, ''.join('; needs %s' % need for need in needs)))
        for name, how in NOT_BUILT_HERE:
            say('  %-20s not built by this tool' % name)
            for line in how:
                say('  %-20s   %s' % ('', line))
        say('check-stored-modules: the table says what each build.sh does (%d rows)' % len(TABLE))
        return 0
    scratch = os.path.realpath(plain[1])
    data = os.path.realpath(os.path.join(top, STORED))
    if os.path.commonpath([scratch, data]) == data:
        say('check-stored-modules: SCRATCH_DIR is the folder of the stored modules, or inside it')
        return 2
    if not os.path.isfile(os.path.join(top, BUILDER)):
        say('check-stored-modules: %s is not built (`cargo build --release -p cargo-psibase` in rust/);'
            % BUILDER)
        say('nothing was checked')
        return 3
    os.makedirs(scratch, exist_ok=True)
    rows = [row for row in TABLE if not only or row[0] in only]

    say('check-stored-modules: THE ANSWER IS OF THE TOOLCHAIN FOUND HERE, named below. "Not the same"')
    say('says the stored file is not what this toolchain builds from this tree.')
    say('tree: %s' % (run(['git', '-C', top, 'log', '-1', '--format=%H'], None) or '(not known)'))
    if run(['git', '-C', top, 'status', '--porcelain', '--untracked-files=no'], None):
        say('      with changes that are not committed')
    toolchain(top, rows)

    same = 0
    other = 0
    unbuilt = 0
    skipped = 0
    for name, folder, module, needs in rows:
        with open(os.path.join(top, STORED, name + '.wasm'), 'rb') as file:
            stored = file.read()
        unmet = [need for need in needs if not os.environ.get(need)]
        if unmet:
            skipped += 1
            say('%-20s NOT CHECKED: %s is not set, and its build.sh asks for it'
                % (name, ', '.join(unmet)))
            continue
        began = time.time()
        built, why = build(top, name, folder, module, scratch, limit)
        took = '%d s' % (time.time() - began)
        if built is None:
            unbuilt += 1
            say('%-20s NOT BUILT (%s): %s' % (name, took, why))
            continue
        if built == stored:
            same += 1
            say('%-20s the same       %7d bytes  sha256 %s  (%s)'
                % (name, len(stored), sum_of(stored), took))
            continue
        other += 1
        say('%-20s NOT THE SAME   (%s)' % (name, took))
        say('    stored  %7d bytes  sha256 %s' % (len(stored), sum_of(stored)))
        say('    built   %7d bytes  sha256 %s' % (len(built), sum_of(built)))
        for line in difference(stored, built):
            say('    %s' % line)
        for line in moved(top, name, folder):
            say('    %s' % line)
    for name, how in NOT_BUILT_HERE:
        if not only or name in only:
            skipped += 1
            say('%-20s NOT CHECKED: this tool does not build it' % name)
            for line in how:
                say('    %s' % line)
    say()
    say('check-stored-modules: %d the same, %d not the same, %d not built, %d not checked'
        % (same, other, unbuilt, skipped))
    say('(the built modules and the builds\' output are in %s)' % plain[1])
    if other or unbuilt:
        return 1
    if not same:
        say('nothing was compared')
        return 3
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

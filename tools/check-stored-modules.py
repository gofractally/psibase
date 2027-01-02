#!/usr/bin/env python3
"""Whether each stored service module is what this tree builds.

The node's tests run service modules that are stored in the tree
(rust/node/psinode-native/tests/data/*.wasm). When a service's source or a
library it is built from moves, the stored file stays as it was, and nothing
says so: a test then runs a module the tree no longer builds. This tool builds
every one of them again and says for each whether the stored file is those
bytes. With --store it writes a rebuilt module over its stored file.

THE TABLE BELOW IS THE STATEMENT OF EACH BUILD: the crate's manifest, the
module the build leaves, and what the build needs set besides. Every module is
built by the one command

    <top>/rust/target/release/cargo-psibase build
        --manifest-path <top>/<manifest> --target-dir SCRATCH_DIR/target

started in an empty folder that the tool makes outside the tree for the run
and removes after it: no build takes anything from the folder it is started
in. All the builds share the one target folder.

THE COMPILER IS NAMED BY THE COMMAND, not by the folder a build is started in.
For each crate the tool finds the rust-toolchain.toml that governs it (the one
in the crate's folder, or else the nearest above it in the tree: what rustup
takes for a build started in the crate), reads its channel, and runs the build
with that toolchain named (RUSTUP_TOOLCHAIN), whatever the environment named.
A crate of the table that no such file governs is refused. The tool says first
what it found: the compiler that answers to each channel, the build tool, the
checkout of external/psio and what of the environment a build reads.

A module's bytes depend on the compiler that built it
(gofractally/psibase#2518), and RUSTUP_TOOLCHAIN names one only where rustup
is what starts the compiler. Where the compiler found is not the release the
channel names, a comparing run says so and goes on ("not the same" then shows
it), and a storing run is refused: no module built by another compiler than
the one named is written into the tree.

A CRATE OF THE TABLE MAY HOLD NO SETTINGS FILE OF CARGO in its own folder
(.cargo/config.toml, or .cargo/config): cargo reads that file only when a
build is started there, so what it says would be in the module built from
inside the folder and in no other, and nothing would say so. The tool refuses
such a file by its name before anything is built. The size of a service's
stack is said in its Cargo.toml (`[package.metadata.psibase] stack-size`),
which cargo-psibase reads wherever it is started.

Without --store nothing is written in the tree. Each built module is copied to
SCRATCH_DIR/<name>.wasm and its build's output is kept in
SCRATCH_DIR/<name>.log.

usage: check-stored-modules.py SOURCE_DIR SCRATCH_DIR [--only NAME]... [--store NAME]...
                                                      [--timeout SECONDS]
       check-stored-modules.py SOURCE_DIR --list     the table, and the file that names each
                                                     crate's compiler; nothing built
       check-stored-modules.py --self-test           on a tree made here, with a builder and a
                                                     compiler made here

SCRATCH_DIR is a folder inside the build tree (made if it is not there).
--only NAME:  one row of the table (the stored file's name without ".wasm"); may be given again.
--store NAME: that row is built and, where what is built is not the stored file, written over
              it; one line says what was replaced. May be given again. The rows built are those
              named by --only and --store, or every row if none is named.
--timeout:    the most seconds one build may take (1800 if not given); a build that takes longer
              is stopped and its row is "not built".

Needs: git, cargo and rustc (started by rustup, for the compiler to be the one named),
rust/target/release/cargo-psibase built from this tree (`cargo build --release -p cargo-psibase`
in rust/), and a tester named by CARGO_PSIBASE_PSITEST: a module carries its service's interface
in custom sections, which the build makes by running the schema generator. No network: cargo is
told to fetch nothing (CARGO_NET_OFFLINE) and rustup to install nothing (RUSTUP_AUTO_INSTALL), so
a build that would need a download is "not built".

Exit 0: every row that was built is the same bytes as its stored file (a row stored by --store
        is, from then on).
Exit 1: a row is not the same, or was not built though it can be built here.
Exit 2: wrong use; or the table and the tree do not agree (a stored file without a row, a
        manifest that is not there, a settings file of cargo in a crate, a crate whose compiler
        no file names); or --store where the compiler found is not the one named.
Exit 3: nothing was compared (no cargo-psibase, not a git checkout, or only rows that cannot
        be built here were asked for): a caller shows that as skipped, never as passed.
"""
import contextlib
import hashlib
import io
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

STORED = 'rust/node/psinode-native/tests/data'
BUILDER = 'rust/target/release/cargo-psibase'
# Where the one command leaves a module, in its target folder. The command runs the service's
# schema generator in the tester before it compiles the module, whose custom sections hold what
# the generator printed: where no tester is named (CARGO_PSIBASE_PSITEST) no module is left.
MADE = 'wasm32-wasip1/release'
# The file that names a crate's compiler (rustup's name for it).
TOOLCHAIN_FILE = 'rust-toolchain.toml'

# THE TABLE. One row for each stored module:
#   name       the stored file is STORED/<name>.wasm
#   manifest   the crate's Cargo.toml, from the top of the tree. Its folder holds none of
#              SETTINGS, and a TOOLCHAIN_FILE governs it (`table_errors` refuses otherwise)
#   module     the file the command leaves in <target folder>/MADE
#   variables  what the build needs set besides, as (variable, value). `$NAME` in a value is
#              that variable of the tool's own environment; a row that names one that is not
#              set is not built
TABLE = [
    ('accounts-service', 'packages/system/Accounts/service-rs/Cargo.toml',
     'accounts-service.wasm', []),
    ('asker-rs', 'rust/node/conformance/asker/Cargo.toml',
     'asker-service.wasm', []),
    ('auth-any-service', 'packages/system/AuthAny/service-rs/Cargo.toml',
     'auth-any-service.wasm', []),
    ('auth-delg-service', 'packages/system/AuthDelegate/service-rs/Cargo.toml',
     'auth-delg-service.wasm', []),
    ('auth-dyn-service', 'packages/system/AuthDyn/service/Cargo.toml',
     'auth-dyn.wasm', []),
    ('auth-multi-service', 'packages/system/MultiAuth/service/Cargo.toml',
     'auth-multi.wasm', []),
    ('auth-none-service', 'packages/system/AuthNone/service-rs/Cargo.toml',
     'auth-none-service.wasm', []),
    ('auth-sig-service', 'packages/system/AuthSig/service-rs/Cargo.toml',
     'auth-sig-service.wasm', []),
    ('cpu-limit-service', 'packages/system/CpuLimit/service-rs/Cargo.toml',
     'cpu-limit-service.wasm', []),
    ('db-service', 'packages/system/Db/service-rs/Cargo.toml',
     'db-service.wasm', []),
    ('producers-service', 'packages/system/Producers/service-rs/Cargo.toml',
     'producers-service.wasm', []),
    ('sdkconform-rs', 'rust/node/conformance/sdk/Cargo.toml',
     'sdkconform-service.wasm', []),
    ('setcode-service', 'packages/system/SetCode/service-rs/Cargo.toml',
     'setcode-service.wasm', []),
    ('staged-tx-service', 'packages/system/StagedTx/service/Cargo.toml',
     'staged-tx.wasm', []),
    ('transact-service', 'packages/system/Transact/service-rs/Cargo.toml',
     'transact-service.wasm', []),
    ('verify-384-service', 'packages/system/VerifyP384/service/Cargo.toml',
     'verify-p384.wasm', []),
    # blst is C: its crate compiles it with the C compiler of a wasi-sdk, the one the C++
    # services are built with.
    ('verify-bls-service', 'packages/system/VerifyBls/service-rs/Cargo.toml',
     'verify-bls-service.wasm',
     [('CC_wasm32_wasip1', '$WASI_SDK_PREFIX/bin/clang'),
      ('AR_wasm32_wasip1', '$WASI_SDK_PREFIX/bin/llvm-ar'),
      ('CFLAGS_wasm32_wasip1', '--sysroot=$WASI_SDK_PREFIX/share/wasi-sysroot')]),
    ('verify-k1-service', 'packages/system/VerifyK1/service-rs/Cargo.toml',
     'verify-k1-service.wasm', []),
    ('verify-r1-service', 'packages/system/VerifyR1/service-rs/Cargo.toml',
     'verify-r1-service.wasm', []),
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


def needs_of(variables):
    """The variables of the tool's own environment that a row's values name (`$NAME`)."""
    names = []
    for _, value in variables:
        for name in re.findall(r'\$([A-Z0-9_]+)', value):
            if name not in names:
                names.append(name)
    return names


def governing(top, manifest):
    """The toolchain file that governs a crate, from the top of the tree: the one in the
    crate's folder or, where there is none, the nearest in a folder above it within the tree
    (what rustup takes for a build started in the crate's folder). None: there is none."""
    folder = os.path.dirname(manifest)
    while True:
        file = os.path.join(folder, TOOLCHAIN_FILE)
        if os.path.lexists(os.path.join(top, file)):
            return file
        if not folder:
            return None
        folder = os.path.dirname(folder)


def channel_of(top, file):
    """The channel a toolchain file names; None if it cannot be read or names not exactly one."""
    try:
        with open(os.path.join(top, file), encoding='utf-8') as text:
            named = re.findall(r'^channel\s*=\s*"([^"]+)"\s*$', text.read(), re.M)
    except OSError:
        return None
    return named[0] if len(named) == 1 else None


def table_errors(top):
    """What is wrong between the table and the tree: the stored folder, the manifests, a
    settings file of cargo in a crate's own folder, a crate whose compiler no file names."""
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
    for name, manifest, _, _ in TABLE:
        if not os.path.isfile(os.path.join(top, manifest)):
            errors.append('%s is in the table (for %s) and is not there' % (manifest, name))
    for _, manifest, _, _ in TABLE:
        folder = os.path.dirname(manifest)
        for settings in SETTINGS:
            if os.path.lexists(os.path.join(top, folder, settings)):
                errors.append('%s/%s is there: cargo reads it only when a build is started in '
                              'that folder, so the module would hang on where its build is '
                              'started. Say the size of the stack in the crate\'s Cargo.toml '
                              '(`[package.metadata.psibase] stack-size`) and remove the file'
                              % (folder, settings))
    for _, manifest, _, _ in TABLE:
        folder = os.path.dirname(manifest)
        file = governing(top, manifest)
        if file is None:
            errors.append('%s: no %s is in that folder or in one above it in the tree, so '
                          'nothing names the compiler the crate is built with. Give it one (a '
                          'link to the file that names the services\' compiler keeps the '
                          'channel written once)' % (folder, TOOLCHAIN_FILE))
        elif channel_of(top, file) is None:
            errors.append('%s: %s governs that crate and does not name one channel (a line '
                          '`channel = "..."`), so nothing names the compiler the crate is '
                          'built with' % (folder, file))
    return errors


def naming(channel):
    """The tool's own environment with a channel's compiler named for rustup, and rustup
    told to install nothing."""
    env = dict(os.environ)
    env['RUSTUP_TOOLCHAIN'] = channel
    env['RUSTUP_AUTO_INSTALL'] = '0'
    return env


def compiler(channel, start):
    """What the compiler that answers to a channel says of itself (`rustc -vV` with the
    channel named, asked where the builds are started), or None."""
    return run(['rustc', '-vV'], start, naming(channel))


def release_of(said):
    """The release in what a compiler says of itself, or None."""
    for line in (said or '').splitlines():
        if line.startswith('release: '):
            return line[len('release: '):]
    return None


def toolchain(top, rows, start):
    """Says what this machine builds with. What each channel's compiler said of itself."""
    say('toolchain found:')
    say('  builds started  in %s (an empty folder made for this run)' % start)
    named = {}
    for _, manifest, _, _ in rows:
        file = governing(top, manifest)
        named.setdefault((channel_of(top, file), file), []).append(manifest)
    for (channel, file), manifests in sorted(named.items()):
        say('  compiler named  %s, by %s (for %d of the rows built)'
            % (channel, file, len(manifests)))
    host = None
    found = {}
    for channel in sorted(set(channel for channel, _ in named)):
        said = compiler(channel, start)
        found[channel] = said
        if said is None:
            say('  compiler found  none: rustc did not answer to %s' % channel)
        else:
            fields = dict(line.split(': ', 1) for line in said.splitlines()[1:] if ': ' in line)
            host = fields.get('host', host)
            say('  compiler found  %s, LLVM %s (answers to %s)'
                % (said.splitlines()[0], fields.get('LLVM version', '?'), channel))
        if release_of(said) != channel:
            say('                  WARNING: that is release %s, not the channel named (%s).'
                % (release_of(said) or '(none)', channel))
            say('                  RUSTUP_TOOLCHAIN names a compiler only where rustup starts it;')
            say('                  a "not the same" below may be this other compiler\'s doing')
        say('  cargo found     %s (answers to %s)'
            % (run(['cargo', '-V'], start, naming(channel)) or 'none: cargo did not answer',
               channel))
    say('  system          %s' % (host or '(not known)'))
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
        if variable == 'RUSTUP_TOOLCHAIN' and os.environ.get(variable) not in [None] + list(found):
            say('  RUSTUP_TOOLCHAIN is set: %s; the builds are run with the compiler named above, '
                'not with that one' % os.environ[variable])
        elif variable in os.environ:
            say('  %s is set: %s' % (variable, os.environ[variable]))
        elif variable in ('WASI_SDK_PREFIX', 'CARGO_PSIBASE_PSITEST'):
            say('  %s is not set' % variable)
    say()
    return found


def build(top, row, channel, scratch, start, limit):
    """Builds one row's module by the one command, started in `start` with the compiler of
    `channel` named. The built bytes, or (None, why)."""
    name, manifest, module, variables = row
    target = os.path.join(scratch, 'target')
    product = os.path.join(target, MADE, module)
    env = naming(channel)
    env['CARGO_NET_OFFLINE'] = 'true'
    for variable, value in variables:
        env[variable] = re.sub(r'\$([A-Z0-9_]+)', lambda found: os.environ[found.group(1)], value)
    # (removed first: cargo-psibase keeps a module whose library has not changed, and a
    # module left by an earlier build must not be taken for this one's)
    if os.path.exists(product):
        os.remove(product)
    command = [os.path.join(top, BUILDER), 'build', '--manifest-path',
               os.path.join(top, manifest), '--target-dir', target]
    log = os.path.join(scratch, name + '.log')
    with open(log, 'wb') as out:
        # A session of its own, so that a build that takes too long is stopped whole.
        child = subprocess.Popen(command, cwd=start, env=env, stdout=out,
                                 stderr=subprocess.STDOUT, start_new_session=True)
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


def moved(top, name, manifest):
    """In lines: what the module is built from that has commits since its stored file last
    changed. (A commit to a folder is counted whatever it changed there: a pointer to where to
    look, not a proof that the module's own source moved.)"""
    stored = '%s/%s.wasm' % (STORED, name)
    last = run(['git', '-C', top, 'log', '-1', '--format=%H %h %cs', '--', stored], None)
    if not last:
        return ['(git does not know when the stored file last changed)']
    commit, short, day = last.split()
    where = os.path.join(top, os.path.dirname(manifest))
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
    """SOURCE_DIR as a whole path. Each build is started in another folder, where a path
    given from the place the tool was called at (".") would name nothing."""
    return os.path.realpath(given)


# What stands in for cargo-psibase in the self-test: `build --manifest-path M --target-dir T`.
# It leaves a module named after the crate's package and says where and how it was started;
# for the crate MADE_FAILS names it fails and leaves nothing.
MADE_BUILDER = r'''#!/bin/sh
[ "$1" = build ] && [ "$2" = --manifest-path ] && [ "$4" = --target-dir ] && [ $# = 5 ] || exit 9
crate=$(sed -n 's/^name = "\(.*\)"$/\1/p' "$3")
[ "$MADE_FAILS" = "$crate" ] && exit 1
mkdir -p "$5/wasm32-wasip1/release"
printf '\000asm\001\000\000\000' > "$5/wasm32-wasip1/release/$crate.wasm"
{ pwd; echo "$3"; echo "$5"; echo "$RUSTUP_TOOLCHAIN"
  echo "$CC_wasm32_wasip1"; echo "$AR_wasm32_wasip1"; echo "$CFLAGS_wasm32_wasip1"
  echo "$CARGO_NET_OFFLINE $RUSTUP_AUTO_INSTALL"
} > "$5/$crate.said"
'''
# What stands in for the compiler: it is of the release it is named by, unless MADE_RELEASE
# says another (a machine where naming a compiler does not get that compiler).
MADE_RUSTC = r'''#!/bin/sh
printf 'rustc %s (made here)\nrelease: %s\nhost: made\nLLVM version: 0\n' \
    "$RUSTUP_TOOLCHAIN" "${MADE_RELEASE:-$RUSTUP_TOOLCHAIN}"
'''
MADE_CARGO = '#!/bin/sh\n[ "$1" = -V ] && echo "cargo $RUSTUP_TOOLCHAIN (made here)" || exit 1\n'


# What `told` gives for a run that ended in an error of Python's and no answer of the tool's
# (the tool's own answers are 0 to 3).
NO_ANSWER = 70


def told(arguments):
    """What the tool ends with and says, given these arguments. A run that ends in an error
    of Python's is told as that: NO_ANSWER, and the error in words as the last line."""
    out = io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
        try:
            code = main(['check-stored-modules.py'] + arguments)
        except Exception as error:  # (whatever it is: the self-test says it)
            code = NO_ANSWER
            print('ENDED IN AN ERROR, with no answer: %s: %s' % (type(error).__name__, error))
    return code, out.getvalue().splitlines()


def snapshot(tree):
    """Every file of a tree but git's own: its bytes, or for a link where it points."""
    files = {}
    for folder, names, leaves in os.walk(tree):
        if '.git' in names:
            names.remove('.git')
        for leaf in leaves:
            path = os.path.join(folder, leaf)
            if os.path.islink(path):
                files[path] = os.readlink(path)
            else:
                with open(path, 'rb') as file:
                    files[path] = file.read()
    return files


def self_test_on_a_tree():
    """The tool run on a tree made to the table, with a builder, a compiler and a cargo made
    here. How many faults it found (each is said)."""
    faults = []

    def wrong(text):
        faults.append(text)
        say('self-test: ' + text)

    def asked(arguments):
        """As `told`; a run that ended in an error is a fault, said with what was asked."""
        code, lines = told(arguments)
        if code == NO_ANSWER:
            wrong('asked `%s`, the tool %s'
                  % (' '.join(arguments).replace(root + os.sep, ''), lines[-1]))
        return code, lines

    built = b'\0asm\x01\0\0\0'
    other = built + bytes([11, 3]) + b'old'
    kept = dict(os.environ)
    here = os.getcwd()
    with tempfile.TemporaryDirectory() as made:
        root = os.path.realpath(made)
        tree = os.path.join(root, 'tree')

        def put(path, content, mode=0o644):
            path = os.path.join(root, path)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, 'wb') as file:
                file.write(content if isinstance(content, bytes) else content.encode())
            os.chmod(path, mode)

        # THE TREE. Every stored file is what the builder builds. The compiler is named in
        # three ways: `packages/` has the file; one crate elsewhere has a file of its own,
        # of another channel; the other crate elsewhere is under a LINK to the first file,
        # two folders above it.
        for name in [row[0] for row in TABLE] + [name for name, _ in NOT_BUILT_HERE]:
            put('tree/%s/%s.wasm' % (STORED, name), built)
        for _, manifest, module, _ in TABLE:
            put('tree/' + manifest, '[package]\nname = "%s"\n' % module[:-len('.wasm')])
        put('tree/packages/rust-toolchain.toml', '[toolchain]\nchannel = "made-here"\n')
        link = os.path.join(tree, 'rust/node/rust-toolchain.toml')
        os.symlink('../../packages/rust-toolchain.toml', link)
        asker = os.path.dirname([row[1] for row in TABLE if row[0] == 'asker-rs'][0])
        own = 'tree/%s/rust-toolchain.toml' % asker
        put(own, '[toolchain]\nchannel = "made-there"\n')
        put('tree/' + BUILDER, MADE_BUILDER, 0o755)
        put('bin/rustc', MADE_RUSTC, 0o755)
        put('bin/cargo', MADE_CARGO, 0o755)
        subprocess.run(['git', 'init', '-q', tree], stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL)
        try:
            os.chdir(root)
            os.environ['PATH'] = os.path.join(root, 'bin') + os.pathsep + kept.get('PATH', '')
            for unset in ('CC_wasm32_wasip1', 'AR_wasm32_wasip1', 'CFLAGS_wasm32_wasip1',
                          'MADE_RELEASE', 'MADE_FAILS'):
                os.environ.pop(unset, None)
            os.environ['WASI_SDK_PREFIX'] = '/made/sdk'
            os.environ['RUSTUP_TOOLCHAIN'] = 'named-by-the-environment'

            refused = table_errors(tree)
            if refused:
                wrong('a tree made to the table was refused: %r' % refused)

            # THE COMPILER'S FILE, as `--list` says it for each crate.
            code, lines = asked(['tree', '--list'])
            for name, said in (
                    ('accounts-service', 'made-here (packages/rust-toolchain.toml)'),
                    ('asker-rs', 'made-there (%s/rust-toolchain.toml)' % asker),
                    ('sdkconform-rs', 'made-here (rust/node/rust-toolchain.toml)')):
                at = [n for n, line in enumerate(lines) if line.split() == [name, [
                    row[1] for row in TABLE if row[0] == name][0]]]
                if code != 0 or len(at) != 1 or not lines[at[0] + 1].endswith('compiler ' + said):
                    wrong('--list does not say that the compiler of %s is %s' % (name, said))
            # No file above a crate, and a file that names no channel: refused by the crate.
            os.remove(link)
            refused = table_errors(tree)
            if len(refused) != 1 or not refused[0].startswith('rust/node/conformance/sdk: no '):
                wrong('a crate no rust-toolchain.toml governs was not refused by its name: %r'
                      % refused)
            os.symlink('../../packages/rust-toolchain.toml', link)
            put(own, '[toolchain]\n')
            refused = table_errors(tree)
            if len(refused) != 1 or not refused[0].startswith(asker + ': '):
                wrong('a crate whose rust-toolchain.toml names no channel was not refused by its '
                      'name: %r' % refused)
            put(own, '[toolchain]\nchannel = "made-there"\n')

            # A settings file of cargo in a crate's own folder: refused, by the file's name.
            folder = os.path.dirname(TABLE[0][1])
            for settings in ('.cargo/config.toml', '.cargo/config'):
                named = '%s/%s' % (folder, settings)
                put('tree/' + named, '[target.wasm32-wasip1]\n'
                    'rustflags = ["-C", "link-arg=-zstack-size=16384"]\n')
                refused = table_errors(tree)
                os.remove(os.path.join(tree, named))
                if len(refused) != 1 or refused[0].split(' ', 1)[0] != named:
                    wrong('%s was not refused by its name: %r' % (named, refused))
            os.rmdir(os.path.join(tree, folder, '.cargo'))
            # A row whose manifest is not there: refused, by the manifest's name.
            gone = os.path.join(tree, TABLE[0][1])
            os.rename(gone, gone + '.away')
            refused = table_errors(tree)
            os.rename(gone + '.away', gone)
            if len(refused) != 1 or refused[0].split(' ', 1)[0] != TABLE[0][1]:
                wrong('a manifest that is not there was not refused by its name: %r' % refused)

            # THREE ROWS ARE BUILT, with SOURCE_DIR given three ways from a folder that is not
            # the tree's top. Each build is started in a folder of its own outside the tree
            # (gone afterwards), by the one command, with the compiler its file names and not
            # the environment's, the row's own variables set, and cargo and rustup told to
            # fetch and install nothing.
            for way, given in enumerate(('tree', os.path.join('.', 'tree'), tree)):
                scratch = 'scratch-%d' % way
                code, lines = asked([given, scratch, '--only', 'accounts-service',
                                    '--only', 'asker-rs', '--only', 'verify-bls-service'])
                if code != 0 or not any('3 the same, 0 not the same' in line for line in lines):
                    wrong('three rows were not built and found the same with SOURCE_DIR given '
                          'as "%s": ended %d, said %r' % (given, code, lines[-2:]))
                    continue
                if not any('named-by-the-environment' in line and 'not with that one' in line
                           for line in lines):
                    wrong('nothing says that the environment\'s RUSTUP_TOOLCHAIN is not what '
                          'the builds are run with')
                for channel in ('made-here', 'made-there'):
                    for program in ('rustc', 'cargo'):
                        if not any('%s found' % ('compiler' if program == 'rustc' else program)
                                   in line and '%s %s (made here)' % (program, channel) in line
                                   for line in lines):
                            wrong('nothing says what the %s that answers to %s is'
                                  % (program, channel))
                target = os.path.join(root, scratch, 'target')
                for name, channel, variables in (
                        ('accounts-service', 'made-here', ['', '', '']),
                        ('asker-rs', 'made-there', ['', '', '']),
                        ('verify-bls-service', 'made-here',
                         ['/made/sdk/bin/clang', '/made/sdk/bin/llvm-ar',
                          '--sysroot=/made/sdk/share/wasi-sysroot'])):
                    manifest, module = [row[1:3] for row in TABLE if row[0] == name][0]
                    try:
                        with open(os.path.join(target, module[:-len('.wasm')] + '.said')) as file:
                            said = file.read().splitlines()
                    except OSError:
                        said = []
                    if len(said) != 8:
                        wrong('%s was not built by the one command (SOURCE_DIR "%s")'
                              % (name, given))
                        continue
                    if said[0] == root or said[0].startswith(tree) or os.path.exists(said[0]):
                        wrong('%s was started in %s: not in a folder of its own outside the '
                              'tree that is gone afterwards' % (name, said[0]))
                    if said[1:3] != [os.path.join(tree, manifest), target]:
                        wrong('%s was built from %s into %s' % (name, said[1], said[2]))
                    if said[3] != channel:
                        wrong('%s was built with the compiler named "%s", not "%s" as its file '
                              'says' % (name, said[3], channel))
                    if said[4:7] != variables:
                        wrong('%s was built with the variables %r' % (name, said[4:7]))
                    if said[7] != 'true 0':
                        wrong('%s was built with CARGO_NET_OFFLINE and RUSTUP_AUTO_INSTALL as '
                              '"%s", not "true 0"' % (name, said[7]))

            # A build that fails leaves no module: the one an earlier build left in the same
            # target folder is not taken for it.
            os.environ['MADE_FAILS'] = 'accounts-service'
            code, lines = asked([tree, 'scratch-0', '--only', 'accounts-service'])
            del os.environ['MADE_FAILS']
            if code != 1 or not any(line.startswith('accounts-service') and 'NOT BUILT' in line
                                    for line in lines):
                wrong('a build that failed was not "not built" where an earlier build had left '
                      'its module: ended %d' % code)

            # A row whose variables name one that is not set is not built.
            del os.environ['WASI_SDK_PREFIX']
            code, lines = asked([tree, 'scratch-unset', '--only', 'verify-bls-service'])
            if code != 3 or not any(line.startswith('verify-bls-service') and 'NOT CHECKED' in line
                                    and 'WASI_SDK_PREFIX' in line for line in lines):
                wrong('a row that needs WASI_SDK_PREFIX was not left out where it is not set: '
                      'ended %d' % code)

            # A STORED FILE THAT IS NOT WHAT IS BUILT. Comparing writes nothing in the tree.
            stored = os.path.join(tree, STORED, 'db-service.wasm')
            put('tree/%s/db-service.wasm' % STORED, other)
            before = snapshot(tree)
            code, lines = asked([tree, 'scratch-other', '--only', 'db-service'])
            if code != 1 or not any(line.startswith('db-service') and 'NOT THE SAME' in line
                                    for line in lines):
                wrong('a stored file that is not what is built was not found: ended %d' % code)
            if snapshot(tree) != before:
                wrong('a run without --store wrote in the tree')

            # THE COMPILER FOUND IS NOT THE ONE NAMED: a comparing run says so and goes on; a
            # storing run is refused before anything is built, and writes nothing.
            os.environ['MADE_RELEASE'] = 'another'
            code, lines = asked([tree, 'scratch-warned', '--only', 'db-service'])
            if code != 1 or not any('WARNING' in line and 'another' in line and 'made-here' in line
                                    for line in lines):
                wrong('a comparing run does not warn that the compiler found (another) is not '
                      'the one named (made-here): ended %d' % code)
            code, lines = asked([tree, 'scratch-refused', '--store', 'db-service'])
            if code != 2 or not any('--store db-service' in line and 'another' in line
                                    and 'made-here' in line for line in lines):
                wrong('--store was not refused, in words that name both, where the compiler '
                      'found (another) is not the one named (made-here): ended %d' % code)
            if snapshot(tree) != before or os.path.exists(os.path.join(root, 'scratch-refused',
                                                                       'target')):
                wrong('the refused --store built or wrote something')
            del os.environ['MADE_RELEASE']

            # --store: the rebuilt module is written over the stored file, nothing else is
            # written in the tree, and one line says what was replaced.
            code, lines = asked([tree, 'scratch-stored', '--store', 'db-service'])
            about = [line for line in lines if line.startswith('db-service')]
            words = ['STORED', 'was %d bytes sha256 %s' % (len(other), sum_of(other)),
                     'now %d bytes sha256 %s' % (len(built), sum_of(built))]
            if code != 0 or len(about) != 1 or any(word not in about[0] for word in words):
                wrong('--store did not end 0 with one line of what it replaced (%r): ended %d, '
                      'said %r' % (words, code, about))
            before[stored] = built
            if snapshot(tree) != before:
                wrong('--store did not write the rebuilt module over the stored file and '
                      'nothing else')
            code, lines = asked([tree, 'scratch-cpp', '--store', NOT_BUILT_HERE[0][0]])
            if code != 2:
                wrong('--store of a module this tool does not build ended %d, not 2' % code)
        finally:
            os.chdir(here)
            os.environ.clear()
            os.environ.update(kept)
    return len(faults)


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
    # A RUN THAT ENDS IN AN ERROR OF PYTHON'S, with no answer of the tool's, is told as that
    # and in words. A rule taken out of the tool then shows as a line of this self-test, each
    # case saying what it found, and not as a traceback that names no rule.
    def no_answer(argv):
        return {}['no-such-row']

    tool = globals()['main']
    globals()['main'] = no_answer
    try:
        code, lines = told(['SOURCE_DIR', 'SCRATCH_DIR'])
    except KeyError:
        code, lines = None, []
    finally:
        globals()['main'] = tool
    if code != 70 or not lines or 'KeyError' not in lines[-1] or 'no-such-row' not in lines[-1]:
        failed += 1
        say('self-test: a run that ended in an error of Python\'s was not told as that, in '
            'words: ended %r, said %r' % (code, lines[-1:]))
    failed += self_test_on_a_tree()
    if failed:
        return 1
    say('check-stored-modules: self-test passed (%d differences worded; on a tree made here: '
        'the file that names each crate\'s compiler found three ways and its two refusals, a '
        'settings file of cargo refused under two names, three rows built by the one command '
        'with SOURCE_DIR given three ways, a failed build not taken for an earlier one, a row '
        'left out for a variable not set, a manifest that is not there refused, nothing '
        'written without --store, the warning and the refusal where the compiler found is not '
        'the one named, --store; and a run that ends in an error told in words)' % len(cases))
    return 0


def compare(top, scratch, shown, chosen, store, limit, start):
    """Builds the rows, says of each whether its stored file is what was built, and writes
    the rows of `store` over their stored files. What the tool ends with."""
    rows = [row for row in TABLE if not chosen or row[0] in chosen]
    say('check-stored-modules: THE ANSWER IS OF THE TOOLCHAIN FOUND HERE, named below. "Not the same"')
    say('says the stored file is not what this toolchain builds from this tree.')
    say('tree: %s' % (run(['git', '-C', top, 'log', '-1', '--format=%H'], None) or '(not known)'))
    if run(['git', '-C', top, 'status', '--porcelain', '--untracked-files=no'], None):
        say('      with changes that are not committed')
    found = toolchain(top, rows, start)
    named = {}
    for name, manifest, _, _ in rows:
        file = governing(top, manifest)
        named[name] = (channel_of(top, file), file)
    for name in store:
        channel, file = named[name]
        release = release_of(found[channel])
        if release != channel:
            say('check-stored-modules: --store %s: the compiler found is %s, and the one named '
                'for that crate is %s (%s). No module built by another compiler than the one '
                'named is written into the tree. Nothing was built'
                % (name, 'release %s' % release if release else 'none (rustc did not answer)',
                   channel, file))
            return 2

    same = 0
    other = 0
    unbuilt = 0
    skipped = 0
    written = 0
    for row in rows:
        name, manifest, _, variables = row
        place = os.path.join(top, STORED, name + '.wasm')
        with open(place, 'rb') as file:
            stored = file.read()
        unmet = [need for need in needs_of(variables) if not os.environ.get(need)]
        if unmet:
            skipped += 1
            say('%-20s NOT CHECKED: %s is not set, and its build needs it'
                % (name, ', '.join(unmet)))
            continue
        began = time.time()
        built, why = build(top, row, named[name][0], scratch, start, limit)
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
        if name in store:
            with open(place, 'wb') as file:
                file.write(built)
            written += 1
            say('%-20s STORED         was %d bytes sha256 %s; now %d bytes sha256 %s  (%s)'
                % (name, len(stored), sum_of(stored), len(built), sum_of(built), took))
            continue
        other += 1
        say('%-20s NOT THE SAME   (%s)' % (name, took))
        say('    stored  %7d bytes  sha256 %s' % (len(stored), sum_of(stored)))
        say('    built   %7d bytes  sha256 %s' % (len(built), sum_of(built)))
        for line in difference(stored, built):
            say('    %s' % line)
        for line in moved(top, name, manifest):
            say('    %s' % line)
    for name, how in NOT_BUILT_HERE:
        if not chosen or name in chosen:
            skipped += 1
            say('%-20s NOT CHECKED: this tool does not build it' % name)
            for line in how:
                say('    %s' % line)
    say()
    say('check-stored-modules: %d the same, %d not the same, %d not built, %d not checked'
        % (same, other, unbuilt, skipped))
    if store:
        say('check-stored-modules: %d written over the stored file' % written)
    say('(the built modules and the builds\' output are in %s)' % shown)
    if other or unbuilt:
        return 1
    if not same and not written:
        say('nothing was compared')
        return 3
    return 0


def main(argv):
    if argv[1:] == ['--self-test']:
        return self_test()
    only = []
    store = []
    limit = 1800
    listing = False
    plain = []
    args = argv[1:]
    while args:
        arg = args.pop(0)
        if arg == '--only' and args:
            only.append(args.pop(0))
        elif arg == '--store' and args:
            store.append(args.pop(0))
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
    for name in only + store:
        if name not in names:
            say('check-stored-modules: no row "%s" in the table. The rows: %s'
                % (name, ', '.join(names)))
            return 2
    for name in store:
        if name in [left for left, _ in NOT_BUILT_HERE]:
            say('check-stored-modules: --store %s: this tool does not build that module, so it '
                'does not store it' % name)
            return 2
    errors = table_errors(top)
    for error in errors:
        say('check-stored-modules: %s' % error)
    if errors:
        return 2
    if listing:
        say('stored in %s, each built by `<top>/%s build --manifest-path <top>/<manifest> '
            '--target-dir SCRATCH_DIR/target`:' % (STORED, BUILDER))
        for name, manifest, module, variables in TABLE:
            file = governing(top, manifest)
            say('  %-20s %s' % (name, manifest))
            say('  %-20s   leaves %s; compiler %s (%s)' % ('', module, channel_of(top, file), file))
            for variable, value in variables:
                say('  %-20s   with %s=%s' % ('', variable, value))
        for name, how in NOT_BUILT_HERE:
            say('  %-20s not built by this tool' % name)
            for line in how:
                say('  %-20s   %s' % ('', line))
        say('check-stored-modules: the table agrees with the tree (%d rows)' % len(TABLE))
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
    with tempfile.TemporaryDirectory(prefix='check-stored-modules-') as made:
        return compare(top, scratch, plain[1], only + store, store, limit,
                       os.path.realpath(made))


if __name__ == '__main__':
    sys.exit(main(sys.argv))

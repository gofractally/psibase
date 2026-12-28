#!/usr/bin/env python3
"""The Rust builds of the system services share one target folder.

A system service whose Rust build the chain runs is built by
`cargo-psibase build` from a crate that is a workspace of its own, with a
lock file of its own (root CMakeLists.txt, cargo_psibase_service). Nearly
everything one of them compiles, about 240 crates, the next one compiles
too. With a target folder each, every one of them built all of it again;
in one folder the second builds its own crate and what only it uses
(gofractally/psibase#3523). cargo keeps the builds of one folder apart by
what each is made from, so two crates whose lock files name different
versions of a dependency both have theirs.

This reads the build.ninja of a configured build. Nothing is built and
ninja is not asked. It fails, naming each one, when

 1. no command of the build runs `cargo-psibase build` (nothing was
    checked then, and that is no pass);
 2. two of those commands name different target folders;
 3. one of them is in no pool, they are not all in one pool, or that pool
    lets more than one run at a time. cargo lets one build at a time into
    a target folder: without the pool each of the others would hold one
    of ninja's places while it waits;
 4. another command of the build names that folder as its `--target-dir`:
    it would run beside them, outside the pool;
 5. one does not remove its module first, or removes another file than
    the module it writes (cargo-psibase keeps a module whose library has
    not changed);
 6. one does not check its lock file first (`cargo metadata --locked` of
    the same manifest), or its crate has no Cargo.lock beside the
    manifest;
 7. one is not started in its crate's folder (the folder decides the
    compiler: packages/rust-toolchain.toml);
 8. what one writes is not `<crate>.wasm` and `<crate>.schema.json` (and
    `.ui-events.json`, `.query.graphql` where it names them) in
    `<folder>/wasm32-wasip1/release`, for the name its manifest gives the
    crate: in one folder the name is all that keeps two crates' files
    apart;
 9. one is not given the C compiler of the wasi-sdk by all three
    variables, or they do not name the same SDK for all; or one does not
    take RUSTFLAGS and CARGO_ENCODED_RUSTFLAGS out of its environment.

What it cannot see: a command that names its target folder in a file of
parameters and not in its own words (the packages that
`cargo-psibase package` builds are such: cargo-psibase-package.cmake).

usage: check-rust-services.py BUILD_DIR
       check-rust-services.py --self-test    the rules, on text made here

Exit 1: a finding, or BUILD_DIR holds no build.ninja.

Python's standard library only.
"""
import os
import re
import shlex
import sys

TOOL = 'cargo-psibase'
MADE = os.path.join('wasm32-wasip1', 'release')
KINDS = ('.wasm', '.schema.json', '.ui-events.json', '.query.graphql')
NEEDED = ('.wasm', '.schema.json')
C_COMPILER = ('CC_wasm32_wasip1', 'AR_wasm32_wasip1', 'CFLAGS_wasm32_wasip1')
UNSET = ('--unset=RUSTFLAGS', '--unset=CARGO_ENCODED_RUSTFLAGS')
NAME = re.compile(r'^\s*name\s*=\s*"([^"]+)"')


def words(line):
    """The words of a line of a build.ninja; `:` and `|` that are not part of a path are
    words of their own. `$ ` is a blank in a path, `$:` a colon, `$$` a dollar."""
    found, word, at = [], '', 0
    while at < len(line):
        char = line[at]
        if char == '$' and at + 1 < len(line) and line[at + 1] in ' :$':
            word += line[at + 1]
            at += 2
            continue
        if char in ' :':
            if word:
                found.append(word)
            if char == ':':
                found.append(':')
            word = ''
        else:
            word += char
        at += 1
    if word:
        found.append(word)
    return found


def statements(text):
    """The build statements of a build.ninja as CMake writes one: for each, its outputs (those
    named before a `|`), its rule and its variables. And the depth of each pool."""
    found, pools, into = [], {}, None
    for line in text.splitlines():
        if line.startswith('build '):
            parts = words(line[len('build '):])
            head = parts[:parts.index(':')] if ':' in parts else parts
            outputs = head[:head.index('|')] if '|' in head else head
            rule = parts[parts.index(':') + 1] if ':' in parts[:-1] else ''
            into = {}
            found.append((outputs, rule, into))
        elif line.startswith('pool '):
            into = {}
            pools[line[len('pool '):].strip()] = into
        elif line.startswith('  ') and into is not None and ' = ' in line:
            name, value = line.strip().split(' = ', 1)
            into[name] = value
        elif line.strip():
            into = None
    return found, {name: pool.get('depth') for name, pool in pools.items()}


def parts_of(command):
    """A command line of a build.ninja as the commands it runs one after another, in words."""
    found = []
    for part in command.replace('$$', '$').split(' && '):
        try:
            found.append(shlex.split(part))
        except ValueError:
            found.append(part.split())
    return found


def option(part, name):
    """The word after an option, or None."""
    return part[part.index(name) + 1] if name in part[:-1] else None


def the_build(parts):
    """Which of a command's parts runs `cargo-psibase build`, or None."""
    for at, part in enumerate(parts):
        for word, after in zip(part, part[1:]):
            if os.path.basename(word) == TOOL and after == 'build':
                return at
    return None


def crate_name(manifest, read):
    """The name a manifest gives its crate, or None."""
    text = read(manifest)
    section = None
    for line in (text or '').splitlines():
        if line.strip().startswith('['):
            section = line.strip()
        elif section == '[package]' and NAME.match(line):
            return NAME.match(line).group(1)
    return None


def read_file(path):
    try:
        with open(path) as file:
            return file.read()
    except OSError:
        return None


def findings(build, text, rules='', read=read_file):
    """Every finding, as text, and what was found when there is none.

    build: the build folder, absolute. text, rules: its build.ninja and the file of rules
    that one includes (CMakeFiles/rules.ninja: CMake writes the pools there). read: gives
    the text of a file of the tree, or None.
    """
    made, pools = statements(text + '\n' + rules)
    services, others = [], []
    for outputs, rule, variables in made:
        parts = parts_of(variables.get('COMMAND', ''))
        at = the_build(parts)
        if at is None:
            others.append((outputs, parts))
        else:
            services.append((outputs, variables, parts, at))
    if not services:
        return [f'no command of the build runs `{TOOL} build`: nothing was checked'], ''

    found = []
    folders, pooled, sdks, crates = {}, {}, {}, []
    for outputs, variables, parts, at in services:
        run = parts[at]
        manifest, folder = option(run, '--manifest-path'), option(run, '--target-dir')
        crate = crate_name(manifest, read) if manifest else None
        called = crate or (outputs[0] if outputs else '?')
        crates.append(called)
        if not manifest or not folder or crate is None:
            found.append(f'{called}: the command names no manifest that gives a crate a name, '
                         'or no target folder')
            continue
        folders.setdefault(folder, []).append(called)
        pooled.setdefault(variables.get('pool'), []).append(called)
        where = os.path.dirname(manifest)

        # 7. started in the crate's folder
        if parts[0] != ['cd', where]:
            found.append(f"{called}: the command is not started in its crate's folder {where}")
        # 6. the lock file is checked first, and is there
        checked = [part for part in parts[:at] if part[:2] == ['cargo', 'metadata']
                   and '--locked' in part and option(part, '--manifest-path') == manifest]
        if not checked:
            found.append(f'{called}: no `cargo metadata --locked` of its manifest runs before '
                         'the build')
        if read(os.path.join(where, 'Cargo.lock')) is None:
            found.append(f'{called}: the crate has no Cargo.lock beside its manifest')
        # 5. the module is removed first
        module = os.path.join(folder, MADE, crate + '.wasm')
        removed = [part[part.index('rm') + 1:] for part in parts[:at]
                   if 'rm' in part and '-E' in part]
        if [module] not in [[word for word in part if not word.startswith('-')]
                            for part in removed]:
            found.append(f'{called}: the module {module} is not removed before the build')
        # 8. what it writes is named for its crate
        expected = {os.path.join(folder, MADE, crate + kind): kind for kind in KINDS}
        written = {os.path.normpath(os.path.join(build, output)) for output in outputs}
        for output in sorted(written - set(expected)):
            found.append(f'{called}: writes {output}, which is not one of the files of the '
                         f'crate {crate} in {os.path.join(folder, MADE)}')
        for kind in NEEDED:
            if os.path.join(folder, MADE, crate + kind) not in written:
                found.append(f'{called}: does not name {crate}{kind} as what it writes')
        # 9. the C compiler and the flags
        given = dict(word.split('=', 1) for word in run if word.split('=', 1)[0] in C_COMPILER)
        if set(given) != set(C_COMPILER):
            missing = ' '.join(name for name in C_COMPILER if name not in given)
            found.append(f'{called}: is not given the C compiler of the wasi-sdk: {missing} '
                         'is not set')
        else:
            sdks.setdefault(tuple(given[name] for name in C_COMPILER), []).append(called)
        for word in UNSET:
            if word not in run:
                found.append(f'{called}: the command does not have {word}')

    # 2. one target folder
    if len(folders) > 1:
        found.append(f'the {len(services)} builds name {len(folders)} target folders, not one: '
                     + '; '.join(f"{folder} ({' '.join(names)})"
                                 for folder, names in sorted(folders.items())))
    # 3. one pool, of depth 1
    for name in pooled.get(None, []):
        found.append(f'{name}: the build is in no pool')
    named = sorted(pool for pool in pooled if pool is not None)
    if len(named) > 1:
        found.append('the builds are in more than one pool: ' + ' '.join(named))
    for pool in named:
        if pools.get(pool) != '1':
            found.append(f'the pool {pool} lets {pools.get(pool) or "any number of"} builds run '
                         'at a time, not one')
    # 4. nothing else builds into the folder
    for outputs, parts in others:
        for part in parts:
            if option(part, '--target-dir') in folders:
                found.append(f"another command names the services' target folder: the one "
                             f"that writes {outputs[0] if outputs else '?'}")
    if len(sdks) > 1:
        found.append('the builds are not given the same wasi-sdk: '
                     + '; '.join(f"{sdk[0]} ({' '.join(names)})"
                                 for sdk, names in sorted(sdks.items())))
    summary = (f"{len(services)} services ({' '.join(sorted(crates))}) are built into one "
               f"target folder, {' '.join(folders)}, one at a time (the pool "
               f"{' '.join(named)})")
    return found, summary


def check(build):
    build = os.path.realpath(build)
    text = read_file(os.path.join(build, 'build.ninja'))
    if text is None:
        print(f'check-rust-services: {build} holds no build.ninja (configure first, with '
              'ninja): nothing was checked')
        return 1
    found, summary = findings(build, text,
                              read_file(os.path.join(build, 'CMakeFiles', 'rules.ninja')) or '')
    for line in found:
        print(line)
    if found:
        print(f'check-rust-services: {len(found)} findings. The services are built by '
              'cargo_psibase_service (root CMakeLists.txt).')
        return 1
    print(f'check-rust-services: {summary}')
    return 0


def self_test():
    build, sdk = '/b', '/sdk'
    tree = {}

    def crate(folder, name):
        # (a table with a name of its own stands before the package's)
        tree[f'/s/{folder}/Cargo.toml'] = (
            f'# a crate\n[lib]\nname = "not_this_one"\n\n[package]\nname = "{name}"\n'
            'version = "1.0.0"\n\n[dependencies]\nname = "nor this one"\n')
        tree[f'/s/{folder}/Cargo.lock'] = 'version = 4\n'

    crate('one', 'one-service')
    crate('two', 'two-service')
    crate('q', 'r-two')

    def command(folder, name, target='/b/services/target', where=None, checked=True,
                removed=None, c=C_COMPILER, unset=UNSET, sdk=sdk, sub='build'):
        manifest = f'/s/{folder}/Cargo.toml'
        module = removed or f'{target}/wasm32-wasip1/release/{name}.wasm'
        parts = [f'cd {where or "/s/" + folder}']
        if checked:
            parts.append('cargo metadata --locked --format-version 1 --manifest-path '
                         f'{manifest} > /dev/null')
        if removed != '':
            parts.append(f'/usr/bin/cmake -E rm -f {module}')
        values = {'CC_wasm32_wasip1': f'{sdk}/bin/clang', 'AR_wasm32_wasip1': f'{sdk}/bin/llvm-ar',
                  'CFLAGS_wasm32_wasip1': f'--sysroot={sdk}/share/wasi-sysroot'}
        parts.append(' '.join(['/usr/bin/cmake -E env', *unset,
                               *[f'{name}={values[name]}' for name in c],
                               f'/b/rust/release/cargo-psibase {sub} --manifest-path {manifest} '
                               f'--target-dir {target} --psitest /b/psitest-rs']))
        return ' && '.join(parts)

    def statement(name, command, kinds=NEEDED, pool='services', at='services/target'):
        outputs = ' '.join(f'{at}/wasm32-wasip1/release/{name}{kind}' for kind in kinds)
        return (f'build {outputs} | ${{cmake_ninja_workdir}}{outputs}: CUSTOM_COMMAND '
                f'/s/x.rs rust/release/cargo-psibase || cargo-psibase\n  COMMAND = {command}\n'
                f'  DESC = Building {name}\n' + (f'  pool = {pool}\n' if pool else '')
                + '  restat = 1\n\n')

    other = ('build share/Accounts.psi: CUSTOM_COMMAND Accounts.wasm\n'
             '  COMMAND = cd /b && /b/rust/release/cargo-psibase package --target-dir '
             '/b/packages/system/target\n  restat = 1\n\n'
             'build all: phony share/Accounts.psi\n\n')
    rules = 'rule CUSTOM_COMMAND\n  command = $COMMAND\n\npool services\n  depth = 1\n\n'
    one = statement('one-service', command('one', 'one-service'))
    two = statement('two-service', command('two', 'two-service'))
    query = statement('r-two', command('q', 'r-two'), kinds=KINDS)

    def run(text, rules=rules, tree=tree):
        return findings(build, '# made here\n\n' + text + other, rules, tree.get)[0]

    def own(name, folder):
        return statement(name, command(folder, name, target=f'/b/{folder}/target'),
                         at=f'{folder}/target')

    cases = [
        ('three services in one folder, one at a time', run(one + two + query), 0, ''),
        ('no service build at all', run(''), 1, 'nothing was checked'),
        ('a `cargo-psibase package` is not taken for one', run(statement(
            'one-service', command('one', 'one-service', sub='package'))), 1,
         'nothing was checked'),
        ('a target folder each', run(own('one-service', 'one') + own('two-service', 'two')), 1,
         'name 2 target folders, not one: /b/one/target (one-service); /b/two/target (two-'),
        ('one of three has a folder of its own', run(one + two + statement(
            'r-two', command('q', 'r-two', target='/b/q/target'), kinds=KINDS, at='q/target')),
         1, 'name 2 target folders'),
        ('one is in no pool', run(one + statement('two-service', command('two', 'two-service'),
                                                  pool=None)), 1,
         'two-service: the build is in no pool'),
        ('two pools', run(one + statement('two-service', command('two', 'two-service'),
                                          pool='others'),
                          rules + 'pool others\n  depth = 1\n'), 1,
         'in more than one pool: others services'),
        ('the pool lets two run', run(one + two, rules.replace('depth = 1', 'depth = 2')), 1,
         'the pool services lets 2 builds run at a time'),
        ('the pool is not declared', run(one + two, 'rule CUSTOM_COMMAND\n'), 1,
         'lets any number of builds run'),
        ('another command builds into the folder', run(
            one + two + 'build x.stamp: CUSTOM_COMMAND\n  COMMAND = cd /s && cargo build -r '
            '--target-dir /b/services/target\n\n'), 1,
         "another command names the services' target folder: the one that writes x.stamp"),
        ('the module is not removed', run(one + statement(
            'two-service', command('two', 'two-service', removed=''))), 1,
         'two-service.wasm is not removed before the build'),
        ("another crate's module is removed", run(one + statement('two-service', command(
            'two', 'two-service',
            removed='/b/services/target/wasm32-wasip1/release/one-service.wasm'))), 1,
         'two-service.wasm is not removed before the build'),
        ('the lock file is not checked', run(one + statement(
            'two-service', command('two', 'two-service', checked=False))), 1,
         'two-service: no `cargo metadata --locked` of its manifest'),
        ("another crate's lock file is checked", run(one + statement(
            'two-service', command('two', 'two-service').replace(
                'metadata --locked --format-version 1 --manifest-path /s/two',
                'metadata --locked --format-version 1 --manifest-path /s/one'))), 1,
         'two-service: no `cargo metadata --locked` of its manifest'),
        ('a crate without a lock file', findings(
            build, one + two, rules,
            {path: text for path, text in tree.items() if path != '/s/two/Cargo.lock'}.get)[0],
         1, 'two-service: the crate has no Cargo.lock'),
        ('started in another folder', run(one + statement(
            'two-service', command('two', 'two-service', where='/b'))), 1,
         "two-service: the command is not started in its crate's folder /s/two"),
        ('the module is named for another crate', run(one + statement(
            'two-services', command('two', 'two-service'))), 4, 'does not name two-service.wasm'),
        ('a file outside the folder is written', run(one + statement(
            'two-service', command('two', 'two-service'), at='elsewhere/target')), 4,
         'writes /b/elsewhere/target/wasm32-wasip1/release/two-service.wasm'),
        ('the schema is not named', run(one + statement(
            'two-service', command('two', 'two-service'), kinds=('.wasm',))), 1,
         'does not name two-service.schema.json'),
        ('no archiver for C', run(one + statement('two-service', command(
            'two', 'two-service', c=('CC_wasm32_wasip1', 'CFLAGS_wasm32_wasip1')))), 1,
         'two-service: is not given the C compiler of the wasi-sdk: AR_wasm32_wasip1'),
        ('another SDK for one', run(one + statement('two-service', command(
            'two', 'two-service', sdk='/other'))), 1, 'not given the same wasi-sdk'),
        ('RUSTFLAGS stays in the environment', run(one + statement('two-service', command(
            'two', 'two-service', unset=UNSET[1:]))), 1,
         'two-service: the command does not have --unset=RUSTFLAGS'),
        ('a manifest that names no crate', findings(
            build, one + two, rules,
            {**tree, '/s/two/Cargo.toml': '[workspace]\nmembers = []\n'}.get)[0], 1,
         'names no manifest that gives a crate a name'),
    ]
    read = [(words('a$ b c$:d | e: RULE f || g'), ['a b', 'c:d', '|', 'e', ':', 'RULE', 'f', '||',
                                                   'g']),
            (parts_of("cd '/s/a b' && x $$HOME"), [['cd', '/s/a b'], ['x', '$HOME']]),
            (crate_name('/s/q/Cargo.toml', tree.get), 'r-two')]
    cases.append(('a line of ninja, a command and a manifest are read',
                  [repr(got) for got, wanted in read if got != wanted], 0, ''))
    failed = 0
    for title, found, count, text in cases:
        ok = len(found) == count and (not text or any(text in line for line in found))
        failed += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {title}" + ('' if ok else f': {found}'))
    print(f'{len(cases) - failed} of {len(cases)} cases passed')
    return 1 if failed else 0


def main(arguments):
    if arguments == ['--self-test']:
        return self_test()
    if len(arguments) != 1 or arguments[0].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    return check(arguments[0])


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))

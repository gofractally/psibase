#!/usr/bin/env python3
"""The Rust builds of the services, and the target folders they share.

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

THE PACKAGES. A package `cargo-psibase package` builds
(cargo_psibase_package, libraries/psibase/sdk/pack_service.cmake) is built
into the target folder of its workspace, and many are built into one. cargo
lets one build at a time into a folder; ninja, told nothing, starts every
one of them at once, and each then holds one of ninja's places while it
waits for cargo's lock: steps that could run have no place. So the
packaging steps of one folder are in a pool of their own, which lets one
run at a time. It fails as well when

10. a packaging step's target folder cannot be read (TARGET_DIR in the
    file of parameters its command names), or no command of the build is
    a packaging step (nothing was checked then);
11. the packaging steps of one folder are in no pool, are not all in one
    pool, or that pool lets more than one run at a time;
12. such a pool takes in a step that does not build into the folder (two
    folders in one pool would wait for each other for nothing);
13. two other steps that build into such a folder, naming it in their own
    command, can run at once: neither waits for the other and they are
    not both in a pool that lets one run. (The client plugins' steps are
    such. They are ExternalProject steps, which can be given no pool but
    the console, and are put one after another.)

THE PACKAGER FIRST. cargo-psibase itself is built by `cargo build --bin
cargo-psibase` into a folder other steps build into as well (the host's
tools and the modules of rust/: md2man, reserved-names, psibase ...).
Every packaging step and every service's build waits for cargo-psibase,
and the step that takes cargo's lock on that folder first is built first.
So it fails as well when

14. another step that builds into the folder cargo-psibase is built into
    does not wait for that build. (A build that is given a cargo-psibase
    has no such step, and this rule nothing to hold.)

ONCE A MACHINE. With -DPSIBASE_CARGO_BUILD_DIR=<directory>
(cmake/CargoBuildDir.cmake) cargo keeps what the services' builds compile
in <directory>/rust-services, for every build folder of the machine, and
only what a build leaves, the modules and their documents, in the target
folder of the build folder. So it fails as well when

15. the build folder's CMakeCache.txt names such a directory and a
    service's build is not given it (CARGO_BUILD_BUILD_DIR, in the
    environment of its `cargo-psibase build`) or is given another one: it
    compiles everything again, for itself; or one is given a build
    directory and the cache names none; or the directory is the services'
    target folder (what a build leaves there, a build from another
    checkout writes over); or another command of the build names it, as
    its build directory or its target folder (it would run beside the
    services' builds, outside their pool).

What it cannot see: one packaging step of a folder can still wait,
holding a place, for a step of rule 13 that builds into the same folder
outside the pool; what a test entry builds when ctest runs it
(rs-build-*-tests) is in no build.ninja; and a build directory that a
command is given another way than in its own line (the environment ninja
is started in, a settings file of cargo).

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
PACKAGER = 'cargo-psibase-package.cmake'
PARAMS = '-DPARAMS='
FOLDER = re.compile(r'^set\(TARGET_DIR \[\[(.+)\]\]\)\s*$', re.MULTILINE)
WORKDIR = '${cmake_ninja_workdir}'
BUILD_DIR = 'CARGO_BUILD_BUILD_DIR'
MACHINE = re.compile(r'^PSIBASE_CARGO_BUILD_DIR:[A-Z]+=(.*)$', re.MULTILINE)
KEPT = 'rust-services'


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
    named before a `|`), its rule, its variables, every name it writes and every name it
    waits for (what it is made from, said or not, and what is only built before it). And
    the depth of each pool."""
    found, pools, into = [], {}, None
    for line in text.splitlines():
        if line.startswith('build '):
            parts = words(line[len('build '):])
            colon = parts.index(':') if ':' in parts else len(parts)
            head, tail = parts[:colon], parts[colon + 1:]
            outputs = head[:head.index('|')] if '|' in head else head
            taken = tail[1:tail.index('|@')] if '|@' in tail else tail[1:]
            into = {}
            found.append((outputs, tail[0] if tail else '', into,
                          [word for word in head if word != '|'],
                          [word for word in taken if word not in ('|', '||')]))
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


def packaged(parts):
    """The file of parameters of a command that runs the packaging script ('' when it names
    none), or None for any other command."""
    for part in parts:
        if '-P' in part and any(os.path.basename(word) == PACKAGER for word in part):
            return ''.join(word[len(PARAMS):] for word in part if word.startswith(PARAMS))
    return None


def the_packager(parts):
    """The target folder a command builds cargo-psibase itself into, or None."""
    for part in parts:
        if (os.path.basename(part[0]) if part else '') == 'cargo' and part[1:2] == ['build'] \
                and ('--bin', TOOL) in zip(part, part[1:]):
            return option(part, '--target-dir')
    return None


def node(build, name):
    """A name of a build.ninja as one path: CMake names a file of the build folder from that
    folder and, as a second output, by its whole path."""
    return os.path.normpath(os.path.join(build, name.replace(WORKDIR, '')))


def waited_for(build, made):
    """A function that gives, for a statement (its place in `made`), every statement it waits
    for: those that write what it takes in, and those they wait for."""
    maker = {node(build, name): at for at, one in enumerate(made) for name in one[3]}
    known = {}

    def reached(at):
        if at not in known:
            seen, todo = set(), [at]
            while todo:
                for name in made[todo.pop()][4]:
                    before = maker.get(node(build, name))
                    if before is not None and before not in seen:
                        seen.add(before)
                        todo.append(before)
            known[at] = seen
        return known[at]
    return reached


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


def kept_in(cache):
    """The build directory of cargo's that the services' builds are to be given, from the
    text of a build folder's CMakeCache.txt; None when that names no directory for it."""
    named = MACHINE.search(cache or '')
    value = named.group(1).strip() if named else ''
    return None if value in ('', 'OFF') else os.path.join(os.path.normpath(value), KEPT)


def packaging(build, made, pools, read):
    """The findings of rules 10 to 14, and what was found, in words."""
    found, packed, own, pooled, packagers = [], {}, {}, {}, []
    for at, (outputs, _, variables, _, _) in enumerate(made):
        parts = parts_of(variables.get('COMMAND', ''))
        called = os.path.basename(outputs[0]) if outputs else '?'
        pool, params = variables.get('pool'), packaged(parts)
        if params is None:
            folders = {option(part, '--target-dir') for part in parts} - {None}
            for folder in folders:
                own.setdefault(folder, []).append((called, pool, at))
            if the_packager(parts) is not None:
                packagers.append((called, the_packager(parts), at))
        else:
            called = called[:-len('.stamp')] if called.endswith('.stamp') else called
            folder = FOLDER.search(read(params) or '')
            folders = {folder.group(1)} if folder else None
            # 10. the folder can be read
            if folder is None:
                found.append(f'{called}: the parameters of the packaging step '
                             f'({params or "it names no file"}) name no target folder')
            else:
                packed.setdefault(folder.group(1), []).append((called, pool))
        if pool is not None:
            pooled.setdefault(pool, []).append((called, folders))
    if not packed and not found:
        found.append(f'no command of the build runs {PACKAGER}: no packaging step was checked')

    reached, told = waited_for(build, made), []
    for folder, steps in sorted(packed.items()):
        # 11. one pool, of depth 1
        loose = [name for name, pool in steps if pool is None]
        if loose:
            found.append(f'{len(loose)} of the {len(steps)} packaging steps into {folder} are '
                         "in no pool, and each holds one of ninja's places while it waits for "
                         f"cargo's lock on the folder: {' '.join(loose)}")
        named = sorted({pool for _, pool in steps} - {None})
        if len(named) > 1:
            found.append(f'the packaging steps into {folder} are in more than one pool: '
                         + ' '.join(named))
        for pool in named:
            if pools.get(pool) != '1':
                found.append(f'the pool {pool} of the packaging steps into {folder} lets '
                             f'{pools.get(pool) or "any number of"} steps run at a time, not one')
            # 12. the pool is the folder's own
            others = [name for name, folders in pooled[pool]
                      if folders is not None and folder not in folders]
            if others:
                found.append(f'the pool {pool} of the packaging steps into {folder} also takes '
                             f'{len(others)} steps that do not build into that folder: '
                             + ' '.join(others[:6]) + (' ...' if len(others) > 6 else ''))
        # 13. the other steps into the folder, one after another
        beside = own.get(folder, [])
        for place, (one, one_pool, one_at) in enumerate(beside):
            for two, two_pool, two_at in beside[place + 1:]:
                if one_pool is not None and one_pool == two_pool and pools.get(one_pool) == '1':
                    continue
                if one_at not in reached(two_at) and two_at not in reached(one_at):
                    found.append(f'{one} and {two} both build into {folder} and can run at '
                                 'once: neither waits for the other')
        told.append(f"{len(steps)} packages are packed into {folder}, one at a time (the pool "
                    f"{' '.join(named)})"
                    + (f", and {len(beside)} other steps build into it one after another"
                       if beside else ''))
    # 14. cargo-psibase's own build is the first into its folder
    for first, folder, first_at in packagers:
        after = [(name, at) for name, _, at in own.get(folder, []) if at != first_at]
        for name, at in after:
            if first_at not in reached(at):
                found.append(f'{name} builds into {folder} and does not wait for the build of '
                             f'{TOOL} there ({first}), which every packaging step and every '
                             "service's build waits for")
        told.append(f'{TOOL} is built into {folder} before the {len(after)} other steps that '
                    'build into it')
    if not packagers:
        told.append(f'no step builds {TOOL}')
    return found, '; '.join(told)


def findings(build, text, rules='', read=read_file):
    """Every finding, as text, and what was found when there is none.

    build: the build folder, absolute. text, rules: its build.ninja and the file of rules
    that one includes (CMakeFiles/rules.ninja: CMake writes the pools there). read: gives
    the text of a file of the tree, or None.
    """
    made, pools = statements(text + '\n' + rules)
    services, others = [], []
    for outputs, _, variables, _, _ in made:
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
    kept = kept_in(read(os.path.join(build, 'CMakeCache.txt')))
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
        # 15. the build directory is the one the build folder's cache names
        given = [word.split('=', 1)[1] for word in run if word.startswith(BUILD_DIR + '=')]
        if kept is None and given:
            found.append(f"{called}: is given a build directory of cargo's, {' '.join(given)}, "
                         'and CMakeCache.txt names none (PSIBASE_CARGO_BUILD_DIR)')
        elif kept is not None and given != [kept]:
            found.append(f"{called}: is given {' '.join(given) or 'no directory'} as cargo's "
                         f'build directory, not {kept} (PSIBASE_CARGO_BUILD_DIR in '
                         'CMakeCache.txt): it compiles everything again, for itself')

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
    # 15. the build directory is for what the services compile, and for nothing else
    if kept is not None:
        if kept in folders:
            found.append(f"the services' target folder {kept} is their build directory "
                         '(PSIBASE_CARGO_BUILD_DIR in CMakeCache.txt): what a build leaves '
                         'there, a build from another checkout writes over')
        for outputs, parts in others:
            if any(option(part, '--target-dir') == kept or f'{BUILD_DIR}={kept}' in part
                   for part in parts):
                found.append(f"another command names the services' build directory {kept}: "
                             f"the one that writes {outputs[0] if outputs else '?'}")
    summary = (f"{len(services)} services ({' '.join(sorted(crates))}) are built into one "
               f"target folder, {' '.join(folders)}, one at a time (the pool "
               f"{' '.join(named)}), and what they compile is kept in "
               + ('that folder' if kept is None else
                  f'{kept} for every build folder of the machine'))
    more, packages = packaging(build, made, pools, read)
    return found + more, f'{summary}; {packages}'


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
              'cargo_psibase_service (root CMakeLists.txt), the packages by '
              'cargo_psibase_package (libraries/psibase/sdk/pack_service.cmake).')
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
                removed=None, c=C_COMPILER, unset=UNSET, sdk=sdk, sub='build', kept=None):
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
                               *([f'{BUILD_DIR}={kept}'] if kept else []),
                               f'/b/rust/release/cargo-psibase {sub} --manifest-path {manifest} '
                               f'--target-dir {target} --psitest /b/psitest-rs']))
        return ' && '.join(parts)

    def statement(name, command, kinds=NEEDED, pool='services', at='services/target'):
        outputs = ' '.join(f'{at}/wasm32-wasip1/release/{name}{kind}' for kind in kinds)
        return (f'build {outputs} | ${{cmake_ninja_workdir}}{outputs}: CUSTOM_COMMAND '
                f'/s/x.rs rust/release/cargo-psibase || cargo-psibase\n  COMMAND = {command}\n'
                f'  DESC = Building {name}\n' + (f'  pool = {pool}\n' if pool else '')
                + '  restat = 1\n\n')

    user, system = '/b/packages/user/target', '/b/packages/system/target'

    def package(name, folder=user, pool='user', params='TARGET_DIR', into=tree):
        """A packaging step as CMake writes one, and its file of parameters."""
        file = f'/b/cargo-packages/{name}.stamp.params.cmake'
        if params:
            into[file] = (f'set(MANIFEST [[/s/{name}/Cargo.toml]])\nset({params} [[{folder}]])\n'
                          f'set(PACKAGE [[{folder}/wasm32-wasip1/release/packages/{name}.psi]])\n')
        return (f'build cargo-packages/{name}.stamp share/{name}.psi | ${{cmake_ninja_workdir}}'
                f'cargo-packages/{name}.stamp ${{cmake_ninja_workdir}}share/{name}.psi: '
                f'CUSTOM_COMMAND /s/{name}/src/lib.rs rust/release/cargo-psibase || '
                f'cargo-psibase\n  COMMAND = cd /b && /usr/bin/cmake -DPARAMS={file} -P '
                f'/s/sdk/{PACKAGER} && /usr/bin/cmake -E cmake_transform_depfile Ninja '
                f'gccdepfile /s /s /b /b /b/cargo-packages/{name}.stamp.d /b/d/{name}.d\n'
                f'  DESC = Packaging {name}.psi with cargo-psibase\n'
                + (f'  pool = {pool}\n' if pool else '') + '  restat = 1\n\n')

    def external(name, folder=user, after='', pool=None, tool=''):
        """A step that names its target folder in its own command (as a client plugins' step
        does), and the name other steps wait for it by. With `tool`: a program of the
        host's is built."""
        return (f'build {name}-stamp/{name}-build | ${{cmake_ninja_workdir}}{name}-stamp/'
                f'{name}-build: CUSTOM_COMMAND {name}-stamp/{name}-configure'
                + (f' || {after}' if after else '') + '\n'
                + (f'  COMMAND = cd /s/rust && cargo build -r --bin {tool} --manifest-path '
                   f'/s/rust/Cargo.toml --target-dir {folder} && ' if tool else
                   f'  COMMAND = cd /s/user && cargo build -r --target wasm32-wasip1 '
                   f'--manifest-path /s/user/Cargo.toml --target-dir {folder} -p {name} && ')
                + f'/usr/bin/cmake -E touch /b/{name}-stamp/{name}-build\n'
                + (f'  pool = {pool}\n' if pool else '') + '\n'
                f'build {name}-done: CUSTOM_COMMAND {name}-stamp/{name}-build\n'
                f'  COMMAND = cd /b && /usr/bin/cmake -E touch /b/{name}-done\n\n'
                f'build {name}: phony {name}-done\n\n')

    tools = '/b/rust'
    packager = external(TOOL, tools, tool=TOOL)
    packages = (package('Hosts') + package('Nft') + package('AuthDyn', system, 'system')
                + external('plugins') + external('roles', after='plugins')
                + external('delegate', after='roles') + packager
                + external('md2man', tools, after=TOOL, tool='md2man')
                + external('names', tools, after=TOOL, tool='reserved-names'))
    other = ('build share/Accounts.psi: CUSTOM_COMMAND Accounts.wasm\n'
             '  COMMAND = cd /b && /b/rust/release/cargo-psibase package --target-dir '
             '/b/elsewhere/target\n  restat = 1\n\n'
             'build all: phony share/Accounts.psi\n\n')
    rules = ('rule CUSTOM_COMMAND\n  command = $COMMAND\n\npool services\n  depth = 1\n\n'
             'pool user\n  depth = 1\n\npool system\n  depth = 1\n\n')
    one = statement('one-service', command('one', 'one-service'))
    two = statement('two-service', command('two', 'two-service'))
    query = statement('r-two', command('q', 'r-two'), kinds=KINDS)

    def run(text, rules=rules, tree=tree, packages=packages):
        return findings(build, '# made here\n\n' + text + packages + other, rules, tree.get)[0]

    def packs(text, rules=rules, tree=tree):
        """The findings for the services of every case with these packaging steps."""
        return run(one + two + query, rules, tree, text)

    def own(name, folder):
        return statement(name, command(folder, name, target=f'/b/{folder}/target'),
                         at=f'{folder}/target')

    cases = [
        ('three services in one folder, three packages in two, one at a time in each',
         run(one + two + query), 0, ''),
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
        ('the pool lets two run', run(one + two, rules.replace(
            'pool services\n  depth = 1', 'pool services\n  depth = 2')), 1,
         'the pool services lets 2 builds run at a time'),
        ('the pool is not declared', run(one + two, rules.replace(
            'pool services\n  depth = 1\n', '')), 1, 'lets any number of builds run'),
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
        ('a crate without a lock file', run(one + two, tree={
            path: text for path, text in tree.items() if path != '/s/two/Cargo.lock'}),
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
        ('a manifest that names no crate', run(one + two, tree={
            **tree, '/s/two/Cargo.toml': '[workspace]\nmembers = []\n'}), 1,
         'names no manifest that gives a crate a name'),
    ]

    # The packaging steps (rules 10 to 13).
    chain = external('plugins') + external('roles', after='plugins')
    hosts, nft, dyn = package('Hosts'), package('Nft'), package('AuthDyn', system, 'system')
    apart = {}
    cases += [
        ('no packaging step at all', packs(''), 1, 'no packaging step was checked'),
        ('the packaging steps are in no pool', packs(
            package('Hosts', pool=None) + package('Nft', pool=None) + dyn + chain), 1,
         f'2 of the 2 packaging steps into {user} are in no pool'),
        ('one of two is in no pool', packs(hosts + package('Nft', pool=None) + dyn), 1,
         f"1 of the 2 packaging steps into {user} are in no pool, and each holds one of "
         "ninja's places while it waits for cargo's lock on the folder: Nft"),
        ('two pools for one folder', packs(
            hosts + package('Nft', pool='more') + dyn, rules + 'pool more\n  depth = 1\n'), 1,
         f'the packaging steps into {user} are in more than one pool: more user'),
        ("a folder's pool lets two run", packs(hosts + nft + dyn, rules.replace(
            'pool user\n  depth = 1', 'pool user\n  depth = 2')), 1,
         f'the pool user of the packaging steps into {user} lets 2 steps run at a time'),
        ("a folder's pool is not declared", packs(hosts + nft + dyn, rules.replace(
            'pool system\n  depth = 1\n', '')), 1,
         f'the pool system of the packaging steps into {system} lets any number of steps run'),
        ('two folders in one pool', packs(hosts + nft + package('AuthDyn', system, 'user')), 2,
         f'the pool user of the packaging steps into {system} also takes 2 steps that do not '
         'build into that folder: Hosts Nft'),
        ("the packaging steps are in the services' pool", packs(
            package('Hosts', pool='services') + package('Nft', pool='services') + dyn), 1,
         f'the pool services of the packaging steps into {user} also takes 3 steps that do '
         'not build into that folder: one-service.wasm two-service.wasm r-two.wasm'),
        ("a step of no folder is in a folder's pool", packs(
            hosts + nft + dyn + 'build x.stamp: CUSTOM_COMMAND\n  COMMAND = cd /b && true\n'
            '  pool = system\n\n'), 1,
         f'the pool system of the packaging steps into {system} also takes 1 steps that do '
         'not build into that folder: x.stamp'),
        ('the parameters of a step are not there', packs(
            hosts + package('Gone', params='', into=apart) + dyn), 1,
         'Gone: the parameters of the packaging step (/b/cargo-packages/Gone.stamp.params.cmake) '
         'name no target folder'),
        ('the parameters name no target folder', packs(
            hosts + package('Other', params='TARGET', into=apart) + dyn, tree={**tree, **apart}),
         1, 'Other: the parameters of the packaging step'),
        ('a packaging step names no file of parameters', packs(
            hosts + nft.replace(' -DPARAMS=/b/cargo-packages/Nft.stamp.params.cmake', '')
            + dyn), 1, 'Nft: the parameters of the packaging step (it names no file)'),
        ('two other steps into a folder can run at once', packs(
            hosts + dyn + external('plugins') + external('roles')), 1,
         f'plugins-build and roles-build both build into {user} and can run at once'),
        ('the third waits for the first only', packs(
            hosts + dyn + chain + external('delegate', after='plugins')), 1,
         f'roles-build and delegate-build both build into {user} and can run at once'),
        ('the third waits for a step that waits for the second', packs(
            hosts + dyn + chain + 'build between: phony || roles\n\n'
            + external('delegate', after='between')), 0, ''),
        ('the step that waits stands first in the file', packs(
            hosts + dyn + external('roles', after='plugins') + external('plugins')), 0, ''),
        ('a step waits by the whole path of what another writes', packs(
            hosts + dyn + external('plugins') + external('roles', after='/b/plugins-done')), 0,
         ''),
        ('a command that copies the packaging script is no packaging step', packs(
            hosts + nft + dyn + 'build sdk/copied: CUSTOM_COMMAND\n  COMMAND = cd /b && '
            f'/usr/bin/cmake -E copy /s/sdk/{PACKAGER} /b/sdk/copied\n\n'), 0, ''),
        ('two other steps in a pool that lets one run need no order', packs(
            hosts + dyn + external('plugins', pool='user') + external('roles', pool='user')), 0,
         ''),
        ('two other steps in a pool that lets two run', packs(
            hosts + dyn + external('plugins', pool='wide') + external('roles', pool='wide'),
            rules + 'pool wide\n  depth = 2\n'), 1,
         f'plugins-build and roles-build both build into {user} and can run at once'),
        ('two steps into a folder no package is packed into', packs(
            hosts + dyn + external('plugins', '/b/rust') + external('roles', '/b/rust')), 0, ''),
    ]
    # cargo-psibase's own build (rule 14).
    late = external('md2man', tools, tool='md2man')
    cases += [
        ('a tool is built into the folder without waiting for cargo-psibase', packs(
            hosts + dyn + packager + late), 1,
         f'md2man-build builds into {tools} and does not wait for the build of {TOOL} there '
         f'({TOOL}-build)'),
        ('cargo-psibase waits for the tool', packs(
            hosts + dyn + external(TOOL, tools, after='md2man', tool=TOOL) + late), 1,
         f'md2man-build builds into {tools} and does not wait'),
        ('a tool waits for a tool that waits for cargo-psibase', packs(
            hosts + dyn + packager + external('md2man', tools, after=TOOL, tool='md2man')
            + external('names', tools, after='md2man', tool='reserved-names')), 0, ''),
        ('two of three tools do not wait', packs(
            hosts + dyn + packager + late + external('names', tools, tool='reserved-names')
            + external('doc', tools, after=TOOL, tool='gen-cpp-doc')), 2,
         f'names-build builds into {tools} and does not wait'),
        ('a module of the same folder, built by a second command of a step', packs(
            hosts + dyn + packager + external('plugins').replace(
                ' && /usr/bin/cmake -E touch', f' && cargo build -r -p vault --target-dir {tools}'
                ' && /usr/bin/cmake -E touch', 1)), 1,
         f'plugins-build builds into {tools} and does not wait'),
        ('no step builds cargo-psibase: the tools need no order', packs(
            hosts + dyn + late + external('names', tools, tool='reserved-names')), 0, ''),
        ('a tool built into another folder need not wait', packs(
            hosts + dyn + packager + external('md2man', '/b/elsewhere', tool='md2man')), 0, ''),
    ]

    # What the services compile, once a machine (rule 15).
    there = '/m/kept/rust-services'

    def cache(value, kind='PATH'):
        return {**tree, '/b/CMakeCache.txt': '# a cache\nCMAKE_BUILD_TYPE:STRING=Release\n'
                f'PSIBASE_CARGO_BUILD_DIR:{kind}={value}\nPSIBASE_WASM_DEPS_DIR:PATH=/m/deps\n'}

    def given(where=there, two=there, target='/b/services/target', at='services/target'):
        return (statement('one-service', command('one', 'one-service', target, kept=where), at=at)
                + statement('two-service', command('two', 'two-service', target, kept=two), at=at)
                + statement('r-two', command('q', 'r-two', target, kept=where), KINDS, at=at))

    cases += [
        ('the cache names a directory, and every service is given its folder in it',
         run(given(), tree=cache('/m/kept')), 0, ''),
        ('the cache names it otherwise written', run(given(), tree=cache('/m/x/../kept/')), 0, ''),
        ('the cache has it from the command line, before any CMakeLists.txt names it',
         run(given(), tree=cache('/m/kept', 'UNINITIALIZED')), 0, ''),
        ('the cache names a directory and no service is given it',
         run(one + two + query, tree=cache('/m/kept')), 3,
         f"two-service: is given no directory as cargo's build directory, not {there}"),
        ('one of three is not given it', run(given(two=None), tree=cache('/m/kept')), 1,
         "two-service: is given no directory as cargo's build directory"),
        ('one of three is given another directory',
         run(given(two='/m/other/rust-services'), tree=cache('/m/kept')), 1,
         f"two-service: is given /m/other/rust-services as cargo's build directory, not {there}"),
        ('one is given the directory and, after it, another (the later one is taken)',
         run(given(two=f'{there} {BUILD_DIR}=/m/other/rust-services'), tree=cache('/m/kept')), 1,
         f"two-service: is given {there} /m/other/rust-services as cargo's build directory"),
        ('the services are given the directory itself, not their folder in it',
         run(given('/m/kept', '/m/kept'), tree=cache('/m/kept')), 3,
         f"one-service: is given /m/kept as cargo's build directory, not {there}"),
        ('a service is given a build directory and there is no cache',
         run(given(None)), 1, "two-service: is given a build directory of cargo's, "
         f'{there}, and CMakeCache.txt names none'),
        ('a service is given a build directory and the cache says OFF',
         run(given(None), tree=cache('OFF')), 1, 'and CMakeCache.txt names none'),
        ('the cache says OFF, or nothing, and no service is given one',
         run(one + two + query, tree=cache('OFF')) + run(one + two + query, tree=cache('')), 0,
         ''),
        ("the build directory is the services' target folder",
         run(given(target=there, at=there), tree=cache('/m/kept')), 1,
         f"the services' target folder {there} is their build directory"),
        ('another command builds into the build directory', run(
            given() + 'build x.stamp: CUSTOM_COMMAND\n  COMMAND = cd /s && cargo build -r '
            f'--target-dir {there}\n\n', tree=cache('/m/kept')), 1,
         f"another command names the services' build directory {there}: the one that writes "
         'x.stamp'),
        ('another command is given the build directory', run(
            given() + 'build x.stamp: CUSTOM_COMMAND\n  COMMAND = cd /s && /usr/bin/cmake -E '
            f'env {BUILD_DIR}={there} cargo build -r --target-dir /b/x\n\n',
            tree=cache('/m/kept')), 1,
         f"another command names the services' build directory {there}"),
        ("another command is given a build directory of its own", run(
            given() + 'build x.stamp: CUSTOM_COMMAND\n  COMMAND = cd /s && /usr/bin/cmake -E '
            f'env {BUILD_DIR}=/m/kept/other cargo build -r --target-dir /b/x\n\n',
            tree=cache('/m/kept')), 0, ''),
    ]

    read = [(words('a$ b c$:d | e: RULE f || g'), ['a b', 'c:d', '|', 'e', ':', 'RULE', 'f', '||',
                                                   'g']),
            (kept_in('X:PATH=/a\nPSIBASE_CARGO_BUILD_DIR:PATH=/m/kept\n'), there),
            (kept_in('PSIBASE_CARGO_BUILD_DIR-ADVANCED:INTERNAL=1\n# PSIBASE_CARGO_BUILD_DIR:'
                     'PATH=/no\n'), None),
            (kept_in(None), None),
            (parts_of("cd '/s/a b' && x $$HOME"), [['cd', '/s/a b'], ['x', '$HOME']]),
            (crate_name('/s/q/Cargo.toml', tree.get), 'r-two'),
            (statements('build a b | ${cmake_ninja_workdir}a: R c | d || e f |@ g\n  x = 1\n')[0],
             [(['a', 'b'], 'R', {'x': '1'}, ['a', 'b', '${cmake_ninja_workdir}a'],
               ['c', 'd', 'e', 'f'])]),
            (statements('build all: phony\n')[0], [(['all'], 'phony', {}, ['all'], [])]),
            (node('/b', '${cmake_ninja_workdir}x/y'), '/b/x/y'),
            (node('/b', 'x/../y'), '/b/y'),
            (node('/b', '/s/z'), '/s/z'),
            (packaged(parts_of('cd /b && cmake -DPARAMS=/b/p.cmake -P /s/' + PACKAGER)),
             '/b/p.cmake'),
            (packaged(parts_of('cd /b && cmake -P /s/other.cmake')), None),
            (the_packager(parts_of(f'cd /s && /x/cargo build -r --bin psibase --bin {TOOL} '
                                   '--target-dir /b/rust')), '/b/rust'),
            (the_packager(parts_of('cd /s && cargo build -r --bin md2man --target-dir /b/rust')),
             None),
            (the_packager(parts_of(f'cd /s && cargo test --bin {TOOL} --target-dir /b/rust')),
             None),
            (the_packager(parts_of(f'cd /s && /b/rust/release/{TOOL} build --bin {TOOL} '
                                   '--target-dir /b/t')), None)]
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

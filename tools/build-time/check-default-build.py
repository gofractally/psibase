#!/usr/bin/env python3
"""The default build builds nothing that only the tests need.

The C++ test programs, the test services, their schema generators and the
test packages are built by the target `wasm-tests` and not by the default
build (gofractally/psibase#3523): a build is mostly made for the packages,
and the tests were half of its work. ctest builds that target before an
entry that needs it: the entry requires the fixture `wasm-tests`.

This asks a configured build what it would build, and builds nothing
(`ninja -t inputs`, `ninja -t query`, `ctest --show-only`). The lists are
the same from ninja 1.11 as from a later one (inputs(), below). It fails,
naming each one, when

 1. an input of the wasm project's `all` is a test's: a source, an object, a
    module or a schema in a folder named `test`, `tests` or `psibase_tests`
    of the tree or of the build, or a module named `*-test.wasm` or
    `*-tests.wasm` (`-debug` too). Headers are not looked at: a header is
    not built. One test service stays, by name (STAYS, below): where it is no
    longer an input of `all`, its name is to leave the list;
 2. the wasm project's target `wasm-tests` is missing or builds no test
    program (the check would then hold for a tree that has no tests);
 3. an input of the main project's `all` is a test package
    (`test-packages/`), or a module that only `wasm-tests` builds or its
    schema;
 4. a ctest entry whose command names a module that only `wasm-tests`
    builds does not require the fixture `wasm-tests`, or the fixture has no
    setup entry, or more than one. ctest lists no command for an entry
    whose program is not built: such an entry cannot be judged, and that is
    a finding too (the default build builds every program an entry runs);
 5. what the Rust node's own crate tests read by name is not built by a
    target of its own. Those tests run no test program, and the whole of
    `wasm-tests` is not built for them: the target `wasm-node-tests` builds
    the few they read, and is the setup of a fixture of that name. A
    finding is: the target is missing in the wasm project or in the main
    one; the modules and schemas it builds that the default build does not
    are not exactly SMALL_MODULES and SMALL_SCHEMAS (more is what it is
    there to leave out); one of them is not built by `wasm-tests` too, or
    is built by the default build; the main project's target builds
    another test package than SMALL_PACKAGES, or not those, or asks for
    the step that builds every test, or takes in a module or a schema of
    the other tests; the fixture has no setup entry, or more than one; an
    entry requires both fixtures; an entry of SMALL_ENTRIES is missing, or
    reaches the fixture `wasm-tests`, itself or through the setup entry of
    a fixture it requires.

What it cannot see: a test that opens a module or a package from inside
(a Rust or Python test). Those entries are given the fixture by hand, where
they are registered.

usage: check-default-build.py BUILD_DIR [--ninja NINJA] [--ctest CTEST]
       check-default-build.py --self-test    the rules, on lists made here

Exit 1: a finding, or BUILD_DIR/wasm holds no build.ninja (the wasm project
is configured by the first build, and only ninja can be asked): nothing
was checked then, and that is no pass.

Python's standard library only.
"""
import json
import os
import re
import subprocess
import sys

FIXTURE = 'wasm-tests'
# The few that the Rust node's own crate tests read: the target and the
# fixture, the modules and the schema its build adds to the default build's
# (one target of the wasm project each), the test packages the main project's
# target builds, and the entries that are not to have every test program
# built (rust/CMakeLists.txt, build-wasm-node-tests).
SMALL = 'wasm-node-tests'
SMALL_MODULES = ('MarkedOutletWriter.wasm', 'WSEcho.wasm')
SMALL_SCHEMAS = ('WSEcho-schema.json',)
SMALL_PACKAGES = ('WSEcho.psi',)
SMALL_ENTRIES = ('rust-node-crates',)
TEST_FOLDERS = {'test', 'tests', 'psibase_tests'}
TEST_MODULE = re.compile(r'-tests?(-debug)?\.wasm$')
# The test services the default build still builds, and why.
# MockTransact: the consensus tests of the node written in C++
# (libraries/net/test) boot their chains with MockTransact.wasm, and their
# ctest entries are not given the fixture (packages/CMakeLists.txt).
STAYS = ('MockTransact',)
HEADER = re.compile(r'\.(h|hh|hpp|hxx|inc|ipp)$')
# `ninja -t query` marks what a statement takes in without naming it in its command
# (`| `), what only has to be there first (`|| `) and what is checked beside it (`|@ `).
MARKED = re.compile(r'^\|[|@]? ')
# How many names one `ninja -t query` is asked about.
AT_ONCE = 400


def placed(line, base, build, source):
    """A path ninja printed, as ('build' | 'source' | None, the parts below that directory)."""
    path = os.path.realpath(os.path.join(base, line))
    for name, top in (('build', build), ('source', source)):
        if path == top or path.startswith(top + os.sep):
            return name, tuple(os.path.relpath(path, top).split(os.sep))
    return None, ()


def stays(parts):
    """The service of STAYS that a source, an object or a module is of, or None."""
    for name in STAYS:
        if name + '.dir' in parts[:-1] or parts[-1].split('.')[0] == name:
            return name
    return None


def a_tests(line, base, build, source):
    """Whether an input is a test's by where it lies or by its name (rule 1)."""
    where, parts = placed(line, base, build, source)
    if where is None or HEADER.search(parts[-1]) or stays(parts):
        return False
    return bool(TEST_FOLDERS.intersection(parts[:-1])) or bool(TEST_MODULE.search(parts[-1]))


def top_modules(lines, base, build, source, endings=('.wasm',)):
    """The names of the modules directly in the main build directory among some inputs."""
    names = set()
    for line in lines:
        where, parts = placed(line, base, build, source)
        if where == 'build' and len(parts) == 1 and parts[0].endswith(endings):
            names.add(parts[0])
    return names


def top_products(lines, base, build, source):
    """The same, the schemas of services too: what a build of services leaves there."""
    return top_modules(lines, base, build, source, ('.wasm', '-schema.json'))


def reaches(name, fixture, required, setups, seen=None):
    """How an entry comes to a fixture: the entries on the way, or None when it does not.

    required: entry -> the fixtures it requires. setups: fixture -> its setup entries.
    """
    seen = set() if seen is None else seen
    if name in seen:
        return None
    seen.add(name)
    if fixture in required.get(name, []):
        return [name]
    for other in required.get(name, []):
        for setup in setups.get(other, []):
            way = reaches(setup, fixture, required, setups, seen)
            if way:
                return [name] + way
    return None


def small_findings(build, source, inner_all, inner_tests, inner_small, outer_tests, outer_small,
                   only_tests):
    """The findings of rule 5 that the build's lists give, and what the target adds."""
    inner = os.path.join(build, 'wasm')
    found = []
    wanted = set(SMALL_MODULES) | set(SMALL_SCHEMAS)
    default = top_products(inner_all, inner, build, source)
    for name in sorted(wanted & default):
        found.append(f'{name} is for the target {SMALL}, and the default build builds it')
    added = set()
    if inner_small is None:
        found.append(f'the wasm project has no target {SMALL}')
    else:
        added = top_products(inner_small, inner, build, source) - default
        if added != wanted - default:
            more, less = sorted(added - wanted), sorted(wanted - default - added)
            found.append(
                f'the target {SMALL} of the wasm project builds {len(added)} modules and '
                f'schemas that the default build does not, and is for exactly {len(wanted)} '
                f"({' '.join(sorted(wanted))})"
                + (f"; more: {' '.join(more[:8])}" + (' ...' if len(more) > 8 else '')
                   if more else '')
                + (f"; missing: {' '.join(less)}" if less else ''))
        for name in sorted(added - top_products(inner_tests, inner, build, source)):
            found.append(f'{name} is built by the target {SMALL} and not by {FIXTURE}')

    def step(lines, target):
        return any(placed(line, build, build, source)[1][-1:] == (target + '-step',)
                   for line in lines)
    if outer_tests is None or not step(outer_tests, FIXTURE):
        found.append(f"the main project's target {FIXTURE} is missing or does not ask for the "
                     f'step {FIXTURE}-step: whether {SMALL} asks for it cannot be told')
    if outer_small is None:
        found.append(f'the main project has no target {SMALL}')
        return found, added
    packages, modules = set(), set()
    for line in outer_small:
        where, parts = placed(line, build, build, source)
        if where != 'build':
            continue
        if parts[0] == 'test-packages' and parts[-1].endswith('.psi'):
            packages.add(parts[-1])
        elif len(parts) == 1 and parts[0].replace('-schema.json', '.wasm') in only_tests:
            modules.add(parts[0])
    if packages != set(SMALL_PACKAGES):
        found.append(f"the main project's target {SMALL} builds the test packages "
                     f"{' '.join(sorted(packages)[:8]) or 'none'}"
                     + (' ...' if len(packages) > 8 else '')
                     + f", and is for exactly {' '.join(SMALL_PACKAGES)}")
    for name in sorted(modules - wanted):
        found.append(f"an input of the main project's target {SMALL} is {name}, which only "
                     f'{FIXTURE} builds and which is not one of its own')
    if step(outer_small, FIXTURE):
        found.append(f"the main project's target {SMALL} asks for the step {FIXTURE}-step, "
                     'which builds every test program')
    if not step(outer_small, SMALL):
        found.append(f"the main project's target {SMALL} does not ask for the step "
                     f'{SMALL}-step')
    return found, added


def findings(build, source, inner_all, inner_tests, outer_all, entries, inner_small,
             outer_tests, outer_small):
    """Every finding, as text. A list of a target that does not exist is None.

    build, source: absolute paths. inner_all, inner_tests, inner_small: lines of `ninja -t
    inputs` of the wasm project's all, wasm-tests and wasm-node-tests; outer_all,
    outer_tests, outer_small: the same of the main project. entries: the `tests` of
    `ctest --show-only=json-v1`.
    """
    inner = os.path.join(build, 'wasm')
    found = []
    for line in inner_all:
        if a_tests(line, inner, build, source):
            found.append(f"an input of the wasm project's `all` is a test's: {line}")
    stayed = {stays(placed(line, inner, build, source)[1] or ('',)) for line in inner_all}
    for name in STAYS:
        if name not in stayed:
            found.append(f"{name} is named as a test service the default build builds (STAYS), "
                         "and nothing of it is an input of the wasm project's `all`")

    if inner_tests is None:
        found.append('the wasm project has no target wasm-tests')
        inner_tests = []
    programs = [line for line in inner_tests
                if TEST_MODULE.search(line) and placed(line, inner, build, source)[0] == 'build']
    if not programs:
        found.append('the target wasm-tests of the wasm project builds no test program')
    only_tests = (top_modules(inner_tests, inner, build, source)
                  - top_modules(inner_all, inner, build, source))

    for line in outer_all:
        where, parts = placed(line, build, build, source)
        if where != 'build':
            continue
        if parts[0] == 'test-packages':
            found.append(f"an input of the main project's `all` is a test package's: {line}")
        elif len(parts) == 1 and parts[0].replace('-schema.json', '.wasm') in only_tests:
            found.append("an input of the main project's `all` is built only by wasm-tests: "
                         + line)

    small_found, added = small_findings(build, source, inner_all, inner_tests, inner_small,
                                        outer_tests, outer_small, only_tests)
    found += small_found

    setups = []
    small_setups = []
    small_required = 0
    requires = {}
    sets_up = {}
    required = 0
    unjudged = [entry['name'] for entry in entries if not entry.get('command')]
    if unjudged:
        found.append(f'{len(unjudged)} ctest entries are listed with no command (their program is '
                     'not built) and could not be held to the fixture; build first: '
                     + ' '.join(unjudged[:6]) + (' ...' if len(unjudged) > 6 else ''))
    for entry in entries:
        properties = {p['name']: p['value'] for p in entry.get('properties', [])}
        if FIXTURE in properties.get('FIXTURES_SETUP', []):
            setups.append(entry['name'])
        if SMALL in properties.get('FIXTURES_SETUP', []):
            small_setups.append(entry['name'])
        requires[entry['name']] = properties.get('FIXTURES_REQUIRED', [])
        for fixture in properties.get('FIXTURES_SETUP', []):
            sets_up.setdefault(fixture, []).append(entry['name'])
        has = FIXTURE in properties.get('FIXTURES_REQUIRED', [])
        has_small = SMALL in properties.get('FIXTURES_REQUIRED', [])
        required += has
        small_required += has_small
        if has and has_small:
            found.append(f"the ctest entry {entry['name']} requires both fixtures, {FIXTURE} "
                         f'and {SMALL}')
        named = sorted({os.path.basename(word) for word in entry.get('command', [])
                        if os.path.basename(word) in only_tests})
        # (what the small target builds is there with either fixture)
        enough = has or (has_small and set(named) <= set(SMALL_MODULES))
        if named and not enough:
            found.append(f"the ctest entry {entry['name']} runs {' '.join(named)}, which only "
                         f"wasm-tests builds, and does not require the fixture {FIXTURE}")
    if len(setups) != 1:
        found.append(f'the fixture {FIXTURE} has {len(setups)} setup entries, not one: '
                     + (' '.join(setups) or 'none'))
    if len(small_setups) != 1:
        found.append(f'the fixture {SMALL} has {len(small_setups)} setup entries, not one: '
                     + (' '.join(small_setups) or 'none'))
    for name in SMALL_ENTRIES:
        if name not in requires:
            found.append(f'there is no ctest entry {name}: it is named as one that is not to '
                         'have every test program built (SMALL_ENTRIES)')
            continue
        way = reaches(name, FIXTURE, requires, sets_up)
        if way:
            found.append(f'the ctest entry {name} has every test program built: the fixture '
                         f"{FIXTURE} is required by {' through '.join(reversed(way))}")
    summary = (f"{len(inner_all)} inputs of the wasm project's default build, none a test's; "
               f'{len(only_tests)} modules are built only by wasm-tests, {len(programs)} of them '
               f'test programs; {required} ctest entries require the fixture; {SMALL} builds '
               f"{len(added)} of the modules and schemas ({' '.join(sorted(added))}) and the "
               f'test packages '
               f"{' '.join(SMALL_PACKAGES)}; {small_required} ctest entries require its fixture")
    return found, summary


def unquoted(line):
    """A path as ninja printed it for a shell: in quotes when it holds more than A-Za-z0-9_+-./"""
    if len(line) >= 2 and line[0] == "'" and line[-1] == "'":
        return line[1:-1].replace("'\\''", "'")
    return line


def asked(command, directory):
    """The lines a query printed, or None when it failed."""
    done = subprocess.run(command, cwd=directory, capture_output=True, text=True)
    return done.stdout.splitlines() if done.returncode == 0 else None


def answered(lines):
    """What `ninja -t query` printed of some names: for each, the rule that makes it (None
    for a file nothing makes) and what that takes in."""
    told = []
    part = None
    for line in lines:
        if not line.startswith(' '):
            told.append([None, []])
            part = None
        elif not told:
            continue
        elif line.startswith('  input: '):
            told[-1][0] = line[len('  input: '):]
            part = 'input'
        elif not line.startswith('    '):
            part = None
        elif part == 'input':
            told[-1][1].append(MARKED.sub('', line[4:]))
    return told


def inputs(ninja, target, directory, ask=asked):
    """What a target is built from, the outputs on the way too; None without such a target.

    The same list from any ninja: what every build statement on the way takes in, without
    the outputs of phony statements (those are names, not files). `ninja -t inputs` of 1.12
    and later prints that. 1.11 prints what every statement that is NOT phony takes in: a
    test program, which only the phony `wasm-tests` and the phony target of its own name
    take in, is not in it, and a phony name that a compiler's statement takes in is. So
    `ninja -t query` is asked of every name what makes it; what a phony one takes in is
    added (and asked in turn), and the phony names are left out.
    """
    lines = ask([ninja, '-t', 'inputs', target], directory)
    if lines is None:
        return None
    listed = {unquoted(line) for line in lines}
    phony = set()
    new = [target] + sorted(listed - {target})
    while new:
        names, new = new, []
        for first in range(0, len(names), AT_ONCE):
            some = names[first:first + AT_ONCE]
            told = answered(ask([ninja, '-t', 'query'] + some, directory) or [])
            if len(told) != len(some):
                sys.exit(f'check-default-build: `{ninja} -t query` in {directory} did not '
                         f'answer for {len(some)} names that `-t inputs {target}` gave '
                         f'(the first: {some[0]}): nothing was checked')
            for name, (rule, taken) in zip(some, told):
                if rule != 'phony':
                    continue
                phony.add(name)
                for path in taken:
                    if path not in listed:
                        listed.add(path)
                        new.append(path)
    return sorted(listed - phony)


def check(build, ninja, ctest):
    build = os.path.realpath(build)
    inner = os.path.join(build, 'wasm')
    if not os.path.isfile(os.path.join(inner, 'build.ninja')):
        print(f'check-default-build: {inner} holds no build.ninja (build first): '
              'nothing was checked')
        return 1
    source = None
    with open(os.path.join(build, 'CMakeCache.txt')) as cache:
        for line in cache:
            if line.startswith('CMAKE_HOME_DIRECTORY:INTERNAL='):
                source = os.path.realpath(line.split('=', 1)[1].strip())
    if source is None:
        print(f'check-default-build: {build}/CMakeCache.txt names no source directory')
        return 1
    inner_all = inputs(ninja, 'all', inner)
    outer_all = inputs(ninja, 'all', build)
    listed = asked([ctest, '--show-only=json-v1'], build)
    if inner_all is None or outer_all is None or listed is None:
        print('check-default-build: `ninja -t inputs all` (ninja 1.11 or later) or '
              '`ctest --show-only=json-v1` gave no answer')
        return 1
    inner_tests = inputs(ninja, FIXTURE, inner)
    found, summary = findings(build, source, inner_all, inner_tests, outer_all,
                              json.loads('\n'.join(listed))['tests'],
                              inputs(ninja, SMALL, inner), inputs(ninja, FIXTURE, build),
                              inputs(ninja, SMALL, build))
    for line in found:
        print(line)
    if found:
        print(f'check-default-build: {len(found)} findings. What only the tests need is built '
              f'by the target {FIXTURE} (wasm/CMakeLists.txt, wasm_test_only).')
        return 1
    print(f'check-default-build: {summary}')
    return 0


def stand_in(statements, old):
    """A stand-in for ninja over a few build statements, each (outputs, rule, inputs): what
    `-t inputs` and `-t query` print of them.

    old: `-t inputs` as ninja 1.11 prints it, what every statement on the way that is not
    phony takes in; else as 1.12 and later print it, what every statement on the way takes
    in without the outputs of phony ones. `-t query` is the same from both.
    """
    made = {out: (rule, taken) for outs, rule, taken in statements for out in outs}
    known = set(made) | {path for _, _, taken in statements for path in taken}

    def walk(name, seen, lines):
        if name not in made or name in seen:
            return
        seen.add(name)
        rule, taken = made[name]
        for path in taken:
            walk(path, seen, lines)
            if rule != 'phony' if old else made.get(path, ('',))[0] != 'phony':
                lines.add(path)

    def ask(command, directory):
        tool, names = command[2], command[3:]
        if not set(names) <= known:
            return None
        if tool == 'inputs':
            lines = set()
            for name in names:
                walk(name, set(), lines)
            return sorted(lines)
        lines = []
        for name in names:
            lines.append(name + ':')
            if name in made:
                lines.append('  input: ' + made[name][0])
                lines += ['    ' + path for path in made[name][1]]
            lines.append('  outputs:')
            lines += ['    ' + out for outs, _, taken in statements if name in taken
                      for out in outs]
        return lines
    return ask


def self_test():
    build, source = '/b', '/s'
    entry = lambda name, command, **properties: {
        'name': name, 'command': command,
        'properties': [{'name': k, 'value': v} for k, v in properties.items()]}
    good_all = ['/b/Accounts.wasm', 'packages/system/Accounts/CMakeFiles/Accounts.dir/a.cpp.obj',
                '/s/packages/system/Accounts/src/a.cpp', '/s/packages/psibase_tests/include/x.hpp',
                'libraries/psibase/libpsitestlib.a', '/opt/sdk/tests/crt1.o',
                '/b/MockTransact.wasm', '/s/packages/psibase_tests/src/MockTransact.cpp',
                'packages/psibase_tests/CMakeFiles/MockTransact.dir/src/MockTransact.cpp.obj']
    small = ['/b/WSEcho.wasm', '/b/WSEcho-schema.json', '/b/MarkedOutletWriter.wasm',
             'packages/psibase_tests/CMakeFiles/WSEcho.dir/src/WSEcho.cpp.obj',
             'packages/psibase_tests/WSEcho-schema-gen.wasm',
             '/s/packages/psibase_tests/src/MarkedOutletWriter.cpp']
    good_small = good_all + small
    good_tests = good_small + ['/b/Accounts-test.wasm', '/b/Nest.wasm', '/b/Nest-schema.json',
                               'packages/psibase_tests/CMakeFiles/Nest.dir/src/Nest.cpp.obj',
                               '/s/packages/psibase_tests/src/Nest.cpp']
    good_outer = ['Accounts.wasm', 'share/psibase/packages/Accounts.psi', '/s/CMakeLists.txt']
    good_outer_small = good_outer + ['WSEcho.wasm', 'WSEcho-schema.json',
                                     'test-packages/WSEcho.psi', 'wasm-node-tests-step',
                                     'CMakeFiles/wasm-node-tests-step']
    good_outer_tests = good_outer_small + ['Nest.wasm', 'test-packages/Nest.psi',
                                           'test-packages/index.json', 'wasm-tests-step',
                                           'CMakeFiles/wasm-tests-step']
    good_entries = [
        entry('build-wasm-tests', ['cmake', '--build', '/b'], FIXTURES_SETUP=[FIXTURE]),
        entry('t-Accounts-test', ['/b/psitest', '-v', 'Accounts-test.wasm', '-s'],
              FIXTURES_REQUIRED=[FIXTURE]),
        entry('rs-test-X', ['cargo-psibase', 'test'], FIXTURES_REQUIRED=['other']),
        entry('unit', ['python3', 'x.py']),
        entry('build-wasm-node-tests', ['cmake', '--build', '/b'], FIXTURES_SETUP=[SMALL]),
        entry('rust-node-capture-modules', ['python3', 'ci.py', 'modules'],
              FIXTURES_SETUP=['rust-node-capture'], FIXTURES_REQUIRED=[SMALL]),
        entry('rust-node-crates', ['cargo', 'test'],
              FIXTURES_REQUIRED=['rust-node-capture', SMALL]),
    ]

    def run(inner_all=good_all, inner_tests=good_tests, outer_all=good_outer,
            entries=good_entries, inner_small=good_small, outer_tests=good_outer_tests,
            outer_small=good_outer_small):
        return findings(build, source, inner_all, inner_tests, outer_all, entries,
                        inner_small, outer_tests, outer_small)[0]

    def entries_with(name, **properties):
        """The entries, one of them given other properties."""
        return [entry(name, e['command'], **properties) if e['name'] == name else e
                for e in good_entries]

    cases = [
        ('a tree as it should be', run(), 0, ''),
        ('a test program in all', run(inner_all=good_all + ['/b/Accounts-test.wasm']), 1,
         "`all` is a test's: /b/Accounts-test.wasm"),
        ('a debug test program in all', run(inner_all=good_all + ['/b/psibase-tests-debug.wasm']),
         1, 'psibase-tests-debug.wasm'),
        ("a test service's object in all", run(
            inner_all=good_all + ['packages/psibase_tests/CMakeFiles/Nest.dir/src/Nest.cpp.obj']),
         1, 'Nest.cpp.obj'),
        ("a test service's source in all",
         run(inner_all=good_all + ['/s/packages/system/Transact/test/GetUser.cpp']), 1, 'GetUser'),
        ("a schema generator of a test service in all", run(
            inner_all=good_all + ['packages/local/XKeys/test/XKeysCaller-schema-gen.wasm']),
         1, 'XKeysCaller-schema-gen.wasm'),
        ('a folder named tests above the build is nobody', run(
            inner_all=good_all + ['/elsewhere/tests/other/x.cpp']), 0, ''),
        ('the service that stays is no longer built by all',
         run(inner_all=good_all[:6], inner_small=good_all[:6] + small), 1,
         'MockTransact is named as a test service the default build builds'),
        ('a service beside the one that stays is not excused', run(inner_all=good_all + [
            'packages/psibase_tests/CMakeFiles/MockTransactOther.dir/src/x.cpp.obj']), 1,
         'MockTransactOther.dir'),
        # (and then nothing of the small target is built by it: three findings more)
        ('no target wasm-tests', run(inner_tests=None), 5, 'has no target wasm-tests'),
        ('wasm-tests builds no test program', run(inner_tests=good_small), 1,
         'builds no test program'),
        ('a test package in the main all', run(
            outer_all=good_outer + ['test-packages/Nest.psi']), 1, "test package's"),
        ('a test service in the main all', run(outer_all=good_outer + ['Nest.wasm']), 1,
         'built only by wasm-tests: Nest.wasm'),
        ("a test service's schema in the main all", run(
            outer_all=good_outer + ['/b/Nest-schema.json']), 1, 'Nest-schema.json'),
        ('an entry without the fixture', run(entries=good_entries + [
            entry('t-direct', ['/b/psitest', 'Accounts-test.wasm'], FIXTURES_REQUIRED=['x'])]),
         1, 't-direct runs Accounts-test.wasm'),
        ('an entry that names the module by its path', run(entries=good_entries + [
            entry('by-path', ['python3', 'run.py', '/b/Nest.wasm'])]), 1, 'by-path runs Nest.wasm'),
        ('an entry whose program is not built cannot be judged', run(entries=good_entries + [
            {'name': 't-unbuilt', 'properties': []}]), 1,
         '1 ctest entries are listed with no command'),
        ('no setup entry', run(entries=good_entries[1:]), 1, 'has 0 setup entries'),
        ('two setup entries', run(entries=good_entries + [good_entries[0]]), 1,
         'has 2 setup entries'),
        ('no target wasm-node-tests in the wasm project', run(inner_small=None), 1,
         f'the wasm project has no target {SMALL}'),
        ('the small target builds every test: it depends on wasm-tests',
         run(inner_small=good_tests), 1, 'more: Accounts-test.wasm Nest-schema.json Nest.wasm'),
        ('the small target builds one module more', run(inner_small=good_small + ['/b/Nest.wasm']),
         1, 'more: Nest.wasm'),
        ('the small target builds one schema more',
         run(inner_small=good_small + ['/b/Nest-schema.json']), 1,
         'is for exactly 3 (MarkedOutletWriter.wasm WSEcho-schema.json WSEcho.wasm); more: Nest-s'),
        ('the small target lacks its schema', run(
            inner_small=[line for line in good_small if 'WSEcho-schema.json' not in line]), 1,
         'missing: WSEcho-schema.json'),
        ('a schema of the small target that wasm-tests does not build', run(
            inner_tests=[line for line in good_tests if 'WSEcho-schema.json' not in line]),
         1, f'WSEcho-schema.json is built by the target {SMALL} and not by {FIXTURE}'),
        ('the schema of the small target in the default build',
         run(inner_all=good_all + ['/b/WSEcho-schema.json']), 1,
         'WSEcho-schema.json is for the target wasm-node-tests, and the default build builds it'),
        ('the small target lacks one of its modules', run(inner_small=good_small[:-4] + small[:2]),
         1, 'missing: MarkedOutletWriter.wasm'),
        ('a module of the small target that wasm-tests does not build', run(
            inner_tests=[line for line in good_tests if 'MarkedOutletWriter.wasm' not in line]),
         1, f'MarkedOutletWriter.wasm is built by the target {SMALL} and not by {FIXTURE}'),
        ('a module of the small target in the default build',
         run(inner_all=good_all + ['/b/WSEcho.wasm']), 1,
         'WSEcho.wasm is for the target wasm-node-tests, and the default build builds it'),
        ('no target wasm-node-tests in the main project', run(outer_small=None), 1,
         f'the main project has no target {SMALL}'),
        ('the main small target builds another test package',
         run(outer_small=good_outer_small + ['test-packages/Nest.psi']), 1,
         'builds the test packages Nest.psi WSEcho.psi'),
        ('the main small target does not build its package', run(
            outer_small=[line for line in good_outer_small if not line.endswith('.psi')]), 1,
         'builds the test packages none'),
        ('the main small target takes in a module of the other tests',
         run(outer_small=good_outer_small + ['Nest.wasm']), 1, 'is Nest.wasm, which only'),
        ('the main small target takes in a schema of the other tests',
         run(outer_small=good_outer_small + ['Nest-schema.json']), 1,
         'is Nest-schema.json, which only'),
        ('the main small target asks for the step of every test',
         run(outer_small=good_outer_small + ['CMakeFiles/wasm-tests-step']), 1,
         'asks for the step wasm-tests-step'),
        ('the main small target does not ask for its own step', run(
            outer_small=[line for line in good_outer_small if 'step' not in line]), 1,
         'does not ask for the step wasm-node-tests-step'),
        ('the step of every test is not to be seen in the main wasm-tests', run(
            outer_tests=[line for line in good_outer_tests if 'wasm-tests-step' not in line]),
         1, 'cannot be told'),
        ('the small fixture has no setup entry', run(
            entries=[e for e in good_entries if e['name'] != 'build-wasm-node-tests']), 1,
         f'the fixture {SMALL} has 0 setup entries'),
        ('the small fixture has two setup entries', run(entries=good_entries + [good_entries[4]]),
         1, f'the fixture {SMALL} has 2 setup entries'),
        ('an entry requires both fixtures', run(entries=good_entries + [
            entry('both', ['python3', 'x.py'], FIXTURES_REQUIRED=[SMALL, FIXTURE])]), 1,
         'both requires both fixtures'),
        ("the Rust node's crate tests require every test", run(entries=entries_with(
            'rust-node-crates', FIXTURES_REQUIRED=['rust-node-capture', FIXTURE])), 1,
         f'the fixture {FIXTURE} is required by rust-node-crates'),
        ("the Rust node's crate tests come to every test through a setup entry",
         run(entries=entries_with('rust-node-capture-modules',
                                  FIXTURES_SETUP=['rust-node-capture'],
                                  FIXTURES_REQUIRED=[FIXTURE])), 1,
         'is required by rust-node-capture-modules through rust-node-crates'),
        ("no entry of the Rust node's crate tests", run(
            entries=[e for e in good_entries if e['name'] != 'rust-node-crates']), 1,
         'there is no ctest entry rust-node-crates'),
        ('fixtures that require each other end the search', run(entries=entries_with(
            'rust-node-crates', FIXTURES_REQUIRED=['rust-node-capture', SMALL, 'A']) + [
            entry('a', ['x'], FIXTURES_SETUP=['A'], FIXTURES_REQUIRED=['B']),
            entry('b', ['x'], FIXTURES_SETUP=['B'], FIXTURES_REQUIRED=['A'])]), 0, ''),
        ('an entry that names a module of the small target has its fixture', run(
            entries=good_entries + [entry('echo', ['python3', 'run.py', '/b/WSEcho.wasm'],
                                          FIXTURES_REQUIRED=[SMALL])]), 0, ''),
        ('an entry that names a module of the small target has no fixture', run(
            entries=good_entries + [entry('echo', ['python3', 'run.py', '/b/WSEcho.wasm'])]),
         1, 'echo runs WSEcho.wasm'),
        ('an entry that names a module of the other tests has only the small fixture', run(
            entries=good_entries + [entry('nest', ['python3', 'run.py', '/b/Nest.wasm'],
                                          FIXTURES_REQUIRED=[SMALL])]), 1, 'nest runs Nest.wasm'),
    ]
    # The same from either ninja. A small build as build statements, asked through a
    # stand-in that answers `-t inputs` as ninja 1.11 does or as a later one does. The
    # names of XSites-test are those a build gave (the tree as /s, the build as /b).
    def module(name, folder):
        obj = f'{folder}/CMakeFiles/{name}.dir/{name}.cpp.obj'
        order = 'cmake_object_order_depends_target_' + name
        return [([f'/b/{name}.wasm'], 'CXX_EXECUTABLE_LINKER', [obj]),
                ([obj], 'CXX_COMPILER', [f'/s/{folder}/{name}.cpp', order]),
                ([order], 'phony', []), ([name], 'phony', [f'/b/{name}.wasm'])]

    def schema(name, folder):
        generator = f'{folder}/{name}-schema-gen.wasm'
        return [([f'/b/{name}-schema.json'], 'CUSTOM_COMMAND', [generator]),
                ([generator], 'CXX_EXECUTABLE_LINKER',
                 [f'{folder}/CMakeFiles/{name}.dir/{name}.cpp.obj'])]

    tests = 'packages/psibase_tests'
    inner = (module('Accounts', 'packages/system/Accounts') + module('MockTransact', tests)
             + module('WSEcho', tests) + schema('WSEcho', tests)
             + module('MarkedOutletWriter', tests) + module('Nest', tests)
             + module('XSites-test', 'packages/local/XSites/test')
             + [([tests + '/all'], 'phony', ['/b/MockTransact.wasm']),
                ([SMALL], 'phony', ['/b/WSEcho.wasm', '/b/WSEcho-schema.json',
                                    '/b/MarkedOutletWriter.wasm']),
                ([FIXTURE], 'phony', [SMALL, '/b/XSites-test.wasm', '/b/Nest.wasm'])])
    inner_default = ['/b/Accounts.wasm', '/b/MockTransact.wasm', tests + '/all']
    stamp = 'wasm-prefix/src/wasm-stamp/wasm-build'
    outer = [
        (['share/psibase/packages/Accounts.psi'], 'CUSTOM_COMMAND', ['Accounts.wasm']),
        ([stamp, 'Accounts.wasm'], 'CUSTOM_COMMAND', ['/s/wasm/CMakeLists.txt']),
        ([SMALL], 'phony', ['CMakeFiles/' + SMALL]),
        (['CMakeFiles/' + SMALL], 'phony', [SMALL + '-step', 'test-packages/WSEcho.psi']),
        ([SMALL + '-step'], 'phony', [f'CMakeFiles/{SMALL}-step']),
        ([f'CMakeFiles/{SMALL}-step', 'WSEcho.wasm', 'WSEcho-schema.json',
          'MarkedOutletWriter.wasm'], 'CUSTOM_COMMAND', [stamp]),
        (['test-packages/WSEcho.psi'], 'CUSTOM_COMMAND', ['WSEcho.wasm', 'WSEcho-schema.json']),
        ([FIXTURE], 'phony', ['CMakeFiles/' + FIXTURE]),
        (['CMakeFiles/' + FIXTURE], 'phony', [FIXTURE + '-step', SMALL,
                                              'test-packages/Nest.psi']),
        ([FIXTURE + '-step'], 'phony', [f'CMakeFiles/{FIXTURE}-step']),
        ([f'CMakeFiles/{FIXTURE}-step', 'Nest.wasm', 'XSites-test.wasm'], 'CUSTOM_COMMAND',
         [f'CMakeFiles/{SMALL}-step']),
        (['test-packages/Nest.psi'], 'CUSTOM_COMMAND', ['Nest.wasm']),
    ]
    outer_default = ['share/psibase/packages/Accounts.psi']

    def lists(old, more_inner=(), default=(), more_outer=(), packages=()):
        """The six lists of a small build, asked of the stand-in for one ninja or the other.

        more_inner, default: statements and inputs of `all` the wasm project has besides;
        more_outer, packages: the same of the main project.
        """
        ask_inner = stand_in(inner + list(more_inner) + [
            (['all'], 'phony', inner_default + list(default))], old)
        ask_outer = stand_in(outer + list(more_outer) + [
            (['all'], 'phony', outer_default + list(packages))], old)
        targets = ('all', FIXTURE, SMALL)
        return ([inputs('ninja', target, '/b/wasm', ask_inner) for target in targets]
                + [inputs('ninja', target, '/b', ask_outer) for target in targets])

    def asked_of(old, entries=good_entries, **more):
        inner_all, inner_tests, inner_small, outer_all, outer_tests, outer_small = lists(
            old, **more)
        return findings(build, source, inner_all, inner_tests, outer_all, entries,
                        inner_small, outer_tests, outer_small)[0]

    late = module('Late-test', 'packages/system/Accounts')
    direct = good_entries + [entry('t-direct', ['/b/psitest', 'XSites-test.wasm'])]
    for old, ninja in ((False, 'ninja 1.12 or later'), (True, 'ninja 1.11')):
        cases += [
            (f'a small build, asked of {ninja}', asked_of(old), 0, ''),
            (f'a test program in all that only its name tells, asked of {ninja}',
             asked_of(old, more_inner=late, default=['/b/Late-test.wasm']), 1,
             "`all` is a test's: /b/Late-test.wasm"),
            (f'an entry without the fixture, asked of {ninja}', asked_of(old, entries=direct),
             1, 't-direct runs XSites-test.wasm'),
            (f'a test package in the main all, asked of {ninja}',
             asked_of(old, packages=['test-packages/Nest.psi']), 2,
             "test package's: test-packages/Nest.psi"),
        ]
    cases.append(('the six lists are the same from either ninja',
                  [name for name, new, old in zip('abcdef', lists(False), lists(True))
                   if new != old or not new], 0, ''))
    # (what ninja 1.11.1 printed of XSites-test for `-t inputs wasm-tests`: three lines,
    # and not the program)
    said = stand_in(inner, True)(['ninja', '-t', 'inputs', FIXTURE], '/b/wasm')
    recorded = ['/s/packages/local/XSites/test/XSites-test.cpp',
                'cmake_object_order_depends_target_XSites-test',
                'packages/local/XSites/test/CMakeFiles/XSites-test.dir/XSites-test.cpp.obj']
    cases.append(('the stand-in prints of a test program what ninja 1.11.1 printed',
                  [] if [line for line in said if 'XSites-test' in line] == recorded
                  else said, 0, ''))
    # (ninja is asked about AT_ONCE names in one call: the same lists two at a time)
    global AT_ONCE
    whole, AT_ONCE = AT_ONCE, 2
    by_twos = lists(True)
    AT_ONCE = whole
    cases.append(('the names asked two at a time give the same lists',
                  [] if by_twos == lists(True) else by_twos, 0, ''))

    def short(command, directory):
        said = stand_in(inner, True)(command, directory)
        return said[:said.index('  outputs:') + 1] if command[2] == 'query' else said
    try:
        ended = [f"a list: {inputs('ninja', FIXTURE, '/b/wasm', short)}"]
    except SystemExit as stop:
        ended = [str(stop)]
    cases.append(('a query that answers for fewer names than asked ends the check', ended, 1,
                  'did not answer for'))
    # (`-t query` as ninja 1.11.1 printed it: a program, then the phony target)
    query = ['/b/XSites-test.wasm:', '  input: CXX_EXECUTABLE_LINKER__XSites-test_',
             '    packages/local/XSites/test/CMakeFiles/XSites-test.dir/XSites-test.cpp.obj',
             '    | libraries/psibase/libpsitestlib.a', '    | deps/lib/libCatch2.a',
             '    || libraries/psibase/libexception-stub.a', '  outputs:', '    wasm-tests',
             '    XSites-test', '    XSites-test.wasm', '/s/x.cpp:', '  outputs:', '    x.obj',
             'wasm-tests:', '  input: phony', '    /b/AbortService.wasm',
             '    /b/Accounts-test.wasm', '  outputs:']
    read = [['CXX_EXECUTABLE_LINKER__XSites-test_',
             ['packages/local/XSites/test/CMakeFiles/XSites-test.dir/XSites-test.cpp.obj',
              'libraries/psibase/libpsitestlib.a', 'deps/lib/libCatch2.a',
              'libraries/psibase/libexception-stub.a']], [None, []],
            ['phony', ['/b/AbortService.wasm', '/b/Accounts-test.wasm']]]
    cases.append(('what a query printed is read, the marks of its inputs left out',
                  [] if answered(query) == read else answered(query), 0, ''))
    quoted = [("'/b/a b/x.wasm'", '/b/a b/x.wasm'), ("'/b/it'\\''s/x'", "/b/it's/x"),
              ('/b/x.wasm', '/b/x.wasm')]
    cases.append(('a path ninja put in quotes is read as the path',
                  [a for a, b in quoted if unquoted(a) != b], 0, ''))
    failed = 0
    for title, found, count, words in cases:
        ok = len(found) == count and (not words or any(words in line for line in found))
        failed += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {title}" + ('' if ok else f': {found}'))
    print(f'{len(cases) - failed} of {len(cases)} cases passed')
    return 1 if failed else 0


def main(arguments):
    if arguments == ['--self-test']:
        return self_test()
    tools = {'--ninja': 'ninja', '--ctest': 'ctest'}
    rest = []
    while arguments:
        word = arguments.pop(0)
        if word in tools and arguments:
            tools[word] = arguments.pop(0)
        else:
            rest.append(word)
    if len(rest) != 1 or rest[0].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    return check(rest[0], tools['--ninja'], tools['--ctest'])


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))

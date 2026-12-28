#!/usr/bin/env python3
"""The default build builds nothing that only the tests need.

The C++ test programs, the test services, their schema generators and the
test packages are built by the target `wasm-tests` and not by the default
build (gofractally/psibase#3523): a build is mostly made for the packages,
and the tests were half of its work. ctest builds that target before an
entry that needs it: the entry requires the fixture `wasm-tests`.

This asks a configured build what it would build, and builds nothing
(`ninja -t inputs`, `ctest --show-only`). It fails, naming each one, when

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
    a finding too (the default build builds every program an entry runs).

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
TEST_FOLDERS = {'test', 'tests', 'psibase_tests'}
TEST_MODULE = re.compile(r'-tests?(-debug)?\.wasm$')
# The test services the default build still builds, and why.
# MockTransact: the consensus tests of the node written in C++
# (libraries/net/test) boot their chains with MockTransact.wasm, and their
# ctest entries are not given the fixture (packages/CMakeLists.txt).
STAYS = ('MockTransact',)
HEADER = re.compile(r'\.(h|hh|hpp|hxx|inc|ipp)$')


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


def top_modules(lines, base, build, source):
    """The names of the modules directly in the main build directory among some inputs."""
    names = set()
    for line in lines:
        where, parts = placed(line, base, build, source)
        if where == 'build' and len(parts) == 1 and parts[0].endswith('.wasm'):
            names.add(parts[0])
    return names


def findings(build, source, inner_all, inner_tests, outer_all, entries):
    """Every finding, as text. inner_tests is None when the target wasm-tests does not exist.

    build, source: absolute paths. inner_all, inner_tests, outer_all: lines of `ninja -t
    inputs`. entries: the `tests` of `ctest --show-only=json-v1`.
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

    setups = []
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
        has = FIXTURE in properties.get('FIXTURES_REQUIRED', [])
        required += has
        named = sorted({os.path.basename(word) for word in entry.get('command', [])
                        if os.path.basename(word) in only_tests})
        if named and not has:
            found.append(f"the ctest entry {entry['name']} runs {' '.join(named)}, which only "
                         f"wasm-tests builds, and does not require the fixture {FIXTURE}")
    if len(setups) != 1:
        found.append(f'the fixture {FIXTURE} has {len(setups)} setup entries, not one: '
                     + (' '.join(setups) or 'none'))
    summary = (f"{len(inner_all)} inputs of the wasm project's default build, none a test's; "
               f'{len(only_tests)} modules are built only by wasm-tests, {len(programs)} of them '
               f'test programs; {required} ctest entries require the fixture')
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


def inputs(ninja, target, directory):
    """What a target is built from, the outputs on the way too; None without such a target."""
    lines = asked([ninja, '-t', 'inputs', target], directory)
    return None if lines is None else [unquoted(line) for line in lines]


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
        print('check-default-build: `ninja -t inputs all` (ninja 1.11 or newer) or '
              '`ctest --show-only=json-v1` gave no answer')
        return 1
    inner_tests = inputs(ninja, FIXTURE, inner)
    found, summary = findings(build, source, inner_all, inner_tests, outer_all,
                              json.loads('\n'.join(listed))['tests'])
    for line in found:
        print(line)
    if found:
        print(f'check-default-build: {len(found)} findings. What only the tests need is built '
              f'by the target {FIXTURE} (wasm/CMakeLists.txt, wasm_test_only).')
        return 1
    print(f'check-default-build: {summary}')
    return 0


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
    good_tests = good_all + ['/b/Accounts-test.wasm', '/b/Nest.wasm', '/b/Nest-schema.json',
                             'packages/psibase_tests/CMakeFiles/Nest.dir/src/Nest.cpp.obj',
                             '/s/packages/psibase_tests/src/Nest.cpp']
    good_outer = ['Accounts.wasm', 'share/psibase/packages/Accounts.psi', '/s/CMakeLists.txt']
    good_entries = [
        entry('build-wasm-tests', ['cmake', '--build', '/b'], FIXTURES_SETUP=[FIXTURE]),
        entry('t-Accounts-test', ['/b/psitest', '-v', 'Accounts-test.wasm', '-s'],
              FIXTURES_REQUIRED=[FIXTURE]),
        entry('rs-test-X', ['cargo-psibase', 'test'], FIXTURES_REQUIRED=['other']),
        entry('unit', ['python3', 'x.py']),
    ]

    def run(inner_all=good_all, inner_tests=good_tests, outer_all=good_outer,
            entries=good_entries):
        return findings(build, source, inner_all, inner_tests, outer_all, entries)[0]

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
        ('the service that stays is no longer built by all', run(inner_all=good_all[:6]), 1,
         'MockTransact is named as a test service the default build builds'),
        ('a service beside the one that stays is not excused', run(inner_all=good_all + [
            'packages/psibase_tests/CMakeFiles/MockTransactOther.dir/src/x.cpp.obj']), 1,
         'MockTransactOther.dir'),
        ('no target wasm-tests', run(inner_tests=None), 2, 'has no target wasm-tests'),
        ('wasm-tests builds no test program', run(inner_tests=good_all), 1,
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
    ]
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

#!/usr/bin/env python3
"""The SDK inside the library is what its list says, and each part has one name.

A service or a plugin links a part of `rust/psibase`: what the compile switch
`--cfg psibase_sdk` leaves in. A test of a service runs it on a chain inside
the test's own wasm, and links that part with the test chain: what
`--cfg psibase_sdk --cfg psibase_sdk_tester` leaves in. Two marks say so, in
src/lib.rs and src/services/mod.rs:

    #[cfg(not(psibase_sdk))]                            out of both parts
    #[cfg(any(not(psibase_sdk), psibase_sdk_tester))]   in the test part only

rust/psibase/sdk/guest.txt is the statement of what is in, one line a
module. This check holds the two together, so that the SDK changes only
where someone said so:

  - a module that the marks leave in and the list does not name, or the
    other way round, fails (a new module of the library joins the SDK only
    with its line in the list, or stays out with a mark);
  - a module of the test part is on a `test` line, and no other;
  - the switches are named in those two files: the SDK is cut by whole
    modules. The one way inside a module is a `less` line of the list,
    which names top-level items of the module's own file: each of them
    carries the first mark there, nothing else in the file names a switch,
    and an item marked without its name on the line fails;
  - a `pub use` of a marked module carries the same mark;
  - every file a `held` line names after `<-` is a file a service links;
  - every crate of this tree that the library's `[dependencies]` name is on
    a `crate` or an `outside` line of the list.

It then names each part by ONE DIGEST of what the compiler is given:

  - the files it reads for the library with the part's switches on (found
    by following the `mod` lines from src/lib.rs);
  - the library's Cargo.toml;
  - of each `crate` folder of the list every Cargo.toml and build.rs, and
    every file under a `src` folder;
  - rust/Cargo.toml and rust/Cargo.lock: the outside crates, their
    versions and how the workspace builds;
  - the commit of psio that cmake/PsibaseDependencies.cmake names.

The digest is the SHA-256 of the lines "<sha256 of the file>  <path from the
top>\\n" in the order of the paths, and then the line "psio <commit>\\n". Two
trees with the same digest build the same part; a network that pins this
tree can compare the digest and not the commit. `--files` prints the paths.

`--compile SCRATCH_DIR` is the proof by the compiler. For each part it runs

    cargo check -p psibase -p psibase_service --lib --target wasm32-wasip1

in rust/ with the part's switches on (target folders SCRATCH_DIR/target and
SCRATCH_DIR/target-test), fails on an error or a warning, holds the files
the compiler says it read for the library to the files this check found,
and holds every file it read for a `crate` of the list to the digest.
Without it nothing is built.

usage: check-guest-sdk.py SOURCE_DIR                        no build
       check-guest-sdk.py SOURCE_DIR --files [test]         a part's files, one a line
       check-guest-sdk.py SOURCE_DIR --digest [test]        a part's digest alone
       check-guest-sdk.py SOURCE_DIR --compile SCRATCH_DIR  and the proof by the compiler
       check-guest-sdk.py --self-test                       on trees made here

Without `test` the part is the one a service links. Exit 0: as listed.
1: not (each difference is printed with what mends it). 2: usage.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile

SWITCH = 'psibase_sdk'
TESTER = 'psibase_sdk_tester'
OUT_MARK = '#[cfg(not(%s))]' % SWITCH
TESTER_MARK = '#[cfg(any(not(%s), %s))]' % (SWITCH, TESTER)
NATIVE_MARK = '#[cfg(not(target_family = "wasm"))]'
TEST_MARK = '#[cfg(test)]'
MARKS = {'out': OUT_MARK, 'tester': TESTER_MARK}
PARTS = ('service', 'test')
LIB = 'rust/psibase'
LIST = LIB + '/sdk/guest.txt'
TOPS = (LIB + '/src/lib.rs', LIB + '/src/services/mod.rs')
WORKSPACE = ('rust/Cargo.toml', 'rust/Cargo.lock')
PSIO_PIN = 'cmake/PsibaseDependencies.cmake'

MOD_LINE = re.compile(r'^\s*(?:pub(?:\([a-z:_ ]+\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;')
USE_LINE = re.compile(r'^pub use ([a-z_][a-z0-9_]*)::')
ITEM_LINE = re.compile(r'^(?:pub(?:\([a-z:_ ]+\))?\s+)?(?:fn|mod|struct|enum|trait|type|const|static)\s+'
                       r'([A-Za-z_][A-Za-z0-9_]*)')
PATH_ATTR = re.compile(r'^#\[path\s*=\s*"([^"]+)"\]$')
PSIO_COMMIT = re.compile(r'FetchContent_Declare\(\s*psio\s[^)]*?\bGIT_TAG\s+([0-9a-f]{40})\b')


class Wrong(Exception):
    """The tree cannot be read as this check reads it."""


def read(top, rel):
    with open(os.path.join(top, rel), encoding='utf-8') as f:
        return f.read()


def items(text):
    """Each `mod NAME;` and top-level `pub use NAME::` of a file, with the
    attribute lines that sit directly above it: (kind, name, attributes)."""
    found, attrs = [], []
    for line in text.split('\n'):
        bare = line.strip()
        if bare.startswith('#['):
            attrs.append(bare)
            continue
        if bare.startswith('//') and attrs:
            continue  # a comment between an attribute and its item
        m = MOD_LINE.match(line)
        if m:
            found.append(('mod', m.group(1), attrs))
        else:
            u = USE_LINE.match(line)
            if u:
                found.append(('use', u.group(1), attrs))
        attrs = []
    return found


def state(attrs, where):
    """'in', 'out' or 'tester' (the two marks), 'native' or 'test' for an
    item's attributes."""
    said = [a for a in attrs if a.startswith('#[cfg')]
    if not said:
        return 'in'
    if len(said) > 1:
        raise Wrong('%s: more than one #[cfg] on one item; this check reads one' % where)
    if said[0] == OUT_MARK:
        return 'out'
    if said[0] == TESTER_MARK:
        return 'tester'
    if said[0] == NATIVE_MARK:
        return 'native'
    if said[0] == TEST_MARK:
        return 'test'
    raise Wrong('%s: %s is a switch this check does not know (it knows %s, %s, %s and %s)'
                % (where, said[0], OUT_MARK, TESTER_MARK, NATIVE_MARK, TEST_MARK))


def marked_out(text, rel):
    """The names of the top-level items of a file that carry the out mark,
    in the file's order. Any other line that names a switch is refused."""
    names, lines = [], text.split('\n')
    for n, line in enumerate(lines, 1):
        if SWITCH not in line:
            continue
        if line != OUT_MARK:
            raise Wrong('%s:%d: names the switch `%s`: below the two top files the one line that '
                        'may is the mark %s on a top-level item' % (rel, n, SWITCH, OUT_MARK))
        named = None
        for below in lines[n:]:
            bare = below.strip()
            if bare.startswith('#[') or bare.startswith('//'):
                continue
            named = ITEM_LINE.match(below)
            break
        if not named:
            raise Wrong('%s:%d: the mark is on nothing this check can name (a top-level fn, mod, '
                        'struct, enum, trait, type, const or static)' % (rel, n))
        names.append(named.group(1))
    return names


def file_of(top, declared_in, is_mod_rs, name, attrs):
    """The file of `mod name;` declared in the file `declared_in`."""
    folder = os.path.dirname(declared_in)
    for a in attrs:
        p = PATH_ATTR.match(a)
        if p:
            return os.path.normpath(os.path.join(folder, p.group(1))), True
    if not is_mod_rs:
        folder = os.path.join(folder, os.path.basename(declared_in)[:-3])
    flat = os.path.join(folder, name + '.rs')
    deep = os.path.join(folder, name, 'mod.rs')
    if os.path.isfile(os.path.join(top, flat)):
        return flat, False
    if os.path.isfile(os.path.join(top, deep)):
        return deep, True
    raise Wrong('%s: `mod %s;` has no file (%s, %s)' % (declared_in, name, flat, deep))


def walk(top, rel, is_mod_rs, prefix, part, modules, files, names_switch, own_file):
    """Follows the `mod` lines of one file for one part. `modules` gets
    name -> state for the modules declared in the two top files; `files`
    every file that is in the part; `own_file` module -> its own file for
    the modules of the two top files that are in the part."""
    files.add(rel)
    text = read(top, rel)
    is_top = rel in TOPS
    if SWITCH in text and not is_top:
        names_switch.append(rel)
    marked = {}
    for kind, name, attrs in items(text):
        where = '%s: `%s %s`' % (rel, 'mod' if kind == 'mod' else 'pub use', name)
        st = state(attrs, where)
        if st in MARKS and not is_top:
            raise Wrong('%s: marked %s below the two top files' % (where, MARKS[st]))
        if kind == 'use':
            if is_top and name in marked and st != marked[name]:
                raise Wrong('%s: the module is marked %s; this line needs the same mark'
                            % (where, MARKS[marked[name]]))
            continue
        full = prefix + name
        if is_top:
            modules[full] = st
        if st in MARKS:
            marked[name] = st
        if st != 'in' and not (st == 'tester' and part == 'test'):
            continue
        sub, sub_is_mod_rs = file_of(top, rel, is_mod_rs, name, attrs)
        if is_top:
            own_file[full] = sub
        walk(top, sub, sub_is_mod_rs, full + '::' if is_top else prefix, part, modules, files,
             names_switch, own_file)


def the_list(top):
    """guest.txt: ({module: (kind, [held-by files], where)}, [crate folders],
    [outside names], {module: ([items it is less], where)})."""
    modules, crates, outside, less = {}, [], [], {}
    for n, line in enumerate(read(top, LIST).split('\n'), 1):
        line = line.split('#', 1)[0].strip()
        if not line:
            continue
        words = line.split()
        where = '%s:%d' % (LIST, n)
        if words[0] == 'crate' and len(words) == 2:
            crates.append(words[1])
        elif words[0] == 'outside' and len(words) == 2:
            outside.append(words[1])
        elif words[0] in ('sdk', 'kept', 'test') and len(words) == 2:
            modules[words[1]] = (words[0], [], where)
        elif words[0] == 'held' and len(words) >= 4 and words[2] == '<-':
            modules[words[1]] = ('held', words[3:], where)
        elif words[0] == 'less' and len(words) >= 3 and words[1] not in less:
            less[words[1]] = (words[2:], where)
        else:
            raise Wrong('%s: not a line of the list: %s' % (where, line))
    return modules, crates, outside, less


def path_crates(top):
    """The crates of this tree that the library's [dependencies] name:
    {name: folder from the top}."""
    named, table = [], None
    for line in read(top, LIB + '/Cargo.toml').split('\n'):
        if line.startswith('['):
            table = line.strip()
            continue
        m = re.match(r'^([A-Za-z0-9_-]+)(?:\.workspace\s*=\s*true|\s*=\s*\{[^}]*workspace\s*=\s*true)', line)
        if table == '[dependencies]' and m:
            named.append(m.group(1))
    paths, table = {}, None
    for line in read(top, 'rust/Cargo.toml').split('\n'):
        if line.startswith('['):
            table = line.strip()
            continue
        if table == '[workspace.dependencies]':
            m = re.match(r'^([A-Za-z0-9_-]+)\s*=\s*\{[^}]*\bpath\s*=\s*"([^"]+)"', line)
            if m:
                paths[m.group(1)] = m.group(2)
        elif table and table.startswith('[workspace.dependencies.'):
            m = re.match(r'^path\s*=\s*"([^"]+)"', line)
            if m:
                paths[table[len('[workspace.dependencies.'):-1]] = m.group(1)
    return {n: os.path.normpath(os.path.join('rust', paths[n])) for n in named if n in paths}


def crate_files(top, folder):
    """What a crate is built from: every Cargo.toml and build.rs, and every
    file under a `src` folder."""
    found, base = [], os.path.join(top, folder)
    for at, dirs, names in os.walk(base):
        under_src = 'src' in os.path.relpath(at, base).split(os.sep)
        dirs[:] = sorted(d for d in dirs if under_src or d not in ('target', 'tests'))
        for name in sorted(names):
            if name.startswith('.'):
                continue
            if under_src or name in ('Cargo.toml', 'build.rs'):
                found.append(os.path.relpath(os.path.join(at, name), top).replace(os.sep, '/'))
    return found


def psio_commit(top):
    try:
        found = PSIO_COMMIT.search(read(top, PSIO_PIN))
    except OSError:
        found = None
    if not found:
        raise Wrong('%s names no commit for psio (FetchContent_Declare(psio ... GIT_TAG <40 hex>)): '
                    'the digest cannot say which psio the SDK is built with' % PSIO_PIN)
    return found.group(1)


def digest_of(top, paths, psio):
    lines = []
    for rel in sorted(paths):
        with open(os.path.join(top, rel), 'rb') as f:
            lines.append('%s  %s\n' % (hashlib.sha256(f.read()).hexdigest(), rel))
    if psio:
        lines.append('psio %s\n' % psio)
    return hashlib.sha256(''.join(lines).encode('utf-8')).hexdigest()


def look(top):
    """(what is wrong, {part: (the library's files in it, every file of its
    digest)}, the commit of psio)."""
    try:
        listed, crates, outside, less = the_list(top)
        seen = {}
        for part in PARTS:
            modules, lib_files, names_switch, own_file = {}, set(), [], {}
            walk(top, TOPS[0], True, '', part, modules, lib_files, names_switch, own_file)
            seen[part] = (modules, {f.replace(os.sep, '/') for f in lib_files}, names_switch, own_file)
        psio = psio_commit(top) if 'psio' in outside else None
        modules, _, names_switch, own_file = seen['test']
        marked = {m: marked_out(read(top, own_file[m]), own_file[m]) for m in less if m in own_file}
    except Wrong as e:
        return [str(e)], {}, None
    wrong = []
    links = seen['service'][1]
    for rel in names_switch:
        if rel not in [own_file[m] for m in marked]:
            wrong.append('%s names the switch `%s`: only %s and %s may (the SDK is cut by whole '
                         'modules), or the own file of a module with a `less` line in %s'
                         % (rel, SWITCH, TOPS[0], TOPS[1], LIST))
    for m, (names, where) in sorted(less.items()):
        if m not in marked:
            wrong.append('%s: `%s` is not a module of the SDK: take the line out' % (where, m))
            continue
        for name in marked[m]:
            if name not in names:
                wrong.append('%s: `%s` is marked %s and %s does not name it: add it to the line '
                             '`less %s`, or take the mark off' % (own_file[m], name, OUT_MARK, where, m))
        for name in names:
            if marked[m].count(name) != 1:
                wrong.append('%s: `%s::%s` is listed as out, and %s marks %d items of that name %s'
                             % (where, m, name, own_file[m], marked[m].count(name), OUT_MARK))
    for m, st in sorted(modules.items()):
        line = listed.get(m)
        if st == 'in' and line is None:
            wrong.append('`%s` is in the SDK by the marks and has no line in %s: give it one '
                         '(sdk, kept, or held with its reason), or mark it %s' % (m, LIST, OUT_MARK))
        elif st == 'in' and line[0] == 'test':
            wrong.append('%s: `%s` is in every build of the SDK: its line is sdk, kept or held, '
                         'or the module is marked %s' % (line[2], m, TESTER_MARK))
        elif st == 'tester' and line is None:
            wrong.append('`%s` is in the test part by the marks and has no line in %s: give it '
                         '`test %s`, or mark it %s' % (m, LIST, m, OUT_MARK))
        elif st == 'tester' and line[0] != 'test':
            wrong.append('%s: `%s` is in the test part only: its line is `test %s`'
                         % (line[2], m, m))
    for m in sorted(set(listed) - {m for m, st in modules.items() if st in ('in', 'tester')}):
        why = {'out': 'is marked out of the SDK', 'native': 'is never in a wasm build',
               'test': 'is a test module'}.get(modules.get(m), 'is not a module of the library')
        wrong.append('%s: `%s` %s: take the line out' % (listed[m][2], m, why))
    for m, (kind, by, where) in sorted(listed.items()):
        for f in by:
            if LIB + '/src/' + f not in links:
                wrong.append('%s: `%s` is held by %s, which is not a file of the SDK' % (where, m, f))
    for folder in crates:
        if not os.path.isfile(os.path.join(top, folder, 'Cargo.toml')):
            wrong.append('%s: crate %s has no Cargo.toml' % (LIST, folder))
    try:
        for name, folder in sorted(path_crates(top).items()):
            if folder.replace(os.sep, '/') not in crates and name not in outside:
                wrong.append('%s/Cargo.toml names `%s` (%s), a crate of this tree with no `crate` '
                             'or `outside` line in %s' % (LIB, name, folder, LIST))
    except OSError as e:
        wrong.append(str(e))
    shared = {LIB + '/Cargo.toml'}
    for rel in WORKSPACE:
        if os.path.isfile(os.path.join(top, rel)):
            shared.add(rel)
        else:
            wrong.append('%s is not there: the digest names the outside crates by it' % rel)
    for folder in crates:
        if os.path.isdir(os.path.join(top, folder)):
            shared.update(crate_files(top, folder))
    return wrong, {part: (seen[part][1], seen[part][1] | shared) for part in PARTS}, psio


def flags_of(part):
    return ['--cfg', SWITCH] + (['--cfg', TESTER] if part == 'test' else [])


def read_by_rustc(top, artifact):
    """The files of this tree the compiler read for what it built: its own
    list sits beside it (libNAME-<hash>.rmeta and NAME-<hash>.d). None if
    the compiler left no list."""
    folder, name = os.path.split(artifact)
    stem = name[len('lib'):] if name.startswith('lib') else name
    note = os.path.join(folder, stem.rsplit('.', 1)[0] + '.d')
    if not os.path.isfile(note):
        return None
    real_top, found = os.path.realpath(top), set()
    with open(note, encoding='utf-8') as f:
        for line in f:
            target, colon, rest = line.partition(': ')
            if not colon or line.startswith('#'):
                continue
            for path in re.split(r'(?<!\\) ', rest.strip()):
                # rustc is started in rust/ and names the files from there.
                path = os.path.realpath(os.path.join(top, 'rust', path.replace('\\ ', ' ')))
                if path.startswith(real_top + os.sep):
                    found.add(os.path.relpath(path, real_top).replace(os.sep, '/'))
            break
    return found


def compiled(top, scratch, part, crates):
    """Compiles one part alone. (what is wrong, {the library or a `crate`
    folder: the files of this tree the compiler read for it})."""
    said_as = '`%s`' % ' '.join(flags_of(part))
    env = dict(os.environ)
    env['RUSTFLAGS'] = ' '.join([env.get('RUSTFLAGS', '')] + flags_of(part)).strip()
    env['CARGO_TARGET_DIR'] = os.path.join(os.path.abspath(scratch),
                                           'target' if part == 'service' else 'target-test')
    env['CARGO_TERM_COLOR'] = 'never'
    os.makedirs(scratch, exist_ok=True)
    log = os.path.join(scratch, 'guest-sdk.log' if part == 'service' else 'guest-sdk-test.log')
    with open(log, 'wb') as said:
        run = subprocess.run(
            ['cargo', 'check', '-p', 'psibase', '-p', 'psibase_service', '--lib',
             '--target', 'wasm32-wasip1', '--message-format=json'],
            cwd=os.path.join(top, 'rust'), env=env, stdout=subprocess.PIPE, stderr=said)
    real_top = os.path.realpath(top)
    bad, built = [], {}
    for line in run.stdout.decode('utf-8', 'replace').split('\n'):
        if not line.startswith('{'):
            continue
        note = json.loads(line)
        if note.get('reason') == 'compiler-message':
            message = note.get('message', {})
            if message.get('level') in ('warning', 'error'):
                bad.append((message.get('rendered') or message.get('message') or '').strip())
        elif note.get('reason') == 'compiler-artifact':
            if 'custom-build' in note.get('target', {}).get('kind', []):
                continue
            at = os.path.realpath(os.path.dirname(note.get('manifest_path') or os.sep))
            if not at.startswith(real_top + os.sep) or not note.get('filenames'):
                continue
            at = os.path.relpath(at, real_top).replace(os.sep, '/')
            for owner in [LIB] + list(crates):
                if at == owner or (owner != LIB and at.startswith(owner + '/')):
                    built.setdefault(owner, []).append(note['filenames'][0])
    if run.returncode != 0 or bad:
        return (['the part does not compile alone with %s (cargo exit %d; what cargo said is in %s):'
                 % (said_as, run.returncode, log)]
                + ['    ' + l for text in bad[:10] for l in text.split('\n')[:6]]), {}
    if LIB not in built:
        return ['cargo named no built library `psibase` with %s (%s)' % (said_as, log)], {}
    wrong, files = [], {}
    for owner, artifacts in sorted(built.items()):
        for artifact in artifacts:
            found = read_by_rustc(top, artifact)
            if found is None:
                wrong.append('the compiler left no list of the files it read beside %s' % artifact)
            else:
                files.setdefault(owner, set()).update(found)
    return wrong, files


def proof(top, scratch, parts):
    """What the compiler says against what `look` found."""
    wrong, crates = [], the_list(top)[1]
    for part in PARTS:
        lib_files, every = parts[part]
        said_as = '`%s`' % ' '.join(flags_of(part))
        bad, files = compiled(top, scratch, part, crates)
        wrong += bad
        if bad:
            continue
        for f in sorted(files[LIB] - lib_files):
            wrong.append('the compiler read %s for the library with %s and this check did not find it'
                         % (f, said_as))
        for f in sorted(lib_files - files[LIB]):
            wrong.append('this check counts %s in the library with %s and the compiler did not read it'
                         % (f, said_as))
        for folder in crates:
            if folder not in files:
                wrong.append('%s names the crate %s and the build with %s did not compile it: '
                             'take the line out' % (LIST, folder, said_as))
            for f in sorted(files.get(folder, set()) - every):
                wrong.append('the compiler read %s for the crate %s and the digest does not cover it'
                             % (f, folder))
    return wrong


def check(top, scratch=None, out=print):
    wrong, parts, psio = look(top)
    if not wrong and scratch is not None:
        wrong = proof(top, scratch, parts)
        if not wrong:
            out('each part compiles alone, from the files counted here')
    for line in wrong:
        out(line)
    if wrong:
        out('%d to mend: the SDK is not what %s says'
            % (sum(1 for line in wrong if not line.startswith('    ')), LIST))
        return 1
    out('the SDK is as listed')
    for part, name in (('service', 'a service links:'), ('test', 'its tests link: ')):
        lib_files, every = parts[part]
        out('  %s %d files (%d of the library), digest %s'
            % (name, len(every), len(lib_files), digest_of(top, every, psio)))
    if psio:
        out('  psio: %s' % psio)
    return 0


def self_test():
    def tree(at, files):
        for rel, text in files.items():
            path = os.path.join(at, rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, 'w', encoding='utf-8') as f:
                f.write(text)

    pin = 'FetchContent_Declare(psio\n    GIT_REPOSITORY https://example.invalid/psio.git\n' \
          '    GIT_TAG %s\n    GIT_SHALLOW FALSE)\n'
    base = {
        'rust/Cargo.toml': '[workspace.dependencies]\nhelper = { path = "./helper", version = "1" }\n'
                           'psio = { path = "../external/psio" }\n',
        'rust/Cargo.lock': 'version = 4\n',
        PSIO_PIN: pin % ('ab' * 20),
        LIB + '/Cargo.toml': '[package]\nname = "psibase"\n\n[dependencies]\nhelper.workspace = true\n'
                             'psio = { workspace = true, features = ["x"] }\nserde = "1"\n',
        'rust/helper/Cargo.toml': '[package]\nname = "helper"\n',
        'rust/helper/README.md': 'not built from\n',
        'rust/helper/src/lib.rs': '',
        'rust/helper/src/model.bin': 'embedded\n',
        'rust/helper/src/tests/mod.rs': '',
        'rust/helper/tests/t.rs': '',
        LIB + '/src/lib.rs': 'mod a;\n%s\nmod b;\n%s\npub mod cli;\npub mod services;\n'
                             '#[path = "../../far/lib.rs"]\npub mod far;\n%s\nmod t;\n\npub use a::*;\n'
                             '%s\npub use b::*;\n%s\npub use t::*;\n'
                             % (OUT_MARK, NATIVE_MARK, TESTER_MARK, OUT_MARK, TESTER_MARK),
        LIB + '/src/a.rs': '#[cfg(test)]\nmod tests;\n',
        LIB + '/src/b.rs': '',
        LIB + '/src/cli.rs': '',
        LIB + '/src/t.rs': 'mod under;\n',
        LIB + '/src/t/under.rs': '',
        LIB + '/src/services/mod.rs': 'pub mod one;\n%s\n#[allow(non_snake_case)]\npub mod two;\npub mod deep;\n'
                                      '%s\npub mod probe;\n' % (OUT_MARK, TESTER_MARK),
        LIB + '/src/services/one.rs': '',
        LIB + '/src/services/two.rs': '',
        LIB + '/src/services/probe.rs': '',
        LIB + '/src/services/deep/mod.rs': 'pub mod leaf;\n',
        LIB + '/src/services/deep/leaf.rs': '',
        'rust/far/lib.rs': 'pub mod inner;\n',
        'rust/far/inner.rs': '',
        LIST: '# list\nsdk a\nsdk services\nsdk services::one\nkept far\n'
              'held services::deep <- a.rs services/one.rs\ntest t\ntest services::probe\n'
              'crate rust/helper\noutside psio\n',
    }
    lib_rs, services_rs = base[LIB + '/src/lib.rs'], base[LIB + '/src/services/mod.rs']
    cases = [
        ('as listed: what a service links', {}, 0, 'a service links: 15 files (8 of the library)'),
        ('as listed: what its tests link', {}, 0, 'its tests link:  18 files (11 of the library)'),
        ('a module joins unseen', {LIB + '/src/lib.rs': lib_rs + 'mod c;\n', LIB + '/src/c.rs': ''}, 1,
         '`c` is in the SDK by the marks'),
        ('a listed module is marked out', {LIST: base[LIST] + 'sdk b\n'}, 1, '`b` is marked out'),
        ('a listed module is native only', {LIST: base[LIST] + 'sdk cli\n'}, 1, 'never in a wasm build'),
        ('a listed module is not there', {LIST: base[LIST] + 'sdk nowhere\n'}, 1, 'not a module'),
        ('a service leaves unseen', {LIST: base[LIST].replace('sdk services::one\n', '')}, 1,
         '`services::one` is in the SDK'),
        ('the switch inside a module', {LIB + '/src/a.rs': '%s\nfn f() {}\n' % OUT_MARK}, 1,
         'names the switch'),
        ('the test switch inside a test module', {LIB + '/src/t.rs': '#[cfg(%s)]\nfn f() {}\n' % TESTER},
         1, 'names the switch'),
        ('a mark below the two top files', {LIB + '/src/a.rs': '%s\nmod tests;\n' % TESTER_MARK}, 1,
         'below the two top files'),
        ('a use of an out module, unmarked',
         {LIB + '/src/lib.rs': lib_rs.replace(OUT_MARK + '\npub use b', 'pub use b')}, 1,
         'this line needs the same mark'),
        ('a use of a test module, marked out',
         {LIB + '/src/lib.rs': lib_rs.replace(TESTER_MARK + '\npub use t', OUT_MARK + '\npub use t')}, 1,
         'this line needs the same mark'),
        ('a switch it does not know', {LIB + '/src/lib.rs': '#[cfg(feature = "x")]\nmod a;\n'}, 1,
         'a switch this check does not know'),
        ('a test module joins unseen', {LIST: base[LIST].replace('test t\n', '')}, 1,
         '`t` is in the test part by the marks'),
        ('a test service joins unseen', {LIST: base[LIST].replace('test services::probe\n', '')}, 1,
         '`services::probe` is in the test part by the marks'),
        ('a test module listed as the SDK', {LIST: base[LIST].replace('test t\n', 'sdk t\n')}, 1,
         '`t` is in the test part only'),
        ('a module of every build listed as test', {LIST: base[LIST].replace('sdk a\n', 'test a\n')}, 1,
         '`a` is in every build of the SDK'),
        ('held by a file that is out', {LIST: base[LIST].replace('<- a.rs', '<- b.rs')}, 1,
         'not a file of the SDK'),
        ('held by a file of the test part', {LIST: base[LIST].replace('<- a.rs', '<- t.rs')}, 1,
         'not a file of the SDK'),
        ('a crate of the tree, unlisted', {LIST: base[LIST].replace('crate rust/helper\n', '')}, 1,
         'names `helper`'),
        ('a line that is no line', {LIST: base[LIST] + 'sdk a b c\n'}, 1, 'not a line of the list'),
        ('items out by the list and the mark',
         {LIB + '/src/a.rs': '%s\n/// f\n#[inline]\npub fn f() {}\n%s\npub mod G {\n}\n' % (OUT_MARK, OUT_MARK)
                             + base[LIB + '/src/a.rs'],
          LIST: base[LIST] + 'less a f G\n'}, 0, 'the SDK is as listed'),
        ('a marked item the list does not name',
         {LIB + '/src/a.rs': '%s\nfn f() {}\n%s\nfn g() {}\n' % (OUT_MARK, OUT_MARK),
          LIST: base[LIST] + 'less a f\n'}, 1, '`g` is marked'),
        ('a listed item with no mark',
         {LIB + '/src/a.rs': '%s\nfn f() {}\nfn g() {}\n' % OUT_MARK, LIST: base[LIST] + 'less a f g\n'},
         1, '`a::g` is listed as out'),
        ('the test mark on an item', {LIB + '/src/a.rs': '%s\nfn f() {}\n' % TESTER_MARK,
                                      LIST: base[LIST] + 'less a f\n'}, 1, 'the one line that may'),
        ('the switch in an expression of a listed module',
         {LIB + '/src/a.rs': '%s\nfn f() {}\nconst X: bool = cfg!(%s);\n' % (OUT_MARK, SWITCH),
          LIST: base[LIST] + 'less a f\n'}, 1, 'the one line that may'),
        ('a mark on what has no name', {LIB + '/src/a.rs': '%s\nimpl X {}\n' % OUT_MARK,
                                        LIST: base[LIST] + 'less a f\n'}, 1, 'nothing this check can name'),
        ('a mark with nothing below it', {LIB + '/src/a.rs': '%s\nfn f() {}\n%s' % (OUT_MARK, OUT_MARK),
                                          LIST: base[LIST] + 'less a f\n'}, 1, 'nothing this check can name'),
        ('a mark inside an item', {LIB + '/src/a.rs': 'mod m {\n    %s\n    fn f() {}\n}\n' % OUT_MARK,
                                   LIST: base[LIST] + 'less a f\n'}, 1, 'the one line that may'),
        ('items listed for a module that is out', {LIST: base[LIST] + 'less b f\n'}, 1,
         '`b` is not a module of the SDK'),
        ('items listed for a module, marked in a file below it',
         {LIB + '/src/t/under.rs': '%s\nfn f() {}\n' % OUT_MARK, LIST: base[LIST] + 'less t f\n'}, 1,
         'under.rs names the switch'),
        ('items listed twice for a module', {LIST: base[LIST] + 'less a f\nless a g\n'}, 1,
         'not a line of the list'),
        ('a list of no items', {LIST: base[LIST] + 'less a\n'}, 1, 'not a line of the list'),
        ('no commit named for psio', {PSIO_PIN: 'FetchContent_Declare(psitri\n    GIT_TAG %s)\n' % ('ab' * 20)},
         1, 'names no commit for psio'),
    ]
    failed = 0

    def told(ok, name, more=''):
        nonlocal failed
        if not ok:
            failed += 1
        print('%s  %s' % ('ok  ' if ok else 'FAIL', name))
        if not ok and more:
            print('      ' + more)

    for name, change, want, text in cases:
        with tempfile.TemporaryDirectory() as at:
            files = dict(base)
            files.update(change)
            tree(at, files)
            said = []
            got = check(at, out=said.append)
            told(got == want and any(text in line for line in said), name,
                 'wanted exit %d and "%s"; got exit %d and %r' % (want, text, got, said))

    # The digests name contents, paths and the commit of psio, and nothing else.
    def digests(at):
        wrong, parts, psio = look(at)
        assert not wrong, wrong
        return tuple(digest_of(at, parts[part][1], psio) for part in PARTS)

    with tempfile.TemporaryDirectory() as one:
        tree(one, base)
        first = digests(one)
        moves = [
            ('the same tree, the same digests', {}, (False, False)),
            ('a file out of the SDK, a file no crate is built from and the list\'s comments move neither',
             {LIB + '/src/b.rs': '// out\n', 'rust/helper/README.md': 'other\n',
              'rust/helper/tests/t.rs': '// other\n', LIST: base[LIST] + '# a comment\n'}, (False, False)),
            ('a file of the SDK moves both', {LIB + '/src/services/deep/leaf.rs': '// in\n'}, (True, True)),
            ('an item of the SDK marked out moves both',
             {LIB + '/src/a.rs': '%s\nfn f() {}\n' % OUT_MARK + base[LIB + '/src/a.rs'],
              LIST: base[LIST] + 'less a f\n'}, (True, True)),
            ('a file of the test part moves the test digest alone', {LIB + '/src/t/under.rs': '// in\n'},
             (False, True)),
            ('a service of the test part moves the test digest alone',
             {LIB + '/src/services/probe.rs': '// in\n'}, (False, True)),
            ('a data file a crate embeds moves both', {'rust/helper/src/model.bin': 'other\n'}, (True, True)),
            ('a module in a crate\'s src/tests moves both', {'rust/helper/src/tests/mod.rs': '// in\n'},
             (True, True)),
            ('the lock file moves both', {'rust/Cargo.lock': 'version = 5\n'}, (True, True)),
            ('another commit of psio moves both', {PSIO_PIN: pin % ('cd' * 20)}, (True, True)),
        ]
        for name, change, want in moves:
            with tempfile.TemporaryDirectory() as two:
                files = dict(base)
                files.update(change)
                tree(two, files)
                second = digests(two)
                got = tuple(a != b for a, b in zip(first, second))
                told(got == want, name, 'wanted moved %r, got %r' % (want, got))
    print('%d failed' % failed if failed else 'all cases pass')
    return 1 if failed else 0


def main(argv):
    if argv[1:] == ['--self-test']:
        return self_test()
    if len(argv) == 2:
        return check(argv[1])
    if len(argv) in (3, 4) and argv[2] in ('--files', '--digest') and argv[3:] in ([], ['test']):
        wrong, parts, psio = look(argv[1])
        if wrong:
            return check(argv[1])
        every = parts['test' if argv[3:] else 'service'][1]
        print(digest_of(argv[1], every, psio) if argv[2] == '--digest' else '\n'.join(sorted(every)))
        return 0
    if len(argv) == 4 and argv[2] == '--compile':
        return check(argv[1], scratch=argv[3])
    print(__doc__)
    return 2


if __name__ == '__main__':
    sys.exit(main(sys.argv))

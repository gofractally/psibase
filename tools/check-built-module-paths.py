#!/usr/bin/env python3
"""No member of a built package holds a path under a person's home folder.

A compiler writes the full path of a source file into what it builds (the
place of a panic, of an assertion). A package's module is sent to every
client that asks the chain for it, or runs on every node: one that holds
/Users/<name>/... or /home/<name>/... publishes the account and the folders
of whoever built it (gofractally/psibase#3752). The build renames the
machine's folders in the Rust it builds for a package
(tools/without-machine-paths.sh; cargo-psibase for a service). The other
files of a package are published with it, and what makes one can write
such a path too: mdbook writes the book's source folder into every page's
edit link, so the build names that folder from the repository's top
(doc/book.toml.in). This check holds what was built to both, so a new
build rule cannot bring a path back unseen.

The check is by pattern, never by a name, and the pattern is that of
tools/check-no-home-paths.py: "/Users/" or "/home/", one path part of
letters, digits, '.', '_' and '-', and a '/'.

Looked at: every member of a package (.psi), all of its bytes: a module, a
page, a document, a settings file. A member whose name ends .br is unpacked
first. The build packs one with cargo-psibase, which only packs, so it is
read with the `brotli` program (--brotli, or the one on PATH) or else with
Node's zlib (--node, or the node on PATH: every build of the tree's pages
needs Node). A member that cannot be read FAILS the check: what was not
read has not passed. So does a member named as a module (.wasm, .wasm.br)
whose bytes do not begin as a module's do (`\0asm`): an answer's text saved
under a module's name is no module. Not looked at: what a member holds
packed in a form of its own (an archive inside the package).

LET THROUGH, and nothing else: a path that begins with one of three
strings. Each is under the account a public build service gives every
build, so it names no person, and each is in a file this build did not
compile. (<service> stands for that account's name, `runner`: this file is
itself held to tools/check-no-home-paths.py. A run prints the strings
whole.)

  /Users/<service>/work/wasi-sdk/wasi-sdk/src/llvm-project/libcxxabi/src/private_typeinfo.cpp
      the wasi-sdk's own release build: its C++ library, which is linked
      into a C++ service. Seen once in a C++ service's module.
  /home/<service>/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/
  /home/<service>/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/
      a ready-made module of an npm package, which the Supervisor's page
      carries (js-component-bindgen-component): the crates it was built
      from, and its compiler's own library.

Any other path under that account is refused like a person's.

A CALLER'S OWN LIST (--let-through FILE). A set built on these packages may
carry ready-made modules of its own, built by others, and hold its whole
set to this check: it names further strings to let through in a file of
its own, a line each: the string, one tab, and why. A path that begins
with the string is let through, as with the three above, and the report
says them apart, under the file's name. Lines that are empty or begin with
'#' are skipped. A string must be a path at least two parts under a home
folder (/home/<name>/a/b...), so that no line opens a whole home folder. A
line with no tab, no reason or a shorter string FAILS the run before a
package is read. The test entry of this tree's own build gives no such
list.

usage: check-built-module-paths.py DIR [--declared FILE] [--let-through FILE]
                                       [--brotli PROGRAM] [--node PROGRAM]
           every .psi of DIR; with --declared, the ones FILE names, a file
           name a line (the build writes the list when it is configured,
           <build>/declared-packages.txt), and one of them that DIR does
           not hold is a failure
       check-built-module-paths.py FILE... [--let-through FILE] [--brotli PROGRAM] [--node PROGRAM]
           a package (.psi), or a module by itself (.wasm, .wasm.br)
       check-built-module-paths.py --self-test
           the rule, on modules and packages made here

Exit 1: a member or a module holds such a path, one could not be read, a
member named as a module is no module, a declared package is not there, a
caller's list could not be taken, or nothing was found to read (nothing
was checked then).

Python's standard library only (run it with -I).
"""
import io
import os
import re
import shutil
import subprocess
import sys
import zipfile

# Every place is looked at, also one that begins inside another.
FIND = re.compile(rb'(?=/(?:Users|home)/[A-Za-z0-9._-]+/)')

MAGIC = b'\0asm'

SERVICE = 'runner'
LET_THROUGH = [
    ('/Users/%s/work/wasi-sdk/wasi-sdk/src/llvm-project/libcxxabi/src/private_typeinfo.cpp' % SERVICE,
     "the wasi-sdk's own release build (its C++ library, linked into a C++ service)"),
    ('/home/%s/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/' % SERVICE,
     'a ready-made module of an npm package: the crates it was built from'),
    ('/home/%s/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/' % SERVICE,
     "a ready-made module of an npm package: its compiler's own library"),
]

CALLERS_FORM = re.compile(r'/(?:Users|home)/[A-Za-z0-9._-]+/[^/]+/[^/]')

SHOWN_LENGTH = 120
SHOWN_PATHS = 3

NODE_UNBROTLI = ('const c=[];process.stdin.on("data",d=>c.push(d)).on("end",()=>'
                 'process.stdout.write(require("zlib").brotliDecompressSync(Buffer.concat(c))))')


def shown(data, at):
    """The text a member holds from `at` on, as far as it is printable."""
    end = at
    while end < len(data) and end - at < SHOWN_LENGTH and 0x20 < data[end] < 0x7f:
        end += 1
    return data[at:end].decode('ascii') + ('...' if end - at == SHOWN_LENGTH else '')


def callers_list(lines):
    """(entries, faults) of a caller's own list: a line each, the string, a tab, why."""
    entries, faults = [], []
    for number, line in enumerate(lines, 1):
        line = line.rstrip('\r\n')
        if not line.strip() or line.startswith('#'):
            continue
        form, tab, why = line.partition('\t')
        if not tab or not why.strip():
            faults.append('line %d: no reason after a tab' % number)
        elif not CALLERS_FORM.match(form):
            faults.append('line %d: the string is no path at least two parts under a home folder' % number)
        else:
            entries.append((form, why.strip()))
    return entries, faults


def places(data, more=()):
    """(refused, let through): the paths under a home folder in a member's bytes. Refused: each
    as the text found. Let through: each as the string it begins with, of LET_THROUGH or of
    `more` (a caller's own list)."""
    refused, passed = [], []
    for found in FIND.finditer(data):
        at = found.start()
        for form, _ in LET_THROUGH + list(more):
            if data.startswith(form.encode(), at):
                passed.append(form)
                break
        else:
            refused.append(shown(data, at))
    return refused, passed


class Unpacker:
    """Reads a .br member: with the `brotli` program, else with Node's zlib."""

    def __init__(self, brotli, node):
        self.commands = []
        if brotli:
            self.commands.append([brotli, '-d', '-c'])
        if node:
            self.commands.append([node, '-e', NODE_UNBROTLI])

    def __call__(self, data):
        """(the bytes, '') or (None, why not)."""
        why = 'no `brotli` program and no node here to unpack it with'
        for command in self.commands:
            try:
                done = subprocess.run(command, input=data, stdout=subprocess.PIPE,
                                      stderr=subprocess.PIPE, timeout=120)
            except (OSError, subprocess.TimeoutExpired) as e:
                why = '`%s` could not be run: %s' % (command[0], e)
                continue
            if done.returncode == 0:
                return done.stdout, ''
            why = '`%s` could not unpack it' % command[0]
        return None, why


class Findings:
    def __init__(self, more=(), named=''):
        self.more = list(more)  # a caller's own list: (string, why)
        self.named = named      # the file it came from
        self.packages = 0
        self.modules = 0
        self.others = set()  # where, of each member that is not named as a module
        self.refused = []   # (where, [path])
        self.unread = []    # a line each
        self.passed = {}    # string of LET_THROUGH: [places, {where}]

    def module(self, where, data, why=''):
        self.modules += 1
        if data is None:
            self.unread.append('%s: not read: %s' % (where, why))
            return
        if not data.startswith(MAGIC):
            self.unread.append('%s: not read: it does not begin as a module does' % where)
            return
        self.look(where, data)

    def other(self, where, data, why=''):
        """A member of a package that is not named as a module."""
        self.others.add(where)
        if data is None:
            self.unread.append('%s: not read: %s' % (where, why))
            return
        self.look(where, data)

    def look(self, where, data):
        refused, passed = places(data, self.more)
        if refused:
            self.refused.append((where, refused))
        for form in passed:
            entry = self.passed.setdefault(form, [0, set()])
            entry[0] += 1
            entry[1].add(where)

    def package(self, name, file, unpack):
        """Every member of one package. `file`: a path, or the package's bytes as a file."""
        self.packages += 1
        try:
            with zipfile.ZipFile(file) as archive:
                for entry in archive.infolist():
                    if entry.is_dir():
                        continue
                    member = entry.filename
                    where = '%s: %s' % (name, member)
                    data = archive.read(entry)
                    read = unpack(data) if member.endswith('.br') else (data, '')
                    if member.endswith(('.wasm', '.wasm.br')):
                        self.module(where, *read)
                    else:
                        self.other(where, *read)
        except (OSError, zipfile.BadZipFile) as e:
            self.unread.append('%s: not read: %s' % (name, e))

    def counted(self, wheres):
        """'2 module(s)', or '2 member(s)' where one of them is not named as a module."""
        return '%d %s' % (len(wheres),
                          'member(s)' if self.others.intersection(wheres) else 'module(s)')

    def report(self, say=print):
        """Says what was found; the exit code."""
        for where, paths in self.refused:
            say('%s: %d place(s)' % (where, len(paths)))
            different = sorted(set(paths))
            for path in different[:SHOWN_PATHS]:
                say('    %s' % path)
            if len(different) > SHOWN_PATHS:
                say('    and %d other path(s)' % (len(different) - SHOWN_PATHS))
        for line in self.unread:
            say(line)
        if self.refused or self.unread:
            say('')
        own = [self.passed[form] for form, _ in LET_THROUGH if form in self.passed]
        if own:
            among = set().union(*(entry[1] for entry in own))
            say('let through: %d place(s) in %s, each under the account of a public build service '
                'and in a file this build did not compile:'
                % (sum(entry[0] for entry in own), self.counted(among)))
            for form, why in LET_THROUGH:
                if form in self.passed:
                    count, wheres = self.passed[form]
                    say('  %d in %s: %s' % (count, self.counted(wheres), form))
                    say('      %s' % why)
        theirs = [self.passed[form] for form, _ in self.more if form in self.passed]
        if theirs:
            among = set().union(*(entry[1] for entry in theirs))
            say("let through by the caller's own list (%s): %d place(s) in %s:"
                % (self.named, sum(entry[0] for entry in theirs), self.counted(among)))
            for form, why in self.more:
                if form in self.passed:
                    count, wheres = self.passed[form]
                    say('  %d in %s: %s' % (count, self.counted(wheres), form))
                    say('      %s' % why)
        size = '%d module(s)' % self.modules
        if self.others:
            size += ' and %d other member(s)' % len(self.others)
        if self.packages:
            size += ' of %d package(s)' % self.packages
        if self.refused:
            say('check-built-module-paths: %d of %s hold a path under a home folder.'
                % (len(self.refused), size))
            others = sum(where in self.others for where, _ in self.refused)
            if others < len(self.refused):
                say('A package publishes its modules: build the module through '
                    'tools/without-machine-paths.sh,')
                say('as the top CMakeLists.txt builds a client plugin '
                    '(PSIBASE_WITHOUT_MACHINE_PATHS). A rule')
                say('that does go through it renames nothing where RUSTFLAGS is set or a cargo '
                    'configuration')
                say('file gives the target its own rustflags.')
            if others:
                say('A package publishes every file it carries. One that is no module is mended')
                say('where it is made: the rule or the tool that writes it names no folder of the')
                say('machine (the pages of the book: `src` of doc/book.toml.in is a path from the')
                say("repository's top).")
        if self.unread:
            say('check-built-module-paths: %d module(s), other member(s) or package(s) could not '
                'be read (named above): what was not read has not passed.' % len(self.unread))
        if self.refused or self.unread:
            return 1
        if not self.modules and not self.others:
            say('check-built-module-paths: no module and no other member was found: nothing was '
                'checked')
            return 1
        say('check-built-module-paths: %s: none holds a path under a home folder' % size)
        return 0


def read_declared(path):
    """The package files a build declares: a file's name a line."""
    with open(path) as f:
        return [line.strip() for line in f if line.strip()]


def package_files(present, declared=None):
    """(read, not declared, missing) of a directory's .psi files. All are read; or, given the names
    a build declares, those: `missing` is then the declared names the directory does not hold."""
    present = sorted(present)
    if declared is None:
        return present, [], []
    return ([file for file in present if file in declared],
            [file for file in present if file not in declared],
            sorted(set(declared) - set(present)))


def check(paths, declared, unpack, say=print, more=(), named=''):
    found = Findings(more, named)
    for path in paths:
        if os.path.isdir(path):
            present = [file for file in os.listdir(path) if file.endswith('.psi')]
            read, undeclared, missing = package_files(present, declared)
            for file in read:
                found.package(file, os.path.join(path, file), unpack)
            for file in missing:
                found.unread.append('%s: declared by this build and not in %s: the build did not make it'
                                    % (file, path))
            if undeclared:
                say('(%d other .psi file(s) of %s are not declared by this build: not read)'
                    % (len(undeclared), path))
        elif path.endswith('.psi'):
            found.package(os.path.basename(path), path, unpack)
        else:
            try:
                with open(path, 'rb') as f:
                    data = f.read()
            except OSError as e:
                found.module(path, None, str(e))
                continue
            found.module(path, *(unpack(data) if path.endswith('.br') else (data, '')))
    return found.report(say)


def self_test():
    person = 'some' + 'body'  # put together here so that this file holds no such path
    done = []

    def case(name, passed):
        done.append(bool(passed))
        print('%s %s' % ('ok  ' if passed else 'FAIL', name))

    def leb(number):
        out = b''
        while True:
            byte, number = number & 0x7f, number >> 7
            out += bytes([byte | (0x80 if number else 0)])
            if not number:
                return out

    def module(*texts):
        """A module made here: the header, and a custom section `note` that holds the texts."""
        body = b'\x04note' + b'\0'.join(text.encode() for text in texts)
        return b'\0asm\x01\0\0\0' + b'\0' + leb(len(body)) + body

    def stored(data):
        """`data` as a Brotli stream that packs nothing (one stored block, then the end)."""
        return (((len(data) - 1) << 4) | (1 << 20)).to_bytes(3, 'little') + data + b'\x03'

    def unstore(data):
        return data[3:-1], ''

    def package(members):
        file = io.BytesIO()
        with zipfile.ZipFile(file, 'w') as archive:
            for name, data in members:
                archive.writestr(name, data)
        file.seek(0)
        return file

    def run(members, unpack=unstore):
        found, lines = Findings(), []
        found.package('Made.psi', package(members), unpack)
        return found.report(lines.append), found, lines

    planted = '/Users/%s/work/checkout/rust/psibase/src/native.rs' % person
    in_cargo = '/home/%s/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/serde-1.0.0/src/lib.rs' % person
    renamed = ['/cargo/registry/src/index.crates.io-1949cf8c6b5b557f/serde-1.0.0/src/lib.rs',
               '/psibase/rust/psibase/src/native.rs',
               '/psibase-build/packages/user/target/wasm32-wasip1/release/build/x/out/generated.rs',
               '/rustc/0ef1bc386/library/core/src/str/mod.rs']
    sdk, crates, library = (form for form, _ in LET_THROUGH)

    case('a module with a planted path is refused, and the path is named',
         places(module('a', planted, 'b')) == ([planted], []))
    case("a person's cargo home is refused",
         places(module(in_cargo)) == ([in_cargo], []))
    case('a module whose paths are renamed passes',
         places(module(*renamed)) == ([], []))
    case('what is no path under a home folder passes',
         places(module('/home/', '/Users/%s' % person, '<home>/work/', '$HOME/work/', 'home/%s/' % person,
                       '/Users//x/', '/homes/%s/' % person)) == ([], []))
    case('two paths with nothing between them are two places',
         len(places(module(planted + in_cargo))[0]) == 2)
    for form in (sdk, crates + 'wasmparser-0.1.0/src/lib.rs', library + 'core/src/fmt/mod.rs'):
        case('let through: %s' % form,
             places(module(form)) == ([], [next(f for f, _ in LET_THROUGH if form.startswith(f))]))
    for other in ('/Users/%s/work/wasi-sdk/wasi-sdk/src/llvm-project/libcxxabi/src/cxa_exception.cpp' % SERVICE,
                  '/Users/%s/work/checkout/rust/psibase/src/native.rs' % SERVICE,
                  '/home/%s/work/checkout/rust/psibase/src/native.rs' % SERVICE,
                  '/home/%s/.cargo/bin/cargo' % SERVICE,
                  '/home/%s/.rustup/toolchains/nightly-x86_64-unknown-linux-gnu/lib/rustlib/src/rust/library/core/src/fmt/mod.rs' % SERVICE):
        case('refused, though under the build service: %s' % other,
             places(module(other)) == ([other], []))
    case("a person's path right behind one that is let through is refused",
         places(module(sdk + planted)) == ([planted], [sdk]))
    case("a person's path inside a build service's path is refused",
         places(module('/Users/%s' % SERVICE + planted))[0][-1:] == [planted])

    upstream = '/home/%s/.cargo/registry/src/github.com-1ecc6299db9ec823/brotli-5.0.0/' % person
    theirs = [(upstream, 'a ready-made module of a public package')]
    case("a caller's string lets its own path through, and only with the list",
         places(module(upstream + 'src/enc/mod.rs'), theirs) == ([], [upstream])
         and places(module(upstream + 'src/enc/mod.rs')) == ([upstream + 'src/enc/mod.rs'], []))
    case("a caller's string lets no other path of that person through",
         places(module(in_cargo, planted), theirs) == ([in_cargo, planted], []))
    case("a caller's list: the string, a tab, why; empty lines and lines that begin with # are skipped",
         callers_list(['# ours\n', '\n', upstream + '\t a ready-made module\n'])
         == ([(upstream, 'a ready-made module')], []))
    for name, line in (('no tab', upstream + ' a reason'),
                       ('no reason', upstream + '\t  '),
                       ('a whole home folder', '/home/%s/\twhy' % person),
                       ('one part under a home folder', '/home/%s/work/\twhy' % person),
                       ('a path under no home folder', '/opt/%s/a/b\twhy' % person)):
        entries, faults = callers_list([line])
        case("a caller's line is a fault: %s" % name, entries == [] and len(faults) == 1)
    found, lines = Findings(theirs, 'their-list.txt'), []
    found.package('Made.psi', package([('site/made/sdk/brotli.wasm', module(upstream + 'src/lib.rs')),
                                       ('service/made.wasm', module(sdk))]), unstore)
    code = found.report(lines.append)
    case("a caller's entries are reported apart from the three, under the file's name",
         code == 0 and any(line.startswith("let through by the caller's own list (their-list.txt): 1 place(s) in 1 module(s)")
                           for line in lines)
         and any(line.startswith('let through: 1 place(s) in 1 module(s), each under the account of a public build')
                 for line in lines))

    clean = [('service/made.wasm', module(*renamed)),
             ('data/made/ready.wasm', module(sdk, crates + 'x/src/lib.rs'))]
    page = '<a href="https://github.com/gofractally/psibase/edit/main/%s" title="Suggest an edit">'
    in_book = '/Users/%s/work/checkout/doc/src/README.md' % person
    code, found, lines = run(clean + [
        ('meta.json', b'{"name":"Made"}'),
        ('site/made/', b''),
        ('site/made/index.html', (page % 'doc/src/README.md').encode()),
        ('site/made/guide/page.html.br', stored((page % 'doc/src/guide/page.md').encode()))])
    case('a package of clean modules and clean other members passes; a folder is no member',
         code == 0 and found.modules == 2 and len(found.others) == 3
         and sum(entry[0] for entry in found.passed.values()) == 2
         and any(sdk in line for line in lines)
         and lines[-1] == ('check-built-module-paths: 2 module(s) and 3 other member(s) of '
                           '1 package(s): none holds a path under a home folder'))
    code, found, lines = run(clean + [('site/made/index.html', (page % in_book).encode())])
    case('a member that is no module and holds a path is refused: the member and the path are '
         'named',
         code == 1 and found.refused == [('Made.psi: site/made/index.html', [in_book + '"'])]
         and any(line == '    ' + in_book + '"' for line in lines)
         and any('One that is no module is mended' in line for line in lines)
         and not any('without-machine-paths' in line for line in lines))
    code, found, lines = run(clean + [
        ('site/made/guide/page.html.br', stored((page % in_book).encode()))])
    case('so is a packed one',
         code == 1
         and found.refused == [('Made.psi: site/made/guide/page.html.br', [in_book + '"'])])
    code, found, lines = run(clean + [('site/made/index.html.br', stored(b'<html>'))],
                             Unpacker(None, None))
    case('a packed member that is no module and that nothing here can unpack is not passed',
         code == 1 and not found.refused and len(found.unread) == 1
         and 'index.html.br: not read' in found.unread[0])
    code, found, lines = run([('service/made.wasm', module(sdk)),
                              ('site/made/ready.js', (crates + 'x/src/lib.rs').encode())])
    case('a string that is let through is let through in a member that is no module too',
         code == 0 and any(line.startswith('let through: 2 place(s) in 2 member(s), each under')
                           for line in lines)
         and any(line == '  1 in 1 module(s): ' + sdk for line in lines)
         and any(line == '  1 in 1 member(s): ' + crates for line in lines))
    code, found, lines = run(clean + [('site/made/plugin.wasm', module(planted)),
                                      ('site/made/client/client-plugin.wasm.br', stored(module(in_cargo, planted)))])
    case('a package with a planted module is refused: the member and the path are named',
         code == 1 and [where for where, _ in found.refused]
         == ['Made.psi: site/made/plugin.wasm', 'Made.psi: site/made/client/client-plugin.wasm.br']
         and any(line == '    ' + planted for line in lines) and any(line == '    ' + in_cargo for line in lines))
    code, found, lines = run(clean + [('site/made/plugin.wasm.br', stored(module(*renamed)))], Unpacker(None, None))
    case('a packed module that nothing here can unpack is not passed',
         code == 1 and not found.refused and len(found.unread) == 1 and 'plugin.wasm.br: not read' in found.unread[0])
    code, found, lines = run(clean + [('site/made/plugin.wasm', b'This file is stored compressed.'),
                                      ('site/made/client/client-plugin.wasm.br', stored(planted.encode()))])
    case('a member named as a module whose bytes are no module is not passed, packed or not',
         code == 1 and not found.refused and len(found.unread) == 2
         and all('not read: it does not begin as a module does' in line for line in found.unread))
    code, found, lines = run([('site/made/index.html', b'<html>')])
    case('a package with no module is held to its other members',
         code == 0 and found.modules == 0 and len(found.others) == 1)
    code, found, lines = run([])
    case('a package with no member: nothing was checked, and that is no pass',
         code == 1 and found.modules == 0 and not found.others)
    found, lines = Findings(), []
    found.package('Made.psi', io.BytesIO(b'no package'), unstore)
    case('a file that is no package is not passed', found.report(lines.append) == 1 and len(found.unread) == 1)

    case('with a list of declared packages: the others are not read, and one that is not there is told',
         package_files(['B.psi', 'A.psi', 'Old.psi'], ['A.psi', 'B.psi', 'C.psi'])
         == (['A.psi', 'B.psi'], ['Old.psi'], ['C.psi'])
         and package_files(['B.psi', 'A.psi']) == (['A.psi', 'B.psi'], [], []))

    whole = module(planted) * 40
    for name, program in (('the `brotli` program', Unpacker(shutil.which('brotli'), None)),
                          ("Node's zlib", Unpacker(None, shutil.which('node')))):
        if program.commands:
            case('%s unpacks a module packed here' % name, program(stored(whole)) == (whole, ''))
        else:
            print('-    %s is not on this machine: not tried' % name)
    case('a program that is not there is said, not passed over',
         Unpacker(os.path.join(os.sep, 'no', 'such', 'program'), None)(stored(whole))[0] is None)

    print('%d of %d cases passed' % (sum(done), len(done)))
    return 0 if all(done) else 1


def main(argv):
    if argv[1:] == ['--self-test']:
        return self_test()
    options, paths = {}, []
    arguments = argv[1:]
    while arguments:
        argument = arguments.pop(0)
        if argument in ('--declared', '--let-through', '--brotli', '--node') and arguments:
            options[argument] = arguments.pop(0)
        elif argument.startswith('-'):
            paths = []
            break
        else:
            paths.append(argument)
    directory = len(paths) == 1 and os.path.isdir(paths[0])
    if not paths or ('--declared' in options and not directory):
        sys.stderr.write(__doc__)
        return 2
    try:
        declared = read_declared(options['--declared']) if '--declared' in options else None
    except OSError as e:
        print('check-built-module-paths: the list of declared packages could not be read (%s); '
              'nothing was checked' % e)
        return 1
    more, named = [], options.get('--let-through', '')
    if named:
        try:
            with open(named) as f:
                more, faults = callers_list(f)
        except (OSError, UnicodeDecodeError) as e:
            more, faults = [], [str(e)]
        if faults:
            for fault in faults:
                print('%s: %s' % (named, fault))
            print("check-built-module-paths: the caller's list could not be taken; nothing was checked")
            return 1
    unpack = Unpacker(options.get('--brotli') or shutil.which('brotli'),
                      options.get('--node') or shutil.which('node'))
    return check(paths, declared, unpack, more=more, named=named)


if __name__ == '__main__':
    sys.exit(main(sys.argv))

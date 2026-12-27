#!/usr/bin/env python3
"""Fails when a kept file still names something tools/basesdk/removed-paths.txt removed,
in a way that breaks a build, a test list or a link; and when a plugin lets a caller
through by the name of an account that no package of the tree makes, or that a chain with
the plugin may be without.

One line for each finding: file:line: [rule] what is named. Exit 1 if there is any.

What is looked at, and the rule each finding carries:

  the list itself   still-tracked   a listed path that git still tracks (apply-removals.py)
  cmake files       cmake-subdir    add_subdirectory of a removed folder
                    cmake-path      a file or folder under a removed path (package sources,
                                    page lists, include folders, manifests of a test)
                    cmake-test      add_usr_/add_sys_cargo_psibase_test of a removed package
                    cmake-target    add_dependencies on a removed package's target
                    target-gone     a target that a kept file declared for something
                                    removed, named still and declared nowhere now
                    cmake-crate     a removed crate after -p, or in a list of crates
                    cmake-workspace `yarn workspace <removed workspace>`
                    package-decl    psibase_package(NAME <removed package>)
                    package-source  a package that takes a file a removed crate or a
                                    removed package's service makes (no path names it)
                    package-dep     PACKAGE_DEPENDS that names a removed package (a kept
                                    package's dependencies, and the package sets)
                    package-unknown PACKAGE_DEPENDS that names a package no build list
                                    declares
                    package-index   write_package_index that names a removed package
                    package-file    <removed package>.psi in a list of files
  Cargo.toml        cargo-member    members / exclude of a workspace
                    cargo-path      path = "..." and any other path into a removed folder
                    cargo-dep       <name>.workspace = true for a path that is removed
                    cargo-profile   [profile.*.package.<removed crate>]
                    package-dep     [package.metadata.psibase.dependencies]
                    package-unknown the same list, naming a package no build list declares
  APPS.toml         apps-toml       path of an app; `needs` an app the file no longer has
  package.json      yarn-workspace  the workspaces list
                    yarn-dep        a dependency on a removed workspace
  documents         doc-link        a link to a removed file, in a SUMMARY.md, in a
                                    README.md under doc/ or docs/, and in the top README.md
  tests, scripts,   package-asked   a package handed by name to a chain's boot or install
  walks                             list, which no build list declares
  plugins           caller-unmade   an account's name by which a plugin lets a caller
                                    through (a list of callers, a comparison with who
                                    calls) and that no package makes
                    caller-apart    such a name that is made, but by no package the
                                    plugin's own package reaches, and that the package
                                    BaseNames does not hold
  the held names    held-unused     a name of the package BaseNames that nothing answers to
                    held-unlisted   BaseNames, not named by Minimal or by the package index
  everything else   script-path     a tool, a script or a test that names a removed path
                    source-path     source code that does (an include, a file read)
                    data-path       a data file a tool reads that does
  with --locks      yarn-lock       yarn.lock / .pnp.cjs still hold a removed workspace
                                    (mended by `yarn install`, not by hand)

A removed thing is known by its PATH (the list) and by its NAMES: the crates, packages and
yarn workspaces of a removed folder, read from the folder's own files as they were in the
newest commit that had them (the commit being merged, if a merge is open), plus the names
the list states ("#= ..."). A name that something kept also carries is not a removed name.
A package is also known by its folder: packages/<group>/<Name>/ is the package <Name>, and
that name stays a removed name while no kept folder has it, whatever still declares it: a
package block left in a build list for a folder that is gone is the finding (package-decl),
not a reason to keep the name. A package block takes its modules from the build's outputs
and names no path of the source tree for them, so a block is also read for what MAKES its
files: ${<Workspace>_OUTPUT_FILE_<crate>}, <crate>.wasm, <Package>.wasm and R<Package>.wasm.
When that is removed, the block is a finding (package-source) and the package it declares
is a removed name too, under whatever name it is declared.

A package is DECLARED by a build list, in one of three ways: psibase_package(NAME <Name>);
cargo_psibase_package(PATH <folder>), whose package is the one <folder>/Cargo.toml names
(package-name; the crate's name without one); and a tool's run that writes <Name>.psi
under --name <Name>. Every name in a dependency list must be declared (package-unknown),
whether the list is a set's (a set is a package that is only such a list), a package
block's or a package manifest's: a list that names a package nothing makes cannot be
installed. A package that only a manifest names, and no build list packages, is not
declared. A removed name in a list is the package-dep finding and is not said a second
time; a name made of a variable is not known by reading. Build lists and manifests under
doc/, docs/ and external/ are examples and other projects: they declare nothing here and
their lists are not read.

A test, a live script or a walk ASKS a chain for packages by name, and a chain cannot boot
with, or install, a package nothing makes. The names are read where they are written out,
on one line or over many, in these forms (package-asked):

  Rust     #[psibase::test_case(packages("A", ...))]; TestChain::boot(n, &["A", ...]);
           Net::with(n, &[...]); .boot_with(.., &[...]); booted(...);
           .install_local(&[...]); package_file("A")
  C++      DefaultTestChain t{{"A", ...}} and t({"A", ...}); the list that
           DefaultTestChain::defaultPackages() returns; packages.push_back("A") and
           packageNames{"A"}; .boot({"A", ...}); DirectoryRegistry(dir).get("A")
  Python   packages=[...], as an argument or a variable; install_local([...]);
           boot(node, [...]); add_argument('--packages' or '--install', default=[...]);
           for package in [...]; .depends('A') of a package the test makes itself
  Python, and walks (.mjs .cjs .js .ts .mts)
           a command line of the psibase tool: a list, or a call's arguments, that begins
           with "install" or "boot" and has an option or a spread in it; the names are its
           quoted words, but for the word after an option that takes a value

A name is a quoted word of letters and digits that begins with a capital. Each must be a
declared package. In a Rust test a package that a Cargo.toml of the tree states is taken as
there too (cargo-psibase packages a test's own crates), and in a Python test so is a package
the file makes itself (TestPackage('A')). A removed package is not there, whatever still
declares it: a block left in a build list, or, with --as-if-removed, the block of a package
that has not left yet. NOT READ, because the name is not written where it is handed over: a
list kept under another name, a name made of parts, a helper of one test file that hands its
argument on, and a shell script's command line, whose words are not quoted. The files under
doc/, docs/ and external/ are not read, nor this check's own.

A PLUGIN lets a caller through BY THE NAME of its account, with no question to the person.
The name must then be an account that a package of the tree makes: a name nothing makes is
anybody's to register (accounts gives a name of 8 characters or more to whoever asks), and
the right comes with the name. Read are the Rust sources under a folder named plugin or
client-plugin, but for its tests folders, in these forms (caller-unmade):

  the list handed to assert_authorized_with_whitelist or is_authorized_with_whitelist
  whitelist = [...] of an `authorized` attribute
  the list handed to a plugin's own helper: assert_caller and check_caller (the first
  argument), get_assert_top_level_app (the second)
  a constant list of names whose own name ends in CALLERS
  a comparison of who calls with one fixed name (`get_sender() != "home"`,
  `calling_app()? != card::LANDING`); the name is read as a list's constant is, or from
  the file of that module's name in the client plugin runtime

A name is what is quoted in the list. A constant written there is read where the file or
its crate defines it, and so is a function without arguments that the file defines; a list
that is one variable is read where it is set, a few lines above. The finding is at the line
the name is written on. An entry
that is no fixed name (the app that is open, the plugin's own account) is not one. An
account is MADE by: SERVICE and ACCOUNTS of a package block; a newAccount action of the
file its POSTINSTALL names; and, for a package cargo-psibase builds, each of its service
crates (the name its service macro states in src/lib.rs, else the crate's name), its
`accounts = [...]` and a newAccount action of a `postinstall` in its manifests. An account
that only a removed package makes is not made. NOT READ: a list built while the plugin
runs, or kept in another crate; the hosts (the broker, the terminal client, the
supervisor's TypeScript); services, which the chain tells who calls.

A name that is made must also be THERE on a chain that has the plugin (caller-apart): made
by a package that the plugin's own package names, itself or through what it names, or held
by the package BaseNames, which the smallest set names. The plugin's package is the one
whose block or manifest carries the plugin's crate, else the package of its folder, else the
package that the nearest manifest above states (it reaches what that manifest names). A
plugin in no package passes with held names only. A name beginning `x-` is passed: accounts
gives that prefix to nobody who asks, and its package is a node's own, which no package of a
chain names.

BaseNames is the package of THE HELD NAMES: accounts without a service that the smallest set
makes, so that a name code answers to is the network's on every chain. Its list is held both
ways. A name on it must be answered to (held-unused): by a plugin, in one of the forms
above, or by a file that the comment lines above the name in its block cite (a path; a
`:line` after it is for the reader) and that holds the name between quotes. THAT IS THE
LIMIT FOR PAGES: TypeScript is not read, so a name that only pages answer to is on the list
by hand, and the rule checks no more than that a cited file still holds the name. A line
`# KEPT: <why>` among those lines keeps a name that nothing answers to, by decision. And
the package must be named by Minimal and by the list the package index is made from
(held-unlisted): the sets with ReservedNames hold these names, and their look-alike
spellings, only because that tool is given every package file on that list.

--callers prints the findings of these four rules alone (it reads the build lists, the
manifests and the plugins only, and knows no removed package), and after them REPORTS that
are no findings. (held), (prefix): each place that passes by BaseNames or by `x-` alone,
with the sets (a package block that is only a list) that have the plugin and no other maker
of the account. (caller-compared): a comparison whose name is not read. (held-cited): a
cited file that does not hold the name, while another answers to it. (held-kept): a name
kept by decision that nothing answers to.

A cmake TARGET is a removed name too, when a kept cmake file declared it by a plain name
(ExternalProject_Add, add_custom_target, add_executable, add_library) in lines that named
something removed, in that same commit, and no kept cmake file declares it now: the
declaration left with the app, and whatever still names the target (add_dependencies,
DEPENDS) no longer configures. A target declared under a name made of variables is not
known that way.

A line "#~ <kept file> <removed path>" in the list says that the file names the path and
that nothing breaks by it (a check that lists the folders it does not enter). Those are
passed over, with a note that counts them; only a path named by a script, a source or a
data file can be passed over that way, never an entry of a build list.

Not looked at: comments; prose and recorded evidence (*.md but for the document rule,
doc/, docs/, *.csv, *.html); lock files, except with --locks. A name in CODE (a link in a
page, an account a page shows) is not a finding of this check: it breaks no build. The one
exception is a name by which a plugin lets a caller through, and the list of the held names.

The whole tree is read with `git ls-files` and `git grep` only.

usage: check-tree.py [--pending-ok | --as-if-removed] [--locks] [--list FILE]
       check-tree.py --sets NAME[,NAME...]
       check-tree.py --callers
       check-tree.py --self-test

  --pending-ok      a listed path that is still tracked is passed over (with a note), and
                    so is everything that names it: for a tree where part of the list has
                    not been applied yet
  --as-if-removed   a listed path that is still tracked is treated as removed: what would
                    have to be mended if it left now
  --locks           also the lock-file rule
  --sets            reads the build lists and the manifests only: for each named package
                    (a set), every package it names and those name in turn, and whether
                    each is declared. Exit 1 when one is not.
  --callers         the caller rules and those of the held names alone, and their reports
                    (above). Exit 1 on a finding.
  --self-test       every rule on a small made-up input that must fail, and on its mended
                    form, which must pass

Exit: 0 clean, 1 findings, 2 usage or a list not in its format, 3 not a git checkout.
"""
import json
import os
import posixpath
import re
import subprocess
import sys

sys.dont_write_bytecode = True        # no __pycache__ beside the tools
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import removedlist  # noqa: E402

LIST_NAME = 'tools/basesdk/removed-paths.txt'

# Not looked at by the rules for scripts, source and data, each with its reason.
NOT_LOOKED_AT = [
    ('doc/', 'documents and recorded evidence: a mention there breaks nothing'),
    ('docs/', 'the same'),
    ('external/', "other projects' trees"),
    (LIST_NAME, 'the list itself'),
    ('.pnp.cjs', 'generated by yarn (see --locks)'),
    ('yarn.lock', 'generated by yarn (see --locks)'),
]
PROSE = ('.md', '.csv', '.tsv', '.html', '.htm', '.svg', '.hbs', '.lock', '.snap', '.map')
SCRIPTS = ('.py', '.sh', '.bash', '.zsh', '.mjs', '.cjs', '.js', '.jsx', '.ts', '.tsx', '.mts',
           '.rb', '.pl', '.yml', '.yaml')
DATA = ('.json', '.toml', '.txt', '.ini', '.cfg', '.conf', '.in', '.graphql')
TEST_PARTS = ('/test/', '/tests/', '/e2e/', '/live/', '/mock/', '/fixtures/')


class Finding:
    def __init__(self, path, line, rule, text, named=None):
        self.path, self.line, self.rule, self.text = path, line, rule, text
        self.named = named                 # the removed path a path rule found named

    def key(self):
        return (self.path, self.line, self.rule, self.text)

    def __str__(self):
        return '%s:%d: [%s] %s' % (self.path, self.line, self.rule, self.text)


class Context:
    """What is removed: the entries that count, and the names that left with them."""

    def __init__(self, entries, packages=(), crates=(), workspaces=()):
        self.entries = list(entries)
        self.packages = set(packages)
        self.crates = set(crates)
        self.workspaces = set(workspaces)
        self.targets = {}                  # a cmake target that left: where it was declared
        self.folders = set()               # the packages known by a removed folder's name
        for entry in self.entries:
            parts = entry.path.split('/')
            if entry.folder and len(parts) == 3 and parts[0] == 'packages':
                self.packages.add(parts[2])
                self.folders.add(parts[2])

    def covering(self, path):
        return removedlist.covering(self.entries, path) if path else None

    def resolve(self, bases, token):
        """The removed entry a path token reaches from one of the bases, with the path."""
        token = clean_token(token)
        if not token:
            return None, None
        for base in bases:
            path = join(base, token)
            if path and self.covering(path):
                return self.covering(path), path
        return None, None


def join(base, token):
    """`token` taken from the folder `base`, from the repository's top; None if outside."""
    path = posixpath.normpath(posixpath.join(base or '', token))
    if path == '.' or path.startswith('../') or path == '..' or path.startswith('/'):
        return None
    return path


def clean_token(token):
    token = token.strip().strip('"\'`<>()[]{},;')
    while token.startswith('/'):
        token = token[1:]
    token = re.sub(r'(/\*+)+$', '', token)      # folder/* and folder/**
    token = re.sub(r'[*?].*$', '', token)       # folder/*.hpp: the folder
    return token.rstrip('/.,:')


def folder_of(path):
    return posixpath.dirname(path)


# ---------------------------------------------------------------------------- cmake

def cmake_commands(text):
    """The commands of a cmake file: (name, line, [(argument, line, quoted)])."""
    commands = []
    i, line, n = 0, 1, len(text)
    while i < n:
        c = text[i]
        if c == '\n':
            line += 1
            i += 1
        elif c == '#':
            while i < n and text[i] != '\n':
                i += 1
        elif c.isalpha() or c == '_':
            j = i
            while j < n and (text[j].isalnum() or text[j] == '_'):
                j += 1
            name = text[i:j]
            k = j
            while k < n and text[k] in ' \t':
                k += 1
            if k >= n or text[k] != '(':
                i = j
                continue
            start = line
            i = k + 1
            depth = 1
            arguments = []
            while i < n and depth:
                c = text[i]
                if c == '\n':
                    line += 1
                    i += 1
                elif c in ' \t\r':
                    i += 1
                elif c == '#':
                    while i < n and text[i] != '\n':
                        i += 1
                elif c == '(':
                    depth += 1
                    i += 1
                elif c == ')':
                    depth -= 1
                    i += 1
                elif c == '"':
                    at = line
                    j = i + 1
                    while j < n and text[j] != '"':
                        if text[j] == '\\':
                            j += 1
                        elif text[j] == '\n':
                            line += 1
                        j += 1
                    arguments.append((text[i + 1:j], at, True))
                    i = j + 1
                else:
                    j = i
                    while j < n and text[j] not in ' \t\r\n()#"':
                        j += 1
                    if j < n and text[j] == '"':        # an unquoted start, a quoted end
                        j += 1
                        while j < n and text[j] != '"' and text[j] != '\n':
                            j += 1
                        j = min(j + 1, n)
                    arguments.append((text[i:j], line, False))
                    i = j
            commands.append((name, start, arguments))
        else:
            i += 1
    return commands


SOURCE_VARIABLES = {
    'CMAKE_CURRENT_SOURCE_DIR': '<here>', 'CMAKE_CURRENT_LIST_DIR': '<here>',
    'CMAKE_SOURCE_DIR': '<top>', 'ROOT_SOURCE_DIR': '<top>', 'PROJECT_SOURCE_DIR': '<top>',
}
KEYWORD = re.compile(r'^[A-Z][A-Z0-9_]+$')
TUPLE = re.compile(r'^([A-Za-z0-9_./-]+):([A-Za-z0-9_-]+)$')
PACKAGE_FOLDERS = ('packages/user', 'packages/system', 'packages/local')
CRATE_LISTS = re.compile(r'^add_.*(tests?|component|workspace)', re.I)
TARGET_COMMANDS = ('externalproject_add', 'add_custom_target', 'add_executable', 'add_library')
TARGET_WORD = re.compile(r'(?<![A-Za-z0-9_.+/{-])[A-Za-z_][A-Za-z0-9_.+-]*(?![A-Za-z0-9_.+/}-])')
OUTPUT_OF = re.compile(r'_OUTPUT_FILE_([A-Za-z0-9_]+)')
MODULE = re.compile(r'(?:^|[/}>])([A-Za-z0-9_-]+)'
                    r'(?:\.wasm|-schema\.json|\.schema\.json|\.query\.graphql)$')


def made_by(piece, ctx):
    """What makes the file `piece` names, in words, when that is removed; else None.
    ${Plugins_OUTPUT_FILE_<crate>} is a crate's output; <Package>.wasm and R<Package>.wasm
    (and their -schema.json) are the modules of a C++ package's services; <crate>.wasm is a
    cargo target folder's file."""
    for crate in OUTPUT_OF.findall(piece):
        for name in (crate, crate.replace('_', '-')):
            if name in ctx.crates:
                return 'the output of the removed crate %s' % name
    module = MODULE.search(piece)
    if not module:
        return None
    stem = module.group(1)
    for name in (stem, stem[1:] if stem.startswith('R') else ''):
        if name in ctx.packages:
            return 'a module of the removed package %s' % name
    for name in (stem, stem.replace('_', '-')):
        if name in ctx.crates:
            return 'the output of the removed crate %s' % name
    return None


def check_cmake(path, text, ctx, declared=None, targets=None, orphans=None):
    """The findings of one cmake file. With `declared` (a set), the names of the packages
    it declares with psibase_package and no file of a removed path, nor one that something
    removed makes, are added to it. With `orphans` (a set), the names of the packages it
    declares that take a file something removed makes are added to it. With `targets` (a
    dict), each target it declares by a plain name is put there with its line and with
    what the declaration's own lines name that is removed (None: nothing)."""
    found = []
    here = folder_of(path)
    variables = {}
    commands = cmake_commands(text)

    def expand(value, depth=0):
        def one(match):
            name = match.group(1)
            if name in SOURCE_VARIABLES:
                return SOURCE_VARIABLES[name]
            if name in variables and depth < 6:
                return expand(variables[name], depth + 1)
            return match.group(0)
        value = re.sub(r'\$\{([A-Za-z0-9_]+)\}', one, value)
        return value.replace('@ROOT_SOURCE_DIR@', '<top>')

    def path_of(piece):
        """(bases, token) for a piece of an argument, or None when it names no path."""
        if piece.startswith('<here>'):
            return [here], piece[len('<here>'):]
        if piece.startswith('<top>'):
            return [''], piece[len('<top>'):]
        cut = max(piece.rfind('}'), piece.rfind('>'), piece.rfind('@'))
        if cut >= 0:
            rest = piece[cut + 1:]
            return ([''], rest) if rest.startswith('/') else None
        return [here, '', 'packages', 'packages/user'], piece

    def add(line, rule, what):
        found.append(Finding(path, line, rule, what))

    for name, _, arguments in commands:
        if name == 'set' and len(arguments) == 2:
            variables[arguments[0][0]] = arguments[1][0]
    for name, start, arguments in commands:
        texts = [a[0] for a in arguments]
        before = len(found)
        # paths, anywhere
        for argument, line, _ in arguments:
            for piece in re.split(r'[;\s]+', expand(argument)):
                if not piece:
                    continue
                tuple_form = TUPLE.match(piece)
                if tuple_form and '::' not in piece and '/' not in tuple_form.group(1) \
                        and not piece.startswith('<'):
                    for folder in PACKAGE_FOLDERS:
                        entry, hit = ctx.resolve([folder], tuple_form.group(1))
                        if entry:
                            add(line, 'cmake-path', '%s is %s (removed: %s)'
                                % (piece, hit, entry.text))
                    continue
                if tuple_form and '/' in tuple_form.group(1) and not piece.startswith('<'):
                    piece = tuple_form.group(1)
                if '/' not in piece:
                    continue
                located = path_of(piece)
                if not located:
                    continue
                entry, hit = ctx.resolve(*located)
                if entry:
                    add(line, 'cmake-path', '%s (removed: %s)' % (hit, entry.text))
                package = re.search(r'/([A-Za-z0-9_]+)\.psi$', piece)
                if package and package.group(1) in ctx.packages:
                    add(line, 'package-file', '%s.psi (removed package)' % package.group(1))
        if name == 'psibase_package' and 'NAME' in texts[:-1]:
            own = texts[texts.index('NAME') + 1]
            for argument, line, _ in arguments:
                for piece in re.split(r'[;\s]+', expand(argument)):
                    maker = made_by(piece, ctx) if piece else None
                    if maker:
                        add(line, 'package-source', '%s takes %s (%s)'
                            % (own, piece.replace('<top>', '').replace('<here>', ''), maker))
            rules = [f.rule for f in found[before:]]
            if declared is not None and 'cmake-path' not in rules \
                    and 'package-source' not in rules:
                declared.add(own)
            if orphans is not None and 'package-source' in rules:
                orphans.add(own)
        # by command
        if name == 'add_subdirectory' and arguments:
            entry, hit = ctx.resolve([here], expand(texts[0]).replace('<here>/', ''))
            if entry:
                add(arguments[0][1], 'cmake-subdir', '%s (removed: %s)' % (hit, entry.text))
        if name in ('add_usr_cargo_psibase_test', 'add_sys_cargo_psibase_test') and arguments:
            group = 'packages/user' if 'usr' in name else 'packages/system'
            entry, hit = ctx.resolve([group], texts[0])
            if entry:
                add(arguments[0][1], 'cmake-test', '%s (removed: %s)' % (hit, entry.text))
        if name == 'add_dependencies':
            for argument, line, _ in arguments:
                base = re.sub(r'_(ext|js)$', '', argument)
                if base in ctx.packages:
                    add(line, 'cmake-target', '%s (a target of the removed package %s)'
                        % (argument, base))
        if name == 'psibase_package' and 'NAME' in texts[:-1]:
            at = texts.index('NAME') + 1
            if texts[at] in ctx.packages:
                add(arguments[at][1], 'package-decl', '%s (removed package)' % texts[at])
        if name == 'write_package_index':
            for argument, line, _ in arguments[3:]:
                if argument in ctx.packages:
                    add(line, 'package-index', '%s (removed package)' % argument)
        if 'PACKAGE_DEPENDS' in texts:
            at = texts.index('PACKAGE_DEPENDS') + 1
            while at < len(arguments):
                argument, line, quoted = arguments[at]
                if not quoted and KEYWORD.match(argument):
                    break
                dependency = argument.split('(')[0].strip()
                if dependency in ctx.packages:
                    add(line, 'package-dep', '%s (removed package)' % dependency)
                at += 1
        for at, (argument, line, quoted) in enumerate(arguments):
            if argument == '-p' and at + 1 < len(arguments):
                crate = texts[at + 1].split('@')[0]
                if crate in ctx.crates:
                    add(arguments[at + 1][1], 'cmake-crate', '-p %s (removed crate)' % crate)
            if argument == 'workspace' and at and texts[at - 1] == 'yarn' \
                    and at + 1 < len(arguments) and texts[at + 1] in ctx.workspaces:
                add(arguments[at + 1][1], 'cmake-workspace',
                    'yarn workspace %s (removed)' % texts[at + 1])
        if CRATE_LISTS.match(name):
            for at, (argument, line, quoted) in enumerate(arguments):
                if argument in ctx.crates and not (at and texts[at - 1] == '-p'):
                    add(line, 'cmake-crate', '%s (removed crate)' % argument)
        declares = name.lower() in TARGET_COMMANDS and arguments and '$' not in texts[0]
        if targets is not None and declares:
            named = found[before].text if len(found) > before else None
            if named or texts[0] not in targets:
                targets[texts[0]] = (path, start, named)
        if ctx.targets:
            for at, (argument, line, _) in enumerate(arguments):
                if at == 0 and declares:
                    continue
                for word in TARGET_WORD.findall(argument):
                    if word in ctx.targets:
                        add(line, 'target-gone', '%s (a target of something removed, '
                            'declared nowhere now; it was declared in %s)'
                            % (word, ctx.targets[word]))
    return found


def gone_targets(before, now, rev=None):
    """{target: where it was declared}: the targets declared `before` in lines that named
    something removed, and that nothing declares `now`."""
    gone = {}
    for target, (path, line, named) in before.items():
        if named and target not in now:
            gone[target] = '%s:%d%s, whose lines named %s' \
                % (path, line, ' of %s' % rev[:10] if rev else '', named)
    return gone


# ---------------------------------------------------------------------------- cargo

SECTION = re.compile(r'^\s*\[+\s*([^\]]+?)\s*\]+\s*$')
STRING = re.compile(r'"((?:[^"\\]|\\.)*)"')
DEPENDENCY_SECTIONS = re.compile(r'(^|\.)(dev-|build-)?dependencies$')


def toml_lines(text):
    """(line number, text without its comment) for each line that says something."""
    for number, raw in enumerate(text.split('\n'), 1):
        line, quoted = [], False
        for at, c in enumerate(raw):
            if c == '"' and (at == 0 or raw[at - 1] != '\\'):
                quoted = not quoted
            if c == '#' and not quoted:
                break
            line.append(c)
        line = ''.join(line).rstrip()
        if line.strip():
            yield number, line


def manifest_names(text):
    """(crate name, psibase package name) of a Cargo.toml; either may be None."""
    crate = package = None
    section = ''
    for _, line in toml_lines(text):
        head = SECTION.match(line)
        if head:
            section = head.group(1)
            continue
        named = re.match(r'\s*name\s*=\s*"([^"]+)"', line)
        if named and section == 'package' and crate is None:
            crate = named.group(1)
        named = re.match(r'\s*package-name\s*=\s*"([^"]+)"', line)
        if named and section.startswith('package.metadata.psibase'):
            package = named.group(1)
    return crate, package


def check_cargo(path, text, ctx):
    """A Cargo.toml. Also returns the workspace dependencies it declares by removed paths."""
    found = []
    here = folder_of(path)
    section = ''
    array = None
    seen = set()

    def add(line, rule, what):
        if (line, what) not in seen:
            seen.add((line, what))
            found.append(Finding(path, line, rule, what))

    for number, line in toml_lines(text):
        head = SECTION.match(line)
        if head and array is None:
            section = head.group(1)
            profile = re.match(r'profile\.[^.]+\.package\.(.+)$', section)
            if profile and profile.group(1).strip('"') in ctx.crates:
                add(number, 'cargo-profile', '%s (removed crate)' % profile.group(1).strip('"'))
            continue
        opened = re.match(r'\s*(members|exclude|default-members)\s*=\s*\[', line)
        if opened and section == 'workspace':
            array = opened.group(1)
        if array:
            for value in STRING.findall(line):
                entry, hit = ctx.resolve([here], value)
                if entry:
                    add(number, 'cargo-member', '%s: %s (removed: %s)' % (array, hit, entry.text))
            if ']' in line:
                array = None
            continue
        paths = re.findall(r'\bpath\s*=\s*"([^"]+)"', line)
        for value in STRING.findall(line):
            if value not in paths and '/' not in value and not value.startswith('..'):
                continue
            if re.match(r'^[a-z][a-z0-9+.-]*://', value):
                continue
            entry, hit = ctx.resolve([here], value)
            if entry:
                add(number, 'cargo-path', '%s (removed: %s)' % (hit, entry.text))
        key = re.match(r'\s*"?([A-Za-z0-9_-]+)"?\s*(=|\.)', line)
        if key and section.startswith('package.metadata.psibase') \
                and section.endswith('dependencies') and key.group(1) in ctx.packages:
            add(number, 'package-dep', '%s (removed package)' % key.group(1))
        if key and DEPENDENCY_SECTIONS.search(section) and 'workspace' in line \
                and re.search(r'workspace\s*=\s*true', line) \
                and key.group(1) in ctx.crates:
            add(number, 'cargo-dep', '%s.workspace = true (removed crate)' % key.group(1))
    return found


# ---------------------------------------------------------------------------- packages

NOT_DECLARING = ('doc/', 'docs/', 'external/')


def cmake_packages(path, text):
    """What one cmake file says of packages: the names it declares [(name, line)], with
    psibase_package or by a tool's run that writes <Name>.psi under --name <Name>; the
    folders it has cargo-psibase package [(folder, line, the name of the OUTPUT file)];
    and each entry of a PACKAGE_DEPENDS list [(the block's package, the name, line)]."""
    here = folder_of(path)
    blocks, built, named = [], [], []
    for name, _, arguments in cmake_commands(text):
        texts = [a[0] for a in arguments]
        own = None
        if name == 'psibase_package' and 'NAME' in texts[:-1]:
            at = texts.index('NAME') + 1
            own = texts[at]
            blocks.append((own, arguments[at][1]))
        if name == 'cargo_psibase_package' and 'PATH' in texts[:-1]:
            at = texts.index('PATH') + 1
            folder = join(here, re.sub(r'^\$\{CMAKE_CURRENT_(SOURCE|LIST)_DIR\}/', '', texts[at]))
            stem = None
            if 'OUTPUT' in texts[:-1]:
                stem = re.search(r'([A-Za-z0-9_-]+)\.psi$', texts[texts.index('OUTPUT') + 1])
            built.append((folder, arguments[at][1], stem.group(1) if stem else None))
        for at, argument in enumerate(texts[:-1]):
            made = texts[at + 1]
            if argument == '--name' and any(t.endswith('/%s.psi' % made) for t in texts):
                blocks.append((made, arguments[at + 1][1]))
        if 'PACKAGE_DEPENDS' in texts:
            at = texts.index('PACKAGE_DEPENDS') + 1
            while at < len(arguments):
                argument, line, quoted = arguments[at]
                if not quoted and KEYWORD.match(argument):
                    break
                named.append((own, argument.split('(')[0].strip(), line))
                at += 1
    return blocks, built, named


def manifest_package(text):
    """(the package a Cargo.toml names or None, its crate, [(name, line)] of its own
    dependency list)."""
    crate, package = manifest_names(text)
    named, section = [], ''
    for number, line in toml_lines(text):
        head = SECTION.match(line)
        if head:
            section = head.group(1)
            continue
        key = re.match(r'\s*"?([A-Za-z0-9_-]+)"?\s*(=|\.)', line)
        if key and section.startswith('package.metadata.psibase') \
                and section.endswith('dependencies'):
            named.append((key.group(1), number))
    return package, crate, named


class Packages:
    """The packages the build lists declare, and every list that names packages."""

    def __init__(self):
        self.declared = {}                 # a package a build list makes: where
        self.stated = {}                   # a package only a manifest names: the manifest
        self.named = []                    # (the list's package, the name, file, line)


def packages_of(cmake, manifests):
    """`cmake`: [(path, text)] of the cmake files; `manifests`: {path: text} of the
    Cargo.toml files. Those under doc/, docs/ and external/ are not read."""
    graph = Packages()
    built = set()
    for path, text in cmake:
        if path.startswith(NOT_DECLARING) or text is None:
            continue
        blocks, cargo, named = cmake_packages(path, text)
        for name, line in blocks:
            if '$' not in name:
                graph.declared.setdefault(name, '%s:%d' % (path, line))
        for folder, line, stem in cargo:
            manifest = folder + '/Cargo.toml' if folder else None
            name = stem
            if manifests.get(manifest) is not None:
                crate, package = manifest_names(manifests[manifest])
                built.add(manifest)
                name = package or crate or stem
            if name:
                graph.declared.setdefault(name, '%s:%d' % (path, line))
        graph.named += [(own, name, path, line) for own, name, line in named]
    for path in sorted(manifests):
        if path.startswith(NOT_DECLARING) or manifests[path] is None:
            continue
        package, crate, named = manifest_package(manifests[path])
        if package and path not in built:
            graph.stated.setdefault(package, path)
        graph.named += [(package or crate, name, path, line) for name, line in named]
    return graph


def check_packages(graph, removed=()):
    """package-unknown: a name in a dependency list that no build list declares."""
    found = []
    for own, name, path, line in graph.named:
        if name in graph.declared or name in removed or '$' in name or not name:
            continue
        why = 'no build list declares it'
        if name in graph.stated:
            why = 'only the manifest %s names a package so, and no build list packages it' \
                % graph.stated[name]
        found.append(Finding(path, line, 'package-unknown',
                             '%s, named by %s (%s)' % (name, own or 'a list', why)))
    return found


def closure_of(graph, root):
    """(every package reached from `root` by the lists, `root` first; [(name, the package
    whose list names it)] for those no build list declares)."""
    lists = {}
    for own, name, _, _ in graph.named:
        if own and name and '$' not in name:
            lists.setdefault(own, []).append(name)
    seen, missing, todo = [], [], [(root, None)]
    while todo:
        name, own = todo.pop(0)
        if name in seen:
            continue
        seen.append(name)
        if name not in graph.declared:
            missing.append((name, own))
            continue
        todo += [(other, name) for other in lists.get(name, [])]
    return seen, missing


def show_sets(top, roots):
    """Prints what each of `roots` names, in full, and whether all of it is declared."""
    tracked = [name for name in removedlist.git(top, 'ls-files', '-z').split('\0') if name]
    graph = packages_of(
        [(name, read(top, name)) for name in tracked if is_cmake(name)],
        dict((name, read(top, name)) for name in tracked
             if posixpath.basename(name) == 'Cargo.toml'))
    wrong = 0
    for root in roots:
        seen, missing = closure_of(graph, root)
        if root not in graph.declared:
            wrong += 1
            print('check-tree: %s: no build list declares it' % root)
            continue
        direct = sorted(set(name for own, name, _, _ in graph.named if own == root))
        wrong += bool(missing)
        print('check-tree: %s (%s) names %d packages; with what those name in turn, %d; %s'
              % (root, graph.declared[root], len(direct), len(seen) - 1,
                 '%d NOT DECLARED' % len(missing) if missing else 'every one is declared'))
        for name, own in missing:
            print('    not declared: %s, named by %s' % (name, own))
        line = '   '
        for name in sorted(seen[1:]):
            if len(line) + len(name) > 96:
                print(line)
                line = '   '
            line += ' ' + name
        if line.strip():
            print(line)
    return 1 if wrong else 0


# ---------------------------------------------------------------------------- asked

ASKED_NAME = re.compile(r'^[A-Z][A-Za-z0-9]*$')
ASKED_RUST = ('.rs',)
ASKED_CPP = ('.cpp', '.hpp', '.h', '.cc')
ASKED_PYTHON = ('.py',)
ASKED_WALK = ('.mjs', '.cjs', '.js', '.ts', '.mts')
# The forms a list of packages is written in: (what the list is, in words; the text up to
# and with the bracket that opens it). Every quoted name inside that bracket is read.
ASKED_FORMS = {
    ASKED_RUST: [
        ("a test case's packages", r'\btest_case\s*\(\s*packages\s*\('),
        ('a chain booted with a list', r'\bTestChain::boot\s*\('),
        ('chains booted with a list', r'\bNet::with\s*\('),
        ('a chain booted with a list', r'\.boot_with\s*\('),
        ('a chain booted with a set', r'\bbooted\s*\('),
        ("a node's packages installed", r'\.install_local(?:_from)?\s*\('),
        ("a package's file read for an install", r'\bpackage_file\s*\('),
    ],
    ASKED_CPP: [
        ("a test chain's packages",
         r'\bDefaultTestChain\b\s*>?\s*(?:[A-Za-z_]\w*\s*)?[({]\s*'
         r'(?:std::vector<std::string>\s*)?\{'),
        ("the test chain's default packages",
         r'::defaultPackages\s*\(\s*\)\s*\{\s*return\s*\{'),
        ("a test chain's packages",
         r'\b(?:packages|packageNames)\s*\.\s*(?:push_back|emplace_back)\s*\('),
        ("a test chain's packages", r'\bpackageNames\s*\{'),
        ('a chain booted with a list', r'\.boot\s*\(\s*\{'),
        ("a package's file read for an install",
         r'\bDirectoryRegistry\s*\([^()]*\)\s*\.\s*get\s*\('),
    ],
    ASKED_PYTHON: [
        ('a list of packages to boot or install', r'\bpackages\s*=\s*\['),
        ("a node's packages installed", r'\binstall_local\s*\(\s*\['),
        ('a chain booted with a list', r'\bboot\s*\(\s*[A-Za-z_]\w*\s*,\s*\['),
        ('the packages a script boots or installs by default',
         r'''\badd_argument\s*\(\s*['"]--(?:packages|install)['"][^()]*?\bdefault\s*=\s*\['''),
        ('packages installed one after another', r'\bfor\s+package\s+in\s+\['),
        ("the packages a test's own package needs", r'\.depends\s*\('),
    ],
    ASKED_WALK: [],
}
# A command line of the psibase tool, in a Python script or a walk: a list, or a call's
# arguments, that begins with the quoted verb (after at most one name: the tool's own).
ASKED_VERB = re.compile(r'''[\[(]\s*(?:[A-Za-z_][\w.]*\s*,\s*)?(["'])(?:install|boot)\1\s*[,\])]''')
ASKED_JOINED = re.compile(r'\s*\+\s*(?:[A-Za-z_][\w.]*\s*\([^()]*\)\s*\+\s*)*\[')
ASKED_BARE = ('-y', '--yes', '--reinstall', '--local', '--sequenced')    # options with no value
ASKED_MADE = re.compile(r'''\bTestPackage\s*\(\s*["']([A-Za-z0-9_-]+)["']''')
ASKED_NOT_READ = NOT_DECLARING + ('tools/basesdk/',)     # and this check's own made-up inputs


def asked_tokens(text, at, quotes, comment):
    """What stands between the bracket at text[at] and the one that closes it, as
    [(kind, value, line)]: 's' a quoted string, ',' a comma, 'w' anything else (a name, a
    spread, a bracket inside). And where the closing bracket is; None when there is none."""
    line = text.count('\n', 0, at) + 1
    depth, i, n = 0, at, len(text)
    tokens = []
    while i < n:
        c = text[i]
        if c == '\n':
            line += 1
            i += 1
        elif text.startswith(comment, i):
            while i < n and text[i] != '\n':
                i += 1
        elif c in quotes:
            j, start = i + 1, line
            while j < n and text[j] != c:
                if text[j] == '\\':
                    j += 1
                elif text[j] == '\n':
                    line += 1
                j += 1
            tokens.append(('s', text[i + 1:j], start))
            i = j + 1
        elif c in '([{':
            depth += 1
            if depth > 1:
                tokens.append(('w', c, line))
            i += 1
        elif c in ')]}':
            depth -= 1
            if depth <= 0:
                return tokens, i
            tokens.append(('w', c, line))
            i += 1
        elif c == ',':
            tokens.append((',', c, line))
            i += 1
        elif c.isspace():
            i += 1
        else:
            j = i + 1
            while j < n and not text[j].isspace() and text[j] not in '()[]{},' + quotes \
                    and not text.startswith(comment, j):
                j += 1
            tokens.append(('w', text[i:j], line))
            i = j
    return tokens, None


def asked_in_comment(text, at, quotes, comment):
    """Whether text[at] stands in a comment: after the comment's mark on its line."""
    head = text[text.rfind('\n', 0, at) + 1:at]
    for quote in quotes:
        head = re.sub(r'%s(?:\\.|[^%s\\])*%s' % (quote, quote, quote), '', head)
    return comment in head or (comment == '//' and head.lstrip().startswith(('*', '/*')))


def asked_names(path, text):
    """The package names `text` hands to a chain's boot or install list, where they are
    written out in one of the forms: [(name, line, what the list is)]."""
    lower = path.lower()
    kind = [suffixes for suffixes in ASKED_FORMS if lower.endswith(suffixes)]
    if not kind or path.startswith(ASKED_NOT_READ):
        return []
    kind = kind[0]
    quotes = {ASKED_PYTHON: '"\'', ASKED_WALK: '"\'`'}.get(kind, '"')
    comment = '#' if kind == ASKED_PYTHON else '//'
    found = []
    for what, pattern in ASKED_FORMS[kind]:
        for match in re.finditer(pattern, text, re.S):
            if asked_in_comment(text, match.start(), quotes, comment):
                continue
            tokens, end = asked_tokens(text, match.end() - 1, quotes, comment)
            if end is not None:
                found += [(value, line, what) for mark, value, line in tokens if mark == 's']
    if kind in (ASKED_PYTHON, ASKED_WALK):
        for match in ASKED_VERB.finditer(text):
            if asked_in_comment(text, match.start(), quotes, comment):
                continue
            tokens, end = asked_tokens(text, match.start(), quotes, comment)
            while end is not None and ASKED_JOINED.match(text, end + 1):    # [..] + x() + [..]
                more, end = asked_tokens(text, ASKED_JOINED.match(text, end + 1).end() - 1,
                                         quotes, comment)
                tokens += [(',', ',', 0)] + more
            # Known for a command line by an option or a spread in it; a list of the verb
            # and bare words alone is not taken for one.
            if end is None or not any(
                    (mark == 's' and value.startswith('-'))
                    or (mark == 'w' and value.startswith(('*', '...')))
                    for mark, value, _ in tokens):
                continue
            before = ''
            for mark, value, line in tokens:
                if mark == ',':
                    continue
                # (a quoted word right after an option that takes a value is that value)
                takes = before.startswith('-') and before not in ASKED_BARE and '=' not in before
                if mark == 's' and not takes:
                    found.append((value, line, 'a command line of the psibase tool'))
                before = value if mark == 's' else ''
    made = set(ASKED_MADE.findall(text)) if kind == ASKED_PYTHON else set()
    names = []
    for value, line, what in found:
        if ASKED_NAME.match(value) and value not in made \
                and (value, line) not in [(n[0], n[1]) for n in names]:
            names.append((value, line, what))
    return names


def check_asked(path, text, graph, removed=()):
    """package-asked: a name handed to a chain's boot or install list that is no declared
    package. In a Rust test a package that a manifest of the tree states is there too:
    cargo-psibase packages a test's own crates. A removed package is not there, whatever
    still declares it."""
    found = []
    rust = path.lower().endswith(ASKED_RUST)
    for name, line, what in asked_names(path, text):
        if name not in removed and (name in graph.declared or (rust and name in graph.stated)):
            continue
        why = 'no build list declares it'
        if name in removed:
            why = 'a removed package'
        elif name in graph.stated:
            why = 'only the manifest %s names a package so, and no build list packages it' \
                % graph.stated[name]
        found.append(Finding(path, line, 'package-asked', '%s, in %s (%s)' % (name, what, why)))
    return found


# ---------------------------------------------------------------------------- lists

# ---------------------------------------------------------------------------- callers

ACCOUNT = re.compile(r'^[a-z0-9][a-z0-9+-]*$')
PLUGIN_FOLDERS = ('plugin', 'client-plugin')
# The calls whose argument is a list of callers: which argument (from 0).
CALLER_CALLS = {'assert_authorized_with_whitelist': 1, 'is_authorized_with_whitelist': 1,
                'assert_caller': 0, 'check_caller': 0, 'get_assert_top_level_app': 1}
CALLER_CALL = re.compile(r'\b(%s)\s*\(' % '|'.join(sorted(CALLER_CALLS)))
CALLER_ATTRIBUTE = re.compile(r'\bauthorized\s*\(')
CALLER_WHITELIST = re.compile(r'\bwhitelist\s*=\s*\[')
CALLER_CONST = re.compile(r'\b(?:const|static)\s+([A-Z][A-Z0-9_]*)\s*:\s*([^={}]+?)\s*=\s*')
CALLER_NAMES_OF = re.compile(r"^&?\s*\[\s*&\s*(?:'static\s+)?str\s*(?:;\s*\d+\s*)?\]$")
CALLER_ASKED = (r'(?:\b(?:get_sender|sender|calling_app|get_active_app)\s*\(\s*\)\s*\??'
                r'|\b(?:sender|caller|app)\b)')
CALLER_FIXED = r'&?\s*("[a-z0-9+-]*"|(?:[A-Za-z_]\w*\s*::\s*)*[A-Z][A-Z0-9_]{2,}\b(?!\s*[(:!]))'
CALLER_COMPARED = re.compile(r'(?:%s\s*[=!]=\s*%s|%s\s*[=!]=\s*%s)'
                             % (CALLER_ASKED, CALLER_FIXED, CALLER_FIXED, CALLER_ASKED))
SERVICE_MACRO = re.compile(r'#\s*\[\s*(?:psibase\s*::\s*)?service\b\s*(\(|\])')
RUNTIME = 'rust/psibase_client_plugin/src/'
HELD = 'BaseNames'                 # the package of the names the base's code answers to
HELD_IN = 'Minimal'                # the set that must name it: the smallest
INDEXED = 'write_package_index'    # the list the index and the reserved names are made from
CITED = re.compile(r'(?<![A-Za-z0-9_.@+/-])((?:[A-Za-z0-9_.@+-]+/)+[A-Za-z0-9_.@+-]+'
                   r'\.[A-Za-z0-9]+)')
KEPT = re.compile(r'#\s*KEPT:\s*\S')     # above a held name: kept by decision, and why


def rust_code(text):
    """A Rust source with its comments blanked: the same length and the same lines, so
    that a place in it is the place in the file. What is quoted stays."""
    out, i, n = [], 0, len(text)

    def blank(upto):
        out.append(''.join(c if c == '\n' else ' ' for c in text[i:upto]))

    while i < n:
        c = text[i]
        if text.startswith('//', i):
            end = text.find('\n', i)
            end = n if end < 0 else end
            blank(end)
            i = end
        elif text.startswith('/*', i):
            end = text.find('*/', i + 2)
            end = n if end < 0 else end + 2
            blank(end)
            i = end
        elif c == '"' or (c == 'r' and re.match(r'r#*"', text[i:i + 8])
                          and not (i and (text[i - 1].isalnum() or text[i - 1] == '_'))):
            if c == 'r':
                hashes = re.match(r'r(#*)"', text[i:i + 8]).group(1)
                end = text.find('"' + hashes, i + len(hashes) + 2)
                end = n if end < 0 else end + 1 + len(hashes)
            else:
                end = i + 1
                while end < n and text[end] != '"':
                    end += 2 if text[end] == '\\' else 1
                end = min(end + 1, n)
            out.append(text[i:end])
            i = end
        elif c == "'":
            literal = re.match(r"'(?:\\.[^']*|[^'\\])'", text[i:i + 12])
            end = i + (literal.end() if literal else 1)
            out.append(text[i:end])
            i = end
        else:
            out.append(c)
            i += 1
    return ''.join(out)


def closing(code, at):
    """The place of the bracket that closes the one at `at`; the end if none does."""
    pairs = {'(': ')', '[': ']', '{': '}'}
    depth, i, n = 0, at, len(code)
    while i < n:
        c = code[i]
        if c == '"':
            i += 1
            while i < n and code[i] != '"':
                i += 2 if code[i] == '\\' else 1
        elif c in pairs:
            depth += 1
        elif c in pairs.values():
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return n


def arguments_of(code, at):
    """[(start, end)] of the arguments between the bracket at `at` and the one closing it."""
    end = closing(code, at)
    spans, start, i = [], at + 1, at + 1
    while i < end:
        c = code[i]
        if c == '"':
            i += 1
            while i < end and code[i] != '"':
                i += 2 if code[i] == '\\' else 1
        elif c in '([{':
            i = closing(code, i)
        elif c == ',':
            spans.append((start, i))
            start = i + 1
        i += 1
    if code[start:end].strip():
        spans.append((start, end))
    return spans


def statement_end(code, at):
    """The place of the `;` that ends the statement begun at `at`; the end if none does."""
    i, n = at, len(code)
    while i < n and code[i] != ';':
        if code[i] == '"':
            i += 1
            while i < n and code[i] != '"':
                i += 2 if code[i] == '\\' else 1
        elif code[i] in '([{':
            i = closing(code, i)
        i += 1
    return i


def line_at(code, at):
    return code.count('\n', 0, at) + 1


class Source:
    """One Rust file of a plugin: its code, its constants and the functions it defines."""

    def __init__(self, path, text):
        self.path = path
        self.code = rust_code(text)
        self.constants = {}                # name: (type, start, end) of its value
        for found in CALLER_CONST.finditer(self.code):
            self.constants.setdefault(found.group(1), (found.group(2), found.end(),
                                                       statement_end(self.code, found.end())))


def names_in(source, start, end, others, seen=None):
    """The fixed names of a list written in source.code[start:end]: [(name, path, line)].
    A name is what is quoted there; a constant written there is read where it is
    defined (in the file, then in `others`, the rest of the crate), and so is a
    function without arguments that the file defines. A list that is one variable
    (`&callers`) is read where the variable is set, a few lines above."""
    seen = set() if seen is None else seen
    code = source.code
    piece = code[start:end]
    found = [(m.group(1), source.path, line_at(code, start + m.start()))
             for m in STRING.finditer(piece)]
    variable = re.match(r'^\s*&?\s*(?:mut\s+)?([a-z_]\w*)\s*$', piece)
    if variable and (source.path, variable.group(1)) not in seen:
        above = code[max(0, start - 1200):start]
        let = None
        for let in re.finditer(r'\blet\s+(?:mut\s+)?%s\b[^=;]*=' % variable.group(1), above):
            pass
        if let:
            seen.add((source.path, variable.group(1)))
            at = start - len(above) + let.end()
            found += names_in(source, at, statement_end(code, at), others, seen)
        return found
    bare = STRING.sub(lambda m: ' ' * len(m.group(0)), piece)
    for word in re.finditer(r'\b([A-Za-z_]\w*)\b(\s*\(\s*\))?', bare):
        name, call = word.group(1), word.group(2)
        before = bare[:word.start()].rstrip()
        key = (source.path, name)
        if key in seen:
            continue
        if re.match(r'^[A-Z][A-Z0-9_]{2,}$', name):
            for other in [source] + [o for o in others if o is not source]:
                if name in other.constants:
                    seen.add(key)
                    _, at, upto = other.constants[name]
                    found += names_in(other, at, upto, others, seen)
                    break
        elif call and not before.endswith(('.', '::')):
            defined = re.search(r'\bfn\s+%s\s*\(\s*\)[^{;]*\{' % re.escape(name), code)
            if defined:
                seen.add(key)
                found += names_in(source, defined.end() - 1, closing(code, defined.end() - 1),
                                  others, seen)
    return found


def caller_lists(source, others):
    """The lists of callers a plugin's file has: [(what the list is, line, [names])],
    each name (name, path, line) where it is written."""
    code = source.code
    lists = []
    for found in CALLER_CALL.finditer(code):
        if re.search(r'\bfn\s+$', code[:found.start()]):
            continue
        spans = arguments_of(code, found.end() - 1)
        which = CALLER_CALLS[found.group(1)]
        if which < len(spans):
            lists.append(('%s(...)' % found.group(1), line_at(code, found.start()),
                          names_in(source, spans[which][0], spans[which][1], others)))
    for found in CALLER_ATTRIBUTE.finditer(code):
        end = closing(code, found.end() - 1)
        inside = CALLER_WHITELIST.search(code, found.end(), end)
        if inside:
            lists.append(('authorized(..., whitelist = [...])', line_at(code, found.start()),
                          names_in(source, inside.end() - 1, closing(code, inside.end() - 1),
                                   others)))
    for name, (kind, start, end) in sorted(source.constants.items()):
        if name.endswith('CALLERS') and CALLER_NAMES_OF.match(' '.join(kind.split())):
            lists.append(('const %s' % name, line_at(code, start),
                          names_in(source, start, end, others)))
    return lists


def callers_compared(source, others, wider):
    """The places a plugin's file compares who calls with a fixed name:
    [(line, the name or None, what is written)]. A constant is read where the file or
    its crate defines it; one written with its module (`card::LANDING`) also where a
    file of that module's name among `wider` does."""
    code = source.code
    found = []
    for hit in CALLER_COMPARED.finditer(code):
        fixed = hit.group(1) or hit.group(2)
        name = None
        if fixed.startswith('"'):
            name = fixed.strip('"')
        else:
            parts = [part.strip() for part in fixed.split('::')]
            pool = [source] + [o for o in others if o is not source]
            if len(parts) > 1:
                pool += [o for o in wider if posixpath.basename(o.path) == parts[-2] + '.rs']
            for other in pool:
                if parts[-1] in other.constants:
                    _, at, upto = other.constants[parts[-1]]
                    value = STRING.match(other.code[at:upto].strip())
                    name = value.group(1) if value else None
                    break
        found.append((line_at(code, hit.start()), name, ' '.join(hit.group(0).split())))
    return found


def is_plugin_source(path):
    parts = path.split('/')
    return path.endswith('.rs') and any(part in PLUGIN_FOLDERS for part in parts[:-1]) \
        and 'tests' not in parts and not path.startswith(NOT_DECLARING + ('tools/basesdk/',))


def metadata_of(text):
    """What a manifest's [package.metadata.psibase] says of accounts: {'services': [..] or
    None, 'server': name or None, 'accounts': [..], 'plugins': [..], 'made': [..]}, the last
    being the accounts its postinstall makes with newAccount."""
    lines, section = [], ''
    for _, line in toml_lines(text):
        head = SECTION.match(line)
        if head:
            section = head.group(1)
        elif section == 'package.metadata.psibase':
            lines.append(line)
    body = '\n'.join(lines)
    said = {'services': None, 'server': None, 'accounts': [], 'plugins': [], 'made': []}
    for key in ('services', 'accounts', 'plugins'):
        found = re.search(r'(?m)^\s*%s\s*=\s*\[(.*?)\]' % key, body, re.S)
        if found:
            said[key] = STRING.findall(found.group(1))
    found = re.search(r'(?m)^\s*server\s*=\s*"([^"]+)"', body)
    said['server'] = found.group(1) if found else None
    for found in re.finditer(r'\bmethod\s*=\s*"newAccount"', body):
        name = re.compile(r'\bname\s*=\s*"([^"]+)"').search(body, found.end())
        if name:
            said['made'].append(name.group(1))
    return said


def service_account(crate, text):
    """The account of a service crate, read from its src/lib.rs: the name its service
    macro states, the crate's name when it states none; None when the file has no
    service of its own (a macro with dispatch = false describes another's)."""
    code = rust_code(text or '')
    for found in SERVICE_MACRO.finditer(code):
        inside = ''
        if found.group(1) == '(':
            inside = code[found.end():closing(code, found.end() - 1)]
        if re.search(r'\bdispatch\s*=\s*"?false', inside):
            continue
        name = re.search(r'\bname\s*=\s*"([^"]+)"', inside)
        return name.group(1) if name else crate.replace('_', '-')
    return None


class Accounts:
    """The accounts the tree's packages make, and the packages that carry each plugin."""

    def __init__(self):
        self.made = {}                     # an account: [(the package, where it is said)]
        self.carried = {}                  # a plugin's crate: [the packages that carry it]
        self.sets = []                     # the packages that are only a list of packages

    def add(self, account, package, where):
        if account and '$' not in account and (package, where) not in self.made.get(account, []):
            self.made.setdefault(account, []).append((package, where))

    def makers(self, account, removed=()):
        return sorted(set(p for p, _ in self.made.get(account, []) if p not in removed))


def accounts_of(cmake, manifests, text_of):
    """`cmake`: [(path, text)]; `manifests`: {path: text}; `text_of(path)`: a tracked
    file's text or None. Read: SERVICE and ACCOUNTS of a package block, and the accounts
    the block's POSTINSTALL file makes (newAccount); for a package cargo-psibase builds,
    its services' accounts (each service crate's macro), `accounts = [...]` and the
    newAccount actions of `postinstall` in its manifests."""
    accounts = Accounts()
    crates = {}
    for path in sorted(manifests):
        if manifests[path] is not None and not path.startswith(NOT_DECLARING):
            crate, _ = manifest_names(manifests[path])
            if crate:
                crates.setdefault(crate, []).append(path)

    def near(crate, beside):
        """The manifests of the crates named `crate`: first the one that shares the most
        folders with `beside` (a plugin and its service may carry one name)."""
        def shared(path):
            a, b = path.split('/'), beside.split('/')
            count = 0
            while count < min(len(a), len(b)) and a[count] == b[count]:
                count += 1
            return -count
        return sorted(crates.get(crate) or crates.get(crate.replace('_', '-')) or [], key=shared)

    for path, text in cmake:
        if text is None or path.startswith(NOT_DECLARING):
            continue
        here = folder_of(path)
        for name, _, arguments in cmake_commands(text):
            texts = [a[0] for a in arguments]
            if name == 'psibase_package' and 'NAME' in texts[:-1]:
                own = texts[texts.index('NAME') + 1]
                bare = [word for word, _, quoted in arguments if not quoted]
                if 'PACKAGE_DEPENDS' in bare and own not in accounts.sets and not \
                        set(bare) & set(('SERVICE', 'ACCOUNTS', 'DATA', 'SITE', 'POSTINSTALL')):
                    accounts.sets.append(own)
                at = 0
                while at < len(arguments):
                    word, line, quoted = arguments[at]
                    where = '%s:%d' % (path, line)
                    for crate in OUTPUT_OF.findall(word):
                        for spelled in set((crate, crate.replace('_', '-'))):
                            accounts.carried.setdefault(spelled, [])
                            if own not in accounts.carried[spelled]:
                                accounts.carried[spelled].append(own)
                    if word == 'SERVICE' and not quoted and at + 1 < len(arguments):
                        accounts.add(texts[at + 1], own, where)
                    elif word == 'POSTINSTALL' and not quoted and at + 1 < len(arguments):
                        script = join(here, re.sub(r'^\$\{CMAKE_CURRENT_(SOURCE|LIST)_DIR\}/', '',
                                                   texts[at + 1]))
                        try:
                            actions = json.loads(text_of(script) or '[]') if script else []
                        except ValueError:
                            actions = []
                        for action in actions if isinstance(actions, list) else []:
                            if isinstance(action, dict) and action.get('method') == 'newAccount' \
                                    and isinstance(action.get('data'), dict):
                                accounts.add(str(action['data'].get('name') or ''), own,
                                             '%s (newAccount)' % script)
                    elif word == 'ACCOUNTS' and not quoted:
                        at += 1
                        while at < len(arguments) and (arguments[at][2]
                                                       or not KEYWORD.match(texts[at])):
                            accounts.add(texts[at], own, '%s:%d' % (path, arguments[at][1]))
                            at += 1
                        continue
                    at += 1
        _, built, _ = cmake_packages(path, text)
        for folder, line, stem in built:
            root = folder + '/Cargo.toml' if folder else None
            if manifests.get(root) is None:
                continue
            crate, package = manifest_names(manifests[root])
            package = package or crate or stem
            said = metadata_of(manifests[root])
            for account in said['accounts']:
                accounts.add(account, package, root)
            for account in said['made']:
                accounts.add(account, package, '%s (newAccount)' % root)
            todo = [(name, near(name, root)) for name in said['services']] \
                if said['services'] is not None else [(crate, [root])]
            done = set()
            while todo:
                name, places = todo.pop(0)
                manifest = account = None
                for manifest in places:
                    account = service_account(name, text_of(folder_of(manifest) + '/src/lib.rs'))
                    if account:
                        break
                if not account or manifest in done:
                    continue
                done.add(manifest)
                own = metadata_of(manifests[manifest])
                accounts.add(account, package, folder_of(manifest) + '/src/lib.rs')
                for account in own['made']:
                    accounts.add(account, package, '%s (newAccount)' % manifest)
                for plugin in own['plugins']:
                    accounts.carried.setdefault(plugin, [])
                    if package not in accounts.carried[plugin]:
                        accounts.carried[plugin].append(package)
                if own['server']:
                    todo.append((own['server'], near(own['server'], manifest)))
    return accounts


def crate_finder(manifests):
    """A function: the folder of the crate a file is in (the nearest Cargo.toml above)."""
    folders = set(folder_of(name) for name in manifests)
    known = {}

    def crate_of(name):
        start = folder = folder_of(name)
        while folder not in known:
            if folder in folders or not folder:
                known[folder] = folder
                break
            folder = folder_of(folder)
        known[start] = known[folder]
        return known[start]
    return crate_of


def callers_of(plugins, crate_of, runtime=()):
    """`plugins`: {path: text} of the plugins' Rust files; `crate_of(path)`: the folder of
    a file's crate; `runtime`: [(path, text)] of the client plugin runtime, where a
    constant a plugin compares with may be defined. Returns the lists of callers
    [(path, line, what the list is, [(name, path, line)])] and the comparisons
    [(path, line, the name or None, what is written)]."""
    crates = {}
    for path in sorted(plugins):
        if plugins[path] is not None:
            crates.setdefault(crate_of(path), []).append(Source(path, plugins[path]))
    wider = [Source(path, text) for path, text in runtime if text is not None]
    for sources in crates.values():
        wider += sources
    lists, compared = [], []
    for crate in sorted(crates):
        for source in crates[crate]:
            lists += [(source.path, line, what, names)
                      for what, line, names in caller_lists(source, crates[crate])]
            compared += [(source.path, line, name, written) for line, name, written
                         in callers_compared(source, crates[crate], wider)]
    return lists, compared


def length_of(name):
    """What the accounts service does with a name of this length (it gives a name of 8
    characters or more to whoever asks: MIN_ALLOWED_ACCOUNT_LENGTH)."""
    return '%d characters: %s' % (len(name), 'accounts gives such a name to whoever asks'
                                  if len(name) >= 8 else 'under the 8 that anybody may take')


def standing_of(lists, compared=()):
    """Every fixed name a plugin gives standing to, by the place the name is written:
    {(file, line, name): [(the plugin's file, line, what is written there)]}. From the
    lists of callers, and from the comparisons of who calls with one name that is read."""
    written = {}
    for path, line, what, names in lists:
        for name, at, number in names:
            if ACCOUNT.match(name):
                written.setdefault((at, number, name), []).append((path, line, what))
    for path, line, name, text in compared:
        if name is not None and ACCOUNT.match(name):
            written.setdefault((path, line, name), []).append(
                (path, line, 'the comparison %s' % text))
    return written


def said_at(uses, at):
    """Where a name is given standing, for a finding in the file `at`."""
    path, line, what = uses[0]
    where = '%s at %s' % (what, 'line %d' % line if path == at else '%s:%d' % (path, line))
    return '%d places, the first %s' % (len(uses), where) if len(uses) > 1 else where


def check_callers(written, accounts, removed=()):
    """caller-unmade: a fixed name a plugin gives standing to (`written`: standing_of)
    that no package of the tree makes an account of. Said once for each place the name
    is written."""
    found = []
    for (at, number, name), uses in sorted(written.items()):
        if accounts.makers(name, removed):
            continue
        gone = accounts.makers(name)
        why = 'made only by %s, which is removed' % ', '.join(gone) if gone \
            else 'no package of the tree makes the account'
        found.append(Finding(at, number, 'caller-unmade',
                             '%s, a caller let through by name in %s (%s): %s'
                             % (name, said_at(uses, at), length_of(name), why)))
    return found


def held_names(accounts):
    """{a name the package of the held names makes: where its block says it}."""
    held = {}
    for name, places in accounts.made.items():
        for package, where in places:
            if package == HELD:
                held.setdefault(name, where)
    return held


def packages_at(manifests):
    """{a folder: the package its Cargo.toml names}, for the manifests that name one."""
    stated = {}
    for path, text in manifests.items():
        if text is not None and not path.startswith(NOT_DECLARING):
            package = manifest_package(text)[0]
            if package:
                stated[folder_of(path)] = package
    return stated


def callers_apart(written, accounts, graph, crate_names, stated=None, removed=()):
    """A name a plugin gives standing to (`written`: standing_of) whose account is made,
    but by no package that the plugin's own package names, itself or through what it
    names: a chain may hold the plugin without the account. The makers counted are those
    other than the package of the held names. The plugin's package is the one whose block
    or manifest carries the plugin's crate; where none says so, the package of the
    folder; else the package that the nearest manifest above states (`stated`:
    packages_at), which reaches what that manifest names. `crate_names`: {a crate's
    folder: its name}. Returns [(path, line, name, the makers, the plugin's packages
    that do not reach one (None: its package is not known), the sets that hold such a
    package and no maker)]."""
    reach = {}

    def reached(package):
        if package not in reach:
            seen = set(closure_of(graph, package)[0])
            if package not in graph.declared:          # only a manifest states it
                for own, name, _, _ in graph.named:
                    if own == package and name and '$' not in name:
                        seen |= set(closure_of(graph, name)[0])
            reach[package] = seen
        return reach[package]
    found = []
    for (at, number, name), uses in sorted(written.items()):
        every = accounts.makers(name, removed)
        if not every:
            continue                                   # caller-unmade says that one
        makers = [maker for maker in every if maker != HELD]
        carriers = set()
        for path in sorted(set(use[0] for use in uses)):
            folder = path
            while folder and folder not in crate_names:
                folder = folder_of(folder)
            carried = accounts.carried.get(crate_names.get(folder), [])
            parts = path.split('/')
            if not carried and len(parts) > 3 and '/'.join(parts[:2]) in PACKAGE_FOLDERS \
                    and parts[2] in graph.declared:
                carried = [parts[2]]
            folder = folder_of(path)
            while not carried and folder:
                if folder in (stated or {}):
                    carried = [stated[folder]]
                folder = folder_of(folder)
            carriers |= set(carried)
        lacking = sorted(c for c in carriers if not set(makers) & reached(c))
        if not carriers or lacking:
            without = sorted(s for s in accounts.sets
                             if any(c in reached(s) for c in lacking)
                             and not set(makers) & reached(s))
            found.append((at, number, name, makers, lacking or None, without))
    return found


def check_apart(written, accounts, graph, crate_names, stated=None, removed=()):
    """caller-apart: a fixed name a plugin gives standing to whose account no package
    that the plugin's own package reaches makes (callers_apart), and that the package of
    the held names does not hold. A name beginning `x-` is passed: the accounts service
    gives that prefix to nobody who asks, and the package that makes such an account is
    a node's own, which no package of a chain names."""
    held = held_names(accounts)
    found = []
    for at, number, name, makers, lacking, _ in callers_apart(written, accounts, graph,
                                                              crate_names, stated, removed):
        if name in held or name.startswith('x-'):
            continue
        if lacking is None:
            why = 'made by %s, and the plugin is in no package, so that nothing says a ' \
                'chain with the plugin has the account' % ', '.join(makers)
        else:
            why = 'made by %s, which %s does not name, itself or through what it names' \
                % (', '.join(makers), ', '.join(lacking))
        found.append(Finding(at, number, 'caller-apart',
                             '%s, a caller let through by name in %s (%s): %s; and %s does '
                             'not hold the name'
                             % (name, said_at(written[(at, number, name)], at),
                                length_of(name), why, HELD)))
    return found


def check_held(accounts, graph, cmake, written, text_of):
    """held-unused: a name of the package of the held names that nothing read answers to:
    no plugin gives it standing (`written`: standing_of), and no file named in the comment
    lines above the name in its block holds the name between quotes; a line `# KEPT: why`
    among them keeps such a name, by decision. held-unlisted: that package, declared, and
    not named by the smallest set or by the list the package index is made from. `cmake`:
    [(path, text)]; `text_of(path)`: a tracked file's text or None. Returns (the findings,
    and for a report [(file, line, name, a file its lines cite that does not hold the
    name; None for a name kept by decision that nothing answers to)])."""
    found, stale = [], []
    answered = set(name for _, _, name in written)
    texts = dict(cmake)
    for name, where in sorted(held_names(accounts).items()):
        path, _, number = where.rpartition(':')
        if not number.isdigit():
            continue
        lines = (texts.get(path) or '').split('\n')
        at = int(number) - 2
        cited, kept = [], False
        while 0 <= at < len(lines) and lines[at].lstrip().startswith('#'):
            cited += CITED.findall(lines[at])
            kept = kept or bool(KEPT.match(lines[at].lstrip()))
            at -= 1
        quoted = re.compile('(["\'])%s\\1' % re.escape(name))     # not `name`: a comment's
        holding = [c for c in cited if quoted.search(text_of(c) or '')]
        reading = set(use[0] for (_, _, other), uses in written.items() if other == name
                      for use in uses)             # a plugin's file may name it by a constant
        stale += [(path, int(number), name, c)
                  for c in sorted(set(cited) - set(holding) - reading)]
        if name in answered or holding:
            continue
        if kept:
            stale.append((path, int(number), name, None))
            continue
        why ='none of the files the lines above it name holds "%s" (%s)' \
            % (name, ', '.join(sorted(set(cited)))) if cited \
            else 'the lines above it name no file that does'
        found.append(Finding(path, int(number), 'held-unused',
                             '%s, a name %s holds: nothing read answers to it: no plugin '
                             'lets a caller of that name through, and %s' % (name, HELD, why)))
    if HELD in graph.declared:
        path, _, number = graph.declared[HELD].rpartition(':')
        number = int(number) if number.isdigit() else 1
        if HELD_IN in graph.declared and not any(
                own == HELD_IN and name == HELD for own, name, _, _ in graph.named):
            found.append(Finding(path, number, 'held-unlisted',
                                 '%s is not named by %s (PACKAGE_DEPENDS): a chain of the '
                                 'smallest set would be without the names' % (HELD, HELD_IN)))
        indexed = False
        for _, text in cmake:
            for command, _, arguments in cmake_commands(text or ''):
                if command.lower() == INDEXED and HELD in [a[0] for a in arguments]:
                    indexed = True
        if not indexed:
            found.append(Finding(path, number, 'held-unlisted',
                                 '%s is not on the list the package index is made from (%s): '
                                 'no set could install it, and the reserved names would be '
                                 'made without its names' % (HELD, INDEXED)))
    return found, stale


def show_callers(top):
    """Prints the findings of the caller rules and of the held names, then the reports
    that are not findings."""
    tracked = [name for name in removedlist.git(top, 'ls-files', '-z').split('\0') if name]
    known = set(tracked)
    texts = {}

    def text_of(name):
        if name not in texts:
            texts[name] = read(top, name) if name in known else None
        return texts[name]
    cmake = [(name, text_of(name)) for name in tracked if is_cmake(name)]
    manifests = dict((name, text_of(name)) for name in tracked
                     if posixpath.basename(name) == 'Cargo.toml')
    graph = packages_of(cmake, manifests)
    accounts = accounts_of(cmake, manifests, text_of)
    plugins = dict((name, text_of(name)) for name in tracked if is_plugin_source(name))
    runtime = [(name, text_of(name)) for name in tracked
               if name.startswith(RUNTIME) and name.endswith('.rs')]
    lists, compared = callers_of(plugins, crate_finder(manifests), runtime)
    written = standing_of(lists, compared)
    crate_names = dict((folder_of(name), manifest_names(text)[0])
                       for name, text in manifests.items() if text is not None)
    stated = packages_at(manifests)
    unlisted, stale = check_held(accounts, graph, cmake, written, text_of)
    findings = check_callers(written, accounts) \
        + check_apart(written, accounts, graph, crate_names, stated) + unlisted
    for finding in sorted(findings, key=Finding.key):
        print(finding)
    held = held_names(accounts)
    print('check-tree: callers: %d findings; %d lists of callers and %d comparisons of who '
          'calls, in %d files of plugins, name %d accounts; the build lists and manifests '
          'make %d accounts; %s holds %d'
          % (len(findings), len(lists), len(compared),
             len(set(path for uses in written.values() for path, _, _ in uses)),
             len(set(name for _, _, name in written)), len(accounts.made), HELD, len(held)))
    passed = [row for row in callers_apart(written, accounts, graph, crate_names, stated)
              if row[2] in held or row[2].startswith('x-')]
    print("check-tree: callers: REPORTED, no finding: %d places that pass by %s or by the "
          "prefix x- alone: no package that the plugin's own package names, itself or "
          "through what it names, makes the account (sets read: %s)"
          % (len(passed), HELD, ', '.join(accounts.sets) or 'none'))
    for path, line, name, makers, lacking, without in passed:
        print('%s:%d: (%s) %s (%s) is made %s; sets with the plugin and without that: %s'
              % (path, line, 'held' if name in held else 'prefix', name, length_of(name),
                 'by no other package' if not makers
                 else 'by %s, which %s' % (', '.join(makers),
                                           '%s does not name' % ', '.join(lacking) if lacking
                                           else "the plugin's package, not known, may not name"),
                 ', '.join(without) or 'none'))
    unread = [(path, line, text) for path, line, name, text in compared if name is None]
    print('check-tree: callers: REPORTED, no finding: %d comparisons of who calls whose '
          'name is not read' % len(unread))
    for path, line, text in unread:
        print('%s:%d: (caller-compared) %s: the name is not read' % (path, line, text))
    print('check-tree: callers: REPORTED, no finding: %d notes on the held names: a file that '
          'the lines above a name cite and that does not hold it; a name kept by decision '
          'that nothing answers to' % len(stale))
    for path, line, name, cited in stale:
        if cited:
            print('%s:%d: (held-cited) %s: %s does not hold "%s"'
                  % (path, line, name, cited, name))
        else:
            print('%s:%d: (held-kept) %s: nothing read answers to it; kept by decision (KEPT)'
                  % (path, line, name))
    return 1 if findings else 0


def check_apps_toml(path, text, ctx):
    found = []
    here = folder_of(path)
    apps = set()
    needs = []
    for number, line in toml_lines(text):
        head = SECTION.match(line)
        if head:
            apps.add(head.group(1))
            continue
        value = re.match(r'\s*path\s*=\s*"([^"]+)"', line)
        if value:
            entry, hit = ctx.resolve([here], value.group(1))
            if entry:
                found.append(Finding(path, number, 'apps-toml',
                                     'path %s (removed: %s)' % (hit, entry.text)))
        if re.match(r'\s*needs\s*=', line):
            needs += [(number, name) for name in STRING.findall(line)]
    for number, name in needs:
        if name not in apps:
            found.append(Finding(path, number, 'apps-toml',
                                 'needs "%s", which the file does not have' % name))
    return found


def line_of(text, needle, start=0):
    at = text.find(needle, start)
    return text.count('\n', 0, at) + 1 if at >= 0 else 1


def check_package_json(path, text, ctx):
    found = []
    here = folder_of(path)
    try:
        data = json.loads(text)
    except ValueError:
        return found
    if not isinstance(data, dict):
        return found
    workspaces = data.get('workspaces') or []
    if isinstance(workspaces, dict):
        workspaces = workspaces.get('packages') or []
    for value in workspaces:
        if not isinstance(value, str) or '*' in value:
            continue
        entry, hit = ctx.resolve([here], value)
        if entry:
            found.append(Finding(path, line_of(text, '"%s"' % value), 'yarn-workspace',
                                 '%s (removed: %s)' % (hit, entry.text)))
    for table in ('dependencies', 'devDependencies', 'peerDependencies', 'optionalDependencies'):
        for name, value in (data.get(table) or {}).items():
            if not isinstance(value, str):
                continue
            where = line_of(text, '"%s"' % name, max(text.find('"%s"' % table), 0))
            if name in ctx.workspaces and value.startswith('workspace:'):
                found.append(Finding(path, where, 'yarn-dep', '%s (removed workspace)' % name))
            target = re.match(r'^(?:file|link|portal):(.+)$', value)
            if target:
                entry, hit = ctx.resolve([here], target.group(1))
                if entry:
                    found.append(Finding(path, where, 'yarn-dep',
                                         '%s: %s (removed: %s)' % (name, hit, entry.text)))
    return found


LINK = re.compile(r'\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)')


def is_summary(path):
    name = posixpath.basename(path)
    if name == 'SUMMARY.md':
        return True
    return name == 'README.md' and (path == 'README.md' or path.startswith(('doc/', 'docs/')))


def check_document(path, text, ctx):
    found = []
    here = folder_of(path)
    for number, line in enumerate(text.split('\n'), 1):
        for target in LINK.findall(line):
            if re.match(r'^[a-z][a-z0-9+.-]*:', target) or target.startswith('#'):
                continue
            target = target.split('#')[0].split('?')[0]
            entry, hit = ctx.resolve([here] if not target.startswith('/') else [''], target)
            if entry:
                found.append(Finding(path, number, 'doc-link',
                                     '%s (removed: %s)' % (hit, entry.text)))
    return found


# ---------------------------------------------------------------------------- everything else

PATH_RUN = re.compile(r'[A-Za-z0-9_.@+~/-]*/[A-Za-z0-9_.@+~/*-]*')
VARIABLE = re.compile(r'\$\{[^}]*\}|\$[A-Za-z_][A-Za-z0-9_]*')
# A line that starts with one of these is a comment: by the kind of file, since "#" opens
# a comment in a script and an include or an attribute in C++ and Rust.
SLASH_COMMENTS = ('.c', '.cc', '.cpp', '.cxx', '.h', '.hh', '.hpp', '.ipp', '.rs', '.js', '.jsx',
                  '.ts', '.tsx', '.mjs', '.cjs', '.mts', '.go', '.java', '.wit', '.css', '.scss',
                  '.json', '.jsonc')


def kind_of(path):
    """The rule a path finding in this file carries; None when the file is not looked at."""
    for prefix, _ in NOT_LOOKED_AT:
        if path == prefix or (prefix.endswith('/') and path.startswith(prefix)):
            return None
    lower = path.lower()
    name = posixpath.basename(lower)
    if lower.endswith(PROSE) or name in ('package-lock.json', 'cargo.lock'):
        return None
    if is_cmake(path) or name in ('cargo.toml', 'package.json') or path == 'APPS.toml':
        return None                        # their own rules
    padded = '/' + lower
    if lower.endswith(SCRIPTS):
        return 'script-path'
    if lower.endswith(DATA):
        return 'data-path'
    if lower.startswith(('tools/', '.github/', '.vscode/')) \
            or any(part in padded for part in TEST_PARTS) or '.' not in name:
        return 'script-path'
    return 'source-path'


def is_cmake(path):
    name = posixpath.basename(path)
    return name == 'CMakeLists.txt' or name.endswith(('.cmake', '.cmake.in', '.cmake.build'))


def strip_comment(path, line):
    """The line without its comment (a whole-line comment gives nothing)."""
    slashes = path.lower().endswith(SLASH_COMMENTS)
    starts = ('//', '/*', '*', '<!--') if slashes else ('#', '<!--')
    if line.lstrip().startswith(starts):
        return ''
    for marker in ((' // ', '\t// ') if slashes else (' # ', '\t# ')):
        at = line.find(marker)
        if at >= 0:
            line = line[:at]
    return line


def check_line(path, number, line, ctx, crate_folder=None):
    """The removed paths one line of a script, a source or a data file names."""
    rule = kind_of(path)
    if not rule:
        return []
    line = VARIABLE.sub(' ', strip_comment(path, line))
    found, seen = [], set()
    bases = [folder_of(path), '']
    if crate_folder is not None and crate_folder not in bases:
        bases.append(crate_folder)
    for run in PATH_RUN.findall(line):
        entry, hit = ctx.resolve(bases, run)
        if entry and hit not in seen:
            seen.add(hit)
            found.append(Finding(path, number, rule, '%s (removed: %s)' % (hit, entry.text),
                                 named=hit))
    return found


MENTION_RULES = ('script-path', 'source-path', 'data-path')


def pass_over(findings, mentions):
    """(the findings that stay, how many each mention line passed over).

    Only a path a script, a source or a data file names can be passed over: an entry of a
    build list, a test list, a workspace or a summary is always a finding.
    """
    used = dict((mention, 0) for mention in mentions)
    stay = []
    for finding in findings:
        hit = None
        if finding.rule in MENTION_RULES and finding.named:
            for mention in mentions:
                if mention[0] == finding.path and (finding.named == mention[1]
                                                   or finding.named.startswith(mention[1] + '/')):
                    hit = mention
                    break
        if hit:
            used[hit] += 1
        else:
            stay.append(finding)
    return stay, used


def check_lock(path, text, ctx):
    found = []
    pattern = re.compile(r'workspace:([A-Za-z0-9_.@+~/-]+)')
    for number, line in enumerate(text.split('\n'), 1):
        for target in pattern.findall(line):
            entry, hit = ctx.resolve([''], target)
            if entry:
                found.append(Finding(path, number, 'yarn-lock',
                                     'workspace %s (removed: %s)' % (hit, entry.text)))
    return found


# ---------------------------------------------------------------------------- the tree

def read(top, path):
    try:
        with open(os.path.join(top, path), encoding='utf-8', errors='replace') as handle:
            return handle.read()
    except OSError:
        return None


def blobs(top, specs):
    """The contents of `<rev>:<path>` objects, by spec (one git process)."""
    if not specs:
        return {}
    done = subprocess.run(['git', '-C', top, 'cat-file', '--batch'],
                          input=('\n'.join(specs) + '\n').encode(),
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    out, at, result = done.stdout, 0, {}
    for spec in specs:
        end = out.find(b'\n', at)
        if end < 0:
            break
        head = out[at:end].split()
        at = end + 1
        if len(head) == 3 and head[1] == b'blob':
            size = int(head[2])
            result[spec] = out[at:at + size].decode('utf-8', 'replace')
            at += size + 1
    return result


def reference_of(top, entry, merge_heads):
    """The newest commit that has the removed path (the commit being merged first)."""
    def has(rev):
        return bool(removedlist.git(top, 'ls-tree', '--name-only', rev, '--', entry.path,
                                    check=False).strip())
    for rev in merge_heads:
        if has(rev):
            return rev
    last = removedlist.git(top, 'rev-list', '-1', '--full-history', 'HEAD', '--', entry.path,
                           check=False).strip()
    if not last:
        return None
    family = removedlist.git(top, 'rev-list', '--parents', '-1', last, check=False).split()
    for rev in family:
        if has(rev):
            return rev
    return None


def names_of(top, entry, rev):
    """(crates, packages, workspaces) that the files of a removed path state, at `rev`."""
    listed = removedlist.git(top, 'ls-tree', '-r', '--name-only', '-z', rev, '--', entry.path,
                             check=False)
    manifests = [name for name in listed.split('\0')
                 if posixpath.basename(name) in ('Cargo.toml', 'package.json')
                 and '/node_modules/' not in name]
    contents = blobs(top, ['%s:%s' % (rev, name) for name in manifests])
    crates, packages, workspaces = set(), set(), set()
    for name in manifests:
        text = contents.get('%s:%s' % (rev, name))
        if text is None:
            continue
        if name.endswith('Cargo.toml'):
            crate, package = manifest_names(text)
            if crate:
                crates.add(crate)
            if package:
                packages.add(package)
        else:
            try:
                declared = json.loads(text).get('name')
            except (ValueError, AttributeError):
                declared = None
            if isinstance(declared, str):
                workspaces.add(declared)
    return crates, packages, workspaces


def settle_packages(ctx, kept, cmake):
    """Settles which package names are removed, once the kept files are known, and
    returns the targets the kept cmake files (`cmake`: [(path, text)]) declare now.

    A name that a kept folder packages/<group>/<Name>/ has is not removed. Nor is a name
    that a kept package block declares from kept things, but for the name of a removed
    FOLDER: that block is what was left behind (a package built from the plugin step's
    output names no path under its folder, so no path rule sees it). And a block that
    takes a file something removed makes declares a removed package under any name."""
    for name in kept:
        parts = name.split('/')
        if len(parts) > 3 and '/'.join(parts[:2]) in PACKAGE_FOLDERS:
            ctx.packages.discard(parts[2])
            ctx.folders.discard(parts[2])
    declared, orphans, targets = set(), set(), {}
    probe = Context(ctx.entries, packages=ctx.folders, crates=ctx.crates)
    probe.packages = set(ctx.folders)
    for name, text in cmake:
        if text is not None:
            check_cmake(name, text, probe, declared, targets, orphans)
    ctx.packages -= declared - ctx.folders
    ctx.packages |= orphans
    return targets


def run(top, list_file, pending_ok, as_if_removed, locks):
    entries = removedlist.load(list_file)
    stated = removedlist.load_names(list_file)
    findings, notes = [], []
    tracked = [name for name in removedlist.git(top, 'ls-files', '-z').split('\0') if name]
    merge_heads = removedlist.git(top, 'rev-parse', '-q', '--verify', 'MERGE_HEAD',
                                  check=False).split()

    counted = []
    pending = {}
    for entry in entries:
        files = removedlist.tracked_under(top, entry)
        if files and not as_if_removed:
            pending[entry.path] = len(files)
            if not pending_ok:
                findings.append(Finding(list_file or LIST_NAME, entry.line, 'still-tracked',
                                        '%s is listed and still tracked (%d files): '
                                        'run apply-removals.py' % (entry.text, len(files))))
            continue
        counted.append(entry)
    if pending and pending_ok:
        notes.append('%d listed paths are still tracked and were passed over: %s'
                     % (len(pending), ', '.join(sorted(pending))))

    ctx = Context(counted)
    references = []
    for entry in counted:
        rev = 'HEAD' if removedlist.tracked_under(top, entry) else \
            reference_of(top, entry, merge_heads)
        if rev is None:
            notes.append('%s: no commit that has it was found; its names are not known'
                         % entry.text)
            continue
        if rev not in references:
            references.append(rev)
        crates, packages, workspaces = names_of(top, entry, rev)
        ctx.crates |= crates
        ctx.packages |= packages
        ctx.workspaces |= workspaces
    ctx.packages |= stated['package']
    ctx.crates |= stated['crate']
    ctx.workspaces |= stated['workspace']

    kept = [name for name in tracked if not ctx.covering(name)]
    texts = {}

    def text_of(name):
        if name not in texts:
            texts[name] = read(top, name)
        return texts[name]

    # A name that something kept carries too is not a removed name.
    cargo = [name for name in kept if posixpath.basename(name) == 'Cargo.toml']
    cmake = [name for name in kept if is_cmake(name)]
    for name in cargo:
        text = text_of(name)
        if text is None:
            continue
        crate, package = manifest_names(text)
        ctx.crates.discard(crate)
        ctx.packages.discard(package)
    for name in kept:
        if posixpath.basename(name) == 'package.json' and '/node_modules/' not in name:
            try:
                ctx.workspaces.discard(json.loads(text_of(name) or '{}').get('name'))
            except (ValueError, AttributeError):
                pass
    targets_now = settle_packages(ctx, kept, [(name, text_of(name)) for name in cmake])

    # The targets that the kept cmake files declared for something removed, read where
    # the removed paths last stood, and that nothing declares now.
    gone = {}
    for rev in references:
        listed = removedlist.git(top, 'ls-tree', '-r', '--name-only', '-z', rev, check=False)
        files = [name for name in listed.split('\0')
                 if name and is_cmake(name) and not ctx.covering(name)]
        contents = blobs(top, ['%s:%s' % (rev, name) for name in files])
        before = {}
        for name in files:
            text = contents.get('%s:%s' % (rev, name))
            if text is not None:
                check_cmake(name, text, ctx, None, before)
        for target, where in gone_targets(before, targets_now, rev).items():
            gone.setdefault(target, where)
    ctx.targets = gone

    for name in cmake:
        text = text_of(name)
        if text is not None:
            findings += check_cmake(name, text, ctx)
    for name in cargo:
        text = text_of(name)
        if text is not None:
            findings += check_cargo(name, text, ctx)
    graph = packages_of([(name, text_of(name)) for name in cmake],
                        dict((name, text_of(name)) for name in cargo))
    findings += check_packages(graph, ctx.packages)
    asking = tuple(suffix for suffixes in ASKED_FORMS for suffix in suffixes)
    for name in kept:
        if name.lower().endswith(asking) and not name.startswith(ASKED_NOT_READ):
            text = read(top, name)             # (not kept: most of the tree's sources)
            if text is not None:
                findings += check_asked(name, text, graph, ctx.packages)
    known = set(kept)
    accounts = accounts_of([(name, text_of(name)) for name in cmake],
                           dict((name, text_of(name)) for name in cargo),
                           lambda name: read(top, name) if name in known else None)
    plugins = dict((name, read(top, name)) for name in kept if is_plugin_source(name))
    runtime = [(name, read(top, name)) for name in kept
               if name.startswith(RUNTIME) and name.endswith('.rs')]
    manifests = dict((name, text_of(name)) for name in cargo)
    written = standing_of(*callers_of(plugins, crate_finder(cargo), runtime))
    crate_names = dict((folder_of(name), manifest_names(text)[0])
                       for name, text in manifests.items() if text is not None)
    findings += check_callers(written, accounts, ctx.packages)
    findings += check_apart(written, accounts, graph, crate_names, packages_at(manifests),
                            ctx.packages)
    findings += check_held(accounts, graph, [(name, text_of(name)) for name in cmake], written,
                           lambda name: read(top, name) if name in known else None)[0]
    for name in kept:
        base = posixpath.basename(name)
        if name == 'APPS.toml':
            findings += check_apps_toml(name, text_of(name) or '', ctx)
        elif base == 'package.json' and '/node_modules/' not in name:
            findings += check_package_json(name, text_of(name) or '', ctx)
        elif is_summary(name):
            findings += check_document(name, text_of(name) or '', ctx)
        elif locks and name in ('yarn.lock', '.pnp.cjs'):
            findings += check_lock(name, text_of(name) or '', ctx)

    # Everything else: the lines that hold a removed path's last part beside a "/".
    lasts = sorted(set(posixpath.basename(entry.path) for entry in counted))
    if lasts:
        part = '[A-Za-z0-9_.@+~-]'
        command = ['git', '-C', top, 'grep', '-n', '-I', '-z', '-E']
        for last in lasts:
            name = re.escape(last)
            command += ['-e', '/%s([^A-Za-z0-9_.@+~-]|$)' % name,
                        '-e', '(^|[^A-Za-z0-9_.@+~-])%s/' % name]
        command += ['--', '.'] + [':(exclude,top,literal)' + entry.path for entry in counted]
        done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if done.returncode > 1:
            raise RuntimeError('git grep: ' + done.stderr.decode('utf-8', 'replace').strip())
        manifests = set(folder_of(name) for name in cargo)
        crate_folders = {}

        def crate_folder(name):
            folder = folder_of(name)
            start = folder
            while folder not in crate_folders:
                if folder in manifests or not folder:
                    crate_folders[folder] = folder
                    break
                folder = folder_of(folder)
            crate_folders[start] = crate_folders[folder]
            return crate_folders[start]

        for record in done.stdout.decode('utf-8', 'replace').split('\n'):
            fields = record.split('\0', 2)
            if len(fields) != 3 or not fields[1].isdigit():
                continue
            name, number, line = fields[0], int(fields[1]), fields[2]
            if kind_of(name) is None:
                continue
            findings += check_line(name, number, line, ctx,
                                   crate_folder(name) if name.endswith('.rs') else None)

    unique = {}
    for finding in findings:
        unique.setdefault(finding.key(), finding)
    stay, used = pass_over(sorted(unique.values(), key=Finding.key),
                           removedlist.load_mentions(list_file))
    for mention in sorted(used):
        if used[mention]:
            notes.append('passed over, as the list says (#~): %d in %s naming %s'
                         % (used[mention], mention[0], mention[1]))
        elif ctx.covering(mention[1]):
            notes.append('the list says %s names %s and it no longer does: drop the #~ line'
                         % mention)
    return stay, notes, ctx


# ---------------------------------------------------------------------------- self-test

SELF_LIST = """\
## own repository: made up for the self-test
packages/user/Gone/
apps/gone-app/
tools/gone-tool.sh
"""

# (rule, the file it is in, the input that must fail, its mended form)
SELF_CASES = [
    ('cmake-subdir', 'packages/user/CMakeLists.txt',
     'add_subdirectory(Kept)\nadd_subdirectory(Gone)\n', 'add_subdirectory(Kept)\n'),
    ('cmake-path', 'CMakeLists.txt',
     'cargo_psibase_package(\n    OUTPUT ${SERVICE_DIR}/Kept.psi\n    PATH packages/user/Gone\n)\n',
     'cargo_psibase_package(\n    OUTPUT ${SERVICE_DIR}/Kept.psi\n    PATH packages/user/Kept\n)\n'),
    ('cmake-path', 'web-apps.cmake',
     'set(UI_PROJECTS\n    user/Kept/ui:Kept_js\n    user/Gone/ui:Gone_js\n)\n',
     'set(UI_PROJECTS\n    user/Kept/ui:Kept_js\n)\n'),
    ('cmake-path', 'CMakeLists.txt',
     'set(CLIENT_PLUGIN_APPS Kept:kept Gone:gone)\n', 'set(CLIENT_PLUGIN_APPS Kept:kept)\n'),
    ('cmake-path', 'rust/CMakeLists.txt',
     'set(G ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Gone)\n'
     'add_test(NAME a COMMAND cargo test --manifest-path ${G}/model/Cargo.toml)\n',
     '# set(G ${CMAKE_CURRENT_SOURCE_DIR}/../packages/user/Gone)\n'),
    ('cmake-path', 'libraries/psibase/CMakeLists.txt',
     'target_include_directories(t PUBLIC ../../packages/user/Gone/include)\n',
     'target_include_directories(t PUBLIC ../../packages/user/Kept/include)\n'),
    ('cmake-test', 'packages/CMakeLists.txt',
     'add_usr_cargo_psibase_test(Kept)\nadd_usr_cargo_psibase_test(Gone)\n',
     'add_usr_cargo_psibase_test(Kept)\n'),
    ('cmake-target', 'CMakeLists.txt',
     'add_dependencies(Gone_ext ClientPlugins)\n', 'add_dependencies(Kept_ext ClientPlugins)\n'),
    ('target-gone', 'CMakeLists.txt',
     'add_dependencies(KeptClientPlugin GoneUi)\n',
     'add_dependencies(KeptClientPlugin KeptUiClientPlugins)\n'),
    ('target-gone', 'CMakeLists.txt',
     'psibase_package(\n    NAME Kept\n    DEPENDS wasm GoneUi\n)\n',
     'psibase_package(\n    NAME Kept\n    DEPENDS wasm ${GoneUi}/GoneUi/x GoneUi_files\n)\n'),
    ('cmake-crate', 'rust/CMakeLists.txt',
     'add_client_plugin_tests(Gone gone-client-plugin)\n',
     'add_client_plugin_tests(Kept kept-client-plugin)\n'),
    ('cmake-crate', 'CMakeLists.txt',
     'ExternalProject_Add(X BUILD_COMMAND cargo build -p kept -p gone-cli-view)\n',
     'ExternalProject_Add(X BUILD_COMMAND cargo build -p kept)\n'),
    ('cmake-workspace', 'packages/CMakeLists.txt',
     'add_test(NAME t COMMAND yarn workspace @psibase/gone-ui test)\n',
     'add_test(NAME t COMMAND yarn workspace @psibase/kept-ui test)\n'),
    ('package-decl', 'CMakeLists.txt',
     'psibase_package(\n    OUTPUT ${SERVICE_DIR}/x.psi\n    NAME GoneService\n    DEPENDS wasm\n)\n',
     'psibase_package(\n    OUTPUT ${SERVICE_DIR}/x.psi\n    NAME KeptService\n    DEPENDS wasm\n)\n'),
    ('package-source', 'CMakeLists.txt',
     'psibase_package(\n    NAME KeptQueries\n    SERVICE r-kept\n'
     '        WASM ${CMAKE_CURRENT_BINARY_DIR}/RGone.wasm\n    DEPENDS wasm\n)\n',
     'psibase_package(\n    NAME KeptQueries\n    SERVICE r-kept\n'
     '        WASM ${CMAKE_CURRENT_BINARY_DIR}/RKept.wasm\n    DEPENDS wasm\n)\n'),
    ('package-source', 'CMakeLists.txt',
     'psibase_package(\n    NAME KeptPlugins\n    SERVICE kept\n'
     '        SITE ${Plugins_OUTPUT_FILE_gone_client_plugin} /plugin.wasm\n)\n',
     'psibase_package(\n    NAME KeptPlugins\n    SERVICE kept\n'
     '        SITE ${Plugins_OUTPUT_FILE_kept_client_plugin} /plugin.wasm\n)\n'),
    ('package-dep', 'CMakeLists.txt',
     'psibase_package(\n    NAME DevDefault\n    PACKAGE_DEPENDS Kept "Gone(^0.29.0)"\n'
     '                    Other\n)\n',
     'psibase_package(\n    NAME DevDefault\n    PACKAGE_DEPENDS Kept\n                    Other\n)\n'),
    ('package-unknown', 'CMakeLists.txt',
     'psibase_package(\n    NAME DevDefault\n    PACKAGE_DEPENDS Kept Nowhere\n)\n',
     'psibase_package(\n    NAME DevDefault\n    PACKAGE_DEPENDS Kept HttpServer\n)\n'),
    ('package-unknown', 'CMakeLists.txt',
     'psibase_package(\n    NAME TestDefault\n    PACKAGE_DEPENDS "TestOnly(^0.29.0)"\n)\n',
     'psibase_package(\n    NAME TestDefault\n    PACKAGE_DEPENDS "Made(^0.29.0)"\n)\n'
     'add_custom_command(OUTPUT x COMMAND tool -o ${dir}/Made.psi --name Made)\n'),
    ('package-index', 'CMakeLists.txt',
     'write_package_index(package-index ${SERVICE_DIR} 1\n    Kept Gone)\n',
     'write_package_index(package-index ${SERVICE_DIR} 1\n    Kept)\n'),
    ('package-file', 'CMakeLists.txt',
     'install(\n    FILES ${SERVICE_DIR}/Kept.psi\n          ${SERVICE_DIR}/Gone.psi\n)\n',
     'install(\n    FILES ${SERVICE_DIR}/Kept.psi\n)\n'),
    ('cargo-member', 'packages/user/Cargo.toml',
     '[workspace]\nmembers = [\n    "Kept",\n    "Gone",\n    "Gone/service",\n]\n',
     '[workspace]\nmembers = [\n    "Kept",\n]\n'),
    ('cargo-member', 'packages/Cargo.toml',
     '[workspace]\nmembers = ["user/Kept/plugin"]\nexclude = ["user/Gone/plugin"]\n',
     '[workspace]\nmembers = ["user/Kept/plugin"]\nexclude = []\n'),
    ('cargo-path', 'rust/tool/Cargo.toml',
     '[dependencies]\ngone-core = { path = "../../packages/user/Gone/core" }\n',
     '[dependencies]\nkept-core = { path = "../../packages/user/Kept/core" }\n'),
    ('cargo-path', 'packages/user/Kept/service/Cargo.toml',
     '[package.metadata.psibase]\ndata = [{ src = "../../Gone/ui/dist", dst = "/" }]\n',
     '[package.metadata.psibase]\ndata = [{ src = "../ui/dist", dst = "/" }]\n'),
    ('cargo-dep', 'packages/user/Kept/service/Cargo.toml',
     '[dependencies]\ngone-core.workspace = true\n', '[dependencies]\nkept-core.workspace = true\n'),
    ('cargo-profile', 'packages/user/Cargo.toml',
     '[profile.release.package.gone-miner]\nopt-level = 3\n',
     '[profile.release.package.kept-miner]\nopt-level = 3\n'),
    ('package-dep', 'packages/user/Kept/Cargo.toml',
     '[package.metadata.psibase.dependencies]\nHttpServer = "0.29.0"\nGone = "0.29.0"\n',
     '[package.metadata.psibase.dependencies]\nHttpServer = "0.29.0"\n'),
    ('package-unknown', 'packages/user/Kept/Cargo.toml',
     '[package.metadata.psibase.dependencies]\nHttpServer = "0.29.0"\nNowhere = "0.29.0"\n',
     '[package.metadata.psibase.dependencies]\nHttpServer = "0.29.0"\nOther = "0.29.0"\n'),
    ('apps-toml', 'APPS.toml',
     '[kept]\npath = "examples/kept"\nneeds = ["gone-app"]\n\n[gone-app]\npath = "apps/gone-app"\n',
     '[kept]\npath = "examples/kept"\n'),
    ('apps-toml', 'APPS.toml',
     '[kept]\npath = "examples/kept"\nneeds = ["gone-app"]\n', '[kept]\npath = "examples/kept"\n'),
    ('yarn-workspace', 'package.json',
     '{\n "workspaces": {\n  "packages": [\n   "packages/user/Kept/ui",\n'
     '   "packages/user/Gone/ui"\n  ]\n }\n}\n',
     '{\n "workspaces": {\n  "packages": [\n   "packages/user/Kept/ui"\n  ]\n }\n}\n'),
    ('yarn-dep', 'packages/user/Kept/ui/package.json',
     '{\n "name": "@psibase/kept-ui",\n "dependencies": {\n  "@psibase/gone-ui": "workspace:*"\n }\n}\n',
     '{\n "name": "@psibase/kept-ui",\n "dependencies": {}\n}\n'),
    ('doc-link', 'doc/src/SUMMARY.md',
     '- [kept](default-apps/kept.md)\n- [gone](../../packages/user/Gone/README.md)\n',
     '- [kept](default-apps/kept.md)\n'),
    ('script-path', 'rust/tool/tests/two_test.py',
     "LIVE = REPO + '/packages/user/Gone/live'\n", "LIVE = REPO + '/packages/user/Kept/live'\n"),
    ('script-path', 'tools/landing/walk.sh',
     '"$HERE/../gone-tool.sh" "$BUILD"\n', '# was: "$HERE/../gone-tool.sh" "$BUILD"\n'),
    ('script-path', 'packages/local/XKept/ui/test/words.test.mjs',
     'const s = readFileSync(new URL("../../../../../packages/user/Gone/query/src/lib.rs", '
     'import.meta.url));\n',
     '// packages/user/Gone/query/src/lib.rs is where the words came from\n'),
    ('source-path', 'packages/user/Kept/service/src/tests.rs',
     'const W: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), '
     '"/../../Gone/dist/x.wasm"));\n',
     'const W: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), '
     '"/../../Kept/dist/x.wasm"));\n'),
    ('data-path', 'tools/schema-docs/source-sites.json',
     '[\n {\n  "path": "packages/user/Gone/service/src/lib.rs"\n }\n]\n',
     '[\n {\n  "path": "packages/user/Kept/service/src/lib.rs"\n }\n]\n'),
    ('yarn-lock', 'yarn.lock',
     '"@psibase/gone-ui@workspace:packages/user/Gone/ui":\n  version: 0.0.0-use.local\n',
     '"@psibase/kept-ui@workspace:packages/user/Kept/ui":\n  version: 0.0.0-use.local\n'),
    # package-asked. Beside each case stands SELF_DECLARED: Kept, Other and HttpServer are
    # declared, TestOnly is a name only a manifest has, Gone left and Nowhere never was.
    # A Rust test, on one line; the manifest's package is there for a Rust test.
    ('package-asked', 'packages/user/Kept/service/src/tests.rs',
     '#[psibase::test_case(packages("Kept", "Gone"))]\nfn asks(chain: psibase::Chain) {}\n',
     '#[psibase::test_case(packages("Kept", "TestOnly"))]\nfn asks(chain: psibase::Chain) {}\n'),
    # Over many lines; a name in a comment is not read.
    ('package-asked', 'packages/user/Kept/service/src/tests.rs',
     '#[psibase::test_case(packages(\n    "Kept",\n    // "Gone",\n    "Nowhere",\n))]\n'
     'fn asks(chain: psibase::Chain) {}\n',
     '#[psibase::test_case(packages(\n    "Kept",\n    // "Gone",\n))]\n'
     'fn asks(chain: psibase::Chain) {}\n'),
    # A chain booted by a helper; a list of quoted words in no form is not read.
    ('package-asked', 'packages/user/Kept/test-service/src/tests.rs',
     'let chain = TestChain::boot(4, &["Kept", "Gone"]);\npress(&mut picker, &["Home", "End"]);\n',
     'let chain = TestChain::boot(4, &["Kept"]);\npress(&mut picker, &["Home", "End"]);\n'),
    ('package-asked', 'packages/user/Kept/service/src/tests/listings.rs',
     'let mut gone = package_file("Gone");\n', 'let mut other = package_file("Other");\n'),
    # A C++ test; there the manifest's package is not there.
    ('package-asked', 'packages/system/Kept/test/Kept-test.cpp',
     'DefaultTestChain t{{"Kept", "Other", "Gone"}};\n',
     'DefaultTestChain t{{"Kept", "Other"}};\n'),
    ('package-asked', 'packages/system/Kept/test/Kept-test.cpp',
     'auto packages = DefaultTestChain::defaultPackages();\npackages.push_back("TestOnly");\n',
     'auto packages = DefaultTestChain::defaultPackages();\npackages.push_back("HttpServer");\n'),
    ('package-asked', 'libraries/psibase/tester/src/DefaultTestChain.cpp',
     'std::vector<std::string> DefaultTestChain::defaultPackages()\n{\n'
     '   return {"Kept",  "Other",\n           "Gone", "HttpServer"};\n}\n',
     'std::vector<std::string> DefaultTestChain::defaultPackages()\n{\n'
     '   return {"Kept",  "Other",\n           "HttpServer"};\n}\n'),
    ('package-asked', 'packages/user/Kept/test/Kept-test.cpp',
     'auto package = DirectoryRegistry(dir).get("Gone");\n',
     'auto package = DirectoryRegistry(dir).get("Kept");\n'),
    # A Python script: an argument, a list over two lines, and a package the test makes.
    ('package-asked', 'programs/psinode/tests/test_kept.py',
     "a.boot(packages=['Kept', 'Gone'])\n", "a.boot(packages=['Kept', 'foo'])\n"),
    ('package-asked', 'rust/node/psinode/live/kept_live.py',
     "for package in ['Kept', 'Other',\n                'Gone', 'HttpServer']:\n"
     "    install(package)\n",
     "for package in ['Kept', 'Other',\n                'HttpServer']:\n    install(package)\n"),
    ('package-asked', 'programs/psinode/tests/test_kept.py',
     "apps = TestPackage('Apps', '1.0.0').depends('Gone')\n"
     "a.install(sources=[made], packages=['Apps'])\n",
     "apps = TestPackage('Apps', '1.0.0').depends('Kept')\n"
     "a.install(sources=[made], packages=['Apps'])\n"),
    # A command line: in lists joined by +, and in a walk. An option's value is not a
    # name ("Prod"), and a call that is no command line is not read ("Install").
    ('package-asked', 'rust/node/psinode/live/kept_live.py',
     "run([tool, 'install', '-y'] + node.args() + ['--package-source=' + source, 'Gone'])\n",
     "run([tool, 'install', '-y'] + node.args() + ['--package-source=' + source, 'Kept'])\n"),
    ('package-asked', 'packages/local/XKept/ui/e2e/upgrade.mjs',
     'await P(["boot", "-p", "Prod", ...source, "Kept"]);\n'
     'const r = await P(["install", "--package-source", NEWER, "-y", "--sign", key, "Gone"]);\n'
     'chromeTop(host, "install", "Install");\n',
     'await P(["boot", "-p", "Prod", ...source, "Kept"]);\n'
     'const r = await P(["install", "--package-source", NEWER, "-y", "--sign", key, "Other"]);\n'
     'chromeTop(host, "install", "Install");\n'),
    # A plugin's lists of callers. The made-up tree beside them is SELF_CALLER_LISTS and
    # SELF_CALLER_FILES: `kept`, `kept-acct`, `spare`, `made`, `made+1`, `made-spare` and
    # `made-acct` are accounts its packages make; no package makes `gone-app` or `gone-too`.
    # The list handed to the check, the list a function of the file gives, and an entry
    # that is no fixed name (the app that is open); a name in a comment is not read.
    ('caller-unmade', 'packages/user/Kept/plugin/src/lib.rs',
     'fn partners() -> Vec<String> {\n    vec!["made+1".into(), "gone-app".into()]\n}\n'
     'fn set(owner: String) -> Result<(), Error> {\n'
     '    assert_authorized_with_whitelist(FunctionName::set, partners())?;\n'
     '    assert_authorized_with_whitelist(\n        FunctionName::other,\n'
     '        vec![Client::get_active_app(), "kept".into()],\n    )\n}\n',
     'fn partners() -> Vec<String> {\n    vec!["made+1".into()] // not "gone-app"\n}\n'
     'fn set(owner: String) -> Result<(), Error> {\n'
     '    assert_authorized_with_whitelist(FunctionName::set, partners())?;\n'
     '    /* vec!["gone-app".into()] */\n'
     '    assert_authorized_with_whitelist(\n        FunctionName::other,\n'
     '        vec![Client::get_active_app(), "kept".into()],\n    )\n}\n'),
    # The attribute's list, whose entries are constants: said where the name is written.
    ('caller-unmade', 'packages/user/Kept/plugin/src/plugin.rs',
     'pub const HOME_PAGE_APP: &str = "gone-app";\nconst RESOURCE_APP: &str = "made";\n'
     '#[psibase_plugin::authorized(High, whitelist = [HOME_PAGE_APP, RESOURCE_APP])]\n'
     'fn query() {}\n'
     '#[psibase_plugin::authorized(None, whitelist = [HOME_PAGE_APP])]\nfn token() {}\n',
     'const RESOURCE_APP: &str = "made";\n'
     '#[psibase_plugin::authorized(High, whitelist = [RESOURCE_APP])]\nfn query() {}\n'
     '#[psibase_plugin::authorized(None)]\nfn token() {}\n'),
    # A constant list of callers; a list handed to the plugin's own helper, through a
    # variable set above; the helper's other argument is not a caller ("setname"), and a
    # table of another kind under such a name is not a list of names.
    ('caller-unmade', 'packages/user/Kept/plugin/src/logic.rs',
     'pub const NEW_ACCOUNT_CALLERS: [&str; 2] = ["gone-app", "kept-acct"];\n'
     "const CREATORS: [&'static str; 2] = [\"spare\", \"gone-too\"];\n"
     'fn fuel() {\n    let mut callers = Self::CREATORS.to_vec();\n'
     '    callers.push(&receiver);\n    assert_caller(&callers, "fuel");\n'
     '    assert_caller(&["made-spare", &host::client::get_receiver()], "setname");\n}\n',
     'pub const NEW_ACCOUNT_CALLERS: [&str; 1] = ["kept-acct"];\n'
     "const CREATORS: [&'static str; 1] = [\"spare\"];\n"
     'pub const CALLERS: &[(&str, Caller)] = &[("login", Host), ("card", OtherApp)];\n'
     'fn fuel() {\n    let mut callers = Self::CREATORS.to_vec();\n'
     '    callers.push(&receiver);\n    assert_caller(&callers, "fuel");\n'
     '    assert_caller(&["made-spare", &host::client::get_receiver()], "setname");\n}\n'),
    # An account that only a removed package makes (GoneService) is not made.
    ('caller-unmade', 'packages/user/Kept/plugin/src/removed.rs',
     'assert_authorized_with_whitelist(FunctionName::set, vec!["gone-svc".into()])?;\n',
     'assert_authorized_with_whitelist(FunctionName::set, vec!["made-acct".into()])?;\n'),
    # A comparison of who calls with one name gives the name the same standing as a list.
    ('caller-unmade', 'packages/user/Kept/plugin/src/compared.rs',
     'fn open() {\n    if Client::get_sender() != "gone-app" {}\n}\n',
     'fn open() {\n    if Client::get_sender() != "kept" {}\n}\n'),
    # A name whose account is made, but by a package the plugin's own does not reach
    # (Kept names Other and Made, not Apart): in a list and in a comparison. Passed: a
    # name the package BaseNames holds (`held`), and a name beginning `x-`.
    ('caller-apart', 'packages/user/Kept/plugin/src/apart.rs',
     'fn set() -> Result<(), Error> {\n'
     '    assert_authorized_with_whitelist(FunctionName::set, vec!["apart".into()])?;\n'
     '    if Client::get_sender() != "apart" {}\n}\n',
     'fn set() -> Result<(), Error> {\n    assert_authorized_with_whitelist(\n'
     '        FunctionName::set,\n'
     '        vec!["other".into(), "made".into(), "held".into(), "x-local".into()],\n    )?;\n'
     '    if Client::get_sender() != "other" {}\n}\n'),
    # A plugin in no package: nothing says which accounts a chain with it has, so only a
    # held name passes.
    ('caller-apart', 'examples/loose/client-plugin/src/lib.rs',
     'fn add() {\n    if host::sender() == "other" {}\n}\n',
     'fn add() {\n    if host::sender() == "held" {}\n}\n'),
    # A plugin of a package that only a manifest states (Stated, which names Kept): what
    # that manifest names is what the package reaches.
    ('caller-apart', 'examples/stated/client-plugin/src/lib.rs',
     'fn add() {\n    if host::sender() == "apart" {}\n}\n',
     'fn add() {\n    if host::sender() == "other" {}\n}\n'),
    # A name the package BaseNames holds that nothing answers to: no plugin names it, and
    # the file its lines name does not hold it between quotes: a comment there names it
    # (`paged` is held by a page, `held` by a plugin of the made-up tree). Passed: such a
    # name under a line that says it is kept by decision (`stays`).
    ('held-unused', 'CMakeLists.txt',
     'psibase_package(\n    NAME BaseNames\n    PACKAGE_DEPENDS Kept\n    ACCOUNTS\n'
     '        # Let through by a plugin\n        held\n'
     '        # Pages only: packages/user/Kept/ui/src/page.ts:1\n        paged\n'
     '        # A page named it once: packages/user/Kept/ui/src/page.ts:1\n        unused\n)\n'
     'psibase_package(\n    NAME Minimal\n    PACKAGE_DEPENDS Kept BaseNames\n)\n'
     'write_package_index(package-index ${SERVICE_DIR} 1 Kept BaseNames Minimal)\n',
     'psibase_package(\n    NAME BaseNames\n    PACKAGE_DEPENDS Kept\n    ACCOUNTS\n'
     '        # Let through by a plugin\n        held\n'
     '        # Pages only: packages/user/Kept/ui/src/page.ts:1\n        paged\n'
     '        # A page named it once: packages/user/Kept/ui/src/page.ts:1\n'
     '        # KEPT: the name stays the network\'s though the page is gone\n        stays\n)\n'
     'psibase_package(\n    NAME Minimal\n    PACKAGE_DEPENDS Kept BaseNames\n)\n'
     'write_package_index(package-index ${SERVICE_DIR} 1 Kept BaseNames Minimal)\n'),
    # The package of the held names, named neither by the smallest set nor by the index.
    ('held-unlisted', 'CMakeLists.txt',
     'psibase_package(\n    NAME BaseNames\n    PACKAGE_DEPENDS Kept\n    ACCOUNTS held\n)\n'
     'psibase_package(\n    NAME Minimal\n    PACKAGE_DEPENDS Kept\n)\n'
     'write_package_index(package-index ${SERVICE_DIR} 1 Kept Minimal)\n',
     'psibase_package(\n    NAME BaseNames\n    PACKAGE_DEPENDS Kept\n    ACCOUNTS held\n)\n'
     'psibase_package(\n    NAME Minimal\n    PACKAGE_DEPENDS Kept BaseNames\n)\n'
     'write_package_index(package-index ${SERVICE_DIR} 1 Kept BaseNames Minimal)\n'),
]

# For target-gone: a kept cmake file as it stood with the removed app, and as it is now.
# GoneUi was declared for the app and is declared no more; KeptUiClientPlugins named one
# of the app's crates and is declared still, so it is not a removed name.
SELF_BEFORE = (
    'ExternalProject_Add(KeptUiClientPlugins\n'
    '    BUILD_COMMAND cargo build -p kept -p gone-cli-view\n'
    ')\n'
    'ExternalProject_Add(GoneUi\n'
    '    SOURCE_DIR ${CMAKE_CURRENT_SOURCE_DIR}/packages/user\n'
    '    BUILD_COMMAND cargo component build -r -p gone-client-plugin\n'
    ')\n'
    'add_dependencies(GoneUi KeptUiClientPlugins)\n'
    'add_custom_target(KeptDocs ALL DEPENDS doc/kept.1)\n')
SELF_NOW = (
    'ExternalProject_Add(KeptUiClientPlugins\n'
    '    BUILD_COMMAND cargo build -p kept\n'
    ')\n'
    'add_custom_target(KeptDocs ALL DEPENDS doc/kept.1)\n')


# For the names: a build list after a folder left. `Gone` is still declared, from a list of
# files that names no path (the hole this closes: the name of a removed folder stays a
# removed name). `GoneQueries` is declared from a module the removed package's service
# makes: a removed package under a name no list states. `KeptTwin` is a name the removed
# folder's files carried too, declared here from kept files: not a removed name.
SELF_SETTLE = (
    'psibase_package(\n    OUTPUT ${SERVICE_DIR}/Gone.psi\n    NAME Gone\n    SERVICE gone\n'
    '        SITE ${GONE_SITE_FILES} /\n    DEPENDS ${Plugins_DEP}\n)\n'
    'psibase_package(\n    OUTPUT ${SERVICE_DIR}/GoneQueries.psi\n    NAME GoneQueries\n'
    '    SERVICE r-gone\n        WASM ${CMAKE_CURRENT_BINARY_DIR}/RGone.wasm\n)\n'
    'psibase_package(\n    OUTPUT ${SERVICE_DIR}/KeptTwin.psi\n    NAME KeptTwin\n'
    '    SERVICE twin\n'
    '        DATA GLOB ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Kept/ui/dist/* /\n)\n'
    'psibase_package(\n    NAME DevDefault\n'
    '    PACKAGE_DEPENDS Kept Gone GoneQueries KeptTwin\n)\n')


# For package-unknown: the rest of a tree beside the file a case gives. Kept and Other are
# declared by blocks, HttpServer by the folder cargo-psibase packages; TestOnly is a name
# only a manifest has, which no build list packages.
SELF_DECLARED = (
    'psibase_package(\n    NAME Kept\n)\n'
    'psibase_package(\n    NAME Other\n)\n'
    'cargo_psibase_package(\n    OUTPUT ${SERVICE_DIR}/HttpServer.psi\n'
    '    PATH packages/system/HttpServer\n)\n')
SELF_MANIFESTS = {
    'packages/system/HttpServer/Cargo.toml':
        '[package]\nname = "http-server-pkg"\n\n'
        '[package.metadata.psibase]\npackage-name = "HttpServer"\n',
    'rust/test_package/Cargo.toml':
        '[package]\nname = "tpack"\n\n[package.metadata.psibase]\npackage-name = "TestOnly"\n',
}
# For --sets: DevDefault names Kept and HttpServer; Kept names Other; HttpServer's manifest
# names Made (a tool's run makes it) and Nowhere (nothing does).
SELF_SETS = (
    'psibase_package(\n    NAME DevDefault\n    PACKAGE_DEPENDS Kept HttpServer\n)\n'
    'psibase_package(\n    NAME Kept\n    PACKAGE_DEPENDS "Other(^0.29.0)"\n)\n'
    'psibase_package(\n    NAME Other\n)\n'
    'cargo_psibase_package(\n    OUTPUT ${SERVICE_DIR}/HttpServer.psi\n'
    '    PATH packages/system/HttpServer\n)\n'
    'add_custom_command(OUTPUT x COMMAND tool -o ${dir}/Made.psi --name Made)\n')
SELF_SETS_MANIFEST = (
    '[package]\nname = "http-server-pkg"\n\n'
    '[package.metadata.psibase]\npackage-name = "HttpServer"\n\n'
    '[package.metadata.psibase.dependencies]\nMade = "0.29.0"\n')


# For caller-unmade: the rest of a tree beside the plugin file a case gives. Kept makes
# `kept`, `r-kept`, `spare` and, by its POSTINSTALL file, `kept-acct`; it carries the crate
# kept-plugin and names Other, which makes `other`. Made is built by cargo-psibase: its
# service crate `made` states no name (the plugin beside it has the crate's name too, and
# is no service), its query service states `made+1` after a comment and a description of
# another's service; `made-spare` and `made-acct` are its plain accounts. Apart makes
# `apart` and GoneService, a removed package, `gone-svc`; XLocal, a node's own package,
# `x-local`. BaseNames holds `held`, which a plugin of the tree lets through (held.rs), and
# `paged`, which only a page names (page.ts). Minimal, DevDefault and TestDefault are sets:
# only lists. Stated is a package that only a manifest states; it names Kept.
SELF_CALLER_LISTS = (
    'psibase_package(\n    NAME Kept\n    ACCOUNTS spare # a plain account\n'
    '    SERVICE kept\n        SERVER r-kept\n'
    '        DATA ${Plugins_OUTPUT_FILE_kept_plugin} /plugin.wasm\n    SERVICE r-kept\n'
    '    POSTINSTALL ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Kept/postinstall.json\n'
    '    PACKAGE_DEPENDS "Other(^0.29.0)" Made\n)\n'
    'psibase_package(\n    NAME Other\n    SERVICE other\n)\n'
    'psibase_package(\n    NAME Apart\n    SERVICE apart\n)\n'
    'psibase_package(\n    NAME GoneService\n    SERVICE gone-svc\n)\n'
    'psibase_package(\n    NAME XLocal\n    LOCAL\n    SERVICE x-local\n)\n'
    'cargo_psibase_package(\n    OUTPUT ${SERVICE_DIR}/Made.psi\n'
    '    PATH packages/user/Made\n)\n'
    'psibase_package(\n    NAME BaseNames\n    PACKAGE_DEPENDS Kept\n    ACCOUNTS\n'
    '        # Let through by a plugin\n        held\n'
    '        # Pages only: packages/user/Kept/ui/src/page.ts:1\n        paged\n)\n'
    'psibase_package(\n    NAME Minimal\n    PACKAGE_DEPENDS Kept BaseNames\n)\n'
    'write_package_index(package-index ${SERVICE_DIR} 1 Kept Other BaseNames Minimal)\n'
    'psibase_package(\n    NAME DevDefault\n    PACKAGE_DEPENDS Kept Made\n)\n'
    'psibase_package(\n    NAME TestDefault\n    PACKAGE_DEPENDS Kept Apart\n)\n')
SELF_CALLER_FILES = {
    'packages/user/Kept/postinstall.json':
        '[{"sender": "kept", "service": "accounts", "method": "newAccount",\n'
        '  "data": {"name": "kept-acct", "authService": "auth-any"}},\n'
        ' {"sender": "kept", "service": "kept", "method": "init", "data": {"name": "no"}}]\n',
    'packages/user/Kept/plugin/Cargo.toml': '[package]\nname = "kept-plugin"\n',
    'packages/user/Kept/plugin/src/held.rs':
        'assert_authorized_with_whitelist(FunctionName::set, vec!["held".into()])?;\n',
    'packages/user/Kept/ui/src/page.ts':
        '// (`unused` was named here once)\nexport const PAGED_APP = "paged";\n',
    'examples/stated/Cargo.toml':
        '[package]\nname = "stated-pkg"\n\n[package.metadata.psibase]\n'
        'package-name = "Stated"\n\n[package.metadata.psibase.dependencies]\n'
        'Kept = "0.29.0"\n',
    'examples/stated/client-plugin/Cargo.toml': '[package]\nname = "stated-plugin"\n',
    'packages/user/Made/Cargo.toml':
        '[package]\nname = "made-pkg"\n\n[package.metadata.psibase]\npackage-name = "Made"\n'
        'services = ["made"]\naccounts = [\n    "made-spare",\n]\n',
    'packages/user/Made/plugin/Cargo.toml': '[package]\nname = "made"\n',
    'packages/user/Made/plugin/src/lib.rs': 'bindings::export!(Made with_types_in bindings);\n',
    'packages/user/Made/service/Cargo.toml':
        '[package]\nname = "made"\n\n[package.metadata.psibase]\nserver = "r-made"\n'
        'postinstall = [\n    { sender = "accounts", service = "accounts", '
        'method = "newAccount", data = { name = "made-acct", authService = "auth-any" } },\n]\n',
    'packages/user/Made/service/src/lib.rs':
        '#[psibase::service(tables = "tables")]\nmod service {}\n',
    'packages/user/Made/query/Cargo.toml': '[package]\nname = "r-made"\n',
    'packages/user/Made/query/src/lib.rs':
        '// #[psibase::service(name = "not-this")]\n'
        '#[psibase::service(name = "other", dispatch = false)]\nmod other {}\n'
        '#[psibase::service(\n    name = "made+1",\n    query = "Query"\n)]\nmod service {}\n',
}
# For the reports: `other` and `made` are made by packages Kept names, `apart` by one
# it does not; and three comparisons of who calls with a fixed name: a quoted
# one, a constant of the runtime's that no package makes, and one that is not read.
SELF_CALLER_REPORTS = (
    'fn set() -> Result<(), Error> {\n    assert_authorized_with_whitelist(\n'
    '        FunctionName::set,\n'
    '        vec!["other".into(), "apart".into(), "made".into()],\n    )?;\n'
    '    if Client::get_sender() != "apart" {}\n'
    '    if host::sender() == card::LANDING {}\n'
    '    if calling_app()? != logic::ELSEWHERE {}\n}\n')


def self_standing(path=None, text=None):
    """(the manifests of the made-up tree, what its plugins give standing to), with one
    more plugin file when a case gives it."""
    manifests = dict((name, body) for name, body in SELF_CALLER_FILES.items()
                     if name.endswith('Cargo.toml'))
    plugins = dict((name, body) for name, body in SELF_CALLER_FILES.items()
                   if is_plugin_source(name))
    if path:
        plugins[path] = text
    return manifests, standing_of(*callers_of(plugins, crate_finder(manifests)))


def self_callers(path, text, ctx):
    """The caller rules on one plugin file of a case, beside the made-up rest of a tree."""
    manifests, written = self_standing(path, text)
    cmake = [('CMakeLists.txt', SELF_CALLER_LISTS)]
    accounts = accounts_of(cmake, manifests, SELF_CALLER_FILES.get)
    graph = packages_of(cmake, manifests)
    crate_names = dict((folder_of(name), manifest_names(body)[0])
                       for name, body in manifests.items())
    return check_callers(written, accounts, ctx.packages) \
        + check_apart(written, accounts, graph, crate_names, packages_at(manifests),
                      ctx.packages) \
        + check_held(accounts, graph, cmake, written, SELF_CALLER_FILES.get)[0]


def self_held(path, text):
    """The rules of the held names on one build list of a case, beside the made-up files
    and plugins of a tree."""
    manifests, written = self_standing()
    cmake = [(path, text)]
    return check_held(accounts_of(cmake, manifests, SELF_CALLER_FILES.get),
                      packages_of(cmake, manifests), cmake, written,
                      SELF_CALLER_FILES.get)[0]


def self_packages(path, text, ctx):
    """The package rule on one file of a case, beside the made-up rest of a tree."""
    cmake = [('declared.cmake', SELF_DECLARED)]
    manifests = dict(SELF_MANIFESTS)
    if is_cmake(path):
        cmake.append((path, text))
    else:
        manifests[path] = text
    return check_packages(packages_of(cmake, manifests), ctx.packages)


def self_check(path, text, ctx):
    base = posixpath.basename(path)
    if is_cmake(path):
        return check_cmake(path, text, ctx) + self_packages(path, text, ctx) \
            + self_held(path, text)
    if base == 'Cargo.toml':
        return check_cargo(path, text, ctx) + self_packages(path, text, ctx)
    if path == 'APPS.toml':
        return check_apps_toml(path, text, ctx)
    if base == 'package.json':
        return check_package_json(path, text, ctx)
    if is_summary(path):
        return check_document(path, text, ctx)
    if path in ('yarn.lock', '.pnp.cjs'):
        return check_lock(path, text, ctx)
    crate = 'packages/user/Kept/service' if path.endswith('.rs') else None
    found = check_asked(path, text, packages_of([('declared.cmake', SELF_DECLARED)],
                                                SELF_MANIFESTS), ctx.packages)
    if is_plugin_source(path):
        found += self_callers(path, text, ctx)
    for number, line in enumerate(text.split('\n'), 1):
        found += check_line(path, number, line, ctx, crate)
    return found


def self_test():
    entries = removedlist.parse(SELF_LIST, 'self-test')
    ctx = Context(entries, packages={'GoneService'},
                  crates={'gone', 'gone-core', 'gone-client-plugin', 'gone-cli-view', 'gone-miner'},
                  workspaces={'@psibase/gone-ui'})
    wrong = 0
    rules = []
    before, now = {}, {}
    check_cmake('packages/system/Kept/ui/kept-ui.cmake', SELF_BEFORE, ctx, None, before)
    check_cmake('packages/system/Kept/ui/kept-ui.cmake', SELF_NOW, ctx, None, now)
    ctx.targets = gone_targets(before, now)
    fine = sorted(before) == ['GoneUi', 'KeptDocs', 'KeptUiClientPlugins'] \
        and sorted(ctx.targets) == ['GoneUi']
    wrong += not fine
    print('%s %-15s %-45s of 3 targets declared before, 1 left with the app: %s'
          % ('ok   ' if fine else 'WRONG', 'target-gone', 'packages/system/Kept/ui/kept-ui.cmake',
             ', '.join(sorted(ctx.targets)) or 'none'))
    settled = Context(entries, packages={'KeptTwin'}, crates={'gone'})
    settle_packages(settled, ['CMakeLists.txt', 'packages/user/Kept/service/src/lib.rs'],
                    [('CMakeLists.txt', SELF_SETTLE)])
    said = sorted((f.rule, f.text.split()[0]) for f in check_cmake('CMakeLists.txt', SELF_SETTLE,
                                                                  settled))
    fine = settled.packages == {'Gone', 'GoneQueries'} \
        and said == [('package-decl', 'Gone'), ('package-decl', 'GoneQueries'),
                     ('package-dep', 'Gone'), ('package-dep', 'GoneQueries'),
                     ('package-file', 'Gone.psi'), ('package-file', 'GoneQueries.psi'),
                     ('package-source', 'GoneQueries')]
    wrong += not fine
    print('%s %-15s %-45s of 3 packages still declared, 2 are removed names: %s'
          % ('ok   ' if fine else 'WRONG', 'the names', 'a package block left in the build list',
             ', '.join(sorted(settled.packages)) or 'none'))
    if not fine:
        for rule, what in said:
            print('      %s %s' % (rule, what))
    here = 'packages/system/HttpServer/Cargo.toml'
    bad = closure_of(packages_of([('CMakeLists.txt', SELF_SETS)],
                                 {here: SELF_SETS_MANIFEST + 'Nowhere = "0.29.0"\n'}),
                     'DevDefault')
    good = closure_of(packages_of([('CMakeLists.txt', SELF_SETS)], {here: SELF_SETS_MANIFEST}),
                      'DevDefault')
    fine = bad == (['DevDefault', 'Kept', 'HttpServer', 'Other', 'Made', 'Nowhere'],
                   [('Nowhere', 'HttpServer')]) \
        and good == (['DevDefault', 'Kept', 'HttpServer', 'Other', 'Made'], [])
    wrong += not fine
    print('%s %-15s %-45s a set of 4 packages in all; a 5th that nothing declares is said: %s'
          % ('ok   ' if fine else 'WRONG', '--sets', 'what a set names, in full',
             ', '.join('%s (named by %s)' % pair for pair in bad[1]) or 'none'))
    # A removed package is asked for while a block still declares it: a block left in the
    # build list, or, with --as-if-removed, the block of a package that has not left yet.
    block = 'psibase_package(\n    NAME Gone\n)\n'
    left = packages_of([('CMakeLists.txt', SELF_DECLARED + block)], SELF_MANIFESTS)
    test = 'programs/psinode/tests/test_kept.py'
    asks = "a.boot(packages=['Kept', 'Gone'])\n"
    said = [f.text.split(',')[0] for f in check_asked(test, asks, left, {'Gone'})]
    fine = said == ['Gone'] and not check_asked(test, asks, left, set())
    wrong += not fine
    print('%s %-15s %-45s a removed package that a block still declares is said: %s'
          % ('ok   ' if fine else 'WRONG', 'package-asked',
             'asked for while its block is still there', ', '.join(said) or 'none'))
    # The accounts a made-up tree makes, and what the two reports of --callers say.
    manifests = dict((name, body) for name, body in SELF_CALLER_FILES.items()
                     if name.endswith('Cargo.toml'))
    lists_of = [('CMakeLists.txt', SELF_CALLER_LISTS)]
    accounts = accounts_of(lists_of, manifests, SELF_CALLER_FILES.get)
    made = dict((name, accounts.makers(name)) for name in accounts.made)
    fine = made == {
        'spare': ['Kept'], 'kept': ['Kept'], 'r-kept': ['Kept'], 'kept-acct': ['Kept'],
        'other': ['Other'], 'apart': ['Apart'], 'gone-svc': ['GoneService'],
        'made': ['Made'], 'made+1': ['Made'], 'made-spare': ['Made'], 'made-acct': ['Made'],
        'x-local': ['XLocal'], 'held': ['BaseNames'], 'paged': ['BaseNames']} \
        and accounts.makers('gone-svc', {'GoneService'}) == [] \
        and accounts.carried.get('kept-plugin') == ['Kept'] \
        and accounts.sets == ['Minimal', 'DevDefault', 'TestDefault']
    wrong += not fine
    print('%s %-15s %-45s 14 accounts of 7 packages, by a block, a manifest, a service '
          'macro and newAccount: %d read' % ('ok   ' if fine else 'WRONG', 'the accounts',
                                             'what the packages of a tree make', len(made)))
    plugin = 'packages/user/Kept/plugin/src/lib.rs'
    lists, compared = callers_of(
        {plugin: SELF_CALLER_REPORTS}, crate_finder(manifests),
        [('rust/psibase_client_plugin/src/card.rs', 'pub const LANDING: &str = "gone-app";\n')])
    crate_names = dict((folder_of(name), manifest_names(body)[0])
                       for name, body in manifests.items())
    apart = callers_apart(standing_of(lists), accounts, packages_of(lists_of, manifests),
                          crate_names)
    fine = apart == [(plugin, 4, 'apart', ['Apart'], ['Kept'], ['DevDefault', 'Minimal'])] \
        and not check_callers(standing_of(lists), accounts)
    wrong += not fine
    print('%s %-15s %-45s of 3 made accounts in a list, 1 is of a package the plugin\'s own '
          'does not name: %s' % ('ok   ' if fine else 'WRONG', '--callers', plugin,
                                 ', '.join(row[2] for row in apart) or 'none'))
    fine = [(line, name) for _, line, name, _ in compared] == [(6, 'apart'), (7, 'gone-app'),
                                                                (8, None)]
    wrong += not fine
    print('%s %-15s %-45s 3 comparisons of who calls with a fixed name: %s'
          % ('ok   ' if fine else 'WRONG', '--callers', plugin,
             ', '.join(str(name) for _, _, name, _ in compared) or 'none'))
    for rule, path, bad, good in SELF_CASES:
        failing = [f for f in self_check(path, bad, ctx) if f.rule == rule]
        passing = self_check(path, good, ctx)
        fine = bool(failing) and not passing
        wrong += not fine
        rules.append(rule)
        print('%s %-15s %-45s fails on the made-up input (%d), passes when mended (%d left)'
              % ('ok   ' if fine else 'WRONG', rule, path, len(failing), len(passing)))
        if not fine:
            for finding in failing + passing:
                print('      %s' % finding)
    # The list's own rules, and the rule for a listed path that is still tracked.
    refused = 0
    for text in ('packages/user/Gone/\n', '## nowhere: x\na/\n', '## retired: x\na/*\n',
                 '## retired: x\n../a/\n', '## retired: x\na/\na/\n', '## retired: x\na/\na/b\n',
                 '## retired: x\n#= thing y\na/\n'):
        try:
            removedlist.parse(text, 'self-test')
        except removedlist.ListError:
            refused += 1
    fine = refused == 7
    wrong += not fine
    print('%s %-15s %-45s 7 lists not in the format: %d refused'
          % ('ok   ' if fine else 'WRONG', 'the list', LIST_NAME, refused))
    covered = [removedlist.covering(entries, p) is not None for p in
               ('packages/user/Gone', 'packages/user/Gone/a/b', 'tools/gone-tool.sh')]
    kept = [removedlist.covering(entries, p) is None for p in
            ('packages/user/GoneNot/a', 'packages/user', 'tools/gone-tool.sh.txt', 'apps')]
    fine = all(covered) and all(kept)
    wrong += not fine
    print('%s %-15s %-45s 3 paths under the list, 4 beside it'
          % ('ok   ' if fine else 'WRONG', 'the list', 'what a listed path covers'))
    mentions = removedlist.parse_mentions('#~ tools/check-kept.sh packages/user/Gone/\n')
    made = self_check('tools/check-kept.sh', "SKIPPED = ['packages/user/Gone/']\n", ctx) \
        + self_check('tools/other.sh', "SKIPPED = ['packages/user/Gone/']\n", ctx) \
        + check_cmake('CMakeLists.txt', 'add_subdirectory(packages/user/Gone)\n', ctx)
    stay, used = pass_over(made, mentions)
    fine = len(made) == 4 and len(stay) == 3 and list(used.values()) == [1]
    wrong += not fine
    print('%s %-15s %-45s 1 of 4 findings passed over: the one the list names'
          % ('ok   ' if fine else 'WRONG', 'the list', 'a mention that breaks nothing (#~)'))
    missing = sorted(set(RULES) - set(rules) - {'still-tracked'})
    if missing:
        wrong += 1
        print('WRONG no case for: %s' % ', '.join(missing))
    print('check-tree: self-test %s (%d cases, %d rules; still-tracked is shown by a run '
          'on a tree with a listed path in it)'
          % ('FAILED' if wrong else 'passed', len(SELF_CASES), len(set(rules))))
    return 1 if wrong else 0


RULES = ('still-tracked', 'cmake-subdir', 'cmake-path', 'cmake-test', 'cmake-target',
         'target-gone', 'cmake-crate', 'cmake-workspace', 'package-decl', 'package-source',
         'package-dep', 'package-unknown', 'package-index', 'package-file', 'cargo-member',
         'cargo-path', 'cargo-dep',
         'cargo-profile', 'apps-toml', 'yarn-workspace', 'yarn-dep', 'doc-link', 'package-asked',
         'caller-unmade', 'caller-apart', 'held-unused', 'held-unlisted', 'script-path',
         'source-path', 'data-path', 'yarn-lock')


def main(argv):
    arguments = argv[1:]
    if arguments == ['--self-test']:
        return self_test()
    if len(arguments) == 2 and arguments[0] == '--sets':
        try:
            return show_sets(removedlist.toplevel(), arguments[1].split(','))
        except RuntimeError as error:
            print('check-tree: %s; nothing was checked' % error)
            return 3
    if arguments == ['--callers']:
        try:
            return show_callers(removedlist.toplevel())
        except RuntimeError as error:
            print('check-tree: %s; nothing was checked' % error)
            return 3
    pending_ok = as_if_removed = locks = False
    list_file = None
    while arguments:
        argument = arguments.pop(0)
        if argument == '--pending-ok':
            pending_ok = True
        elif argument == '--as-if-removed':
            as_if_removed = True
        elif argument == '--locks':
            locks = True
        elif argument == '--list' and arguments:
            list_file = arguments.pop(0)
        else:
            sys.stderr.write(__doc__)
            return 2
    if pending_ok and as_if_removed:
        sys.stderr.write(__doc__)
        return 2
    try:
        top = removedlist.toplevel()
    except RuntimeError as error:
        print('check-tree: %s; nothing was checked' % error)
        return 3
    try:
        findings, notes, ctx = run(top, list_file, pending_ok, as_if_removed, locks)
    except (removedlist.ListError, OSError) as error:
        print('check-tree: %s' % error)
        return 2
    for finding in findings:
        print(finding)
    for note in notes:
        print('check-tree: note: %s' % note)
    print('check-tree: %d findings; %d removed paths, and the names that left with them: '
          '%d packages, %d crates, %d yarn workspaces, %d cmake targets'
          % (len(findings), len(ctx.entries), len(ctx.packages), len(ctx.crates),
             len(ctx.workspaces), len(ctx.targets)))
    return 1 if findings else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

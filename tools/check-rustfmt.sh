#!/bin/sh
# One style for the tree's Rust: rustfmt's default (rustfmt.toml at the root).
#
#   tools/check-rustfmt.sh            names every file that is not formatted; exits 1 if any
#   tools/check-rustfmt.sh --write    formats them
#   tools/check-rustfmt.sh --list     names every file it looks at, with its edition
#
# The ctest entry rs-test-fmt runs the first form. It needs the app checkouts,
# rustfmt, git and python3. Run tools/fetch-apps.py before using it.
#
# What is formatted: every .rs file that git tracks, or would add, under
# INCLUDED below. What is left exactly as it is, and why: EXCLUDED below
# (rustfmt's own `ignore` option is not in the stable toolchain, so the list
# is applied here). A file git ignores is not looked at: the bindings.rs that
# a plugin's build writes, anything under a target directory.
#
# Each file is formatted by itself, with the edition of the crate it is in
# (the nearest Cargo.toml with a [package]; `edition.workspace = true` is
# followed to the workspace). That is what `cargo fmt` gives each file, and
# `cargo fmt` in a workspace of this tree leaves the same result; it is not
# what runs here because rustfmt, started on a crate root, stops at a `mod`
# whose file is not there, and a plugin's `mod bindings;` is not there until
# the plugin has been built: fifty-four crates would go unchecked in a tree
# that has not been built, and nothing would say so.
#
# The formatter of record is the one of the toolchain of record
# (packages/rust-toolchain.toml). Another release of rustfmt may want a few
# lines differently; the script says so when the release differs.
exec python3 - "$0" "$@" <<'PYTHON'
import os
import re
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

RUSTFMT_OF_RECORD = '1.11.0'

INCLUDED = [
    'rust/',
    'packages/system/',
    'packages/user/',
    'packages/local/',
    'packages/plugin-workspace-hack/',
    'apps/',
    'examples/',
    'tools/',
]

# (path, reason). A path that ends in '/' is a directory.
EXCLUDED = [
    ('rust/psibase_macros/psibase-macros-derive/tests/authorized/',
     'compile-error cases: the .stderr beside each quotes its lines and their numbers'),
    ('rust/cargo-psibase/test-data/', 'test data'),
]
# Outside INCLUDED, so never looked at; named here so that the reason is written down.
NOT_INCLUDED = [
    ('external/', 'other repositories, at pinned commits'),
    ('packages/deprecated/', 'not built'),
    ('package-templates/', 'templates with placeholders: not Rust until generated'),
    ('doc/, experiments/', 'not part of the build'),
]
# Directory names that are never source: build outputs and fetched packages.
EXCLUDED_COMPONENTS = ('target', 'node_modules', 'build')

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(sys.argv[1])))
sys.path.insert(0, os.path.join(ROOT, 'tools'))
from app_sources import linked_rust_sources

mode = 'check'
for a in sys.argv[2:]:
    if a == '--write':
        mode = 'write'
    elif a == '--list':
        mode = 'list'
    elif a == '--check':
        mode = 'check'
    else:
        sys.exit('usage: tools/check-rustfmt.sh [--write | --list]')


def included(rel):
    if any(c in EXCLUDED_COMPONENTS for c in rel.split('/')[:-1]):
        return False
    if any(rel == p or (p.endswith('/') and rel.startswith(p)) for p, _ in EXCLUDED):
        return False
    return any(rel.startswith(p) for p in INCLUDED)


def files():
    out = subprocess.run(['git', '-C', ROOT, 'ls-files', '-co', '--exclude-standard', '-z', '--', '*.rs'],
                         check=True, capture_output=True).stdout.decode('utf-8')
    paths = set(out.split('\0'))
    paths.update(linked_rust_sources(ROOT, include_untracked=True))
    return sorted(f for f in paths
                  if f and included(f) and os.path.isfile(os.path.join(ROOT, f)))


SECTION = re.compile(r'^\s*\[([^\]]+)\]\s*(#.*)?$')
EDITION = re.compile(r'^\s*edition\s*=\s*"(\d+)"')
EDITION_INHERITED = re.compile(r'^\s*edition(\.workspace\s*=\s*true|\s*=\s*\{\s*workspace\s*=\s*true\s*\})')
manifest_cache = {}


def manifest(directory):
    """(has [package], its edition or 'workspace' or None, [workspace.package] edition or None)"""
    if directory not in manifest_cache:
        path = os.path.join(ROOT, directory, 'Cargo.toml')
        found = None
        if os.path.isfile(path):
            package = False
            edition = None
            workspace_edition = None
            section = ''
            with open(path, encoding='utf-8') as f:
                for line in f:
                    m = SECTION.match(line)
                    if m:
                        section = m.group(1).strip()
                        package = package or section == 'package'
                    elif section in ('package', 'workspace.package'):
                        m = EDITION.match(line)
                        if m and section == 'package':
                            edition = m.group(1)
                        elif m:
                            workspace_edition = m.group(1)
                        elif section == 'package' and EDITION_INHERITED.match(line):
                            edition = 'workspace'
            found = (package, edition, workspace_edition)
        manifest_cache[directory] = found
    return manifest_cache[directory]


def parents(directory):
    while True:
        yield directory
        if not directory:
            return
        directory = os.path.dirname(directory)


def edition_of(rel):
    """The edition of the crate the file is in; cargo's default where a crate names none."""
    for directory in parents(os.path.dirname(rel)):
        m = manifest(directory)
        if m and m[0]:
            if m[1] != 'workspace':
                return m[1] or '2015'
            for up in parents(directory):
                w = manifest(up)
                if w and w[2]:
                    return w[2]
            raise SystemExit('%s/Cargo.toml inherits an edition that no workspace above it gives' % directory)
    # Not in a crate (a script, a loose example).
    return '2021'


def formatted(item):
    """(file, its text now, what rustfmt makes of it or None, error text)"""
    rel, edition = item
    path = os.path.join(ROOT, rel)
    with open(path, 'rb') as f:
        now = f.read()
    # From standard input rustfmt formats this text and does not follow `mod`.
    # It looks for rustfmt.toml from the directory it runs in.
    # rustfmt does not always settle in one pass (a `return` in a match arm
    # gets its braces on the second), so its output is given back to it
    # until it returns what it was given.
    text = now
    for _ in range(5):
        r = subprocess.run(['rustfmt', '--edition', edition, '--emit', 'stdout'],
                           input=text, capture_output=True, cwd=os.path.dirname(path))
        if r.returncode != 0:
            return rel, now, None, r.stderr.decode('utf-8', 'replace').strip()
        if r.stdout == text:
            return rel, now, text, ''
        text = r.stdout
    return rel, now, None, 'rustfmt does not settle on a result for this file'


def rustfmt_note():
    v = subprocess.run(['rustfmt', '--version'], capture_output=True, text=True).stdout.strip()
    if not v.startswith('rustfmt ' + RUSTFMT_OF_RECORD + '-'):
        return 'note: this is %s; the tree is formatted by rustfmt %s' % (v, RUSTFMT_OF_RECORD)
    return ''


def rustfmt_missing():
    """Why rustfmt cannot run here, or '' when it can. A toolchain without the
    component still has rustup's `rustfmt` on PATH, which fails on every file."""
    try:
        r = subprocess.run(['rustfmt', '--version'], capture_output=True, text=True)
    except FileNotFoundError:
        return 'rustfmt is not installed (rustup component add rustfmt)'
    if r.returncode != 0:
        return 'rustfmt is not installed for this toolchain (rustup component add rustfmt): ' + \
            (r.stderr.strip().splitlines() or [''])[0]
    return ''


all_files = [(f, edition_of(f)) for f in files()]
if mode != 'list':
    missing = rustfmt_missing()
    if missing:
        # Exit 3: nothing was checked. ctest shows rs-test-fmt as skipped, not passed.
        sys.stderr.write(missing + '\n')
        sys.exit(3)
if mode == 'list':
    for f, edition in all_files:
        print('%s %s' % (edition, f))
    for p, why in EXCLUDED + NOT_INCLUDED:
        print('excluded: %s (%s)' % (p, why))
    sys.exit(0)

try:
    with ThreadPoolExecutor(os.cpu_count() or 4) as pool:
        results = list(pool.map(formatted, all_files))
except FileNotFoundError:
    sys.exit('rustfmt was not found (rustup component add rustfmt)')

failed = [(f, err) for f, _, new, err in results if new is None]
differ = [(f, new) for f, now, new, _ in results if new is not None and new != now]
for f, err in failed:
    sys.stderr.write('%s: rustfmt could not format it:\n%s\n' % (f, err))

if mode == 'check':
    if differ:
        print('Not formatted (%d of %d): tools/check-rustfmt.sh --write formats them' % (len(differ), len(all_files)))
        for f, _ in differ:
            print(f)
        note = rustfmt_note()
        if note:
            print(note)
    elif not failed:
        print('Rust is formatted (%d files)' % len(all_files))
    sys.exit(2 if failed else 1 if differ else 0)

for f, new in differ:
    with open(os.path.join(ROOT, f), 'wb') as h:
        h.write(new)
print('Formatted %d of %d files' % (len(differ), len(all_files)))
for f, _ in differ:
    print(f)
sys.exit(2 if failed else 0)
PYTHON

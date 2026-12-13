#!/usr/bin/env python3
"""The import gate: every service wasm imports only what the host API table offers, with the table's types, and
exports the entry points with the table's types.

    check-wasm-imports.py [--table FILE] [--debug-chain] [--local] [--list] [--source DIR] PATH...

PATH is a .wasm file, a .psi package, or a directory (walked for both). Exit 0 when every service module passes,
1 on any offender (each printed as  file: what), 2 when the table or an argument cannot be read.

What is checked
  * In a .psi: every `service/**.wasm` (the services, their index services). A package whose meta.json says
    `"scope": "local"` holds node-local services: its modules may also import the entries gated `local`.
    Other wasm of a package (`data/`, `site/`: plugins, pages' modules, command line tools) are not services and are
    counted, not checked.
  * A .wasm file named on the command line is checked as a service (with --local: as a node-local one).
  * In a directory walk a bare .wasm is checked only if it looks like a service: it exports `called`. The others
    (tester programs, components, pages' modules) are counted, not checked. A bare .wasm does not say whether it is
    a node-local service (a package does): --local-name GLOB names those that are. --skip GLOB leaves paths out of a
    walk (test corpora that are wrong on purpose, helper programs that export `called` but are run by the build).
    The packages directory of a build is the set of record; a walk of the whole build directory is the wider net.
  * A wasm component (not a core module) is never a service: counted, not checked.

The table (JSON; default doc/consensus/host-api.json of this script's tree; the nodes read the same file):
    { "numbers": {...},
      "imports": [ { "module": "env", "name": "kvGet", "params": ["i32", ...], "results": ["i32"],
                     "gate": "chain" | "local" | "debug", "indexGas": ... }, ... ],
      "exports": [ { "name": "called", "params": [...], "results": [], "required": "always" | "never" | "arguments" } ] }
  The rule is the node's. Every import must be a function found by module and name with exactly those types. A
  `local` entry passes only for a node-local service. A `debug` entry passes for a chain service only with
  --debug-chain, for a node-local one always. Every listed export that is present must be a function of that type;
  an `always` one must be present; `never` and `arguments` ones may be absent. Only the members named here are read:
  `numbers` (a value there may be null), `indexGas`, `arguments` and any other member of an entry are passed over.

  --summary counts the offences per kind (not in the table / another type / debug-gated / local-gated / export)
  and per import or export, and lists the modules with no offence: the work list of a change of the table.

  Which modules are node-local is printed at the end of every run: a package whose meta.json has "scope": "local"
  (so packages/local), a bare .wasm matched by --local-name, or every module with --local.

--source DIR walks a source tree for the wasm that no build makes, so that none passes unseen. It never changes the
exit code (fixtures are wrong on purpose); every find is printed:
  * a checked-in .wasm: its imports are held against the table as a service's would be (`fixture ok`, or
    `fixture: <what>`); components are counted;
  * a .wat file that imports from `env`: the NAMES that are not in the table (types are not read from text):
    `not checked: .wat source`;
  * wasm embedded in a source file (inline WAT with an `env` import, wasm bytes as hex or as a byte list,
    `include_bytes!` of a .wasm): `not checked: embedded`, with the file, the line and the `env` names seen there.
Directories named .git, node_modules, target or build* are not entered. `packages/deprecated` is never entered, in
any walk, and each run prints one line saying so.

Python standard library only.
"""
import argparse
import fnmatch
import json
import os
import re
import sys
import zipfile

VALTYPE = {0x7f: 'i32', 0x7e: 'i64', 0x7d: 'f32', 0x7c: 'f64', 0x7b: 'v128', 0x70: 'funcref', 0x6f: 'externref'}
KIND = {0: 'function', 1: 'table', 2: 'memory', 3: 'global', 4: 'tag'}


class Bad(Exception):
    pass


class Reader:
    def __init__(self, data, pos=0, end=None):
        self.d, self.p, self.end = data, pos, len(data) if end is None else end

    def byte(self):
        if self.p >= self.end:
            raise Bad('truncated')
        b = self.d[self.p]
        self.p += 1
        return b

    def u32(self):
        v = shift = 0
        while True:
            b = self.byte()
            v |= (b & 0x7f) << shift
            if not b & 0x80:
                return v
            shift += 7
            if shift > 35:
                raise Bad('a number is too long')

    def skip_leb(self):
        while self.byte() & 0x80:
            pass

    def name(self):
        n = self.u32()
        if self.p + n > self.end:
            raise Bad('truncated')
        s = self.d[self.p:self.p + n]
        self.p += n
        return s.decode('utf-8', 'replace')

    def valtype(self):
        b = self.byte()
        if b not in VALTYPE:
            raise Bad('value type 0x%02x' % b)
        return VALTYPE[b]

    def limits(self):
        flags = self.byte()
        self.skip_leb()
        if flags & 1:
            self.skip_leb()


def parse(data):
    """a core module's types, imports, function type indices and exports; None for a component"""
    if data[:4] != b'\0asm':
        raise Bad('not wasm')
    if data[4:8] != b'\x01\0\0\0':
        return None                       # a component (or another layer): not a core module
    r = Reader(data, 8)
    types, imports, funcs, exports = [], [], [], []
    while r.p < r.end:
        sid = r.byte()
        size = r.u32()
        s = Reader(data, r.p, r.p + size)
        if s.end > len(data):
            raise Bad('truncated')
        r.p += size
        if sid == 1:
            for _ in range(s.u32()):
                form = s.byte()
                if form != 0x60:
                    types.append(None)    # not a plain function type (GC proposals): no service uses one
                    raise Bad('type form 0x%02x' % form)
                params = [s.valtype() for _ in range(s.u32())]
                results = [s.valtype() for _ in range(s.u32())]
                types.append((params, results))
        elif sid == 2:
            for _ in range(s.u32()):
                module, field = s.name(), s.name()
                kind = s.byte()
                ti = None
                if kind == 0:
                    ti = s.u32()
                elif kind == 1:
                    s.byte()
                    s.limits()
                elif kind == 2:
                    s.limits()
                elif kind == 3:
                    s.byte()
                    s.byte()
                elif kind == 4:
                    s.byte()
                    s.u32()
                else:
                    raise Bad('import kind %d' % kind)
                imports.append((module, field, kind, ti))
        elif sid == 3:
            funcs = [s.u32() for _ in range(s.u32())]
        elif sid == 7:
            for _ in range(s.u32()):
                field = s.name()
                kind = s.byte()
                exports.append((field, kind, s.u32()))
    return {'types': types, 'imports': imports, 'funcs': funcs, 'exports': exports}


def sig(params, results):
    return '(%s) -> (%s)' % (', '.join(params), ', '.join(results))


def read_table(path):
    with open(path) as f:
        j = json.load(f)

    imports = {}
    for e in j['imports']:
        if e['gate'] not in ('chain', 'local', 'debug'):
            raise ValueError('import %s: gate %r' % (e['name'], e['gate']))
        imports[(e['module'], e['name'])] = (list(e['params']), list(e['results']), e['gate'])
    exports = {}
    for e in j['exports']:
        if e['required'] not in ('always', 'never', 'arguments'):
            raise ValueError('export %s: required %r' % (e['name'], e['required']))
        exports[e['name']] = (list(e['params']), list(e['results']), e['required'] == 'always')
    return imports, exports


def check(mod, table, local, debug, kinds=None):
    """the offences of one core module, as texts; `kinds` collects (kind, name) of each"""
    imports, exports = table
    out = []
    kinds = [] if kinds is None else kinds
    for module, field, kind, ti in mod['imports']:
        name = '%s.%s' % (module, field)
        if kind != 0:
            out.append('imports %s, a %s: only functions may be imported' % (name, KIND.get(kind, kind)))
            kinds.append(('import that is not a function', name))
            continue
        e = imports.get((module, field))
        if e is None:
            out.append('imports %s, which is not in the table' % name)
            kinds.append(('import not in the table', name))
            continue
        params, results, gate = e
        if gate == 'debug' and not debug and not local:
            kinds.append(('import gated debug', name))
            out.append('imports %s, a debug import (a chain service may import it only on a debug chain: --debug-chain)' % name)
        if gate == 'local' and not local:
            kinds.append(('import gated local', name))
            out.append('imports %s, which only a node-local service may import' % name)
        if ti is None or ti >= len(mod['types']):
            out.append('imports %s with a type index outside the module' % name)
            continue
        have = mod['types'][ti]
        if have[0] != params or have[1] != results:
            out.append('imports %s as %s; the table has %s' % (name, sig(*have), sig(params, results)))
            kinds.append(('import of another type', name))
    n_imported = sum(1 for i in mod['imports'] if i[2] == 0)
    seen = set()
    for field, kind, index in mod['exports']:
        e = exports.get(field)
        if e is None:
            continue
        seen.add(field)
        params, results, _ = e
        if kind != 0:
            out.append('exports %s, a %s: it must be a function %s' % (field, KIND.get(kind, kind), sig(params, results)))
            kinds.append(('export of another type', field))
            continue
        if index < n_imported:
            ti = [i for i in mod['imports'] if i[2] == 0][index][3]
        elif index - n_imported < len(mod['funcs']):
            ti = mod['funcs'][index - n_imported]
        else:
            ti = None
        have = mod['types'][ti] if ti is not None and ti < len(mod['types']) else None
        if have is None or have[0] != params or have[1] != results:
            out.append('exports %s as %s; the table has %s' % (field, sig(*have) if have else '?', sig(params, results)))
            kinds.append(('export of another type', field))
    for field, (params, results, required) in sorted(exports.items()):
        if required and field not in seen:
            out.append('does not export %s, a function %s' % (field, sig(params, results)))
            kinds.append(('export missing', field))
    return out


def deprecated(root, dirs):
    """packages/deprecated is in no build, workspace, package set or test (packages/Cargo.toml excludes it) and is not
    migrated: it is not entered, and every run says so"""
    if os.path.basename(root) == 'packages' and 'deprecated' in dirs:
        dirs.remove('deprecated')
        print('skipped: %s: in no build, workspace, package set or test; not migrated'
              % os.path.join(root, 'deprecated'))


class Run:
    def __init__(self, table, args):
        self.table, self.args = table, args
        self.checked = self.offenders = self.local = 0
        self.skipped = {}
        self.lines = []
        self.used = {}
        self.kinds = {}
        self.clean = []

    def skip(self, why):
        self.skipped[why] = self.skipped.get(why, 0) + 1

    def module(self, label, data, local, service=None):
        """service: True = check; None = check only if it looks like a service"""
        try:
            mod = parse(data)
        except Bad as e:
            if service:
                self.offenders += 1
                self.lines.append('%s: cannot be read as wasm: %s' % (label, e))
            else:
                self.skip('unreadable, not named as a service')
            return
        if mod is None:
            if service and self.args.strict_named:
                self.offenders += 1
                self.lines.append('%s: a component, not a core module' % label)
            else:
                self.skip('component')
            return
        if service is None and not any(f == 'called' and k == 0 for f, k, _ in mod['exports']):
            self.skip('no `called` export (not a service)')
            return
        self.checked += 1
        self.local += 1 if (local or self.args.local) else 0
        for module, field, kind, _ in mod['imports']:
            self.used['%s.%s' % (module, field)] = self.used.get('%s.%s' % (module, field), 0) + 1
        kinds = []
        bad = check(mod, self.table, local or self.args.local, self.args.debug_chain, kinds)
        for k in set(kinds):
            self.kinds[k] = self.kinds.get(k, 0) + 1
        if not bad:
            self.clean.append(label)
        if bad:
            self.offenders += 1
            for b in bad:
                self.lines.append('%s: %s' % (label, b))
        elif self.args.list:
            self.lines.append('%s: ok (%d imports)' % (label, len(mod['imports'])))

    def psi(self, path):
        try:
            z = zipfile.ZipFile(path)
        except (zipfile.BadZipFile, OSError) as e:
            self.offenders += 1
            self.lines.append('%s: cannot be read as a package: %s' % (path, e))
            return
        with z:
            names = z.namelist()
            local = False
            if 'meta.json' in names:
                try:
                    local = json.loads(z.read('meta.json')).get('scope') == 'local'
                except ValueError:
                    pass
            for n in names:
                if not n.endswith('.wasm') and not n.endswith('.wasm.br'):
                    continue
                if n.startswith('service/') and n.endswith('.wasm'):
                    self.module('%s!%s' % (path, n), z.read(n), local, True)
                else:
                    self.skip('in a package, outside service/')

    def path(self, p, named=True):
        if os.path.isdir(p):
            for root, dirs, files in os.walk(p):
                dirs.sort()
                deprecated(root, dirs)
                for f in sorted(files):
                    if f.endswith('.psi') or f.endswith('.wasm'):
                        self.path(os.path.join(root, f), False)
        elif not named and any(fnmatch.fnmatch(p, g) for g in self.args.skip):
            self.skip('skipped by --skip')
        elif p.endswith('.psi'):
            self.psi(p)
        elif p.endswith('.wasm'):
            local = any(fnmatch.fnmatch(os.path.basename(p), g) for g in self.args.local_name)
            with open(p, 'rb') as f:
                self.module(p, f.read(), local, True if named else None)
        else:
            raise SystemExit('%s: neither a .wasm, a .psi nor a directory' % p)


WAT_IMPORT = re.compile(r'\(\s*import\s+\\?"env\\?"\s+\\?"([^"\\]+)\\?"')
EMBEDDED = re.compile(r'0061736d0100|\\0asm|\\x00asm|0x00,\s*0x61,\s*0x73,\s*0x6d|include_bytes!\([^)]*\.wasm|b"\\0asm')
SOURCE_EXT = ('.rs', '.cpp', '.hpp', '.h', '.c', '.cc', '.py', '.ts', '.tsx', '.js', '.mjs', '.sh', '.cmake', '.txt', '.md')


def source(run, top):
    table = run.table[0]
    names = set(n for (_, n) in table)
    for root, dirs, files in os.walk(top):
        dirs[:] = sorted(d for d in dirs if d not in ('.git', 'node_modules', 'target') and not d.startswith('build'))
        deprecated(root, dirs)
        for f in sorted(files):
            p = os.path.join(root, f)
            if f.endswith('.wasm'):
                try:
                    with open(p, 'rb') as fh:
                        mod = parse(fh.read())
                except (Bad, OSError) as e:
                    print('source: %s: fixture: cannot be read as wasm: %s' % (p, e))
                    continue
                if mod is None:
                    run.skip('source: checked-in component')
                    continue
                bad = [b for b in check(mod, run.table, True, True) if not b.startswith('does not export')]
                print('source: %s: %s' % (p, 'fixture ok (%d imports)' % len(mod['imports']) if not bad else 'fixture: ' + '; '.join(bad)))
            elif f.endswith('.wat'):
                try:
                    text = open(p, errors='replace').read()
                except OSError:
                    continue
                used = sorted(set(WAT_IMPORT.findall(text)))
                if used:
                    out = [n for n in used if n not in names]
                    print('source: %s: not checked: .wat source; env names: %s; not in the table: %s'
                          % (p, ', '.join(used), ', '.join(out) or '-'))
            elif f.endswith(SOURCE_EXT) and os.path.abspath(p) != os.path.abspath(__file__):
                try:
                    lines = open(p, errors='replace').read().split('\n')
                except OSError:
                    continue
                hits = [i + 1 for i, l in enumerate(lines) if WAT_IMPORT.search(l) or EMBEDDED.search(l)]
                if hits:
                    used = sorted(set(n for l in lines for n in WAT_IMPORT.findall(l)))
                    print('source: %s: not checked: embedded (line %s%s); env names: %s; not in the table: %s'
                          % (p, hits[0], ', +%d more' % (len(hits) - 1) if len(hits) > 1 else '', ', '.join(used) or '(bytes)',
                             ', '.join(n for n in used if n not in names) or '-'))


def main():
    here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    ap.add_argument('--table', default=os.path.join(here, 'doc', 'consensus', 'host-api.json'))
    ap.add_argument('--debug-chain', action='store_true', help='allow the imports gated `debug`')
    ap.add_argument('--local', action='store_true', help='take every module as a node-local service')
    ap.add_argument('--list', action='store_true', help='print the modules that pass too, and the imports in use')
    ap.add_argument('--skip', action='append', default=[], metavar='GLOB', help='in a directory walk, leave out the paths that match (counted)')
    ap.add_argument('--local-name', action='append', default=[], metavar='GLOB', help='a bare .wasm whose file name matches is a node-local service')
    ap.add_argument('--summary', action='store_true', help='counts per kind and per name, and the modules with no offence, instead of the lines')
    ap.add_argument('--strict-named', action='store_true', help='a component named as a service is an offender')
    ap.add_argument('--source', action='append', default=[], metavar='DIR', help='a source tree: report the wasm no build makes')
    ap.add_argument('paths', nargs='*')
    args = ap.parse_args()
    try:
        table = read_table(args.table)
    except (OSError, ValueError, KeyError, TypeError) as e:
        print('%s: the table cannot be read: %r' % (args.table, e), file=sys.stderr)
        return 2
    run = Run(table, args)
    for p in args.paths:
        if not os.path.exists(p):
            print('%s: no such path' % p, file=sys.stderr)
            return 2
        run.path(p)
    for d in args.source:
        source(run, d)
    if not args.summary:
        for l in run.lines:
            print(l)
    else:
        by_kind = {}
        for (kind, name), n in run.kinds.items():
            by_kind.setdefault(kind, []).append((n, name))
        for kind in sorted(by_kind):
            print('%s:' % kind)
            for n, name in sorted(by_kind[kind], key=lambda x: (-x[0], x[1])):
                print('  %-28s %d modules' % (name, n))
        print('modules with no offence: %d' % len(run.clean))
        for label in run.clean:
            print('  ' + label)
    if args.list:
        for name in sorted(run.used):
            print('in use: %-28s %d modules' % (name, run.used[name]))
        unused = sorted('%s.%s' % k for k in table[0] if '%s.%s' % k not in run.used)
        print('in the table, imported by none: %s' % (', '.join(unused) or '-'))
    print('%d service modules checked, %d with offences; table %s (%d imports, %d export rules)'
          % (run.checked, run.offenders, args.table, len(table[0]), len(table[1])))
    print('  node-local (may import the `local` entries): %d of them, by: a package with "scope": "local"%s%s'
          % (run.local, ''.join(', --local-name %s' % g for g in args.local_name), ', --local (all)' if args.local else ''))
    for why in sorted(run.skipped):
        print('  not checked: %d, %s' % (run.skipped[why], why))
    if not args.paths and args.source:
        return 0
    if run.checked == 0:
        print('no service module found: nothing was checked', file=sys.stderr)
        return 2
    return 1 if run.offenders else 0


if __name__ == '__main__':
    sys.exit(main())

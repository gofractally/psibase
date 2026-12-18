"""The DECLARED types of a built package, for md_to_model.py to join to the
document's entries by name.

Read from (nothing is written there):

  the package (a zip, e.g. build/share/psibase/packages/Tokens.psi)
    service/<account>.json           actions (arguments, result), history and
                                     merkle events, tables (row type, indexes),
                                     named types
    service/<account>/1.json         the query service's actions and types
    service/<account>/1.query.graphql  the query schema: root fields, types

  the machine-generated listing (tools/schema-docs/schema-docs output, a .md)
    "## 6. Client plugin"            the plugin's methods, events and types, as
                                     its own `schema` export gives them (the
                                     package carries them only inside a wasm)
    "### UI events"                  the Rust enum of the UI events: the package
                                     declares no UI event in any schema, so
                                     this is the source's declaration

Types are written the way the listing writes them: u8, u32, text, bytes,
bool, optional X, list of X, or a type's name.
"""
import json
import re
import zipfile


def _simple(path_type):
    """a::b::Name<c::d::X> -> Name<X>"""
    return re.sub(r'(?:[A-Za-z_]\w*::)+', '', path_type)


class JsonSchema:
    def __init__(self, schema):
        self.s = schema
        self.types = {t['name']: t['type'] for t in schema['types']['types']}

    def show(self, node):
        if node is None:
            return None
        v = node['value']
        (kind, body), = v.items()
        if kind == 'Type':
            name = body['type']
            if not name.startswith('@'):
                return name
            return self.show(self.types[name])
        if kind == 'Int':
            return ('i' if body['isSigned'] else 'u') + str(body['bits'])
        if kind == 'Float':
            return 'f' + str(body.get('exp', 0) + body.get('mantissa', 0))
        if kind == 'Custom':
            cid = body['id']
            if cid == 'bool':
                return 'bool'
            if cid in ('utf8', 'string'):
                return 'text'
            if cid == 'hex':
                (ik, ib), = body['type']['value'].items()
                if ik == 'Type' and ib['type'] in self.types:
                    (ik, ib), = self.types[ib['type']]['value'].items()
                return '%s bytes' % ib['len'] if ik == 'Array' and 'len' in ib else 'bytes'
            return cid
        if kind == 'Option':
            return 'optional ' + self.show(body['type'])
        if kind in ('List', 'BoundedList'):
            inner = self.show(body['type'])
            return 'bytes' if inner == 'u8' else 'list of ' + inner
        if kind == 'Array':
            return 'array of %s %s' % (body.get('len', '?'), self.show(body['type']))
        if kind == 'Object' or kind == 'Struct':
            return '{' + ', '.join('%s: %s' % (m['name'], self.show(m['type'])) for m in body['members']) + '}'
        if kind == 'Tuple':
            return '(' + ', '.join(self.show(t) for t in body) + ')'
        return kind

    def members(self, node):
        """[(name, type)] of an object type, following references; None if it is no object."""
        seen = 0
        while node is not None and seen < 20:
            seen += 1
            (kind, body), = node['value'].items()
            if kind == 'Type':
                node = self.types.get(body['type'])
            elif kind == 'Custom':
                return None     # a named scalar (AccountNumber): what it wraps is not its interface
            elif kind in ('Object', 'Struct'):
                return [(m['name'], self.show(m['type'])) for m in body['members']]
            else:
                return None
        return None


def _graphql(text):
    types, scalars = {}, []
    for m in re.finditer(r'^scalar (\w+)', text, re.M):
        scalars.append(m[1])
    for m in re.finditer(r'^type (\w+) \{\n(.*?)^\}', text, re.M | re.S):
        fields = []
        for line in m[2].splitlines():
            fm = re.match(r'^\s*(\w+)(?:\((.*)\))?:\s*(.+?)\s*$', line)
            if not fm:
                continue
            args = []
            if fm[2]:
                for a in re.split(r',\s*', fm[2]):
                    an, at = a.split(':', 1)
                    args.append((an.strip(), at.strip()))
            fields.append((fm[1], args, fm[3]))
        types[m[1]] = fields
    return types, scalars


def _listing_tables(lines):
    """`#### `head`` blocks with a | name | type | table -> [(head, [(name, type)])]"""
    out = []
    cur = None
    for line in lines:
        hm = re.match(r'^#### (.*)$', line)
        if hm:
            cur = (hm[1].strip(), [])
            out.append(cur)
            continue
        if cur is not None and line.startswith('| `'):
            cells = [c.strip() for c in line.strip().strip('|').split('|')]
            if len(cells) >= 2:
                cur[1].append((cells[0].strip('`'), _simple(cells[1].replace('`', ''))))
    return out


def _head(head):
    """`name(a, b)` returns optional `X` -> (name, result or None)"""
    m = re.match(r'^`([^`(]+)(?:\(([^`]*)\))?`(?: returns (.*))?$', head)
    if not m:
        return None, None
    ret = _simple(m[3].replace('`', '')) if m[3] else None
    return m[1], ret


def _rust_enum(lines, name):
    """pub enum Name { Variant { field: Type, ... }, ... } -> {Variant: [(field, Type)]}"""
    out = {}
    inside = False
    variant = None
    for line in lines:
        if not inside:
            if re.match(r'^pub enum %s \{' % re.escape(name), line):
                inside = True
            continue
        if line.startswith('}'):
            break
        s = line.strip()
        if s.startswith('//') or not s:
            continue
        vm = re.match(r'^([A-Z]\w*)\s*(\{|,|$)', s)
        if vm and variant is None:
            out[vm[1]] = []
            if vm[2] == '{':
                variant = vm[1]
            continue
        if variant is not None:
            if s.startswith('}'):
                variant = None
                continue
            fm = re.match(r'^(\w+):\s*(.+?),?$', s)
            if fm:
                out[variant].append((fm[1], fm[2]))
    return out


def load(package, listing, account, source_dir=None):
    """-> {section: {name: {'fields': [(name, type)], 'result': type or None, ...}}}, [what was read]"""
    d = {k: {} for k in ('action', 'history-event', 'merkle-event', 'ui-event', 'table', 'type',
                         'query-field', 'query-type', 'query-action', 'plugin-method', 'plugin-event', 'plugin-type')}
    read = []
    with zipfile.ZipFile(package) as z:
        names = set(z.namelist())
        svc = JsonSchema(json.loads(z.read('service/%s.json' % account))['schema'])
        read.append('%s: service/%s.json' % (package, account))
        for name, a in svc.s['actions'].items():
            d['action'][name] = dict(fields=svc.members(a['params']) or [], result=svc.show(a['result']))
        for sec, key in (('history', 'history-event'), ('merkle', 'merkle-event'), ('ui', 'ui-event')):
            for name, e in (svc.s.get(sec) or {}).items():
                d[key][name] = dict(fields=svc.members(e['type']) or [], result=None, schema=True)
        for db, tables in svc.s['database'].items():
            for t in tables:
                fields = svc.members(t['type']) or []
                keys = []
                for ix in t['indexes']:
                    keys.append([fields[k['path'][0]][0] + ''.join('.%d' % p for p in k['path'][1:])
                                 if k['path'] and k['path'][0] < len(fields) else '?' for k in ix])
                d['table'][t['name']] = dict(fields=fields, result=None, keys=keys, database=db, number=t['table'],
                                             row=svc.show(t['type']))
        for name, node in svc.types.items():
            if not name.startswith('@'):
                mem = svc.members(node)
                d['type'][name] = dict(fields=mem if mem is not None else [], result=None,
                                       scalar=None if mem else svc.show({'value': node['value']}) if 'Type' not in node['value'] else svc.show(node))
        q = 'service/%s/1.json' % account
        if q in names:
            qs = JsonSchema(json.loads(z.read(q))['schema'])
            read.append('%s: %s' % (package, q))
            for name, a in qs.s['actions'].items():
                d['query-action'][name] = dict(fields=qs.members(a['params']) or [], result=qs.show(a['result']))
            for name, node in qs.types.items():
                if not name.startswith('@') and name not in d['type']:
                    d['type'][name] = dict(fields=qs.members(node) or [], result=None, of='query service')
        g = 'service/%s/1.query.graphql' % account
        if g in names:
            types, scalars = _graphql(z.read(g).decode('utf-8'))
            read.append('%s: %s' % (package, g))
            for fname, args, ret in types.pop('Query', []):
                d['query-field'][fname] = dict(fields=args, result=ret)
            for tname, fields in types.items():
                d['query-type'][tname] = dict(fields=[(n, t) for n, _, t in fields], result=None)
            for s in scalars:
                d['query-type'].setdefault(s, dict(fields=[], result=None, scalar='scalar'))
    if listing:
        with open(listing, encoding='utf-8') as f:
            lines = f.read().split('\n')
        read.append('%s: "6. Client plugin" and the UI events\' enum' % listing)
        part = None
        buf = {'m': [], 'e': [], 't': []}
        for line in lines:
            if line.startswith('## '):
                part = None
            if re.match(r'^### Interface `[\w.-]+\.events`', line):
                part = 'e'
            elif line.startswith('### Interface `'):
                part = 'm'
            elif line.startswith("### Types of the plugin's interface"):
                part = 't'
            elif line.startswith('### '):
                part = None
            elif part:
                buf[part].append(line)
        for head, rows in _listing_tables(buf['m']):
            name, ret = _head(head)
            if name:
                d['plugin-method'][name] = dict(fields=rows, result=ret)
        for head, rows in _listing_tables(buf['e']):
            name, ret = _head(head)
            if name:
                d['plugin-event'][name] = dict(fields=rows, result=None)
        for head, rows in _listing_tables(buf['t']):
            name = _simple(head.strip('`'))
            gm = re.fullmatch(r'(\w+)<(.+)>', name)
            if gm:
                # one generic type, declared once per use: keep the first, with its argument as T
                arg = gm[2]
                rows = [(n, re.sub(r'\b%s\b' % re.escape(arg), 'T', t)) for n, t in rows]
                d['plugin-type'].setdefault(gm[1], dict(fields=rows, result=None, generic=True))
            else:
                d['plugin-type'][name] = dict(fields=rows, result=None)
        if not d['ui-event']:
            for variant, fields in _rust_enum(lines, 'Event').items():
                d['ui-event'][variant] = dict(fields=fields, result=None, schema=False)
            # the enum is written with the source's own short names: `pub type Tid = u32;`
            aliases = {}
            if source_dir:
                import glob
                for path in sorted(glob.glob(source_dir + '/*.rs')):
                    with open(path, encoding='utf-8') as f:
                        for am in re.finditer(r'^pub type (\w+) = ([\w<>]+);', f.read(), re.M):
                            aliases[am[1]] = am[2]
                if aliases:
                    read.append('%s/*.rs: `pub type` names used by the enum (%s)' % (source_dir, ', '.join(
                        '%s = %s' % kv for kv in sorted(aliases.items()) if any(t == kv[0] for e in d['ui-event'].values() for _, t in e['fields']))))
            for e in d['ui-event'].values():
                e['fields'] = [(n, aliases.get(t, t)) for n, t in e['fields']]
    return d, read

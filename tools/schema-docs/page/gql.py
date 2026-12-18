"""A strict reader and a writer of GraphQL type-system documents (SDL), for the
schema generator, its lint and its tests. Python 3 standard library only.

The reader follows the GraphQL specification (October 2021) for the part a
schema document uses: `schema`, `scalar`, `type`, `interface`, `union`,
`enum`, `input` and `directive` definitions, descriptions (a string or a
block string directly before a definition, a field, an argument, an enum
value), directives with arguments, default values, and type references with
`!` and `[...]`. Executable definitions (queries) are refused: a schema
document has none. After parsing, `check()` applies the rules of validity a
reader of one document can apply: every name defined once, every type
reference resolves, an argument or input field has an input type, a field has
an output type, every directive used is defined (or built in) and used where
it says it may be, with the arguments it declares.

It is not the reference implementation. Where `graphql` (graphql-js) can be
loaded, test_page.mjs parses the same file with it as well.
"""
import re

BUILTIN_SCALARS = ('Int', 'Float', 'String', 'Boolean', 'ID')
BUILTIN_DIRECTIVES = {
    'deprecated': dict(args={'reason': 'String'}, on=['FIELD_DEFINITION', 'ARGUMENT_DEFINITION', 'INPUT_FIELD_DEFINITION', 'ENUM_VALUE']),
    'specifiedBy': dict(args={'url': 'String!'}, on=['SCALAR']),
}
LOCATIONS = ('SCHEMA', 'SCALAR', 'OBJECT', 'FIELD_DEFINITION', 'ARGUMENT_DEFINITION', 'INTERFACE', 'UNION', 'ENUM',
             'ENUM_VALUE', 'INPUT_OBJECT', 'INPUT_FIELD_DEFINITION',
             'QUERY', 'MUTATION', 'SUBSCRIPTION', 'FIELD', 'FRAGMENT_DEFINITION', 'FRAGMENT_SPREAD',
             'INLINE_FRAGMENT', 'VARIABLE_DEFINITION')


class SdlError(Exception):
    pass


TOKEN = re.compile(r'''
    (?P<ws>[\s,\ufeff]+)
  | (?P<comment>\#[^\n]*)
  | (?P<block>"""(?:[^"\\]|\\"""|\\(?!""")|"(?!""))*""")
  | (?P<string>"(?:[^"\\\n]|\\(?:["\\/bfnrt]|u[0-9A-Fa-f]{4}))*")
  | (?P<name>[_A-Za-z][_0-9A-Za-z]*)
  | (?P<float>-?(?:0|[1-9][0-9]*)(?:\.[0-9]+(?:[eE][+-]?[0-9]+)?|[eE][+-]?[0-9]+))
  | (?P<int>-?(?:0|[1-9][0-9]*))
  | (?P<punct>\.\.\.|[!$&()\[\]{}:=@|])
''', re.X)


def block_value(raw):
    """The value of a block string, as the specification's BlockStringValue()."""
    lines = raw.replace('\\"""', '"""').split('\n')
    indent = None
    for line in lines[1:]:
        stripped = line.lstrip(' \t')
        if stripped:
            n = len(line) - len(stripped)
            indent = n if indent is None else min(indent, n)
    if indent:
        lines = lines[:1] + [line[indent:] for line in lines[1:]]
    while lines and not lines[0].strip(' \t'):
        lines.pop(0)
    while lines and not lines[-1].strip(' \t'):
        lines.pop()
    return '\n'.join(lines)


def string_value(raw):
    out = []
    i = 0
    simple = {'"': '"', '\\': '\\', '/': '/', 'b': '\b', 'f': '\f', 'n': '\n', 'r': '\r', 't': '\t'}
    while i < len(raw):
        c = raw[i]
        if c == '\\':
            n = raw[i + 1]
            if n == 'u':
                out.append(chr(int(raw[i + 2:i + 6], 16)))
                i += 6
            else:
                out.append(simple[n])
                i += 2
        else:
            out.append(c)
            i += 1
    return ''.join(out)


def tokens(text):
    out = []
    pos, line = 0, 1
    while pos < len(text):
        m = TOKEN.match(text, pos)
        if not m:
            raise SdlError('line %d: unexpected character %r' % (line, text[pos]))
        kind = m.lastgroup
        raw = m.group()
        if kind == 'block':
            out.append(('string', block_value(raw[3:-3]), line, True))
        elif kind == 'string':
            out.append(('string', string_value(raw[1:-1]), line, False))
        elif kind not in ('ws', 'comment'):
            out.append((kind, raw, line, False))
        line += raw.count('\n')
        pos = m.end()
    out.append(('eof', '', line, False))
    return out


class Parser:
    def __init__(self, text):
        self.t = tokens(text)
        self.i = 0

    def peek(self, k=0):
        return self.t[self.i + k]

    def fail(self, what):
        kind, value, line, _ = self.peek()
        raise SdlError('line %d: expected %s, found %s' % (line, what, repr(value) if kind != 'eof' else 'the end of the document'))

    def at(self, value):
        kind, v, _, _ = self.peek()
        return kind in ('punct', 'name') and v == value

    def take(self, value):
        if not self.at(value):
            self.fail(repr(value))
        self.i += 1

    def maybe(self, value):
        if self.at(value):
            self.i += 1
            return True
        return False

    def name(self, what='a name'):
        kind, v, _, _ = self.peek()
        if kind != 'name':
            self.fail(what)
        self.i += 1
        return v

    def description(self):
        kind, v, _, block = self.peek()
        if kind == 'string':
            self.i += 1
            return v
        return None

    def type_ref(self):
        if self.maybe('['):
            inner = self.type_ref()
            self.take(']')
            t = '[' + inner + ']'
        else:
            t = self.name('a type')
        if self.maybe('!'):
            t += '!'
        return t

    def value(self):
        kind, v, line, _ = self.peek()
        if kind == 'punct' and v == '[':
            self.i += 1
            items = []
            while not self.at(']'):
                items.append(self.value())
            self.take(']')
            return items
        if kind == 'punct' and v == '{':
            self.i += 1
            obj = {}
            while not self.at('}'):
                k = self.name()
                self.take(':')
                obj[k] = self.value()
            self.take('}')
            return obj
        if kind == 'punct' and v == '$':
            raise SdlError('line %d: a variable is not a constant value' % line)
        if kind in ('string', 'int', 'float', 'name'):
            self.i += 1
            if kind == 'int':
                return int(v)
            if kind == 'float':
                return float(v)
            if kind == 'name':
                return {'true': True, 'false': False, 'null': None}.get(v, ('enum', v))
            return v
        self.fail('a value')

    def directives(self):
        out = []
        while self.maybe('@'):
            line = self.peek()[2]
            d = dict(name=self.name(), args={}, line=line)
            if self.maybe('('):
                while not self.at(')'):
                    k = self.name()
                    self.take(':')
                    if k in d['args']:
                        raise SdlError('line %d: @%s has the argument %s twice' % (line, d['name'], k))
                    d['args'][k] = self.value()
                if not d['args']:
                    self.fail('an argument')
                self.take(')')
            out.append(d)
        return out

    def arguments(self):
        args = []
        if self.maybe('('):
            while not self.at(')'):
                args.append(self.input_value())
            if not args:
                self.fail('an argument definition')
            self.take(')')
        return args

    def input_value(self):
        desc = self.description()
        line = self.peek()[2]
        name = self.name()
        self.take(':')
        v = dict(name=name, type=self.type_ref(), desc=desc, line=line)
        if self.maybe('='):
            v['default'] = self.value()
        v['directives'] = self.directives()
        return v

    def fields(self):
        out = []
        if self.maybe('{'):
            while not self.at('}'):
                desc = self.description()
                line = self.peek()[2]
                name = self.name('a field name')
                args = self.arguments()
                self.take(':')
                out.append(dict(name=name, args=args, type=self.type_ref(), desc=desc, directives=self.directives(), line=line))
            if not out:
                self.fail('a field')
            self.take('}')
        return out

    def document(self):
        defs = []
        while self.peek()[0] != 'eof':
            desc = self.description()
            kind, word, line, _ = self.peek()
            if kind != 'name':
                self.fail('a definition')
            self.i += 1
            d = dict(kind=word, desc=desc, line=line)
            if word == 'schema':
                d['name'] = 'schema'
                d['directives'] = self.directives()
                d['roots'] = {}
                self.take('{')
                while not self.at('}'):
                    op = self.name()
                    if op not in ('query', 'mutation', 'subscription') or op in d['roots']:
                        raise SdlError('line %d: %r is no root operation (or is given twice)' % (line, op))
                    self.take(':')
                    d['roots'][op] = self.name()
                self.take('}')
            elif word == 'scalar':
                d['name'] = self.name()
                d['directives'] = self.directives()
            elif word in ('type', 'interface'):
                d['name'] = self.name()
                d['implements'] = []
                if self.maybe('implements'):
                    self.maybe('&')
                    d['implements'].append(self.name())
                    while self.maybe('&'):
                        d['implements'].append(self.name())
                d['directives'] = self.directives()
                d['fields'] = self.fields()
            elif word == 'union':
                d['name'] = self.name()
                d['directives'] = self.directives()
                d['members'] = []
                if self.maybe('='):
                    self.maybe('|')
                    d['members'].append(self.name())
                    while self.maybe('|'):
                        d['members'].append(self.name())
            elif word == 'enum':
                d['name'] = self.name()
                d['directives'] = self.directives()
                d['values'] = []
                self.take('{')
                while not self.at('}'):
                    vdesc = self.description()
                    vline = self.peek()[2]
                    vname = self.name('an enum value')
                    if vname in ('true', 'false', 'null'):
                        raise SdlError('line %d: %s cannot be an enum value' % (vline, vname))
                    d['values'].append(dict(name=vname, desc=vdesc, directives=self.directives(), line=vline))
                self.take('}')
            elif word == 'input':
                d['name'] = self.name()
                d['directives'] = self.directives()
                d['fields'] = []
                self.take('{')
                while not self.at('}'):
                    f = self.input_value()
                    f['args'] = []
                    d['fields'].append(f)
                self.take('}')
            elif word == 'directive':
                self.take('@')
                d['name'] = self.name()
                d['args'] = self.arguments()
                d['repeatable'] = self.maybe('repeatable')
                self.take('on')
                self.maybe('|')
                d['on'] = [self.name()]
                while self.maybe('|'):
                    d['on'].append(self.name())
                for loc in d['on']:
                    if loc not in LOCATIONS:
                        raise SdlError('line %d: %s is no directive location' % (line, loc))
            elif word in ('query', 'mutation', 'subscription', 'fragment', 'extend'):
                raise SdlError('line %d: `%s` does not belong in a schema document' % (line, word))
            else:
                raise SdlError('line %d: %r begins no definition' % (line, word))
            defs.append(d)
        return defs


def parse(text):
    return Parser(text).document()


def base(type_ref):
    return type_ref.replace('[', '').replace(']', '').replace('!', '')


def check(defs):
    """-> [problem]: what makes the document not a valid schema."""
    bad = []
    types, directives = {}, dict(BUILTIN_DIRECTIVES)
    schema = None
    for d in defs:
        if d['kind'] == 'schema':
            if schema:
                bad.append('line %d: a second `schema`' % d['line'])
            schema = d
        elif d['kind'] == 'directive':
            if d['name'] in directives:
                bad.append('line %d: the directive @%s is defined twice (or is built in)' % (d['line'], d['name']))
            directives[d['name']] = dict(args={a['name']: a['type'] for a in d['args']}, on=d['on'])
        else:
            if d['name'] in types or d['name'] in BUILTIN_SCALARS:
                bad.append('line %d: the type %s is defined twice (or is built in)' % (d['line'], d['name']))
            if d['name'].startswith('__'):
                bad.append('line %d: %s: a name may not begin with two underscores' % (d['line'], d['name']))
            types[d['name']] = d
    kind_of = {n: d['kind'] for n, d in types.items()}
    kind_of.update({n: 'scalar' for n in BUILTIN_SCALARS})

    def use(where, line, type_ref, want):
        if type_ref.count('[') != type_ref.count(']'):
            bad.append('line %d: %s: the type %s is not well formed' % (line, where, type_ref))
        k = kind_of.get(base(type_ref))
        if k is None:
            bad.append('line %d: %s: the type %s is not defined' % (line, where, base(type_ref)))
        elif want == 'input' and k not in ('scalar', 'enum', 'input'):
            bad.append('line %d: %s: %s is a %s, which cannot be given as input' % (line, where, base(type_ref), k))
        elif want == 'output' and k == 'input':
            bad.append('line %d: %s: %s is an input, which cannot be answered' % (line, where, base(type_ref)))

    def used(where, line, ds, location):
        seen = set()
        for x in ds:
            spec = directives.get(x['name'])
            if spec is None:
                bad.append('line %d: %s: the directive @%s is not defined' % (line, where, x['name']))
                continue
            if location not in spec['on']:
                bad.append('line %d: %s: @%s may not be used on %s' % (line, where, x['name'], location))
            if x['name'] in seen:
                bad.append('line %d: %s: @%s is used twice' % (line, where, x['name']))
            seen.add(x['name'])
            for a in x['args']:
                if a not in spec['args']:
                    bad.append('line %d: %s: @%s has no argument %s' % (line, where, x['name'], a))
            for a, t in spec['args'].items():
                if t.endswith('!') and a not in x['args']:
                    bad.append('line %d: %s: @%s needs its argument %s' % (line, where, x['name'], a))
                elif a in x['args']:
                    v = x['args'][a]
                    b = base(t)
                    lst = t.startswith('[')
                    ok = (isinstance(v, list) and all(_is(b, i) for i in v)) if lst else _is(b, v)
                    if not ok and not (v is None and not t.endswith('!')):
                        bad.append('line %d: %s: @%s(%s:) is not a %s' % (line, where, x['name'], a, t))

    def unique(where, line, names, what):
        seen = set()
        for n in names:
            if n in seen:
                bad.append('line %d: %s has the %s %s twice' % (line, where, what, n))
            seen.add(n)

    for d in defs:
        k = d['kind']
        if k == 'schema':
            used('schema', d['line'], d['directives'], 'SCHEMA')
            for op, t in d['roots'].items():
                if kind_of.get(t) != 'type':
                    bad.append('line %d: the %s root %s is not an object type' % (d['line'], op, t))
        elif k == 'directive':
            unique('@' + d['name'], d['line'], [a['name'] for a in d['args']], 'argument')
            for a in d['args']:
                use('@%s(%s:)' % (d['name'], a['name']), a['line'], a['type'], 'input')
        elif k == 'scalar':
            used(d['name'], d['line'], d['directives'], 'SCALAR')
        elif k in ('type', 'interface'):
            used(d['name'], d['line'], d['directives'], 'OBJECT' if k == 'type' else 'INTERFACE')
            if not d['fields']:
                bad.append('line %d: %s has no field' % (d['line'], d['name']))
            unique(d['name'], d['line'], [f['name'] for f in d['fields']], 'field')
            for i in d['implements']:
                if kind_of.get(i) != 'interface':
                    bad.append('line %d: %s implements %s, which is no interface' % (d['line'], d['name'], i))
            for f in d['fields']:
                w = '%s.%s' % (d['name'], f['name'])
                use(w, f['line'], f['type'], 'output')
                used(w, f['line'], f['directives'], 'FIELD_DEFINITION')
                unique(w, f['line'], [a['name'] for a in f['args']], 'argument')
                for a in f['args']:
                    use('%s(%s:)' % (w, a['name']), a['line'], a['type'], 'input')
                    used('%s(%s:)' % (w, a['name']), a['line'], a['directives'], 'ARGUMENT_DEFINITION')
        elif k == 'input':
            used(d['name'], d['line'], d['directives'], 'INPUT_OBJECT')
            if not d['fields']:
                bad.append('line %d: %s has no field' % (d['line'], d['name']))
            unique(d['name'], d['line'], [f['name'] for f in d['fields']], 'field')
            for f in d['fields']:
                use('%s.%s' % (d['name'], f['name']), f['line'], f['type'], 'input')
                used('%s.%s' % (d['name'], f['name']), f['line'], f['directives'], 'INPUT_FIELD_DEFINITION')
        elif k == 'enum':
            used(d['name'], d['line'], d['directives'], 'ENUM')
            if not d['values']:
                bad.append('line %d: %s has no value' % (d['line'], d['name']))
            unique(d['name'], d['line'], [v['name'] for v in d['values']], 'value')
            for v in d['values']:
                used('%s.%s' % (d['name'], v['name']), v['line'], v['directives'], 'ENUM_VALUE')
        elif k == 'union':
            used(d['name'], d['line'], d['directives'], 'UNION')
            for m in d['members']:
                if kind_of.get(m) != 'type':
                    bad.append('line %d: %s has the member %s, which is no object type' % (d['line'], d['name'], m))
    roots = schema['roots'] if schema else {op: n for op, n in (('query', 'Query'), ('mutation', 'Mutation'), ('subscription', 'Subscription')) if n in types}
    if 'query' not in roots:
        bad.append('the schema has no query root')
    return bad


def _is(scalar, v):
    if scalar == 'String':
        return isinstance(v, str)
    if scalar == 'Int':
        return isinstance(v, int) and not isinstance(v, bool)
    if scalar == 'Boolean':
        return isinstance(v, bool)
    if scalar == 'Float':
        return isinstance(v, (int, float)) and not isinstance(v, bool)
    return True


def load(path):
    with open(path, encoding='utf-8') as f:
        text = f.read()
    defs = parse(text)
    return defs, check(defs)


# ------------------------------------------------------------------ writing

def quote(s):
    return '"' + s.replace('\\', '\\\\').replace('"', '\\"').replace('\n', '\\n') + '"'


def description(text, indent=''):
    """A description as SDL: one line where it is one line, else a block string."""
    text = text.strip('\n')
    if '\n' not in text and len(text) + len(indent) <= 96 and '"' not in text and '\\' not in text:
        return indent + quote(text) + '\n'
    body = text.replace('"""', '\\"""')
    return indent + '"""\n' + ''.join((indent + line).rstrip() + '\n' for line in body.split('\n')) + indent + '"""\n'


def value(v):
    if isinstance(v, bool):
        return 'true' if v else 'false'
    if isinstance(v, int):
        return str(v)
    if isinstance(v, (list, tuple)):
        return '[' + ', '.join(value(i) for i in v) + ']'
    return quote(str(v))


def directive(name, **args):
    return '@' + name + ('(' + ', '.join('%s: %s' % (k, value(v)) for k, v in args.items()) + ')' if args else '')

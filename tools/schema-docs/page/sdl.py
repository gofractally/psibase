"""A service's interface as documented GraphQL schema documents, generated.

    <service>.schema.graphql          the chain interface, as it is today:
        type Query          the query service's published schema, field for field
        type Mutation       the service's actions (the declared service schema)
        type Subscription   the service's UI events
    <service>.client.schema.graphql   the client plugin's interface in schema form
        (see client_sdl.py)

Where each description comes from, in this order:

  1. the `///` doc comment of the element in the Rust source (rustdoc.py);
  2. the entry of the Markdown document (docs/tokens.md), as md_to_model.py
     read it: counted and listed, because it means a source comment is missing
     or does not describe the element in a form that can be taken;
  3. nothing: the element is written without a description, and lint_schema.py
     refuses the file.

The shapes (names, arguments, types) are never taken from comments: Query is
the published `.query.graphql` of the built package, Mutation the `actions` of
the package's service schema, Subscription the `Event` enum of the source
(the package declares no UI event in any schema).

Run by md_to_model.py; standard library only.
"""
import html
import json
import os
import re
import zipfile
from collections import Counter, OrderedDict

import gql
import rustdoc

TRAILERS = ('May call', 'Emits', 'Merkle event', 'Refused when', 'Readers', 'Number', 'Emitted by', 'Also kept as', 'Source')
TRAILER_RE = re.compile(r'^(%s): (.*)$' % '|'.join(TRAILERS))


# ------------------------------------------------------------------ text

def html_md(h):
    """The model's HTML back to the Markdown a description is written in."""
    h = re.sub(r'<thead>.*?</thead>', '', h, flags=re.S)
    h = re.sub(r'</t[dh]>\s*<t[dh][^>]*>', ': ', h)
    h = re.sub(r'</tr>', '; ', h)
    h = re.sub(r'</p>\s*<p>', '\n\n', h)
    h = re.sub(r'<li>', '\n- ', h)
    h = re.sub(r'<code>(.*?)</code>', lambda m: '`' + re.sub(r'<[^>]+>', '', m[1]) + '`', h, flags=re.S)
    h = re.sub(r'<(strong|b)>(.*?)</\1>', r'**\2**', h, flags=re.S)
    h = re.sub(r'<em>(.*?)</em>', r'*\1*', h, flags=re.S)
    h = re.sub(r'<[^>]+>', '', h)
    return html.unescape(h).strip()


def one_line(text):
    return re.sub(r'\s+', ' ', text).strip().rstrip(';').strip()


def sentence(text):
    """A fragment of a comment (`how many places...`) as a sentence."""
    text = text.strip()
    if not text:
        return text
    if text[0].islower():
        text = text[0].upper() + text[1:]
    if not re.search(r'[.!?:][)"`\'*]*$', text):
        text += '.'
    return text


def camel(snake):
    parts = snake.split('_')
    return parts[0] + ''.join(p[:1].upper() + p[1:] for p in parts[1:])


def split_sentences(text):
    out, start = [], 0
    tick = False
    depth = 0
    for i, ch in enumerate(text):
        if ch == '`':
            tick = not tick
        elif tick:
            continue
        elif ch in '([':
            depth += 1
        elif ch in ')]':
            depth = max(0, depth - 1)
        elif ch == '.' and depth == 0 and text[i + 1:i + 2] == ' ' and (text[i + 2:i + 3].isupper() or text[i + 2:i + 3] in '`"'):
            out.append(text[start:i + 1].strip())
            start = i + 1
    if text[start:].strip():
        out.append(text[start:].strip())
    return out


NAMES_HEAD = r'((?:`\w+`(?:, | and |, and )?)+)'


def arg_docs(doc, names):
    """{argument: text} from a doc comment that describes its arguments.

    Taken: a list item "`a`, `b`: text"; inside a paragraph that begins
    "Arguments", each "`a`: text" up to the next one; a paragraph or a sentence
    that begins "`a`: " or "`a` is ". Nothing else: prose that merely mentions an
    argument is not its description."""
    out = {}
    known = set(names)
    blocks = rustdoc.paragraphs(doc)
    for kind, body in blocks:
        if kind != 'list':
            continue
        for item in body:
            m = re.match(r'^' + NAMES_HEAD + r': (.*)$', item, re.S)
            if m:
                for n in re.findall(r'`(\w+)`', m[1]):
                    if n in known:
                        out.setdefault(n, m[2].strip())
    marker = re.compile(NAMES_HEAD + r': ')
    for kind, body in blocks:
        if kind != 'p':
            continue
        if re.match(r'^Arguments[.:]', body):
            marks = [m for m in marker.finditer(body) if all(n in known for n in re.findall(r'`(\w+)`', m[1]))]
            for k, m in enumerate(marks):
                end = marks[k + 1].start() if k + 1 < len(marks) else len(body)
                seg = body[m.end():end].strip()
                if k + 1 == len(marks):
                    seg = split_sentences(seg)[0] if seg else seg
                seg = seg.rstrip(';').strip()
                for n in re.findall(r'`(\w+)`', m[1]):
                    out.setdefault(n, seg)
            continue
        sents = split_sentences(body)
        cur = []
        for s in sents:
            m = re.match(r'^' + NAMES_HEAD + r'(: | is )', s)
            heads = re.findall(r'`(\w+)`', m[1]) if m else []
            if m and all(h in known for h in heads) and (m[2] == ': ' or len(heads) == 1):
                cur = [h for h in heads if not (h in out and out[h].strip().lower() not in ('above.', 'above'))]
                for h in cur:
                    out[h] = s[m.end():] if m[2] == ': ' else s
            elif cur and not re.match(r'^`(\w+)`', s):
                for h in cur:
                    out[h] += ' ' + s
            else:
                cur = []
    return {k: v for k, v in out.items() if v.strip().lower() not in ('above.', 'above', '')}


def strip_arg_blocks(doc, names):
    """The comment without its list of arguments (they are written on the arguments)."""
    known = set(names)
    keep = []
    for kind, body in rustdoc.paragraphs(doc):
        if kind == 'list':
            rest = [i for i in body if not (re.match(r'^' + NAMES_HEAD + r': ', i) and
                                            all(n in known for n in re.findall(r'`(\w+)`', re.match(r'^' + NAMES_HEAD, i)[1])))]
            if rest:
                keep.append('\n'.join('- ' + i for i in rest))
        elif re.fullmatch(r'Arguments[.:]?', body.strip()):
            continue
        else:
            keep.append(body)
    return '\n\n'.join(keep)


def wrap(text, width=92):
    """Markdown re-wrapped: paragraphs and list items, each to `width`."""
    out = []
    for para in text.split('\n\n'):
        lines = para.split('\n')
        if all(TRAILER_RE.match(x) for x in lines if x):
            out.append('\n'.join(lines))
            continue
        chunks = []
        for line in lines:
            if re.match(r'^\s*[-*] ', line) or not chunks or chunks[-1].lstrip().startswith(('- ', '* ')) and not line.startswith(' '):
                chunks.append(line)
            else:
                chunks[-1] += ' ' + line.strip()
        done = []
        for c in chunks:
            bullet = re.match(r'^(\s*[-*] )', c)
            indent = ' ' * len(bullet[1]) if bullet else ''
            words = c.split()
            cur = ''
            first = True
            for w in words:
                if cur and len(cur) + 1 + len(w) > width:
                    done.append(cur if first else indent + cur)
                    first = False
                    cur = w
                else:
                    cur = (cur + ' ' + w) if cur else w
            done.append(cur if first else indent + cur)
        out.append('\n'.join(done))
    return '\n\n'.join(out)


# ------------------------------------------------------------------ the document being built

class Schema:
    """Definitions in the order written, and where each description came from."""

    def __init__(self, name, title, note):
        self.name, self.title, self.note = name, title, note
        self.defs = []
        self.prov = []          # (element, kind of element, provenance, where)
        self.links = {}         # element -> id of the model's member (the page's detail panel)
        self.notes = []
        self.directives = []    # (text of the definition, description)

    def said(self, element, what, text, prov, where=''):
        self.prov.append((element, what, prov if text else 'missing', where))
        return text or None

    def add(self, **d):
        self.defs.append(d)
        return d

    def text(self):
        out = ['# Generated by tools/schema-docs/page/md_to_model.py (sdl.py). Do not edit: change the source\n'
               '# comment, or the entry of the document, and generate again.\n\n']
        out.append(gql.description(wrap(self.note)))
        roots = [(op, t) for op, t in (('query', 'Query'), ('mutation', 'Mutation'), ('subscription', 'Subscription'))
                 if any(d['name'] == t for d in self.defs)]
        out.append('schema {\n' + ''.join('  %s: %s\n' % r for r in roots) + '}\n\n')
        order = {'type': 1, 'input': 2, 'enum': 3, 'scalar': 4}
        roots_first = sorted(self.defs, key=lambda d: (0 if d['name'] in ('Query', 'Mutation', 'Subscription') else order[d['kind']]))
        for d in roots_first:
            if d.get('desc'):
                out.append(gql.description(wrap(d['desc'])))
            dirs = ''.join(' ' + x for x in d.get('directives', []))
            if d['kind'] == 'scalar':
                out.append('scalar %s%s\n\n' % (d['name'], dirs))
                continue
            out.append('%s %s%s {\n' % (d['kind'], d['name'], dirs))
            for k, f in enumerate(d['fields']):
                if k and (f.get('desc') or d['fields'][k - 1].get('desc')):
                    out.append('\n')
                if f.get('desc'):
                    out.append(gql.description(wrap(f['desc'], 88), '  '))
                args = f.get('args') or []
                fdirs = ''.join('\n    ' + x for x in f.get('directives', []))
                if not args:
                    out.append('  %s: %s%s\n' % (f['name'], f['type'], fdirs))
                else:
                    out.append('  %s(\n' % f['name'])
                    for a in args:
                        if a.get('desc'):
                            out.append(gql.description(wrap(a['desc'], 84), '    '))
                        out.append('    %s: %s\n' % (a['name'], a['type']))
                    out.append('  ): %s%s\n' % (f['type'], fdirs))
            out.append('}\n\n')
        for text, desc in self.directives:
            out.append(gql.description(wrap(desc)) + text + '\n\n')
        return ''.join(out).rstrip('\n') + '\n'

    def counts(self):
        c = Counter()
        for d in self.defs:
            if d['kind'] == 'scalar':
                c['scalars'] += 1
            elif d['kind'] == 'enum':
                c['enums'] += 1
            elif d['kind'] == 'input':
                c['inputs'] += 1
            elif d['name'] in ('Query', 'Mutation', 'Subscription'):
                c[d['name'] + ' fields'] += len(d['fields'])
            else:
                c['object types'] += 1
        return c


class Sources:
    """The Rust doc comments of a package, and the document's entries."""

    def __init__(self, root, files, model):
        self.root = root
        self.items = {}
        for f in files:
            p = os.path.join(root, f)
            if os.path.exists(p):
                self.items[f] = rustdoc.items(p, f)
        self.members = {m['id']: m for m in model['members']}
        self.by_kind_name = {}
        for m in model['members']:
            for n in m.get('names') or [m['name']]:
                self.by_kind_name.setdefault((m['kind'], m['domain'], n), m)

    def item(self, file, name, inside=None):
        return rustdoc.find(self.items.get(file, {}), name, inside)

    def member(self, kind, domain, name):
        return self.by_kind_name.get((kind, domain, name))

    @staticmethod
    def row(member, name, keys=('args', 'fields')):
        """The meaning the document gives an argument or field of an entry."""
        for key in keys:
            for r in (member or {}).get(key) or []:
                if name in r['names'] and r.get('meaning') and not r.get('undescribed'):
                    return html_md(r['meaning'])
        return ''

    @staticmethod
    def section(member, key):
        for s in (member or {}).get('sections') or []:
            if s['key'] == key:
                return s['html']
        return ''


def where(it):
    return '%s:%d' % (it.path, it.line) if it else ''


# ------------------------------------------------------------------ scalars of the chain schema

PLAIN = OrderedDict([
    ('U8', ('u8', 'A whole number from 0 to 255: one unsigned byte.')),
    ('U16', ('u16', 'A whole number from 0 to 65,535: an unsigned 16-bit integer.')),
    ('U32', ('u32', 'A whole number from 0 to 4,294,967,295: an unsigned 32-bit integer.')),
    ('U64', ('u64', 'A whole number from 0 to 2^64 - 1: an unsigned 64-bit integer. In JSON it is written as a string of '
                    'decimal digits where it may pass 2^53.')),
    ('U128', ('u128', 'A whole number from 0 to 2^128 - 1: an unsigned 128-bit integer, written in JSON as a string of decimal digits.')),
    ('Bytes', ('bytes', 'A run of bytes of any length. In JSON it is written as hex digits.')),
    ('Hash', ('32 bytes', 'Exactly 32 bytes: a sha-256. In JSON it is written as 64 hex digits.')),
    ('Void', ('nothing', 'No result. The action returns nothing; that it was not refused is its answer.')),
])
WIRE_TO_PLAIN = {'u8': 'U8', 'u16': 'U16', 'u32': 'U32', 'u64': 'U64', 'u128': 'U128', 'bytes': 'Bytes', '32 bytes': 'Hash',
                 'bool': 'Boolean', 'text': 'String'}

# A named scalar for a byte the chain declares bare. name: (wire, file, module or enum, concept on the page, how its values combine)
BYTES = OrderedDict([
    ('Kind', ('u8', 'core/src/lib.rs', 'kind', 'concept-Address-type-kind', 'one of')),
    ('Terms', ('u8', 'core/src/lib.rs', 'terms', 'concept-Terms', 'bits')),
    ('Orders', ('u8', 'core/src/lib.rs', 'orders', 'concept-Orders', 'bits')),
    ('TransferFlags', ('u8', 'core/src/lib.rs', 'flag', 'concept-Memo-data-and-the-flags-of-a-transfer', 'bits')),
    ('TokenSettings', ('u8', 'core/src/lib.rs', 'token_flag', 'concept-Token-settings-the-token-s-flags', 'bits')),
    ('ProxyGroups', ('u8', 'core/src/lib.rs', 'proxy', 'concept-Issuer-overrides-proxied-tokens', 'bits')),
    ('ArrivalState', ('u8', 'core/src/lib.rs', 'State', 'concept-Accepting-a-token-the-arrival-setting-and-waiting', 'one of')),
    ('HolderStanding', ('u8', 'core/src/lib.rs', 'Holder', 'concept-Three-different-things-called-standing', 'one of')),
])
# The named types the service schema declares, and where their comment is.
DECLARED_SCALARS = OrderedDict([
    ('AccountNumber', ('u64', '../../../rust/psibase/src/account_number.rs', 'AccountNumber', None)),
    ('Quantity', ('u64', '../../../rust/psibase/src/services/token_types/quantity.rs', 'Quantity', 'concept-Precision-and-how-an-amount-is-written-and-stored')),
    ('Precision', ('u8', '../../../rust/psibase/src/services/token_types/precision.rs', 'Precision', 'concept-Precision-and-how-an-amount-is-written-and-stored')),
    ('Memo', ('text', '../../../rust/psibase/src/memo.rs', 'Memo', 'concept-Memo-data-and-the-flags-of-a-transfer')),
])


PSIO_CONNECTION = '../../../external/psio/rust/psio/src/graphql/connection.rs'
# psio's page types carry no comment on their members (external/psio is not this tree's to edit):
# the generator's words, counted as its own.
PAGING_WORDS = {
    'edges': 'The entries of the page, in the list\'s order, each with its cursor.',
    'pageInfo': 'Whether there is more before and after this page, and the cursors of its two ends.',
    'node': 'The entry itself.',
    'cursor': 'The cursor of this entry: what `after` or `before` takes to continue from it.',
}


def semantic(owner, name, wire):
    """The named scalar of a bare byte, by what the source says the byte is."""
    if wire != 'u8':
        return None
    if name == 'kind' and owner != 'setIcon':
        return 'Kind'
    if name in ('terms', 'from_terms', 'to_terms'):
        return 'Terms'
    if name == 'orders':
        return 'Orders'
    if name == 'flags':
        return {'transfer': 'TransferFlags', 'baseTransfer': 'TransferFlags', 'Transferred': 'TransferFlags',
                'TokenRow': 'TokenSettings', 'TokenCreated': 'TokenSettings', 'TokenFlagsSet': 'TokenSettings'}.get(owner)
    if name == 'settings':
        return 'TokenSettings'
    if name in ('proxies', 'may_proxy') or (owner, name) == ('giveUpProxy', 'bits'):
        return 'ProxyGroups'
    if name == 'state':
        return 'ArrivalState'
    if name == 'holder':
        return 'HolderStanding'
    if (owner, name) == ('getOffer', '(result)'):
        return 'Terms'
    return None


def const_values(items, module):
    """[(NAME, number or None, comment)] of the constants of a module, or the variants of an enum."""
    out, env = [], {}
    for key, it in items.items():
        if not key.startswith(module + '::') or key.count('::') != 1:
            continue
        name = key.split('::')[1]
        if it.kind == 'const':
            m = re.search(r'=\s*(.+?);', it.sig)
            val = None
            if m:
                expr = re.sub(r'\b\w+::', '', m[1])
                try:
                    val = eval(expr, {'__builtins__': {}}, dict(env))   # constants of this module only
                except Exception:
                    val = None
            if isinstance(val, int):
                env[name] = val
            out.append((name, val if isinstance(val, int) else None, it.doc))
        elif it.kind == 'variant':
            m = re.search(r'=\s*(\d+)', it.sig)
            out.append((name, int(m[1]) if m else None, it.doc))
    return out


def byte_scalar(S, src, name):
    wire, file, module, concept, how = BYTES[name]
    items = src.items.get(file, {})
    head = items.get(module)
    lines = [sentence(head.doc) if head and head.doc else '']
    vals = const_values(items, module)
    if name == 'HolderStanding':
        # the numbers an action takes are not the enum's own: `to_u8` says them
        conv = rustdoc.find(items, 'to_u8', 'Holder')
        lines.append(sentence(conv.doc) if conv else '')
        docs = {n: d for n, _, d in vals}
        lines.append('- 0: nothing recorded.\n- 1 `Approved`: %s\n- 2 `Rejected`: %s' % (
            one_line(docs.get('Approved', '')), one_line(docs.get('Rejected', ''))))
    else:
        lines.append('On the wire: one byte (`u8`), %s:' % ('any sum of these bits' if how == 'bits' else 'one of these values'))
        lines.append('\n'.join('- %s `%s`: %s' % (v if v is not None else '?', n, one_line(d)) for n, v, d in vals))
    desc = '\n\n'.join(x for x in lines if x)
    S.add(kind='scalar', name=name, directives=[gql.directive('specifiedBy', url='#' + concept), gql.directive('wire', type=wire)],
          desc=S.said(name, 'scalar', desc if head and head.doc else '', 'source', where(head)))
    S.links[name] = concept


def plain_scalar(S, name):
    wire, desc = PLAIN[name]
    S.add(kind='scalar', name=name, directives=[gql.directive('wire', type=wire)], desc=S.said(name, 'scalar', desc, 'generator'))


def declared_scalar(S, src, name):
    wire, file, item, concept = DECLARED_SCALARS[name]
    it = src.item(file, item)
    text, prov = (it.doc, 'source') if it and it.doc else ('', 'missing')
    if not text:
        m = src.member('type', 'service', name) or src.member('type', 'query', name)
        text, prov = (html_md(m.get('briefHtml', '')), 'document') if m else ('', 'missing')
    dirs = ([gql.directive('specifiedBy', url='#' + concept)] if concept else []) + [gql.directive('wire', type=wire)]
    S.add(kind='scalar', name=name, directives=dirs, desc=S.said(name, 'scalar', sentence(text), prov, where(it)))
    m = src.member('type', 'service', name)
    if m:
        S.links[name] = m['id']


# ------------------------------------------------------------------ the chain schema

CHAIN_NOTE = '''The public interface of the service `%(name)s`, as it is today, written as one GraphQL schema.

`Query` is the query service's published schema, field for field. `Mutation` is the service's actions: one field per action of the declared service schema. `Subscription` is the service's UI events: what the node streams to an event's readers.

On the wire this is not GraphQL text. A query is sent compiled (pql: `POST /pql` to the service's host) and answered as packed bytes (PSSZ); the node also answers query text posted to `/graphql` by compiling it. An action is sent in a signed transaction: a `Mutation` field here is the description of an action (its name, its arguments in order, its result), not a second way to call it. A UI event reaches a page over the node's event stream, selected by the event's number.

Names are the chain's own: an action's arguments are written as the service declares them (`token_id`), a query's as the query service publishes them (`tokenId`).

Each description is the doc comment of the element in the service's source. The lines `May call:`, `Emits:`, `Refused when:`, `Readers:` at the end of a description have a fixed form, one per line, and are repeated as directives.'''

DIRECTIVES = [
    ('directive @caller(may: String!) on FIELD_DEFINITION',
     'Who may call the action or ask the query, as the code enforces it today. The same words as the line `May call:` of the description.'),
    ('directive @emits(events: [String!]!) on FIELD_DEFINITION',
     'The UI events an action may emit, by the names of the `Subscription` fields. The same list as the line `Emits:` of the description.'),
    ('directive @refuses(words: [String!]!) on FIELD_DEFINITION',
     'The exact words of each refusal the entry of the action or query lists. A refusal aborts the whole transaction (for an action) or is the field\'s error (for a query).'),
    ('directive @readers(who: String!) on FIELD_DEFINITION',
     'Who a UI event is streamed to. The same words as the line `Readers:` of the description.'),
    ('directive @event(number: Int!, keptAs: String) on FIELD_DEFINITION',
     'The number a subscription selects the UI event by, fixed for good, and the name it is also stored under as a history event, where it is.'),
    ('directive @emittedBy(actions: [String!]!) on FIELD_DEFINITION',
     'The actions whose `Emits` lists the UI event, by the names of the `Mutation` fields.'),
    ('directive @wire(type: String!) on SCALAR',
     'What a scalar is in the packed (PSSZ) form the chain reads and writes: `u8`, `u32`, `text`, `bytes`, and so on.'),
]


def quoted_words(text):
    out = []
    for w in re.findall(r'"([^"]{3,160})"', text):
        w = re.sub(r'\s+', ' ', w)
        if w not in out:
            out.append(w)
    return out


def facts(src, m, visited=None):
    """Who may call, what is emitted, what refuses: from the document's entry of an action or query."""
    visited = visited or set()
    out = dict(who='', emits=[], merkle=[], refused=[], refused_text='')
    if not m:
        return out
    out['who'] = sentence(one_line(html_md(src.section(m, 'who').split('</p>')[0])))
    for e in m.get('emits') or []:
        t = src.members.get(e)
        if t and t['kind'] == 'ui-event':
            out['emits'].append(t['name'])
        elif t and t['kind'] == 'merkle-event':
            out['merkle'].append(t['name'])
    rtext = html_md(src.section(m, 'refused'))
    as_m = re.match(r'^As `(\w+)`(?:, and|; and| and:|\.|:$)', rtext)
    if as_m and as_m[1] not in visited and m['kind'] == 'action':
        base = src.member('action', 'service', as_m[1])
        if base and base['id'] != m['id']:
            out['refused'] += facts(src, base, visited | {m['name']})['refused']
    for w in quoted_words(rtext):
        if w not in out['refused']:
            out['refused'].append(w)
    out['refused_text'] = one_line(split_sentences(one_line(rtext))[0]) if rtext else ''
    return out


def trailer_lines(f, emits=True):
    lines = []
    if f['who']:
        lines.append('May call: ' + f['who'])
    if emits:
        lines.append('Emits: ' + (', '.join(f['emits']) if f['emits'] else 'nothing'))
        if f['merkle']:
            lines.append('Merkle event: ' + ', '.join(f['merkle']))
    if f['refused']:
        lines.append('Refused when: ' + ', '.join('"%s"' % w for w in f['refused']))
    elif f['refused_text']:
        lines.append('Refused when: ' + f['refused_text'])
    return lines


def gql_type(owner, name, wire, position, used):
    """A declared type (as declared.py writes it) as a GraphQL type reference."""
    opt = wire.startswith('optional ')
    if opt:
        wire = wire[len('optional '):]
    if wire.startswith('list of '):
        inner = gql_type(owner, name, wire[len('list of '):], position, used)
        t = '[%s]' % inner
    else:
        t = semantic(owner, name, wire) or WIRE_TO_PLAIN.get(wire)
        if t is None:
            t = wire
            if position == 'input' and wire in used['objects']:
                t = wire + 'Input'
                used['inputs'].add(wire)
            elif wire in used['objects']:
                used['outputs'].add(wire)
        used['scalars'].add(t)
    return t if opt else t + '!'


RUST_EVENT_TYPES = {'Tid': 'u32', 'Account': 'AccountNumber', 'Amount': 'Quantity', 'Hash': '32 bytes', 'Addr': 'Address',
                    'String': 'text', 'Vec<u8>': 'bytes', 'State': 'u8', 'TokenName': 'TokenName', 'bool': 'bool'}


def chain_schema(src, declared, package, account, model):
    S = Schema(account + '.schema.graphql', 'Chain (service + query service)', CHAIN_NOTE % dict(name=account))
    S.directives = list(DIRECTIVES)
    svc, core, qlib, qtypes = 'service/src/lib.rs', 'core/src/lib.rs', 'query-service/src/lib.rs', 'query-service/src/types.rs'
    used = dict(scalars=set(), inputs=set(), outputs=set(),
                objects={n for n, t in declared['type'].items() if t['fields'] and n not in DECLARED_SCALARS})

    # ---- Query: the published schema, with the resolvers' comments
    with zipfile.ZipFile(package) as z:
        published = gql.parse(z.read('service/%s/1.query.graphql' % account).decode('utf-8'))
    pub_scalars = [d['name'] for d in published if d['kind'] == 'scalar']
    q = None
    query_types = []
    for d in published:
        if d['kind'] != 'type':
            continue
        if d['name'] == 'Query':
            q = S.add(kind='type', name='Query', fields=[],
                      desc=S.said('Query', 'type', 'The questions the query service answers: every root field of the schema it publishes '
                                  '(`service/%s/1.query.graphql` of the built package), with the same names, arguments and types.' % account, 'generator'))
            for f in d['fields']:
                it = src.item(qlib, f['name'], 'Query')
                m = src.member('query-field', 'query', f['name'])
                names = [a['name'] for a in f['args']]
                from_src = arg_docs(it.doc, names) if it and it.doc else {}
                args = []
                for a in f['args']:
                    el = 'Query.%s(%s:)' % (f['name'], a['name'])
                    if a['name'] in from_src:
                        desc = S.said(el, 'argument', sentence(from_src[a['name']]), 'source', where(it))
                    else:
                        desc = S.said(el, 'argument', sentence(src.row(m, a['name'])), 'document', m['id'] if m else '')
                    args.append(dict(name=a['name'], type=a['type'], desc=desc))
                fx = facts(src, m)
                body = strip_arg_blocks(it.doc, names) if it and it.doc else ''
                prov = 'source'
                if not body and m:
                    body, prov = html_md(m.get('briefHtml', '')), 'document'
                desc = S.said('Query.' + f['name'], 'field', body, prov, where(it))
                trailers = trailer_lines(fx, emits=False)
                dirs = ([gql.directive('caller', may=fx['who'])] if fx['who'] else []) + \
                       ([gql.directive('refuses', words=fx['refused'])] if fx['refused'] else [])
                q['fields'].append(dict(name=f['name'], args=args, type=f['type'], directives=dirs,
                                        desc=(desc + '\n\n' + '\n'.join(trailers)) if desc and trailers else desc))
                if m:
                    S.links['Query.' + f['name']] = m['id']
        else:
            query_types.append(d)

    # ---- Mutation: the declared actions, with the actions' comments
    mu = S.add(kind='type', name='Mutation', fields=[],
               desc=S.said('Mutation', 'type', 'The actions of the service `%s`: one field for each action of the declared service schema, with its '
                           'arguments in the order and with the names the service declares. An action is called in a signed transaction '
                           '(or by another service); this is its description, not a way to call it.' % account, 'generator'))
    action_args = {}
    for name in sorted(declared['action'], key=lambda n: (src.item(svc, n, 'service').line if src.item(svc, n, 'service') else 1 << 30, n)):
        a = declared['action'][name]
        it = src.item(svc, name, 'service')
        names = [n for n, _ in a['fields']]
        action_args[name] = arg_docs(it.doc, names) if it and it.doc else {}
    for name in list(action_args):
        # "as in `create`": the description is that action's
        for arg, text in list(action_args[name].items()):
            seen = {name}
            while True:
                m = re.fullmatch(r'(?:the [\w\' ]+, )?as in `(\w+)`\.?', text.strip(), re.I)
                if not m or m[1] in seen or arg not in action_args.get(m[1], {}):
                    break
                seen.add(m[1])
                text = action_args[m[1]][arg]
            action_args[name][arg] = text
    for name in action_args:
        a = declared['action'][name]
        it = src.item(svc, name, 'service')
        m = src.member('action', 'service', name)
        names = [n for n, _ in a['fields']]
        args = []
        for n, wire in a['fields']:
            el = 'Mutation.%s(%s:)' % (name, n)
            if n in action_args[name] and not re.fullmatch(r'(?:the [\w\' ]+, )?as in `\w+`\.?', action_args[name][n].strip(), re.I):
                desc = S.said(el, 'argument', sentence(action_args[name][n]), 'source', where(it))
            else:
                desc = S.said(el, 'argument', sentence(src.row(m, n)), 'document', m['id'] if m else '')
            args.append(dict(name=n, type=gql_type(name, n, wire, 'input', used), desc=desc))
        result = gql_type(name, '(result)', a['result'], 'output', used) if a['result'] else 'Void'
        used['scalars'].add(gql.base(result))
        fx = facts(src, m)
        body = strip_arg_blocks(it.doc, names) if it and it.doc else ''
        desc = S.said('Mutation.' + name, 'field', body, 'source', where(it))
        if not desc and m:
            desc = S.said('Mutation.' + name, 'field', html_md(m.get('briefHtml', '')), 'document', m['id'])
        if not m:
            S.notes.append('the action %s has no entry in the document: no `May call`, `Emits`, `Refused when`' % name)
        trailers = trailer_lines(fx)
        dirs = ([gql.directive('caller', may=fx['who'])] if fx['who'] else []) + [gql.directive('emits', events=fx['emits'])] + \
               ([gql.directive('refuses', words=fx['refused'])] if fx['refused'] else [])
        mu['fields'].append(dict(name=name, args=args, type=result, directives=dirs,
                                 desc=(desc + '\n\n' + '\n'.join(trailers)) if desc else desc))
        if m:
            S.links['Mutation.' + name] = m['id']
        # the source's own "Emits:" against the document's, by the events named
        if it and m:
            para = ' '.join(b for k, b in rustdoc.paragraphs(it.doc) if k == 'p' and re.match(r'^Emits\b', b))
            named = {e for e in re.findall(r'`([A-Z]\w+)`', para) if src.member('ui-event', 'service', e)}
            if para and not re.search(r'\b[Aa]s `\w+`|events of `\w+`', para):
                only_src, only_doc = sorted(named - set(fx['emits'])), sorted(set(fx['emits']) - named)
                if only_src or only_doc:
                    S.notes.append('%s: the source comment\'s "Emits" and the document\'s differ (comment only: %s; document only: %s)'
                                   % (name, ', '.join(only_src) or '-', ', '.join(only_doc) or '-'))

    # ---- Subscription: the UI events, from the source's enum
    ev = 'core/src/events.rs'
    su = S.add(kind='type', name='Subscription', fields=[],
               desc=S.said('Subscription', 'type', 'The UI events of the service `%s`: what the node streams to the open connections of an event\'s '
                           'readers, in the order emitted, and keeps nothing of. One field for each event, by the event\'s own name; '
                           'a subscription selects events by their numbers.' % account, 'generator'))
    event_types = []
    events = [(k.split('::')[1], it) for k, it in src.items.get(ev, {}).items() if k.startswith('Event::') and k.count('::') == 1 and it.kind == 'variant']
    for name, it in events:
        m = src.member('ui-event', 'service', name)
        fields = []
        for key, fit in src.items[ev].items():
            if not key.startswith('Event::%s::' % name) or fit.kind != 'field':
                continue
            fname = key.split('::')[2]
            rust = re.match(r'^\w+\s*:\s*(.+?),?$', fit.sig)[1]
            opt = re.fullmatch(r'Option<(.+)>', rust)
            rt = opt[1] if opt else rust
            wire = RUST_EVENT_TYPES.get(rt, rt)
            t = gql_type(name, fname, ('optional ' if opt else '') + wire, 'output', used)
            el = '%sEvent.%s' % (name, fname)
            if fit.doc:
                desc = S.said(el, 'field', sentence(fit.doc), 'source', where(fit))
            else:
                desc = S.said(el, 'field', sentence(src.row(m, fname)), 'document', m['id'] if m else '')
            fields.append(dict(name=fname, type=t, desc=desc))
        number = (m or {}).get('extra', {}).get('No.')
        readers = one_line(html_md(src.section(m, 'readers'))) or (m or {}).get('extra', {}).get('Readers', '')
        by = [src.members[i]['name'] for i in (m or {}).get('emittedBy') or [] if i in src.members and src.members[i]['kind'] == 'action']
        kept = src.members.get((m or {}).get('keptAs') or '', {}).get('name')
        trailers = (['Readers: ' + readers] if readers else []) + (['Number: ' + number] if number else []) + \
                   (['Emitted by: ' + ', '.join(by)] if by else []) + (['Also kept as: ' + kept] if kept else [])
        dirs = ([gql.directive('readers', who=readers)] if readers else [])
        if number:
            dirs.append(gql.directive('event', number=int(number), **({'keptAs': kept} if kept else {})))
        dirs.append(gql.directive('emittedBy', actions=by))
        desc = S.said('Subscription.' + name, 'field', it.doc, 'source', where(it))
        if not desc and m:
            desc = S.said('Subscription.' + name, 'field', html_md(m.get('briefHtml', '')), 'document', m['id'])
        su['fields'].append(dict(name=name, args=[], type=name + 'Event!', directives=dirs,
                                 desc=(desc + '\n\n' + '\n'.join(trailers)) if desc and trailers else desc))
        event_types.append(dict(kind='type', name=name + 'Event', fields=fields,
                                desc=S.said(name + 'Event', 'type', 'What the UI event `%s` carries.' % name, 'generator')))
        if m:
            S.links['Subscription.' + name] = m['id']
            S.links[name + 'Event'] = m['id']
        if not fields:
            # GraphQL has no type without a field: an event that carries nothing but its token
            S.notes.append('the event %s has no field' % name)

    # ---- the types the queries answer
    struct_of = {'ActivityWithBlockContext': 'Activity', 'AcceptanceWithBlockContext': 'Acceptance'}
    for d in query_types:
        base = struct_of.get(d['name'], d['name'])
        it = src.item(qtypes, base)
        m = src.member('type', 'query', d['name'])
        text, prov = (it.doc, 'source') if it and it.doc and it.kind == 'struct' else ('', 'missing')
        if not text and m:
            text, prov = html_md(m.get('briefHtml', '')), 'document'
            generic = re.fullmatch(r'(\w+?)(Connection|Edge)', d['name'])
            if generic:
                text = ('One page of a list of `%s`: its entries with their cursors, and whether there is more.' if generic[2] == 'Connection'
                        else 'One entry of a page of `%s`, with the cursor that names its place in the list.') % generic[1]
                prov = 'generator'
        fields = []
        for f in d['fields']:
            snake = re.sub(r'(?<=[a-z0-9])(?=[A-Z])', '_', f['name']).lower()
            fit = src.item(qtypes, snake, base) if it and it.kind == 'struct' else None
            el = '%s.%s' % (d['name'], f['name'])
            generic = re.fullmatch(r'(\w+?)(Connection|Edge)', d['name'])
            pit = src.item(PSIO_CONNECTION, snake, generic[2]) if generic else None
            if fit and fit.doc and fit.kind == 'field':
                desc = S.said(el, 'field', sentence(fit.doc), 'source', where(fit))
            elif pit and pit.doc:
                desc = S.said(el, 'field', sentence(pit.doc), 'source', where(pit))
            elif src.row(m, f['name']):
                desc = S.said(el, 'field', sentence(src.row(m, f['name'])), 'document', m['id'] if m else '')
            elif generic and f['name'] in PAGING_WORDS:
                desc = S.said(el, 'field', PAGING_WORDS[f['name']], 'generator')
            else:
                desc = S.said(el, 'field', '', 'missing')
            fields.append(dict(name=f['name'], args=[], type=f['type'], desc=desc))
        S.add(kind='type', name=d['name'], fields=fields, desc=S.said(d['name'], 'type', sentence(text), prov, where(it) if prov == 'source' else (m or {}).get('id', '')))
        if m:
            S.links[d['name']] = m['id']
    S.defs += event_types

    # ---- the declared object types the actions and events use, as outputs and as inputs
    file_of = {'TokenRow': 'service/src/tables.rs'}

    def object_def(name, as_input):
        t = declared['type'].get(name) or {}
        fields_decl = t.get('fields') or []
        file = file_of.get(name, svc)
        it = src.item(file, name)
        m = src.member('type', 'service', name)
        fields = []
        gname = name + 'Input' if as_input else name
        for fname, wire in fields_decl:
            fit = src.item(file, fname, name)
            el = '%s.%s' % (gname, fname)
            if fit and fit.doc:
                desc = S.said(el, 'input field' if as_input else 'field', sentence(fit.doc), 'source', where(fit))
            else:
                desc = S.said(el, 'input field' if as_input else 'field', sentence(src.row(m, fname)), 'document', m['id'] if m else '')
            fields.append(dict(name=fname, args=[], type=gql_type(name, fname, wire, 'input' if as_input else 'output', used), desc=desc))
        text = it.doc if it and it.doc else ''
        S.add(kind='input' if as_input else 'type', name=gname, fields=fields,
              desc=S.said(gname, 'input' if as_input else 'type', text, 'source', where(it)))
        if m:
            S.links[gname] = m['id']

    done = set()
    while True:
        todo = [(n, False) for n in sorted(used['outputs']) if (n, False) not in done] + [(n, True) for n in sorted(used['inputs']) if (n, True) not in done]
        if not todo:
            break
        for n, as_input in todo:
            done.add((n, as_input))
            object_def(n, as_input)

    # ---- scalars: every one used, described once
    for name in pub_scalars:
        used['scalars'].add(name)
    for name in list(DECLARED_SCALARS):
        if name in used['scalars']:
            declared_scalar(S, src, name)
    if 'DateTime' in used['scalars']:
        m = src.member('type', 'query', 'DateTime')
        text = Sources.row(src.member('type', 'query', 'Scalars'), 'DateTime')
        S.add(kind='scalar', name='DateTime', directives=[gql.directive('specifiedBy', url='https://www.rfc-editor.org/rfc/rfc3339')],
              desc=S.said('DateTime', 'scalar', sentence(text) if text else 'A moment in time, written as RFC 3339 text (`2026-01-31T12:00:00Z`).',
                          'document' if text else 'generator'))
    for name in BYTES:
        if name in used['scalars']:
            byte_scalar(S, src, name)
    for name in PLAIN:
        if name in used['scalars']:
            plain_scalar(S, name)
    return S


# ------------------------------------------------------------------ what the page draws

def page_schema(S, text, render, exists):
    """The document, parsed back from its text, as the page draws it: every definition with
    its description as HTML, its fixed trailer lines apart, and the entry it belongs to."""
    defs = gql.parse(text)
    type_names = {d['name'] for d in defs if d['kind'] not in ('schema', 'directive')}

    def desc(d):
        raw = d.get('desc') or ''
        lines = raw.split('\n')
        trailers = []
        while lines and (TRAILER_RE.match(lines[-1]) or not lines[-1].strip()):
            m = TRAILER_RE.match(lines.pop())
            if m:
                trailers.insert(0, [m[1], m[2]])
        body = '\n'.join(lines).strip()
        first = re.sub(r'\s+', ' ', body.split('\n\n')[0])
        ss = split_sentences(first)
        return dict(summary=render(ss[0] if ss else '', True), html=render(body, False), trailers=trailers, text=raw) if raw else None

    def dirs(ds):
        return [dict(name=x['name'], args=x['args']) for x in ds or []]

    out = []
    for d in defs:
        if d['kind'] == 'schema':
            note = desc(d)
            continue
        e = dict(kind=d['kind'], name=d['name'], desc=desc(d), directives=dirs(d.get('directives')))
        if d['kind'] == 'directive':
            e['args'] = [dict(name=a['name'], type=a['type']) for a in d['args']]
            e['on'] = d['on']
        if 'fields' in d:
            e['fields'] = [dict(name=f['name'], type=f['type'], desc=desc(f), directives=dirs(f.get('directives')),
                                args=[dict(name=a['name'], type=a['type'], desc=desc(a)) for a in f.get('args') or []],
                                member=S.links.get('%s.%s' % (d['name'], f['name'])) if exists(S.links.get('%s.%s' % (d['name'], f['name']))) else None)
                           for f in d['fields']]
        link = S.links.get(d['name'])
        e['member'] = link if exists(link) else None
        out.append(e)
    paras = [p for p in S.note.split('\n\n')]
    lead = next((p for p in paras if p.startswith('On the wire')), paras[0])
    return dict(id=S.name.replace('.schema.graphql', '').replace('.', '-'), file=S.name, title=S.title, note=note,
                lead=render(lead, True), defs=out, types=sorted(type_names), text=text)

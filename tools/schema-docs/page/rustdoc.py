"""The `///` doc comments of a Rust source file, by the item they stand on.

Not a Rust parser: a reader of lines that knows where a doc comment ends and
which item follows it (`fn`, `struct`, `enum`, `mod`, `trait`, `const`,
`type`, a field, a variant), and which items that item is inside. Enough for
source that rustfmt has laid out. Standard library only.

    items('service/src/lib.rs') -> {'service::transfer': Item, 'Address::kind': Item, ...}

A key is the item's name after the names of the items it is inside, joined
by `::`. `find(items, 'transfer')` looks a name up by the end of its key.
"""
import re


class Item:
    def __init__(self, key, kind, doc, line, path, sig=''):
        self.key, self.kind, self.doc, self.line, self.path, self.sig = key, kind, doc, line, path, sig

    def __repr__(self):
        return '<%s %s %s:%d>' % (self.kind, self.key, self.path, self.line)


HEAD = [
    ('fn', re.compile(r'^(?:pub(?:\([^)]*\))? )?(?:const )?(?:async )?(?:unsafe )?fn (\w+)')),
    ('struct', re.compile(r'^(?:pub(?:\([^)]*\))? )?struct (\w+)')),
    ('enum', re.compile(r'^(?:pub(?:\([^)]*\))? )?enum (\w+)')),
    ('mod', re.compile(r'^(?:pub(?:\([^)]*\))? )?mod (\w+)')),
    ('trait', re.compile(r'^(?:pub(?:\([^)]*\))? )?trait (\w+)')),
    ('impl', re.compile(r'^impl(?:<[^>]*>)? (?:[\w:<>, ]+ for )?(\w+)')),
    ('const', re.compile(r'^(?:pub(?:\([^)]*\))? )?(?:const|static) (\w+)')),
    ('type', re.compile(r'^(?:pub(?:\([^)]*\))? )?type (\w+)')),
    ('variant', re.compile(r'^([A-Z]\w*)\s*(?:\{|\(|,|=|$)')),
    ('field', re.compile(r'^(?:pub(?:\([^)]*\))? )?(r#)?(\w+)\s*:')),
]
STRING = re.compile(r'"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)\'')


def items(path, rel=None):
    out = {}
    stack = []          # [(name, kind, depth of its body)]
    depth = 0
    doc, doc_line = [], 0
    with open(path, encoding='utf-8') as f:
        lines = f.read().split('\n')
    pending_sig = None
    attr = 0
    for n, raw in enumerate(lines, 1):
        s = raw.strip()
        if s.startswith('///'):
            if not doc:
                doc_line = n
            doc.append(s[4:] if s.startswith('/// ') else s[3:])
            continue
        if attr or s.startswith('#[') or s.startswith('#!['):
            # an attribute between a comment and its item; it may span lines
            attr += s.count('[') - s.count(']') + s.count('(') - s.count(')')
            continue
        code = STRING.sub('""', s)
        code = re.sub(r'//.*$', '', code)
        if pending_sig is not None:
            pending_sig.sig += ' ' + code
            if '{' in code or code.endswith(';'):
                pending_sig = None
        inside = stack[-1][1] if stack else None
        hit = None
        if code and not code.startswith(('}', ')', ']')):
            for kind, rx in HEAD:
                if kind == 'variant' and inside != 'enum':
                    continue
                if kind == 'field' and inside not in ('struct', 'variant'):
                    continue
                m = rx.match(code)
                if m:
                    hit = (kind, m.group(m.lastindex))
                    break
        if hit:
            kind, name = hit
            key = '::'.join([x[0] for x in stack if x[0]] + [name])
            it = Item(key, kind, '\n'.join(doc).strip('\n'), doc_line or n, rel or path, code)
            if kind != 'impl' and (doc or key not in out):
                out[key] = it
            if kind == 'fn' and '{' not in code and not code.endswith(';'):
                pending_sig = it
        doc, doc_line = [], 0
        opens, closes = code.count('{'), code.count('}')
        if hit and hit[0] in ('struct', 'enum', 'mod', 'trait', 'impl', 'variant', 'fn') and opens > closes:
            stack.append((hit[1] if hit[0] not in ('fn',) else '', hit[0], depth + 1))
        depth += opens - closes
        while stack and depth < stack[-1][2]:
            stack.pop()
    return out


def find(table, name, inside=None):
    """The item whose key ends in `name` (and, with `inside`, is within that item)."""
    hits = [it for key, it in table.items()
            if (key == name or key.endswith('::' + name)) and (inside is None or ('::' + inside + '::') in '::' + key)]
    hits.sort(key=lambda it: (0 if it.doc else 1, len(it.key)))
    return hits[0] if hits else None


def paragraphs(doc):
    """A doc comment as blocks: ('p', text) and ('list', [item text])."""
    out = []
    cur, kind = [], None
    for line in doc.split('\n') + ['']:
        if not line.strip():
            if cur:
                out.append((kind, cur))
            cur, kind = [], None
            continue
        bullet = re.match(r'^\s*[-*] (.*)$', line)
        if bullet and (kind in (None, 'list')):
            if kind is None:
                kind = 'list'
            cur.append(bullet[1])
        elif bullet and kind == 'p':
            out.append((kind, cur))
            cur, kind = [bullet[1]], 'list'
        elif kind == 'list':
            if line.startswith(' '):
                cur[-1] += ' ' + line.strip()
            else:
                out.append((kind, cur))
                cur, kind = [line.strip()], 'p'
        else:
            kind = 'p'
            cur.append(line.strip())
    return [(k, ' '.join(v) if k == 'p' else v) for k, v in out]

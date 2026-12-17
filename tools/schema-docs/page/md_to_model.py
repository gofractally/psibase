#!/usr/bin/env python3
"""Convert a service's structured Markdown reference into one data file for the
browser reference page (index.html + docs.js + docs.css in this folder).

    python3 md_to_model.py [tokens.md] [--out DIR]

Writes <service>.docs.json (the model) and <service>.docs.js (the same model
assigned to window.SERVICE_DOCS, so the page also works opened from disk).

The converter is written to the real structure of
packages/user/Tokens/docs/tokens.md: numbered chapters (h2/h3), one heading per
member (h4/h5), a qualifier in brackets at the end of a member's heading
("(query)", "(plugin method)", ...), bold labels ("**Emits.**") or labelled
bullets ("- Emits:") inside an entry, and a "Source:" paragraph at its end.

It fails (exit 1, with a list) on: a heading it cannot classify, a duplicate
member id, a link whose target does not exist, a name under "See also" or
"Emits" that is no member.  Standard library only.
"""
import html
import json
import os
import re
import sys
from collections import Counter, OrderedDict, defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULT_MD = os.path.normpath(os.path.join(HERE, "../../../packages/user/Tokens/docs/tokens.md"))

problems = []   # fatal
notes = []      # reported, not fatal
weak = []       # arguments and fields whose description only repeats the name


def check_weak(member_id, names, meaning):
    """`token` | The token: a description that is the name with an article."""
    said = re.sub(r'[.\s]+$', '', strip_md(meaning)).lower()
    said = re.sub(r"^(the|a|an|its|this|that)\s+", '', said)
    said = re.sub(r"[\s_-]+", ' ', said)
    for n in names:
        plain = re.sub(r'(?<=[a-z])(?=[A-Z])', ' ', n).lower()
        plain = re.sub(r"[\s_-]+", ' ', plain).strip()
        if said and said in (plain, re.sub(r' id$', '', plain)):
            weak.append((member_id, ', '.join(names), strip_md(meaning)))
            return


def esc(s):
    return html.escape(s, quote=False)


def attr(s):
    return html.escape(s, quote=True)


# --------------------------------------------------------------------------
# Markdown: blocks
# --------------------------------------------------------------------------

LIST = re.compile(r'^(\s*)([-*]|\d+\.)(\s+)(.*)$')


def is_fence(line):
    return line.lstrip().startswith('```')


def parse_blocks(lines):
    """lines -> list of blocks:
    ('p', text) ('code', lang, text) ('table', [row strings]) ('quote', blocks)
    ('hr',) ('list', ordered, start, [item blocks])"""
    blocks = []
    i, n = 0, len(lines)
    while i < n:
        line = lines[i]
        if not line.strip():
            i += 1
            continue
        s = line.lstrip()
        if s.startswith('```'):
            indent = len(line) - len(s)
            lang = s[3:].strip()
            j = i + 1
            code = []
            while j < n and not is_fence(lines[j]):
                cl = lines[j]
                code.append(cl[indent:] if cl[:indent].strip() == '' else cl)
                j += 1
            blocks.append(('code', lang, '\n'.join(code)))
            i = j + 1
            continue
        if re.match(r'^-{3,}\s*$', line):
            blocks.append(('hr',))
            i += 1
            continue
        if s.startswith('|'):
            rows = []
            while i < n and lines[i].lstrip().startswith('|'):
                rows.append(lines[i].strip())
                i += 1
            blocks.append(('table', rows))
            continue
        if s.startswith('>'):
            q = []
            while i < n and lines[i].lstrip().startswith('>'):
                q.append(re.sub(r'^\s*> ?', '', lines[i]))
                i += 1
            blocks.append(('quote', parse_blocks(q)))
            continue
        m = LIST.match(line)
        if m:
            base = len(m[1])
            ordered = m[2][0].isdigit()
            start = int(m[2][:-1]) if ordered else 1
            items = []
            cur = None
            offset = 0
            while i < n:
                line = lines[i]
                if not line.strip():
                    j = i + 1
                    while j < n and not lines[j].strip():
                        j += 1
                    if j >= n:
                        break
                    nxt = lines[j]
                    nm = LIST.match(nxt)
                    ind = len(nxt) - len(nxt.lstrip())
                    if (nm and len(nm[1]) == base and nm[2][0].isdigit() == ordered) or ind > base:
                        cur.append('')
                        i += 1
                        continue
                    break
                lm = LIST.match(line)
                ind = len(line) - len(line.lstrip())
                if lm and len(lm[1]) == base and lm[2][0].isdigit() == ordered:
                    cur = [lm[4]]
                    offset = len(lm[1]) + len(lm[2]) + len(lm[3])
                    items.append(cur)
                elif ind > base or (cur and cur[-1] != '' and not line.lstrip().startswith(('|', '```', '>'))):
                    cur.append(line[min(offset, ind):])
                else:
                    break
                i += 1
            blocks.append(('list', ordered, start, [parse_blocks(it) for it in items]))
            continue
        p = [line.strip()]
        i += 1
        while i < n:
            line = lines[i]
            s = line.lstrip()
            if not s or s.startswith(('|', '```', '>')) or re.match(r'^\s*- ', line):
                break
            p.append(line.strip())
            i += 1
        blocks.append(('p', '\n'.join(p)))
    return blocks


def split_row(row):
    row = row.strip()
    if row.startswith('|'):
        row = row[1:]
    if row.endswith('|'):
        row = row[:-1]
    cells, cur, tick = [], '', False
    for ch in row:
        if ch == '`':
            tick = not tick
        if ch == '|' and not tick:
            cells.append(cur.strip())
            cur = ''
        else:
            cur += ch
    cells.append(cur.strip())
    return cells


def table_parts(rows):
    head = split_row(rows[0])
    body = [split_row(r) for r in rows[2:]] if len(rows) > 1 and re.match(r'^\|?[\s:|-]+$', rows[1]) else [split_row(r) for r in rows[1:]]
    return head, body


CODE_SPAN = re.compile(r'(`+)(.+?)\1(?!`)', re.S)


def code_spans(text):
    return [re.sub(r'\s+', ' ', m[2].strip()) for m in CODE_SPAN.finditer(text)]


def strip_md(text):
    text = re.sub(r'\[([^\]]+)\]\([^)\s]+\)', r'\1', text)
    text = CODE_SPAN.sub(lambda m: m[2].strip(), text)
    text = re.sub(r'\*\*(.+?)\*\*', r'\1', text, flags=re.S)
    text = re.sub(r'(?<![\w*])\*(?!\s)([^*]+?)(?<!\s)\*(?![\w*])', r'\1', text)
    return re.sub(r'\s+', ' ', text).strip()


def first_sentence(text):
    """First sentence of a Markdown paragraph (code spans and brackets kept whole)."""
    text = re.sub(r'\s+', ' ', text.strip())
    tick, depth = False, 0
    for i, ch in enumerate(text):
        if ch == '`':
            tick = not tick
        elif tick:
            continue
        elif ch in '([':
            depth += 1
        elif ch in ')]':
            depth = max(0, depth - 1)
        elif ch in '.?!' and depth == 0:
            rest = text[i + 1:]
            if rest == '' or rest.startswith('**') and rest[2:3] in ('', ' '):
                return text[:i + 1]
            if rest[0] == ' ' and len(rest) > 1 and (rest[1].isupper() or rest[1] in '`"(*['):
                if i > 0 and text[i - 1].isdigit() and (i < 2 or not text[i - 2].isalnum()) and i < 3:
                    continue
                return text[:i + 1]
    return text


# --------------------------------------------------------------------------
# The document: headings and classification
# --------------------------------------------------------------------------

def gh_slug(title, seen):
    s = title.strip().lower()
    s = re.sub(r'[^\w\- ]', '', s)
    s = s.replace(' ', '-')
    k = seen[s]
    seen[s] += 1
    return s if k == 0 else '%s-%d' % (s, k)


def slugify(name):
    s = re.sub(r'[^\w.]+', '-', name.strip())
    return s.strip('-').replace('.', '-')


QUALIFIERS = [
    ('(query)', 'query-field'),
    ('(query service)', 'query-action'),
    ('(query type)', 'query-type'),
    ('(plugin method)', 'plugin-method'),
    ('(plugin event)', 'plugin-event'),
    ('(client plugin type)', 'plugin-type'),
    ('(client plugin constants)', 'plugin-const'),
    ('(history event)', 'history-event'),
    ('(merkle event)', 'merkle-event'),
]

# id prefix, kind, domain per classification
SPEC = {
    'action':        ('action', 'action', 'service'),
    'ui-event':      ('ui-event', 'ui-event', 'service'),
    'type':          ('type', 'type', 'service'),
    'table':         ('table', 'table', 'service'),
    'indexer':       ('indexer', 'indexer', 'service'),
    'history-event': ('history-event', 'history-event', 'service'),
    'merkle-event':  ('merkle-event', 'merkle-event', 'service'),
    'query-field':   ('query-field', 'query-field', 'query'),
    'query-action':  ('query-action', 'query-action', 'query'),
    'query-type':    ('query-type', 'type', 'query'),
    'plugin-method': ('plugin-method', 'plugin-method', 'plugin'),
    'plugin-event':  ('plugin-event', 'plugin-event', 'plugin'),
    'plugin-type':   ('plugin-type', 'type', 'plugin'),
    'plugin-const':  ('plugin-const', 'constant', 'plugin'),
    'plugin-table':  ('plugin-table', 'table', 'plugin'),
    'concept':       ('concept', 'concept', 'doc'),
    'tutorial-step': ('tutorial', 'tutorial-step', 'doc'),
    'note':          ('note', 'note', 'doc'),
    'dependency':    ('dependency', 'dependency', 'doc'),
    'open-question': ('open', 'open-question', 'doc'),
    'planned':       ('planned', 'planned', 'doc'),
    'error':         ('error', 'error', 'service'),
}

TABS = [
    ('schema', 'Schema'),
    ('overview', 'Overview'),
    ('concepts', 'Concepts'),
    ('tutorial', 'Tutorial'),
    ('view', 'Build a view'),
    ('apps', 'Call from another app'),
    ('transactions', 'Transactions'),
    ('queries', 'Queries'),
    ('data', 'Data model'),
    ('deps', 'Dependencies'),
    ('errors', 'Errors'),
    ('open', 'Open questions'),
    ('planned', 'Planned'),
]


class Doc:
    def __init__(self):
        self.members = []
        self.by_id = {}
        self.groups = OrderedDict()   # id -> group
        self.tab_intro = defaultdict(list)   # tab -> [(title, lines, domain)]
        self.anchors = {}             # markdown slug -> target id
        self.names = defaultdict(list)  # name -> [member]

    def group(self, gid, tab, title, domain='doc', cols=None, open_=False):
        if gid not in self.groups:
            self.groups[gid] = dict(id='group-' + gid, tab=tab, title=title, intro_lines=[],
                                    domain=domain, cols=cols or [], open=open_, members=[], subgroup=None)
        return self.groups[gid]

    def add(self, cls, group, title, lines, names=None, name=None, number=None, line=0, idname=None):
        prefix, kind, domain = SPEC[cls]
        names = names or []
        name = name or (names[0] if names else title)
        mid = '%s-%s' % (prefix, slugify(idname or name))
        m = dict(id=mid, kind=kind, cls=cls, face=group['tab'], group=group['id'], domain=domain,
                 name=name, names=names, title=title, lines=lines, line=line)
        if cls == 'plugin-table' and getattr(heading_names, 'row', None):
            m['row'] = heading_names.row
        if number:
            m['number'] = number
        if mid in self.by_id:
            problems.append('duplicate id %s: line %d and line %d' % (mid, self.by_id[mid]['line'], line))
        low = mid.lower()
        for other in self.by_id:
            if other != mid and other.lower() == low:
                problems.append('ids differ only by case: %s (line %d) and %s (line %d)'
                                % (other, self.by_id[other]['line'], mid, line))
        self.by_id[mid] = m
        self.members.append(m)
        group['members'].append(mid)
        for nm in names:
            self.names[nm].append(m)
            gm = re.fullmatch(r'(\w+)<.*>', nm)
            if gm:
                self.names[gm[1]].append(m)
        return m


def heading_names(title):
    """(names, display name, qualifier-class or None, idname)"""
    cls = None
    rest = title
    for q, c in QUALIFIERS:
        if rest.endswith(' ' + q):
            rest = rest[:-len(q)].strip()
            cls = c
            break
    row_alias = re.search(r' \(row `([^`]+)`\)$', rest)
    if row_alias:
        rest = rest[:row_alias.start()]
        heading_names.row = row_alias[1]
    else:
        heading_names.row = None
    if re.fullmatch(r'`[^`]+`(, `[^`]+`)*', rest):
        names = re.findall(r'`([^`]+)`', rest)
        return names, ', '.join(names), cls, re.sub(r'<.*>$', '', names[0])
    if re.fullmatch(r'[A-Za-z_]\w*(, [A-Za-z_]\w*)*', rest):
        names = rest.split(', ')
        return names, rest, cls, names[0]
    m = re.fullmatch(r'([A-Za-z_]\w*) \((.*)\)', rest)
    if m:
        return [m[1]], m[1], cls, m[1]
    plain = rest.replace('`', '')
    return [], plain, cls, re.sub(r' \(.*\)$', '', plain)


def plain_title(s):
    return s.replace('`', '')


def read_document(path):
    with open(path, encoding='utf-8') as f:
        lines = f.read().split('\n')
    heads = []
    fence = False
    for i, line in enumerate(lines):
        if is_fence(line):
            fence = not fence
            continue
        if fence:
            continue
        m = re.match(r'^(#{1,6}) (.+?)\s*$', line)
        if m:
            heads.append((i, len(m[1]), m[2]))
    doc = Doc()
    seen = Counter()
    h2 = h3 = h4 = None
    h2n = h3n = ''
    pending_sub = None
    unclassified = []
    service = {}

    def content(k):
        a = heads[k][0] + 1
        b = heads[k + 1][0] if k + 1 < len(heads) else len(lines)
        out = lines[a:b]
        while out and not out[-1].strip():
            out.pop()
        return out

    G = doc.group
    for k, (ln, level, title) in enumerate(heads):
        slug = gh_slug(title, seen)
        body = content(k)
        target = None
        lineno = ln + 1
        if level == 1:
            service['title'] = title
            service['lines'] = body
            target = 'tab-overview'
        elif level == 2:
            h2, h3, h4 = title, None, None
            mm = re.match(r'^(\d+)\. (.*)$', title)
            h2n = mm[1] if mm else ''
            if title == 'Contents':
                target = 'tab-overview'
            elif h2n == '1':
                service['overview'] = body
                target = 'tab-overview'
            elif h2n == '2':
                G('concepts', 'concepts', 'Concepts', open_=False)['intro_lines'] += body
                target = 'tab-concepts'
            elif h2n == '3':
                G('tutorial', 'tutorial', 'Tutorial')['intro_lines'] += body
                target = 'tab-tutorial'
            elif h2n == '4':
                service['public_intro'] = body
                target = 'tab-transactions'
            elif h2n == '5':
                doc.tab_intro['data'].append((mm[2], body, 'service'))
                target = 'tab-data'
            elif h2n == '6':
                service['errors'] = (body, lineno)
                target = 'tab-errors'
            elif h2n == '7':
                doc.tab_intro['open'].append((None, body, 'doc'))
                target = 'tab-open'
            else:
                unclassified.append((lineno, level, title))
        elif level == 3:
            h3, h4 = title, None
            mm = re.match(r'^(\d+)\.(\d+) (.*)$', title)
            if not mm:
                unclassified.append((lineno, level, title))
                continue
            h3n = mm[1] + '.' + mm[2]
            name = mm[3]
            if mm[1] == '2':
                m = doc.add('concept', G('concepts', 'concepts', 'Concepts'), plain_title(name), body, number=h3n, line=lineno)
                target = m['id']
            elif mm[1] == '3':
                m = doc.add('tutorial-step', G('tutorial', 'tutorial', 'Tutorial'), plain_title(name), body, number=h3n, line=lineno)
                target = m['id']
            elif h3n == '4.1':
                g = G('actions', 'transactions', 'Actions', 'service', cols=['Who may call'])
                g['intro_lines'] += body
                target = g['id']
            elif h3n == '4.2':
                g = G('ui-events', 'transactions', 'UI events of the service (signals)', 'service', cols=['Readers'])
                g['intro_lines'] += body
                target = g['id']
            elif h3n == '4.3':
                doc.tab_intro['queries'].append((name, body, 'query'))
                target = 'tab-queries'
            elif h3n == '4.4':
                doc.tab_intro['view'].append((name, body, 'plugin'))
                target = 'tab-view'
            elif h3n == '4.5':
                m = doc.add('note', G('modules', 'overview', 'What the package ships', open_=False), name, body, line=lineno)
                target = m['id']
            elif h3n == '4.6':
                g = G('types', 'transactions', 'Types of the service', 'service')
                g['intro_lines'] += body
                target = g['id']
            elif h3n == '4.7':
                # the first sub-group title ("**Paging**") ends this intro
                body, pending_sub = pop_subgroup(body, pending_sub)
                doc.plugin_types_intro = body
                target = 'tab-view'
            elif h3n == '5.1':
                g = G('tables', 'data', 'Tables, keys, indices', 'service', cols=['Database', 'Key'])
                g['intro_lines'] += body
                target = g['id']
            elif h3n == '5.2':
                g = G('indexers', 'data', 'Indexers', 'service')
                g['intro_lines'] += body
                target = g['id']
            elif h3n == '5.3':
                g = G('deps', 'deps', 'Dependencies', open_=True)
                g['intro_lines'] += body
                target = 'tab-deps'
            elif mm[1] == '7':
                dom = 'service' if h3n == '7.1' else 'query' if h3n == '7.2' else 'plugin'
                if re.match(r'^planned\b', name, re.I):
                    # decided or proposed and not built: its own tab, never among what is unsettled
                    m = doc.add('planned', G('planned', 'planned', 'Planned changes: decided or proposed, not built', open_=True),
                                name, body, number=h3n, line=lineno)
                    dom = 'service'
                else:
                    m = doc.add('open-question', G('open', 'open', 'Open questions', open_=True), name, body, number=h3n, line=lineno)
                m['domain_ctx'] = dom
                target = m['id']
            else:
                unclassified.append((lineno, level, title))
        else:
            names, name, qcls, idname = heading_names(title)
            if level == 4:
                h4 = title
            if h3n == '4.1' and level == 4:
                if title.startswith("The issuer's handlers"):
                    g = G('handlers', 'transactions', "Handlers an issuer's service implements", 'service')
                    m = doc.add('note', g, name, body, line=lineno, idname='issuer-handlers')
                    m['domain_ctx'] = 'service'
                    m['alias_from_table'] = 'Handler'
                elif names:
                    m = doc.add('action', G('actions', 'transactions', 'Actions'), title, body, names=names, line=lineno)
                else:
                    unclassified.append((lineno, level, title))
                    continue
                target = m['id']
            elif h3n == '4.2' and level == 4 and names:
                m = doc.add('ui-event', G('ui-events', 'transactions', ''), title, body, names=names, line=lineno)
                target = m['id']
            elif h3n == '4.3':
                if level == 4 and title == 'Root fields':
                    g = G('query-fields', 'queries', 'Root fields', 'query')
                    g['intro_lines'] += body
                    target = g['id']
                elif level == 4 and title == 'Actions of the query service':
                    g = G('query-actions', 'queries', 'Actions and routes of the query service', 'query')
                    g['intro_lines'] += body
                    target = g['id']
                elif level == 4 and title == 'Types of the query schema':
                    g = G('query-types', 'queries', 'Types of the query schema', 'query')
                    g['intro_lines'] += body
                    target = g['id']
                elif level == 5 and qcls == 'query-field':
                    m = doc.add(qcls, G('query-fields', 'queries', ''), name, body, names=names, line=lineno)
                    target = m['id']
                elif level == 5 and qcls == 'query-action' and names:
                    m = doc.add(qcls, G('query-actions', 'queries', ''), name, body, names=names, line=lineno)
                    target = m['id']
                elif level == 5 and qcls == 'query-action':
                    m = doc.add('note', G('query-actions', 'queries', ''), name, body, line=lineno, idname='query-' + idname)
                    m['domain_ctx'] = 'query'
                    target = m['id']
                elif level == 5 and qcls == 'query-type':
                    m = doc.add(qcls, G('query-types', 'queries', ''), name, body,
                                names=names if name != 'Scalars' else [], name=name, line=lineno)
                    target = m['id']
                else:
                    unclassified.append((lineno, level, title))
                    continue
            elif h3n == '4.4':
                if level == 4 and title == 'Methods':
                    doc.tab_intro['view'].append(('Methods: who may call each', body, 'plugin'))
                    doc.methods_table = body
                    target = 'tab-view'
                elif level == 4 and title.startswith('Methods (a)'):
                    g = G('plugin-query', 'view', "Query schema for the plugin's own views", 'plugin', cols=['Who may call'])
                    g['intro_lines'] += body
                    target = g['id']
                elif level == 4 and title.startswith('Methods (b)'):
                    g = G('plugin-own', 'view', "Methods for the wallet's own views", 'plugin', cols=['Who may call'])
                    g['intro_lines'] += body
                    target = g['id']
                elif level == 4 and title.startswith('Methods (c)'):
                    g = G('plugin-apps', 'apps', "Methods for other apps' client plugins", 'plugin', cols=['Who may call'])
                    g['intro_lines'] += body
                    target = g['id']
                elif level == 4 and title.startswith('Events'):
                    g = G('plugin-events', 'view', 'Events a view receives', 'plugin')
                    g['intro_lines'] += body
                    target = g['id']
                elif level == 4 and title.startswith('Validators'):
                    m = doc.add('note', G('modules', 'overview', 'What the package ships'), name, body, line=lineno,
                                idname='validators-signers')
                    target = m['id']
                elif level == 5 and qcls == 'plugin-method' and h4:
                    gid = ('plugin-query' if h4.startswith('Methods (a)') else
                           'plugin-own' if h4.startswith('Methods (b)') else
                           'plugin-apps' if h4.startswith('Methods (c)') else None)
                    if not gid:
                        unclassified.append((lineno, level, title))
                        continue
                    m = doc.add(qcls, doc.groups[gid], name, body, names=names, line=lineno)
                    target = m['id']
                elif level == 5 and qcls == 'plugin-event':
                    m = doc.add(qcls, doc.groups['plugin-events'], name, body, names=names, line=lineno)
                    target = m['id']
                else:
                    unclassified.append((lineno, level, title))
                    continue
            elif h3n == '4.6' and level == 4:
                m = doc.add('type', doc.groups['types'], name, body, names=names, line=lineno)
                target = m['id']
            elif h3n == '4.7' and level == 4 and qcls in ('plugin-type', 'plugin-const'):
                sub, sub_intro = pending_sub or ('Other', [])
                body, pending_sub = pop_subgroup(body, pending_sub)
                gid = 'plugin-types-' + slugify(sub).lower()
                g = G(gid, 'view', 'Types: ' + sub[0].lower() + sub[1:], 'plugin')
                if not g['members']:
                    g['intro_lines'] += sub_intro
                g['subgroup'] = sub
                cls = qcls
                if names and names[0].startswith('table.'):
                    cls = 'plugin-table'
                m = doc.add(cls, g, name, body, names=names, line=lineno)
                target = m['id']
            elif h3n == '5.1' and level == 4 and names:
                m = doc.add('table', doc.groups['tables'], name, body, names=names, line=lineno)
                target = m['id']
            elif h3n == '5.2' and level == 4 and 'indexer' in title:
                which = 'sql' if 'SQL' in title else 'merkle' if 'merkle' in title else slugify(title)
                m = doc.add('indexer', doc.groups['indexers'], name, body, line=lineno, idname=which)
                m['name'] = re.sub(r' \(.*\)$', '', name)
                target = m['id']
            elif h3n == '5.2' and level == 5 and qcls in ('history-event', 'merkle-event'):
                g = (G('history-events', 'data', 'History events (kept by the SQL indexer)', 'service') if qcls == 'history-event'
                     else G('merkle-events', 'data', 'Merkle events (kept by the merkle indexer)', 'service'))
                m = doc.add(qcls, g, name, body, names=names, line=lineno)
                m['indexer'] = 'indexer-sql' if qcls == 'history-event' else 'indexer-merkle'
                target = m['id']
            elif h3n == '5.3' and level == 4:
                m = doc.add('dependency', doc.groups['deps'], name, body, line=lineno,
                            idname=re.sub(r'^Dependencies of the ', '', name))
                m['domain_ctx'] = 'query' if 'query' in name else 'plugin' if 'plugin' in name else 'service'
                target = m['id']
            else:
                unclassified.append((lineno, level, title))
                continue
        if target:
            doc.anchors[slug] = target
    for lineno, level, title in unclassified:
        problems.append('cannot classify heading at line %d (h%d): %s' % (lineno, level, title))
    doc.service = service
    doc.path = path
    return doc


def pop_subgroup(body, pending):
    """An entry of 4.7 may end with a rule, a bold line (the title of the next group)
    and that group's own words. -> (the entry's lines, (title, intro lines) or pending)"""
    out = list(body)
    for i in range(len(out) - 1, -1, -1):
        if re.fullmatch(r'-{3,}', out[i].strip()):
            rest = [x for x in out[i + 1:]]
            while rest and not rest[0].strip():
                rest.pop(0)
            if rest and re.fullmatch(r'\*\*[^*]+\*\*', rest[0].strip()):
                pending = (rest[0].strip().strip('*'), rest[1:])
                out = out[:i]
            elif not rest:
                out = out[:i]
            break
    while out and not out[-1].strip():
        out.pop()
    return out, pending


# --------------------------------------------------------------------------
# Names and links
# --------------------------------------------------------------------------

DOMAIN_ORDER = {
    'service': ['service', 'query', 'plugin'],
    'query': ['query', 'service', 'plugin'],
    'plugin': ['plugin', 'service', 'query'],
    'doc': ['service', 'query', 'plugin'],
}
KIND_ORDER = ['action', 'ui-event', 'query-field', 'query-action', 'plugin-method', 'plugin-event',
              'type', 'table', 'history-event', 'merkle-event', 'indexer', 'constant', 'note']
TYPE_KINDS = ('type',)


def distinctive(name):
    """A name that is not also an ordinary word or an argument's name."""
    return bool(re.search(r'[A-Z_.]', name))


class Ctx:
    def __init__(self, doc, member=None, domain='doc', prefer=None, own=(), nolink=False, errors=True):
        self.doc, self.member, self.domain = doc, member, domain
        self.prefer, self.own, self.nolink, self.errors = prefer, set(own), nolink, errors
        self.loose = False   # under "See also" an ordinary word may name another part's member

    def but(self, **kw):
        c = Ctx(self.doc, self.member, self.domain, self.prefer, self.own, self.nolink, self.errors)
        c.loose = self.loose
        for k, v in kw.items():
            setattr(c, k, v)
        return c


def resolve(doc, name, ctx, kinds=None, qualified=False):
    cands = doc.names.get(name)
    if not cands:
        return None
    if kinds:
        cands = [m for m in cands if m['kind'] in kinds]
    order = DOMAIN_ORDER[ctx.domain]
    if ctx.prefer:
        pref = [m for m in cands if m['kind'] in ctx.prefer]
        if pref:
            pref.sort(key=lambda m: order.index(m['domain']))
            return pref[0]
    if not distinctive(name):
        # an ordinary word links only inside its own part of the document, and a
        # group of constants named by an ordinary word only when written qualified
        cands = [m for m in cands if (ctx.loose or m['domain'] == order[0])
                 and (qualified or m['kind'] != 'constant')]
    if not cands:
        return None
    cands = sorted(cands, key=lambda m: (order.index(m['domain']) if m['domain'] in order else 9,
                                         KIND_ORDER.index(m['kind']) if m['kind'] in KIND_ORDER else 99))
    return cands[0]


def ref_html(m, inner, is_type=False):
    return '<a class="ref%s" href="#%s">%s</a>' % (' t' if m['kind'] == 'type' or is_type else '', m['id'], inner)


IDENT = re.compile(r'[A-Za-z_][\w]*')


def link_type_tokens(doc, text, ctx, skip=()):
    """Escape text; every whole word that is a declared type becomes a link."""
    out, pos = [], 0
    for m in IDENT.finditer(text):
        w = m[0]
        t = None
        if w not in skip and not text[m.end():].lstrip().startswith(':') or (w not in skip and text[m.end():m.end() + 2] == '::'):
            t = resolve(doc, w, ctx, kinds=TYPE_KINDS)
        if t and ctx.member is not None and t['id'] == ctx.member['id']:
            t = None
        if t and not ctx.nolink:
            out.append(esc(text[pos:m.start()]))
            out.append(ref_html(t, esc(w)))
            pos = m.end()
    out.append(esc(text[pos:]))
    return ''.join(out)


def code_target(doc, code, ctx):
    """The member a code span names, or None."""
    if ctx.nolink:
        return None
    # the service's own name is a name of the service, except where a query field is spoken of
    if code == doc.service_name and not (ctx.member is not None and ctx.member['domain'] == 'query'
                                         and ctx.member['kind'] in ('query-field', 'query-action', 'type')):
        return None
    name = code
    m = None
    if name in doc.names:
        if name in ctx.own:
            return None
        m = resolve(doc, name, ctx)
    if m is None:
        call = re.fullmatch(r'([A-Za-z_][\w.]*)\((.*)\)', code, re.S)
        if call and call[1] not in ctx.own:
            m = resolve(doc, call[1], ctx)
    if m is None:
        q = re.fullmatch(r'([A-Za-z_]\w*)(\.|::)([A-Za-z_]\w*)(\(.*\))?', code, re.S)
        if q:
            if q[1] == doc.service_name:
                m = resolve(doc, q[3], ctx.but(domain='service'), kinds=('action',))
            else:
                m = resolve(doc, q[1], ctx, kinds=('type', 'table', 'constant', 'ui-event', 'action', 'plugin-method'),
                            qualified=True)
    if m is not None and ctx.member is not None and m['id'] == ctx.member['id']:
        return None
    return m


def code_html(doc, code, ctx):
    m = code_target(doc, code, ctx)
    if m is not None:
        return ref_html(m, '<code>%s</code>' % esc(code))
    if not ctx.nolink and re.fullmatch(r"[\w<>,\s?\[\]!&:()'.|-]+", code) and re.search(r'[A-Z]', code) \
            and re.search(r'[<>\[\]]| of |optional ', code):
        return '<code>%s</code>' % link_type_tokens(doc, code, ctx)
    return '<code>%s</code>' % esc(code)


def inline(doc, text, ctx):
    codes, stash = [], []

    def put(h):
        stash.append(h)
        return '\x00%d\x00' % (len(stash) - 1)

    def take_code(m):
        codes.append(re.sub(r'\s+', ' ', m[2].strip()))
        return '\x01%d\x01' % (len(codes) - 1)

    text = CODE_SPAN.sub(take_code, text)

    def link(m):
        label, href = m[1], m[2]
        inner = esc(label)
        inner = re.sub(r'\x01(\d+)\x01', lambda c: '<code>%s</code>' % esc(codes[int(c[1])]), inner)
        if href.startswith('#'):
            target = doc.anchors.get(href[1:])
            if target is None:
                problems.append('dangling link [%s](%s) in %s' % (strip_md(label), href,
                                ctx.member['id'] if ctx.member else 'the introduction'))
                return put(inner)
            if ctx.member is not None and target == ctx.member['id']:
                return put(inner)
            tm = doc.by_id.get(target)
            cls = 'ref t' if tm and tm['kind'] == 'type' else 'ref'
            return put('<a class="%s" href="#%s">%s</a>' % (cls, target, inner))
        return put('<a class="ext" href="%s" rel="noreferrer">%s</a>' % (attr(href), inner))

    text = re.sub(r'\[([^\]]+)\]\(([^)\s]+)\)', link, text)
    text = esc(text)
    text = re.sub(r'\*\*(.+?)\*\*', r'<strong>\1</strong>', text, flags=re.S)
    text = re.sub(r'(?<![\w*])\*(?!\s)([^*]+?)(?<!\s)\*(?![\w*])', r'<em>\1</em>', text)
    if ctx.errors and not ctx.nolink and doc.error_words:
        def quoted(m):
            words = re.sub(r'\s+', ' ', m[1])
            e = doc.error_words.get(words)
            if e is None or (ctx.member is not None and e == ctx.member['id']):
                return m[0]
            return put('<a class="ref err" href="#%s">"%s"</a>' % (e, esc(words)))
        text = re.sub(r'"([^"\x00\x01]{4,90})"', quoted, text)
    text = re.sub(r'\x01(\d+)\x01', lambda c: code_html(doc, codes[int(c[1])], ctx), text)
    for _ in range(3):
        text = re.sub(r'\x00(\d+)\x00', lambda c: stash[int(c[1])], text)
    return text


def render_blocks(doc, blocks, ctx, name_cols=('Argument', 'Member', 'Field', 'Column', 'Constant')):
    out = []
    for b in blocks:
        t = b[0]
        if t == 'p':
            out.append('<p>%s</p>' % inline(doc, b[1], ctx))
        elif t == 'code':
            cls = ' class="lang-%s"' % attr(b[1]) if b[1] else ''
            out.append('<pre%s><code>%s</code></pre>' % (cls, esc(b[2])))
        elif t == 'hr':
            out.append('<hr>')
        elif t == 'quote':
            out.append('<blockquote>%s</blockquote>' % render_blocks(doc, b[1], ctx))
        elif t == 'list':
            tag = 'ol' if b[1] else 'ul'
            start = ' start="%d"' % b[2] if b[1] and b[2] != 1 else ''
            items = []
            for it in b[3]:
                if len(it) == 1 and it[0][0] == 'p':
                    items.append('<li>%s</li>' % inline(doc, it[0][1], ctx))
                else:
                    items.append('<li>%s</li>' % render_blocks(doc, it, ctx))
            out.append('<%s%s>%s</%s>' % (tag, start, ''.join(items), tag))
        elif t == 'table':
            head, body = table_parts(b[1])
            # the first column of a table of arguments or members names them: no links there
            own_col = strip_md(head[0]) in name_cols
            h = ''.join('<th>%s</th>' % inline(doc, c, ctx) for c in head)
            rows = []
            for r in body:
                cells = []
                for j, c in enumerate(r):
                    cctx = ctx.but(nolink=True) if (j == 0 and own_col) else ctx
                    cells.append('<td>%s</td>' % inline(doc, c, cctx))
                rows.append('<tr>%s</tr>' % ''.join(cells))
            out.append('<div class="tw"><table><thead><tr>%s</tr></thead><tbody>%s</tbody></table></div>'
                       % (h, ''.join(rows)))
    return ''.join(out)


# --------------------------------------------------------------------------
# A reference entry: signature, labelled sections, structured parts
# --------------------------------------------------------------------------

LABELS = {
    'Brief': 'brief', 'Details': 'details',
    'Arguments': 'args', 'Fields': 'args',
    'Arguments, effects, events': 'other',
    'Returns': 'returns', 'Result': 'returns',
    'Who may call': 'who', 'Who may call both': 'who', 'Caller': 'who', 'Answered': 'who',
    'Who is answered': 'who', 'Readers': 'readers',
    'Effects': 'effects', 'On chain': 'effects',
    'Emits': 'emits', 'Emitted by': 'emittedBy',
    'Refused when': 'refused', 'Refused': 'refused',
    'See also': 'seeAlso', 'Used by': 'usedBy',
    'What a UI should do': 'uiShould', 'A view should': 'uiShould',
    'Key': 'key', 'Keys': 'key',
    'Written by': 'writers', 'Written': 'writers', 'Written and removed by': 'writers',
    'Removed by': 'removers', 'Removed': 'removers',
    'Read by': 'readBy', 'Indexes': 'indexes', 'Invariants': 'other',
    'Order and paging': 'other', 'Rows': 'other', 'Cost': 'other', 'Value': 'other',
    'Order': 'other', 'Paging': 'other', 'Ordering': 'other', 'Kept': 'other',
}
LABEL_RE = re.compile(r'\*\*(%s)([.:])\*\*[ \n]?' % '|'.join(sorted(map(re.escape, LABELS), key=len, reverse=True)))
PLAIN_LABEL_RE = re.compile(r'^(See also|Used by|Source): ?')
BULLET_LABEL_RE = re.compile(r'^(Arguments|Caller|On chain|Emits|Refused when|See also|Fields|A view should|Ordering): ?')
SHOWN_LABEL = {'On chain': 'On chain', 'Caller': 'Who may call', 'Answered': 'Who is answered',
               'Refused': 'Refused when', 'Result': 'Returns', 'A view should': 'What a view should do',
               'Fields': 'Fields', 'Written': 'Written', 'Keys': 'Keys'}

FIELD_HEADS = {'Member': 'Members', 'Field': 'Fields', 'Column': 'Columns', 'Constant': 'Constants',
               'Argument': 'Arguments'}

REFERENCE_KINDS = ('action', 'ui-event', 'query-field', 'query-action', 'type', 'table', 'constant',
                   'plugin-method', 'plugin-event', 'history-event', 'merkle-event', 'indexer')


def split_sections(blocks):
    """blocks -> [(label or None, key, [blocks])] cut at the known labels."""
    segs = [[None, 'lead', []]]
    took_table = False
    for b in blocks:
        if b[0] == 'p':
            text = b[1]
            pm = PLAIN_LABEL_RE.match(text)
            if pm:
                key = 'source' if pm[1] == 'Source' else LABELS[pm[1]]
                segs.append([pm[1], key, []])
                rest = text[pm.end():].strip()
                if rest:
                    segs[-1][2].append(('p', rest))
                continue
            pos = 0
            for m in LABEL_RE.finditer(text):
                # a label opens a line, or follows the end of a sentence
                before = text[:m.start()]
                if before and not before.endswith('\n') and not re.search(r'[.:)]\s$', before):
                    continue
                piece = text[pos:m.start()].strip()
                if piece:
                    segs[-1][2].append(('p', piece))
                segs.append([m[1], LABELS[m[1]], []])
                pos = m.end()
            piece = text[pos:].strip()
            if piece:
                segs[-1][2].append(('p', piece))
        elif b[0] == 'list' and not b[1] and any(
                it and it[0][0] == 'p' and BULLET_LABEL_RE.match(it[0][1]) for it in b[3]):
            loose = []
            for it in b[3]:
                bm = BULLET_LABEL_RE.match(it[0][1]) if it and it[0][0] == 'p' else None
                if not bm:
                    loose.append(it)
                    continue
                if loose:
                    segs[-1][2].append(('list', False, 1, loose))
                    loose = []
                rest = it[0][1][bm.end():].strip()
                segs.append([bm[1], LABELS[bm[1]], ([('p', rest)] if rest else []) + it[1:]])
            if loose:
                segs[-1][2].append(('list', False, 1, loose))
        elif b[0] == 'table' and not took_table and segs[-1][1] != 'args' \
                and strip_md(table_parts(b[1])[0][0]) in FIELD_HEADS:
            took_table = True
            segs.append([FIELD_HEADS[strip_md(table_parts(b[1])[0][0])], 'fields', [b]])
            segs.append([None, 'more', []])
        else:
            if b[0] == 'table' and strip_md(table_parts(b[1])[0][0]) in FIELD_HEADS:
                took_table = True
            segs[-1][2].append(b)
    return [sg for sg in segs if sg[2] or sg[1] not in ('more',)]


def split_top(text, seps=','):
    parts, cur, depth, tick = [], '', 0, False
    for ch in text:
        if ch == '`':
            tick = not tick
        if not tick:
            if ch in '(<[{':
                depth += 1
            elif ch in ')>]}':
                depth -= 1
        if ch in seps and depth == 0 and not tick:
            parts.append(cur)
            cur = ''
        else:
            cur += ch
    parts.append(cur)
    return [p.strip() for p in parts if p.strip()]


def parse_signature(sig):
    """name(args) -> ret : (name, [(arg, type)], ret)"""
    m = re.match(r'^([A-Za-z_][\w.]*)\s*\(', sig)
    if not m:
        return None, [], ''
    depth, end = 0, None
    for i in range(m.end() - 1, len(sig)):
        if sig[i] == '(':
            depth += 1
        elif sig[i] == ')':
            depth -= 1
            if depth == 0:
                end = i
                break
    if end is None:
        return m[1], [], ''
    args = []
    for part in split_top(sig[m.end():end]):
        if ':' in part:
            a, t = part.split(':', 1)
            args.append((a.strip(), t.strip()))
        else:
            args.append((part, ''))
    ret = re.sub(r'^\s*(->|:)\s*', '', sig[end + 1:]).strip()
    return m[1], args, ret


def names_in_cell(cell):
    spans = code_spans(cell)
    if spans:
        return [re.sub(r'[(:].*$', '', s).strip() for s in spans]
    return [strip_md(cell)]


def rows_from_bullet(text):
    """`a` meaning; `b`, `c` meaning; ... -> [(names, meaning)] or None"""
    if re.match(r'^(none|None)\b', text):
        return []
    rows = []
    for piece in split_top(text, ';'):
        m = re.match(r'^((?:`[^`]+`(?:, | and )?)+)\s*(.*)$', piece, re.S)
        if not m:
            if rows:
                rows[-1] = (rows[-1][0], rows[-1][1] + '; ' + piece)
                continue
            return None
        rows.append((re.findall(r'`([^`]+)`', m[1]), m[2].strip()))
    return rows


def build_member(doc, m):
    kind = m['kind']
    blocks = parse_blocks(m.pop('lines'))
    dom = m.get('domain_ctx') or m['domain']
    if kind == 'tutorial-step':
        t = m['title'].lower()
        dom = 'query' if 'query' in t else 'plugin' if 'plugin' in t else 'service'
    if kind == 'concept':
        dom = 'service'
    m['ctx_domain'] = dom

    # signature: a first paragraph that is one code span
    sig = None
    if blocks and blocks[0][0] == 'p' and kind in REFERENCE_KINDS:
        sm = re.fullmatch(r'`([^`]+)`', blocks[0][1].strip(), re.S)
        if sm and ('(' in sm[1]):
            sig = re.sub(r'\s+', ' ', sm[1]).strip()
            blocks = blocks[1:]
    sig_args, ret = [], ''
    if sig:
        _, sig_args, ret = parse_signature(sig)

    if kind in REFERENCE_KINDS:
        segs = split_sections(blocks)
    else:
        segs = [[None, 'lead', []]]
        for b in blocks:
            pm = PLAIN_LABEL_RE.match(b[1]) if b[0] == 'p' else None
            if pm and pm[1] == 'Source':
                segs.append(['Source', 'source', [('p', b[1][pm.end():].strip())]])
            else:
                segs[-1][2].append(b)
    m['_segs'] = segs
    m['_sig'] = sig
    m['_sig_args'] = sig_args
    m['_ret'] = ret

    # fields / arguments named by the entry itself
    fields = []
    m['_table'] = None
    for label, key, bl in segs:
        for b in bl:
            if b[0] != 'table':
                continue
            head, body = table_parts(b[1])
            h0 = strip_md(head[0])
            if h0 == 'Constant':
                for r in body:
                    for nm in names_in_cell(r[0]):
                        if re.fullmatch(r'[A-Z][A-Z0-9_]+', nm):
                            m.setdefault('_const_names', []).append(nm)
            if h0 in FIELD_HEADS:
                for r in body:
                    if len(r) > 1:
                        check_weak(m['id'], names_in_cell(r[0]), r[-1])
            if h0 in FIELD_HEADS and m['_table'] is None:
                m['_table'] = b
                heads = [strip_md(h) for h in head]
                for r in body:
                    f = dict(names=names_in_cell(r[0]), meaning=r[-1] if len(r) > 1 else '')
                    if 'Type' in heads and heads.index('Type') < len(r):
                        f['type'] = r[heads.index('Type')]
                    if 'Value' in heads and heads.index('Value') < len(r):
                        f['value'] = r[heads.index('Value')]
                    f['role'] = 'arg' if h0 == 'Argument' else 'const' if h0 == 'Constant' else 'field'
                    fields.append(f)
        if key == 'args' and not fields and bl and bl[0][0] == 'p':
            rows = rows_from_bullet(bl[0][1])
            if rows:
                for names, meaning in rows:
                    check_weak(m['id'], names, meaning)
                    fields.append(dict(names=names, meaning=meaning, role='arg', bullet=True))
    m['_fields'] = fields
    own = set(a for a, _ in sig_args)
    for f in fields:
        if f['role'] != 'const':
            own.update(f['names'])
    m['_own'] = own
    if m.get('alias_from_table'):
        for label, key, bl in segs:
            for b in bl:
                if b[0] == 'table':
                    head, body = table_parts(b[1])
                    if strip_md(head[0]) == m['alias_from_table']:
                        for r in body:
                            for nm in names_in_cell(r[0]):
                                m.setdefault('_const_names', []).append(nm)
        m.pop('alias_from_table')


def seg_text(blocks):
    out = []
    for b in blocks:
        if b[0] == 'p':
            out.append(b[1])
        elif b[0] == 'table':
            out.extend(b[1])
        elif b[0] == 'list':
            for it in b[3]:
                out.append(seg_text(it))
        elif b[0] == 'quote':
            out.append(seg_text(b[1]))
    return '\n'.join(out)


def expand_names(doc, text, ctx, kinds):
    """Members of the given kinds named by code spans (with `create*` globs) in text."""
    found = []
    for code in code_spans(text):
        if code.endswith('*') and re.fullmatch(r'\w+\*', code):
            for nm, ms in doc.names.items():
                if nm.startswith(code[:-1]):
                    for t in ms:
                        if t['kind'] in kinds and t['domain'] == ctx.domain and t['id'] not in found:
                            found.append(t['id'])
            continue
        nm = re.sub(r'\(.*$', '', code)
        t = resolve(doc, nm, ctx, kinds=kinds)
        if t and t['id'] not in found:
            found.append(t['id'])
    for slug in re.findall(r'\]\(#([^)\s]+)\)', text):
        tid = doc.anchors.get(slug)
        t = doc.by_id.get(tid)
        if t and t['kind'] in kinds and tid not in found:
            found.append(tid)
    return found


EVENT_KINDS = ('ui-event', 'history-event', 'merkle-event', 'plugin-event')

# which part of the declared schema an entry is joined to
DECLARED_SECTION = {
    'action': 'action', 'ui-event': 'ui-event', 'history-event': 'history-event', 'merkle-event': 'merkle-event',
    'table': 'table', 'type': 'type', 'query-field': 'query-field', 'query-action': 'query-action',
    'query-type': 'query-type', 'plugin-method': 'plugin-method', 'plugin-event': 'plugin-event',
    'plugin-type': 'plugin-type', 'plugin-table': 'plugin-type',
}
KIND_WORD = {'action': 'action', 'ui-event': 'UI event', 'history-event': 'history event', 'merkle-event': 'merkle event',
             'table': 'table', 'query-field': 'query field', 'query-action': 'action of the query service',
             'plugin-method': 'plugin method', 'plugin-event': 'plugin event'}
mismatches = []   # the document against the declared schema
text_only = []    # declared fields the entry names in its text and gives no row: listed, not fatal


def mismatch(m, what, text):
    mismatches.append((what, m['id'], text))


def norm_name(n):
    return re.sub(r'[\W_]', '', n).lower()


def norm_type(t, graphql=False):
    t = re.sub(r'(?:[A-Za-z_]\w*::)+', '', t.replace('`', ''))
    t = re.sub(r'\s+', ' ', t).strip()
    if graphql:
        return t.replace(' ', '')
    t = t.replace('bytes (list of u8)', 'bytes')
    for _ in range(4):
        t = re.sub(r'\bOption<(.+)>', r'optional \1', t)
        t = re.sub(r'\bVec<u8>', 'bytes', t)
        t = re.sub(r'\bVec<(.+)>', r'list of \1', t)
    t = re.sub(r'\b(String|&str|str)\b', 'text', t)
    t = re.sub(r'\blist of u8\b', 'bytes', t)
    return t


# words the document adds to a declared type to say more about it: "decimal text" is text
REFINEMENTS = ('decimal', 'grouped')


def same_type(stated, declared, graphql=False):
    a, b = norm_type(stated, graphql), norm_type(declared, graphql)
    if a == b:
        return True
    if not graphql:
        a2 = re.sub(r'\s+', ' ', re.sub(r'\b(%s)\b' % '|'.join(REFINEMENTS), '', a)).strip()
        if a2 == b or a.startswith(b + ', '):     # "text, digits" is text
            return True
    return False


def declared_entry(doc, m):
    if doc.declared is None or m['cls'] not in DECLARED_SECTION:
        return None
    sec = doc.declared[DECLARED_SECTION[m['cls']]]
    names = [m['row']] if m.get('row') else [re.sub(r'<.*>$', '', n) for n in m['names']]
    found = [sec[n] for n in names if n in sec]
    if not found:
        return None
    for n in names:
        doc.declared_used.add((DECLARED_SECTION[m['cls']], n))
    if len(found) == 1:
        return found[0]
    # one entry for several types ("AddressRowConnection, AddressRowEdge"): their members together
    merged = dict(found[0])
    merged['fields'] = list(OrderedDict((n, (n, t)) for e in found for n, t in e['fields']).values())
    return merged


def join_rows(doc, m, rows, entry, raw_all, graphql=False, signature=False):
    """Give every row its declared type(s); list what does not agree."""
    declared = OrderedDict((norm_name(n), (n, t)) for n, t in entry['fields'])
    used = set()
    for row in rows:
        types = []
        for n in row['names']:
            st = row['stated'].get(n, '')
            hit = declared.get(norm_name(n))
            if hit is None:
                mismatch(m, 'not declared', 'the document describes `%s`; the declared schema has no such %s'
                         % (n, 'argument' if m['kind'] in ('action', 'query-field', 'query-action', 'plugin-method') else 'field'))
                row.setdefault('undeclared', []).append(n)
                types.append(st)
                continue
            used.add(norm_name(n))
            dn, dt = hit
            if st and not same_type(st, dt, graphql):
                mismatch(m, 'type', '`%s` is stated as `%s`, declared `%s`' % (n, st, dt))
                row.setdefault('differs', {})[n] = st
                types.append(dt)
            elif st and norm_type(st, graphql) != norm_type(dt, graphql):
                types.append(st)      # the document's wording says more, and agrees
            else:
                types.append(dt)
        row['types'] = types
    for key, (dn, dt) in declared.items():
        if key in used:
            continue
        mentioned = any(norm_name(re.sub(r'[(:].*$', '', c)) == key for c in code_spans(raw_all))
        if not mentioned:
            mismatch(m, 'not described', 'declared `%s: %s`; the document does not describe it' % (dn, dt))
        else:
            text_only.append((m['id'], 'declared `%s: %s` is named in the entry\'s text and has no row of its own' % (dn, dt)))
        rows.append(dict(names=[dn], meaning='', stated={}, types=[dt], undescribed=True, **({'inText': True} if mentioned else {})))


def finish_member(doc, m):
    """Second pass: every name is known; render and extract."""
    kind = m['kind']
    dom = m.pop('ctx_domain')
    segs = m.pop('_segs')
    sig = m.pop('_sig')
    sig_args = m.pop('_sig_args')
    ret = m.pop('_ret')
    fields = m.pop('_fields')
    own = m.pop('_own')
    the_table = m.pop('_table')
    m.pop('_const_names', None)
    ctx = Ctx(doc, m, dom, own=own)
    if m['domain'] == 'plugin':
        ev_kinds = ('plugin-event',)
    else:
        ev_kinds = ('ui-event', 'history-event', 'merkle-event')

    # brief
    brief_src = ''
    for label, key, bl in segs:
        if key == 'brief' and bl and bl[0][0] == 'p':
            brief_src = bl[0][1]
            break
    if not brief_src:
        lead = segs[0][2]
        if lead and lead[0][0] == 'p':
            brief_src = lead[0][1]
    brief_md = first_sentence(brief_src) if brief_src else ''
    if not brief_md and fields and kind in ('constant', 'type'):
        brief_md = ', '.join('`%s`' % n for f in fields[:6] for n in f['names']) + (', ...' if len(fields) > 6 else '')
    m['brief'] = strip_md(brief_md)
    m['briefHtml'] = inline(doc, brief_md, ctx.but(nolink=True))

    # signature
    if sig:
        m['signature'] = sig
        m['signatureHtml'] = link_type_tokens(doc, sig, ctx, skip=(m['names'][0],) if m['names'] else ())
        if ret:
            m['returns'] = ret
            m['returnsHtml'] = link_type_tokens(doc, ret, ctx)
    elif kind in ('ui-event', 'history-event', 'merkle-event') and fields:
        m['signature'] = '%s(%s)' % (m['name'], ', '.join(n for f in fields for n in f['names']))
        m['signatureHtml'] = esc(m['signature'])
        m['signatureSynth'] = True

    # arguments / fields: the document's rows, joined by name to the declared schema
    stated = dict(sig_args)
    args, flds = [], []
    seen_args = set()
    for f in fields:
        row = dict(names=f['names'], meaning=inline(doc, f['meaning'], ctx), stated={})
        if f.get('type'):
            for n in f['names']:
                row['stated'][n] = f['type'].replace('`', '')
        if f.get('value'):
            row['value'] = strip_md(f['value'])
        if f['role'] == 'const':
            row['const'] = True
        if f['role'] == 'arg' and kind in ('action', 'query-field', 'query-action', 'plugin-method'):
            for n in f['names']:
                if stated.get(n):
                    row['stated'][n] = stated[n]
            seen_args.update(f['names'])
            args.append(row)
        else:
            if kind == 'plugin-event':
                for n in f['names']:
                    if stated.get(n):
                        row['stated'][n] = stated[n]
            flds.append(row)
    if sig_args and kind != 'plugin-event':
        for a, t in sig_args:
            if a not in seen_args:
                args.append(dict(names=[a], meaning='', stated={a: t} if t else {}, fromSignature=True))
    entry = declared_entry(doc, m)
    raw_all = (sig or '') + '\n' + '\n'.join(seg_text(bl) for _, _, bl in segs)
    callable_ = kind in ('action', 'query-field', 'query-action', 'plugin-method')
    rows = args if callable_ else flds
    if entry is not None:
        join_rows(doc, m, rows, entry, raw_all, graphql=(m['cls'] in ('query-field', 'query-type')),
                  signature=bool(sig) and not m.get('signatureSynth'))
        if callable_:
            if entry.get('result'):
                if ret and not same_type(ret, entry['result'], m['cls'] == 'query-field'):
                    mismatch(m, 'type', 'the result is stated as `%s`, declared `%s`' % (ret, entry['result']))
                elif not ret and sig:
                    mismatch(m, 'type', 'the signature states no result, declared `%s`' % entry['result'])
                m['returns'] = entry['result']
                m['returnsHtml'] = link_type_tokens(doc, entry['result'], ctx)
            elif ret:
                mismatch(m, 'type', 'the result is stated as `%s`; none is declared' % ret)
        if entry.get('keys') is not None:
            m['declared'] = dict(keys=entry['keys'], database=entry['database'], number=entry['number'], row=entry['row'])
    elif doc.declared is not None and m['cls'] in DECLARED_SECTION and (rows or m['cls'] not in ('type', 'plugin-type', 'query-type')):
        if m['cls'] in ('type', 'plugin-type', 'query-type', 'plugin-table'):
            if any(r for r in rows):
                notes.append('%s has a table of members and no type of that name is declared' % m['id'])
        else:
            mismatch(m, 'undeclared', 'the document has this entry; the declared schema has no %s of that name' % KIND_WORD.get(m['cls'], m['cls']))
    for row in args + flds:
        st = row.pop('stated')
        if 'types' not in row:
            row['types'] = [st.get(n, '') for n in row['names']]
        row['typesHtml'] = [link_type_tokens(doc, t, ctx) if t else '' for t in row['types']]
        row['type'] = ', '.join(OrderedDict.fromkeys(t for t in row['types'] if t))
        if not row['type']:
            for k in ('types', 'typesHtml', 'type'):
                row.pop(k)
    if args:
        m['args'] = args
    if flds:
        m['fields'] = flds
    if kind in ('ui-event', 'history-event', 'merkle-event') and flds and m.get('signatureSynth'):
        m['signature'] = '%s(%s)' % (m['name'], ', '.join(n for f in flds for n in f['names']))
        m['signatureHtml'] = esc(m['signature'])

    # sections, in the document's order
    sections = []
    body_parts = []
    for label, key, bl in segs:
        raw = seg_text(bl)
        sctx = ctx
        if label == 'On chain':
            sctx = ctx.but(prefer=('action',), domain='service', own=())
        elif key == 'emits':
            sctx = ctx.but(prefer=ev_kinds, own=())
        elif key in ('emittedBy', 'writers', 'removers', 'seeAlso', 'usedBy', 'readBy'):
            sctx = ctx.but(own=(), loose=(key == 'seeAlso'))
        if key == 'readBy':
            sctx = sctx.but(domain='query')
        if key == 'source':
            m['source'] = inline(doc, raw, ctx.but(nolink=True))
            continue
        if key == 'args' and bl and bl[0][0] == 'p' and fields and fields[0].get('bullet'):
            # a bullet of arguments became the table; nothing more to show
            continue
        # the table of arguments or members is in the model as rows; the page draws it
        h = render_blocks(doc, [b for b in bl if b is not the_table], sctx)
        if key in ('lead', 'brief', 'details'):
            body_parts.append(h)
            continue
        if key == 'emits':
            ids = expand_names(doc, raw, sctx, ev_kinds)
            if re.search(r'events of `(\w+)`', raw):
                m['_emits_inherit'] = [t for t in (resolve(doc, n, ctx, kinds=(kind,))
                                                   for n in re.findall(r'events of `(\w+)`', raw)) if t]
            m['emits'] = [i for i in ids if i != m['id']]
        elif key == 'emittedBy':
            m['emittedByStated'] = expand_names(doc, first_sentence(raw), sctx, ('action', 'plugin-method'))
        elif key == 'writers':
            m.setdefault('writers', [])
            for i in expand_names(doc, raw, sctx, ('action',)):
                if i not in m['writers']:
                    m['writers'].append(i)
        elif key == 'seeAlso':
            ids = []
            # "`set_flag` (`unrecallable`)": what stands in brackets qualifies the name before it
            for code in code_spans(re.sub(r'\([^()]*\)', '', raw)):
                t = code_target(doc, code, sctx)
                if t is None:
                    if re.fullmatch(r'[A-Za-z_][\w.]*', code) and code not in own:
                        problems.append('See also of %s names `%s`, which is no member' % (m['id'], code))
                elif t['id'] not in ids:
                    ids.append(t['id'])
            ids += [i for i in (doc.anchors.get(s) for s in re.findall(r'\]\(#([^)\s]+)\)', raw))
                    if i and i not in ids]
            m['seeAlso'] = ids
        elif key == 'refused':
            rows = []
            for b in bl:
                if b[0] == 'table':
                    head, body = table_parts(b[1])
                    if strip_md(head[0]) == 'Condition':
                        for r in body:
                            rows.append(dict(condition=inline(doc, r[0], sctx), words=inline(doc, r[-1], sctx)))
            if rows:
                m['refused'] = rows
            errs = []
            for q in re.findall(r'"([^"]{4,90})"', raw):
                e = doc.error_words.get(re.sub(r'\s+', ' ', q))
                if e and e not in errs:
                    errs.append(e)
            if errs:
                m['refusedErrors'] = errs
        if label and 'events' in label and key == 'other':
            inh = [t for t in (resolve(doc, n, ctx, kinds=(kind,)) for n in code_spans(raw)) if t]
            if inh:
                m['_emits_inherit'] = inh
                m.setdefault('emits', [])
                m['emitsAs'] = inh[0]['id']
        if h or key in ('emits', 'refused', 'fields', 'args'):
            sections.append(dict(key=key, label=SHOWN_LABEL.get(label, label), html=h))
    m['body'] = ''.join(body_parts)
    if sections:
        m['sections'] = sections
    if 'source' not in m and kind in REFERENCE_KINDS:
        notes.append('no Source line: %s' % m['id'])
    if not m['brief']:
        notes.append('no brief (the entry does not open with a sentence): %s' % m['id'])

    # dependencies: what is called
    if kind == 'dependency':
        calls = []
        blocks = [b for _, _, bl in segs for b in bl]
        for b in blocks:
            if b[0] != 'table':
                continue
            head, body = table_parts(b[1])
            if strip_md(head[0]) != 'Called':
                continue
            for r in body:
                cell = r[0]
                spans = code_spans(cell)
                dotted = [s for s in spans if re.fullmatch(r'[\w+-]+\.\w+', s)]
                pm = re.match(r"^([A-Za-z][\w' -]*?): ", cell)
                if dotted:
                    target = dotted[0].split('.')[0]
                    methods = [s.split('.', 1)[1] for s in dotted]
                elif pm:
                    target = pm[1]
                    methods = spans
                else:
                    target = strip_md(cell)
                    methods = []
                target = re.sub(r"^The ", '', target)
                calls.append(dict(target=target, methods=methods, why=strip_md(r[1]) if len(r) > 1 else ''))
        m['calls'] = calls


# --------------------------------------------------------------------------
# Build
# --------------------------------------------------------------------------

def build(path, package=None, listing=None):
    doc = read_document(path)
    doc.error_words = {}
    doc.declared, doc.declared_used, doc.declared_read = None, set(), []
    svc = doc.service
    if problems:
        return doc, None
    title = svc['title']
    doc.service_name = title.lower()
    if package:
        import declared
        core = os.path.normpath(os.path.join(os.path.dirname(path), '../core/src'))
        doc.declared, doc.declared_read = declared.load(package, listing, doc.service_name,
                                                        core if os.path.isdir(core) else None)

    # errors: one member per row of the table
    err_lines, err_line = svc['errors']
    err_blocks = parse_blocks(err_lines)
    g = doc.group('errors', 'errors', 'Refusals of the service, by their exact words', 'service', cols=['Said by'])
    err_intro, err_rows = [], []
    for b in err_blocks:
        if b[0] == 'table' and strip_md(table_parts(b[1])[0][0]) == 'Words':
            err_rows = table_parts(b[1])[1]
        else:
            err_intro.append(b)
    for r in err_rows:
        words = strip_md(r[0]).strip('"')
        m = doc.add('error', g, words, [], line=err_line, name=words)
        m['_err'] = r
        doc.error_words[words] = m['id']
    if not err_rows:
        problems.append('the Errors chapter has no table whose first column is "Words"')

    # first pass
    for m in doc.members:
        if m['kind'] != 'error':
            build_member(doc, m)
    # constants and handlers named inside an entry are names of that entry, where unique
    extra = defaultdict(list)
    for m in doc.members:
        for nm in m.get('_const_names', []):
            extra[nm].append(m)
    for nm, ms in extra.items():
        if len(ms) == 1 and nm not in doc.names:
            doc.names[nm].append(ms[0])

    # second pass
    for m in doc.members:
        if m['kind'] == 'error':
            r = m.pop('_err')
            ctx = Ctx(doc, m, 'service')
            m['brief'] = strip_md(r[1])
            m['briefHtml'] = inline(doc, r[1], ctx.but(nolink=True))
            m['body'] = '<p>%s</p>' % inline(doc, r[1], ctx)
            m['saidBy'] = inline(doc, r[2], ctx) if len(r) > 2 else ''
            m['saidByIds'] = expand_names(doc, r[2], ctx, ('action',)) if len(r) > 2 else []
            m['extra'] = {'Said by': m['saidBy']}
            m.pop('lines', None)
        else:
            finish_member(doc, m)

    # what is declared and has no entry in the document
    if doc.declared is not None:
        whole = open(path, encoding='utf-8').read()
        every = set(code_spans(whole))
        rows_of_tables = set(t['row'] for t in doc.declared['table'].values())
        for sec, entries in doc.declared.items():
            for name in entries:
                if (sec, name) in doc.declared_used:
                    continue
                if sec in ('type', 'plugin-type', 'query-type'):
                    if name in rows_of_tables or name.startswith('table.') or any((s2, name) in doc.declared_used for s2 in ('type', 'plugin-type', 'query-type')):
                        continue
                    notes.append('declared type `%s` has no entry of its own in the document%s'
                                 % (name, ' (it is named in the text)' if name in every else ''))
                elif name in every or any(c.startswith(name + '(') for c in every):
                    notes.append('declared %s `%s` has no entry of its own (it is named in the text)' % (KIND_WORD.get(sec, sec), name))
                else:
                    mismatches.append(('no entry', sec + ' ' + name, 'declared %s `%s` is not in the document' % (KIND_WORD.get(sec, sec), name)))

    # emits: inherit ("the events of `createWith`"), then the reverse
    for _ in range(3):
        for m in doc.members:
            for t in m.get('_emits_inherit', []):
                for e in t.get('emits', []):
                    if e not in m['emits']:
                        m['emits'].append(e)
    for m in doc.members:
        m.pop('_emits_inherit', None)
    for m in doc.members:
        for e in m.get('emits', []):
            t = doc.by_id.get(e)
            if t is None:
                problems.append('%s emits %s, which is no member' % (m['id'], e))
                continue
            t.setdefault('emittedBy', [])
            if m['id'] not in t['emittedBy']:
                t['emittedBy'].append(m['id'])
    # refusals: which entries say each error
    for m in doc.members:
        for e in m.get('refusedErrors', []):
            doc.by_id[e].setdefault('refusedIn', []).append(m['id'])

    # columns of the summary tables, from the tables of the introductions
    def harvest(lines, kinds, domain):
        for b in parse_blocks(lines):
            if b[0] != 'table':
                continue
            head, body = table_parts(b[1])
            heads = [strip_md(h) for h in head]
            col = 1 if heads[0] == 'No.' and len(heads) > 1 else 0
            for r in body:
                targets = []
                for code in code_spans(r[col]) if col < len(r) else []:
                    for t in doc.names.get(code, []):
                        if t['kind'] in kinds and t['domain'] == domain:
                            targets.append(t)
                for t in targets:
                    ctx = Ctx(doc, t, t['domain'])
                    for j, h in enumerate(heads):
                        if j != col and j < len(r) and r[j] and h not in ('In one line', 'A row is', 'Means'):
                            t.setdefault('extra', {}).setdefault(h, inline(doc, r[j], ctx))
                    if 'Also kept as' in heads and r[heads.index('Also kept as')]:
                        for code in code_spans(r[heads.index('Also kept as')]):
                            hs = [x for x in doc.names.get(code, []) if x['kind'] == 'history-event']
                            if hs:
                                t['keptAs'] = hs[0]['id']
                                hs[0].setdefault('keptFrom', []).append(t['id'])

    G = doc.groups
    harvest(G['actions']['intro_lines'], ('action',), 'service')
    harvest(G['ui-events']['intro_lines'], ('ui-event',), 'service')
    harvest(G['tables']['intro_lines'], ('table',), 'service')
    harvest(G['plugin-events']['intro_lines'], ('plugin-event',), 'plugin')
    harvest(getattr(doc, 'methods_table', []), ('plugin-method',), 'plugin')
    # a table's number, database and primary key, as the document's own table of tables gives them
    for m in doc.members:
        dcl = m.get('declared')
        if not dcl:
            continue
        ex = {k: re.sub(r'<[^>]+>', '', v) for k, v in m.get('extra', {}).items()}
        if ex.get('No.') and ex['No.'].strip() != str(dcl['number']):
            mismatch(m, 'table', 'the document gives table number %s, declared %s' % (ex['No.'].strip(), dcl['number']))
        if ex.get('Database') and norm_name(ex['Database']) != norm_name(dcl['database']):
            mismatch(m, 'table', 'the document gives database `%s`, declared `%s`' % (ex['Database'], dcl['database']))
        key = ex.get('Key', '')
        if key and 'see entry' not in key:
            said = [] if 'none' in key else re.findall(r'[A-Za-z_]\w*', key)
            if [norm_name(x) for x in said] != [norm_name(x) for x in (dcl['keys'][0] if dcl['keys'] else [])]:
                mismatch(m, 'table', 'the document gives the key (%s), declared primary key (%s)'
                         % (', '.join(said), ', '.join(dcl['keys'][0] if dcl['keys'] else [])))

    # a history event is emitted by whatever emits the UI event it is kept from
    for m in doc.members:
        if m['kind'] == 'history-event':
            for ui in m.get('keptFrom', []):
                for a in doc.by_id[ui].get('emittedBy', []):
                    m.setdefault('emittedBy', [])
                    if a not in m['emittedBy']:
                        m['emittedBy'].append(a)
    for m in doc.members:
        if 'emittedByStated' in m:
            stated, built = set(m['emittedByStated']), set(m.get('emittedBy', []))
            if stated - built:
                m['emittedByStatedOnly'] = sorted(stated - built)
                notes.append('%s: "Emitted by" names %s, whose "Emits" does not list it'
                             % (m['id'], ', '.join(sorted(stated - built))))
            if built - stated:
                notes.append('%s: emitted by %s per their "Emits", not named under its "Emitted by"'
                             % (m['id'], ', '.join(sorted(built - stated))))
            m.pop('emittedByStated')

    # introductions
    def render_intro(lines, domain):
        return render_blocks(doc, parse_blocks(lines), Ctx(doc, None, domain), name_cols=())

    groups_out = []
    for gid, g in doc.groups.items():
        if not g['members'] and not g['intro_lines']:
            continue
        intro = render_intro(g['intro_lines'], g['domain']) if g['intro_lines'] else ''
        groups_out.append(dict(id=g['id'], tab=g['tab'], title=g['title'], intro=intro, cols=g['cols'],
                               open=g['open'], members=g['members']))
    # the plugin's types are in "Build a view"; the first of their groups carries the chapter's words
    pt = [g for g in groups_out if g['id'].startswith('group-plugin-types-')]
    if pt and getattr(doc, 'plugin_types_intro', None):
        pt[0]['intro'] = render_intro(doc.plugin_types_intro, 'plugin') + pt[0]['intro']
    # errors: the words around the table
    eg = [g for g in groups_out if g['id'] == 'group-errors'][0]
    eg['intro'] = render_blocks(doc, [b for b in err_intro if not (b[0] == 'p' and b[1].startswith('Source:'))],
                                Ctx(doc, None, 'service'))

    tabs = []
    for tid, ttitle in TABS:
        intro = []
        for name, lines, domain in doc.tab_intro.get(tid, []):
            h = render_intro(lines, domain)
            if h:
                intro.append(dict(title=name, html=h))
        tabs.append(dict(id=tid, title=ttitle, intro=intro, groups=[g['id'] for g in groups_out if g['tab'] == tid]))

    # the header
    head_blocks = parse_blocks(svc['lines'])
    description = strip_md(head_blocks[0][1]) if head_blocks and head_blocks[0][0] == 'p' else ''
    hctx = Ctx(doc, None, 'doc')
    service = dict(
        name=doc.service_name, title=title, description=description,
        preface=render_blocks(doc, head_blocks[1:], hctx),
        overview=render_blocks(doc, parse_blocks(svc.get('overview', [])), hctx),
        publicIntro=render_blocks(doc, parse_blocks(svc.get('public_intro', [])), hctx),
        document=os.path.relpath(path, os.path.join(HERE, '../../..')) if path.startswith(os.path.normpath(os.path.join(HERE, '../../..'))) else os.path.basename(path),
    )

    members = []
    for m in doc.members:
        for k in ('lines', 'line', 'cls', 'domain_ctx', 'row'):
            m.pop(k, None)
        members.append(m)
    counts = Counter(m['kind'] for m in members)
    model = dict(service=service, tabs=tabs, groups=groups_out, members=members,
                 anchors=doc.anchors, counts=dict(sorted(counts.items())))
    if doc.declared is not None:
        model['declaredFrom'] = [re.sub(r'^.*/(?=[^/]*: )', '', r) for r in doc.declared_read]
        model['mismatches'] = [dict(kind=k, where=w, text=t) for k, w, t in mismatches]
        model['declaredTextOnly'] = len(text_only)

    # every link in the model must have a target
    ids = set(doc.by_id) | set(g['id'] for g in groups_out) | set('tab-' + t for t, _ in TABS)
    blob = json.dumps(model)
    for href in set(re.findall(r'href=\\"#([^"\\]+)\\"', blob)):
        if href not in ids:
            problems.append('a link points at #%s, which is no member, group or tab' % href)
    for m in members:
        for key in ('emits', 'emittedBy', 'seeAlso', 'writers', 'refusedIn', 'saidByIds', 'keptFrom'):
            for i in m.get(key, []):
                if i not in ids:
                    problems.append('%s.%s names %s, which does not exist' % (m['id'], key, i))
    for slug, target in doc.anchors.items():
        if target not in ids:
            problems.append('heading anchor #%s maps to %s, which does not exist' % (slug, target))
    return doc, model


def schemas(doc, model, path, package, opts):
    """The interface as GraphQL schema documents (sdl.py, client_sdl.py), linted; and, in the
    model, what the page draws of them. -> (exit code, {file name: text})"""
    import sdl
    import client_sdl
    import lint_schema
    import gql
    account = model['service']['name']
    root = os.path.normpath(os.path.join(os.path.dirname(path), '..'))
    files = ['service/src/lib.rs', 'service/src/tables.rs', 'core/src/lib.rs', 'core/src/events.rs',
             'query-service/src/lib.rs', 'query-service/src/types.rs', client_sdl.API] + client_sdl.SHARED + \
            [v[1] for v in sdl.DECLARED_SCALARS.values()] + [sdl.PSIO_CONNECTION]
    src = sdl.Sources(root, files, model)
    built = [sdl.chain_schema(src, doc.declared, package, account, model)]
    origin_path = opts.get('--origin', os.path.join(HERE, 'client_origin.json'))
    origin = None
    if doc.declared['plugin-method'] and os.path.exists(origin_path):
        origin = client_sdl.load_origin(origin_path)
        built.append(client_sdl.client_schema(src, doc.declared, account, origin))
    elif doc.declared['plugin-method']:
        notes.append('the client plugin has no schema document: %s is not there' % origin_path)

    def render(text, brief, ctx):
        text = re.sub(r'\[`?([^\]`]+)`?\]\((?:crate|std|super|self)::[^)]*\)', r'`\1`', text)   # rustdoc's own links
        if brief:
            return inline(doc, text, ctx.but(errors=False))
        return render_blocks(doc, parse_blocks(text.split('\n')), ctx, name_cols=())

    out, failed = {}, False
    model['schemas'] = []
    for S in built:
        text = S.text()
        invalid = gql.check(gql.parse(text))
        faults = lint_schema.lint(gql.parse(text))
        out[S.name] = text
        c = S.counts()
        by = Counter(p for _, _, p, _ in S.prov)
        print('%s: %s' % (S.name, ', '.join('%d %s' % (v, k) for k, v in c.items())))
        print('  descriptions: %d from the source comments, %d from the document, %d the generator\'s own, %d missing'
              % (by['source'], by['document'], by['generator'], by['missing']))
        listed = [(e, w, p, at) for e, w, p, at in S.prov if p in ('document', 'missing')]
        if listed:
            print('  not from a source comment (%d): a comment to write or to put in a form that can be taken' % len(listed))
            for e, w, p, at in listed:
                print('    - [%s] %s %s' % (p, w, e))
        for n in S.notes:
            print('  note: %s' % n)
        for n in getattr(S, 'unclassified', []):
            print('  not classified as read or write (written under Mutation): %s' % n)
        if getattr(S, 'not_established', None):
            print('  source of the value not established (%d): %s' % (len(S.not_established), ', '.join(S.not_established)))
        stream = sys.stdout if opts.get('--allow-undescribed') else sys.stderr
        for p in invalid:
            stream.write('%s: not a valid schema: %s\n' % (S.name, p))
        for line, element, fault in faults:
            stream.write('%s:%d: %s %s\n' % (S.name, line, element, fault))
        if invalid or (faults and not opts.get('--allow-undescribed')):
            failed = True
        print('  lint: %s' % ('%d fault(s)' % len(faults) if faults else 'every element is described'))
        ctx = Ctx(doc, None, 'plugin' if S is not built[0] else 'service')
        page = sdl.page_schema(S, text, lambda t, brief: render(t, brief, ctx), lambda i: i in doc.by_id)
        page['counts'] = dict(c)
        page['descriptions'] = dict(by)
        model['schemas'].append(page)
    if origin is not None:
        model['supplied'] = client_sdl.supplied(built[-1], origin)
        model['contacts'] = origin.get('contacts', '')
    if failed:
        sys.stderr.write('md_to_model: the schema documents have faults (listed above); nothing written. '
                         '--allow-undescribed writes them all the same\n')
        return 1, {}
    return 0, out


DEFAULT_PACKAGE = os.environ.get('TOKENS_PSI', os.path.expanduser(
    '~/agents/app/boot-store-listings/build/share/psibase/packages/Tokens.psi'))
DEFAULT_LISTING = os.environ.get('TOKENS_LISTING', os.path.expanduser(
    '~/agents/app/notes/tokens-live/schema-docs/tokens.md'))


def main(argv):
    """md_to_model.py [document.md] [--out DIR] [--package Tokens.psi] [--listing schema-docs.md]
    [--allow-mismatch]   write the model although the document and the declared schema disagree
    [--no-schema]        do not join the declared types (no Type column from the build)
    [--no-graphql]       do not write the interface as GraphQL schema documents
    [--allow-undescribed]  write the schema documents although lint_schema.py finds faults in them
    [--origin FILE]      where the client plugin's fields come from (default: client_origin.json beside this file)"""
    opts = {}
    args = []
    it = iter(argv[1:])
    for a in it:
        if a in ('--out', '--package', '--listing', '--origin'):
            opts[a] = next(it)
        elif a.startswith('--'):
            opts[a] = True
        else:
            args.append(a)
    out = opts.get('--out', HERE)
    path = os.path.abspath(args[0]) if args else DEFAULT_MD
    package = None if opts.get('--no-schema') else opts.get('--package', DEFAULT_PACKAGE)
    listing = opts.get('--listing', DEFAULT_LISTING)
    if package and not os.path.exists(package):
        sys.stderr.write('md_to_model: the built package %s is not there (give --package, or --no-schema)\n' % package)
        return 1
    if package and not os.path.exists(listing):
        sys.stderr.write('md_to_model: the schema listing %s is not there (give --listing)\n' % listing)
        return 1
    doc, model = build(path, package, listing)
    if mismatches:
        by = Counter(k for k, _, _ in mismatches)
        stream = sys.stdout if opts.get('--allow-mismatch') else sys.stderr
        stream.write('the document against the declared schema: %d disagreement(s) (%s)\n'
                     % (len(mismatches), ', '.join('%s: %d' % kv for kv in sorted(by.items()))))
        for k, w, t in mismatches:
            stream.write('  - [%s] %s: %s\n' % (k, w, t))
        if not opts.get('--allow-mismatch'):
            problems.append('%d disagreement(s) between the document and the declared schema (listed above); '
                            '--allow-mismatch writes the model all the same' % len(mismatches))
    if text_only:
        print('declared fields named only in an entry\'s text, with no row of their own (%d), not fatal:' % len(text_only))
        for w, t in text_only:
            print('  - %s: %s' % (w, t))
    if problems:
        sys.stderr.write('md_to_model: %d problem(s) in %s; nothing written\n' % (len(problems), path))
        for p in problems:
            sys.stderr.write('  - %s\n' % p)
        return 1
    name = model['service']['name']
    os.makedirs(out, exist_ok=True)
    schema_files = {}
    if package and not opts.get('--no-graphql'):
        code, schema_files = schemas(doc, model, path, package, opts)
        if code:
            return code
    for fname, text in schema_files.items():
        with open(os.path.join(out, fname), 'w', encoding='utf-8') as f:
            f.write(text)
    text = json.dumps(model, ensure_ascii=False, separators=(',', ':'))
    with open(os.path.join(out, name + '.docs.json'), 'w', encoding='utf-8') as f:
        f.write(text + '\n')
    with open(os.path.join(out, name + '.docs.js'), 'w', encoding='utf-8') as f:
        f.write('// Generated by md_to_model.py from %s. Do not edit.\n' % model['service']['document'])
        f.write('window.SERVICE_DOCS = %s;\n' % text.replace('</', '<\\/'))
    print('%s: %d members' % (name, len(model['members'])))
    for k, v in model['counts'].items():
        print('  %-14s %d' % (k, v))
    links = len(re.findall(r'<a class=\\"ref', json.dumps(model)))
    print('  links to members: %d' % links)
    if weak:
        print('descriptions that only repeat the name (%d), to be rewritten in the document:' % len(weak))
        for mid, nm, meaning in weak:
            print('  - %s: `%s` | %s' % (mid, nm, meaning))
    if notes:
        print('notes (%d), not fatal:' % len(notes))
        for nt in notes:
            print('  - %s' % nt)
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

"""The client plugin's interface written as a GraphQL schema document.

    <service>.client.schema.graphql
        type Query          every declared plugin method that only reads
        type Mutation       every method that gives a command, changes a setting
                            or the plugin's stored state, or asks the person
        type Subscription   the events the plugin sends its views

Shapes come from the plugin's own declared schema (declared.py: section
"6. Client plugin" of the generated listing). Descriptions come from the doc
comments of the interface crate (client-plugin/api/src/lib.rs), then from the
document's entry.

Two things no schema declares are read from client_origin.json, which was
established by reading the plugin's code and names the file and line for each
statement (it is data to be reviewed, not generated: a field the code fills
differently tomorrow is wrong here until the file is corrected):

  * whether a method reads or writes (so: Query or Mutation);
  * for every field of every result type, where its value comes from: the
    chain's value, derived by the plugin (and from what), resolved from
    another app's client plugin (which app and method), or the plugin's own
    state on the device.
"""
import json
import os
import re
from collections import OrderedDict

import gql
import rustdoc
from sdl import Schema, Sources, arg_docs, strip_arg_blocks, sentence, one_line, html_md, where, quoted_words

API = 'client-plugin/api/src/lib.rs'
# the types every client plugin shares: pages and the landing page's card
SHARED = ['../../../rust/psibase_client_plugin/src/page.rs', '../../../rust/psibase_client_plugin/src/card.rs']
AS_OTHER = re.compile(r'(?:.*[,:] )?as (?:in )?`(\w+)`(?:, or .*)?\.?', re.S)

NOTE = '''This is the client plugin's interface written in schema form. Today a view calls these as methods; one method, `pql`, answers compiled queries and mirrors the query service's schema exactly. The plugin's own query schema, with these derived fields queryable, is planned.

`Query` is every method that only reads, `Mutation` every method that gives a command, changes a setting or the plugin's own stored state, or asks something of the person, and `Subscription` the events the plugin sends its views. Each declared method is here exactly once.

Names are as the plugin declares them (`held_for_me`, not `heldForMe`).

Every field of a result type says where its value comes from, in the line `Source:` at the end of its description and in the directive `@source`: `chain` (the chain's value as stored, or as the query service or an event of the service gives it), `derived` (calculated by the plugin, from what the line says), `resolved from <app>.<method>` (asked of another app's client plugin), or `device` (the plugin's own state on this device, or an echo of what the caller gave). This was established by reading the code that fills the field; the directive names the file and line.

The line `May call:` and the directive `@caller` say who may call a method today, as the code enforces it.'''

DIRECTIVES = [
    ('directive @caller(may: String!) on FIELD_DEFINITION',
     'Who may call the method today, as the code enforces it. The same words as the line `May call:` of the description.'),
    ('directive @source(kind: String!, from: String, app: String, method: String, where: String) on FIELD_DEFINITION',
     'Where the value of a field comes from. `kind` is `chain`, `derived`, `resolved`, `device` or `not established`; `from` says from what; '
     '`app` and `method` name the other app\'s client plugin and the method called, for `resolved`; `where` is the file and line of the code '
     'that fills the field, under `packages/user/Tokens/`.'),
    ('directive @refuses(words: [String!]!) on FIELD_DEFINITION',
     'The exact words of each refusal the entry of the method lists.'),
    ('directive @wire(type: String!) on SCALAR',
     'What a scalar is in the packed (PSSZ) form the plugin reads and writes: `u8`, `u32`, `bytes`, and so on.'),
]

PLAIN = OrderedDict([
    ('U8', ('u8', 'A whole number from 0 to 255: one unsigned byte.')),
    ('U32', ('u32', 'A whole number from 0 to 4,294,967,295: an unsigned 32-bit integer.')),
    ('U64', ('u64', 'A whole number from 0 to 2^64 - 1: an unsigned 64-bit integer.')),
    ('Bytes', ('bytes', 'A run of bytes of any length.')),
    ('Void', ('nothing', 'No result. The method returns nothing; that it was not refused is its answer. An event of this type carries nothing.')),
])
WIRE = {'u8': 'U8', 'u32': 'U32', 'u64': 'U64', 'bool': 'Boolean', 'text': 'String', 'bytes (list of u8)': 'Bytes', 'bytes': 'Bytes'}
KIND_WORD = {'stored': 'chain', 'derived': 'derived', 'resolved': 'resolved', 'local': 'device', 'not established': 'not established'}
# the envelope of a page: made by the plugin for the page asked, the same for every list
PAGING = {'Connection', 'Edge', 'PageInfo'}


def pascal(snake):
    return ''.join(p[:1].upper() + p[1:] for p in snake.split('_'))


def client_schema(src, declared, account, origin):
    S = Schema(account + '.client.schema.graphql', 'Client plugin', NOTE)
    S.directives = list(DIRECTIVES)
    S.unclassified, S.not_established, S.resolved = [], [], []
    methods, types, events = declared['plugin-method'], declared['plugin-type'], declared['plugin-event']
    api = dict(src.items.get(API, {}))
    shared = {}
    for f in SHARED:
        shared.update(src.items.get(f, {}))
    used = dict(scalars=set(), outputs=[], inputs=[], connections=[])

    def ref(wire, position):
        opt = wire.startswith('optional ')
        if opt:
            wire = wire[len('optional '):]
        if wire.startswith('list of '):
            t = '[%s]' % ref(wire[len('list of '):], position)
        else:
            conn = re.fullmatch(r'Connection<(\w+)>', wire)
            if conn:
                if conn[1] not in used['connections']:
                    used['connections'].append(conn[1])
                ref(conn[1], 'output')
                t = conn[1] + 'Connection'
            elif wire in WIRE:
                t = WIRE[wire]
                used['scalars'].add(t)
            elif wire in types:
                key = 'inputs' if position == 'input' else 'outputs'
                if wire not in used[key]:
                    used[key].append(wire)
                t = wire + 'Input' if position == 'input' else wire
            else:
                raise ValueError('the plugin type %r is not declared' % wire)
        return t if opt else t + '!'

    def who_of(name, m):
        text = one_line(html_md(Sources.section(m, 'who')))
        if not text:
            text = (origin['methods'].get(name) or {}).get('caller', '')
        return sentence(text) if text else ''

    q = S.add(kind='type', name='Query', fields=[],
              desc=S.said('Query', 'type', 'The plugin\'s methods that only read: they answer from the plugin\'s tables, from the node, or by calculation, '
                          'send no transaction, change nothing the plugin stores and ask nothing of the person.', 'generator'))
    mu = S.add(kind='type', name='Mutation', fields=[],
               desc=S.said('Mutation', 'type', 'The plugin\'s methods that give a command, change a setting or the plugin\'s own stored state, or ask '
                           'something of the person. Most build one transaction and hand it to the host to sign and send.', 'generator'))
    # what each method's comment (else its entry) says of each argument; then "as `accept`" is that method's words
    said = {}
    for name, decl in methods.items():
        it = api.get('Api::' + name)
        m = src.member('plugin-method', 'plugin', name)
        names = [n for n, _ in decl['fields']]
        from_src = arg_docs(it.doc, names) if it and it.doc else {}
        said[name] = {}
        for n in names:
            if n in from_src and re.match(r'^[\w`"(]', from_src[n]):
                said[name][n] = (from_src[n], 'source')
            else:
                text = Sources.row(m, n)
                said[name][n] = (text if re.match(r'^[\w`"(]', text) else '', 'document')
    for name, decl in methods.items():
        it = api.get('Api::' + name)
        whole = re.search(r'Arguments(?: are)?:? as `(\w+)`', it.doc if it and it.doc else '')
        for n in list(said[name]):
            text, prov = said[name][n]
            seen = {name}
            while True:
                am = AS_OTHER.fullmatch(text.strip()) if text else whole
                other = am[1] if am else None
                if not other or other in seen or n not in said.get(other, {}) or not said[other][n][0]:
                    break
                seen.add(other)
                text, prov = said[other][n][0], (prov if text else said[other][n][1])
            if text and AS_OTHER.fullmatch(text.strip()):
                text = ''
            said[name][n] = (text, prov)
    for name, decl in methods.items():
        it = api.get('Api::' + name)
        m = src.member('plugin-method', 'plugin', name)
        cls = (origin['methods'].get(name) or {}).get('class')
        if cls not in ('read', 'write'):
            S.unclassified.append(name)
            cls = 'write'
        names = [n for n, _ in decl['fields']]
        args = []
        root = 'Query' if cls == 'read' else 'Mutation'
        for n, wire in decl['fields']:
            el = '%s.%s(%s:)' % (root, name, n)
            text, prov = said[name][n]
            desc = S.said(el, 'argument', sentence(text), prov, where(it) if prov == 'source' else (m['id'] if m else ''))
            args.append(dict(name=n, type=ref(wire, 'input'), desc=desc))
        result = ref(decl['result'], 'output') if decl['result'] else 'Void'
        used['scalars'].add(gql.base(result))
        body = strip_arg_blocks(it.doc, names) if it and it.doc else ''
        desc = S.said('%s.%s' % (root, name), 'field', body, 'source', where(it))
        if not desc and m:
            desc = S.said('%s.%s' % (root, name), 'field', html_md(m.get('briefHtml', '')), 'document', m['id'])
        who = who_of(name, m)
        refused = quoted_words(html_md(Sources.section(m, 'refused')))
        trailers = (['May call: ' + who] if who else []) + (['Refused when: ' + ', '.join('"%s"' % w for w in refused)] if refused else [])
        dirs = ([gql.directive('caller', may=who)] if who else []) + ([gql.directive('refuses', words=refused)] if refused else [])
        (q if cls == 'read' else mu)['fields'].append(dict(
            name=name, args=args, type=result, directives=dirs,
            desc=(desc + '\n\n' + '\n'.join(trailers)) if desc and trailers else desc))
        if m:
            S.links['%s.%s' % (root, name)] = m['id']

    su = S.add(kind='type', name='Subscription', fields=[],
               desc=S.said('Subscription', 'type', 'The events the plugin sends its views (the interface `%s.events`): what a view listens to in order '
                           'to stay current without asking again.' % account, 'generator'))
    event_types = []
    for name, decl in events.items():
        it = api.get('events::Api::' + name)
        m = src.member('plugin-event', 'plugin', name)
        tname = pascal(name) + 'Event'
        names = [n for n, _ in decl['fields']]
        from_src = arg_docs(it.doc, names) if it and it.doc else {}
        # an event's comment describes its fields in passing: "(`balance`: the line as it is now)"
        if it and it.doc:
            for n in names:
                pm = re.search(r'\(`%s`: ([^)]+)\)' % re.escape(n), re.sub(r'\s+', ' ', it.doc))
                if pm and n not in from_src:
                    from_src[n] = pm[1]
        fields = []
        for n, wire in decl['fields']:
            el = '%s.%s' % (tname, n)
            if n in from_src:
                desc = S.said(el, 'field', sentence(from_src[n]), 'source', where(it))
            else:
                desc = S.said(el, 'field', sentence(Sources.row(m, n)), 'document', m['id'] if m else '')
            fields.append(dict(name=n, args=[], type=ref(wire, 'output'), desc=desc))
        desc = S.said('Subscription.' + name, 'field', one_line(it.doc) if it and it.doc else '', 'source', where(it))
        if not desc and m:
            desc = S.said('Subscription.' + name, 'field', html_md(m.get('briefHtml', '')), 'document', m['id'])
        su['fields'].append(dict(name=name, args=[], type=(tname + '!') if fields else 'Void', desc=desc))
        if not fields:
            used['scalars'].add('Void')
        else:
            event_types.append(dict(kind='type', name=tname, fields=fields,
                                    desc=S.said(tname, 'type', 'What the plugin event `%s` carries.' % name, 'generator')))
            if m:
                S.links[tname] = m['id']
        if m:
            S.links['Subscription.' + name] = m['id']

    def type_doc(name, gname, what):
        it = api.get(name) or shared.get(name)
        m = src.member('type', 'plugin', name)
        if it and it.doc and it.kind == 'struct':
            return S.said(gname, what, it.doc, 'source', where(it)), m
        text = html_md(m.get('briefHtml', '')) if m else ''
        return S.said(gname, what, sentence(text), 'document', m['id'] if m else ''), m

    def object_def(name, as_input):
        gname = name + 'Input' if as_input else name
        desc, m = type_doc(name, gname, 'input' if as_input else 'type')
        fields = []
        org = origin['types'].get(name) or {}
        for fname, wire in types[name]['fields']:
            fit = api.get('%s::%s' % (name, fname)) or shared.get('%s::%s' % (name, fname))
            if fit is not None and fit.kind != 'field':
                fit = None
            el = '%s.%s' % (gname, fname)
            what = 'input field' if as_input else 'field'
            if fit and fit.doc:
                fdesc = S.said(el, what, sentence(fit.doc), 'source', where(fit))
            else:
                fdesc = S.said(el, what, sentence(Sources.row(m, fname)), 'document', m['id'] if m else '')
            f = dict(name=fname, args=[], type=ref(wire, 'input' if as_input else 'output'), desc=fdesc)
            if not as_input and name not in PAGING:
                o = org.get(fname) or {'origin': 'not established'}
                kind = KIND_WORD.get(o.get('origin'), 'not established')
                said = one_line(o.get('from', ''))
                if kind == 'resolved':
                    line = 'Source: resolved from %s.%s. %s' % (o.get('app', '?'), o.get('method', '?'), said)
                    S.resolved.append((o.get('app'), o.get('method'), el, o.get('where', '')))
                elif kind == 'not established':
                    line = 'Source: not established'
                    S.not_established.append(el)
                else:
                    line = 'Source: %s. %s' % (kind, said)
                args = OrderedDict(kind=kind)
                if said:
                    args['from'] = said
                if kind == 'resolved':
                    args['app'], args['method'] = o.get('app', ''), o.get('method', '')
                if o.get('where'):
                    args['where'] = o['where']
                f['directives'] = [gql.directive('source', **args)]
                if fdesc:
                    f['desc'] = fdesc + '\n\n' + line.strip()
            fields.append(f)
        S.add(kind='input' if as_input else 'type', name=gname, fields=fields, desc=desc)
        if m:
            S.links[gname] = m['id']

    done = set()
    while True:
        todo = [(n, False) for n in used['outputs'] if (n, False) not in done] + [(n, True) for n in used['inputs'] if (n, True) not in done]
        if not todo:
            break
        for n, as_input in todo:
            done.add((n, as_input))
            object_def(n, as_input)

    def shared_field(struct, fname, el, m):
        snake = re.sub(r'(?<=[a-z0-9])(?=[A-Z])', '_', fname).lower()
        fit = shared.get('%s::%s' % (struct, snake))
        if fit and fit.doc:
            return S.said(el, 'field', sentence(fit.doc), 'source', where(fit))
        return S.said(el, 'field', sentence(Sources.row(m, fname)), 'document', m['id'] if m else '')

    # ---- the pages: one Connection and one Edge for each type listed
    cm = src.member('type', 'plugin', 'Connection<T>') or src.member('type', 'plugin', 'Connection')
    pi = src.member('type', 'plugin', 'PageInfo')
    for t in used['connections']:
        rows = {'edges': ('[%sEdge!]!' % t), 'pageInfo': 'PageInfo!', 'block': 'U32!'}
        fields = []
        for fname, _ in types['Connection']['fields']:
            el = '%sConnection.%s' % (t, fname)
            fields.append(dict(name=fname, args=[], type=rows[fname], desc=shared_field('Connection', fname, el, cm)))
        S.add(kind='type', name=t + 'Connection', fields=fields,
              desc=S.said(t + 'Connection', 'type', 'One page of a list of `%s`: its entries with their cursors, whether there is more, and the block the page is of.' % t, 'generator'))
        fields = []
        for fname, _ in types['Edge']['fields']:
            el = '%sEdge.%s' % (t, fname)
            fields.append(dict(name=fname, args=[], type=(t + '!') if fname == 'node' else 'String!',
                               desc=shared_field('Edge', fname, el, cm)))
        S.add(kind='type', name=t + 'Edge', fields=fields,
              desc=S.said(t + 'Edge', 'type', 'One entry of a page of `%s`, with the cursor that names its place in the list.' % t, 'generator'))
        if cm:
            S.links[t + 'Connection'] = S.links[t + 'Edge'] = cm['id']
    if used['connections']:
        used['scalars'].add('U32')
        fields = []
        for fname, wire in types['PageInfo']['fields']:
            fields.append(dict(name=fname, args=[], type=ref(wire, 'output'), desc=shared_field('PageInfo', fname, 'PageInfo.' + fname, pi)))
        pit = shared.get('PageInfo')
        S.add(kind='type', name='PageInfo', fields=fields,
              desc=S.said('PageInfo', 'type', pit.doc, 'source', where(pit)) if pit and pit.doc else
              S.said('PageInfo', 'type', sentence(html_md(pi.get('briefHtml', ''))) if pi else '', 'document', pi['id'] if pi else ''))
        if pi:
            S.links['PageInfo'] = pi['id']
    S.defs += event_types
    for name in PLAIN:
        if name in used['scalars']:
            wire, desc = PLAIN[name]
            S.add(kind='scalar', name=name, directives=[gql.directive('wire', type=wire)], desc=S.said(name, 'scalar', desc, 'generator'))
    return S


def load_origin(path):
    with open(path, encoding='utf-8') as f:
        return json.load(f)


def supplied(S, origin):
    """What each other app's plugin supplies: for the Dependencies tab."""
    rows = OrderedDict()
    for c in origin.get('calls') or []:
        key = (c['app'], c['method'])
        r = rows.setdefault(key, dict(app=c['app'], method=c['method'], where=[], why=[], fields=[]))
        if c.get('where') and c['where'] not in r['where']:
            r['where'].append(c['where'])
        if c.get('why') and c['why'] not in r['why']:
            r['why'].append(c['why'])
    for app, method, el, at in S.resolved:
        r = rows.setdefault((app, method), dict(app=app, method=method, where=[at], why=[], fields=[]))
        r['fields'].append(el)
    return list(rows.values())

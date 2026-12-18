#!/usr/bin/env python3
"""Test of the generated schema documents, the SDL reader and the lint.

    python3 tools/schema-docs/page/test_sdl.py [--dir <dir with the .graphql files>]
        [--package Tokens.psi] [--listing schema-docs.md]

What each check can catch is said beside it. The shapes are compared with the
built package's own files (service/<account>.json, 1.query.graphql) and with
the generated listing's client plugin section: not with what the generator
remembers of them. Standard library only; run without -I.
"""
import os
import re
import subprocess
import sys
import tempfile
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import declared   # noqa: E402
import gql        # noqa: E402
import lint_schema  # noqa: E402

failed = 0


def check(name, ok, detail=''):
    global failed
    if ok:
        print('ok   ' + name)
    else:
        failed += 1
        print('FAIL ' + name + ('\n     ' + str(detail)[:1500] if detail else ''))


def refuses(text):
    try:
        defs = gql.parse(text)
    except gql.SdlError as e:
        return str(e)
    bad = gql.check(defs)
    return '; '.join(bad) if bad else None


def main(argv):
    opts = dict(zip(argv[1::2], argv[2::2]))
    d = opts.get('--dir', HERE)
    package = opts.get('--package', os.environ.get('TOKENS_PSI', os.path.expanduser(
        '~/agents/app/boot-store-listings/build/share/psibase/packages/Tokens.psi')))
    listing = opts.get('--listing', os.environ.get('TOKENS_LISTING', os.path.expanduser(
        '~/agents/app/notes/tokens-live/schema-docs/tokens.md')))
    account = 'tokens'
    core = os.path.normpath(os.path.join(HERE, '../../../packages/user/Tokens/core/src'))

    # ---- the reader is strict: each of these is refused, a well-formed one is not
    ok_doc = '"A." schema { query: Query }\n"Q." type Query { "f." f("a." a: In): T }\n"I." input In { "x." x: Int }\n"T." type T { "y." y: S! }\n"S." scalar S'
    check('reader: a well-formed document is accepted', refuses(ok_doc) is None, refuses(ok_doc))
    for what, text in [
        ('an unterminated block', 'type Query { f: Int'),
        ('a type that is not defined', 'type Query { f: Missing }'),
        ('an input type answered by a field', 'type Query { f: In } input In { x: Int }'),
        ('an object type taken as an argument', 'type Query { f(a: T): Int } type T { y: Int }'),
        ('a directive that is not defined', 'type Query { f: Int @nope }'),
        ('a directive on a place it does not allow', 'directive @d on SCALAR\ntype Query { f: Int @d }'),
        ('a directive without its required argument', 'directive @d(x: String!) on FIELD_DEFINITION\ntype Query { f: Int @d }'),
        ('a name defined twice', 'type Query { f: Int } type Query { g: Int }'),
        ('an argument given twice', 'type Query { f(a: Int, a: Int): Int }'),
        ('a query in a schema document', 'type Query { f: Int } query { f }'),
        ('an unbalanced list type', 'type Query { f: [Int }'),
        ('a string that is never closed', 'type Query { "abc f: Int }'),
        ('no query root', 'type Mutation { f: Int }'),
    ]:
        check('reader: refuses ' + what, refuses(text) is not None)
    check('reader: a block string loses its common indent and keeps its lines',
          gql.parse('"""\n  One.\n\n  Two: "q".\n  """ scalar S')[0]['desc'] == 'One.\n\nTwo: "q".')

    # ---- the two generated documents
    chain_path = os.path.join(d, account + '.schema.graphql')
    client_path = os.path.join(d, account + '.client.schema.graphql')
    docs = {}
    for path in (chain_path, client_path):
        try:
            defs, bad = gql.load(path)
        except (OSError, gql.SdlError) as e:
            check('%s parses' % os.path.basename(path), False, e)
            continue
        check('%s parses and is a valid schema (%d definitions)' % (os.path.basename(path), len(defs)), not bad, '; '.join(bad[:8]))
        docs[path] = {x['name'] if x['kind'] != 'directive' else '@' + x['name']: x for x in defs}
    if len(docs) < 2:
        print('%d FAILED' % failed)
        return 1
    chain, client = docs[chain_path], docs[client_path]
    dec, _ = declared.load(package, listing, account, core)

    def wire(doc, t):
        """A GraphQL type of the document as declared.py writes the declared type."""
        if not t.endswith('!'):
            return 'optional ' + wire(doc, t + '!')
        t = t[:-1]
        if t.startswith('['):
            return 'list of ' + wire(doc, t[1:-1])
        if t in ('String', 'Boolean'):
            return {'String': 'text', 'Boolean': 'bool'}[t]
        x = doc[t]
        if x['kind'] == 'scalar':
            if t in dec['type'] and t != 'Hash':
                return t           # a type the service schema names
            w = [a['args']['type'] for a in x['directives'] if a['name'] == 'wire']
            return w[0] if w else t
        return t[:-len('Input')] if x['kind'] == 'input' and t.endswith('Input') else t

    # Mutation = the declared actions. Catches: an action left out or invented, an argument
    # renamed, reordered, or given another type than the service schema declares.
    mu = {f['name']: f for f in chain['Mutation']['fields']}
    check('chain: every declared action is a Mutation field, and no other (%d)' % len(dec['action']),
          sorted(mu) == sorted(dec['action']), sorted(set(mu) ^ set(dec['action'])))
    diff = []
    for name, a in dec['action'].items():
        f = mu.get(name)
        if not f:
            continue
        got = [(x['name'], wire(chain, x['type'])) for x in f['args']]
        if got != list(a['fields']):
            diff.append('%s: %s, declared %s' % (name, got, a['fields']))
        res = None if f['type'] == 'Void' else wire(chain, f['type'])
        if res != a['result']:
            diff.append('%s returns %s, declared %s' % (name, res, a['result']))
    check('chain: every Mutation field has the declared arguments, in order, with the declared types, and the declared result',
          not diff, '\n     '.join(diff[:12]))
    # the members of the declared object types the actions use
    diff = []
    for gname, x in chain.items():
        base = gname[:-len('Input')] if x['kind'] == 'input' else gname
        if x['kind'] in ('type', 'input') and base in dec['type'] and dec['type'][base]['fields'] and gname not in pub_names(package, account):
            got = [(f['name'], wire(chain, f['type'])) for f in x['fields']]
            if got != list(dec['type'][base]['fields']):
                diff.append('%s: %s, declared %s' % (gname, got, dec['type'][base]['fields']))
    check('chain: the object and input types of the actions have the declared members and types', not diff, '\n     '.join(diff[:8]))

    # Query = the published schema. Catches: a field, argument or type renamed, retyped, dropped or added.
    with zipfile.ZipFile(package) as z:
        pub = {x['name']: x for x in gql.parse(z.read('service/%s/1.query.graphql' % account).decode('utf-8'))}

    def shape(x):
        return [(f['name'], [(a['name'], a['type']) for a in f['args']], f['type']) for f in x['fields']]
    check('chain: Query has exactly the published root fields, with identical arguments and types (%d)' % len(pub['Query']['fields']),
          shape(chain['Query']) == shape(pub['Query']),
          [a for a, b in zip(shape(chain['Query']), shape(pub['Query'])) if a != b][:4])
    diff = [n for n, x in pub.items() if n != 'Query' and (n not in chain or chain[n]['kind'] != x['kind'] or (x['kind'] == 'type' and shape(chain[n]) != shape(x)))]
    check('chain: every published type and scalar is there with identical fields and types (%d)' % (len(pub) - 1), not diff, diff)

    # Subscription = the UI events. Catches: an event left out, or a payload whose fields are not the enum's.
    su = {f['name']: f for f in chain['Subscription']['fields']}
    check('chain: every UI event is a Subscription field, and no other (%d)' % len(dec['ui-event']),
          sorted(su) == sorted(dec['ui-event']), sorted(set(su) ^ set(dec['ui-event'])))
    diff = []
    for name, e in dec['ui-event'].items():
        if name in su:
            got = [f['name'] for f in chain[gql.base(su[name]['type'])]['fields']]
            if got != [n for n, _ in e['fields']]:
                diff.append('%s: %s, the enum has %s' % (name, got, [n for n, _ in e['fields']]))
    check('chain: each event\'s payload type has the fields of the source\'s enum, in order', not diff, diff[:6])
    # Emits and Emitted by agree, and name fields that exist
    bad = []
    for name, f in mu.items():
        for x in f['directives']:
            if x['name'] == 'emits':
                for e in x['args']['events']:
                    back = [y['args']['actions'] for y in su.get(e, {}).get('directives', []) if y['name'] == 'emittedBy']
                    if e not in su or not back or name not in back[0]:
                        bad.append('%s -> %s' % (name, e))
    check('chain: every event a Mutation emits is a Subscription field that names the Mutation back', not bad, bad[:10])
    check('chain: every Mutation says who may call it and what it emits (trailer lines and directives)',
          all('\nMay call: ' in (f['desc'] or '') and '\nEmits: ' in (f['desc'] or '') and
              {x['name'] for x in f['directives']} >= {'caller', 'emits'} for f in mu.values()),
          [n for n, f in mu.items() if '\nMay call: ' not in (f['desc'] or '')])

    # the client plugin: each declared method exactly once, each event once
    cq = [f['name'] for f in client['Query']['fields']]
    cm = [f['name'] for f in client['Mutation']['fields']]
    check('client: every declared plugin method is a Query or a Mutation field exactly once (%d + %d = %d)' % (len(cq), len(cm), len(dec['plugin-method'])),
          sorted(cq + cm) == sorted(dec['plugin-method']), sorted(set(cq + cm) ^ set(dec['plugin-method'])) + [n for n in cq if n in cm])
    diff = []
    for f in client['Query']['fields'] + client['Mutation']['fields']:
        want = [n for n, _ in dec['plugin-method'].get(f['name'], {}).get('fields', [])]
        if [a['name'] for a in f['args']] != want:
            diff.append(f['name'])
    check('client: every method has its declared arguments, by name and in order', not diff, diff[:10])
    cs = [f['name'] for f in client['Subscription']['fields']]
    check('client: every plugin event is a Subscription field exactly once (%d)' % len(cs), sorted(cs) == sorted(dec['plugin-event']),
          sorted(set(cs) ^ set(dec['plugin-event'])))
    diff = []
    for n, t in dec['plugin-type'].items():
        if n in client and client[n]['kind'] == 'type' and not t.get('generic'):
            if [f['name'] for f in client[n]['fields']] != [x for x, _ in t['fields']]:
                diff.append(n)
    check('client: every result type has the members the plugin declares, by name and in order', not diff, diff[:10])
    nosrc = ['%s.%s' % (n, f['name']) for n, x in client.items() if x['kind'] == 'type' and n in dec['plugin-type'] and n != 'PageInfo'
             for f in x['fields'] if not any(y['name'] == 'source' and y['args'].get('kind') in ('chain', 'derived', 'resolved', 'device', 'not established')
                                             for y in f['directives']) or '\nSource: ' not in (f['desc'] or '')]
    check('client: every field of a result type says where its value comes from (trailer line and @source)', not nosrc, nosrc[:10])
    nowho = [f['name'] for f in client['Query']['fields'] + client['Mutation']['fields'] if '\nMay call: ' not in (f['desc'] or '')]
    check('client: every method says who may call it', not nowho, nowho[:10])

    # ---- the lint
    for path in (chain_path, client_path):
        invalid, faults = lint_schema.lint_file(path)
        check('lint: %s passes' % os.path.basename(path), not invalid and not faults, (invalid + ['%s %s' % (e, f) for _, e, f in faults])[:6])
    with open(chain_path, encoding='utf-8') as f:
        text = f.read()
    with tempfile.TemporaryDirectory(prefix='sdl-test-') as tmp:
        def planted(name, new_text, expect):
            p = os.path.join(tmp, 'planted.graphql')
            with open(p, 'w', encoding='utf-8') as out:
                out.write(new_text)
            r = subprocess.run([sys.executable, os.path.join(HERE, 'lint_schema.py'), p], capture_output=True, text=True)
            check('lint: fails on ' + name, new_text != text and r.returncode == 1 and expect in r.stdout, (r.returncode, r.stdout[-400:]))
        planted('a planted argument without a description',
                re.sub(r'(\n  setOffer\(\n)    "[^"\n]*"\n(    token_id: U32!)', r'\1\2', text, count=1),
                'Mutation.setOffer(token_id:) has no description')
        planted('a description that only repeats the name',
                text.replace('    "The number of the token the offer is in."\n    token_id: U32!', '    "The token id."\n    token_id: U32!', 1),
                'only repeats its name')
        planted('a description that does not start with a sentence',
                text.replace('    "The number of the token the offer is in."\n    token_id: U32!', '    "number of the token the offer is in"\n    token_id: U32!', 1),
                'not as a sentence does')
        planted('a document that is not a valid schema', text.replace('scalar Kind ', 'scalar Kinds ', 1), 'not a valid schema')
    print('%d FAILED' % failed if failed else 'all passed')
    return 1 if failed else 0


def pub_names(package, account, _cache={}):
    if package not in _cache:
        with zipfile.ZipFile(package) as z:
            _cache[package] = {x['name'] for x in gql.parse(z.read('service/%s/1.query.graphql' % account).decode('utf-8'))}
    return _cache[package]


if __name__ == '__main__':
    sys.exit(main(sys.argv))

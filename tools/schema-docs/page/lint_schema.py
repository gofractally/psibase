#!/usr/bin/env python3
"""lint_schema.py <file.graphql> [...]

Fails (exit 1) and lists:

  * every type, scalar, field, argument, enum value, input field and directive
    definition that has no description;
  * every description that only repeats the element's name (`token: "The
    token."`: the rule of md_to_model.py's weak-row check);
  * every description that does not start with a sentence: its first
    character is a small letter or punctuation, or its first paragraph does
    not end as a sentence does.

A document that does not parse, or is not a valid schema (gql.check), fails
with those faults first. Exit 2: a file could not be read.
Python 3 standard library; run without -I (it imports gql.py beside it).
"""
import re
import sys

import gql

TRAILER = re.compile(r'^(May call|Emits|Merkle event|Refused when|Readers|Number|Emitted by|Also kept as|Source): ')


def plain(text):
    text = re.sub(r'`([^`]*)`', r'\1', text)
    text = re.sub(r'\*\*(.+?)\*\*', r'\1', text)
    return re.sub(r'\s+', ' ', text).strip()


def repeats_name(name, desc):
    said = re.sub(r'[.\s]+$', '', plain(desc)).lower()
    said = re.sub(r"^(the|a|an|its|this|that)\s+", '', said)
    said = re.sub(r"[\s_-]+", ' ', said)
    words = re.sub(r'(?<=[a-z])(?=[A-Z])', ' ', name).lower()
    words = re.sub(r"[\s_-]+", ' ', words).strip()
    return bool(said) and said in (words, re.sub(r' id$', '', words), re.sub(r' (input|event)$', '', words))


def body_of(desc):
    lines = [l for l in desc.strip().split('\n')]
    while lines and (TRAILER.match(lines[-1]) or not lines[-1].strip()):
        lines.pop()
    return '\n'.join(lines).strip()


def not_a_sentence(desc):
    body = body_of(desc)
    if not body:
        return 'has only trailer lines, no sentence'
    first = body[0]
    if not (first.isupper() or first.isdigit() or first in '`"\'{(' or (first.isalpha() and not first.islower())):
        return 'begins %r, not as a sentence does' % body[:24]
    para = re.sub(r'\s+', ' ', body.split('\n\n')[0]).strip()
    if not re.search(r'[.!?:][)"`\'*]*$', para):
        return 'its first paragraph does not end as a sentence does: ...%r' % para[-30:]
    if len(plain(para).split()) < 2:
        return 'is one word'
    return None


def lint(defs):
    """-> [(line, element, fault)]"""
    out = []

    def one(line, element, name, desc):
        if desc is None or not desc.strip():
            out.append((line, element, 'has no description'))
            return
        if repeats_name(name, body_of(desc) or desc):
            out.append((line, element, 'its description only repeats its name: %r' % plain(desc)[:60]))
        fault = not_a_sentence(desc)
        if fault:
            out.append((line, element, 'its description ' + fault))

    for d in defs:
        k = d['kind']
        if k == 'schema':
            one(d['line'], 'schema', 'schema', d['desc'])
            continue
        if k == 'directive':
            one(d['line'], '@' + d['name'], d['name'], d['desc'])
            continue
        one(d['line'], d['name'], d['name'], d['desc'])
        for f in d.get('fields') or []:
            el = '%s.%s' % (d['name'], f['name'])
            one(f['line'], el, f['name'], f['desc'])
            for a in f.get('args') or []:
                one(a['line'], '%s(%s:)' % (el, a['name']), a['name'], a['desc'])
        for v in d.get('values') or []:
            one(v['line'], '%s.%s' % (d['name'], v['name']), v['name'], v['desc'])
    return out


def lint_file(path):
    """-> (faults of form, faults of description)"""
    with open(path, encoding='utf-8') as f:
        text = f.read()
    try:
        defs = gql.parse(text)
    except gql.SdlError as e:
        return ['does not parse: %s' % e], []
    return gql.check(defs), lint(defs)


def main(argv):
    if len(argv) < 2:
        sys.stderr.write(__doc__)
        return 2
    failed = False
    for path in argv[1:]:
        try:
            invalid, faults = lint_file(path)
        except OSError as e:
            sys.stderr.write('lint_schema: %s\n' % e)
            return 2
        for p in invalid:
            print('%s: not a valid schema: %s' % (path, p))
        for line, element, fault in faults:
            print('%s:%d: %s %s' % (path, line, element, fault))
        if invalid or faults:
            failed = True
            print('%s: %d fault(s)' % (path, len(invalid) + len(faults)))
        else:
            print('%s: every element is described' % path)
    return 1 if failed else 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

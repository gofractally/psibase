#!/usr/bin/env python3
"""Holds the marks of the tests that are known to fail to the table of
doc/consensus/cpp-follows.md, "Test cases marked as known to fail".

There are two kinds of mark, and the table says which a row is of.

`[!shouldfail]`: a Catch2 TEST_CASE whose tags hold `[!shouldfail]`, written
there or given by a macro whose name begins KNOWN_TO_FAIL. In the four lines
directly above it a comment begins `// KNOWN TO FAIL`, names its issue
(gofractally/psibase#N) and ends with the sentence that says when the mark
is taken out.

`WILL_FAIL TRUE`: an entry of ctest that is given that property, in a CMake
file of the tree (two have such entries). It is written
`set_tests_properties(<names> PROPERTIES ... WILL_FAIL TRUE)`, and in the
four lines directly above that command a comment begins `# KNOWN TO FAIL`,
names its issue and ends with the same sentence. A name may hold the
variable of the `foreach` the command is in, whose values are written in the
file: in the `foreach` itself, or in the `set` of the list it goes over. The
row's file is the CMake file and its case is the entry's name. `WILL_FAIL`
written any other way is said to be a mark this does not read.

NOT READ, AND NOT SAID TO BE SO: four forms of which this says nothing. None
is in the tree today. Whoever writes one has a mark that is not seen, or a
row that is not held to its mark.
 1. A list that grows after its `set`: `set(known p q)`, then
    `list(APPEND known r)`, then the `foreach` over the list. The `set` alone
    is read: the entry of `r` is marked and not seen.
 2. A `#` inside a quoted argument that stands before the property on one
    line: `... PROPERTIES ENVIRONMENT "A=#1" WILL_FAIL TRUE)`. The rest of
    that line is taken for a comment: the mark is not seen, and neither the
    comment above it nor a row is asked for.
 3. The list given by a `set` in both branches of an `if`: the last `set` in
    the text is the one read, and the other branch's entries are not seen.
 4. A row of the table left with four cells, as the rows were before the
    table named the kind of mark: it is not read as a row, so a row left so
    whose entry is no longer marked is not reported either.

This prints the marks and says where marks and table (program, file, case,
issue, mark) differ. A row's program is not checked.

  tools/check-known-failures.py [SOURCE_DIR]    exit 0: the same; 1: not
  tools/check-known-failures.py --self-test
"""
import re
import subprocess
import sys
from pathlib import Path

PAGE = 'doc/consensus/cpp-follows.md'
HEADING = '### Test cases marked as known to fail\n'
SENTENCE = ('Take this mark out in the commit that lands it: the case then passes and the mark '
            'makes it fail.')
STRING = r'"(?:[^"\\]|\\.)*"'
CASE = re.compile(r'^TEST_CASE\(\s*((?:%s\s*)+),\s*((?:(?:%s|[A-Z_][A-Z0-9_]*)\s*)+)\)'
                  % (STRING, STRING), re.M)
TAG, ENTRY = '[!shouldfail]', 'WILL_FAIL TRUE'
PROPERTIES = re.compile(r'^[ \t]*set_tests_properties\(([^()]*)\)', re.M)
NO_COMMENT = ('in the four lines above the %s no comment begins `%s KNOWN TO FAIL`, names its '
              'issue (gofractally/psibase#N) and ends: ' + SENTENCE)
NOT_READ = ('`WILL_FAIL` is written in a way this does not read. A mark is '
            '`set_tests_properties(<names> PROPERTIES ... WILL_FAIL TRUE)`; a name may hold the '
            'variable of the `foreach` around it, whose values are written in the file')


def text_of(literals):
    """What adjacent string literals spell."""
    return ''.join(s[1:-1].replace('\\"', '"') for s in re.findall(STRING, literals))


def note_above(before, sign):
    """(issues, whether it is as it must be) of the comment in the four lines above a mark."""
    above = [l.strip() for l in before[-4:]]
    at = max((i for i, l in enumerate(above) if l.startswith(sign + ' KNOWN TO FAIL')), default=4)
    note = ' '.join(l[len(sign):].strip() for l in above[at:]
                    if all(x.startswith(sign) for x in above[at:]))
    return (frozenset(re.findall(r'#(\d+)', note)),
            'gofractally/psibase#' in note and note.endswith(SENTENCE))


def marks(path, source):
    """{(path, case): (line, issues, what is wrong with the mark or None, kind)} of the marked
    cases of a C++ source."""
    found = {}
    for case in CASE.finditer(source):
        if TAG not in text_of(case.group(2)) and 'KNOWN_TO_FAIL' not in case.group(2):
            continue
        before = source[:case.start()].splitlines()
        issues, good = note_above(before, '//')
        found[(path, text_of(case.group(1)))] = (
            len(before) + 1, issues, None if good else NO_COMMENT % ('case', '//'), TAG)
    return found


def values_of(variable, before):
    """What the variable of the innermost `foreach` still open at the end of `before` goes
    through, or None where that is not written in the file."""
    depth = 0
    for loop in reversed(list(re.finditer(r'^[ \t]*(foreach|endforeach)\(([^()]*)\)', before, re.M))):
        if loop.group(1) == 'endforeach':
            depth += 1
        elif depth:
            depth -= 1
        else:
            words = loop.group(2).split()
            if not words or words[0] != variable:
                continue
            if words[1:2] != ['IN']:
                return words[1:]
            if words[1:3] != ['IN', 'LISTS'] or len(words) != 4:
                return None
            made = re.findall(r'^[ \t]*set\(%s\s([^()$]*)\)' % re.escape(words[3]), before, re.M)
            return made[-1].split() if made else None
    return None


def entries(path, text):
    """The same of the entries of ctest that a CMake file gives `WILL_FAIL`."""
    found = {}
    code = rest = re.sub(r'(?m)#.*$', lambda comment: ' ' * len(comment.group()), text)
    for command in PROPERTIES.finditer(code):
        names, _, properties = command.group(1).partition('PROPERTIES')
        if 'WILL_FAIL' not in properties:
            continue
        rest = rest[:command.start()] + re.sub(r'\S', ' ', command.group()) + rest[command.end():]
        before = text[:command.start()].splitlines()
        issues, good = note_above(before, '#')
        fault = None if good else NO_COMMENT % ('command', '#')
        if not re.search(r'\bWILL_FAIL\s+TRUE\b', properties):
            fault = NOT_READ
        for name in names.split():
            variable = re.search(r'\$\{(\w+)\}', name)
            values = values_of(variable.group(1), code[:command.start()]) if variable else ['']
            if values is None or '$' in ''.join(values):
                values, fault = [variable.group()], NOT_READ
            for value in values:
                entry = name.replace(variable.group(), value) if variable else name
                found[(path, entry)] = (len(before) + 1, issues, fault, ENTRY)
    for n, line in enumerate(rest.splitlines(), 1):
        if 'WILL_FAIL' in line:
            found[(path, 'line %d' % n)] = (n, frozenset(), NOT_READ, ENTRY)
    return found


def rows(page):
    """{(path, case): (issues, kind)} of the page's table."""
    if page.count(HEADING) != 1:
        sys.exit('%s: the heading "%s" is not there exactly once' % (PAGE, HEADING.strip()))
    table = {}
    for line in page.split(HEADING)[1].splitlines():
        if line.startswith('#'):
            break
        cells = [cell.strip() for cell in line.strip('|').split('|')]
        if line.startswith('|') and len(cells) == 5 and cells[0] != 'Program' and cells[0].strip('-: '):
            table[(cells[1].strip('`'), cells[2].strip('`'))] = (
                frozenset(re.findall(r'#(\d+)', cells[3])), cells[4].strip('`'))
    return table


def compare(found, table):
    """What differs between the marks and the table, as lines for a reader."""
    said = []
    for key in sorted(set(found) | set(table)):
        where = '%s: "%s": ' % key
        if key not in found:
            said.append(where + 'a row of the page, and no %s of that name is marked there'
                        % ('entry' if table[key][1] == ENTRY else 'case'))
        elif found[key][2]:
            said.append(where + found[key][2])
        elif key not in table:
            said.append(where + 'marked in the source, and the page has no row for it')
        elif found[key][1] != table[key][0]:
            said.append(where + 'the mark names %s and the page %s' % tuple(
                ', '.join('#' + n for n in sorted(s)) for s in (found[key][1], table[key][0])))
        elif found[key][3] != table[key][1]:
            said.append(where + 'the mark is `%s` and the page says `%s`' % (found[key][3], table[key][1]))
    return said


def check(root):
    listed = subprocess.run(['git', '-C', str(root), 'grep', '-l', '-E', '!shouldfail|KNOWN_TO_FAIL',
                             '--', '*.cpp', '*.inc', '*.hpp', '*.h'], capture_output=True, text=True)
    found = {}
    for path in listed.stdout.splitlines():
        if not path.startswith('external/'):
            found.update(marks(path, (root / path).read_text()))
    listed = subprocess.run(['git', '-C', str(root), 'grep', '-l', 'WILL_FAIL', '--', 'CMakeLists.txt',
                             '*/CMakeLists.txt', '*.cmake'], capture_output=True, text=True)
    for path in listed.stdout.splitlines():
        if not path.startswith('external/'):
            found.update(entries(path, (root / path).read_text()))
    for (path, name), (line, issues, _, kind) in sorted(found.items(), key=lambda m: (m[0][0], m[1][0])):
        print('%s:%d: %s (%s; %s)' % (path, line, name, ', '.join('#' + n for n in sorted(issues)), kind))
    said = compare(found, rows((root / PAGE).read_text()))
    count = [sum(1 for mark in found.values() if mark[3] == kind) for kind in (TAG, ENTRY)]
    print(''.join('DIFFERENT: %s\n' % line for line in said) +
          '%d marked cases and %d marked entries; the page %s' % (
              *count, 'and the marks differ in %d places' % len(said) if said
              else 'names the same, each with its issues and its mark'))
    return 1 if said else 0


def self_test():
    head = 'x\n' + HEADING + '\ntext\n\n| Program | File | Case | Issue | Mark |\n|---|---|---|---|---|\n'
    page = head + '%s\n\n## y\n| a | b | c | d | e |\n'

    # A case of a C++ test program
    source = ('// what the case is about\n//\n// KNOWN TO FAIL, gofractally/psibase#7 and #9: a thing\n'
              '// is not there.\n// %s\nTEST_CASE("one \\"case\\" of "\n          "two parts",\n'
              '          "[a][!shouldfail]")\n{\n}\n' % SENTENCE)
    row = '| `p` | `t.cpp` | `one "case" of two parts` | gofractally/psibase#9, #7 | `[!shouldfail]` |'
    cases = [(source, row, None),
             (source.replace('"[a][!shouldfail]"', '"[a]" KNOWN_TO_FAIL_ON_X'), row, None),
             ('// the tag [!shouldfail] is not the mark\nTEST_CASE("c")\nTEST_CASE("d", "[a]")\n', '', None),
             (source, '', 'no row'), ('', row, 'no case'),
             (source, row.replace(', #7', ''), 'the mark names #7, #9 and the page #9'),
             (source, row.replace('`[!shouldfail]`', '`WILL_FAIL TRUE`'), 'the page says `WILL_FAIL TRUE`'),
             (source, row.replace(' `[!shouldfail]` |', ''), 'no row'),
             (source.replace(SENTENCE, 'Later.'), row, 'no comment'),
             (source.replace('psibase#7', 'issue 7'), row, 'no comment'),
             (source.replace('// KNOWN', '// It is KNOWN'), row, 'no comment'),
             (source.replace('// what', '// KNOWN TO FAIL: what').replace('// KNOWN TO FAIL, ', '// '),
              row, 'no comment')]
    for text, table, word in cases:
        got = compare(marks('t.cpp', text), rows(page % table))
        assert (got == []) if word is None else (len(got) == 1 and word in got[0]), (word, got)

    # An entry of ctest: one named as it is, and one for each value of a loop
    note = ('# KNOWN TO FAIL, gofractally/psibase#5: the node does\n# not do it yet. Take this mark out in '
            'the commit that lands it: the case\n# then passes and the mark makes it fail.\n')
    one = ('add_test(NAME a-one COMMAND x)\n# what it is\n' + note +
           'set_tests_properties(a-one PROPERTIES WILL_FAIL TRUE)\n')
    loop = ('set(later q)\nset(known\n    p\n    q)\nforeach(n IN LISTS other)\nendforeach()\n'
            'foreach(case IN LISTS known)\n    add_test(NAME b-${case} COMMAND x)\n    ' +
            note.replace('\n#', '\n    #') + '    set_tests_properties(b-${case} PROPERTIES\n'
            '        ENVIRONMENT A=b\n        WILL_FAIL TRUE)\nendforeach()\n')
    of = lambda name: '| `n` | `c.txt` | `%s` | gofractally/psibase#5 | `WILL_FAIL TRUE` |' % name
    entry_cases = [
        (one, of('a-one'), None),
        (loop, of('b-p') + '\n' + of('b-q'), None),
        (loop.replace('foreach(case IN LISTS known)', 'foreach(case p q)'),
         of('b-p') + '\n' + of('b-q'), None),
        # ... what is not a mark: the words in a comment, and other properties
        ('# WILL_FAIL TRUE was here\nset_tests_properties(a-one PROPERTIES LABELS WILL)\n', '', None),
        # an entry marked and not in the table; in the table and not marked
        (one, '', 'no row'), (loop, of('b-p'), 'no row'),
        ('add_test(NAME a-one COMMAND x)\n', of('a-one'), 'no entry'),
        (one.replace('set_tests_properties(a-one PROPERTIES WILL_FAIL TRUE)\n', ''), of('a-one'), 'no entry'),
        # `WILL_FAIL TRUE` with no comment line, or with one that is not as it must be
        (one.replace(note, ''), of('a-one'), 'no comment'),
        (one.replace(note, note + '\n'), of('a-one'), 'no comment'),
        (one.replace('psibase#5', 'issue 5'), of('a-one'), 'no comment'),
        (one.replace('makes it fail.', 'makes it fail. Or so.'), of('a-one'), 'no comment'),
        # other issues, and the other kind
        (one, of('a-one').replace('#5', '#6'), 'the mark names #5 and the page #6'),
        (one, of('a-one').replace('WILL_FAIL TRUE', '[!shouldfail]'), 'the page says `[!shouldfail]`'),
        # `WILL_FAIL` written in a way that is not read
        (one + 'set_property(TEST a-two PROPERTY WILL_FAIL TRUE)\n', of('a-one'), 'does not read'),
        (one.replace('WILL_FAIL TRUE)', 'WILL_FAIL ${yes})'), of('a-one'), 'does not read'),
        # ... a name whose loop goes over what the file does not write out
        (loop.replace('set(known\n    p\n    q)\n', ''), '', 'does not read'),
        (loop.replace('    q)', '    ${more})'), '', 'does not read')]
    for text, table, word in entry_cases:
        got = compare(entries('c.txt', text), rows(page % table))
        assert (got == []) if word is None else (len(got) == 1 and word in got[0]), (word, got)
    print('self-test passed: %d cases of C++ test cases, %d of entries of ctest'
          % (len(cases), len(entry_cases)))


if __name__ == '__main__':
    if sys.argv[1:] == ['--self-test']:
        self_test()
    else:
        sys.exit(check(Path(sys.argv[1] if sys.argv[1:] else Path(__file__).resolve().parents[1])))

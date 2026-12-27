#!/usr/bin/env python3
"""Holds the marks of the C++ test cases that are known to fail to the table
of doc/consensus/cpp-follows.md, "Test cases marked as known to fail".

A marked case is a Catch2 TEST_CASE whose tags hold `[!shouldfail]`, written
there or given by a macro whose name begins KNOWN_TO_FAIL. In the four lines
directly above it a comment begins `// KNOWN TO FAIL`, names its issue
(gofractally/psibase#N) and ends with the sentence that says when the mark
is taken out. This prints the marked cases and says where marks and table
(program, file, case, issue) differ. A row's program is not checked.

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


def text_of(literals):
    """What adjacent string literals spell."""
    return ''.join(s[1:-1].replace('\\"', '"') for s in re.findall(STRING, literals))


def marks(path, source):
    """{(path, case): (line, issues, whether its comment is as it must be)} of the marked cases."""
    found = {}
    for case in CASE.finditer(source):
        if '[!shouldfail]' not in text_of(case.group(2)) and 'KNOWN_TO_FAIL' not in case.group(2):
            continue
        before = source[:case.start()].splitlines()
        above = before[-4:]
        at = max((i for i, l in enumerate(above) if l.startswith('// KNOWN TO FAIL')), default=4)
        note = ' '.join(l[2:].strip() for l in above[at:] if all(x[:2] == '//' for x in above[at:]))
        found[(path, text_of(case.group(1)))] = (
            len(before) + 1, frozenset(re.findall(r'#(\d+)', note)),
            'gofractally/psibase#' in note and note.endswith(SENTENCE))
    return found


def rows(page):
    """{(path, case): issues} of the page's table."""
    if page.count(HEADING) != 1:
        sys.exit('%s: the heading "%s" is not there exactly once' % (PAGE, HEADING.strip()))
    table = {}
    for line in page.split(HEADING)[1].splitlines():
        if line.startswith('#'):
            break
        cells = [cell.strip() for cell in line.strip('|').split('|')]
        if line.startswith('|') and len(cells) == 4 and cells[0] != 'Program' and cells[0].strip('-: '):
            table[(cells[1].strip('`'), cells[2].strip('`'))] = frozenset(re.findall(r'#(\d+)', cells[3]))
    return table


def compare(found, table):
    """What differs between the marks and the table, as lines for a reader."""
    said = []
    for key in sorted(set(found) | set(table)):
        where = '%s: "%s": ' % key
        if key not in found:
            said.append(where + 'a row of the page, and no case of that name is marked there')
        elif not found[key][2]:
            said.append(where + 'in the four lines above the case no comment begins `// KNOWN TO '
                        'FAIL`, names its issue (gofractally/psibase#N) and ends: ' + SENTENCE)
        elif key not in table:
            said.append(where + 'marked in the source, and the page has no row for it')
        elif found[key][1] != table[key]:
            said.append(where + 'the mark names %s and the page %s' % tuple(
                ', '.join('#' + n for n in sorted(s)) for s in (found[key][1], table[key])))
    return said


def check(root):
    listed = subprocess.run(['git', '-C', str(root), 'grep', '-l', '-E', '!shouldfail|KNOWN_TO_FAIL',
                             '--', '*.cpp', '*.inc', '*.hpp', '*.h'], capture_output=True, text=True)
    found = {}
    for path in listed.stdout.splitlines():
        if not path.startswith('external/'):
            found.update(marks(path, (root / path).read_text()))
    for (path, name), (line, issues, _) in sorted(found.items(), key=lambda m: (m[0][0], m[1][0])):
        print('%s:%d: %s (%s)' % (path, line, name, ', '.join('#' + n for n in sorted(issues))))
    said = compare(found, rows((root / PAGE).read_text()))
    print(''.join('DIFFERENT: %s\n' % line for line in said) + '%d marked cases; the page %s' % (
        len(found), 'and the marks differ in %d places' % len(said) if said
        else 'names the same, each with its issues'))
    return 1 if said else 0


def self_test():
    source = ('// what the case is about\n//\n// KNOWN TO FAIL, gofractally/psibase#7 and #9: a thing\n'
              '// is not there.\n// %s\nTEST_CASE("one \\"case\\" of "\n          "two parts",\n'
              '          "[a][!shouldfail]")\n{\n}\n' % SENTENCE)
    row = '| `p` | `t.cpp` | `one "case" of two parts` | gofractally/psibase#9, #7 |'
    page = 'x\n' + HEADING + '\ntext\n\n| Program | File | Case | Issue |\n|---|---|---|---|\n%s\n\n## y\n| a |\n'
    cases = [(source, row, None),
             (source.replace('"[a][!shouldfail]"', '"[a]" KNOWN_TO_FAIL_ON_X'), row, None),
             ('// the tag [!shouldfail] is not the mark\nTEST_CASE("c")\nTEST_CASE("d", "[a]")\n', '', None),
             (source, '', 'no row'), ('', row, 'no case'),
             (source, row.replace(', #7', ''), 'the mark names #7, #9 and the page #9'),
             (source.replace(SENTENCE, 'Later.'), row, 'no comment'),
             (source.replace('psibase#7', 'issue 7'), row, 'no comment'),
             (source.replace('// KNOWN', '// It is KNOWN'), row, 'no comment'),
             (source.replace('// what', '// KNOWN TO FAIL: what').replace('// KNOWN TO FAIL, ', '// '),
              row, 'no comment')]
    for text, table, word in cases:
        got = compare(marks('t.cpp', text), rows(page % table))
        assert (got == []) if word is None else (len(got) == 1 and word in got[0]), (word, got)
    print('self-test passed: %d cases' % len(cases))


if __name__ == '__main__':
    if sys.argv[1:] == ['--self-test']:
        self_test()
    else:
        sys.exit(check(Path(sys.argv[1] if sys.argv[1:] else Path(__file__).resolve().parents[1])))

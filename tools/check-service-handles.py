#!/usr/bin/env python3
"""No Rust service or plugin opens or closes a database handle by the node's
own calls.

A handle the node gives (kvOpen, kvOpenAt) is one of the 64 a service has in
a transaction until it is closed (kvClose). The library holds every handle in
a type that closes it when it is dropped (psibase::KvHandle, in
rust/psibase/src/native.rs), and that is the only way a service or a plugin
has one: a bare number is closed only where somebody remembered to close it.
(gofractally/psibase#2725: the Rust `db` service opened with the node's call
and did not close, one handle for every table opened in a transaction.)

Refused: the names kvOpen, kvOpenAt and kvClose as code (a declaration, a
call, a path such as native_raw::kvOpen, a name given to a macro) in a *.rs
file under packages/ or apps/. A name in a comment or in a string is not
code.

Looked at: every *.rs file git tracks under SOURCE_DIR/packages and
SOURCE_DIR/apps, as it is in the working tree. Not looked at: the library
itself (rust/), which is where the calls are made. ALLOWED below lists the
lines that keep a name, each with its reason.

usage: check-service-handles.py SOURCE_DIR   every hit as file:line: text; exit 1 if any
       check-service-handles.py --self-test  the reader's own cases

Exit 3: SOURCE_DIR is not a git checkout, or git is not installed (nothing
was checked: ctest shows the entry as skipped, never as passed).
"""
import os
import re
import subprocess
import sys

NAMES = ('kvOpen', 'kvOpenAt', 'kvClose')
FOLDERS = ('packages', 'apps')

# A file's lines that keep a name: only a line that holds the marker.
ALLOWED = {
    'packages/user/Ipfs/query-service/src/apps.rs': (
        'no_store!(',
        "a test built for the machine it runs on, with no node: stand-ins for "
        "the node's calls, each of which ends the test"),
}

FIND = re.compile(r'(?<![A-Za-z0-9_])(?:%s)(?![A-Za-z0-9_])' % '|'.join(NAMES))
RAW_STRING = re.compile(r'r(#*)"')
CHAR = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,8}\}|[^\n])|[^\\'\n])'")


def blank(text):
    return ''.join(c if c == '\n' else ' ' for c in text)


def is_name_char(c):
    return c.isalnum() or c == '_'


def code_only(text):
    """`text` with its comments, strings and character literals turned into
    spaces: what is left is code, on the lines it was on."""
    out = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        two = text[i:i + 2]
        if two == '//':
            j = text.find('\n', i)
            j = n if j < 0 else j
        elif two == '/*':  # (these nest)
            depth, j = 1, i + 2
            while j < n and depth:
                if text[j:j + 2] == '/*':
                    depth, j = depth + 1, j + 2
                elif text[j:j + 2] == '*/':
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == '\\' else 1
            j = min(j + 1, n)
        elif c == 'r' and RAW_STRING.match(text, i) and (
                i == 0 or not is_name_char(text[i - 1])
                or (text[i - 1] == 'b' and (i == 1 or not is_name_char(text[i - 2])))):
            start = RAW_STRING.match(text, i)
            end = text.find('"' + start.group(1), start.end())
            j = n if end < 0 else end + 1 + len(start.group(1))
        elif c == "'" and CHAR.match(text, i):  # (otherwise a lifetime)
            j = CHAR.match(text, i).end()
        else:
            out.append(c)
            i += 1
            continue
        out.append(blank(text[i:j]))
        i = j
    return ''.join(out)


def hits(path, text):
    """(line number, line) of every line of `text` that names one of NAMES as
    code and is not allowed for `path`."""
    marker = ALLOWED.get(path, (None, None))[0]
    lines = text.split('\n')
    found = []
    for number, code in enumerate(code_only(text).split('\n'), 1):
        if FIND.search(code) and not (marker and marker in lines[number - 1]):
            found.append((number, lines[number - 1].strip()))
    return found


def self_test():
    bad = [
        'fn kvOpen(db: u32, prefix: *const u8, len: u32, mode: u32) -> u32;',
        'let handle = unsafe { kvOpen(db, prefix.as_ptr(), 0, mode) };',
        'unsafe { native_raw::kvClose(handle) }',
        'psibase::native_raw::kvOpenAt(source, prefix.as_ptr(), 0, mode)',
        'use psibase::native_raw::{kvOpen, kvClose};',
        'let text = "closed"; kvClose(handle);',
        '/* closed here */ kvClose(handle)',
        'let text = r#"a "quoted" word"#; kvClose(handle);',
        "let quote = '\"'; kvClose(handle);",
        "fn close<'a>(handle: &'a Handle) { kvClose(handle.0) }",
        'no_store!(abortMessage kvClose kvGet kvOpenAt kvScan);',
    ]
    good = [
        '// kvOpen directly; the handle is the same one',
        '/// Closed by kvClose when it is dropped',
        '/* kvOpen, /* kvOpenAt */ and kvClose */',
        'let imports = "env.kvOpen(iiii)i env.kvClose(i)";',
        'let text = r#"kvOpen "and" kvClose"#;',
        'let text = br"kvOpenAt";',
        'let text = "a \\" kvClose";',
        'KvHandle::open_direct(DbId::Native, &[], KvMode::Read)',
        'psibase_proxy_kv_open(db, prefix.as_ptr(), 0, mode)',
        'let table = kvOpenAtlas(); my_kvOpen(); kvClosed();',
        "let quote = '\"'; // kvOpen",
        "fn f<'a>(text: &'a str) {} // kvClose",
        '/* a comment\n   of two lines: kvOpen */\nlet x = 1;',
        'let text = "a string\n   of two lines: kvClose";',
    ]
    failed = [text for text in bad if len(hits('packages/a/src/lib.rs', text)) != 1]
    failed += [text for text in good if hits('packages/a/src/lib.rs', text)]
    # An allowed line is allowed in its own file only, and only that line.
    allowed = 'packages/user/Ipfs/query-service/src/apps.rs'
    if hits(allowed, bad[-1]) or len(hits(allowed, bad[1])) != 1:
        failed.append('the allowed line')
    # A hit is reported on the line it is on.
    lines = 'let x = "\n";\n/* \n */ kvClose(h);\n'
    if hits('apps/a/src/lib.rs', lines) != [(4, '*/ kvClose(h);')]:
        failed.append('the line number')
    for text in failed:
        print('self-test: wrong answer for: %s' % text)
    if failed:
        return 1
    print('check-service-handles: self-test passed (%d lines refused, %d accepted)'
          % (len(bad), len(good)))
    return 0


def main(argv):
    if len(argv) == 2 and argv[1] == '--self-test':
        return self_test()
    if len(argv) != 2 or argv[1].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    source = argv[1]
    try:
        inside = subprocess.run(['git', '-C', source, 'rev-parse', '--show-toplevel'],
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except OSError:
        print('check-service-handles: git is not installed; nothing was checked')
        return 3
    if inside.returncode != 0:
        print('check-service-handles: %s is not a git checkout; nothing was checked' % source)
        return 3
    # -z: the names are divided by NUL, so a name may hold any other character.
    listed = subprocess.run(['git', '-C', source, 'ls-files', '-z', '--'] + list(FOLDERS),
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if listed.returncode != 0:
        sys.stderr.write(listed.stderr.decode('utf-8', 'replace'))
        print('check-service-handles: git ls-files failed; nothing was checked')
        return 2
    paths = [p for p in listed.stdout.decode('utf-8', 'replace').split('\0') if p.endswith('.rs')]
    count = 0
    read = 0
    files = set()
    for path in sorted(paths):
        try:
            with open(os.path.join(source, path), encoding='utf-8', errors='replace') as f:
                text = f.read()
        except OSError:
            continue  # (tracked, and not in the working tree)
        read += 1
        for number, line in hits(path, text):
            print('%s:%d: %s' % (path, number, line))
            count += 1
            files.add(path)
    if count:
        print('check-service-handles: %d line(s) in %d file(s) name %s as code. A handle is '
              'opened through psibase::KvHandle, which closes it when it is dropped; see the '
              'head of this script.' % (count, len(files), ', '.join(NAMES)))
        return 1
    if not read:
        print('check-service-handles: no *.rs file under %s; nothing was checked'
              % ' or '.join(FOLDERS))
        return 2
    print('check-service-handles: no Rust source under %s names %s as code (%d files read)'
          % (' or '.join(FOLDERS), ', '.join(NAMES), read))
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

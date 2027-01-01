#!/usr/bin/env python3
"""No Rust service or plugin has a database handle as a bare number, and none
asks `transact` for the frame of a call itself.

A handle the node gives (kvOpen, kvOpenAt, importHandles) is one of the 62 a
service can have open beside the two it starts with, until it is closed
(kvClose). The library holds
every handle in a type that closes it when it is dropped (psibase::KvHandle,
in rust/psibase/src/native.rs), and that is the only way a service or a
plugin has one: a bare number is closed only where somebody remembered to
close it. (gofractally/psibase#2725: the Rust `db` service opened with the
node's call and did not close, one handle for every table opened in a
transaction.)

Refused, in a file that is looked at:
- the node's calls kvOpen, kvOpenAt, kvClose and importHandles named as code
  (a declaration, a call, a path such as native_raw::kvOpen, a name given to
  a macro);
- the library's own ways to a bare handle named as code: import_raw
  (KvHandle::import_raw), psibase_proxy_kv_open and
  psibase_proxy_kv_open_impl. They are public because the library's other
  crate needs them (rust/psibase_service, the handles kept during an
  action), and Rust has no visibility that reaches one other crate and not
  a service: so the names are refused here. KvHandle::import is the closing
  form;
- the two handles a service starts with, by the names the library gives
  their numbers (STARTING_OWN and STARTING_FAMILY, constants of the raw
  handle type; gofractally/psibase#3406). The node never closes them and
  refuses a close of either, which ends the transaction: so a closing type
  made of one ends it where it is dropped. A service reaches its rows
  through its tables and psibase::KvHandle, which the library answers from
  the two;
- any of these names as the string of a link_name
  (`#[link_name = "kvOpen"] fn open_raw(..)`), which is the same import
  under another name;
- `callFrame` named as code: the action of `transact` that says whether the
  service it answers runs an action of a transaction itself, or one inside
  an owner's entry. A service asks its library (psibase_service::call_frame),
  which answers only in the service's outermost running action. The action
  itself answers whatever action of the service asks it: one that another
  service called back into the service would be told what is true of the
  outer one.
A name in a comment or in any other string is not code.

Looked at: every *.rs file git tracks in the checkout, as it is in the
working tree, but for the folders of OUT below, each with its reason: a new
folder is looked at unless it is put there. ALLOWED lists the lines that
keep a name, each with its reason.

Not seen: a name put together by a macro or written with an escape; a
closing type kept from dropping on purpose (mem::forget, ManuallyDrop) or
turned into its number (mem::transmute); and the one service that lives
under rust/node (rust/node/conformance/sdk, a fixture of the node's tests).
C++ services are not read by this check: the C++ library's own opens
(proxyKvOpen and the tables on it) return UniqueKvHandle, which closes.

usage: check-service-handles.py SOURCE_DIR   every hit as file:line: text; exit 1 if any
       check-service-handles.py --self-test  the reader's own cases

Exit 3: SOURCE_DIR is not in a git checkout, or git is not installed
(nothing was checked: ctest shows the entry as skipped, never as passed).
"""
import os
import re
import subprocess
import sys

NODE_CALLS = ('kvOpen', 'kvOpenAt', 'kvClose', 'importHandles')
BARE_FORMS = ('import_raw', 'psibase_proxy_kv_open', 'psibase_proxy_kv_open_impl')
STARTING = ('STARTING_OWN', 'STARTING_FAMILY')
FRAME = ('callFrame',)
NAMES = NODE_CALLS + BARE_FORMS + STARTING + FRAME

# Not looked at, and why. Every other *.rs file git tracks is.
OUT = {
    'rust/psibase/':
        'the library: where the calls are made and the closing type is',
    'rust/psibase_service/':
        "the library's handles kept during an action, bare in a fixed table "
        '(gofractally/psibase#2366), and its use of the two a service starts '
        'with (gofractally/psibase#3406)',
    'rust/psibase_macros/':
        'the service macro: it writes the stand-ins for the calls in a test '
        'built for the machine it runs on',
    'rust/cargo-psibase/':
        'the build tool: it names the imports it links, and holds the same '
        'stand-ins',
    'rust/node/':
        'the node, which answers the calls, and the modules its tests run '
        'to make them raw',
}

# A file's lines that keep a name: only a line that holds the marker.
ALLOWED = {
    'packages/user/Ipfs/query-service/src/apps.rs': (
        'no_store!(',
        "a test built for the machine it runs on, with no node: stand-ins for "
        "the node's calls, each of which ends the test"),
    'packages/system/Transact/service-rs/src/lib.rs': (
        'fn callFrame(',
        'the action itself'),
    'packages/system/MultiAuth/test-definer/service/src/lib.rs': (
        'transact::Wrapper::call().callFrame()',
        'a service of the tests that keeps what the action itself answers it, at '
        "every depth: what the library's question is held against"),
}

FIND = re.compile(r'(?<![A-Za-z0-9_])(?:%s)(?![A-Za-z0-9_])' % '|'.join(NAMES))
LINK_NAME = re.compile(r'(?<![A-Za-z0-9_])link_name\s*=')
RAW_STRING = re.compile(r'r(#*)"')
CHAR = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]{1,8}\}|[^\n])|[^\\'\n])'")


def looked_at(path):
    return path.endswith('.rs') and not any(path.startswith(out) for out in OUT)


def blank(text):
    return ''.join(c if c == '\n' else ' ' for c in text)


def is_name_char(c):
    return c.isalnum() or c == '_'


def code_and_strings(text):
    """`text` with its comments, strings and character literals turned into
    spaces (what is left is code, on the lines it was on), and what each
    string holds, by the place the string begins at."""
    out = []
    strings = {}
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
            strings[i] = text[i + 1:j]
            j = min(j + 1, n)
        elif c == 'r' and RAW_STRING.match(text, i) and (
                i == 0 or not is_name_char(text[i - 1])
                or (text[i - 1] == 'b' and (i == 1 or not is_name_char(text[i - 2])))):
            start = RAW_STRING.match(text, i)
            end = text.find('"' + start.group(1), start.end())
            strings[i] = text[start.end():n if end < 0 else end]
            j = n if end < 0 else end + 1 + len(start.group(1))
        elif c == "'" and CHAR.match(text, i):  # (otherwise a lifetime)
            j = CHAR.match(text, i).end()
        else:
            out.append(c)
            i += 1
            continue
        out.append(blank(text[i:j]))
        i = j
    return ''.join(out), strings


def hits(path, text):
    """(line number, line) of every line of `text` that names one of NAMES as
    code, or as the string of a link_name, and is not allowed for `path`."""
    marker = ALLOWED.get(path, (None, None))[0]
    lines = text.split('\n')
    code, strings = code_and_strings(text)
    numbers = set()
    for number, line in enumerate(code.split('\n'), 1):
        if FIND.search(line):
            numbers.add(number)
    # (reported on the line of `link_name`: its string may begin on the next,
    # and a comment may stand before it: in `code` a comment is spaces, and so
    # is a string, which is why the walk stops where a string begins)
    for found in LINK_NAME.finditer(code):
        begins = found.end()
        while (begins < len(code) and code[begins].isspace()
               and begins not in strings):
            begins += 1
        if strings.get(begins) in NAMES:
            numbers.add(code.count('\n', 0, found.start()) + 1)
    return [(number, lines[number - 1].strip()) for number in sorted(numbers)
            if not (marker and marker in lines[number - 1])]


def self_test():
    stand_ins = 'no_store!(abortMessage kvClose kvGet kvOpenAt kvScan psibase_proxy_kv_open);'
    two_lines = '#[link_name =\n    "kvOpen"]\nfn open_raw(db: u32) -> u32;'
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
        stand_ins,
        # the node's call that hands a service the numbers of its handles
        'let size = native_raw::importHandles(std::ptr::null_mut(), 0);',
        # the same imports under another name
        '#[link_name = "kvOpen"] fn open_raw(db: u32, p: *const u8, n: u32, mode: u32) -> u32;',
        '#[cfg_attr(target_family = "wasm", link_name = "kvClose")] fn shut(handle: u32);',
        '#[link_name = r"kvOpenAt"] fn open_at_raw(handle: u32) -> u32;',
        '#[link_name = r#"importHandles"#] fn numbers(dest: *mut u8, size: i32) -> i64;',
        two_lines,
        '#[link_name = "psibase_proxy_kv_open"] fn through_db(db: u32) -> u32;',
        # a comment between `link_name =` and its string
        '#[link_name = /* the node */ "kvOpen"] fn open_raw(db: u32) -> u32;',
        '#[link_name = // the node\n    "kvClose"]\nfn shut(handle: u32);',
        # the library's own ways to a bare handle
        'let bare = unsafe { KvHandle::import_raw(index) };',
        'unsafe { KvHandle::from_raw(KvHandle::import_raw(opened)) }',
        'let bare = unsafe { psibase::native::psibase_proxy_kv_open(db, p, 0, mode) };',
        'psibase_service::psibase_proxy_kv_open_impl(db, prefix, len, mode)',
        # the two handles a service starts with, by the library's names
        'let own = psibase::native_raw::KvHandle::STARTING_OWN;',
        'let family = unsafe { KvHandle::from_raw(native_raw::KvHandle::STARTING_FAMILY) };',
        # the frame of a call, asked of `transact` itself
        'let frame = psibase::services::transact::Wrapper::call().callFrame();',
        'if transact::Wrapper::call().callFrame().owner == Some(sender) {}',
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
        'let table = kvOpenAtlas(); my_kvOpen(); kvClosed();',
        "let quote = '\"'; // kvOpen",
        "fn f<'a>(text: &'a str) {} // kvClose",
        '/* a comment\n   of two lines: kvOpen */\nlet x = 1;',
        'let text = "a string\n   of two lines: kvClose";',
        # the closing forms, and names that only look like the refused ones
        'KvHandle::import(opened)',
        'export_handles(&[&handle]);',
        'let bytes = import_raw_bytes(); my_import_raw(); Box::from_raw(pointer);',
        'psibase_proxy_kv_open_impls(); my_psibase_proxy_kv_open();',
        'const STARTING_OWNER: u32 = 0; let x = MY_STARTING_FAMILY + STARTING_OWN_ROWS;',
        '// KvHandle::STARTING_OWN is the service\'s own rows',
        # a link_name of something else; one that is not code; the word elsewhere
        '#[link_name = "getuid"] fn uid() -> u32;',
        '#[link_name = "kvOpenAtlas"] fn atlas() -> u32;',
        '// #[link_name = "kvOpen"] fn open_raw(db: u32) -> u32;',
        'let text = "#[link_name = \\"kvOpen\\"]";',
        'let name = entry.link_name().into_owned();',
        'let mut link_name = x.replace("::", "");',
        # the library's question, and the action's name where it is not code
        'let frame = psibase_service::call_frame();',
        '/// What `transact::callFrame` answers this service',
        'let method = MethodNumber::from("callFrame");',
        'let frames = callFrames(); my_callFrame();',
    ]
    failed = [text for text in bad if len(hits('packages/a/src/lib.rs', text)) != 1]
    failed += [text for text in good if hits('packages/a/src/lib.rs', text)]
    # An allowed line is allowed in its own file only, and only that line.
    allowed = 'packages/user/Ipfs/query-service/src/apps.rs'
    if hits(allowed, stand_ins) or len(hits(allowed, bad[1])) != 1:
        failed.append('the allowed line')
    for allowed, (marker, _) in ALLOWED.items():
        if 'callFrame' in marker and (
                hits(allowed, marker) or len(hits('packages/a/src/lib.rs', marker)) != 1):
            failed.append('the line allowed in %s' % allowed)
    # A hit is reported on the line it is on.
    lines = 'let x = "\n";\n/* \n */ kvClose(h);\n'
    if hits('apps/a/src/lib.rs', lines) != [(4, '*/ kvClose(h);')]:
        failed.append('the line number')
    if hits('apps/a/src/lib.rs', two_lines) != [(1, '#[link_name =')]:
        failed.append('the line number of a link_name whose string is on the next line')
    # The folders: service code wherever it is; not the library, not the node.
    inside = [
        'packages/system/Db/service-rs/src/lib.rs',
        'apps/bitcoin/service/src/lib.rs',
        'examples/todo/service/src/lib.rs',
        'package-templates/basic-01/service/src/lib.rs',
        'experiments/eth-relay/src/lib.rs',
        'rust/test_package/service/src/lib.rs',
        'rust/test_contract/src/lib.rs',
        'rust/psibase_serviced/src/lib.rs',
        'a-folder-made-later/service/src/lib.rs',
    ]
    outside = [
        'rust/psibase/src/native.rs',
        'rust/psibase_service/src/lib.rs',
        'rust/psibase_macros/psibase-macros-lib/src/service_macro/mod.rs',
        'rust/cargo-psibase/src/link.rs',
        'rust/node/conformance/src/lib.rs',
        'packages/system/Db/src/Db.cpp',
    ]
    failed += ['looked at: %s' % path for path in inside if not looked_at(path)]
    failed += ['not looked at: %s' % path for path in outside if looked_at(path)]
    for text in failed:
        print('self-test: wrong answer for: %s' % text)
    if failed:
        return 1
    print('check-service-handles: self-test passed (%d lines refused, %d accepted, '
          '%d paths looked at, %d not)' % (len(bad), len(good), len(inside), len(outside)))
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
        print('check-service-handles: %s is not in a git checkout; nothing was checked'
              % source)
        return 3
    top = inside.stdout.decode('utf-8', 'replace').rstrip('\n')
    # -z: the names are divided by NUL, so a name may hold any other character.
    listed = subprocess.run(['git', '-C', top, 'ls-files', '-z', '--', '*.rs'],
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if listed.returncode != 0:
        sys.stderr.write(listed.stderr.decode('utf-8', 'replace'))
        print('check-service-handles: git ls-files failed; nothing was checked')
        return 2
    paths = [p for p in listed.stdout.decode('utf-8', 'replace').split('\0') if looked_at(p)]
    count = 0
    read = 0
    files = set()
    for path in sorted(paths):
        try:
            with open(os.path.join(top, path), encoding='utf-8', errors='replace') as f:
                text = f.read()
        except OSError:
            continue  # (tracked, and not in the working tree)
        read += 1
        for number, line in hits(path, text):
            print('%s:%d: %s' % (path, number, line))
            count += 1
            files.add(path)
    if count:
        print('check-service-handles: %d line(s) in %d file(s) name %s as code or as a '
              'link_name. A handle is opened through psibase::KvHandle, which closes it '
              'when it is dropped, and the frame of a call is asked of '
              'psibase_service::call_frame; see the head of this script.'
              % (count, len(files), ', '.join(NAMES)))
        return 1
    if not read:
        print('check-service-handles: no *.rs file to look at; nothing was checked')
        return 2
    print('check-service-handles: no Rust source outside the library and the node names %s '
          'as code or as a link_name (%d files read)' % (', '.join(NAMES), read))
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

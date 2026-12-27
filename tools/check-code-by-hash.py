#!/usr/bin/env python3
"""Code is named by its whole hash: no file names it by a short id unseen.

A claim names the code that checks it by the 32 bytes of that code's hash,
and nothing finds code by a shorter name (doc/consensus/claims-build.md,
"The whole hash"; gofractally/psibase#3275). The tree still holds the form
it had before: a name of 8 bytes for code, in names, in words, and in the
bytes that files no compiler reads form by hand. This check knows every
file that holds it, and fails on one it does not know.

WHAT IS LOOKED FOR, line by line:

  - the old names, in every file: NAMES below, as they are written;
  - the tool's command that prints an id of code, `code-id`, in every
    file: where it is called, said, described or made into a longer name;
  - the words that say "id" of code, in every file, in either case and
    with `id` or `ids`: the four of NARROW wherever they stand, and the
    three of WIDE where the same line, the line before it or the line
    after it holds a word for code (one of NEIGHBOURS);
  - the width a short name had, in every file: "8 bytes", "8-byte" or
    "16 hex" on a line that also says `code` or `checker`;
  - in the kinds of file no compiler reads (UNCOMPILED): a claim's first
    member read or written as `service` (`claim.service`,
    `claim["service"]`, a member `service` that holds `verify-...`, a
    member `service` with `rawData` as the member after it); the record's
    `aggregateFinality` as an account; the scripts' function that gives a
    key type's checker by its account; and the texts "8 zero bytes",
    "16-byte entries" and "16 hex digits". Where an interface is described
    in words (DESCRIBED), "8 bytes" and "16 hex" wherever they stand;
  - in the same kinds of file, WHAT A CLAIM IS GIVEN: a member `verifier`
    given 8 bytes (a helper that makes eight bytes of a number, a slice of
    8, a member declared 8 wide), an account's name (`verify-...`) or 16
    hex digits as text; and the width, "8 bytes", "8-byte" or "16 hex", on
    a line that says `claim` or `verifier` and no word for code;
  - in every file, in hex text: the 8 bytes of an account whose name
    begins `verify-` as the first member of a packed record of two
    (`0c000000`, the 8 bytes, `0c000000`): a claim packed in the form that
    left, or a key at rest, in a vector file or a fixture that no pattern
    of words can see; the same record with 8 zero bytes, which is a
    claim that names no service in that form, or another record of the
    same shape (an entry that may stay says which); and the same record
    with 8 bytes none of which is zero, which is what a claim of a
    transaction had there, the first 8 bytes of a hash, or again another
    record of the same shape;
  - in every source file: the method verifySys beside a member `service`,
    outside the one place of each language that forms that action
    (ONE_PLACE);
  - in the files written in C++ (CPP_KINDS), which nothing of this set
    compiles: where a claim is declared with its first member `service`,
    and the record's `aggregateFinality` declared as an account.

The check finds the forms in which this tree writes these things, and is
no proof that none is left: bytes written spaced, wrapped over lines,
split, as numbers, escaped or in base64 are not seen, nor the first 8
bytes of a hash where one of them is zero.

THE LIST. LISTED has every file that may still hold any of it, each with:

  - its KEEPER: this set, which takes a claim to the whole hash; the
    browser side, by the file's folder (BROWSER_SIDE); or FOLLOWS IN C++,
    for a file written in C++ that is to be mended and is the node
    program's, by its folder (follows_in_cpp): the node program written
    in C++ with its tools, and every test written in C++. Of the node
    programs only the Rust one is built now, so these are not this
    set's to mend: they follow, nothing waits for them, and each has
    its row in doc/consensus/cpp-follows.md. A SERVICE written in C++,
    and the service library it is built against, are this set's as a
    service in any language is: a chain of the Rust node program runs
    them (doc/consensus/claims-build.md, H.5, has the table);
  - the STEP that mends it (for what follows in C++, CPP_FOLLOWS);
  - its KIND. It FORMS OR SIGNS a claim: code of the file makes, signs,
    checks or carries a claim or the name of a claim's code, or is the
    test, the vector or the script of code that does; every file whose
    code holds an old name is of this kind. It SHOWS one: a page, or what
    feeds one, that shows a key's checker and forms no claim. It is A
    TEXT: only its words are found, in a document, in the description of
    an interface or in comments. Or it MAY STAY: what is found names no
    code by an id, and the entry says what it is instead, and gives each
    pattern with the number of its lines: one line more in that file
    fails.

A file that holds a pattern and is not listed fails. So does a listed file
that holds none any more, and one listed under a keeper that is not its
own (its folder's; for a file written in C++ that is to be mended, the
third): the list only shrinks, and it is always the truth.

usage: check-code-by-hash.py SOURCE_DIR            fails where the tree and the list differ
       check-code-by-hash.py --landing SOURCE_DIR  the same, and fails while the list holds a file
                                                   that forms or signs a claim, this set's or the
                                                   browser side's, or any entry of this set but
                                                   those that may stay. What follows in C++ is
                                                   passed over: it lands after
       check-code-by-hash.py --self-test           the patterns' and the list's own cases

Looked at: every file git tracks under SOURCE_DIR that git judges to be
text, as it is in the working tree. Not looked at: this script, which
holds every pattern.

Exit 3: SOURCE_DIR is not a git checkout, or git is not installed (nothing
was checked: ctest shows the entry as skipped, never as passed).
"""
import re
import subprocess
import sys

# The names an id of code had: the search the list began with, and the
# other names that go or are renamed with it. As they are written; a
# longer name that holds one matches too.
NAMES = [
    'code_id', 'claimed_code_id', 'CodeIdRow', 'CODE_ID_TABLE', 'codeIdTable',
    'CodeIdRefusal', 'bind_code_id', 'code_of_id', 'codeId', 'CodeId',
    'claimedCodeId', 'bindCodeId', 'code-id.json', 'ClaimIds', 'claim_ids',
    'claimIds', 'codeOfId',
    'verify_by_id', 'checker_id', 'checkerId', 'ZERO_ID', 'not_an_id',
    'CODE_BY_ID_HAS_TAIL_CALL', 'id_as_account',
]

# The words that say "id" of code, wherever they stand.
NARROW = ['id of the code', "code's id", 'code id', 'named by its id']

# The words that say "id" of many things (a request, a block, a row):
# asked only beside a word for code.
WIDE = ['by its id', 'an id is', 'whose id']
NEIGHBOURS = ['code', 'checker', 'claim', 'verif']

# The kinds of file no compiler reads: nothing fails to build when one of
# them still reads a claim's first member as `service`, or says 8 bytes.
UNCOMPILED = {'ts', 'tsx', 'mts', 'cts', 'js', 'jsx', 'mjs', 'cjs', 'py', 'sh',
              'json', 'wit', 'graphql'}
# Of those, the kinds that describe an interface in words.
DESCRIBED = {'wit', 'graphql'}
# The kinds of file that form an action in code.
SOURCE = {'rs', 'c', 'cc', 'cpp', 'h', 'hpp', 'ts', 'tsx', 'mts', 'cts', 'js',
          'jsx', 'mjs', 'cjs', 'py', 'sh'}

# The one place of each language that forms the entry action of a claim's
# code (claims-build.md, H.5).
ONE_PLACE = {
    'rust/psibase/src/service_entry.rs',
    'libraries/psibase/common/src/serviceEntry.cpp',
}

# The kinds of file written in C++.
CPP_KINDS = {'c', 'cc', 'cpp', 'h', 'hpp'}

THIS_SCRIPT = 'tools/check-code-by-hash.py'


def _phrase(phrase, before=''):
    """A phrase as whole words: in either case, and with `id` or `ids`."""
    words = re.escape(phrase).replace('id', 'ids?')
    return re.compile(r'(?<![A-Za-z])%s(?:%s)(?![A-Za-z])' % (before, words), re.IGNORECASE)


def _held(phrase):
    """The texts in small letters one of which a line holds where the phrase
    is found, with `id` or with `ids`."""
    return sorted({phrase, phrase.replace('id ', 'ids ')})


PAIR = 'service, then rawData'
ENTRY = 'verifySys beside a member service'
WIDTH = '8 bytes or 16 hex beside code'
# The tool's command that prints an id of code (`psibase code-id`), as it
# is written where it is called, said or made into a longer name.
COMMAND = 'code-id'
# What a claim's `verifier` is given where no compiler reads it.
EIGHT = 'verifier given 8 bytes'
NAMED = 'verifier given an account'
CLAIM_WIDTH = '8 bytes or 16 hex beside a claim'
# The 8 bytes of an account named `verify-...` before one member of bytes,
# packed, in hex.
PACKED = 'a verify- account packed before bytes'
# The same record with 8 zero bytes for the account: a claim that names no
# service in the form that left, and the shape of other records too.
PACKED_ZERO = 'eight zero bytes packed before bytes'
# The same record with 8 bytes none of which is zero: what a claim of a
# TRANSACTION had there, the first 8 bytes of a hash, which are any bytes.
# (An account's number, an offset or a count in that place has a zero byte
# in nearly every case, and a hash's first 8 bytes in about one of 32:
# that one is not seen.)
PACKED_ID = 'eight bytes, none of them zero, packed before bytes'
# A member `verifier` given 16 hex digits as text: 8 bytes, where a hash is
# 64 digits.
GIVEN_HEX = 'verifier given 16 hex digits'

# A member `service`, as it is written in a file no compiler reads: bare or
# in quotes, the quotes as they are or behind backslashes, then `:` or `=`.
_SERVICE = r"""(?<![A-Za-z0-9_])service\\*["']?\s*[:=]\s*"""

# (name; kinds of file, or None for every file; what a line is searched
# for; texts in small letters one of which every line it finds holds)
PATTERNS = [(name, None, re.compile(re.escape(name)), [name.lower()]) for name in NAMES]
PATTERNS += [(phrase, None, _phrase(phrase), _held(phrase)) for phrase in NARROW]
PATTERNS += [
    # Never inside a longer word (`unicode-ident`), and not the vector
    # file's name, which is one of NAMES.
    (COMMAND, None, re.compile(r'(?<![A-Za-z0-9_])code-id(?!\.json)(?![A-Za-z0-9_])'), ['code-id']),
]
PATTERNS += [
    ('claim.service', UNCOMPILED, re.compile(r'claim\.service(?![A-Za-z0-9_])'), ['claim.service']),
    ('claim["service"]', UNCOMPILED, re.compile(r"""claim\[["']service["']\]"""), ['claim[']),
    ('"service": "verify-', UNCOMPILED, re.compile(_SERVICE + r"""\\*["']verify-"""), ['verify-']),
    # A claim's two members, written out: `service`, and `rawData` as the
    # member after it (`service: account, rawData` is one case). An action
    # has `method` between the two.
    (PAIR, UNCOMPILED, re.compile(_SERVICE + r"""[^,{}]*,\s*\\*["']?rawData(?![A-Za-z0-9_])"""), ['rawdata']),
    # typed as an account, or holding an account's name where a hash is
    # 64 hex digits
    ('aggregateFinality as an account', UNCOMPILED, re.compile(
        r"""aggregateFinality["']?: ?(?:optional\(account\)|account(?![A-Za-z])|"(?![0-9a-fA-F]{64}")[^"]*")"""),
     ['aggregatefinality']),
    ('verifier_for_key_type', UNCOMPILED, re.compile(r'verifier_for_key_type'), ['verifier_for_key_type']),
    ('8 zero bytes', UNCOMPILED, re.compile(r'(?<![0-9])8 zero bytes', re.IGNORECASE), ['8 zero bytes']),
    ('16-byte entries', UNCOMPILED, re.compile(r'(?<![0-9])16-byte entr', re.IGNORECASE), ['16-byte entr']),
    ('16 hex digits', UNCOMPILED, re.compile(r'(?<![0-9])16 hex digits', re.IGNORECASE), ['16 hex']),
    ('8 bytes', DESCRIBED, re.compile(r'(?<![0-9])8 bytes', re.IGNORECASE), ['8 bytes']),
    ('16 hex', DESCRIBED, re.compile(r'(?<![0-9])16 hex', re.IGNORECASE), ['16 hex']),
]
PATTERNS += [
    # The value a member `verifier` is given, up to the comma that ends it
    # (a call's own commas are inside its brackets): it says `eight`, or
    # holds the number 8 by itself.
    (EIGHT, UNCOMPILED, re.compile(
        r"""(?<![A-Za-z0-9_])verifier\\*["']?\]?\s*[:=](?![:=>])(?:[^,;()]|\([^()]*\))*?(?:\([^()]*?)?"""
        r"""(?:[Ee]ight|(?<![0-9A-Za-z_.])8(?![0-9A-Za-z_]))"""), ['verifier']),
    (NAMED, UNCOMPILED, re.compile(
        r"""(?<![A-Za-z0-9_])verifier\\*["']?\s*[:=]\s*\\*["']verify-"""), ['verify-']),
    # Sixteen hex digits between quotes, no more and no fewer.
    (GIVEN_HEX, UNCOMPILED, re.compile(
        r"""(?<![A-Za-z0-9_])verifier\\*["']?\]?\s*[:=](?![:=>])\s*\\*["'][0-9a-fA-F]{16}\\*["']"""), ['verifier']),
    # Every account whose name begins `verify-` has the same three high
    # bytes, which stand last: e4 87 71.
    (PACKED, None, re.compile(r'0c000000[0-9a-f]{10}e487710c000000', re.IGNORECASE), ['e487710c000000']),
    (PACKED_ZERO, None, re.compile(r'0c000000(?:00){8}0c000000', re.IGNORECASE),
     ['0c00000000000000000000000c000000']),
    # Byte by byte from the offset: a zero digit is no zero byte.
    (PACKED_ID, None, re.compile(r'0c000000(?:(?!00)[0-9a-f]{2}){8}0c000000', re.IGNORECASE), ['0c000000']),
]
# Written in C++: the claim declared with an account as its first member,
# and the record's `aggregateFinality` declared as one. (`ClaimKey`, a key
# at rest, keeps `service`.)
DECLARED = 'a claim declared with service'
DECLARED_AGGREGATE = 'aggregateFinality declared an account'
PATTERNS += [
    (DECLARED, CPP_KINDS, re.compile(r'PSIO_REFLECT\(\s*Claim\s*,\s*service(?![A-Za-z0-9_])'), ['psio_reflect']),
    (DECLARED_AGGREGATE, CPP_KINDS, re.compile(
        r'optional<\s*(?:psibase::)?AccountNumber\s*>\s+aggregateFinality(?![A-Za-z0-9_])'), ['aggregatefinality']),
]
# The same pair with `rawData` on the line after `service`.
PAIR_BEGUN = re.compile(_SERVICE + r'[^,{}]*,\s*$')
PAIR_ENDED = re.compile(r"""^\s*\\*["']?rawData(?![A-Za-z0-9_])""")
# "named by its id" is a pattern of its own, above.
WIDE_PATTERNS = [(phrase, _phrase(phrase, before='(?<!named )'), _held(phrase)) for phrase in WIDE]
NEIGHBOUR = re.compile('|'.join(NEIGHBOURS), re.IGNORECASE)
VERIFY_SYS = re.compile(r'verifySys')
# The width a short name of code had, as bytes or as hex digits.
WIDTHS = ['8 bytes', '8-byte', '16 hex']
A_WIDTH = re.compile(r'(?<![0-9])(?:%s)' % '|'.join(WIDTHS), re.IGNORECASE)
OF_CODE = re.compile(r'code|checker', re.IGNORECASE)
OF_A_CLAIM = re.compile(r'claim|verifier', re.IGNORECASE)
MEMBER_SERVICE = re.compile(r"""(?:\.service(?![A-Za-z0-9_])|(?<![A-Za-z0-9_.])service["']?\s*[:=](?![:=]))""")


def kind_of(path):
    name = path.rsplit('/', 1)[-1]
    return name.rsplit('.', 1)[-1] if '.' in name else ''


_HELD = {}


def held_by(kind):
    """The texts in small letters one of which a line of a file of this kind
    holds where anything is found on it. Most lines hold none, and so do
    most files: those are not searched pattern by pattern."""
    if kind not in _HELD:
        held = set()
        for name, kinds, pattern, texts in PATTERNS:
            if kinds is None or kind in kinds:
                held.update(texts)
        for name, pattern, texts in WIDE_PATTERNS:
            held.update(texts)
        held.update(WIDTHS)
        if kind in SOURCE:
            held.add('verifysys')
        _HELD[kind] = sorted(held)
    return _HELD[kind]


def may_hold(path, text):
    """False where nothing can be found in a file of this text."""
    text = text.lower()
    return any(held in text for held in held_by(kind_of(path)))


def found_in(path, lines, every_line=False):
    """What the lines of one file hold: {the pattern's name: the number of
    its lines}. `every_line` searches each line pattern by pattern, as the
    unit does to hold the shorter way to the same answer."""
    kind = kind_of(path)
    held = held_by(kind)
    found = {}

    def count(name):
        found[name] = found.get(name, 0) + 1

    for at, line in enumerate(lines):
        if not every_line:
            small = line.lower()
            if not any(text in small for text in held):
                continue
        for name, kinds, pattern, texts in PATTERNS:
            if (kinds is None or kind in kinds) and pattern.search(line):
                count(name)
        if kind in UNCOMPILED and at > 0 and PAIR_ENDED.search(line) and PAIR_BEGUN.search(lines[at - 1]):
            count(PAIR)
        if A_WIDTH.search(line):
            if OF_CODE.search(line):
                count(WIDTH)
            elif kind in UNCOMPILED and OF_A_CLAIM.search(line):
                count(CLAIM_WIDTH)
        beside = lines[max(0, at - 1):at + 2]
        for name, pattern, texts in WIDE_PATTERNS:
            if pattern.search(line) and any(NEIGHBOUR.search(near) for near in beside):
                count(name)
        if (kind in SOURCE and path not in ONE_PLACE and VERIFY_SYS.search(line)
                and any(MEMBER_SERVICE.search(near) for near in beside)):
            count(ENTRY)
    return found


# ---- the list ----

# Keepers.
SET = 'this set'
BROWSER = 'the browser side'
CPP = 'follows in C++'
# The step of what follows in C++: it says what follows.
CPP_FOLLOWS = 'the node program written in C++, its tools and the tests written in C++'
# What follows in C++, by folder: the node program written in C++, the
# tester and the tools built with it, and the test services.
CPP_NODE_SIDE = (
    'doc/verify-sig/',
    'libraries/net/',
    'libraries/psibase/native/',
    'libraries/psibase/tester/',
    'packages/psibase_tests/',
    'programs/',
)
# A folder of tests, wherever it is: a test written in C++ runs under the
# tester of the node program written in C++.
CPP_TEST_FOLDERS = ('/test/', '/tests/')
# The C++ form of a service that the package set builds from its Rust
# form: no chain runs it.
CPP_FORM_NOT_PACKAGED = ('packages/system/Producers/src/Producers.cpp',)
# What the browser side keeps, by folder: the browser's hosts and the pages
# that show a key's checker, the pages' shared library, and the terminal's
# signer with the two crates beside it. Every other folder is this set's.
BROWSER_SIDE = (
    'packages/shared-ui/',
    'packages/system/Accounts/',
    'packages/system/AuthDelegate/ui/',
    'packages/system/AuthSig/ui/',
    'packages/system/MultiAuth/ui/',
    'packages/user/Home/',
    'packages/user/Host/',
    'packages/user/Hosts/',
    'packages/user/KeyRoots/',
    'packages/user/Profiles/',
    'packages/user/Supervisor/',
    'packages/user/Vault/',
    'rust/clpsi/',
    'rust/psibase_broker/',
    'rust/psibase_vault/',
)
# Kinds.
FORMS, SHOWS, TEXT, STAYS = 'forms or signs a claim', 'shows a claim', 'a text', 'may stay'
KINDS = (FORMS, SHOWS, TEXT, STAYS)


def follows_in_cpp(path):
    """Whether a file written in C++ is the node program's, a tool's or a
    test's: what is not is a service or the service library."""
    return (path.startswith(CPP_NODE_SIDE) or path in CPP_FORM_NOT_PACKAGED
            or any(folder in path for folder in CPP_TEST_FOLDERS))


def keeper_of(path, kind=None):
    """Who keeps a file's entry of this kind: its folder's keeper, but for
    a file written in C++ that is to be mended and is no service's, which
    follows in C++."""
    if path.startswith(BROWSER_SIDE):
        return BROWSER
    if kind != STAYS and kind_of(path) in CPP_KINDS and follows_in_cpp(path):
        return CPP
    return SET


def listed(keeper, step, kind, paths, why=None):
    """Entries of one keeper, step and kind: `paths` is one path a line. For
    the kind that may stay, a line is the path and then each pattern with
    the number of its lines, as `pattern=lines`, divided by two spaces."""
    assert kind in KINDS, kind
    assert (kind == STAYS) == (why is not None), 'an entry that may stay gives its reason, and no other does'
    assert (keeper == CPP) == (step == CPP_FOLLOWS), 'what follows in C++ says so as its step, and nothing else does'
    entries = {}
    for line in paths.strip().splitlines():
        parts = [part.strip() for part in line.strip().split('  ') if part.strip()]
        if not parts:
            continue
        counts = None
        if kind == STAYS:
            counts = {}
            for part in parts[1:]:
                name, lines = part.rsplit('=', 1)
                counts[name] = int(lines)
            assert counts, parts[0] + ': an entry that may stay names its patterns and their lines'
        else:
            assert len(parts) == 1, line
        assert parts[0] not in entries, parts[0]
        entries[parts[0]] = (keeper, step, kind, why, counts)
    return entries


def together(*groups):
    entries = {}
    for group in groups:
        for path, entry in group.items():
            assert path not in entries, path + ' is listed twice'
            entries[path] = entry
    return entries


# Why an entry may stay: what its lines speak of, which is no name of code.
CHAIN = "the id is a chain's, a channel's or a block's"
FILE = "the id is a file's: a set of state changes, stored content"
REQUEST = "the id is a request's, a relayed transaction's or a passkey's"
STAGED = "the id is a staged upload's, a number its sender picks"
ELEMENT = 'an element of a page: <code id=...>'
WIDE_OF = ("the width is another thing's: an account's number, a size, a record's members, "
           'a label, a code of letters')
STAGED_AND_WIDE = "the id is a staged upload's, and the 8 bytes are an account's number"
REQUEST_AND_WIDE = "the id is a request's, and the 8 bytes are a token name's"
KEY = ('a key at rest: `service` beside `rawData` names the type of a key, and no code '
       '(doc/consensus/claims-build.md, H.2)')
BEFORE = ('the case of a claim in the form before the whole hash, which every reader refuses: '
          'the vectors say the width that left, on purpose')
WIDE_OF_AND_BEFORE = "the 8 bytes are an account's number; and " + BEFORE
BEFORE_HELD = BEFORE + '; and those cases hold the claim packed in that form'
ROW_OF_AN_ACCOUNT = ("the 8 bytes are an account's number in a row of code entries: the account 0, which "
                     'the cases refuse, and the account of the greatest number; no claim')
TWINS = ("the 8 zero bytes are a producer's name, the account 0, before its claim, and the claim is of "
         '32 bytes; and `service` names the verify services whose actions the file describes: no claim '
         'in the form that left')
MODULE_OF = ('the name is the verify service a signer module is for, the type of a key at rest: the '
             "tools find the module's folder by it and compare it with the type asked for; no claim's "
             'code is made from it or compared with it')

LISTED = together(
    listed(SET, 'Hc', FORMS, '''
        doc/consensus/vectors/block-sections.json
        doc/consensus/vectors/candidate-key.json
        doc/consensus/vectors/claim-without-service.json
        doc/consensus/vectors/claim_code_vectors.py
        doc/consensus/vectors/code-id.json
        doc/consensus/vectors/consensus-change.json
        doc/consensus/vectors/consensus-finality.json
        doc/consensus/vectors/delta-attest-rules.json
        doc/consensus/vectors/delta-attest-rules.py
        doc/consensus/vectors/join-fallback.json
        doc/consensus/vectors/leaving.json
        doc/consensus/vectors/peer-messages.json
        packages/local/XAdmin/ui/e2e/production-walk.mjs
        packages/local/XAdmin/ui/src/lib/vault-key.ts
        packages/local/XAdmin/ui/test/create-flow.test.mjs
        packages/local/XAdmin/ui/wasm/src/lib.rs
        packages/system/AuthSig/cli-view/src/lib.rs
        packages/system/AuthSig/cli-view/tests/screen.rs
        packages/system/AuthSig/client-plugin/src/lib.rs
        packages/system/AuthSig/client-plugin/tests/checkers.rs
        packages/system/AuthSig/client-plugin/tests/common/mod.rs
        packages/system/AuthSig/client-plugin/tests/status.rs
        packages/system/AuthSig/plugin/src/helpers.rs
        packages/system/AuthSig/plugin/src/lib.rs
        packages/system/AuthSig/plugin/src/signer.rs
        packages/system/AuthSig/plugin/src/status.rs
        packages/system/AuthSig/plugin/src/types.rs
        packages/system/AuthSig/record/tests/common/mod.rs
        packages/system/AuthSig/service-rs/src/lib.rs
        packages/system/AuthSig/test/vectors/record-pql.json
        packages/system/Credentials/plugin/src/claim.rs
        packages/system/Credentials/service/src/lib.rs
        packages/system/MultiAuth/client-plugin/src/lib.rs
        packages/system/MultiAuth/client-plugin/tests/checkers.rs
        packages/system/MultiAuth/client-plugin/tests/new_keys.rs
        packages/system/MultiAuth/client-plugin/tests/reads.rs
        packages/system/MultiAuth/plugin/src/lib.rs
        packages/system/MultiAuth/plugin/src/logic.rs
        packages/system/MultiAuth/plugin/tests/logic.rs
        packages/system/MultiAuth/query-service/src/lib.rs
        packages/system/MultiAuth/service/src/lib.rs
        packages/system/MultiAuth/service/src/tests.rs
        packages/system/MultiAuth/service/src/tests/queries.rs
        packages/system/Producers/service-rs/src/lib.rs
        packages/system/Producers/test/candidate-key.json
        packages/system/Transact/plugin/admin/src/helpers.rs
        packages/system/Transact/plugin/query-auth/src/sign_in.rs
        packages/system/Transact/plugin/shared/packed_claim.rs
        packages/system/Transact/plugin/transact/src/lib.rs
        packages/system/VerifyFalcon/service/src/tests.rs
        packages/system/VerifyMlDsa/service/src/tests.rs
        packages/system/VerifyP384/service/src/tests.rs
        packages/system/VirtualServer/service/src/lib.rs
        packages/user/Bridge/live/two-chains.sh
        packages/user/Ipfs/service/src/tests/deploy.rs
        packages/user/Relay/live/two-chains.sh
        packages/user/Relay/verify/src/lib.rs
        programs/psinode/tests/cross_engine.py
        programs/psinode/tests/psibase.py
        programs/psinode/tests/psinode.py
        programs/psinode/tests/test_block_signing.py
        programs/psinode/tests/test_consensus_record.py
        programs/psinode/tests/test_crash.py
        programs/psinode/tests/test_psibase.py
        programs/psinode/tests/test_psibase_types.py
        programs/psinode/tests/test_signer_claims.py
        programs/psinode/tests/test_snapshot.py
        programs/psinode/tests/test_vault.py
        rust/node/psinode-config/capture/log_capture.py
        rust/node/psinode-difftest/capture/capture_chain.py
        rust/node/psinode-http/live/http_diff.py
        rust/node/psinode-native/src/block_context.rs
        rust/node/psinode-native/src/claim_memory.rs
        rust/node/psinode-native/src/db_mode.rs
        rust/node/psinode-native/src/execution_context.rs
        rust/node/psinode-native/src/native_functions.rs
        rust/node/psinode-native/src/transaction_context.rs
        rust/node/psinode-native/tests/claim_gas_checkers.rs
        rust/node/psinode-native/tests/data/index-block-vectors.txt
        rust/node/psinode-native/tests/index_threads.rs
        rust/node/psinode-native/tests/native_functions.rs
        rust/node/psinode-native/tests/nested_check_reuse.rs
        rust/node/psinode-native/tests/nested_reuse/mod.rs
        rust/node/psinode-native/tests/state_deltas.rs
        rust/node/psinode-native/tests/system_services.rs
        rust/node/psinode-native/tests/tail_calls.rs
        rust/node/psinode-prover/capture/prover_check.py
        rust/node/psinode-prover/fixtures/keys.json
        rust/node/psinode-prover/fixtures/prover-check.json
        rust/node/psinode/live/bank_bench.py
        rust/node/psinode/live/delta_attest_live.py
        rust/node/psinode/live/relay_line_live.py
        rust/node/psinode/tests/consensus_sim/harness.rs
        rust/node/psitest/compare.py
        rust/node/psitest/src/host.rs
        rust/node/psitest/tests/reject_callback.rs
        rust/node/psitest/tests/run_action.rs
        rust/psibase/src/claims.rs
        rust/psibase/src/native_tables.rs
        rust/psibase/tests/claims_vectors.rs
        rust/psibase/tests/id_as_account.rs
        tools/roles-demo/roles-demo-check.sh
        tools/roles-demo/roles-demo.sh
    '''),
    listed(SET, 'Hc', TEXT, '''
        NEXT.md
        doc/consensus/claims-build.md
        doc/consensus/claims.md
        doc/consensus/cpp-follows.md
        doc/consensus/service-count.md
        doc/consensus/state-deltas.md
        doc/consensus/storage-billing.md
        doc/consensus/tail-calls.md
        doc/consensus/vectors/README.md
        doc/consensus/vectors/claim-code-run.json
        doc/consensus/vectors/claim-code.json
        doc/src/development/front-ends/reference/external.md
        doc/src/run-infrastructure/cli/psibase.md
        doc/src/specifications/app-architecture/client-plugins/hosts.md
        packages/local/XAdmin/ui/src/lib/open-signup.ts
        packages/local/XAdmin/ui/wasm/wit/world.wit
        packages/system/AuthSig/client-plugin/api/schema.graphql
        packages/system/AuthSig/client-plugin/api/src/lib.rs
        packages/system/AuthSig/client-plugin/api/src/live.rs
        packages/system/AuthSig/client-plugin/tests/callers.rs
        packages/system/AuthSig/client-plugin/tests/live.rs
        packages/system/AuthSig/client-plugin/tests/record.rs
        packages/system/AuthSig/plugin/wit/world.wit
        packages/system/AuthSig/record/src/lib.rs
        packages/system/AuthSig/record/src/lists.rs
        packages/system/AuthSig/record/tests/lists.rs
        packages/system/Credentials/plugin/src/lib.rs
        packages/system/MultiAuth/client-plugin/api/src/lib.rs
        packages/system/MultiAuth/plugin/wit/deps/supervisor-roles.wit
        packages/system/MultiAuth/plugin/wit/world.wit
        packages/system/Producers/plugin/wit/world.wit
        packages/system/Transact/plugin/query-auth/src/lib.rs
        packages/system/Transact/plugin/query-auth/wit/impl.wit
        packages/system/Transact/plugin/transact/wit/world.wit
        packages/system/VirtualServer/service/src/tests/chain.rs
        packages/user/Relay/carrier/src/main.rs
        packages/user/Relay/core/src/lib.rs
        packages/user/Relay/testing/src/lib.rs
        rust/cargo-psibase/src/main.rs
        rust/node/conformance/asker/src/lib.rs
        rust/node/psinode-native/src/vm_engine.rs
        rust/node/psinode-prover/src/prover.rs
        rust/node/psinode/tests/consensus_sim/named_block.rs
        rust/node/psizam/src/admission/mod.rs
        rust/node/psizam/tests/claim_code.rs
        rust/node/psizam/tests/sections_the_engine_reads.rs
        rust/psibase-load/src/bin/psibase-bank.rs
        rust/psibase/tests/wif.rs
        rust/psibase_client_plugin/src/host.rs
        tools/schema-docs/page/tokens.client.schema.graphql
    '''),
    listed(SET, 'none', STAYS, '''
        rust/node/psinode-options/capture/config_check.py  service, then rawData=1
        rust/node/psinode-options/capture/config_corpus.py  "service": "verify-=6  service, then rawData=2
        rust/node/psinode-options/fixtures/config-check.json  "service": "verify-=18  service, then rawData=17
        rust/node/psinode-options/fixtures/config-corpus.json  "service": "verify-=30  service, then rawData=29
    ''', why=KEY),
    listed(SET, 'none', STAYS, '''
        tools/schema-docs/page/docs.js  code id=1
    ''', why=ELEMENT),
    listed(SET, 'none', STAYS, '''
        doc/consensus/header-v2.md  whose id=1
        libraries/net/include/psibase/ConsensusRecord.hpp  named by its id=1
        packages/user/Bridge/cli-view/tests/screen.rs  named by its id=2
        packages/user/Bridge/client-plugin/api/src/lib.rs  named by its id=1
        packages/user/Bridge/client-plugin/src/lib.rs  named by its id=1
        packages/user/Bridge/client-plugin/tests/bridge.rs  named by its id=1
        packages/user/Bridge/ui/src/app.test.tsx  named by its id=2
        packages/user/Bridge/ui/src/lib/words.test.ts  named by its id=1
        packages/user/Relay/client-plugin/src/lib.rs  named by its id=3
        packages/user/Relay/service/src/lib.rs  whose id=1
        rust/node/psinode/src/consensus_record.rs  named by its id=1
    ''', why=CHAIN),
    listed(SET, 'none', STAYS, '''
        libraries/psibase/native/src/stateDelta.cpp  named by its id=1
        packages/user/Ipfs/client-plugin/tests/apps.rs  not_an_id=3
        packages/user/Ipfs/core/src/lib.rs  by its id=1
        rust/node/psinode-native/src/state_delta_set.rs  named by its id=1
    ''', why=FILE),
    listed(SET, 'none', STAYS, '''
        doc/consensus/block-stream.md  whose id=1
    ''', why=REQUEST),
    listed(SET, 'none', STAYS, '''
        tools/schema-docs/page/tokens.docs.js  8 bytes or 16 hex beside code=1  by its id=1
        tools/schema-docs/page/tokens.docs.json  8 bytes or 16 hex beside code=1  by its id=1
    ''', why=REQUEST_AND_WIDE),
    listed(SET, 'none', STAYS, '''
        packages/system/SetCode/src/SetCode.cpp  code id=1
    ''', why=STAGED),
    listed(SET, 'none', STAYS, '''
        packages/system/SetCode/service-rs/src/lib.rs  8 bytes or 16 hex beside code=1  code id=1
    ''', why=STAGED_AND_WIDE),
    listed(SET, 'none', STAYS, '''
        doc/consensus/vectors/checkers.json  8 bytes or 16 hex beside code=1
        doc/consensus/vectors/claim-gas.json  8 bytes or 16 hex beside code=1
        doc/migrations/2026-11-fracpack-to-pssz/pssz-conversion.md  8 bytes or 16 hex beside code=1
        doc/rust-node-port-plan.md  8 bytes or 16 hex beside code=2
        doc/src/specifications/app-architecture/client-plugins/handoff.md  8 bytes or 16 hex beside code=1
        packages/system/SetCode/include/services/system/SetCode.hpp  8 bytes or 16 hex beside code=1
        packages/user/Ipfs/APP.md  8 bytes or 16 hex beside code=1
        packages/user/Tokens/docs/tokens.md  8 bytes or 16 hex beside code=1
        rust/node/psizam/tests/engine.rs  8 bytes or 16 hex beside code=2
        rust/psibase/src/app_deploy.rs  8 bytes or 16 hex beside code=1
        tools/check-stored-modules.py  8 bytes or 16 hex beside code=2
    ''', why=WIDE_OF),
    listed(SET, 'none', STAYS, '''
        doc/consensus/vectors/signed-transaction.json  8 bytes or 16 hex beside a claim=1  eight bytes, none of them zero, packed before bytes=6
    ''', why=BEFORE_HELD),
    listed(SET, 'none', STAYS, '''
        doc/consensus/vectors/code-entries.json  eight zero bytes packed before bytes=7  eight bytes, none of them zero, packed before bytes=1
    ''', why=ROW_OF_AN_ACCOUNT),
    listed(SET, 'none', STAYS, '''
        doc/consensus/vectors/claim_vectors.py  8 bytes or 16 hex beside code=1  8 bytes or 16 hex beside a claim=1
    ''', why=WIDE_OF_AND_BEFORE),
    listed(SET, 'none', STAYS, '''
        libraries/psibase/common/tests/rust-twins.json  eight zero bytes packed before bytes=2  "service": "verify-=4
    ''', why=TWINS),
    listed(SET, 'none', STAYS, '''
        packages/system/VerifyP384/listing/signer-vectors.json  verifier given an account=1
    ''', why=MODULE_OF),
    listed(SET, 'Hc', FORMS, '''
        libraries/psibase/common/include/psibase/block.hpp
        libraries/psibase/common/include/psibase/checker.hpp
        libraries/psibase/common/include/psibase/claims.hpp
        libraries/psibase/service/src/callInto.cpp
        packages/local/XAdmin/src/Handover.cpp
        packages/local/XKeys/include/services/local/VaultSign.hpp
        packages/local/XKeys/src/XKeys.cpp
        packages/local/XRun/src/XRun.cpp
        packages/local/XSignup/src/XSignup.cpp
        packages/system/AuthSig/src/RAuthSig.cpp
        packages/system/Transact/src/RTransact.cpp
    '''),
    listed(SET, 'Hc', TEXT, '''
        libraries/psibase/common/include/psibase/nativeTables.hpp
    '''),
    listed(CPP, CPP_FOLLOWS, FORMS, '''
        doc/verify-sig/diff/gen_cases.cpp
        doc/verify-sig/gen/gen.cpp
        libraries/psibase/common/tests/claims_vectors.cpp
        libraries/psibase/native/src/TransactionContext.cpp
        libraries/psibase/tester/include/psibase/tester.hpp
        libraries/psibase/tester/src/tester.cpp
        packages/local/XKeys/test/XKeys-test.cpp
        packages/local/XKeys/test/XKeysCaller.hpp
        packages/psibase_tests/include/services/test/CheckerAsker.hpp
        packages/psibase_tests/src/CheckerAsker.cpp
        packages/psibase_tests/src/CredResThief.cpp
        packages/psibase_tests/test/test_checker_accepts.cpp
        packages/psibase_tests/test/test_service_count.cpp
        packages/psibase_tests/test/test_verifier_differential.cpp
        packages/psibase_tests/test/test_verifier_keys.cpp
        packages/system/AuthSig/test/src/AuthSig-pql-test.cpp
        packages/system/Db/test/StoredRowVectors.hpp
        packages/system/Producers/src/Producers.cpp
        packages/system/SetCode/test/RSetCode-test.cpp
        packages/system/Transact/test/Transact-test.cpp
        packages/user/CommonApi/test/CommonApi-test.cpp
        programs/snapshot/LightValidator.hpp
        programs/snapshot/load-snapshot.cpp
    '''),
    listed(CPP, CPP_FOLLOWS, TEXT, '''
        doc/verify-sig/lean/VerifySig.cpp
        libraries/net/test/test_snapshot_tools.cpp
        packages/local/XSignup/test/XSignup-test.cpp
        packages/system/AuthSig/test/src/AuthSig-control-test.cpp
        packages/system/Transact/test/VerifyFlagsService.cpp
    '''),
    listed(BROWSER, 'Hc', FORMS, '''
        packages/user/Supervisor/ui/e2e/client-host.mjs
        packages/user/Supervisor/ui/src/auth-record.test.ts
        packages/user/Supervisor/ui/src/auth-record.ts
        packages/user/Supervisor/ui/src/host-submit.test.ts
        packages/user/Supervisor/ui/src/host/answers.applied.fixture.json
        packages/user/Supervisor/ui/src/host/answers.refused.fixture.json
        packages/user/Supervisor/ui/src/host/consent.ts
        packages/user/Supervisor/ui/src/host/evidence.test.ts
        packages/user/Supervisor/ui/src/host/inclusion-proof.ts
        packages/user/Supervisor/ui/src/host/key-ids.test.ts
        packages/user/Supervisor/ui/src/host/key-ids.ts
        packages/user/Supervisor/ui/src/host/publish-roots-doors.test.ts
        packages/user/Supervisor/ui/src/host/publish-roots-doors.ts
        packages/user/Supervisor/ui/src/host/publish-roots.test.ts
        packages/user/Supervisor/ui/src/host/publish-roots.ts
        packages/user/Supervisor/ui/src/host/signed-rows.ts
        packages/user/Supervisor/ui/src/host/transaction-vectors.test.ts
        packages/user/Supervisor/ui/src/host/transaction.ts
        packages/user/Supervisor/ui/src/plugin/checkers-request.test.ts
        packages/user/Supervisor/ui/src/plugin/empty-bytes.test.ts
        packages/user/Supervisor/ui/src/plugin/plugin-host.ts
        packages/user/Supervisor/ui/src/sign-in/device-record.test.ts
        packages/user/Supervisor/ui/src/sign-in/device.ts
        packages/user/Supervisor/ui/src/sign-in/owner-tx.test.ts
        packages/user/Supervisor/ui/src/sign-in/owner-tx.ts
        packages/user/Supervisor/ui/src/stored-checker.ts
        packages/user/Supervisor/ui/src/supervisor.ts
        packages/user/Vault/ui/src/passkey/checker-label.test.ts
        packages/user/Vault/ui/src/passkey/invite.test.ts
        packages/user/Vault/ui/src/passkey/invite.ts
        packages/user/Vault/ui/src/passkey/new-form.testkit.ts
        packages/user/Vault/ui/src/passkey/signing.test.ts
        packages/user/Vault/ui/src/passkey/signing.ts
        packages/user/Vault/ui/src/passkey/signup.test.ts
        packages/user/Vault/ui/src/passkey/signup.ts
        rust/clpsi/src/checker.rs
        rust/clpsi/src/checkers.rs
        rust/clpsi/src/driver.rs
        rust/clpsi/src/main.rs
        rust/clpsi/tests/checkers_command.rs
        rust/clpsi/tests/checkers_on_node.mjs
        rust/clpsi/tests/new_form_walk.py
    '''),
    # Listed at first for step 5m, as files that only show a claim or say
    # an id in a text. Each holds the width of a checker IN CODE: it refuses
    # or throws at a checker that is not 8 bytes, or not 16 hex digits. From
    # the width on it stops where it seemed only to show, so the landing
    # waits for these three as for a file that forms a claim.
    listed(BROWSER, 'Hc', FORMS, '''
        packages/system/AuthSig/ui/site/security-data.js
        packages/user/Home/ui/src/roles-core.ts
        packages/user/Supervisor/ui/src/host/roles-wire.ts
    '''),
    listed(BROWSER, '5m', SHOWS, '''
        packages/system/Accounts/ui/src/panels-mock.ts
        packages/system/MultiAuth/ui/new/account-page/key-member.test.ts
        packages/system/MultiAuth/ui/new/account-page/security.test.ts
        packages/user/Home/ui/e2e/roles.mjs
        packages/user/Home/ui/src/roles-core.test.ts
        packages/user/Home/ui/src/roles-hooks.test.ts
        packages/user/Supervisor/ui/src/host/roles-wire.test.ts
    '''),
    listed(BROWSER, '5m', TEXT, '''
        packages/shared-ui/lib/fingerprint.ts
        packages/system/AuthSig/ui/e2e/account-page.mjs
        packages/system/AuthSig/ui/e2e/security-mock.mjs
        packages/system/AuthSig/ui/site/hooks.js
        packages/system/MultiAuth/ui/e2e/shared-account.mjs
        packages/system/MultiAuth/ui/new/src/account-hooks.js
        packages/user/Home/ui/src/roles-hooks.ts
    '''),
    listed(BROWSER, 'Hc', TEXT, '''
        packages/user/Host/plugin/types/wit/world.wit
        packages/user/Supervisor/ui/src/queries/record.graphql
        packages/user/Vault/ui/src/passkey/account-keys.ts
        rust/clpsi/README.md
    '''),
    listed(BROWSER, 'none', STAYS, '''
        packages/user/Vault/ui/src/passkey/secret-key.test.ts  whose id=1
    ''', why=CHAIN),
    listed(BROWSER, 'none', STAYS, '''
        packages/user/Supervisor/ui/e2e/manage-keys.mjs  named by its id=1
        packages/user/Supervisor/ui/e2e/request-record.plants.mjs  an id is=1
    ''', why=REQUEST),
    listed(BROWSER, 'none', STAYS, '''
        packages/user/Home/ui/src/intro-wire.ts  16 hex digits=1
    ''', why=WIDE_OF),
)


def _shown(counts):
    return ', '.join('%s: %d' % (name, counts[name]) for name in sorted(counts))


def judge(found, entries, landing=False):
    """What is wrong between what the files hold (`found`: {path: {pattern:
    lines}}, files that hold nothing left out) and the list: a line each."""
    wrong = []
    for path in sorted(found):
        if path not in entries:
            wrong.append('%s: not on the list (%s)' % (path, _shown(found[path])))
    for path in sorted(entries):
        keeper, step, kind, why, counts = entries[path]
        if keeper != keeper_of(path, kind):
            wrong.append('%s: listed as kept by %s, and it is kept by %s' % (path, keeper, keeper_of(path, kind)))
        if path not in found:
            wrong.append('%s: listed, and holds no pattern any more: its entry goes' % path)
        elif kind == STAYS and found[path] != counts:
            wrong.append('%s: may stay with (%s), and holds (%s)' % (path, _shown(counts), _shown(found[path])))
        if not landing or keeper == CPP:
            # (what follows in C++ lands after: the landing passes over it)
            continue
        if kind == FORMS:
            wrong.append('%s: %s and is still listed (keeper: %s; step %s)' % (path, kind, keeper, step))
        elif keeper == SET and kind != STAYS:
            wrong.append('%s: %s, is of this set and is still listed (step %s)' % (path, kind, step))
    return wrong


# ---- the unit ----

def self_test():
    failed = []

    def holds(path, text, expected, what):
        got = found_in(path, text.split('\n'))
        if got != expected:
            failed.append('%s: %r in %s gives %r, not %r' % (what, text, path, got, expected))
        if found_in(path, text.split('\n'), every_line=True) != got or bool(got) > may_hold(path, text):
            failed.append('%s: %r in %s is passed over by the shorter way' % (what, text, path))

    # Every old name, alone on a line and inside a longer line. (A longer
    # name that holds a shorter one is found under both.)
    for name in NAMES:
        expected = {other: 1 for other in NAMES if other in name}
        holds('a/b.rs', name, expected, 'an old name')
        holds('a/b.md', 'let x = %s(y);' % name, expected, 'an old name in a line')
    holds('a/b.rs', 'the hash of the code', {}, 'no old name')
    holds('a/b.rs', 'verify_by_hash, checker_hash, ZERO_HASH, not_a_hash, ClaimHashes, codeHash', {},
          'the new names')

    # The four phrases, wherever they stand: either case, a plural, and
    # never inside another word.
    for phrase in NARROW:
        holds('a/b.rs', '// the %s is read' % phrase, {phrase: 1}, 'a phrase')
        holds('a/b.md', phrase.upper(), {phrase: 1}, 'a phrase in capitals')
        holds('a/b.ts', phrase.replace('id', 'ids'), {phrase: 1}, 'a phrase, plural')
    holds('a/b.md', 'open it in the vscode ide', {}, 'a word that only holds the letters')
    holds('a/b.md', 're-encode identically', {}, 'a word that only holds the letters')
    holds('a/b.md', 'the code identifier', {}, 'a longer word after the phrase')
    holds('a/b.md', "the barcode's id", {}, 'a longer word before the phrase')

    # The three wider phrases: only beside a word for code.
    for phrase in WIDE:
        for word in NEIGHBOURS:
            holds('a/b.rs', 'the %s, %s short' % (word, phrase), {phrase: 1}, 'a wide phrase, the word on its line')
            holds('a/b.rs', 'a %s\n%s\nnothing' % (word, phrase), {phrase: 1}, 'a wide phrase, the word a line before')
            holds('a/b.rs', 'nothing\n%s\na %s' % (phrase, word), {phrase: 1}, 'a wide phrase, the word a line after')
            holds('a/b.rs', 'a %s\nnothing\n%s\nnothing\na %s' % (word, phrase, word), {},
                  'a wide phrase, the word two lines away')
        holds('a/b.rs', 'a request, %s' % phrase, {}, 'a wide phrase alone')
        holds('a/b.rs', 'a block %s and a row' % phrase, {}, 'a wide phrase alone')
        holds('a/b.rs', 'a CLAIM %s' % phrase.upper(), {phrase: 1}, 'a wide phrase in capitals')
    holds('a/b.rs', 'the checker is named by its id', {'named by its id': 1}, 'the narrow phrase inside a wide one')
    holds('a/b.rs', 'a claim whose identity is known', {}, 'a longer word after a wide phrase')

    # The width of a short name, on a line with a word for code.
    for width in WIDTHS:
        for word in ('code', 'checker', 'Checker', 'codeHash'):
            holds('a/b.rs', '// the %s is %s long' % (word, width), {WIDTH: 1}, 'a width, the word on its line')
            holds('a/b.md', '%s of the %s' % (width.upper(), word), {WIDTH: 1}, 'a width in capitals')
            holds('a/b.rs', '// the %s\n// is %s long' % (word, width), {}, 'a width, the word a line before')
        holds('a/b.rs', '// a number of %s' % width, {}, 'a width alone')
        holds('a/b.rs', '// a claim of %s' % width, {}, 'a width beside another word')
    holds('a/b.rs', '// the code is 2048 bytes, a key 48 bytes, a name 116 hex digits', {}, 'other widths')

    # The tool's command, in every kind of file: called, said, described,
    # or made into a longer name. The vector file's name is an old name,
    # and is found once.
    for path, line in (
            ('a/b.rs', 'parsed(&["psibase", "code-id", "--raw", "a.wasm"]),'),
            ('a/b.rs', '/// `psibase code-id`: what it writes to standard output.'),
            ('a/b.rs', 'let mut chain = Chain::new("code-id-twice");'),
            ('a/b.sh', 'id=$(psibase code-id --raw "$module")'),
            ('a/b.py', "subprocess.run([tool, 'code-id', module], check=True)"),
            ('a/CMakeLists.txt', '    COMMAND psibase code-id ${module}'),
            ('a/b.md', '`psibase` `code-id` [`--raw`] *files*'),
            ('a/b.md', '### code-id'),
            ('a/b.md', 'code-id'),
    ):
        holds(path, line, {COMMAND: 1}, "the tool's command")
    holds('a/b.md', 'the vectors of doc/consensus/vectors/code-id.json', {'code-id.json': 1},
          "the vector file's name, found once")
    holds('a/b.md', 'code-id.json is made by the maker; `psibase code-id` prints one',
          {'code-id.json': 1, COMMAND: 1}, "the vector file's name and the tool's command")
    holds('a/Cargo.lock', ' "unicode-ident",', {}, "a longer word that holds the command's letters")
    holds('a/b.md', 'the code-identity of a page', {}, 'a longer word after the command')
    holds('a/b.md', 'a barcode-id', {}, 'a longer word before the command')
    holds('a/b.rs', 'parsed(&["psibase", "code-hash", "a.wasm"]),', {}, "the command's new name")

    # What only a file no compiler reads is asked.
    verify, pair = '"service": "verify-', PAIR
    uncompiled = [
        ({'claim.service': 1}, 'if (claim.service !== service) {'),
        ({'claim["service"]': 1}, "key = claim['service']"),
        ({'claim["service"]': 1}, 'key = claim["service"]'),
        ({verify: 1}, 'signer = {"service": "verify-k1"}'),
        ({verify: 1}, "signer = { service: 'verify-k1' };"),
        ({verify: 1}, 'signer = dict(service="verify-k1")'),
        ({verify: 1, pair: 1}, '{"service": "verify-k1", "rawData": "00"}'),
        ({verify: 1, pair: 1}, 'key = "{\\"service\\":\\"verify-k1\\",\\"rawData\\":\\"00\\"}"'),
        ({pair: 1}, 'const Claim = record("Claim", { service: account, rawData: bytes });'),
        ({pair: 1}, "claim = {'service':k['service'],'rawData':k['rawData']}"),
        ({pair: 1}, 'return {"service":verifier_for(kind), "rawData":key}'),
        ({pair: 1}, '    service: checker,\n    rawData: key,'),
        ({pair: 1}, '    "service": "x",\n    "rawData": "00"'),
        ({'aggregateFinality as an account': 1}, '    aggregateFinality: optional(account),'),
        ({'aggregateFinality as an account': 1}, '    "aggregateFinality": "verify-bls",'),
        ({'verifier_for_key_type': 1}, 'checker = verifier_for_key_type(kind)'),
        ({'8 zero bytes': 1}, 'what it gives is 8 zero bytes, which name nothing'),
        ({'16-byte entries': 1}, 'no whole number of 16-byte entries'),
        ({'16 hex digits': 1}, 'written as 16 hex digits'),
    ]
    for expected, line in uncompiled:
        for kind in ('ts', 'py', 'json', 'sh', 'mjs'):
            holds('a/b.' + kind, line, expected, 'a file no compiler reads')
        holds('a/b.rs', line, {}, 'a file a compiler reads')
        holds('a/b.cpp', line, {}, 'a file a compiler reads')
    holds('a/b.ts', '{ sender: a, service: b, method: c, rawData: d }', {}, 'an action: a member between the two')
    holds('a/b.ts', '    service: checker,\n    method: m,\n    rawData: key,', {}, 'an action, a member a line')
    holds('a/b.ts', '{ service: a, rawDataSize: 4 }', {}, 'another member after it')
    holds('a/b.py', 'subservice = x, rawData', {}, 'a longer word before the member')
    holds('a/b.json', '{"service": "tokens", "rawData": "00"}', {pair: 1}, 'a pair under another account')
    holds('a/b.json', '"aggregateFinality": null,', {}, 'no finality by a sum')
    holds('a/b.json', '"aggregateFinality": "%s",' % ('5e' * 32), {}, 'a finality named by a hash')
    holds('a/b.ts', 'claim.serviceName', {}, 'another member')
    holds('a/b.ts', 'the 18 zero bytes and 116 hex digits', {}, 'other numbers')
    for kind in ('wit', 'graphql'):
        holds('a/b.' + kind, '/// what checks it, EXACTLY 8 BYTES', {'8 bytes': 1}, 'an interface in words')
        holds('a/b.' + kind, '/// its checker, EXACTLY 8 BYTES', {'8 bytes': 1, WIDTH: 1}, 'an interface in words')
        holds('a/b.' + kind, '/// written as 16 hex digits', {'16 hex': 1, '16 hex digits': 1}, 'an interface in words')
        holds('a/b.' + kind, '/// 1 to 16 of them, 48 bytes', {}, 'other numbers')
    holds('a/b.ts', '// a number of 8 bytes', {}, '8 bytes outside an interface in words')

    # What a claim is given where no compiler reads: 8 bytes made of a
    # number, or an account's name.
    for line in (
            'const claims = [{ verifier: eightBytes(checker), rawData: key }];',
            'const Claim = record("Claim", { verifier: fixedBytes(8), rawData: bytes });',
            'claim = {"verifier": number.to_bytes(8, "little"), "rawData": key}',
            'const claim = { verifier: packed.subarray(4, 4 + 8), rawData };',
            "claim['verifier'] = le64(checker_number)[:8]",
    ):
        for kind in ('ts', 'py', 'mjs'):
            holds('a/b.' + kind, line, {EIGHT: 1}, 'a verifier given 8 bytes')
        holds('a/b.rs', line, {}, 'a file a compiler reads')
    holds('a/b.ts', 'const claims = [{ verifier: checker.codeHash, rawData: key }];', {}, 'a verifier given a hash')
    holds('a/b.ts', 'record("Claim", { verifier: fixedBytes(32), rawData: bytes })', {}, 'a verifier of 32 bytes')
    holds('a/b.ts', '{ verifier: hash, rawData: key, weight: 8 }', {}, 'an 8 in another member')
    holds('a/b.ts', 'verifier: sha256(code), // 8 lines above', {}, 'an 8 after the value')
    holds('a/b.ts', 'if (claim.verifier === other.verifier) return 8;', {}, 'a comparison')
    holds('a/b.ts', 'const verifier = hashes[18];', {}, 'another number')
    for line in ('verifier = "verify-sig",', "{ id: 'k1', verifier: 'verify-k1' }", '"verifier": "verify-k1",'):
        for kind in ('ts', 'py', 'json'):
            holds('a/b.' + kind, line, {NAMED: 1}, 'a verifier given an account')
        holds('a/b.rs', line, {}, 'a file a compiler reads')
    holds('a/b.json', '"verifier": "%s",' % ('5e' * 32), {}, 'a verifier given a hash, as text')
    # A verifier given 16 hex digits as text: an account's number, eight
    # zero bytes, the first 8 bytes of a hash.
    for line in ('"verifier": "0000fa8f55e48771",', '"verifier": "0000000000000000"',
                 "{ verifier: '93a44bbb96c75121', rawData }", 'verifier = "93A44BBB96C75121"',
                 '\\"verifier\\": \\"93a44bbb96c75121\\"'):
        for kind in ('ts', 'py', 'json'):
            holds('a/b.' + kind, line, {GIVEN_HEX: 1}, 'a verifier given 16 hex digits')
        holds('a/b.rs', line, {}, 'a file a compiler reads')
    holds('a/b.json', '"verifier": "%s",' % ('5e' * 31), {}, 'a verifier given 62 hex digits')
    holds('a/b.json', '"verifier": "0000fa8f55e4877",', {}, 'a verifier given 15 hex digits')
    holds('a/b.json', '"verifier": "0000fa8f55e487710",', {}, 'a verifier given 17 hex digits')
    holds('a/b.json', '"verified": "0000fa8f55e48771",', {}, 'another member given 16 hex digits')
    for width in WIDTHS:
        for kind in ('ts', 'py', 'sh'):
            holds('a/b.' + kind, "/** A claim's %s from the number they are. */" % width, {CLAIM_WIDTH: 1},
                  'a width beside a claim')
            holds('a/b.' + kind, '# the VERIFIER, %s' % width.upper(), {CLAIM_WIDTH: 1}, 'a width beside a claim, in capitals')
            holds('a/b.' + kind, "// the claim's checker is %s" % width, {WIDTH: 1}, 'a width beside code and a claim: once')
    holds('a/b.wit', "/// a claim's 8 bytes", {'8 bytes': 1, CLAIM_WIDTH: 1}, 'an interface in words, of a claim')

    # A verify- account packed before bytes, in hex, in every kind of file.
    k1, sig = '0000fa8f55e48771', '0000d6ee54e48771'
    for account in (k1, sig, k1.upper()):
        for path in ('a/b.json', 'a/b.rs', 'a/b.hpp', 'a/b.txt'):
            holds(path, '"packed": "04000000%s%s%s0102"' % ('0c000000', account, '0c000000'), {PACKED: 1},
                  'a claim packed in the form that left')
    holds('a/b.json', '"packed": "0c0000000000000000e0cd610c000000"', {}, 'another account before bytes')
    holds('a/b.json', '"packed": "24000000%s240000000102"' % ('5e' * 32), {}, 'a claim packed with its hash')
    holds('a/b.json', '"packed": "%s"' % k1, {}, 'the account alone')
    none = '0c000000' + '00' * 8 + '0c000000'
    for path in ('a/b.json', 'a/b.txt', 'a/b.rs'):
        holds(path, '"claim": "%s",' % none, {PACKED_ZERO: 1}, 'a claim that names no service, in the form that left')
        # (in capitals, and with one capital)
        holds(path, '"claim": "%s",' % none.upper(), {PACKED_ZERO: 1}, 'the same in capitals')
        holds(path, '"claim": "0C000000%s0c000000",' % ('00' * 8), {PACKED_ZERO: 1}, 'the same with one capital')
    # What a transaction's claim had before bytes: the first 8 bytes of a
    # hash, none of them zero here.
    short = '93a44bbb96c75121'
    for eight in (short, short.upper()):
        for path in ('a/b.json', 'a/b.txt', 'a/b.rs'):
            holds(path, '"transaction": "15000000%s%s%s3036301006"' % ('0c000000', eight, '0c000000'), {PACKED_ID: 1},
                  "a transaction's claim packed in the form that left")
    holds('a/b.json', '"x": "0c000000aabbccddeee487710c000000"', {PACKED: 1, PACKED_ID: 1},
          'a verify- account with no zero byte: found as both')
    holds('a/b.json', '"x": "0c000000%s0c000000"' % ('93a44bbb96c751' + '00'), {}, 'eight bytes with a zero among them')
    holds('a/b.json', '"x": "0c000000%s0c000000"' % ('0' + short[1:]), {PACKED_ID: 1},
          'a zero digit is no zero byte')
    holds('a/b.json', '"x": "24000000%s24000000"' % short, {}, 'the 8 bytes before another offset')
    holds('a/b.json', '"claim": "24000000%s24000000",' % ('00' * 32), {}, 'a claim that names no code')
    holds('a/b.json', '"x": "0c000000%s0c000000"' % ('00' * 7 + '01'), {}, 'another number before bytes')

    # The entry action formed by hand.
    by_hand = 'let action = Action {\n    service: claim.service,\n    method: MethodNumber::from("verifySys"),\n};'
    holds('a/b.rs', by_hand, {ENTRY: 1}, 'the entry formed by hand')
    holds('a/b.cpp', 'Action act{.service = claim.service,\n           .method  = MethodNumber{"verifySys"}};', {ENTRY: 1},
          'the entry formed by hand')
    holds('a/b.rs', 'if action.service == service && action.method == verifySys {', {ENTRY: 1},
          'the entry read by hand')
    for place in sorted(ONE_PLACE):
        holds(place, by_hand, {}, 'the one place of a language')
    holds('a/b.rs', 'method: MethodNumber::from("verifySys"),', {}, 'the method alone')
    holds('a/b.rs', 'the verifySys of a verify service', {}, 'the method beside a word and no member')
    holds('a/b.md', by_hand, {}, 'a text that shows the entry')

    # Written in C++: the claim declared with an account, and the record's
    # `aggregateFinality` declared as one. In no other kind of file, and
    # not the key at rest.
    for kind in sorted(CPP_KINDS):
        holds('a/b.' + kind, '      PSIO_REFLECT(Claim, service, rawData)', {DECLARED: 1}, 'a claim declared with service')
        holds('a/b.' + kind, 'PSIO_REFLECT( Claim ,service,rawData)', {DECLARED: 1}, 'the same, spaced otherwise')
        holds('a/b.' + kind, '      PSIO_REFLECT(Claim, verifier, rawData)', {}, 'a claim declared with its hash')
        holds('a/b.' + kind, '      PSIO_REFLECT(ClaimKey, service, rawData)', {}, 'a key at rest, declared')
        holds('a/b.' + kind, '      PSIO_REFLECT(Claim, serviceName, rawData)', {}, 'a longer member')
        holds('a/b.' + kind, '      std::optional<AccountNumber> aggregateFinality;', {DECLARED_AGGREGATE: 1},
              'aggregateFinality declared an account')
        holds('a/b.' + kind, 'std::optional<psibase::AccountNumber>  aggregateFinality = {})', {DECLARED_AGGREGATE: 1},
              'the same, as an argument')
        holds('a/b.' + kind, '      std::optional<Checksum256> aggregateFinality;', {}, 'aggregateFinality declared a hash')
    holds('a/b.rs', '// PSIO_REFLECT(Claim, service, rawData)', {}, 'the declaration quoted in another kind of file')
    holds('a/b.md', '`std::optional<AccountNumber> aggregateFinality`', {}, 'the declaration quoted in a text')

    # The list. A key at rest may stay, with its pattern and its lines.
    verify_k1 = '"service": "verify-'
    key = {verify_k1: 2}
    stays = listed(SET, 'none', STAYS, 'node/keys.json  %s=2' % verify_k1, why='a key at rest')
    host = 'packages/user/Supervisor/ui/src/host/'
    signs = listed(BROWSER, 'Hc', FORMS, host + 'sign.ts')
    shows = listed(BROWSER, '5m', SHOWS, host + 'show.ts')
    words = listed(BROWSER, 'Hc', TEXT, host + 'words.ts')
    texts = listed(SET, 'Hc', TEXT, 'doc/claims.md')

    def judged(found, entries, expected, what, landing=False):
        got = judge(found, entries, landing)
        if len(got) != expected:
            failed.append('%s: %d wrong, not %d: %r' % (what, len(got), expected, got))

    judged({'node/keys.json': key}, stays, 0, 'a key at rest that may stay')
    judged({'node/keys.json': {verify_k1: 3}}, stays, 1, 'a key at rest with one line more')
    judged({'node/keys.json': {verify_k1: 1}}, stays, 1, 'a key at rest with one line fewer')
    judged({'node/keys.json': dict(key, codeId=1)}, stays, 1, 'a key at rest and another pattern')
    judged({}, stays, 1, 'a listed file that holds nothing any more')
    judged({'node/keys.json': key, 'new/file.rs': {'code_id': 1}}, stays, 1, 'a file that is not listed')
    judged({host + 'sign.ts': {'codeId': 1}}, signs, 0, 'a listed file to be mended')
    judged({host + 'sign.ts': {'codeId': 40}}, signs, 0, 'a listed file to be mended, whatever it holds')
    judged({host + 'sign.ts': {'codeId': 1}}, listed(SET, 'Hc', FORMS, host + 'sign.ts'), 1,
           "a file of the browser side's folders listed as this set's")
    judged({'node/run.rs': {'code_id': 1}}, listed(BROWSER, 'Hc', FORMS, 'node/run.rs'), 1,
           "a file of this set's folders listed as the browser side's")
    judged({host + 'owner.ts': {EIGHT: 1}}, signs, 2, 'a file that gives a claim 8 bytes and is not listed')
    owner = listed(BROWSER, 'Hc', FORMS, host + 'owner.ts')
    judged({host + 'owner.ts': {EIGHT: 1}}, owner, 0, 'the same file, listed')
    judged({host + 'owner.ts': {EIGHT: 1}}, owner, 1, 'the landing: a file that gives a claim 8 bytes', landing=True)
    judged({'node/keys.json': key}, stays, 0, 'the landing: what may stay', landing=True)
    judged({host + 'sign.ts': {'codeId': 1}}, signs, 1, "the landing: a file that forms a claim, the browser side's",
           landing=True)
    judged({host + 'show.ts': {'codeId': 1}}, shows, 0, "the landing: a file that shows a claim, the browser side's",
           landing=True)
    judged({host + 'words.ts': {'code id': 1}}, words, 0, "the landing: a text of the browser side", landing=True)
    judged({'doc/claims.md': {'code id': 1}}, texts, 1, 'the landing: a text of this set', landing=True)
    judged({'a.rs': {'code_id': 1}}, listed(SET, 'Hc', FORMS, 'a.rs'), 1, 'the landing: a file of this set',
           landing=True)
    judged({'a.ts': {'codeId': 1}}, listed(SET, 'Hc', SHOWS, 'a.ts'), 1,
           'the landing: a file of this set that shows a claim', landing=True)

    # What is written in C++, is to be mended and is the node program's, a
    # tool's or a test's follows in C++, and the landing passes over it
    # whatever its kind. A service written in C++ and the service library
    # are this set's, and the landing asks them mended.
    for path in ('libraries/psibase/native/src/Claim.cpp', 'programs/snapshot/Claim.hpp',
                 'packages/system/Some/test/Some-test.cpp', 'libraries/psibase/common/tests/claim.cpp',
                 'packages/system/Producers/src/Producers.cpp'):
        cpp = {path: {DECLARED: 1}}
        follows = listed(CPP, CPP_FOLLOWS, FORMS, path)
        judged(cpp, follows, 0, 'a file written in C++ that follows in C++: ' + path)
        judged(cpp, follows, 0, 'the landing: a file that follows in C++ and forms a claim: ' + path, landing=True)
        judged({path: {'code id': 1}}, listed(CPP, CPP_FOLLOWS, TEXT, path), 0,
               'the landing: a text that follows in C++: ' + path, landing=True)
        judged({}, follows, 1, 'a file that follows in C++ and holds nothing any more: ' + path)
        judged({}, follows, 1, 'the landing: a file that follows in C++ and holds nothing any more: ' + path,
               landing=True)
        judged(cpp, listed(SET, 'Hc', FORMS, path), 1, "a file that follows in C++ listed as this set's: " + path)
        judged(cpp, {}, 1, 'a file that follows in C++ and is not listed: ' + path)
    for path in ('libraries/psibase/common/include/psibase/claim.hpp', 'libraries/psibase/service/src/claim.cpp',
                 'packages/system/Some/src/Some.cpp', 'packages/local/Some/include/services/local/Some.hpp'):
        cpp = {path: {DECLARED: 1}}
        ours = listed(SET, 'Hc', FORMS, path)
        judged(cpp, ours, 0, "a service written in C++ is this set's: " + path)
        judged(cpp, ours, 1, 'the landing: a service written in C++ that forms a claim: ' + path, landing=True)
        judged({path: {'code id': 1}}, listed(SET, 'Hc', TEXT, path), 1,
               'the landing: a text of a service written in C++: ' + path, landing=True)
        judged(cpp, listed(CPP, CPP_FOLLOWS, FORMS, path), 1,
               'a service written in C++ listed as following in C++: ' + path)
        judged(cpp, listed(CPP, CPP_FOLLOWS, FORMS, path), 1,
               'the landing: a service written in C++ listed as following in C++: ' + path, landing=True)
    judged({'libraries/psibase/native/src/setcode.cpp': {'code id': 1}},
           listed(SET, 'none', STAYS, 'libraries/psibase/native/src/setcode.cpp  code id=1', why='a staged upload'),
           0, 'a file written in C++ that may stay keeps its keeper')
    judged({'node/run.rs': {'code_id': 1}}, listed(CPP, CPP_FOLLOWS, FORMS, 'node/run.rs'), 1,
           'a file not written in C++ listed as following in C++')
    for keeper, step in ((CPP, 'Hc'), (CPP, 'none'), (SET, CPP_FOLLOWS), (BROWSER, CPP_FOLLOWS)):
        try:
            listed(keeper, step, FORMS, 'lib/claim.hpp')
            failed.append('an entry of %s with the step %r was taken' % (keeper, step))
        except AssertionError:
            pass

    for line in failed:
        print('self-test: wrong answer: %s' % line)
    if failed:
        print('check-code-by-hash: self-test FAILED (%d wrong answers)' % len(failed))
        return 1
    print('check-code-by-hash: self-test passed (%d names, %d phrases, %d lines of files no compiler reads)'
          % (len(NAMES), len(NARROW) + len(WIDE), len(uncompiled)))
    return 0


# ---- the tree ----

def tracked_text_files(source):
    """Every tracked file git judges to be text, or None with the exit code."""
    try:
        inside = subprocess.run(['git', '-C', source, 'rev-parse', '--is-inside-work-tree'],
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except OSError:
        print('check-code-by-hash: git is not installed; nothing was checked')
        return None, 3
    if inside.returncode != 0:
        print('check-code-by-hash: %s is not a git checkout; nothing was checked' % source)
        return None, 3
    # -I: a file git judges binary is left out. -z: names are divided by NUL.
    # An empty pattern matches every line, so every text file with a line is named.
    names = subprocess.run(['git', '-C', source, 'grep', '-I', '-l', '-z', '-e', '', '--', '.'],
                           stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if names.returncode not in (0, 1):
        sys.stderr.write(names.stderr.decode('utf-8', 'replace'))
        print('check-code-by-hash: git grep failed (%d); nothing was checked' % names.returncode)
        return None, 2
    return [name for name in names.stdout.decode('utf-8', 'replace').split('\0') if name], 0


def found_in_tree(source):
    names, code = tracked_text_files(source)
    if names is None:
        return None, code
    found = {}
    for name in names:
        if name == THIS_SCRIPT:
            continue
        try:
            with open(source.rstrip('/') + '/' + name, encoding='utf-8', errors='replace') as file:
                text = file.read()
        except OSError:
            continue  # tracked and not in the working tree: nothing to read
        if not may_hold(name, text):
            continue
        counts = found_in(name, text.split('\n'))
        if counts:
            found[name] = counts
    return found, 0


def main(argv):
    if len(argv) == 2 and argv[1] == '--self-test':
        return self_test()
    landing = len(argv) == 3 and argv[1] == '--landing'
    if not landing and (len(argv) != 2 or argv[1].startswith('-')):
        sys.stderr.write(__doc__)
        return 2
    found, code = found_in_tree(argv[-1])
    if found is None:
        return code
    wrong = judge(found, LISTED, landing)
    for line in wrong:
        print(line)
    summary = '%d file(s) hold a short name for code; the list has %d' % (len(found), len(LISTED))
    for keeper in (SET, BROWSER, CPP):
        kinds = [entry[2] for entry in LISTED.values() if entry[0] == keeper]
        if kinds:
            summary += '; %s %d (%s)' % (keeper, len(kinds), ', '.join(
                '%d: %s' % (kinds.count(kind), kind) for kind in KINDS if kind in kinds))
    if wrong:
        print()
        print('check-code-by-hash: %d wrong. %s.' % (len(wrong), summary))
        print('A file that is not listed names code by an id: name it by its hash, or give it an entry')
        print('with its keeper, step and kind. A listed file that holds nothing any more loses its entry.')
        if landing:
            print("The landing waits for every file that forms or signs a claim, this set's or the browser")
            print("side's, and for every entry of this set that is to be mended. Not for what follows in C++.")
        return 1
    print('check-code-by-hash: %s' % summary)
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv))

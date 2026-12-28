#!/usr/bin/env python3
"""No service takes a request's session as it comes.

Who a request is from is read from its session by the transaction service
(`RTransact::getSession`; `getUser`, which is its account; `lookupSession`,
which is the session and whether a token the request carried was passed
over; `getBoundSession`, which is the session of a bearer token with what
an event socket keeps of the token, for x-events alone). The session may
have come as a token in the Authorization header,
which the sender put there and means, or as a cookie, which a browser adds
to whatever any page of the network asks of the host. A session cookie that
comes with a request naming another origin is therefore nobody, account or
guest, at every service, and one function says so for everybody:
`sessionSpeaks` (packages/system/HttpServer/include/services/system/
HttpServerRequest.hpp), with `sessionUser` beside it, which is that rule for
the account of a session. A reader that asks neither serves another app's
page as the person whose browser it runs in (gofractally/psibase#3386:
x-events, x-peers and x-usage did not, and x-signup took a guest so).

A request that names no origin is another matter, and the two rules differ
on it. At an app's host (`sessionSpeaks`, `sessionUser`) the cookie counts
on every such request: pages of the network enter an app and read its files
ahead that way. At a host of the node's own services (`nodeSessionSpeaks`,
`nodeSessionUser`, which the services that answer such a host ask) a cookie
counts on a request of the host's own page, on a link the person followed,
and on one that names no page at all (a program that is no browser); it is
nobody on a request that the browser labels as caused by a page of another
host (Sec-Fetch-Site) and that is no top-level navigation.

Every read of a session in a service's source has to be one of these:

 - HELD: `sessionUser(` or `sessionSpeaks(`, or one of the two for a host
   of the node's own services (`nodeSessionUser(`, `nodeSessionSpeaks(`),
   is called on that line or one of the HELD_LINES lines after it;
 - A TOKEN ALONE: the request that is read is built where it is read
   (`HttpRequest{`), and its only headers are an Authorization header with
   a Bearer token (a token out of a form or a message is checked this way);
 - THE TRANSACTION SERVICE'S OWN declarations and definitions (OWN);
 - A NAMED PLACE (NAMED below): a file and words that stand at the read,
   with the reason that read is right as it is.

Anything else fails, as file:line: text. An entry of OWN or NAMED that no
read matches fails too: a list that has outlived its code says nothing.

ONLY CODE COUNTS. Comments are taken out of a file before anything is looked
for (`//` to the end of its line, `/*` to `*/`; what stands in a string
stays): a read in a comment is no read, and a comment holds nothing and
names no place. A line that begins with `*` outside a comment is code.

Looked at: the files git tracks under packages/ that end in .cpp, .hpp or
.rs, as they are in the working tree; folders named test or tests and files
named tests.rs are left out. A read is the name followed by '(', or the name
in quotes (how a Rust service names the method it calls).

Known, and outside this check's view: the node programs' own two readers of
the session cookie's value, libraries/psibase_http/query_parking.cpp
(`sessionOf`) and rust/node/psinode-http/src/parking.rs (`session_of`). Each
hashes the credential a request presents into a key under which the requests
the node has parked are counted. Neither checks it or takes it for anybody's
identity.

What this is not: a proof. It reads text. It does not see a session read
through a helper of another name, it does not follow a session into the
function it is passed to, and it does not tell a reader that asked
`sessionUser` for the account and then took the guest of the same session
(`session.guest`) as it came: the guest is `sessionSpeaks`'s to judge. And
it does not tell which of the two rules a reader ought to ask: that a
service of the node's own that answers its own host asks the rule for such
a host is read by a person.

usage: check-session-readers.py SOURCE_DIR   every read not held, as file:line: text
       check-session-readers.py --self-test  the rules, on lines and on a small tree made here

Exit 0: no read is taken as it comes. Exit 1: one is, or an entry of the
lists matches no read; or the self-test failed. Exit 2: nothing could be
checked, which is a failure and says why: SOURCE_DIR is not a git checkout,
git is not installed or failed, or the arguments are not the ones above.
"""
import contextlib
import io
import os
import re
import subprocess
import sys
import tempfile

# Every action of the transaction service that answers with a session. A
# read by a name that is not here is not seen at all: an action that is
# added there is added here.
NAMES = 'getSession|getUser|lookupSession|getBoundSession'
# A call, or the method's name in quotes. Not getUserConf, not a name that
# only ends in one of these, and not the name given to a macro
# (`method(getUser, request)`).
READ = re.compile(r'(?<![A-Za-z0-9_])(?:%s)\s*\(|"(?:%s)"' % (NAMES, NAMES))
HELD = ('sessionUser(', 'sessionSpeaks(', 'nodeSessionUser(', 'nodeSessionSpeaks(')
HELD_LINES = 3
BUILT = re.compile(r'HttpRequest\s*\{')
BEARER = re.compile(r'\.headers\s*=\s*\{\{\s*"[Aa]uthorization",\s*"Bearer " \+')
TOKEN_LINES = 5
BEFORE_LINES = 8
AFTER_LINES = 12

# The transaction service itself: every read in these files.
OWN = {
    'packages/system/Transact/include/services/system/RTransact.hpp':
        'the declarations of the reads',
    'packages/system/Transact/src/RTransact.cpp':
        'the definitions of the reads',
}

# (file, where the words stand, the words, why the read is right as it is).
# 'line': in the read's own line; 'after': in one of the AFTER_LINES lines
# after it; 'before': in one of the BEFORE_LINES lines before it. The words
# are looked for in code, as everything is.
NAMED = [
    ('packages/local/XAdmin/src/XAdmin.cpp', 'after', 'cookieMayAct(',
     "the admin host's own rule for a cookie, which is narrower: a token in a header, "
     "or a request of the admin's own pages"),
    ('packages/local/XIntro/src/XIntro.cpp', 'after', '!session.bearer',
     'a token in a header and nothing else: without `bearer` nobody is named'),
    ('packages/local/XNotify/service/src/lib.rs', 'after', 'session.bearer.then_some(',
     'a token in a header and nothing else: without `bearer` nobody is named'),
    # The read is in a function that hands the session on as it came
    # (`sessionOf`), which this check does not follow. Its callers were read
    # by a person, and what was found is the reason below: when a third
    # caller is written, or either of the two changes what it does with the
    # session, this entry is to be read again.
    ('packages/system/HttpServer/src/HttpServer.cpp', 'before', 'SessionInfo sessionOf(',
     "the chain's HTTP service's one read. It has two callers, `serve` and `query`, and "
     'each passes the account through sessionUser in its next statement: that is who the '
     'request is served as. Each also uses the session as it came, in places that serve '
     'nobody as anyone. In both: the gate of a node that answers only the identified '
     '(`!session.user`, the guest, `billable`), which decides whether a request is '
     'answered at all and never as whom. In `serve` alone: a token that is being given '
     'up (`bearer`, POST /logout: a token, which no browser adds); whether the answer '
     "gives the browser a visitor's cookie (`identified`, `anon`); and the cookie's "
     'account, told to the entering post (POST /common/enter), a route that takes the '
     'post from the sign-in page alone, which is another origin by design, and uses of '
     'what it is told only that there is an account'),
    # The request that is read is built at the read, as for a token alone,
    # and carries the token as a visitor's cookie: that is the cookie the
    # question is about (gofractally/psibase#3532).
    ('packages/user/CommonApi/src/CommonApi.cpp', 'after', 'return !session.visitor.empty();',
     "a request built where it is read, whose one header is a visitor's cookie written "
     "from the token of a form (POST /common/accept-session with `ifNoVisitor`): no "
     "browser's cookie is in it and no session is read from it. Of the answer only whether "
     'it names a visitor is taken, as yes or no, and nobody is served as anyone by it'),
]

# From the repository's top. '*' crosses folders in a git pathspec.
LOOKED_AT = ['packages/*.cpp', 'packages/*.hpp', 'packages/*.rs']
LEFT_OUT = ['packages/*/test/*', 'packages/*/tests/*', 'packages/*/tests.rs']

# A character literal, so that the quote in '"' opens no string. (A Rust
# lifetime, 'a, is not one: nothing closes it two characters on.)
CHARACTER = re.compile(r"'(?:\\[^\n][^'\n]{0,10}|[^\\'\n])'")
WORD = re.compile(r'[A-Za-z0-9_]')


def without_comments(text, rust=False):
    """The text with its comments blanked: the same lines, a space for every
    character of a comment. `//` to the end of its line and `/*` to `*/`
    (which nests in Rust and not in C++). A string or a character literal
    is kept whole, a raw string too (C++ R"x(...)x", Rust r#"..."#), so
    that a `//` or a `/*` inside one begins nothing."""
    out = []
    at, end = 0, len(text)

    def keep(to):
        nonlocal at
        out.append(text[at:to])
        at = to

    def blank(to):
        nonlocal at
        out.append(''.join(c if c == '\n' else ' ' for c in text[at:to]))
        at = to

    while at < end:
        two = text[at:at + 2]
        if two == '//':
            stop = text.find('\n', at)
            blank(end if stop < 0 else stop)
        elif two == '/*':
            depth, look = 1, at + 2
            while depth and look < end:
                if text.startswith('*/', look):
                    depth, look = depth - 1, look + 2
                elif rust and text.startswith('/*', look):
                    depth, look = depth + 1, look + 2
                else:
                    look += 1
            blank(look)
        elif text[at] == '"':
            closing = None
            if rust:
                hashes = 0
                while at - hashes - 1 >= 0 and text[at - hashes - 1] == '#':
                    hashes += 1
                before = at - hashes - 1
                if before >= 0 and text[before] == 'r' and (
                        before == 0 or text[before - 1] == 'b' or not WORD.match(text[before - 1])):
                    closing = '"' + '#' * hashes
            elif at >= 1 and text[at - 1] == 'R' and (at == 1 or not WORD.match(text[at - 2])
                                                      or text[at - 2] in 'uUL8'):
                opened = text.find('(', at + 1)
                if 0 <= opened - at - 1 <= 16 and '\n' not in text[at + 1:opened]:
                    closing = ')' + text[at + 1:opened] + '"'
            if closing is not None:
                stop = text.find(closing, at + 1)
                keep(end if stop < 0 else stop + len(closing))
            else:
                look = at + 1
                while look < end and text[look] != '"':
                    look += 2 if text[look] == '\\' else 1
                keep(min(look + 1, end))
        elif text[at] == "'":
            literal = CHARACTER.match(text, at)
            keep(literal.end() if literal else at + 1)
        else:
            keep(at + 1)
    return ''.join(out)


def passes(path, lines, at):
    """Why the read in lines[at] of the file at path is not one taken as it
    comes: ('held',), ('token',), ('own', path), ('named', its index in
    NAMED); or None. `lines` are the file's lines without their comments."""
    if path in OWN:
        return ('own', path)
    if any(call in line for line in lines[at:at + 1 + HELD_LINES] for call in HELD):
        return ('held',)
    span = lines[at:at + 1 + TOKEN_LINES]
    headers = [line for line in span if '.headers' in line]
    if (any(BUILT.search(line) for line in span[:2])
            and len(headers) == 1 and BEARER.search(headers[0])):
        return ('token',)
    for index, (file, where, words, _) in enumerate(NAMED):
        if file != path:
            continue
        if where == 'line':
            near = [lines[at]]
        elif where == 'after':
            near = lines[at + 1:at + 1 + AFTER_LINES]
        else:
            near = lines[max(0, at - BEFORE_LINES):at]
        if any(words in line for line in near):
            return ('named', index)
    return None


def reads(path, text):
    """Every read of a session in one file's text: (line number, the line as
    it is written, why it passes or None)."""
    written = text.split('\n')
    code = without_comments(text, rust=path.endswith('.rs')).split('\n')
    return [(at + 1, written[at].strip(), passes(path, code, at))
            for at, line in enumerate(code) if READ.search(line)]


def unmatched(found):
    """The entries of OWN and NAMED that none of these reads matched, as text."""
    used = {why for _, _, why in found if why}
    stale = ['%s (every read in it)' % path for path in OWN if ('own', path) not in used]
    stale += ['%s (%s: "%s")' % (file, where, words)
              for index, (file, where, words, _) in enumerate(NAMED) if ('named', index) not in used]
    return stale


def check(source):
    """Checks the checkout at `source` and prints what it finds: the exit status."""
    try:
        top = subprocess.run(['git', '-C', source, 'rev-parse', '--show-toplevel'],
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except OSError:
        print('check-session-readers: FAILED: git is not installed, so no file could be listed and '
              'nothing was checked')
        return 2
    if top.returncode != 0:
        print('check-session-readers: FAILED: %s is not a git checkout, so no file could be listed '
              'and nothing was checked' % source)
        return 2
    top = top.stdout.decode('utf-8', 'replace').rstrip('\n')
    # -l: the files only (each is then read whole). -I: a file git judges
    # binary is not searched. -z: names are divided by NUL.
    command = ['git', '-C', top, 'grep', '-l', '-I', '-z', '-E', NAMES, '--']
    command += [':(top)' + pattern for pattern in LOOKED_AT]
    command += [':(exclude,top)' + pattern for pattern in LEFT_OUT]
    listed = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if listed.returncode not in (0, 1):  # 1: no file matched
        sys.stderr.write(listed.stderr.decode('utf-8', 'replace'))
        print('check-session-readers: FAILED: git grep failed (%d), so nothing was checked'
              % listed.returncode)
        return 2
    found = []
    for name in sorted(n for n in listed.stdout.decode('utf-8', 'replace').split('\0') if n):
        with open(os.path.join(top, name), encoding='utf-8', errors='replace') as file:
            found += [(name, number, text, why) for number, text, why in reads(name, file.read())]
    raw = [(name, number, text) for name, number, text, why in found if why is None]
    for name, number, text in raw:
        print('%s:%d: %s' % (name, number, text if len(text) <= 200 else text[:200] + ' ...'))
    stale = unmatched([(number, text, why) for _, number, text, why in found])
    for entry in stale:
        print('no read matches the entry: %s' % entry)
    if raw or stale:
        print()
        if raw:
            print('check-session-readers: %d read(s) of a request\'s session in %d file(s) are taken as they come.'
                  % (len(raw), len({name for name, _, _ in raw})))
            print('A session cookie that comes with a request naming another origin is nobody, account or')
            print('guest: pass the account that is read through sessionUser, or ask sessionSpeaks before')
            print('anything else of the session is taken (services/system/HttpServerRequest.hpp; for a')
            print('service of the node\'s own that answers its own host: nodeSessionUser, nodeSessionSpeaks),')
            print('on the line of the read or one of the %d after it, in code and not in a comment; or read' % HELD_LINES)
            print('a token alone; or, where the read is right as it is, name the place in this script with')
            print('the reason.')
        if stale:
            print('check-session-readers: %d entr%s of this script\'s lists match no read. Remove an entry'
                  % (len(stale), 'y' if len(stale) == 1 else 'ies'))
            print('whose code is gone, or name the place by the words that stand there now.')
        return 1
    kinds = [why[0] for _, _, _, why in found]
    print('check-session-readers: %d reads of a session in %d files, none taken as it comes '
          '(%d held by sessionUser, sessionSpeaks or their twins for a host of the node\'s own services, '
          '%d of a token alone, %d the transaction service\'s own, %d at a named place)'
          % (len(found), len({name for name, _, _, _ in found}), kinds.count('held'),
             kinds.count('token'), kinds.count('own'), kinds.count('named')))
    return 0


ANYWHERE = 'packages/local/XSomething/src/XSomething.cpp'
A_READ = 'auto session = to<RTransact>().getSession(req);'
TAKEN = A_READ + '\nif (session.user)\n   user = *session.user;\n'
HELD_READ = A_READ + '\nauto user = http_detail::sessionUser(session.user, session.bearer, req);\n'


def named_text(where, words):
    """Code in which a read stands at a named place's words"""
    return {'line': A_READ + ' ' + words,
            'after': A_READ + '\n\n' + words,
            'before': words + '\n\n' + A_READ}[where] + '\n'


def far_text(where, words):
    """Code that holds a named place's words, and a read that is not at them"""
    return {'line': A_READ + '\n' + words,
            'after': A_READ + '\n' * (AFTER_LINES + 1) + words,
            'before': words + '\n' * (BEFORE_LINES + 1) + A_READ}[where] + '\n'


def cases_on_lines():
    """(what the case is, the file's path, its text, the answer for each read in it)"""
    cases = [
        # Taken as they come: the three readers of gofractally/psibase#3386 as they were
        ('the account of the session, as it comes', ANYWHERE,
         'auto session = to<RTransact>().getSession(request);\n'
         'if (session.user)\n'
         '   user = *session.user;', [None]),
        ('getUser, kept', ANYWHERE,
         'user = to<RTransact>().getUser(req);', [None]),
        ('getUser, in a condition', ANYWHERE,
         'if (auto user = to<RTransact>().getUser(credentials))\n'
         '   return UsageIdentity::account(*user);', [None]),
        ("the guest of the session, as it comes (the sign-up service's two reads as they were)", ANYWHERE,
         'auto guest = to<RTransact>().getSession(req).guest;\n'
         'if (guest.empty())\n'
         '   return fail(req, HttpStatus::unauthorized, "Sign in with your passkey first.");', [None]),
        ('the session, as it comes, for roads that act for its guest', ANYWHERE,
         '// Everything else is the sign-in page acting for a guest.\n'
         'auto session = to<RTransact>().getSession(request);\n'
         '\n'
         'if (target == "/status")\n'
         '   return serveStatus(request, session);', [None]),
        ('the account of a looked-up session, as it comes', ANYWHERE,
         'auto found = to<RTransact>().lookupSession(std::move(credentials));\n'
         'user       = found.session.user;\n'
         'tokenPassedOver = found.bearerPassedOver || found.cookiePassedOver;', [None]),
        ('the session of a bound token, as it comes (the fourth name)', ANYWHERE,
         'auto bound = to<RTransact>().getBoundSession(request);\n'
         'row->user  = bound.session.user.value_or(AccountNumber{});', [None]),
        ('held, but too far below to be about this read', ANYWHERE,
         'auto session = to<RTransact>().getSession(request);\n' + '\n' * HELD_LINES +
         'auto user = http_detail::sessionUser(session.user, session.bearer, request);', [None]),
        ('built here, with the headers of the request that came', ANYWHERE,
         'auto session = to<RTransact>().getSession(HttpRequest{\n'
         '    .host    = request.host,\n'
         '    .headers = request.headers,\n'
         '});', [None]),
        ('built here, with a token and something more', ANYWHERE,
         'auto session = to<RTransact>().getSession(HttpRequest{\n'
         '    .headers = {{"authorization", "Bearer " + token}},\n'
         '});\n'
         'other.headers = request.headers;', [None]),
        ('the method by its name, in a Rust service', 'packages/local/XSomething/service/src/lib.rs',
         'let session: SessionInfo = ask(R_TRANSACT, method!("getSession"), packed);\n'
         'session.user', [None]),
        ("a named place's words in another file", ANYWHERE,
         'auto session = to<RTransact>().getSession(req);\n'
         'if (session.bearer || AdminLogin::cookieMayAct(req))', [None]),
        # A comment holds nothing and names no place
        ('held in a comment only', ANYWHERE,
         'auto session = to<RTransact>().getSession(request);\n'
         '// as every reader: sessionUser(session.user, session.bearer, request)\n'
         'if (session.user)\n'
         '   user = *session.user;', [None]),
        ('held in a comment at the end of the read\'s own line', ANYWHERE,
         'user = to<RTransact>().getUser(req);  // not sessionUser(user, bearer, req): why not\n', [None]),
        ('held in a comment of several lines only', ANYWHERE,
         'auto session = to<RTransact>().getSession(request);\n'
         '/* the rule would be:\n'
         ' * user = http_detail::sessionUser(session.user, session.bearer, request);\n'
         ' */\n'
         'user = session.user;', [None]),
        ("a named place's words in a comment only", 'packages/local/XAdmin/src/XAdmin.cpp',
         'auto session = to<RTransact>().getSession(req);\n'
         '// (cookieMayAct(req) is asked elsewhere)\n'
         'if (session.user)', [None]),
        # A line that begins with a star is code where no comment is open
        ('a read on a line that begins with a star', ANYWHERE,
         'std::optional<AccountNumber>* user = &found;\n'
         '*user = to<RTransact>().getUser(req);', [None]),
        ('a read after a string that holds two slashes', ANYWHERE,
         'auto page = "https://" + host; auto session = to<RTransact>().getSession(req);\n'
         'if (session.user)', [None]),
        ('a read after a string that holds the opening of a comment', ANYWHERE,
         'auto glob = "packages/*.cpp"; auto session = to<RTransact>().getSession(req); auto all = "*/";\n'
         'if (session.user)', [None]),
        ('a read after a raw string that holds a quote and two slashes', ANYWHERE,
         'auto words = R"({"at":"https://x"})"; auto who = to<RTransact>().getUser(req);', [None]),
        ('held in a comment that follows the quote as a character', ANYWHERE,
         "auto who = to<RTransact>().getUser(req); bool quoted = c == '\"';  // sessionUser(who, \"", [None]),
        ('a read after a comment that holds the opening of another (C++: the first close ends it)', ANYWHERE,
         '/* outer /* inner */ auto who = to<RTransact>().getUser(req);', [None]),
        ('a read after a Rust comment within a comment', 'packages/local/XSomething/service/src/lib.rs',
         '/* outer /* inner */ still the comment */ let s = ask(method!("getSession"));\n', [None]),
        ('a read after a Rust raw string that holds a quote and two slashes',
         'packages/local/XSomething/service/src/lib.rs',
         'let words = r#"say "//" twice"#; let s = ask(method!("getSession"));\n', [None]),
        ('a token put into another request, beside a read of the one that came', ANYWHERE,
         'auto session = to<RTransact>().getSession(request);\n'
         'other.headers = {{"authorization", "Bearer " + token}};', [None]),
        # Held
        ('held on the next line', ANYWHERE,
         'auto session = to<RTransact>().getSession(request);\n'
         'auto user    = http_detail::sessionUser(session.user, session.bearer, request);', ['held']),
        ('held after a comment', ANYWHERE,
         'auto session = to<RTransact>().getSession(req);\n'
         '// why\n'
         '// and more\n'
         'user = http_detail::sessionUser(session.user, session.bearer, req);', ['held']),
        ("a looked-up session, held by the rule of the host asked (the node's HTTP service's read)", ANYWHERE,
         'auto        found   = to<RTransact>().lookupSession(std::move(credentials));\n'
         'auto&       session = found.session;\n'
         'user = nodeHost\n'
         '           ? SystemService::http_detail::nodeSessionUser(session.user, session.bearer, req)\n'
         '           : SystemService::http_detail::sessionUser(session.user, session.bearer, req);', ['held']),
        ("held by the rule of a host of the node's own services", ANYWHERE,
         'auto session = to<RTransact>().getSession(credentials);\n'
         'if (auto user = http_detail::nodeSessionUser(session.user, session.bearer, request))\n'
         '   return UsageIdentity::account(*user);', ['held']),
        ("held for everything the session holds, at a host of the node's own services", ANYWHERE,
         'auto session = to<RTransact>().getSession(req);\n'
         'if (!http_detail::nodeSessionSpeaks(session.bearer, req))\n'
         '   session.guest.clear();', ['held']),
        ('held for everything the session holds', ANYWHERE,
         'auto session = to<RTransact>().getSession(req);\n'
         'if (!http_detail::sessionSpeaks(session.bearer, req))\n'
         '{\n'
         '   session.user.reset();\n'
         '   session.guest.clear();\n'
         '}', ['held']),
        ('held, with a comment after the call', ANYWHERE,
         'user = http_detail::sessionUser(to<RTransact>().getUser(req), bearer, req);  // getUser(req), held\n',
         ['held']),
        # A token alone
        ('a token out of a message', ANYWHERE,
         'auto session = to<RTransact>().getSession(HttpRequest{\n'
         '    .host    = row->host,\n'
         '    .method  = "GET",\n'
         '    .target  = "/",\n'
         '    .headers = {{"authorization", "Bearer " + *request.token}},\n'
         '});', ['token']),
        ('a token out of a message, with what an event socket keeps of it', ANYWHERE,
         'return to<RTransact>().getBoundSession(HttpRequest{\n'
         '    .host    = host,\n'
         '    .method  = "GET",\n'
         '    .target  = "/",\n'
         '    .headers = {{"authorization", "Bearer " + token}},\n'
         '});', ['token']),
        ('a token out of a form', ANYWHERE,
         'auto named = to<SystemService::RTransact>().getUser(\n'
         '    HttpRequest{.host    = request.host,\n'
         '                .method  = "GET",\n'
         '                .target  = "/",\n'
         '                .headers = {{"Authorization", "Bearer " + std::string{*token}}}});', ['token']),
        # Not reads at all
        ('a comment', ANYWHERE, '// getSession(request) is read once\n/// getUser(request) too', []),
        ('a comment of several lines, each begun with a star', ANYWHERE,
         '/* Who asks:\n * getSession(request) is read once,\n * and getUser(request) never.\n */\nint x;', []),
        ('a Rust comment within a comment (the first close does not end it)',
         'packages/local/XSomething/service/src/lib.rs',
         '/* outer /* inner */ method!("getSession") is still in the comment\n*/\nlet x = 1;\n', []),
        ('a Rust comment after a lifetime, which opens no character',
         'packages/local/XSomething/service/src/lib.rs',
         "fn who<'a>(req: &'a Request) -> Option<&'a str> { None }  // not method!(\"getSession\")\n", []),
        ('other names', ANYWHERE,
         'bool getUserConf(psibase::AccountNumber account, uint8_t index);\n'
         'method(getUser, request),\n'
         'method(lookupSession, request),\n'
         'method(getBoundSession, request),\n'
         'auto row = forgetSession(socket);', []),
    ]
    # The transaction service's own, and each named place by its own words
    cases += [('own: ' + path, path, 'SessionInfo getSession(psibase::HttpRequest request);', ['own'])
              for path in OWN]
    cases += [('named: %s' % words, file, named_text(where, words), ['named'])
              for file, where, words, _ in NAMED]
    cases += [('in a named file, but not at its words: %s' % words, file, far_text(where, words), [None])
              for file, where, words, _ in NAMED]
    return cases


def wrong_on_lines(cases):
    """The cases the rules, as they are now, answer wrongly"""
    return [name for name, path, text, expected in cases
            if [why[0] if why else None for _, _, why in reads(path, text)] != expected]


# Each rule, taken out: (what is taken out, the global that holds it, what it is replaced with)
RULES_TAKEN_OUT = [
    ('a name that only ends in one of the reads\' names is no read', 'READ',
     re.compile(r'(?:%s)\s*\(|"(?:%s)"' % (NAMES, NAMES))),
    ('a read by the name lookupSession is a read', 'READ',
     re.compile(r'(?<![A-Za-z0-9_])(?:%s)\s*\(|"(?:%s)"' % (('getSession|getUser|getBoundSession',) * 2))),
    ('a read by the name getBoundSession is a read', 'READ',
     re.compile(r'(?<![A-Za-z0-9_])(?:%s)\s*\(|"(?:%s)"' % (('getSession|getUser|lookupSession',) * 2))),
    ('a read that is held passes', 'HELD', ()),
    ('held means within a few lines of the read', 'HELD_LINES', 1000),
    ('a read of a token alone passes', 'BEARER', re.compile(r'(?!)')),
    ('a token alone means a request that is built where it is read', 'BUILT', re.compile('')),
    ("the transaction service's own reads pass", 'OWN', {}),
    ('a read at a named place passes', 'NAMED', []),
    ("a named place is at its words, not anywhere after them", 'BEFORE_LINES', 1000),
    ("a named place is at its words, not anywhere before them", 'AFTER_LINES', 1000),
    ('comments are taken out before anything is looked for', 'without_comments',
     lambda text, rust=False: text),
]


def made_up_tree(top, files):
    """Writes the files (path under `top`: text) and has git track them all"""
    for path, text in files.items():
        os.makedirs(os.path.dirname(os.path.join(top, path)), exist_ok=True)
        with open(os.path.join(top, path), 'w', encoding='utf-8') as file:
            file.write(text)
    subprocess.run(['git', '-C', top, 'add', '--all'], check=True, stdout=subprocess.DEVNULL,
                   stderr=subprocess.DEVNULL)


def checked(*arguments):
    """`main` with these arguments: (its exit status, what it printed)"""
    said = io.StringIO()
    with contextlib.redirect_stdout(said), contextlib.redirect_stderr(said):
        status = main(['check-session-readers.py'] + list(arguments))
    return status, said.getvalue()


def wrong_on_trees(scratch):
    """`main` itself, on small checkouts made under `scratch`: what it got wrong, as text.
    This is where the paths that are looked at and left out, and the exit statuses, are tested."""
    wrong = []
    # A tree in which every read passes: one file for each entry of the
    # lists, a held read and a read of a token alone ...
    good = {path: 'SessionInfo getSession(psibase::HttpRequest request);\n' for path in OWN}
    for file, where, words, _ in NAMED:
        good[file] = good.get(file, '') + named_text(where, words)
    good['packages/local/XHeld/src/XHeld.cpp'] = HELD_READ
    good['packages/local/XHeld/include/services/local/XHeld.hpp'] = 'inline void f()\n{\n' + HELD_READ + '}\n'
    good['packages/user/Thing/src/Thing.cpp'] = (
        'auto session = to<RTransact>().getSession(HttpRequest{\n'
        '    .headers = {{"authorization", "Bearer " + token}},\n'
        '});\n')
    # ... and reads taken as they come where nothing is looked at: tests,
    # other kinds of file, outside packages/
    unseen = ['packages/local/XHeld/test/XHeld-test.cpp', 'packages/user/Thing/tests/cases.cpp',
              'packages/user/Thing/service/src/tests.rs', 'packages/local/XHeld/ui/src/page.ts',
              'libraries/thing/src/thing.cpp', 'rust/thing/src/lib.rs', 'programs/thing/main.cpp']
    good.update({path: TAKEN for path in unseen})
    passing = len(OWN) + len(NAMED) + 3

    def tree(name, files):
        top = os.path.join(scratch, name)
        os.makedirs(top)
        subprocess.run(['git', 'init', '-q', top], check=True, stdout=subprocess.DEVNULL,
                       stderr=subprocess.DEVNULL)
        made_up_tree(top, files)
        return top

    status, said = checked(tree('good', good))
    if status != 0 or ('%d reads of a session' % passing) not in said:
        wrong.append('a tree in which every read passes: exit %d, said: %s' % (status, said.strip()))
    # A file git does not track is not looked at (the check says so of itself)
    top = tree('untracked', good)
    with open(os.path.join(top, 'packages/local/XHeld/src/XNew.cpp'), 'w', encoding='utf-8') as file:
        file.write(TAKEN)
    status, said = checked(top)
    if status != 0:
        wrong.append('a read in a file git does not track: exit %d, said: %s' % (status, said.strip()))
    # One read taken as it comes, in each kind of file that is looked at:
    # told as file:line, and exit 1
    for path, line in [('packages/local/XRaw/src/XRaw.cpp', 2),
                       ('packages/local/XRaw/include/services/local/XRaw.hpp', 3),
                       ('packages/local/XRaw/service/src/lib.rs', 1),
                       ('packages/user/Deep/a/b/c/d/Deep.cpp', 1)]:
        text = '\n' * (line - 1) + (TAKEN if not path.endswith('.rs')
                                    else 'let session: SessionInfo = ask(method!("getSession"), packed);\n')
        status, said = checked(tree('raw-%s-%d' % (os.path.basename(path), line), dict(good, **{path: text})))
        if status != 1 or ('%s:%d: ' % (path, line)) not in said:
            wrong.append('a read taken as it comes in %s: exit %d, said: %s' % (path, status, said.strip()))
    # A file whose only read is by the third name, `lookupSession`, is
    # listed for the look like any other (the files are listed by the names)
    path = 'packages/local/XLooked/src/XLooked.cpp'
    status, said = checked(tree('raw-looked-up', dict(good, **{
        path: 'auto found = to<RTransact>().lookupSession(std::move(credentials));\n'
              'user       = found.session.user;\n'})))
    if status != 1 or ('%s:1: ' % path) not in said:
        wrong.append('a looked-up session taken as it comes in %s: exit %d, said: %s'
                     % (path, status, said.strip()))
    # ... and so is one whose only read is by the fourth, `getBoundSession`
    path = 'packages/local/XBound/src/XBound.cpp'
    status, said = checked(tree('raw-bound', dict(good, **{
        path: 'auto bound = to<RTransact>().getBoundSession(request);\n'
              'row->user  = bound.session.user.value_or(AccountNumber{});\n'})))
    if status != 1 or ('%s:1: ' % path) not in said:
        wrong.append('the session of a bound token taken as it comes in %s: exit %d, said: %s'
                     % (path, status, said.strip()))
    # An entry of the lists that no read matches: told, and exit 1
    for path in list(OWN)[:1] + [NAMED[0][0]]:
        status, said = checked(tree('stale-' + os.path.basename(path),
                                    {name: text for name, text in good.items() if name != path}))
        if status != 1 or 'no read matches the entry: ' + path not in said:
            wrong.append('an entry that no read matches (%s): exit %d, said: %s' % (path, status, said.strip()))
    # Not a git checkout: a failure with a sentence, never a pass and never a skip
    plain = os.path.join(scratch, 'plain')
    os.makedirs(os.path.join(plain, 'packages'))
    with open(os.path.join(plain, 'packages', 'XRaw.cpp'), 'w', encoding='utf-8') as file:
        file.write(TAKEN)
    status, said = checked(plain)
    if status != 2 or 'FAILED' not in said or 'is not a git checkout' not in said:
        wrong.append('a directory that is no git checkout: exit %d, said: %s' % (status, said.strip()))
    # ... and so for what is not there at all, and for arguments that are not the ones it takes
    status, said = checked(os.path.join(scratch, 'nothing-here'))
    if status != 2 or 'FAILED' not in said:
        wrong.append('a directory that does not exist: exit %d, said: %s' % (status, said.strip()))
    for arguments in [(), ('--nothing',), (plain, plain)]:
        status, said = checked(*arguments)
        if status != 2 or 'usage:' not in said:
            wrong.append('the arguments %s: exit %d' % (list(arguments), status))
    return wrong


def self_test():
    failed = []
    cases = cases_on_lines()
    for name in wrong_on_lines(cases):
        failed.append(name)
        print('self-test: wrong answer for: %s' % name)
    # A list that matches nothing is told, entry by entry
    if len(unmatched([])) != len(OWN) + len(NAMED):
        failed.append('unmatched')
        print('self-test: an entry that no read matches is not told')
    everything = []
    for name, path, text, expected in cases:
        everything += reads(path, text)
    if unmatched(everything):
        failed.append('matched')
        print('self-test: an entry is told as unmatched that a read matches: %s' % unmatched(everything))
    # EVERY RULE CARRIES WEIGHT: with it taken out, a case above gets a wrong
    # answer. (A rule that has stopped mattering, or cases that no longer
    # test it, are told here; and so nobody has to take anybody's word that
    # the cases can fail.)
    if not failed:
        for what, name, without in RULES_TAKEN_OUT:
            kept = globals()[name]
            globals()[name] = without
            try:
                noticed = wrong_on_lines(cases)
            finally:
                globals()[name] = kept
            if not noticed:
                failed.append(what)
                print('self-test: no case notices when this rule is taken out: %s' % what)
    # `main` itself, on small checkouts made here and removed again. git is
    # not to take them for part of a checkout this was started in, nor the
    # one of them that is no checkout for part of a checkout above it.
    for variable in ('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE'):
        os.environ.pop(variable, None)
    try:
        with tempfile.TemporaryDirectory(prefix='check-session-readers-') as scratch:
            os.environ['GIT_CEILING_DIRECTORIES'] = os.path.realpath(scratch)
            on_trees = wrong_on_trees(os.path.realpath(scratch))
    except (OSError, subprocess.CalledProcessError) as error:
        on_trees = ['the small checkouts could not be made (git is needed for this): %s' % error]
    finally:
        os.environ.pop('GIT_CEILING_DIRECTORIES', None)
    for what in on_trees:
        failed.append(what)
        print('self-test: wrong on a tree made here: %s' % what)
    if failed:
        print('check-session-readers: self-test FAILED (%d wrong)' % len(failed))
        return 1
    refused = sum(1 for _, _, _, expected in cases if expected == [None])
    print('check-session-readers: self-test passed (%d reads refused, %d cases accepted, '
          '%d rules each noticed when taken out, the check run on small trees made here)'
          % (refused, len(cases) - refused, len(RULES_TAKEN_OUT)))
    return 0


def main(argv):
    if len(argv) == 2 and argv[1] == '--self-test':
        return self_test()
    if len(argv) != 2 or argv[1].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    return check(argv[1])


if __name__ == '__main__':
    sys.exit(main(sys.argv))

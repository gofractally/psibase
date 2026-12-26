#!/usr/bin/env python3
"""No service takes a request's session as it comes.

Who a request is from is read from its session by the transaction service
(`RTransact::getSession`, and `getUser`, which is its account). The session
may have come as a token in the Authorization header, which the sender put
there and means, or as a cookie, which a browser adds to whatever any page of
the network asks of the host. A session cookie that comes with a request
naming another origin is therefore nobody, account or guest, at every
service, and one function says so for everybody: `sessionSpeaks`
(packages/system/HttpServer/include/services/system/HttpServerRequest.hpp),
with `sessionUser` beside it, which is that rule for the account of a
session. A reader that asks neither serves another app's page as the person
whose browser it runs in (gofractally/psibase#3386: x-events, x-peers and
x-usage did not, and x-signup took a guest so).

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

Looked at: the files git tracks under packages/ that end in .cpp, .hpp or
.rs, as they are in the working tree; folders named test or tests and files
named tests.rs are left out. A read is the name followed by '(', or the name
in quotes (how a Rust service names the method it calls). Lines that are
only a comment are not reads.

What this is not: a proof. It reads text. It does not see a session read
through a helper of another name, it does not follow a session into the
function it is passed to, and it does not tell a reader that asked
`sessionUser` for the account and then took the guest of the same session
(`session.guest`) as it came: the guest is `sessionSpeaks`'s to judge. And
it does not tell which of the two rules a reader ought to ask: that a
service of the node's own that answers its own host asks the rule for such
a host is read by a person.

usage: check-session-readers.py SOURCE_DIR   every read not held, as file:line: text; exit 1 if any
       check-session-readers.py --self-test  the rules, on lines made here

Exit 3: SOURCE_DIR is not a git checkout, or git is not installed (nothing
was checked: ctest shows the entry as skipped, never as passed).
"""
import os
import re
import subprocess
import sys

NAMES = 'getSession|getUser'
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
        'the declarations of the two reads',
    'packages/system/Transact/src/RTransact.cpp':
        'the definitions of the two reads',
}

# (file, where the words stand, the words, why the read is right as it is).
# 'line': in the read's own line; 'after': in one of the AFTER_LINES lines
# after it; 'before': in one of the BEFORE_LINES lines before it.
NAMED = [
    ('packages/local/XAdmin/src/XAdmin.cpp', 'after', 'cookieMayAct(',
     "the admin host's own rule for a cookie, which is narrower: a token in a header, "
     "or a request of the admin's own pages"),
    ('packages/local/XIntro/src/XIntro.cpp', 'after', '!session.bearer',
     'a token in a header and nothing else: without `bearer` nobody is named'),
    ('packages/local/XNotify/service/src/lib.rs', 'after', 'session.bearer.then_some(',
     'a token in a header and nothing else: without `bearer` nobody is named'),
    ('packages/system/HttpServer/src/HttpServer.cpp', 'before', 'SessionInfo sessionOf(',
     "the chain's HTTP service's one read; `serve`, its caller, passes the result "
     'through sessionUser'),
]

# From the repository's top. '*' crosses folders in a git pathspec.
LOOKED_AT = ['packages/*.cpp', 'packages/*.hpp', 'packages/*.rs']
LEFT_OUT = ['packages/*/test/*', 'packages/*/tests/*', 'packages/*/tests.rs']


def only_a_comment(line):
    return line.lstrip().startswith(('//', '/*', '*'))


def passes(path, lines, at):
    """Why the read in lines[at] of the file at path is not one taken as it
    comes: ('held',), ('token',), ('own', path), ('named', its index in
    NAMED); or None."""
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


def reads(path, lines):
    """Every read of a session in one file: (line number, text, why it passes or None)."""
    return [(at + 1, line.strip(), passes(path, lines, at))
            for at, line in enumerate(lines)
            if READ.search(line) and not only_a_comment(line)]


def unmatched(found):
    """The entries of OWN and NAMED that none of these reads matched, as text."""
    used = {why for _, _, why in found if why}
    stale = ['%s (every read in it)' % path for path in OWN if ('own', path) not in used]
    stale += ['%s (%s: "%s")' % (file, where, words)
              for index, (file, where, words, _) in enumerate(NAMED) if ('named', index) not in used]
    return stale


def self_test():
    def verdicts(path, text):
        return [why[0] if why else None for _, _, why in reads(path, text.split('\n'))]
    anywhere = 'packages/local/XSomething/src/XSomething.cpp'
    cases = [
        # Taken as they come: the three readers of gofractally/psibase#3386 as they were
        ('the account of the session, as it comes', anywhere,
         'auto session = to<RTransact>().getSession(request);\n'
         'if (session.user)\n'
         '   user = *session.user;', [None]),
        ('getUser, kept', anywhere,
         'user = to<RTransact>().getUser(req);', [None]),
        ('getUser, in a condition', anywhere,
         'if (auto user = to<RTransact>().getUser(credentials))\n'
         '   return UsageIdentity::account(*user);', [None]),
        ("the guest of the session, as it comes (the sign-up service's two reads as they were)", anywhere,
         'auto guest = to<RTransact>().getSession(req).guest;\n'
         'if (guest.empty())\n'
         '   return fail(req, HttpStatus::unauthorized, "Sign in with your passkey first.");', [None]),
        ('the session, as it comes, for roads that act for its guest', anywhere,
         '// Everything else is the sign-in page acting for a guest.\n'
         'auto session = to<RTransact>().getSession(request);\n'
         '\n'
         'if (target == "/status")\n'
         '   return serveStatus(request, session);', [None]),
        ('held, but too far below to be about this read', anywhere,
         'auto session = to<RTransact>().getSession(request);\n' + '\n' * HELD_LINES +
         'auto user = http_detail::sessionUser(session.user, session.bearer, request);', [None]),
        ('built here, with the headers of the request that came', anywhere,
         'auto session = to<RTransact>().getSession(HttpRequest{\n'
         '    .host    = request.host,\n'
         '    .headers = request.headers,\n'
         '});', [None]),
        ('built here, with a token and something more', anywhere,
         'auto session = to<RTransact>().getSession(HttpRequest{\n'
         '    .headers = {{"authorization", "Bearer " + token}},\n'
         '});\n'
         'other.headers = request.headers;', [None]),
        ('the method by its name, in a Rust service', 'packages/local/XSomething/service/src/lib.rs',
         'let session: SessionInfo = ask(R_TRANSACT, method!("getSession"), packed);\n'
         'session.user', [None]),
        ("a named place's words in another file", anywhere,
         'auto session = to<RTransact>().getSession(req);\n'
         'if (session.bearer || AdminLogin::cookieMayAct(req))', [None]),
        # Held
        ('held on the next line', anywhere,
         'auto session = to<RTransact>().getSession(request);\n'
         'auto user    = http_detail::sessionUser(session.user, session.bearer, request);', ['held']),
        ('held after a comment', anywhere,
         'auto session = to<RTransact>().getSession(req);\n'
         '// why\n'
         '// and more\n'
         'user = http_detail::sessionUser(session.user, session.bearer, req);', ['held']),
        ("held by the rule of a host of the node's own services", anywhere,
         'auto session = to<RTransact>().getSession(credentials);\n'
         'if (auto user = http_detail::nodeSessionUser(session.user, session.bearer, request))\n'
         '   return UsageIdentity::account(*user);', ['held']),
        ("held for everything the session holds, at a host of the node's own services", anywhere,
         'auto session = to<RTransact>().getSession(req);\n'
         'if (!http_detail::nodeSessionSpeaks(session.bearer, req))\n'
         '   session.guest.clear();', ['held']),
        ('held for everything the session holds', anywhere,
         'auto session = to<RTransact>().getSession(req);\n'
         'if (!http_detail::sessionSpeaks(session.bearer, req))\n'
         '{\n'
         '   session.user.reset();\n'
         '   session.guest.clear();\n'
         '}', ['held']),
        # A token alone
        ('a token out of a message', anywhere,
         'auto session = to<RTransact>().getSession(HttpRequest{\n'
         '    .host    = row->host,\n'
         '    .method  = "GET",\n'
         '    .target  = "/",\n'
         '    .headers = {{"authorization", "Bearer " + *request.token}},\n'
         '});', ['token']),
        ('a token out of a form', anywhere,
         'auto named = to<SystemService::RTransact>().getUser(\n'
         '    HttpRequest{.host    = request.host,\n'
         '                .method  = "GET",\n'
         '                .target  = "/",\n'
         '                .headers = {{"Authorization", "Bearer " + std::string{*token}}}});', ['token']),
        # Not reads at all
        ('a comment', anywhere, '// getSession(request) is read once\n/// getUser(request) too', []),
        ('other names', anywhere,
         'bool getUserConf(psibase::AccountNumber account, uint8_t index);\n'
         'method(getUser, request),\n'
         'auto row = forgetSession(socket);', []),
    ]
    # The transaction service's own, and each named place by its own words
    cases += [('own: ' + path, path, 'SessionInfo getSession(psibase::HttpRequest request);', ['own'])
              for path in OWN]
    for file, where, words, _ in NAMED:
        read = 'auto session = to<RTransact>().getSession(req);'
        text = {'line': read + ' ' + words,
                'after': read + '\n\n' + words,
                'before': words + '\n\n' + read}[where]
        cases.append(('named: %s' % words, file, text, ['named']))
    failed = [name for name, path, text, expected in cases if verdicts(path, text) != expected]
    for name in failed:
        print('self-test: wrong answer for: %s' % name)
    # A list that matches nothing is told, entry by entry
    if len(unmatched([])) != len(OWN) + len(NAMED):
        failed.append('unmatched')
        print('self-test: an entry that no read matches is not told')
    everything = []
    for name, path, text, expected in cases:
        everything += reads(path, text.split('\n'))
    if unmatched(everything):
        failed.append('matched')
        print('self-test: an entry is told as unmatched that a read matches: %s' % unmatched(everything))
    if failed:
        return 1
    refused = sum(1 for _, _, _, expected in cases if expected == [None])
    print('check-session-readers: self-test passed (%d reads refused, %d cases accepted)'
          % (refused, len(cases) - refused))
    return 0


def main(argv):
    if len(argv) == 2 and argv[1] == '--self-test':
        return self_test()
    if len(argv) != 2 or argv[1].startswith('-'):
        sys.stderr.write(__doc__)
        return 2
    source = argv[1]
    try:
        top = subprocess.run(['git', '-C', source, 'rev-parse', '--show-toplevel'],
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except OSError:
        print('check-session-readers: git is not installed; nothing was checked')
        return 3
    if top.returncode != 0:
        print('check-session-readers: %s is not a git checkout; nothing was checked' % source)
        return 3
    top = top.stdout.decode('utf-8', 'replace').rstrip('\n')
    # -l: the files only (each is then read whole). -I: a file git judges
    # binary is not searched. -z: names are divided by NUL.
    command = ['git', '-C', top, 'grep', '-l', '-I', '-z', '-E', NAMES, '--']
    command += [':(top)' + pattern for pattern in LOOKED_AT]
    command += [':(exclude,top)' + pattern for pattern in LEFT_OUT]
    listed = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if listed.returncode not in (0, 1):  # 1: no file matched
        sys.stderr.write(listed.stderr.decode('utf-8', 'replace'))
        print('check-session-readers: git grep failed (%d); nothing was checked' % listed.returncode)
        return 2
    found = []
    for name in sorted(n for n in listed.stdout.decode('utf-8', 'replace').split('\0') if n):
        with open(os.path.join(top, name), encoding='utf-8', errors='replace') as file:
            lines = file.read().split('\n')
        found += [(name, number, text, why) for number, text, why in reads(name, lines)]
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
            print('on the line of the read or one of the %d after it; or read a token alone; or, where the' % HELD_LINES)
            print('read is right as it is, name the place in this script with the reason.')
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


if __name__ == '__main__':
    sys.exit(main(sys.argv))

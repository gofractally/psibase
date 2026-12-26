#!/usr/bin/env python3
"""An account's website, kept in its `site` folder and published by its code entry, on a live node
(boot.sh), with a real HTTP client (curl over HTTPS) and, where Playwright is at hand, a browser (SITES.md).

    site.py <build-dir> <chain-dir> <port>     (PSIBASE_HOST, PSIBASE_CA as for boot.sh;
                                                PLAYWRIGHT_CORE: a directory whose node_modules
                                                has playwright-core, for the browser part)

It makes two accounts: one with a small site (a page with a stylesheet, a script and a
picture) in its `site` folder, one with nothing. The folder at `/site` alone publishes nothing:
the site is published as a tool publishes it, by the account's own setcode.setEntry and the file
store's followEntry in one transaction (`publish`). Then: the page, the stylesheet, the script
and the picture are each 200 with the right type on the account's own address; the headers; a
second request with the tag is 304; the switch to another folder is one transaction; the node's
"nothing here yet" page for the account without a site; in a browser, that the picture has a
size, the script ran, and the "nothing here yet" page links to the account's site folder in
Files; and last, with the identity gate on, that a visitor with no session is refused until
the account makes its site public.
Prints one line for each check and ends with the count; exit status 1 if any failed.
"""
import base64, hashlib, json, os, struct, subprocess, sys, zlib

BUILD, DIR, PORT = sys.argv[1], sys.argv[2], sys.argv[3]
HOST, CA = os.environ['PSIBASE_HOST'], os.environ['PSIBASE_CA']
HERE = os.path.dirname(os.path.abspath(__file__))
# New names each run, so that it can be run again on the same chain.
import random
TAG = ''.join(random.choice('abcdefghijklmnopqrstuvwxyz') for _ in range(6))
SITE, NONE = f'site{TAG}', f'none{TAG}'
failed = []
count = 0


def check(what, ok, detail=''):
    global count
    count += 1
    print(('ok    ' if ok else 'FAIL  ') + what + (f'   [{detail}]' if detail else ''), flush=True)
    if not ok:
        failed.append(what)


def psibase(*args, stdin=None):
    return subprocess.run([f'{BUILD}/rust/release/psibase', *args, '-a', f'http://{HOST}/', '--proxy', f'unix:{DIR}/socket'], input=stdin, capture_output=True, text=True)


def push(sender, service, *actions):
    body = json.dumps([{'sender': sender, 'service': service, 'method': m, 'data': d} for m, d in actions])
    run = psibase('push', '-', stdin=body)
    if run.returncode != 0:
        check(f'{sender} -> {service} {[m for m, _ in actions]}', False, (run.stdout + run.stderr).strip()[-400:])
    return run.returncode == 0


def http(account, target, method='GET', headers=(), brotli=False):
    """(status, content type, body bytes, {header: value}) from https://<account>.<host>:<port>, as any client gets it.
    brotli: asked as a browser asks (Accept-Encoding: br); the body is the bytes as sent, not decoded (a curl
    without Brotli cannot). Otherwise identity: the files this walk stores are not compressed, and a compressed
    file is not sent to such a client (406)."""
    out, head = f'{DIR}/site-reply.bin', f'{DIR}/site-reply.head'
    if os.path.exists(out):
        os.remove(out)
    cmd = ['curl', '-sS', '-H', 'Accept-Encoding: ' + ('br' if brotli else 'identity'), '--cacert', f'{CA}/ca.pem', '--resolve', f'{account}.{HOST}:{PORT}:127.0.0.1', '-o', out, '-D', head, f'https://{account}.{HOST}:{PORT}{target}']
    cmd += ['-I'] if method == 'HEAD' else ['-X', method]
    for h in headers:
        cmd += ['-H', h]
    run = subprocess.run(cmd, capture_output=True, text=True)
    if run.returncode != 0:
        return 0, '', run.stderr.encode(), {}
    lines = open(head).read().splitlines()
    got = {k.strip().lower(): v.strip() for k, v in (line.split(':', 1) for line in lines[1:] if ':' in line)}
    return int(lines[0].split()[1]), got.get('content-type', ''), open(out, 'rb').read() if method != 'HEAD' and os.path.exists(out) else b'', got


def handle(data):
    return 'b' + base64.b32encode(bytes([1, 0x55, 0x12, 0x20]) + hashlib.sha256(data).digest()).decode().lower().rstrip('=')


def put(account, path, data):
    return push(account, 'ipfs', ('putChunks', {'chunks': [{'hash': hashlib.sha256(data).hexdigest(), 'data': data.hex()}], 'tier': 1}), ('setPath', {'path': path, 'id': handle(data)}))


def digest_of(folder_id):
    """The 32 bytes a folder's content id names, in hex (FORMAT.md: the id is `b` and the base32 of 01 70 12 20
    and the digest)."""
    text = folder_id[1:].upper()
    raw = base64.b32decode(text + '=' * (-len(text) % 8))
    assert folder_id[:1] == 'b' and raw[:4] == bytes([1, 0x70, 0x12, 0x20]) and len(raw) == 36, folder_id
    return raw[4:].hex()


def publish_actions(account, folder_id):
    """What PUBLISHES the folder as the account's pages, as a tool sends it with the path's change (SITES.md,
    "What is published"): the account's own code entry names the folder (setcode.setEntry, kind 1, the digest of
    the folder's id), then the file store follows the entry (ipfs.followEntry). A path alone publishes nothing."""
    return [{'sender': account, 'service': 'setcode', 'method': 'setEntry', 'data': {'account': account, 'kind': 1, 'hash': digest_of(folder_id)}},
            {'sender': account, 'service': 'ipfs', 'method': 'followEntry', 'data': {'account': account}}]


def transact(what, actions):
    """One transaction of actions of more than one service: each is {sender, service, method, data}."""
    run = psibase('push', '-', stdin=json.dumps(actions))
    if run.returncode != 0:
        check(what, False, (run.stdout + run.stderr).strip()[-400:])
    return run.returncode == 0


def publish(account):
    """Publishes what `/site` of the account's files names now (its id as the Files app's address says it)."""
    folder_id = json.loads(http('ipfs', f'/@{account}/site')[2] or b'{}').get('id', '')
    return transact(f'{account} publishes its site folder', publish_actions(account, folder_id))


def png(width, height, colour):
    rows = b''.join(b'\x00' + bytes(colour) * width for _ in range(height))
    def part(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)) + part(b'IDAT', zlib.compress(rows)) + part(b'IEND', b'')


FILES = {
    'index.html': (b'<!doctype html>\n<html lang="en"><head><meta charset="utf-8"><title>a site in files</title>\n'
                   b'<link rel="stylesheet" href="/css/site.css"><script src="/js/app.js" defer></script></head>\n'
                   b'<body><h1 id="h">Hello from the site folder</h1><img id="logo" src="/img/logo.png" alt=""><p id="ran">the script has not run</p></body></html>\n', 'text/html'),
    'css/site.css': (b'h1 { color: rgb(0, 128, 0); }\n', 'text/css'),
    'js/app.js': (b'document.getElementById("ran").textContent = "the script ran";\n', 'text/javascript'),
    'img/logo.png': (png(48, 32, (59, 91, 219)), 'image/png'),
}

for account in (SITE, NONE):
    run = psibase('create', '-i', account)
    if run.returncode != 0 and 'exists' not in (run.stdout + run.stderr):
        sys.exit(f'the account {account} was not made: {(run.stdout + run.stderr).strip()[-400:]}')

# Nothing yet: not found, and for a page load the node's "nothing here yet" page.
status, _, _, _ = http(SITE, '/')
check('before anything is uploaded the address is not found', status == 404, str(status))

for folder in ('/site', '/site/css', '/site/js', '/site/img'):
    push(SITE, 'ipfs', ('mkdir', {'path': folder}))
for path, (data, _) in FILES.items():
    put(SITE, f'/site/{path}', data)
status, _, _, _ = http(SITE, '/')
check('the folder at /site of its files is not yet its site: the address is still not found', status == 404, str(status))
publish(SITE)

version = None
for target, path in (('/', 'index.html'), ('/index.html', 'index.html'), ('/css/site.css', 'css/site.css'), ('/js/app.js', 'js/app.js'), ('/img/logo.png', 'img/logo.png')):
    data, kind = FILES[path]
    status, got_kind, body, headers = http(SITE, target)
    check(f'https://{SITE}.{HOST}:{PORT}{target} is 200 {kind} with the file\'s bytes', (status, got_kind, body) == (200, kind, data), f'{status} {got_kind} {len(body)} bytes')
    version = version or headers.get('psibase-site-version')
    policy = headers.get('content-security-policy', '')
    check(f'{target}: tag is the content id, revalidated, nosniff, the site\'s version, a policy without sandbox',
          headers.get('etag') == f'"{handle(data)}"' and headers.get('cache-control') == 'no-cache' and headers.get('x-content-type-options') == 'nosniff'
          and headers.get('psibase-site-version') == version and version and 'sandbox' not in policy and "script-src 'self'" in policy and f'supervisor.{HOST}:{PORT}' in policy,
          json.dumps({k: headers.get(k) for k in ('etag', 'cache-control', 'x-content-type-options', 'psibase-site-version', 'content-security-policy')}))
    status, _, body, headers = http(SITE, target, headers=[f'If-None-Match: "{handle(data)}"'])
    check(f'{target}: asked again with its tag: 304, no body', (status, len(body)) == (304, 0), f'{status} {len(body)}')
status, _, _, headers = http(SITE, '/css')
check('a folder without the slash is sent to the address with it', (status, headers.get('location')) == (302, '/css/'), f'{status} {headers.get("location")}')
status, kind, body, headers = http(SITE, '/nothing.html', headers=['Accept: text/html'])
check('a path that names nothing in a site: the site\'s own 404, not the "nothing here yet" page', (status, body, headers.get('psibase-site-version')) == (404, b'Not found', version), f'{status} {body[:60]}')
status, _, body, headers = http('ipfs', f'/@{SITE}/site/index.html')
check('the same page from the Files app\'s address stays sandboxed', status == 200 and headers.get('content-security-policy', '').startswith('sandbox'), f'{status} {headers.get("content-security-policy")}')

# The switch: another tree in another folder, then one transaction: the path, the account's code entry, the
# file store's follow.
push(SITE, 'ipfs', ('mkdir', {'path': '/next'}))
put(SITE, '/next/index.html', b'<p>version two</p>')
before = http(SITE, '/')
push(SITE, 'ipfs', ('cp', {'from': '/next', 'to': '/staged'}))
listing = json.loads(http('ipfs', f'/@{SITE}/next')[2] or b'{}')
transact('the switch', [{'sender': SITE, 'service': 'ipfs', 'method': 'setPath', 'data': {'path': '/site', 'id': listing.get('id', '')}}]
         + publish_actions(SITE, listing.get('id', '')))
after = http(SITE, '/')
gone = http(SITE, '/css/site.css')
check('one transaction switches the site: before it the old page, after it the new one and nothing of the old tree, and the version is the new folder\'s id',
      before[2] == FILES['index.html'][0] and after[2] == b'<p>version two</p>' and after[3].get('psibase-site-version') == listing.get('id') != version and gone[0] == 404,
      f'{after[0]} {after[2][:40]} {after[3].get("psibase-site-version")} css {gone[0]}')
# ... and back, for the browser.
for folder in ('/site/css', '/site/js', '/site/img'):
    push(SITE, 'ipfs', ('mkdir', {'path': folder}))
for path, (data, _) in FILES.items():
    put(SITE, f'/site/{path}', data)
publish(SITE)
check('put back and published: the first tree has the id it had', http(SITE, '/')[3].get('psibase-site-version') == version)

# The account with nothing: the node's own page, as a page load gets it.
# The page is a file of the shared library's site in Files, stored compressed and sent as stored: a page load that
# takes Brotli (every browser) gets it; one that does not gets the plain 404 (SITES.md). Here it is compared, as
# sent, with the file the package CommonApi carries; what the page SAYS is read in the browser below.
import zipfile
with zipfile.ZipFile(f'{BUILD}/share/psibase/packages/CommonApi.psi') as package:
    carried = package.read('site/common-api/common/default-pages/index.html.br')
status, kind, body, headers = http(NONE, '/', headers=['Accept: text/html'], brotli=True)
check('an account with no server, nothing in sites and no site folder: 404 with the "nothing here yet" page, the library\'s file as the package carries it', status == 404 and headers.get('content-encoding') == 'br' and len(carried) > 100 and body == carried, f'{status} {kind} {headers.get("content-encoding")} {len(body)} bytes for {len(carried)}')
status, kind, body, headers = http(NONE, '/', headers=['Accept: text/html'])
check('... and a page load that does not take Brotli gets the plain 404', status == 404 and body == b"The resource '/' was not found", f'{status} {kind} {body[:80]}')

# A browser.
pw = os.environ.get('PLAYWRIGHT_CORE')
if pw and os.path.isdir(f'{pw}/node_modules/playwright-core'):
    run = subprocess.run(['node', f'{HERE}/site-browser.mjs', PORT, SITE, NONE], capture_output=True, text=True, env={**os.environ, 'NODE_EXTRA_CA_CERTS': f'{CA}/ca.pem'})
    for line in run.stdout.splitlines():
        if line.startswith(('ok ', 'FAIL ')):
            ok, _, what = line.partition(' ')
            check('browser: ' + what.strip(), ok == 'ok')
        else:
            print('      ' + line)
    if run.returncode != 0 and not any(line.startswith('FAIL') for line in run.stdout.splitlines()):
        check('browser: the script ran to its end', False, run.stderr.strip()[-600:])
else:
    print('skip  the browser part: PLAYWRIGHT_CORE is not set')

# The identity gate, as a public node has it: nobody is served unless the account says so.
def gate(required):
    run = subprocess.run(['curl', '-sS', '-o', '/dev/null', '-w', '%{http_code}', '--unix-socket', f'{DIR}/socket', '-X', 'PUT', f'http://x-http.{HOST}/identity_gate',
                          '-H', 'Content-Type: application/json', '-d', json.dumps({'required': required})], capture_output=True, text=True)
    return run.stdout.strip()

said = gate(True)
check('the node is told to ask who is asking', said == '200', said)
status, _, body, headers = http(SITE, '/img/logo.png')
check('gate on, no session: a file of the site is refused (401) and nothing of the site is said', status == 401 and 'psibase-site-version' not in headers, f'{status} {body[:60]}')
status, _, _, headers = http(SITE, '/', headers=['Accept: text/html', 'Sec-Fetch-Mode: navigate', 'Sec-Fetch-Dest: document'])
check('gate on, no session: a page load is sent to sign in', status == 302 and headers.get('location'), f'{status} {headers.get("location")}')
push(SITE, 'http', ('setPublic', {'isPublic': True}))
status, kind, body, _ = http(SITE, '/img/logo.png')
check('the account made its site public: the picture is 200 for a visitor with no session', (status, kind, body) == (200, 'image/png', FILES['img/logo.png'][0]), f'{status} {kind}')
status, kind, body, _ = http(SITE, '/', headers=['Accept: text/html', 'Sec-Fetch-Mode: navigate', 'Sec-Fetch-Dest: document'])
check('... and so is the page', (status, kind, body) == (200, 'text/html', FILES['index.html'][0]), f'{status} {kind}')
status, _, _, _ = http(NONE, '/img/logo.png')
check('another account is not public for that', status == 401, str(status))
gate(False)

print(f'\n{count - len(failed)} of {count} checks passed' + (': FAILED: ' + '; '.join(failed) if failed else ''))
sys.exit(1 if failed else 0)

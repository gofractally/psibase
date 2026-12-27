#!/usr/bin/env python3
"""Files of more than one chunk on a live node: stored as an uploader stores them, then fetched
whole and by range as any HTTP client fetches them (gofractally/psibase#2431, piece 2; FORMAT.md,
"A file of more than one chunk, as a reply").

    big-file.py <build-dir> <chain-dir> <port> [account]   (PSIBASE_HOST, PSIBASE_CA as for boot.sh)

Against a running chain that has the Ipfs package (boot.sh or demo-chain.sh). The account
(`bigdemo` unless named) is made if it is not there. It gets two files, the same bytes every run:

    /big-5m.bin      5 MiB + 1 byte (6 chunks, the last of one byte), stored objective
    /site/big.bin    3 MiB exactly (3 chunks), stored replicated: a file of the account's website
                     (the folder `/site` is then published as a tool publishes it: the account's own
                     setcode.setEntry and the file store's followEntry, in one transaction)

It prints their addresses and sha256, and then there are TWO PARTS, told apart in every line:

    [store]  what the service alone answers for: the ids are the IPFS tools' ids, and the chunks,
             listed and fetched one by one from ipfs+1, are the files.
    [node]   what needs the node to send a reply's rows (the header X-Psibase-Send-Rows): each
             file whole, to HEAD, and by Range (the first byte; a range across a chunk boundary;
             one across two; the last 100 bytes; the lone last byte; one that cannot be
             satisfied), with If-None-Match and If-Range, compared with the local bytes.

On a node without that piece every [node] line fails and the [store] lines pass: the last lines
say which part failed. Exit status: 0 all passed, 1 a [store] check failed, 2 only [node] checks
failed.
"""
import base64, hashlib, json, os, subprocess, sys

if len(sys.argv) < 4:
    sys.exit(__doc__)
BUILD, DIR, PORT = sys.argv[1], sys.argv[2], sys.argv[3]
ACCOUNT = sys.argv[4] if len(sys.argv) > 4 else 'bigdemo'
HOST, CA = os.environ['PSIBASE_HOST'], os.environ['PSIBASE_CA']
CHUNK = 1048576
# The id the IPFS tools give the 5 MiB + 1 file (vectors/vectors.json).
ID_5M = 'bafybeidxyp5rabiw4wmk6oz7tdprglbfkvpwbw3toyccyns5n2ohbihyf4'
failed = {'store': [], 'node': []}
count = {'store': 0, 'node': 0}


def check(part, what, ok, detail=''):
    count[part] += 1
    print(('ok    ' if ok else 'FAIL  ') + f'[{part}] ' + what + (f'   [{detail}]' if detail and not ok else ''), flush=True)
    if not ok:
        failed[part].append(what)
    return ok


# ---- the bytes, and their ids ----
def pattern(n, flip=0):
    """Byte i is the top byte of i * 2654435761 mod 2^32 (vectors/generate.mjs), xor `flip`."""
    return bytes(((((i * 2654435761) & 0xffffffff) >> 24) ^ flip) for i in range(n))


def varint(n):
    out = b''
    while True:
        out += bytes([(n & 0x7f) | (0x80 if n > 0x7f else 0)])
        n >>= 7
        if not n:
            return out


def cid(codec, digest):
    return 'b' + base64.b32encode(bytes([1, codec, 0x12, 0x20]) + digest).decode().lower().rstrip('=')


def tree(data):
    """(the file's id, its chunks, the digest of its one node): 2 to 1,024 chunks."""
    parts = [data[i:i + CHUNK] for i in range(0, len(data), CHUNK)]
    assert 2 <= len(parts) <= 1024
    node = b''
    for p in parts:
        body = b'\x0a\x24' + bytes([1, 0x55, 0x12, 0x20]) + hashlib.sha256(p).digest() + b'\x12\x00\x18' + varint(len(p))
        node += b'\x12' + varint(len(body)) + body
    fs = b'\x08\x02\x18' + varint(len(data)) + b''.join(b'\x20' + varint(len(p)) for p in parts)
    node += b'\x0a' + varint(len(fs)) + fs
    digest = hashlib.sha256(node).digest()
    return cid(0x70, digest), parts, digest


# ---- the node's doors ----
def psibase(*args, stdin=None):
    return subprocess.run([f'{BUILD}/rust/release/psibase', *args, '-a', f'http://{HOST}/', '--proxy', f'unix:{DIR}/socket'], input=stdin, capture_output=True, text=True)


def push(sender, service, *actions):
    body = json.dumps([{'sender': sender, 'service': service, 'method': m, 'data': d} for m, d in actions])
    run = psibase('push', '-', stdin=body)
    return run.returncode == 0, (run.stdout + run.stderr).strip()[-400:]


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


def http(name, target, method='GET', headers=(), body=None, kind=None):
    """(status, body bytes, {header: value}) from https://<name>.<host>:<port>, as any client gets it."""
    out, head = f'{DIR}/big-file-reply.bin', f'{DIR}/big-file-reply.head'
    for path in (out, head):
        if os.path.exists(path):
            os.remove(path)
    cmd = ['curl', '-sS', '--max-time', '120', '-H', 'Accept-Encoding: identity', '--cacert', f'{CA}/ca.pem', '--resolve', f'{name}.{HOST}:{PORT}:127.0.0.1', '-o', out, '-D', head, f'https://{name}.{HOST}:{PORT}{target}']
    cmd += ['-I'] if method == 'HEAD' else ['-X', method]
    for h in headers:
        cmd += ['-H', h]
    if body is not None:
        cmd += ['--data-binary', '@-', '-H', f'Content-Type: {kind}']
    run = subprocess.run(cmd, input=body, capture_output=True)
    lines = open(head, errors='replace').read().splitlines() if os.path.exists(head) else []
    got = {k.strip().lower(): v.strip() for k, v in (line.split(':', 1) for line in lines[1:] if ':' in line)}
    data = open(out, 'rb').read() if method != 'HEAD' and os.path.exists(out) else b''
    if not lines:
        return 0, run.stderr, {}
    if run.returncode != 0:
        # The reply began and did not end as its headers said (a body cut short, say).
        got['curl'] = run.stderr.decode(errors='replace').strip()
    return int(lines[0].split()[1]), data, got


def store(sender, data, tier):
    """Stores a file's chunks (one a transaction) and its node. Its id; None: a transaction failed."""
    handle, parts, digest = tree(data)
    for i, p in enumerate(parts):
        ok, said = push(sender, 'ipfs', ('putChunks', {'chunks': [{'hash': hashlib.sha256(p).hexdigest(), 'data': p.hex()}], 'tier': tier}))
        if not ok:
            print(f'      chunk {i}: {said}')
            return None
    ok, said = push(sender, 'ipfs', ('mkNode', {'hash': digest.hex(), 'depth': 1, 'children': [hashlib.sha256(p).hexdigest() for p in parts]}))
    if not ok:
        print(f'      the node: {said}')
        return None
    return handle


def by_chunks(handle):
    """The file as a client that checks each chunk gets it, from the service alone."""
    status, body, _ = http('ipfs', f'/ipfs/{handle}?chunks=0')
    if status != 200:
        return b''
    out = b''
    for c in json.loads(body)['chunks']:
        s, part, _ = http('ipfs', '/graphql', 'POST', body=c['handle'].encode(), kind='application/x-ipfs-chunk')
        if s != 200 or hashlib.sha256(part).hexdigest() != c['hash']:
            return b''
        out += part
    return out


def sha(data):
    return hashlib.sha256(data).hexdigest()


def fetches(what, name, target, data, tag, kind):
    """The [node] checks of one address."""
    size = len(data)
    status, body, got = http(name, target)
    whole = (status, len(body), sha(body)) == (200, size, sha(data))
    said = f'{status}, {len(body)} bytes, type {got.get("content-type")}, length {got.get("content-length")}'
    if not whole and (status >= 500 or 'x-psibase-send-rows' in got or body[:64] != data[:64]):
        said += '; THE NODE DID NOT SEND THE ROWS: ' + (body[:160].decode(errors='replace') if status >= 400 else 'the body is not the file (the record of its rows, if the header X-Psibase-Send-Rows came through)')
    if 'curl' in got:
        said += '; ' + got['curl']
    check('node', f'{what}: GET is the whole file, {size} bytes', whole, said)
    check('node', f'{what}:   Content-Length {size}, Accept-Ranges: bytes, ETag "{tag[:12]}…", type {kind}, and no X-Psibase-Send-Rows',
          (got.get('content-length'), got.get('accept-ranges'), got.get('etag'), got.get('content-type')) == (str(size), 'bytes', f'"{tag}"', kind) and 'x-psibase-send-rows' not in got and 'content-encoding' not in got,
          json.dumps({k: got.get(k) for k in ('content-length', 'accept-ranges', 'etag', 'content-type', 'x-psibase-send-rows', 'content-encoding')}))
    status, body, got = http(name, target, 'HEAD')
    check('node', f'{what}: HEAD is 200 with Content-Length {size} and no body', (status, got.get('content-length'), len(body)) == (200, str(size), 0), f'{status} length {got.get("content-length")}')
    for label, spec, first, last in [
        ('the first byte', 'bytes=0-0', 0, 0),
        ('across the first chunk boundary', f'bytes={CHUNK - 6}-{CHUNK + 9}', CHUNK - 6, CHUNK + 9),
        ('across two chunk boundaries', f'bytes={CHUNK - 1000}-{2 * CHUNK + 1000}', CHUNK - 1000, 2 * CHUNK + 1000),
        ('the last 100 bytes', 'bytes=-100', size - 100, size - 1),
        ('the last byte to the end', f'bytes={size - 1}-', size - 1, size - 1),
        ('a range that ends past the end', f'bytes={size - 10}-{size + 999}', size - 10, size - 1),
    ]:
        status, body, got = http(name, target, headers=[f'Range: {spec}'])
        want = data[first:last + 1]
        check('node', f'{what}: Range {spec} ({label}) is 206 with those {len(want)} bytes',
              (status, body, got.get('content-range'), got.get('content-length')) == (206, want, f'bytes {first}-{last}/{size}', str(len(want))),
              f'{status}, {len(body)} bytes{"" if body == want else " (not those)"}, Content-Range {got.get("content-range")}, length {got.get("content-length")}')
    status, body, got = http(name, target, headers=[f'Range: bytes={size + 10}-'])
    check('node', f'{what}: Range bytes={size + 10}- (past the end) is 416 with Content-Range bytes */{size}', (status, got.get('content-range')) == (416, f'bytes */{size}'), f'{status}, Content-Range {got.get("content-range")}, {len(body)} bytes')
    status, body, got = http(name, target, headers=[f'If-None-Match: "{tag}"'])
    check('node', f'{what}: If-None-Match with its tag is 304 with no body', (status, len(body)) == (304, 0), f'{status}, {len(body)} bytes')
    status, body, got = http(name, target, headers=['Range: bytes=5-14', f'If-Range: "{tag}"'])
    check('node', f'{what}: If-Range with its tag and a Range is 206', (status, body) == (206, data[5:15]), f'{status}, {len(body)} bytes')
    status, body, got = http(name, target, headers=['Range: bytes=5-14', 'If-Range: "another"'])
    check('node', f'{what}: If-Range with another tag is the whole file, 200', (status, len(body), sha(body)) == (200, size, sha(data)), f'{status}, {len(body)} bytes')


# ---- the run ----
run = psibase('create', '-i', ACCOUNT)
if run.returncode != 0 and 'exists' not in (run.stdout + run.stderr):
    sys.exit(f'the account {ACCOUNT} was not made: {(run.stdout + run.stderr).strip()[-400:]}')
# A chain that bills (demo-chain.sh) has the network's token beside it: fuel from the treasury.
if os.path.exists(f'{DIR}/psi-token'):
    token = int(open(f'{DIR}/psi-token').read().strip())
    push('prod', 'tokens', ('transfer', {
        'token_id': token, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': '0'},
        'to': {'trustee': 'vserver', 'beneficiary': ACCOUNT, 'kind': 31, 'tag': '0'},
        'amount': {'value': 100000000}, 'memo': 'fuel from the treasury', 'data': '', 'flags': 0, 'terms': 0}))

five, three = pattern(5 * CHUNK + 1), pattern(3 * CHUNK, 0x5a)
five_id = store(ACCOUNT, five, 0)
three_id = store(ACCOUNT, three, 1)
check('store', 'the 5 MiB + 1 file is stored (6 chunks, objective) under the id the IPFS tools give it', five_id == ID_5M, str(five_id))
check('store', 'the 3 MiB file is stored (3 chunks, replicated)', three_id is not None)
if not (five_id and three_id):
    sys.exit('the files were not stored: nothing to fetch')
# The folder `site` is made once; a second run finds it there.
push(ACCOUNT, 'ipfs', ('mkdir', {'path': '/site'}))
ok, said = push(ACCOUNT, 'ipfs', ('setPath', {'path': '/big-5m.bin', 'id': five_id}), ('setPath', {'path': '/site/big.bin', 'id': three_id}))
check('store', 'both are put at their paths: /big-5m.bin and /site/big.bin', ok, said)
# What /site names now is published: the account's website is the folder its code entry names, and no path.
site_id = json.loads(http('ipfs', f'/@{ACCOUNT}/site')[1] or b'{}').get('id', '')
run = psibase('push', '-', stdin=json.dumps(publish_actions(ACCOUNT, site_id)))
check('store', 'the folder /site is published as the account\'s website', run.returncode == 0, (run.stdout + run.stderr).strip()[-400:])
import time
time.sleep(2)

FILES, SITE = f'https://ipfs.{HOST}:{PORT}', f'https://{ACCOUNT}.{HOST}:{PORT}'
print(f'''
  5 MiB + 1   {len(five)} bytes   sha256 {sha(five)}
      id       {five_id}
      by id    {FILES}/ipfs/{five_id}
      by name  {FILES}/@{ACCOUNT}/big-5m.bin
  3 MiB       {len(three)} bytes   sha256 {sha(three)}
      id       {three_id}
      on the account's website   {SITE}/big.bin
      in Files                   {FILES}/@{ACCOUNT}/site/big.bin
  curl: --cacert {CA}/ca.pem --resolve ipfs.{HOST}:{PORT}:127.0.0.1 --resolve {ACCOUNT}.{HOST}:{PORT}:127.0.0.1
''', flush=True)

check('store', 'the 5 MiB + 1 file, its chunks listed and fetched one by one from ipfs+1 and each checked, is those bytes', by_chunks(five_id) == five)
check('store', 'the 3 MiB file, likewise', by_chunks(three_id) == three)

fetches('5 MiB + 1 by id', 'ipfs', f'/ipfs/{five_id}', five, five_id, 'application/octet-stream')
fetches('5 MiB + 1 by name', 'ipfs', f'/@{ACCOUNT}/big-5m.bin', five, five_id, 'application/octet-stream')
fetches("3 MiB on the account's website", ACCOUNT, '/big.bin', three, three_id, 'application/octet-stream')
fetches('3 MiB in Files', 'ipfs', f'/@{ACCOUNT}/site/big.bin', three, three_id, 'application/octet-stream')

print()
for part, name in (('store', 'storing the files and listing their chunks (the service)'), ('node', "sending a reply's rows as its body (the node, X-Psibase-Send-Rows)")):
    bad = failed[part]
    print(f'{"PASSED" if not bad else "FAILED"}  [{part}] {name}: {count[part] - len(bad)} of {count[part]} checks passed')
if failed['node'] and not failed['store']:
    print('The [node] part failed and the [store] part passed: that is what a node without the send-rows piece gives.')
sys.exit(1 if failed['store'] else 2 if failed['node'] else 0)

#!/usr/bin/env python3
"""The `ipfs` service on a live node (boot.sh): what an uploader and a reader do, through the
node's own doors. Actions go in with the `psibase` command over the node's socket; everything
that is read is read over HTTPS from ipfs.<host>, as a browser reads it.

    live.py <build-dir> <chain-dir> <port> [billing]     (PSIBASE_HOST, PSIBASE_CA as for boot.sh)

With `billing`: only the last part is run, on a chain the first part ran on. It switches the
chain's billing on (TestDefault boots with it off: a token is made, the billing service is
pointed at it, the accounts are given fuel) and compares, for an upload and an unpin, the
bytes and the price the store's estimate says with what the billing service charged.

Content ids are computed HERE, by a third implementation of FORMAT.md (not the service's code):
a file's from its chunks, a folder's from its entries. The chain must agree with each.
Prints one line for each check and ends with the count; exit status 1 if any failed.
"""
import base64, hashlib, json, os, subprocess, sys, time

BUILD, DIR, PORT = sys.argv[1], sys.argv[2], sys.argv[3]
HOST, CA = os.environ['PSIBASE_HOST'], os.environ['PSIBASE_CA']
CHUNK = 1048576
failed = []
count = 0


def check(what, ok, detail=''):
    global count
    count += 1
    print(('ok    ' if ok else 'FAIL  ') + what + (f'   [{detail}]' if detail else ''), flush=True)
    if not ok:
        failed.append(what)


# ---- FORMAT.md, again ----
def varint(n):
    out = b''
    while n >= 0x80:
        out += bytes([n & 0x7f | 0x80]); n >>= 7
    return out + bytes([n])


def cid(codec, digest):
    return 'b' + base64.b32encode(bytes([1, codec, 0x12, 0x20]) + digest).decode().lower().rstrip('=')


def cid_bytes(text):
    return base64.b32decode(text[1:].upper() + '=' * (-len(text[1:]) % 8))


def pattern(size, seed=0):
    return bytes((((i + seed) * 0x9e3779b1) & 0xffffffff) >> 24 for i in range(size))


def file_of(data):
    """(handle, Tsize, chunks, node (hash, children) or None) of a file of at most 1,024 chunks (one node)."""
    parts = [data[i:i + CHUNK] for i in range(0, len(data), CHUNK)] or [b'']
    hashes = [hashlib.sha256(p).digest() for p in parts]
    if len(parts) == 1:
        return cid(0x55, hashes[0]), len(data), parts, None
    node = b''
    for p, h in zip(parts, hashes):
        body = b'\x0a\x24' + bytes([1, 0x55, 0x12, 0x20]) + h + b'\x12\x00\x18' + varint(len(p))
        node += b'\x12' + varint(len(body)) + body
    fs = b'\x08\x02\x18' + varint(len(data)) + b''.join(b'\x20' + varint(len(p)) for p in parts)
    node += b'\x0a' + varint(len(fs)) + fs
    digest = hashlib.sha256(node).digest()
    return cid(0x70, digest), len(node) + len(data), parts, (digest, hashes)


def folder_of(entries):
    """(id, Tsize) of a folder of {name: (child id, child Tsize)}."""
    node = b''
    for name in sorted(entries, key=lambda n: n.encode()):
        child, tsize = entries[name]
        body = b'\x0a\x24' + cid_bytes(child) + b'\x12' + varint(len(name.encode())) + name.encode() + b'\x18' + varint(tsize)
        node += b'\x12' + varint(len(body)) + body
    node += b'\x0a\x02\x08\x01'
    return cid(0x70, hashlib.sha256(node).digest()), len(node) + sum(t for _, t in entries.values())


# ---- the node's doors ----
def psibase(*args, stdin=None):
    return subprocess.run([f'{BUILD}/rust/release/psibase', *args, '-a', f'http://{HOST}/', '--proxy', f'unix:{DIR}/socket'], input=stdin, capture_output=True, text=True)


def push(sender, *actions, service='ipfs', trace=False):
    """One transaction. (applied, what the command printed)"""
    body = json.dumps([{'sender': sender, 'service': service, 'method': m, 'data': d} for m, d in actions])
    run = psibase('push', *(['--trace', 'json'] if trace else []), '-', stdin=body)
    return run.returncode == 0, (run.stdout + run.stderr).strip()


def storage_settled(said):
    """What a transaction's own actions stored, net, in billed bytes, from its trace: the
    counts `transact` gave the billing service when it ended the transaction
    (`vserver::endTransaction`, once a transaction: the record `usage`, member
    `storedByAction`; gofractally/psibase#2437). None: no such action
    in the trace (billing is not installed, or the trace did not fit)."""
    found = []

    def walk(node):
        if isinstance(node, dict):
            action = node.get('action')
            if isinstance(action, dict) and action.get('service') == 'vserver' and action.get('method') == 'endTransaction' and isinstance(action.get('data'), dict):
                # One entry for each action of the transaction (gofractally/psibase#2445).
                usage = action['data'].get('usage')
                storage = (usage.get('storedByAction') if isinstance(usage, dict) else None) or []
                parts = storage if isinstance(storage, list) else [storage]
                found.append(sum(int(part.get('objectiveAdded', 0)) - int(part.get('objectiveRemoved', 0)) for part in parts))
            for value in node.values():
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)
    try:
        walk(json.loads(said[said.index('{'):]))
    except ValueError:
        return None
    return found[0] if found else None


def created_token(said):
    """The id `tokens::create` returned, from the transaction's trace (the trace has other
    actions' return values before it). 0: none."""
    found = []

    def walk(node):
        if isinstance(node, dict):
            action = node.get('action')
            if isinstance(action, dict) and action.get('service') == 'tokens' and action.get('method') == 'create' and isinstance(node.get('retval'), int):
                found.append(node['retval'])
            for value in node.values():
                walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)
    try:
        walk(json.loads(said[said.index('{'):]))
    except ValueError:
        return 0
    return found[0] if found else 0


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


def switch(folder_id):
    """THE SWITCH of alice's site, as a tool sends it: one transaction in which `/site` of her files names the
    folder, her code entry names it and the file store follows the entry."""
    actions = [{'sender': 'alice', 'service': 'ipfs', 'method': 'setPath', 'data': {'path': '/site', 'id': folder_id}}] + publish_actions('alice', folder_id)
    run = psibase('push', '-', stdin=json.dumps(actions))
    if run.returncode != 0:
        check('alice: the switch', False, (run.stdout + run.stderr).strip()[-400:])
    return run.returncode == 0


def must(sender, *actions):
    ok, said = push(sender, *actions)
    if not ok:
        check(f'{sender}: {[m for m, _ in actions]}', False, said[-400:])
    return ok


def http(target, method='GET', body=None, content_type=None, service='ipfs', bearer=None):
    """(status, content type, body bytes, headers text)"""
    out, head = f'{DIR}/reply.bin', f'{DIR}/reply.head'
    cmd = ['curl', '-sS', '--cacert', f'{CA}/ca.pem', '--resolve', f'{service}.{HOST}:{PORT}:127.0.0.1', '-o', out, '-D', head, '-X', method, f'https://{service}.{HOST}:{PORT}{target}']
    if bearer:
        cmd += ['-H', f'Authorization: Bearer {bearer}']
    if body is not None:
        open(f'{DIR}/request.bin', 'wb').write(body)
        cmd += ['--data-binary', f'@{DIR}/request.bin', '-H', f'Content-Type: {content_type}']
    run = subprocess.run(cmd, capture_output=True, text=True)
    if run.returncode != 0:
        return 0, '', run.stderr.encode(), ''
    headers = open(head).read()
    status = int(headers.split()[1])
    kind = next((line.split(':', 1)[1].strip() for line in headers.splitlines() if line.lower().startswith('content-type:')), '')
    return status, kind, open(out, 'rb').read(), headers


def graphql(query, service='ipfs', bearer=None):
    status, _, body, _ = http('/graphql', 'POST', json.dumps({'query': query}).encode(), 'application/json', service, bearer)
    try:
        return json.loads(body).get('data')
    except Exception:
        return {'error': f'{status} {body[:200]!r}'}


def upload(sender, data, tier):
    """Stores a file as an uploader does: 2 chunks a transaction, then its node. Its handle and Tsize."""
    handle, tsize, parts, node = file_of(data)
    for i in range(0, len(parts), 2):
        chunks = [{'hash': hashlib.sha256(p).hexdigest(), 'data': p.hex()} for p in parts[i:i + 2]]
        if not must(sender, ('putChunks', {'chunks': chunks, 'tier': tier})):
            return handle, tsize
    if node:
        must(sender, ('mkNode', {'hash': node[0].hex(), 'depth': 1, 'children': [h.hex() for h in node[1]]}))
    return handle, tsize


def settle():
    time.sleep(1.5)


def listing(path):
    status, _, body, _ = http(path)
    return json.loads(body) if status == 200 else {'status': status, 'body': body[:200].decode(errors='replace')}


def fetch_whole(handle):
    """A file of more than one chunk, as a client gets it: the list of its chunks, then each."""
    status, _, body, _ = http(f'/ipfs/{handle}?chunks=0')
    if status != 200:
        return b''
    out = b''
    for c in json.loads(body)['chunks']:
        s, _, part, _ = http('/graphql', 'POST', c['handle'].encode(), 'application/x-ipfs-chunk')
        if s != 200 or hashlib.sha256(part).hexdigest() != c['hash']:
            return b''
        out += part
    return out


# ---- the run ----
def first_part():
    global billed
    for account in ('alice', 'bob'):
        run = psibase('create', '-i', account)
        check(f'account {account} created', run.returncode == 0, (run.stdout + run.stderr).strip()[-200:] if run.returncode else '')
    settle()
    price = graphql('query { price(bytes: 1000000) { billed cost refund } }')
    print(f'      price of 1,000,000 bytes: {price}')
    billed = bool(price and price.get('price', {}).get('billed'))

    # 1. A file of one chunk, and a file of three.
    small = b'hello from a live node\n'
    small_id, small_t = upload('alice', small, 0)
    check('one-chunk file put at /hello.txt', must('alice', ('setPath', {'path': '/hello.txt', 'id': small_id})))
    big = pattern(2 * CHUNK + 5)
    big_id, big_t = upload('alice', big, 0)
    check('three-chunk file (2 MiB + 5) put at /big.bin', must('alice', ('setPath', {'path': '/big.bin', 'id': big_id})))
    settle()

    status, kind, body, headers = http(f'/ipfs/{small_id}')
    check('GET /ipfs/<id> of the one-chunk file: its bytes', (status, body) == (200, small), f'{status} {kind}')
    check('  with the id as its cache tag, immutable, sandboxed', f'"{small_id}"' in headers and 'immutable' in headers and 'sandbox' in headers.lower())
    status, kind, body, _ = http('/@alice/hello.txt')
    check('GET /@alice/hello.txt: its bytes, as text/plain', (status, kind, body) == (200, 'text/plain; charset=utf-8', small), f'{status} {kind}')
    status, kind, body, headers = http(f'/ipfs/{big_id}')
    check('GET /ipfs/<id> of the three-chunk file: its bytes, sent by the node from the rows of its chunks', (status, body) == (200, big), f'{status} {kind} {len(body)} bytes')
    check('  with the id as its cache tag, and the header that asked for it taken off', f'"{big_id}"' in headers and 'send-rows' not in headers.lower())
    check('  its chunks, fetched one by one from ipfs+1 and checked, are the file', fetch_whole(big_id) == big)
    status, kind, body, _ = http('/@alice/big.bin')
    check('GET /@alice/big.bin: the same bytes', (status, body) == (200, big), f'{status} {len(body)} bytes')

    # 2. Listing.
    top = {'hello.txt': (small_id, small_t), 'big.bin': (big_id, big_t)}
    top_id, _ = folder_of(top)
    page = listing('/@alice')
    names = [(e['name'], e['kind'], e['size'], e['type']) for e in page.get('entries', [])]
    check("GET /@alice: the listing, and the folder's id is the IPFS id of that folder", page.get('id') == top_id and names == [('big.bin', 'file', len(big), 'application/octet-stream'), ('hello.txt', 'file', len(small), 'text/plain')], f"{page.get('id')} {names}")
    page = listing('/@alice?first=1')
    check('  a page at a time', [e['name'] for e in page.get('entries', [])] == ['big.bin'] and page.get('hasNextPage') is True and page.get('count') == 2)

    # 3. Move, copy.
    check('mkdir /docs; move /hello.txt to /docs/hi.txt; copy /docs to /docs2', must('alice', ('mkdir', {'path': '/docs'})) and must('alice', ('mv', {'fromFolder': '/', 'fromName': 'hello.txt', 'toFolder': '/docs', 'toName': 'hi.txt'})) and must('alice', ('cp', {'from': '/docs', 'to': '/docs2'})))
    settle()
    docs_id, docs_t = folder_of({'hi.txt': (small_id, small_t)})
    top_id, _ = folder_of({'big.bin': (big_id, big_t), 'docs': (docs_id, docs_t), 'docs2': (docs_id, docs_t)})
    page = listing('/@alice')
    check('  the top folder is the id computed here; the copy is the same id as the original', page.get('id') == top_id and [e['handle'] for e in page.get('entries', []) if e['kind'] == 'folder'] == [docs_id, docs_id], str(page)[:300])
    status, kind, body, _ = http('/@alice/docs2/hi.txt')
    check('  GET /@alice/docs2/hi.txt: the file', (status, body) == (200, small))
    check('  GET /@alice/hello.txt: 404 not-found', http('/@alice/hello.txt')[0] == 404)
    status, kind, body, _ = http(f'/ipfs/{docs_id}/hi.txt')
    check("  GET /ipfs/<the folder's id>/hi.txt: the file, as text/plain", (status, kind, body) == (200, 'text/plain; charset=utf-8', small))
    # bob names alice's folder by its id.
    check('bob puts the same folder in his files by its id', must('bob', ('setPath', {'path': '/from-alice', 'id': docs_id})))

    # 4. Unpin and collect.
    before = graphql('query { unpinEstimate(account: "alice", path: "/big.bin") { bytes complete billed refund } }')
    print(f'      unpin estimate of /big.bin: {before}')
    check('unpin /big.bin, /docs, /docs2; collect', must('alice', ('unpin', {'path': '/big.bin'})) and must('alice', ('unpin', {'path': '/docs'})) and must('alice', ('unpin', {'path': '/docs2'})) and must('alice', ('collect', {'max': 2000})))
    settle()
    check('  the three-chunk file is gone: 404', http(f'/ipfs/{big_id}')[0] == 404)
    check("  the one-chunk file is still there: bob's folder names it", http(f'/ipfs/{small_id}')[0] == 200 and http('/@bob/from-alice/hi.txt')[2] == small)
    check("  alice's files are the empty folder", listing('/@alice').get('id') == 'bafybeiczsscdsbs7ffqz55asqdf3smv6klcw3gofszvwlyarci47bgf354')
    check('bob unpins it', must('bob', ('unpin', {'path': '/from-alice'})))
    settle()
    check('  and now it is gone: 404', http(f'/ipfs/{small_id}')[0] == 404)

    # 5. A site, published and switched. Its files are kept in the replicated tier.
    def publish(files, tier):
        """Stores the files and every folder of the tree, bottom up. The id of its top."""
        tree = {}
        for path, data in files.items():
            handle, tsize = upload('alice', data, tier)
            at = tree
            *above, name = path.split('/')
            for folder in above:
                at = at.setdefault(folder, {})
            at[name] = (handle, tsize)

        def put(folder):
            entries = {name: (put(child) if isinstance(child, dict) else child) for name, child in folder.items()}
            must('alice', ('putFolder', {'entries': [{'name': name, 'id': child} for name, (child, _) in entries.items()]}))
            return folder_of(entries)
        return put(tree)[0]


    v1 = {'index.html': b'<p>one</p>', 'app.js': b'one()', 'css/a.css': b'p{color:red}', 'img/logo.svg': b'<svg/>'}
    v2 = {'index.html': b'<p>two</p>', 'app.js': b'two()', 'css/a.css': b'p{color:blue}', 'img/logo.svg': b'<svg/>', 'new.html': b'<p>new</p>'}
    id1 = publish(v1, 1)
    check('site version one: every file and folder stored, then the switch (the path, her code entry, the store\'s follow) in one transaction', switch(id1))
    settle()


    def site():
        """The version the site is of, and every file read through /@alice/site/."""
        found = graphql('query { resolve(account: "alice", folder: "site", path: "") { handle version } }')
        files = {}
        for path in v2:
            status, _, body, _ = http(f'/@alice/site/{path}')
            if status == 200:
                files[path] = body
        return (found or {}).get('resolve', {}).get('version'), files


    version, files = site()
    check('  the site is version one, whole; its version is the id computed here', (version, files) == (id1, v1), str(version))
    tiers = graphql('query { tiers(handles: ["%s"]) }' % file_of(v1['index.html'])[0])
    # (On the Files app's origin a stored page or script is sent as its text: FORMAT.md, "What a file is served as".)
    check('  its files are in the write-only (replicated) tier, and ipfs+1 serves them', (tiers or {}).get('tiers') == [1] and http('/@alice/site/index.html')[1:3] == ('text/plain; charset=utf-8', v1['index.html']), str(tiers))
    id2 = publish(v2, 1)
    settle()
    version, files = site()
    check('  version two stored beside it: the site is still version one, whole', (version, files) == (id1, v1), str(version))
    check('  version one kept under another name (a copy), then the switch: one transaction', must('alice', ('cp', {'from': '/site', 'to': '/site-v1'})) and switch(id2))
    settle()
    version, files = site()
    check('  the site is version two, whole', (version, files) == (id2, v2), str(version))
    status, kind, body, headers = http(f'/ipfs/{id1}/app.js')
    check("  a file of version one is still read by the old version's id", (status, kind, body) == (200, 'text/plain; charset=utf-8', v1['app.js']) and 'immutable' in headers)
    check('  rolled back by the same transaction with the older id', switch(id1))
    settle()
    version, files = site()
    check('  the site is version one again, whole', (version, files) == (id1, v1), str(version))

    # 6. What it costs.
    estimate = graphql('query { unpinEstimate(account: "alice", path: "/site-v1") { bytes complete billed refund } whole: unpinEstimate(account: "alice", path: "/site") { bytes } }')
    print(f'      unpin estimates (site-v1 is the same folder as site: nothing would be released): {estimate}')
    print(f'      billed on this chain: {billed}')


# ---- what it costs: the estimate, and what was charged ----
# The rows of the store as storage is billed (key and value): core::cost.
def rows_of_network():
    """What a stored row of n bytes of key and value is billed as: the resource service's `rowCost`
    (the node's rule, gofractally/psibase#2509; not written again here), asked once for each length."""
    known = {}
    def row(n):
        if n not in known:
            known[n] = int(graphql('query { rowCost(keyLen: 0, valueLen: %d) }' % n, service='vserver')['rowCost'])
        return known[n]
    return row


def estimate_upload(data, name, tier, rows):
    """What the client plugin's `estimate_upload` adds up for a file nothing of which is stored:
    (the billed bytes kept, the billed bytes of the holds one transaction writes and a later one removes)."""
    row = rows
    parts = [data[i:i + CHUNK] for i in range(0, len(data), CHUNK)] or [b'']
    kept = sum(row(85) + (0 if tier else row(42 + len(p))) for p in parts)
    held = row(94) * len(parts)
    if len(parts) > 1:
        kept += row(42 + 32 * len(parts)) + row(101)
        held += row(94)
    return kept + len(name) + 45 + 8, held


def billing_part():
    own = lambda who: {'trustee': who, 'beneficiary': who, 'kind': 0, 'tag': '0'}
    fuel = lambda who, units: ('transfer', {'token_id': token, 'from': own('prod'), 'to': {'trustee': 'vserver', 'beneficiary': who, 'kind': 31, 'tag': '0'}, 'amount': {'value': units}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0})
    if not (graphql('query { price(bytes: 1) { billed } }') or {}).get('price', {}).get('billed'):
        ok, said = push('prod', ('create', {'precision': 4, 'max_issued': {'value': 10 ** 15}}), service='tokens', trace=True)
        token = created_token(said) if ok else 0
        ok = ok and push('prod', ('mint', {'token_id': token, 'amount': {'value': 10 ** 15}, 'memo': 'issue'}), ('setTokenConf', {'token_id': token, 'setting': 7}), service='tokens')[0]
        ok = ok and push('vserver', ('init_billing', {'fee_receiver': 'prod', 'token': token}), service='vserver')[0]
        ok = ok and push('prod', *[fuel(who, 10 ** 13 if who == 'alice' else 10 ** 11) for who in ('vserver', 'prod', 'alice', 'bob', 'accounts', 'root')], service='tokens')[0]
        ok = ok and push('vserver', ('enable_billing', {}), service='vserver')[0]
        check('billing switched on: a token, the billing service pointed at it, fuel for the accounts', ok)
        settle()
    push('alice', ('set_billing_events', {'events': 1}), service='vserver')
    token_of = psibase('login', 'alice').stdout.strip().splitlines()[-1].replace('bearer ', '')

    def billed():
        """alice's billing records, oldest first: (disk bytes, disk cost, cost) each."""
        data = graphql('query { billedHistory(account: "alice", last: 200) { edges { node { diskBytes diskCost cost netCost cpuCost } } } userResources(account: "alice") { creditUnits } }', 'vserver', token_of)
        return [e['node'] for e in data['billedHistory']['edges']], int(data['userResources']['creditUnits'])

    def units(text):
        return round(float(text) * 10000)

    def quote(n):
        price = graphql('query { price(bytes: %d) { billed cost refund } }' % n)['price']
        return int(price['cost']), int(price['refund'])

    rows = rows_of_network()
    print(f'      a row is billed as the node counts it (a hold of 94 bytes: {rows(94)}); storage released returns to the payer\'s reserved disk')

    def reserved():
        return int(graphql('query { diskAccount(account: "alice") { reserved } }', 'vserver', token_of)['diskAccount']['reserved'])

    def pushed(*actions):
        """One transaction of alice's; its net of billed bytes as the node counted it (None: not in the trace)."""
        ok, said = push('alice', *actions, trace=True)
        if not ok:
            check(f'alice: {[m for m, _ in actions]}', False, said[-400:])
        return storage_settled(said)

    # An upload of one chunk, and of three: the estimate, then what was settled.
    # (Names and bytes of this run's own, so that nothing of them is stored or named already.)
    tag = int(time.time()) % 100000
    big_name = f'cost-big-{tag}.bin'
    for name, data in ((f'cost-small-{tag}.txt', pattern(5000, tag)), (big_name, pattern(2 * CHUNK + 77, tag + 1))):
        kept, held = estimate_upload(data, name, 0, rows)
        estimate = int(graphql('query { uploadPrice(kept: %d, held: %d) { billed cost } }' % (kept, held))['uploadPrice']['cost'])
        before, credit_before = billed()
        # The upload, one transaction at a time, with the net each was settled for.
        handle, _, parts, node = file_of(data)
        nets = []
        for i in range(0, len(parts), 2):
            chunks = [{'hash': hashlib.sha256(p).hexdigest(), 'data': p.hex()} for p in parts[i:i + 2]]
            nets.append(('putChunks', pushed(('putChunks', {'chunks': chunks, 'tier': 0}))))
        if node:
            nets.append(('mkNode', pushed(('mkNode', {'hash': node[0].hex(), 'depth': 1, 'children': [h.hex() for h in node[1]]}))))
        nets.append(('setPath', pushed(('setPath', {'path': f'/{name}', 'id': handle}))))
        settle()
        after, credit_after = billed()
        records = after[len(before):]
        charged_bytes = sum(int(r['diskBytes']) for r in records)
        charged = sum(units(r['diskCost']) for r in records)
        print(f'      {name} ({len(data)} bytes, {len(records)} transactions):')
        print(f'        the net each transaction was settled for, in billed bytes: {nets}')
        print(f'        estimate: {kept} billed bytes kept, {held} held from one transaction to a later one, {estimate} units')
        print(f'        charged for disk: {charged_bytes} billed bytes net, {charged} units')
        print(f'        all resources (disk, network, cpu): {credit_before - credit_after} units')
        check(f'  {name}: one billing record a transaction', len(records) == len(nets), f'{len(records)} records, {len(nets)} transactions')
        check(f'  {name}: the bytes charged, net, are the estimate (within one row of {rows[0] + rows[1]})', abs(charged_bytes - kept) <= rows[0] + rows[1], f'{charged_bytes} against {kept}')
        # (Reserved disk is used before any is bought: an account that holds some is charged less than the estimate.)
        check(f'  {name}: the price charged is no more than the estimate (within 1 in 50: the price moves as storage is used)', charged <= estimate + estimate / 50 + 1, f'{charged} against {estimate}')

    # An unpin: no tokens come back; the bytes released are alice's reserved disk.
    held = reserved()
    found = graphql('query { unpinEstimate(account: "alice", path: "/%s") { bytes complete billed refund } }' % big_name)['unpinEstimate']
    before, credit_before = billed()
    net = pushed(('unpin', {'path': f'/{big_name}'}))
    settle()
    after, credit_after = billed()
    records = after[len(before):]
    freed = -sum(int(r['diskBytes']) for r in records)
    refund = -sum(units(r['diskCost']) for r in records)
    print(f'      unpin of /{big_name}: estimate {found["bytes"]} billed bytes released, refund {found["refund"]} units; settled for a net of {net}; billed {freed} bytes released, refund {refund} units; credit went up by {credit_after - credit_before} units')
    check(f'  the unpin: the bytes released are the estimate (within one row of {rows[0] + rows[1]})', abs(freed - found['bytes']) <= rows[0] + rows[1], f'{freed} against {found["bytes"]}')
    check('  the unpin: no tokens are refunded', refund == 0 and int(found['refund']) == 0, f'{refund} units, estimate {found["refund"]}')
    check('  the unpin: the bytes released are her reserved disk', reserved() - held == freed, f'{reserved() - held} against {freed}')


if len(sys.argv) > 4 and sys.argv[4] == 'billing':
    billing_part()
else:
    first_part()
print(f'\n{count - len(failed)} of {count} checks passed' + (': FAILED: ' + '; '.join(failed) if failed else ''))
sys.exit(1 if failed else 0)

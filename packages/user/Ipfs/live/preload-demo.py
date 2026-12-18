#!/usr/bin/env python3
"""The account `demo` with a small example site in its `site` folder, so that the Files page's
first screen is not empty (demo-chain.sh, DEMO=1). Over the node's socket, with the `psibase`
command: the account is made with no key (nobody signs in as it), given fuel from the treasury
the boot gave `prod`, and its three files are stored as an uploader stores them.

    preload-demo.py <build-dir> <chain-dir>      (PSIBASE_HOST)
"""
import base64, hashlib, json, os, struct, subprocess, sys, zlib

BUILD, DIR = sys.argv[1], sys.argv[2]
HOST = os.environ['PSIBASE_HOST']


def psibase(*args, stdin=None):
    return subprocess.run([f'{BUILD}/rust/release/psibase', *args, '-a', f'http://{HOST}/', '--proxy', f'unix:{DIR}/socket'], input=stdin, capture_output=True, text=True)


def push(sender, service, *actions):
    body = json.dumps([{'sender': sender, 'service': service, 'method': m, 'data': d} for m, d in actions])
    run = psibase('push', '-', stdin=body)
    if run.returncode != 0:
        sys.exit(f'{sender} -> {service} {[m for m, _ in actions]} failed: {(run.stdout + run.stderr).strip()[-600:]}')


def png(width, height, colour):
    """A small picture, one colour with a lighter band."""
    rows = b''
    for y in range(height):
        shade = [min(255, c + 60) if height // 3 <= y < 2 * height // 3 else c for c in colour]
        rows += b'\x00' + bytes(shade) * width
    def part(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    return b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0)) + part(b'IDAT', zlib.compress(rows)) + part(b'IEND', b'')


FILES = {
    '/site/index.html': b'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>demo's site</title>
<link rel="stylesheet" href="style.css">
</head>
<body>
<main>
<img src="logo.png" alt="" width="96" height="96">
<h1>Hello from the <code>site</code> folder</h1>
<p>These three files (this page, a stylesheet and a picture) are kept in the account <b>demo</b>'s files, in its folder <code>site</code>.</p>
</main>
</body>
</html>
''',
    '/site/style.css': b'''body { margin: 0; font: 18px/1.5 system-ui, sans-serif; background: #0f1115; color: #eceef2; }
main { max-width: 36rem; margin: 15vh auto; padding: 0 1.5rem; text-align: center; }
h1 { font-size: 1.8rem; }
img { border-radius: 20px; }
code { background: #272b33; border-radius: 6px; padding: 0.1em 0.35em; }
''',
    '/site/logo.png': png(96, 96, (59, 91, 219)),
}

run = psibase('create', '-i', 'demo')
# (Made already, by a run that stopped after it: go on.)
if run.returncode != 0 and 'exists' not in (run.stdout + run.stderr):
    sys.exit(f'the account demo was not made: {(run.stdout + run.stderr).strip()[-400:]}')
token = int(open(f'{DIR}/psi-token').read().strip())
push('prod', 'tokens', ('transfer', {
    'token_id': token, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': '0'},
    'to': {'trustee': 'vserver', 'beneficiary': 'demo', 'kind': 31, 'tag': '0'},
    'amount': {'value': 1000000}, 'memo': 'fuel from the treasury', 'data': '', 'flags': 0, 'terms': 0}))
push('demo', 'ipfs', ('mkdir', {'path': '/site'}))
for path, data in FILES.items():
    digest = hashlib.sha256(data).digest()
    # A file of one part is named by its bytes' hash (FORMAT.md): a raw content id.
    handle = 'b' + base64.b32encode(bytes([1, 0x55, 0x12, 0x20]) + digest).decode().lower().rstrip('=')
    push('demo', 'ipfs', ('putChunks', {'chunks': [{'hash': digest.hex(), 'data': data.hex()}], 'tier': 1}), ('setPath', {'path': path, 'id': handle}))
print('demo: the account `demo` (no key: nobody signs in as it) has /site/index.html, style.css, logo.png')

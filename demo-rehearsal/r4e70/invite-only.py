#!/usr/bin/env python3
# signup-dev.py: ONE complete sign-up through x-signup's development provider, with the HTTP
# requests the pages make (x-signup's ui/src and the invite page, packages/user/Invite/ui/src:
# link.ts, create.ts, accept.ts), sent as a visitor through the node's TCP port with the headers
# the public proxy would add. What the browser's vault would make (the account's two keys) are
# two key files given here.
#
#   signup-dev.py <port> <host> <account> <owner key file> <active key file> <out json>
#
# Prints each step; no private key is printed. The link's secret is written to <out json> (600).
import sys, os, json, base64, time, re, datetime
from hashlib import sha256
import requests
from cryptography.hazmat.primitives.asymmetric import ec, utils
from cryptography.hazmat.primitives.hashes import SHA256
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat, PrivateFormat, NoEncryption, load_der_private_key
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

sys.path.insert(0, os.environ['PSINODE_TESTS'])
from psinode import PrivateKey, verifier_for

port, host, account, owner_file, active_file, out = sys.argv[1:7]
base = 'http://127.0.0.1:%s' % port
PROXY = {'X-Forwarded-Proto': 'https', 'X-Forwarded-For': '203.0.113.9'}

def call(method, service, path, headers={}, **kw):
    # TLS_CA set: the node listens on https; each service is asked at its own name (which must resolve to this machine)
    if os.environ.get('TLS_CA'):
        return requests.request(method, 'https://%s.%s:%s%s' % (service, host, port, path), headers=dict({'X-Forwarded-For': '203.0.113.9'}, **headers),
                                allow_redirects=False, timeout=kw.pop('timeout', 30), verify=os.environ['TLS_CA'], **kw)
    h = dict(PROXY, Host='%s.%s' % (service, host), **headers)
    return requests.request(method, base + path, headers=h, allow_redirects=False, timeout=kw.pop('timeout', 30), **kw)

def b64url(b): return base64.urlsafe_b64encode(b).decode().rstrip('=')
def unb64url(t): return base64.urlsafe_b64decode(t + '=' * (-len(t) % 4))

own = {'Origin': 'https://x-signup.%s' % host + (':' + port if os.environ.get('TLS_CA') else '')}

resume = os.path.exists(out)
if resume:
    made = json.load(open(out)); invite_id, address, secret = made['id'], made['address'], unb64url(made['secret'])
    print('RESUMING with the invite', invite_id, 'made earlier (its link is in', out + ')')
else:
    # 1. what the first page reads
    r = call('GET', 'x-signup', '/status'); print('GET /status', r.status_code, r.text)
    status = r.json(); assert status['open'], 'sign-up is not open'
    r = call('GET', 'x-signup', '/'); print('GET / (the first page)', r.status_code, r.headers.get('Content-Type'))

    # 2. /begin with the development provider: a ticket, verified at once, and its cookie
    r = call('POST', 'x-signup', '/begin', headers=own, json={'provider': 'dev'})
    print('POST /begin', r.status_code, re.sub(r'"ticket":"[^"]*"', '"ticket":"<43 chars>"', r.text))
    assert r.status_code == 200, r.text
    ticket = r.json()['ticket']; assert r.json()['url'] is None
    cookies = r.raw.headers.getlist('Set-Cookie')
    given = [c for c in cookies if c.startswith('__Host-SIGNUP-T-')]
    assert len(given) == 1, cookies
    print('  cookie:', re.sub(r'=[A-Za-z0-9_-]{43}', '=<secret>', given[0]))
    cookie = {'Cookie': given[0].split(';')[0]}
    r = call('POST', 'x-signup', '/ticket/info', headers=dict(own, **cookie), json={'ticket': ticket})
    print('POST /ticket/info', r.status_code, r.text)
    r = call('GET', 'x-signup', '/ready?ticket=' + ticket, headers=cookie); print('GET /ready', r.status_code)

    # 3. the invite's key and the link's secret, as link.ts `make` makes them; /invite
    invite_key = ec.generate_private_key(ec.SECP256R1())
    spki = invite_key.public_key().public_bytes(Encoding.DER, PublicFormat.SubjectPublicKeyInfo)
    pkcs8 = invite_key.private_bytes(Encoding.DER, PrivateFormat.PKCS8, NoEncryption())
    secret, iv = os.urandom(16), os.urandom(12)
    sealed = b64url(iv + AESGCM(secret).encrypt(iv, pkcs8, None))
    t0 = time.time()
    r = call('POST', 'x-signup', '/invite', headers=dict(own, **cookie), timeout=60,
             json={'ticket': ticket, 'fingerprint': sha256(spki).hexdigest(), 'sealed': sealed})
    print('POST /invite', r.status_code, r.text, '(%.1f s)' % (time.time() - t0))
    assert r.status_code == 200, r.text
    made = r.json(); invite_id, address = made['id'], made['address']
    os.close(os.open(out, os.O_CREAT | os.O_WRONLY, 0o600))
    json.dump({'id': invite_id, 'address': address, 'secret': b64url(secret), 'account': account}, open(out, 'w'))
    print('  the link: http(s)://invite.%s/i/%s#<secret, in %s>' % (host, address, out))


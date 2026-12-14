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

# 4. the invite's own page, and its record
r = call('GET', 'invite', '/i/' + address); print('GET invite /i/%s' % address, r.status_code, r.headers.get('Content-Type'))
m = re.search(r'<script[^>]*id="invite-record"[^>]*>(.*?)</script>', r.text, re.S)
record = json.loads(m.group(1)) if m else {}
shown = dict(record); shown['secret'] = '<sealed key, %d chars>' % len(record.get('secret', ''))
print('  record:', json.dumps(shown))
# the secret opens the sealed key the chain keeps (link.ts `open`)
whole = unb64url(record['secret'])
opened = load_der_private_key(AESGCM(secret).decrypt(whole[:12], whole[12:], None), None)
if resume:
    invite_key = opened; spki = opened.public_key().public_bytes(Encoding.DER, PublicFormat.SubjectPublicKeyInfo)
assert opened.public_key().public_bytes(Encoding.DER, PublicFormat.SubjectPublicKeyInfo) == spki
print('  the link\'s secret opens the key the chain holds sealed: yes')

def gql(query):
    r = call('POST', 'invite', '/graphql', headers={'Content-Type': 'application/graphql'}, data=query)
    r.raise_for_status(); j = r.json(); assert not j.get('errors'), j
    return j['data']

print('  nameCheck:', gql('{ nameCheck(name: "%s") { ok problem taken } }' % account))

def head_tapos():
    h = call('GET', 'invite', '/common/tapos/head').json()
    t = h['time']; t = t[:-1] + '+00:00' if t.endswith('Z') else t
    exp = int(datetime.datetime.fromisoformat(t).timestamp()) + 8
    return {'refBlockIndex': h['refBlockIndex'], 'refBlockSuffix': h['refBlockSuffix'], 'flags': 0,
            'expiration': time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(exp))}

N = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551
def sign_p256(key, packed):
    r_, s_ = utils.decode_dss_signature(key.sign(packed, ec.ECDSA(SHA256())))
    if s_ > N // 2: s_ = N - s_
    return (r_.to_bytes(32, 'big') + s_.to_bytes(32, 'big')).hex()

PUSHES = []
def send(actions, claim, sign):
    trx = {'tapos': head_tapos(), 'actions': actions, 'claims': [claim]}
    p = call('POST', 'invite', '/common/pack/Transaction', json=trx); p.raise_for_status()
    s = call('POST', 'invite', '/common/pack/SignedTransaction', json={'transaction': trx, 'proofs': [sign(p.content)]}); s.raise_for_status()
    t0 = time.time()
    r = call('POST', 'invite', '/proxy/transact/push_transaction?wait_for=block',
             headers={'Content-Type': 'application/octet-stream'}, data=s.content, timeout=60)
    dt = time.time() - t0
    PUSHES.append(r)
    f = '%s.push%d-%s.reply.json' % (out, len(PUSHES), actions[0]['method'])
    open(f, 'w').write(r.text)
    print('  [push %d: %s] HTTP %d, %.3f s, %d bytes, Content-Type %s, whole reply in %s' % (len(PUSHES), actions[0]['method'], r.status_code, dt, len(r.content), r.headers.get('Content-Type'), f))
    return r

# 5. the creating transaction: invite.newAccount, sent by the credential's account, signed with the invite's key
owner, active = PrivateKey(open(owner_file).read().strip()), PrivateKey(open(active_file).read().strip())
creation = gql('{ creation(account: "%s", owner: "%s", ownerSeq: "1", active: "%s", activeSeq: "1") { sender service method data } }'
               % (account, owner.spki_der().hex(), active.spki_der().hex()))['creation']
assert creation, 'the invite service made no creating action'
print('  creation: sender %s, %s::%s, %d bytes of arguments' % (creation['sender'], creation['service'], creation['method'], len(creation['data']) // 2))
r = send([{'sender': creation['sender'], 'service': creation['service'], 'method': creation['method'], 'rawData': creation['data']}],
         {'service': 'verify-r1', 'rawData': spki.hex()}, lambda packed: sign_p256(invite_key, packed))
said = r.json() if r.headers.get('Content-Type', '').startswith('application/json') else {}
print('PUSH newAccount', r.status_code, {'outcome': said.get('outcome'), 'error': said.get('error')} if said else r.text[:600])
if not (r.status_code == 200 and said.get('outcome') == 'ok'):
    open(out + '.newAccount-refused.json', 'w').write(r.text); sys.exit('the creating transaction was refused; the whole reply is in ' + out + '.newAccount-refused.json')
print('  giftInvite state:', gql('{ giftInvite(id: %d) { state } }' % invite_id))

# 6. the account's first transaction: it accepts PSI and takes the gift (signed with its active key)
# (head 40e26af71a: claim names the account the invite made, and is null for any other name)
print('  made(id, account):', gql('{ made(id: %d, account: "%s") }' % (invite_id, account)))
wrong = gql('{ claim(id: %d, account: "%s") { amount } }' % (invite_id, 'notthisone'))['claim']
print('  claim asked with another name (null = refused):', wrong)
assert wrong is None
claim = gql('{ claim(id: %d, account: "%s") { token amount accept take } }' % (invite_id, account))['claim']
print('  claim:', dict({k: claim[k] for k in ('token', 'amount')}, accept='<%d hex chars>' % len(claim['accept']), take='<%d hex chars>' % len(claim['take'])) if claim else None)
assert claim
aspki = active.spki_der()
r = send([{'sender': account, 'service': 'tokens', 'method': 'accept', 'rawData': claim['accept']},
          {'sender': account, 'service': 'tokens', 'method': 'transfer', 'rawData': claim['take']}],
         {'service': verifier_for(aspki), 'rawData': aspki.hex()},
         lambda packed: active.sign_prehashed(sha256(packed).digest()).hex())
said = r.json() if r.headers.get('Content-Type', '').startswith('application/json') else {}
print('PUSH accept+take', r.status_code, {'outcome': said.get('outcome'), 'error': said.get('error')} if said else r.text[:600])
assert r.status_code == 200 and said.get('outcome') == 'ok', r.text[:2000]
print('  claim afterwards (null = taken):', gql('{ claim(id: %d, account: "%s") { amount } }' % (invite_id, account))['claim'])
r = call('GET', 'x-signup', '/status'); print('GET /status', r.status_code, r.text)
print('DONE: account', account, 'invite', invite_id)

#!/usr/bin/python

# The direct admin's passkey on a real node (gofractally/psibase#2395):
# the one-time password comes from the environment, the reset from the
# command line, and the node has no chain.
#
# The harness talks to the node over its UNIX socket, which is an admin by
# itself. A request that carries X-Forwarded-For with an outside address is
# not (x-admin refuses the socket rule when any forwarded address is not
# local), so that is how a remote visitor is played here.

import base64
import hashlib
import json
import os
import shutil
import socket
import subprocess
import time
import unittest

import requests

import testutil

PASSWORD = 'correct horse battery staple'
VARIABLE = 'PSIBASE_ADMIN_ENROLL_PASSWORD'
REMOTE = {'X-Forwarded-For': '203.0.113.9'}

def b64(data):
    if isinstance(data, str):
        data = data.encode()
    return base64.urlsafe_b64encode(data).rstrip(b'=').decode()

# ---- The node's vault (rust/node/psinode/VAULT.md, section 2): what the
# admin page computes from a passkey's PRF output, written here with
# `cryptography` and held to the vectors of the page's own test
# (packages/local/XAdmin/ui/test/vault-box.test.mjs) and of the node's crate.

THE_ONE_SENTENCE = "this passkey cannot unlock the node's vault"
UNLOCK_BOX = b'psibase node vault unlock box v1'

def hkdf32(ikm, salt, info):
    from cryptography.hazmat.primitives.hashes import SHA256
    from cryptography.hazmat.primitives.kdf.hkdf import HKDF
    return HKDF(algorithm=SHA256(), length=32, salt=salt, info=info).derive(ikm)

def unlock_secret(prf):
    '''U = HKDF-SHA256(prf, salt empty, info "psibase node vault unlock v1")'''
    return hkdf32(prf, b'', b'psibase node vault unlock v1')

def derive_key(ikm, info):
    '''The vault's derive_key: the first counter gives a scalar'''
    from cryptography.hazmat.primitives.asymmetric import ec
    return ec.derive_private_key(int.from_bytes(hkdf32(ikm, b'', info.encode() + b'\0'), 'big'), ec.SECP256R1())

def point_of(key):
    from cryptography.hazmat.primitives.serialization import PublicFormat, Encoding
    return key.public_key().public_bytes(Encoding.X962, PublicFormat.UncompressedPoint)

def seal_box(recipient, context, purpose, plaintext, sender=None, iv=None):
    '''A box: the sender's point (65), a nonce (12), AES-256-GCM of the
    plaintext with the context as associated data, under HKDF-SHA256(ECDH x,
    salt = context, info = purpose || sender's point || recipient's point)'''
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.ciphers.aead import AESGCM
    if sender is None:
        sender = ec.generate_private_key(ec.SECP256R1())
    if iv is None:
        iv = os.urandom(12)
    to = ec.EllipticCurvePublicKey.from_encoded_point(ec.SECP256R1(), recipient)
    sent_by = point_of(sender)
    key = hkdf32(sender.exchange(ec.ECDH(), to), context, purpose + sent_by + recipient)
    return sent_by + iv + AESGCM(key).encrypt(iv, plaintext, context)

def unb64(text):
    return base64.urlsafe_b64decode(text + '=' * (-len(text) % 4))

class Passkey:
    '''A P-256 key that answers as an authenticator would. `prf` stands
    in for the PRF extension: what the passkey gives the page for the
    vault's input at a sign-in (None: an authenticator without it).'''
    def __init__(self, prf=None):
        from cryptography.hazmat.primitives.asymmetric import ec
        self.private = ec.generate_private_key(ec.SECP256R1())
        self.id = b'python-passkey'
        self.prf = prf
    def secret(self):
        return unlock_secret(self.prf)
    @staticmethod
    def without_prf(other):
        '''The same passkey on an authenticator that answers no PRF'''
        result = Passkey()
        result.private = other.private
        result.id = other.id
        return result
    def spki(self):
        from cryptography.hazmat.primitives.serialization import PublicFormat, Encoding
        return self.private.public_key().public_bytes(Encoding.DER, PublicFormat.SubjectPublicKeyInfo)
    def sign(self, auth, client):
        '''DER ECDSA-SHA256 over authenticatorData || SHA-256(clientDataJSON); s is low or high as it comes'''
        from cryptography.hazmat.primitives.hashes import SHA256
        from cryptography.hazmat.primitives.asymmetric import ec
        return self.private.sign(auth + hashlib.sha256(client).digest(), ec.ECDSA(SHA256()))

class Admin:
    '''The admin host of a node, as a browser on its login page uses it'''
    def __init__(self, node):
        self.node = node
        self.host = 'x-admin.' + node.hostname
        self.origin = 'https://' + self.host
    def get(self, path, headers={}):
        # The admin's cookie counts only on a request of the admin page's
        # own. This client is no browser and says nothing of where a
        # request is from, so with a cookie it says what the page's request
        # would: the admin host's own origin.
        headers = dict(headers)
        if 'Cookie' in headers and 'Origin' not in headers and 'Sec-Fetch-Site' not in headers:
            headers['Origin'] = self.origin
        return self.node.get(path, service='x-admin', headers=headers)
    def post(self, path, body=None, headers={}, origin=True):
        headers = dict(headers)
        if origin is True:
            headers['Origin'] = self.origin
        elif origin:
            headers['Origin'] = origin
        return self.node.post(path, service='x-admin', json=body, headers=headers)
    def state(self, headers={}):
        reply = self.get('/admin-login/state', headers)
        reply.raise_for_status()
        return reply.json()
    def auth_data(self, flags):
        return hashlib.sha256(self.host.encode()).digest() + bytes([flags]) + bytes(4)
    def client_data(self, kind, challenge):
        return json.dumps({'type': kind, 'challenge': challenge, 'origin': self.origin, 'crossOrigin': False}).encode()
    def enroll(self, passkey, password=PASSWORD, at_create=False):
        '''`at_create`: the passkey gives its secret when it is made, and
        the box goes with the enrolment (one touch)'''
        begin = self.post('/admin-login/enroll/begin', {'password': password})
        begin.raise_for_status()
        challenge = begin.json()['challenge']
        body = {
            'challenge': challenge,
            'credentialId': b64(passkey.id),
            'clientDataJSON': b64(self.client_data('webauthn.create', challenge)),
            'authenticatorData': b64(self.auth_data(0x45)),
            'publicKey': b64(passkey.spki()),
            'algorithm': -7}
        if at_create:
            vault = begin.json()['vault']
            body['box'] = b64(seal_box(unb64(vault['publicKey']), unb64(vault['nonce']), UNLOCK_BOX, passkey.secret()))
        return self.post('/admin-login/enroll/finish', body)
    def sign_in(self, passkey, box=None):
        '''`box`: what is sent as the box, if not the passkey's own unlock
        secret sealed to the challenge (nothing for a passkey without PRF)'''
        begin = self.post('/admin-login/begin', {})
        begin.raise_for_status()
        challenge = begin.json()['challenge']
        client = self.client_data('webauthn.get', challenge)
        auth = self.auth_data(0x05)
        body = {
            'challenge': challenge,
            'credentialId': b64(passkey.id),
            'clientDataJSON': b64(client),
            'authenticatorData': b64(auth),
            'signature': b64(passkey.sign(auth, client))}
        vault = begin.json().get('vault')
        if box is None and passkey.prf is not None and vault:
            box = seal_box(unb64(vault['publicKey']), unb64(vault['nonce']), UNLOCK_BOX, passkey.secret())
        if box is not None:
            body['box'] = b64(box)
        return self.post('/admin-login/finish', body)
    def vault(self, headers={}):
        reply = self.get('/vault', headers)
        reply.raise_for_status()
        return reply.json()
    def touch(self, passkey, session):
        '''A fresh touch of the session's passkey: a challenge of the
        vault's, and the passkey's unlock secret in a box to it'''
        reply = self.post('/vault/challenge', None, session)
        reply.raise_for_status()
        challenge = reply.json()
        assert unb64(challenge['credentialId']) == passkey.id
        box = seal_box(unb64(challenge['publicKey']), unb64(challenge['nonce']), UNLOCK_BOX, passkey.secret())
        return {'nonce': challenge['nonce'], 'box': b64(box)}

class TcpAdmin(Admin):
    '''The same over loopback TCP, with no forwarding header: a browser or
    a script on the node's own machine. The host is a localhost name, where
    plain http is this host's own origin.'''
    def __init__(self, node, port):
        self.node = node
        self.port = port
        self.host = 'x-admin.psibase.localhost'
        self.origin = 'https://%s:%d' % (self.host, port)
    def request(self, method, path, service='x-admin', headers={}, **kw):
        headers = dict(headers)
        headers['Host'] = '%s.psibase.localhost:%d' % (service, self.port)
        import urllib3
        urllib3.disable_warnings(urllib3.exceptions.InsecureRequestWarning)
        return requests.request(method, 'https://127.0.0.1:%d%s' % (self.port, path), headers=headers,
                                allow_redirects=False, timeout=10, verify=False, **kw)
    def get(self, path, headers={}, service='x-admin'):
        # (As Admin.get: a cookie from this client comes with the admin host's own origin.)
        headers = dict(headers)
        if service == 'x-admin' and 'Cookie' in headers and 'Origin' not in headers and 'Sec-Fetch-Site' not in headers:
            headers['Origin'] = self.origin
        return self.request('GET', path, service, headers)
    def post(self, path, body=None, headers={}, origin=True):
        headers = dict(headers)
        if origin is True:
            headers['Origin'] = self.origin
        elif origin:
            headers['Origin'] = origin
        return self.request('POST', path, 'x-admin', headers, json=body)
    def admin_routes(self, headers={}):
        '''The status of a route of each kind: x-admin's own, the node's native
        one, and another local service's through x-admin's check'''
        return [self.get('/config', headers).status_code,
                self.get('/native/admin/status', headers).status_code,
                self.get('/peers', headers, 'x-peers').status_code,
                self.get('/identity_gate', headers, 'x-http').status_code]

# A node serves nothing over plain HTTP on a port (rust/node/psinode/VAULT.md,
# section 8): a test node with a TCP listener listens with https, with the
# development CA's certificate for psibase.localhost (PSIBASE_CA names the
# CA's directory; ~/.psibase-dev-ca if it is not set). The tests here are of
# x-admin, not of TLS: the client does not check the certificate.
DEV_CA = os.environ.get('PSIBASE_CA') or os.path.expanduser('~/.psibase-dev-ca')
TLS = ['--tls-cert', os.path.join(DEV_CA, 'psibase.localhost.pem'),
       '--tls-key', os.path.join(DEV_CA, 'psibase.localhost.key')]
def no_test_mode(cluster, name, **kw):
    '''A node that is NOT a test node: started without --insecure-test-mode,
    so its vault is what a passkey makes of it (none, until one does).'''
    a = cluster.make_node(name, start=False, **kw)
    a.insecure_test_mode = False
    a.start()
    return a
RESET_REFUSED = ("--admin-reset-passkey would leave the node's vault with no passkey that opens it: "
                 "its keys and secrets would be lost. Sign in with a passkey that unlocks the vault "
                 "and add the new one from there.")
GATE = "The node has no key yet: an admin signs in at x-admin to unlock the node's vault"

def need_tls(test):
    if not all(os.path.exists(path) for path in TLS[1::2]):
        test.skipTest('no development certificate for psibase.localhost in ' + DEV_CA)

def tls_listener(port):
    return 'https://127.0.0.1:%d' % port

def free_port():
    with socket.socket() as s:
        s.bind(('127.0.0.1', 0))
        return s.getsockname()[1]

def session_of(reply):
    '''The session cookie a reply sets, as a Cookie header'''
    value = reply.headers['Set-Cookie']
    assert value.startswith('__Host-ADMIN=')
    for attribute in ('HttpOnly', 'Secure', 'SameSite=Strict', 'Path=/', 'Max-Age=43200'):
        assert attribute in value, value
    return {'Cookie': value.split(';')[0]}

def log_of(node):
    try:
        with node.log() as f:
            return f.read()
    except FileNotFoundError:
        return ''

def restart(node, password=PASSWORD, extra_args=[]):
    node.shutdown()
    node.env[VARIABLE] = password
    node.extra_args = list(getattr(node, 'kept_args', [])) + list(extra_args)
    node.start()

class TestAdminLogin(unittest.TestCase):
    @testutil.psinode_test
    def test_not_armed(self, cluster):
        # No password in the environment: nobody can enrol
        (a,) = cluster.complete('a', env={VARIABLE: None})
        admin = Admin(a)
        state = admin.state()
        self.assertEqual(state, {'enrolled': False, 'armed': False, 'keyAdmin': False, 'signedIn': False,
                                 'authorized': True, 'rpId': 'x-admin.a', 'rootHost': 'a'})
        self.assertEqual(admin.get('/admin-login/state').headers['Cache-Control'], 'no-store')
        self.assertFalse(admin.state(REMOTE)['authorized'])
        self.assertEqual(admin.post('/admin-login/enroll/begin', {'password': PASSWORD}).status_code, 409)
        self.assertEqual(admin.post('/admin-login/begin', {}).status_code, 409)

        # A password that is too short does not arm it, and the log says why
        restart(a, 'tooshort-pw-1')
        self.assertFalse(admin.state()['armed'])
        self.assertEqual(admin.post('/admin-login/enroll/begin', {'password': 'tooshort-pw-1'}).status_code, 409)
        log = log_of(a)
        self.assertIn('shorter than 16 characters', log)
        self.assertNotIn('tooshort-pw-1', log)

    @testutil.psinode_test
    def test_wrong_password_limit(self, cluster):
        (a,) = cluster.complete('a', env={VARIABLE: PASSWORD})
        admin = Admin(a)
        self.assertTrue(admin.state()['armed'])
        self.assertTrue(admin.state(REMOTE)['armed'])

        # Only the admin host's own pages may post
        body = {'password': PASSWORD}
        self.assertEqual(admin.post('/admin-login/enroll/begin', body, origin=False).status_code, 403)
        self.assertEqual(admin.post('/admin-login/enroll/begin', body, origin='https://a').status_code, 403)
        self.assertEqual(admin.post('/admin-login/enroll/begin', body, origin='https://evil.a').status_code, 403)
        self.assertEqual(admin.post('/admin-login/enroll/begin', body, origin='http://x-admin.a').status_code, 403)
        for path in ['/admin-login/enroll/finish', '/admin-login/begin', '/admin-login/finish', '/admin-login/out']:
            self.assertEqual(admin.post(path, {}, origin=False).status_code, 403, path)
        reply = admin.post('/admin-login/enroll/begin', body)
        self.assertEqual(reply.status_code, 200)
        self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
        self.assertEqual(reply.json()['rpId'], 'x-admin.a')
        self.assertEqual(reply.json()['rpName'], 'a node admin')

        for i in range(5):
            self.assertTrue(admin.state()['armed'])
            self.assertEqual(admin.post('/admin-login/enroll/begin', {'password': PASSWORD + '!'}).status_code, 403)
        self.assertFalse(admin.state()['armed'])
        self.assertEqual(admin.post('/admin-login/enroll/begin', body).status_code, 409)

        # Until the node starts again
        restart(a)
        self.assertTrue(admin.state()['armed'])
        self.assertEqual(admin.post('/admin-login/enroll/begin', body).status_code, 200)

        # The password is in the environment and nowhere in the log
        log = log_of(a)
        self.assertIn('enrolment is armed', log)
        self.assertNotIn(PASSWORD, log)

    @testutil.psinode_test
    def test_passkey_and_reset(self, cluster):
        # The reset is for a node whose vault was never made: this node
        # has no development secret, and its passkey never presents an
        # unlock secret, so the vault stays `none` (and every host but
        # x-admin's answers 503: the node has no key).
        a = no_test_mode(cluster, 'a', env={VARIABLE: PASSWORD})
        admin = Admin(a)
        passkey = Passkey()

        # A remote visitor is nobody; the pages are public and the routes are not
        # (and so is the node's own socket, on a node that is not a test node)
        reply = admin.get('/', REMOTE)
        self.assertEqual(reply.status_code, 200)
        self.assertIn('<html', reply.text.lower())
        for headers in [{'Content-Type': 'text/html'}, dict(REMOTE, **{'Content-Type': 'text/html'})]:
            self.assertEqual(a.put('/login-test.html', service='x-admin', data='another page',
                                   headers=headers).status_code, 401)
        for path in ['/config', '/admin_accounts', '/native/admin/status', '/native/admin/perf', '/services/x-admin']:
            self.assertEqual(admin.get(path, REMOTE).status_code, 401, path)

        # Enrol
        reply = admin.enroll(passkey)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(reply.json(), {'signedIn': True})
        session = session_of(reply)
        state = admin.state(dict(REMOTE, **session))
        self.assertEqual(state, {'enrolled': True, 'armed': False, 'keyAdmin': False, 'signedIn': True,
                                 'authorized': True, 'rpId': 'x-admin.a', 'rootHost': 'a'})
        self.assertEqual(admin.post('/admin-login/enroll/begin', {'password': PASSWORD}).status_code, 409)

        # The session is an admin: reads as they are, changes from the admin host's own pages
        remote = dict(REMOTE, **session)
        for path in ['/config', '/admin_accounts', '/native/admin/status']:
            reply = admin.get(path, remote)
            self.assertEqual(reply.status_code, 200, path)
            self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
        grant = {'account': 'alice', 'admin': True}
        self.assertEqual(admin.post('/admin_accounts', grant, REMOTE).status_code, 401)
        self.assertEqual(admin.post('/admin_accounts', grant, remote, origin=False).status_code, 401)
        self.assertEqual(admin.post('/admin_accounts', grant, remote, origin='https://evil.a').status_code, 401)
        self.assertEqual(admin.get('/admin_accounts', remote).json(), [])
        self.assertEqual(admin.post('/admin_accounts', grant, remote).status_code, 200)
        self.assertEqual(admin.get('/admin_accounts', remote).json(), ['alice'])
        self.assertEqual(admin.post('/admin_accounts', {'account': 'alice', 'admin': False}, remote).status_code, 200)
        # The cookie is the admin host's own
        reply = a.get('/identity_gate', service='x-http', headers=remote)
        self.assertEqual((reply.status_code, reply.text.strip(), reply.headers.get('Retry-After')), (503, GATE, '10'))

        # A restart, with the same password or another, displaces nothing
        restart(a)
        self.assertEqual(admin.state(remote)['signedIn'], True)
        restart(a, 'another password, long enough')
        state = admin.state(remote)
        self.assertEqual((state['enrolled'], state['armed'], state['signedIn']), (True, False, True))
        self.assertEqual(admin.post('/admin-login/enroll/begin', {'password': 'another password, long enough'}).status_code, 409)
        self.assertIn('is ignored', log_of(a))

        # Sign out, and in again with the passkey
        self.assertEqual(admin.post('/admin-login/out', None, session).status_code, 204)
        self.assertFalse(admin.state(remote)['signedIn'])
        self.assertEqual(admin.get('/config', remote).status_code, 401)
        self.assertEqual(admin.sign_in(Passkey()).status_code, 403)
        reply = admin.sign_in(passkey)
        self.assertEqual(reply.status_code, 200, reply.text)
        session = session_of(reply)
        remote = dict(REMOTE, **session)
        self.assertEqual(admin.get('/config', remote).status_code, 200)

        # The reset argument forgets the passkey and every session, and the password arms again
        restart(a, PASSWORD, ['--admin-reset-passkey'])
        state = admin.state(remote)
        self.assertEqual((state['enrolled'], state['armed'], state['signedIn'], state['authorized']),
                         (False, True, False, False))
        self.assertEqual(admin.get('/config', remote).status_code, 401)
        self.assertEqual(admin.post('/admin-login/begin', {}).status_code, 409)
        self.assertIn('were forgotten', log_of(a))
        second = Passkey()
        reply = admin.enroll(second)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(admin.sign_in(passkey).status_code, 403)
        self.assertEqual(admin.sign_in(second).status_code, 200)

        # Once enrolled with it, the same password is spent
        restart(a, PASSWORD)
        state = admin.state()
        self.assertEqual((state['enrolled'], state['armed']), (True, False))

    def test_vault_vectors(self):
        # The page's half as this file computes it, against the vectors of
        # ui/test/vault-box.test.mjs and rust/node/psinode-vault/src/tests.rs
        self.assertEqual(unlock_secret(bytes([0x66]) * 32).hex(),
                         '32f8c80765f8ad5cf66a3324b1f95747ec963a95e85f4e0367e1433a0c0cb97e')
        secret = bytes([0x11]) * 32
        node = derive_key(secret, 'psibase node vault admin v1')
        sender = derive_key(bytes([0x44]) * 32, 'test sender')
        box = seal_box(point_of(node), bytes([0x77]) * 32, UNLOCK_BOX, secret, sender, bytes([0x55]) * 12)
        self.assertEqual(len(box), 125)
        self.assertEqual(box.hex(),
                         '0403b588663e16340730051fce129f4835912f6559ff97a6840902638989fd7afd30c57ccc648c38'
                         '18421a5184c70596ea6b5e9e1dbfb81aed62dd610d2223694d55555555555555555555555598fbcc'
                         '1e136dc53f9e931051669f69489924c0cbbf19eb5f0e713893108e9b0ebc45c3fc8b0e95dc9e53b0'
                         'ce08ca4770')

    @testutil.psinode_test
    def test_vault(self, cluster):
        # The passkey sign-in unlocks the node's vault (VAULT.md): made by
        # the first admin's first sign-in, locked by a restart, unlocked by
        # the next sign-in. x-admin enrols ONE passkey, so approving and
        # removing between two passkeys is tested on the service
        # (t-XAdmin-test). No development secret here: the real unlock.
        a = no_test_mode(cluster, 'a', env={VARIABLE: PASSWORD})
        admin = Admin(a)
        first = Passkey(bytes([0x51]) * 32)

        self.assertEqual(admin.get('/vault', REMOTE).status_code, 401)
        # Until the vault is unlocked the node answers x-admin's host only
        def other_host():
            # (A route anybody may ask: on a node that is not a test node
            # the socket is nobody's way to an admin's.)
            reply = a.get('/', service='x-signup')
            return (reply.status_code, reply.text.strip() if reply.status_code == 503 else '')
        self.assertEqual(other_host(), (503, GATE))
        # Enrolment by the one-time password does not make the vault
        reply = admin.enroll(first)
        self.assertEqual(reply.status_code, 200, reply.text)
        session = dict(REMOTE, **session_of(reply))
        view = admin.vault(session)
        self.assertEqual(view, {'state': 'none', 'development': False, 'admins': [], 'keys': [], 'secrets': [],
                                'thisCredential': {'id': first.id.hex(), 'status': 'unknown'},
                                'canUnlock': True, 'why': None})

        # The challenge of a sign-in carries the vault's
        begin = admin.post('/admin-login/begin', {}).json()
        self.assertEqual(sorted(begin), ['challenge', 'credentialIds', 'rpId', 'timeout', 'vault'])
        self.assertEqual(sorted(begin['vault']), ['nonce', 'publicKey'])
        self.assertEqual(len(unb64(begin['vault']['publicKey'])), 65)
        self.assertEqual(len(unb64(begin['vault']['nonce'])), 32)

        # The first admin's first sign-in makes it
        reply = admin.sign_in(first)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(reply.json(), {'signedIn': True, 'vault': 'made'})
        session = dict(REMOTE, **session_of(reply))
        mine = {'credential': first.id.hex(), 'name': 'admin', 'sealed': True}
        view = admin.vault(session)
        self.assertEqual((view['state'], view['admins'], view['thisCredential'], view['canUnlock'], view['why']),
                         ('unlocked', [mine], {'id': first.id.hex(), 'status': 'sealed'}, True, None))
        self.assertEqual(other_host(), (200, ''))

        # A restart locks it; the session is still an admin's
        restart(a)
        view = admin.vault(session)
        self.assertEqual((view['state'], view['admins'], view['keys']), ('locked', [mine], []))
        self.assertEqual(other_host(), (503, GATE))
        # A passkey that gives the page no secret signs in and unlocks nothing
        reply = admin.sign_in(Passkey.without_prf(first))
        self.assertEqual(reply.json(), {'signedIn': True, 'vault': 'no-prf'})
        self.assertEqual(admin.vault(session)['state'], 'locked')
        # A box that is none, and one with another secret: the one sentence, and a session all the same
        for box in [bytes([4]) * 125, None]:
            other = Passkey.without_prf(first)
            other.prf = bytes([0x52]) * 32
            reply = admin.sign_in(other, box)
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.json(), {'signedIn': True, 'vault': THE_ONE_SENTENCE})
            self.assertEqual(admin.get('/config', dict(REMOTE, **session_of(reply))).status_code, 200)
            self.assertEqual(admin.vault(session)['state'], 'locked')
        reply = admin.sign_in(first)
        self.assertEqual(reply.json(), {'signedIn': True, 'vault': 'unlocked'})
        session = dict(REMOTE, **session_of(reply))
        self.assertEqual(admin.vault(session)['state'], 'unlocked')

        # Approving yourself: the vault's own refusal, passed through
        body = {'credential': first.id.hex(), 'touch': admin.touch(first, session)}
        reply = admin.post('/vault/approve', body, session)
        self.assertEqual((reply.status_code, reply.json()), (403, {'error': 'that passkey unlocks the vault already'}))
        # That touch again
        reply = admin.post('/vault/approve', body, session)
        self.assertEqual((reply.status_code, reply.json()), (403, {'error': 'the sign-in took too long; try again'}))
        # The challenge of a sign-in is no touch: the vault keeps the two apart
        begin = admin.post('/admin-login/begin', {}).json()['vault']
        box = seal_box(unb64(begin['publicKey']), unb64(begin['nonce']), UNLOCK_BOX, first.secret())
        reply = admin.post('/vault/approve', {'credential': '00', 'touch': {'nonce': begin['nonce'], 'box': b64(box)}}, session)
        self.assertEqual((reply.status_code, reply.json()), (403, {'error': 'the sign-in took too long; try again'}))
        # A forged box
        touch = admin.touch(first, session)
        touch['box'] = b64(bytes([4]) * 125)
        reply = admin.post('/vault/approve', {'credential': '00', 'touch': touch}, session)
        self.assertEqual((reply.status_code, reply.json()), (403, {'error': THE_ONE_SENTENCE}))
        # The only passkey that unlocks the vault stays
        reply = admin.post('/vault/remove-admin', {'credential': first.id.hex(), 'touch': admin.touch(first, session)}, session)
        self.assertEqual((reply.status_code, reply.json()),
                         (403, {'error': 'this is the only passkey that unlocks the vault'}))
        # Not from another page, not without a session, not with a say on who is acting
        body = {'credential': '00', 'touch': admin.touch(first, session)}
        self.assertEqual(admin.post('/vault/approve', body, session, origin='https://evil.a').status_code, 401)
        self.assertEqual(admin.post('/vault/approve', body, REMOTE).status_code, 401)
        self.assertEqual(admin.post('/vault/approve', dict(body, acting='00'), session).status_code, 400)
        # The node's own socket is nobody on a node that is not a test node
        self.assertEqual(admin.post('/vault/lock').status_code, 401)
        self.assertEqual(admin.get('/vault').status_code, 401)
        self.assertEqual(admin.vault(session)['admins'], [mine])

        # Locked by an admin passkey's session, and unlocked by a sign-in
        reply = admin.post('/vault/lock', None, session)
        self.assertEqual((reply.status_code, reply.json()['state']), (200, 'locked'))
        self.assertEqual(admin.sign_in(first).json()['vault'], 'unlocked')

        # The reset argument would strand the vault: the node does not
        # start with it, says why, and has forgotten nothing
        a.shutdown()
        a.env[VARIABLE] = PASSWORD
        a.extra_args = ['--admin-reset-passkey']
        before = len(log_of(a))
        with self.assertRaises(Exception):
            a.start()
        a.shutdown(force=True)
        self.assertIn(RESET_REFUSED, ' '.join(log_of(a)[before:].split()))
        a.extra_args = []
        a.start()
        state = admin.state(session)
        self.assertEqual((state['enrolled'], state['signedIn']), (True, True))
        view = admin.vault(session)
        self.assertEqual((view['state'], view['admins'], view['development']), ('locked', [mine], False))
        self.assertEqual(admin.sign_in(first).json()['vault'], 'unlocked')
        second = first

        # Neither a secret nor a box is in the log
        log = log_of(a)
        for secret in [first.prf.hex(), first.secret().hex(), second.secret().hex()]:
            self.assertNotIn(secret, log)

    @testutil.psinode_test
    def test_vault_made_at_enrolment(self, cluster):
        # A passkey that gives its secret when it is made: the enrolment
        # itself makes and unlocks the vault (one touch), and the node
        # opens its other hosts.
        a = no_test_mode(cluster, 'a', env={VARIABLE: PASSWORD})
        admin = Admin(a)
        passkey = Passkey(bytes([0x54]) * 32)
        self.assertEqual(a.get('/peers', service='x-peers').status_code, 503)
        reply = admin.enroll(passkey, at_create=True)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'made'}))
        session = dict(REMOTE, **session_of(reply))
        view = admin.vault(session)
        self.assertEqual((view['state'], view['thisCredential']), ('unlocked', {'id': passkey.id.hex(), 'status': 'sealed'}))
        # The other hosts are served now (and this one refuses whoever has no session, the socket too)
        self.assertEqual(a.get('/peers', service='x-peers').status_code, 401)
        restart(a)
        self.assertEqual(admin.vault(session)['state'], 'locked')
        self.assertEqual(admin.sign_in(passkey).json(), {'signedIn': True, 'vault': 'unlocked'})

    @testutil.psinode_test
    def test_where_a_request_comes_from_is_no_admin(self, cluster):
        # NOTHING BUT A SESSION IS AN ADMIN ON A NODE THAT IS NOT A TEST
        # NODE: not its UNIX socket, not a connection from this machine,
        # not an address the operator once listed (PSIBASE_ADMIN_IP), not a
        # proxy's header (PSIBASE_USERNAME_FIELD), not a password sent
        # with the request. The node here is started as a person's is: no
        # --insecure-test-mode, https, a one-time password in the
        # environment. Each line names the way in whose return it catches.
        need_tls(self)
        port = free_port()
        a = cluster.make_node('a', listen=[tls_listener(port)], start=False, extra_args=TLS,
                              env={VARIABLE: PASSWORD, 'PSIBASE_ADMIN_IP': '127.0.0.0/8,::1',
                                   'PSIBASE_USERNAME_FIELD': 'X-Remote-User'})
        a.insecure_test_mode = False
        a.start()
        sock = Admin(a)
        tcp = TcpAdmin(a, port)
        basic = {'Authorization': 'Basic ' + base64.b64encode(('admin:' + PASSWORD).encode()).decode()}
        named = {'X-Remote-User': 'somebody'}
        forwarded = {'X-Forwarded-For': '127.0.0.1'}

        def nobody_is_let_in():
            # THE EXPOSURE THIS CLOSES: a program on the node's own machine,
            # over the socket or from 127.0.0.1, with no session, was an
            # admin of a node that is not a test node. Each admin route is
            # refused to both, and the state says so. (The fault: the
            # socket's or loopback's being an admin, which is a test node's
            # rule, on any other node.)
            for way in (sock, tcp):
                self.assertFalse(way.state()['authorized'])
                for path in ['/config', '/native/admin/keys', '/native/admin/status', '/native/admin/perf']:
                    self.assertEqual(way.get(path).status_code, 401, path)
            self.assertEqual(a.put('/config', service='x-admin', json={}).status_code, 401)
            self.assertEqual(tcp.request('PUT', '/config', json={}).status_code, 401)
            # the socket by itself (an admin on every node, before)
            self.assertEqual(sock.get('/config').status_code, 401)
            self.assertFalse(sock.state()['authorized'])
            # a connection from this machine, whose address is listed too
            self.assertEqual(tcp.get('/config').status_code, 401)
            self.assertEqual(tcp.get('/native/admin/status').status_code, 401)
            self.assertFalse(tcp.state()['authorized'])
            # ... forwarded for a listed address
            self.assertEqual(tcp.get('/config', forwarded).status_code, 401)
            self.assertEqual(sock.get('/config', forwarded).status_code, 401)
            # a proxy's header naming a user
            self.assertEqual(tcp.get('/config', named).status_code, 401)
            self.assertEqual(sock.get('/config', named).status_code, 401)
            # a password with the request (the one-time password, even)
            self.assertEqual(tcp.get('/config', basic).status_code, 401)
            self.assertEqual(sock.get('/config', basic).status_code, 401)

        # Nobody signed in: the vault is not made, and nothing is open
        nobody_is_let_in()

        # A passkey enrolled, the vault made and unlocked by it
        passkey = Passkey(bytes([0x61]) * 32)
        reply = tcp.enroll(passkey, at_create=True)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'made'}))
        session = session_of(reply)
        view = tcp.get('/vault', session).json()
        self.assertEqual((view['state'], view['development']), ('unlocked', False))
        # (The fault: a vault that is unlocked, by anything, taken for a
        # test node's, which would make the socket an admin again.)
        nobody_is_let_in()
        # The session is the way in, over the port and over the socket
        self.assertEqual(tcp.get('/config', session).status_code, 200)
        self.assertEqual(sock.get('/config', dict(REMOTE, **session)).status_code, 200)

        # A SERVICE'S SECRET, on the real node: set with a touch of this
        # passkey and listed by name; refused without a touch and with a
        # touch used before; the value in no answer. (The faults: a change
        # with no touch; a touch taken twice; the value said back.)
        value = 'the-secret-as-typed'
        body = {'label': 'x-signup.github', 'value': value}
        self.assertEqual(tcp.post('/vault/set-secret', body, session).status_code, 400)
        touch = tcp.touch(passkey, session)
        reply = tcp.post('/vault/set-secret', dict(body, touch=touch), session)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(reply.json()['secrets'], ['x-signup.github'])
        self.assertNotIn(value, reply.text)
        self.assertNotIn(value, tcp.get('/vault', session).text)
        reply = tcp.post('/vault/remove-secret', {'label': 'x-signup.github', 'touch': touch}, session)
        self.assertEqual(reply.status_code, 403, reply.text)
        self.assertEqual(tcp.get('/vault', session).json()['secrets'], ['x-signup.github'])
        # The producer account's key: public, the same each time, with no touch
        key = tcp.post('/vault/account-key', {'label': 'node.account.producer'}, session)
        self.assertEqual(key.status_code, 200, key.text)
        self.assertEqual(tcp.post('/vault/account-key', {'label': 'node.account.producer'}, session).json(), key.json())
        self.assertIn('node.account.producer', [k['label'] for k in tcp.get('/vault', session).json()['keys']])

        # A TEST NODE's socket is an admin by itself (the tests' and the
        # scripts' way in), and its port is not. (The faults: the socket an
        # admin nowhere; loopback an admin on a test node.)
        port_b = free_port()
        b = cluster.make_node('b', listen=[tls_listener(port_b)], extra_args=TLS,
                              env={VARIABLE: None, 'PSIBASE_ADMIN_IP': '127.0.0.0/8,::1'})
        self.assertTrue(Admin(b).state()['authorized'])
        for path in ['/config', '/native/admin/keys', '/native/admin/status', '/native/admin/perf']:
            self.assertEqual(Admin(b).get(path).status_code, 200, path)
        self.assertEqual(Admin(b).get('/config').status_code, 200)
        self.assertEqual(Admin(b).get('/config', forwarded).status_code, 401)
        self.assertEqual(TcpAdmin(b, port_b).get('/config').status_code, 401)
        self.assertEqual(TcpAdmin(b, port_b).get('/config', basic).status_code, 401)

    @testutil.psinode_test
    def test_tokens_on_a_chain(self, cluster):
        # The admin page's tokens: one for the node's other local services
        # (padm), one of the chain's for the account x-admin. Both end with
        # the session.
        (a,) = cluster.complete('a', env={VARIABLE: PASSWORD})
        a.boot(packages=['Minimal', 'Explorer'])
        admin = Admin(a)

        def local_service(service, path, token, origin=admin.origin):
            headers = dict(REMOTE)
            if token is not None:
                headers['Authorization'] = 'Bearer padm.' + token
            if origin is not None:
                headers['Origin'] = origin
            return a.get(path, service=service, headers=headers).status_code
        def peers(token, origin=admin.origin):
            return local_service('x-peers', '/peers', token, origin)
        def packages(token, origin=admin.origin):
            return local_service('x-packages', '/nothing', token, origin)
        def stats(chain_token):
            headers = dict(REMOTE)
            if chain_token is not None:
                headers['Authorization'] = 'Bearer ' + chain_token
            return a.get('/stats', service='transact', headers=headers).status_code
        def tokens(session):
            remote = dict(REMOTE, **session)
            reply = admin.post('/admin-login/token', None, remote)
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers['Cache-Control'], 'no-store')
            self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
            login = admin.post('/admin_login', None, remote)
            self.assertEqual(login.status_code, 200, login.text)
            self.assertLessEqual(login.json()['expires'], time.time() + 601)
            return (reply.json()['token'], login.json()['access_token'])

        self.assertEqual(peers(None), 401)
        self.assertEqual(packages(None), 401)
        self.assertEqual(stats(None), 401)
        self.assertEqual(admin.post('/admin-login/token', None, REMOTE).status_code, 401)

        # A caller with no admin session gets the chain token it always got
        standing = admin.post('/admin_login', None, origin=False).json()
        self.assertNotIn('expires', standing)
        self.assertEqual(stats(standing['access_token']), 200)

        passkey = Passkey()
        reply = admin.enroll(passkey)
        self.assertEqual(reply.status_code, 200, reply.text)
        session = session_of(reply)
        (token, chain_token) = tokens(session)

        self.assertEqual(peers(token), 200)
        self.assertEqual(packages(token), 404)
        self.assertEqual(stats(chain_token), 200)
        for origin in [None, 'https://evil.a', 'https://x-peers.a', 'http://x-admin.a']:
            self.assertEqual(peers(token, origin), 401, origin)
            self.assertEqual(packages(token, origin), 401, origin)
        self.assertEqual(peers('A' * 43), 401)
        # On the admin host a token is nothing
        grant = {'account': 'alice', 'admin': True}
        bearer = dict(REMOTE, Authorization='Bearer padm.' + token)
        self.assertEqual(admin.post('/admin_accounts', grant, bearer).status_code, 401)
        self.assertEqual(admin.post('/admin_accounts', grant, bearer, origin=False).status_code, 401)
        self.assertEqual(admin.get('/config', bearer).status_code, 401)

        # What a browser does first, on a service that is installed here
        # for the purpose: the preflight, then the request
        a.install_local(['XProxy'])
        ask = {'Origin': admin.origin, 'Access-Control-Request-Method': 'POST',
               'Access-Control-Request-Headers': 'authorization, content-type'}
        for (service, path) in [('x-proxy', '/set_origin_server'), ('x-packages', '/preinstall'),
                                ('x-http', '/register_server'), ('x-signup', '/config'), ('x-peers', '/connect')]:
            reply = a.request('OPTIONS', path, service=service, headers=dict(REMOTE, **ask))
            self.assertEqual(reply.status_code // 100, 2, service)
            self.assertEqual(reply.headers.get('Access-Control-Allow-Origin'), admin.origin, service)
            self.assertEqual(reply.headers.get('Access-Control-Allow-Headers'), 'Content-Type, Authorization', service)
            reply = a.request('OPTIONS', path, service=service, headers=dict(REMOTE, **dict(ask, Origin='https://evil.a')))
            self.assertNotIn('Access-Control-Allow-Origin', reply.headers, service)
        reply = a.post('/graphql', service='x-proxy', headers=dict(REMOTE, Origin=admin.origin),
                       json={'query': '{ __typename }'})
        self.assertEqual(reply.status_code, 401)
        self.assertEqual(reply.headers.get('Access-Control-Allow-Origin'), admin.origin)
        reply = a.post('/graphql', service='x-proxy', json={'query': '{ __typename }'},
                       headers=dict(REMOTE, Origin=admin.origin, Authorization='Bearer padm.' + token))
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(reply.headers.get('Access-Control-Allow-Origin'), admin.origin)

        # Signing out leaves nothing usable
        self.assertEqual(admin.post('/admin-login/out', None, session).status_code, 204)
        self.assertEqual(peers(token), 401)
        self.assertEqual(packages(token), 401)
        self.assertEqual(stats(chain_token), 401)
        self.assertEqual(stats(standing['access_token']), 200)

        # Nor does a reset: the node retires the chain tokens as it starts
        reply = admin.sign_in(passkey)
        self.assertEqual(reply.status_code, 200, reply.text)
        (token, chain_token) = tokens(session_of(reply))
        self.assertEqual(peers(token), 200)
        self.assertEqual(stats(chain_token), 200)
        # (This is a test node: its vault was unlocked by the node's test
        # option, not by a passkey, so forgetting the passkey loses nothing
        # in it and the reset is taken. A vault a passkey made refuses the
        # reset: test_vault.)
        a.shutdown()
        a.env[VARIABLE] = PASSWORD
        a.extra_args = ['--admin-reset-passkey']
        a.start()
        a.extra_args = []
        self.assertFalse(admin.state()['enrolled'])
        self.assertEqual(peers(token), 401)
        self.assertEqual(stats(chain_token), 401)
        self.assertEqual(stats(standing['access_token']), 200)

    @testutil.psinode_test
    def test_loopback_is_not_an_admin_when_a_passkey_is(self, cluster):
        # On a node administered by passkey (one is enrolled, or the
        # password's variable is in the environment) a loopback TCP
        # connection is an ordinary one. The UNIX socket stays an admin.
        # (A node with a TCP listener is always such a node: it does not
        # start otherwise. See test_start_rule.)
        need_tls(self)
        port = free_port()
        (a,) = cluster.complete('a', env={VARIABLE: PASSWORD}, listen=[tls_listener(port)], extra_args=TLS)
        a.kept_args = TLS
        tcp = TcpAdmin(a, port)
        sock = Admin(a)

        # The variable is there
        self.assertEqual(tcp.admin_routes(), [401, 401, 401, 401])
        state = tcp.state()
        self.assertEqual((state['armed'], state['authorized'], state['signedIn']), (True, False, False))
        self.assertEqual(tcp.post('/admin-login/token').status_code, 401)
        self.assertEqual(tcp.request('PUT', '/identity_gate', 'x-http', json={'required': True}).status_code, 401)
        # ... and the socket is what it was
        self.assertTrue(sock.state()['authorized'])
        self.assertEqual(sock.get('/config').status_code, 200)
        self.assertEqual(a.get('/peers', service='x-peers').status_code, 200)

        # What a script on the machine uses instead: the socket, by curl
        curl = shutil.which('curl')
        if curl is not None:
            def gate(required):
                done = subprocess.run([curl, '-sS', '-o', os.devnull, '-w', '%{http_code}', '--unix-socket', a.socketpath,
                                       '-X', 'PUT', 'http://x-http.a/identity_gate',
                                       '-H', 'Content-Type: application/json', '-d', json.dumps({'required': required})],
                                      capture_output=True, text=True, timeout=20)
                self.assertEqual(done.stdout, '200', done.stderr)
            gate(True)
            self.assertEqual(a.get('/identity_gate', service='x-http').json(), {'required': True})
            gate(False)
            self.assertEqual(a.get('/identity_gate', service='x-http').json(), {'required': False})

        # Locked out by wrong tries: no more open than before
        for i in range(5):
            self.assertEqual(tcp.post('/admin-login/enroll/begin', {'password': PASSWORD + '!'}).status_code, 403)
        self.assertFalse(tcp.state()['armed'])
        self.assertEqual(tcp.admin_routes(), [401, 401, 401, 401])

        # Enrolled over loopback: the session and its token are what make an admin there
        restart(a, PASSWORD)
        passkey = Passkey()
        reply = tcp.enroll(passkey)
        self.assertEqual(reply.status_code, 200, reply.text)
        session = session_of(reply)
        self.assertEqual(tcp.admin_routes(session), [200, 200, 401, 401])
        self.assertTrue(tcp.state(session)['authorized'])
        reply = tcp.post('/admin-login/token', None, session)
        self.assertEqual(reply.status_code, 200, reply.text)
        token = {'Authorization': 'Bearer padm.' + reply.json()['token'], 'Origin': tcp.origin}
        self.assertEqual(tcp.get('/peers', token, 'x-peers').status_code, 200)
        self.assertEqual(tcp.get('/identity_gate', token, 'x-http').status_code, 200)
        self.assertEqual(tcp.admin_routes(), [401, 401, 401, 401])

        # Enrolled, and the variable gone: still not by loopback
        restart(a, None)
        self.assertEqual(tcp.state()['enrolled'], True)
        self.assertEqual(tcp.admin_routes(), [401, 401, 401, 401])
        self.assertEqual(tcp.admin_routes(session), [200, 200, 401, 401])
        self.assertEqual(sock.get('/config').status_code, 200)

    @testutil.psinode_test
    def test_start_in_insecure_test_mode(self, cluster):
        # A test node (--insecure-test-mode: its vault says `development`)
        # starts on a TCP listener with no admin passkey and no one-time
        # password: the node refuses that option on any listener beyond
        # this machine and on any public host name. The option enrols
        # nothing and makes nobody an admin: with no passkey
        # and no password in the environment the node is not administered
        # by passkey, so the loopback rule is what it was before there
        # were passkeys (see test_loopback_is_not_an_admin_when_a_passkey_is
        # for a node that is).
        need_tls(self)
        port = free_port()
        a = cluster.make_node('a', listen=[tls_listener(port)], env={VARIABLE: None}, start=False, extra_args=TLS)
        a.start()
        state = Admin(a).state()
        # (The fault: the option taken for an enrolment, or for the password.)
        self.assertEqual((state['enrolled'], state['armed'], state['signedIn']), (False, False, False))
        self.assertNotIn('no admin passkey', log_of(a))
        vault = Admin(a).get('/vault').json()
        self.assertEqual((vault['state'], vault['development']), ('unlocked', True))
        self.assertEqual(TcpAdmin(a, port).state()['enrolled'], False)
        a.shutdown()

        # Without the option the same node, as it is now, is refused as
        # ever. (The fault: the check skipped always, or for any node that
        # has a vault.)
        before = len(log_of(a))
        a.insecure_test_mode = False
        with self.assertRaises(Exception):
            a.start()
        self.assertIsNotNone(a.child.poll())
        self.assertGreater(a.child.returncode, 0)
        text = log_of(a)[before:]
        self.assertIn('no admin passkey', text)
        self.assertIn(VARIABLE + ' is not set', text)

    @testutil.psinode_test
    def test_start_rule(self, cluster):
        # A node that listens on a TCP address starts only with a passkey
        # or with a one-time password that can enrol one. Otherwise it
        # stops with a message that says what to do.
        # (No development secret: the reset below is for a node whose
        # vault was never made.)
        need_tls(self)
        port = free_port()
        a = cluster.make_node('a', listen=[tls_listener(port)], env={VARIABLE: None},
                              start=False, extra_args=TLS)
        a.insecure_test_mode = False
        admin = Admin(a)

        def start(password, extra_args=[]):
            if hasattr(a, 'child') and a.child.poll() is None:
                a.shutdown()
            a.env[VARIABLE] = password
            a.extra_args = TLS + list(extra_args)
            a.start()
        def refused(password, extra_args=[]):
            '''Starts the node, which must stop by itself; returns what it wrote'''
            before = len(log_of(a))
            with self.assertRaises(Exception):
                start(password, extra_args)
            self.assertIsNotNone(a.child.poll())
            self.assertNotEqual(a.child.returncode, 0)
            self.assertGreater(a.child.returncode, 0)
            text = log_of(a)[before:]
            for part in ['no admin passkey', VARIABLE, 'at least 16 characters',
                         'https://x-admin.a', '--admin-reset-passkey', 'UNIX socket']:
                self.assertIn(part, text)
            if password:
                self.assertNotIn(password, text)
            return text

        self.assertIn(VARIABLE + ' is not set', refused(None))
        self.assertIn('is too short', refused('tooshort-pw-1'))
        self.assertIn('is too long', refused('x' * 257))

        # A password that can enrol: the node runs
        start(PASSWORD)
        state = admin.state()
        self.assertEqual((state['enrolled'], state['armed']), (False, True))
        passkey = Passkey()
        self.assertEqual(admin.enroll(passkey).status_code, 200)

        # Enrolled: it runs without the variable, and with the spent password
        start(None)
        self.assertTrue(admin.state()['enrolled'])
        start(PASSWORD)
        self.assertTrue(admin.state()['enrolled'])

        # The reset without a password: the passkey is forgotten, and the node stops
        text = refused(None, ['--admin-reset-passkey'])
        self.assertIn('is not set', text)
        self.assertIn('forgot the passkey', text)
        # ... and it stays forgotten: the next start needs a password, and gets to enrol
        self.assertIn('is not set', refused(None))
        start(PASSWORD)
        state = admin.state()
        self.assertEqual((state['enrolled'], state['armed']), (False, True))
        self.assertNotIn(PASSWORD, log_of(a))

        # The harness gives a node with a TCP listener a password of its own
        b = cluster.make_node('b', listen=[tls_listener(free_port())], extra_args=TLS)
        self.assertTrue(Admin(b).state()['armed'])

        # A NODE THAT IS NOT A TEST NODE, ON ITS UNIX SOCKET ALONE (behind a
        # proxy that serves https), with no passkey and no password: it does
        # not start either, and says what to do. (The fault: such a node
        # coming up with nobody able to enrol and no word of why: its socket
        # is nobody's way in.)
        d = cluster.make_node('d', env={VARIABLE: None}, start=False)
        d.insecure_test_mode = False
        with self.assertRaises(Exception):
            d.start()
        self.assertGreater(d.child.returncode, 0)
        text = log_of(d)
        for part in ['no admin passkey', VARIABLE + ' is not set', 'at least 16 characters']:
            self.assertIn(part, text)
        # With the password it starts, armed, and its page can enrol
        d.env[VARIABLE] = PASSWORD
        d.start()
        state = Admin(d).state()
        self.assertEqual((state['enrolled'], state['armed'], state['authorized']), (False, True, False))

        # A TEST node on its UNIX socket alone needs neither, and the socket is its administrator
        c = cluster.make_node('c', env={VARIABLE: None})
        state = Admin(c).state()
        self.assertEqual((state['enrolled'], state['armed'], state['authorized']), (False, False, True))
        self.assertEqual(Admin(c).get('/config').status_code, 200)

    @testutil.psinode_test
    def test_native_admin_is_only_x_admin(self, cluster):
        # /native/admin is answered at x-admin's host only: at any other
        # host's address it is not there.
        (a,) = cluster.complete(*testutil.generate_names(1))
        with a.get('/native/admin/config', service='foo') as reply:
            self.assertEqual(reply.status_code, 404)

# ===========================================================================
# AN ADMIN WHOSE WAY IN IS A SECRET KEY (gofractally/psibase#3019), on a real
# node: the four routes under /admin-login/key/.
#
# WHAT THIS BLOCK HOLDS, from here to the end of the file:
#   - the admin page's half, written with `cryptography` as the passkey's is
#     above: the sign-in key that is made from the key's 32 bytes, its public
#     key as x-admin keeps it, the admin's identifier, what a proof signs and
#     the proof (`SecretKey`, `proof_message`, `proof_holds`); the key's
#     unlock secret goes in the box a passkey's goes in (`seal_box`, above);
#   - `KeyAdmin`: the admin host as that page uses it, which keeps every
#     reply the node gave a caller that showed no session, and `told_of`:
#     what such a reply holds of what is made from a key;
#   - `TestAdminKey`: the cases.
#
# THE NUMBERS ARE THE VECTOR FILE'S, AND THIS FILE HAS NONE OF ITS OWN:
#
#     rust/node/psinode-vault/admin-key-vectors.json
#
# read from where this file is. That crate's test `admin_key_vectors` writes
# it and is the definition. The labels come from it, the nodes below are set
# up with its keys, and `test_key_vectors` holds the helpers here to every
# key and every proof in it. (The one number written here is the order of
# the P-256 group, which is the curve's.)

KEY_VECTORS = os.path.join(os.path.dirname(os.path.abspath(__file__)),
                           '..', '..', '..', 'rust', 'node', 'psinode-vault', 'admin-key-vectors.json')

# The order of the P-256 group: a sign-in key is a number that is not zero
# and is below it
P256_ORDER = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551

# The node's words, as the routes are described
NOT_THE_KEY = "This is not the secret key of this node's admin"
ADMIN_IS_KEY = "This node's admin signs in with a secret key"
ADMIN_IS_PASSKEY = "This node's admin signs in with a passkey"

KEY_ROUTES = ['/admin-login/key/enroll/begin', '/admin-login/key/enroll/finish',
              '/admin-login/key/begin', '/admin-login/key/finish']

def key_vectors():
    with open(KEY_VECTORS) as f:
        return json.load(f)

def proof_message(labels, purpose, host, challenge, box):
    '''What a proof signs: the label, the purpose ("enroll" or "sign-in"),
    the admin host and the node's challenge as the text it was sent as, each
    followed by a zero byte, then SHA-256 of the box that goes with the
    proof (of nothing, if none does)'''
    return (b''.join(part.encode() + b'\0' for part in [labels['proof'], purpose, host, challenge])
            + hashlib.sha256(box).digest())

def proof_holds(spki, message, signature):
    '''Whether `signature` (r then s, 32 bytes each) is the proof, over
    `message`, of the key whose public half is `spki`'''
    from cryptography.exceptions import InvalidSignature
    from cryptography.hazmat.primitives.hashes import SHA256
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.asymmetric.utils import encode_dss_signature
    from cryptography.hazmat.primitives.serialization import load_der_public_key
    if len(signature) != 64:
        return False
    r = int.from_bytes(signature[:32], 'big')
    s = int.from_bytes(signature[32:], 'big')
    try:
        load_der_public_key(spki).verify(encode_dss_signature(r, s), message, ec.ECDSA(SHA256()))
    except InvalidSignature:
        return False
    return True

class SecretKey:
    '''An admin's secret key as the admin page uses it: 32 bytes, and what
    is made from them. `labels`: the vector file's.'''
    def __init__(self, key, labels):
        from cryptography.hazmat.primitives.asymmetric import ec
        assert len(key) == 32
        self.key = key
        self.labels = labels
        # The sign-in key: HKDF-SHA256(key, salt empty, the label and one
        # counter byte, from 0), at the first counter that gives a number of
        # the curve
        self.private = None
        for counter in range(256):
            number = int.from_bytes(hkdf32(key, b'', labels['signIn'].encode() + bytes([counter])), 'big')
            if 0 < number < P256_ORDER:
                self.private = ec.derive_private_key(number, ec.SECP256R1())
                break
        assert self.private is not None
        # The admin's identifier: it stands where a passkey's id stands
        self.id = hashlib.sha256(self.spki()).digest()
    def secret(self):
        '''The vault's unlock secret: made from the key as from a passkey's PRF answer'''
        return hkdf32(self.key, b'', self.labels['unlock'].encode())
    def spki(self):
        '''The sign-in key's public half as x-admin keeps it: DER SubjectPublicKeyInfo'''
        from cryptography.hazmat.primitives.serialization import PublicFormat, Encoding
        return self.private.public_key().public_bytes(Encoding.DER, PublicFormat.SubjectPublicKeyInfo)
    def prove(self, purpose, host, challenge, box=b''):
        '''The proof: ECDSA P-256 with SHA-256 over `proof_message`, r then
        s, 32 bytes each; s is low or high as it comes'''
        from cryptography.hazmat.primitives.hashes import SHA256
        from cryptography.hazmat.primitives.asymmetric import ec
        from cryptography.hazmat.primitives.asymmetric.utils import decode_dss_signature
        message = proof_message(self.labels, purpose, host, challenge, box)
        (r, s) = decode_dss_signature(self.private.sign(message, ec.ECDSA(SHA256())))
        return r.to_bytes(32, 'big') + s.to_bytes(32, 'big')

def vector_keys():
    '''The vector file's keys. A node here is set up with the first; the
    second is a well-formed key that is not its admin's.'''
    vectors = key_vectors()
    return [SecretKey(bytes.fromhex(entry['key']), vectors['labels']) for entry in vectors['keys']]

class KeyAdmin(Admin):
    '''The admin host as the page of an admin who is a secret key uses it.
    `told`: every reply to a request that showed no session, with what was
    asked (`told_of` searches them).'''
    def __init__(self, node):
        super().__init__(node)
        self.told = []
    def get(self, path, headers={}):
        reply = super().get(path, headers)
        if 'Cookie' not in headers:
            self.told.append(('GET ' + path, reply))
        return reply
    def post(self, path, body=None, headers={}, origin=True):
        reply = super().post(path, body, headers, origin)
        if 'Cookie' not in headers:
            self.told.append(('POST ' + path, reply))
        return reply
    def box_for(self, key, begun):
        '''The key's unlock secret in a box to the vault's challenge of a
        `begin`, as a passkey's goes; nothing if the vault gave none'''
        vault = begun.get('vault')
        if not vault:
            return None
        return seal_box(unb64(vault['publicKey']), unb64(vault['nonce']), UNLOCK_BOX, key.secret())
    def finish_body(self, key, begun, purpose, host=None):
        '''What the page sends to a `finish` after the `begin` that
        answered `begun`: the challenge, the box, and the proof over both.
        `purpose` and `host` are what the proof is made for. The host is
        THE PAGE'S OWN (`self.host`: the name its browser has, without a
        port) unless another is given, and never the `rpId` an answer
        names: the page signs no host that a node tells it.'''
        box = self.box_for(key, begun)
        proof = key.prove(purpose, host or self.host, begun['challenge'], box or b'')
        body = {'challenge': begun['challenge'], 'signature': b64(proof)}
        if box is not None:
            body['box'] = b64(box)
        return body
    def key_begin(self):
        '''The challenge of a sign-in by key'''
        reply = self.post('/admin-login/key/begin', {})
        reply.raise_for_status()
        return reply.json()
    def enroll_key(self, key, password=PASSWORD):
        '''A set-up by key: the one-time password, then the key's public
        half with its proof and its box'''
        begin = self.post('/admin-login/key/enroll/begin', {'password': password})
        begin.raise_for_status()
        body = self.finish_body(key, begin.json(), 'enroll')
        body['publicKey'] = b64(key.spki())
        return self.post('/admin-login/key/enroll/finish', body)
    def sign_in_key(self, key, purpose='sign-in', host=None):
        '''A sign-in by key; `purpose`, `host`: what its proof is made for,
        if not a sign-in at this host'''
        return self.post('/admin-login/key/finish', self.finish_body(key, self.key_begin(), purpose, host))

class TcpKeyAdmin(KeyAdmin, TcpAdmin):
    '''The same page over loopback TCP, on the port the node listens at:
    the requests name the host WITH its port (as a browser's do), and the
    page's own host, which its proofs name, is the name without it.'''
    def __init__(self, node, port):
        TcpAdmin.__init__(self, node, port)
        self.told = []

def spellings(data):
    '''Bytes as they could be told: hex, base64url, and standard base64
    (without its padding: the padded spelling begins with this one)'''
    return {'hex': data.hex(), 'base64url': b64(data),
            'base64': base64.b64encode(data).rstrip(b'=').decode()}

def told_of(key, reply):
    '''What a reply (its body and its headers) holds of what is made from a
    secret key: the public key (whole, its point, the point's x) and the
    identifier, each as bytes, hex (in either case), base64url and standard
    base64. A list of what was found; empty: nothing.'''
    spki = key.spki()
    made = {'the public key': spki, "the public key's point": spki[-65:],
            "the public key's x": spki[-64:-32], 'the identifier': key.id}
    text = reply.text + '\n' + '\n'.join(name + ': ' + value for (name, value) in reply.headers.items())
    lower = text.lower()
    found = []
    for (name, value) in made.items():
        for (spelling, written) in spellings(value).items():
            if written in (lower if spelling == 'hex' else text):
                found.append(name + ' in ' + spelling)
        if value in reply.content:
            found.append(name + ' as bytes')
    return found

class TestAdminKey(unittest.TestCase):
    def nothing_told(self, admin, key):
        '''Nothing that is made from `key` was in any reply to a caller that showed no session'''
        self.assertGreater(len(admin.told), 0)
        for (asked, reply) in admin.told:
            self.assertEqual(told_of(key, reply), [],
                             '%s, answered %d: %s' % (asked, reply.status_code, reply.text[:300]))

    def test_key_vectors(self):
        # (No node.) The helpers above against the vector file: for every
        # key, what is made from it comes out as written; the proof that is
        # `valid` verifies, and the others do not.
        vectors = key_vectors()
        labels = vectors['labels']
        keys = [SecretKey(bytes.fromhex(entry['key']), labels) for entry in vectors['keys']]
        self.assertGreater(len(keys), 1)
        for (key, entry) in zip(keys, vectors['keys']):
            name = entry['name']
            # The unlock secret is made from the key as from a passkey's
            # answer: by this file's helper for a passkey, too
            self.assertEqual(key.secret().hex(), entry['unlockSecret'], name)
            self.assertEqual(unlock_secret(key.key), key.secret(), name)
            # The sign-in key's public half, as x-admin keeps a passkey's (91 bytes), and the identifier
            self.assertEqual(len(key.spki()), 91, name)
            self.assertEqual(key.spki().hex(), entry['publicKey'], name)
            self.assertEqual(len(key.id), 32, name)
            self.assertEqual(key.id.hex(), entry['identifier'], name)
            # ... and not what a wrong making gives: the sign-in key taken
            # from the unlock secret (which the file's value is, made here
            # the same wrong way), or the 32 bytes used as the key
            never = entry['never']
            self.assertEqual(SecretKey(key.secret(), labels).spki().hex(),
                             never['publicKeyIfMadeFromTheUnlockSecret'], name)
            self.assertNotIn(key.spki().hex(), list(never.values()), name)

        valid = [case for case in vectors['proofs'] if case['valid']]
        others = [case for case in vectors['proofs'] if not case['valid']]
        self.assertGreater(len(valid), 0)
        self.assertGreater(len(others), 0)
        for case in vectors['proofs']:
            key = SecretKey(bytes.fromhex(case['key']), labels)
            message = proof_message(labels, case['purpose'], case['host'], case['challenge'],
                                    bytes.fromhex(case['box']))
            self.assertEqual(message.hex(), case['message'], case['name'])
            self.assertEqual(proof_holds(key.spki(), message, bytes.fromhex(case['signature'])),
                             case['valid'], case['name'])
        # A proof made here: 64 bytes, good for what it was made for and for
        # nothing else in the file, and not another key's
        for case in valid:
            key = SecretKey(bytes.fromhex(case['key']), labels)
            proof = key.prove(case['purpose'], case['host'], case['challenge'], bytes.fromhex(case['box']))
            self.assertEqual(len(proof), 64)
            self.assertTrue(proof_holds(key.spki(), bytes.fromhex(case['message']), proof))
            for other in others:
                self.assertFalse(proof_holds(key.spki(), bytes.fromhex(other['message']), proof), other['name'])
            stranger = [k for k in keys if k.key != key.key][0]
            self.assertFalse(proof_holds(stranger.spki(), bytes.fromhex(case['message']), proof))
            self.assertFalse(proof_holds(key.spki(), bytes.fromhex(case['message']), proof[:63]))

    @testutil.psinode_test
    def test_key_set_up(self, cluster):
        # SET-UP BY KEY, BEHIND THE ONE-TIME PASSWORD, on a node that is not
        # a test node: the password that arms a passkey's enrolment arms
        # this, its wrong tries are counted once for both, and it is spent
        # by the set-up.
        a = no_test_mode(cluster, 'a', env={VARIABLE: PASSWORD})
        admin = KeyAdmin(a)
        (key, other) = vector_keys()[:2]
        begin_key = '/admin-login/key/enroll/begin'
        finish_key = '/admin-login/key/enroll/finish'
        begin_passkey = '/admin-login/enroll/begin'
        right = {'password': PASSWORD}

        state = admin.state()
        self.assertEqual((state['enrolled'], state['armed'], state['keyAdmin'], state['signedIn'], state['authorized']),
                         (False, True, False, False, False))
        # Only the admin host's own pages may post, as to the passkey's routes
        for path in KEY_ROUTES:
            self.assertEqual(admin.post(path, right, origin=False).status_code, 403, path)
            self.assertEqual(admin.post(path, right, origin='https://evil.a').status_code, 403, path)
        # No admin yet: there is nothing to sign in to
        self.assertEqual(admin.post('/admin-login/key/begin', {}).status_code, 409)

        # A WRONG PASSWORD is refused in the passkey's words and counted in
        # the passkey's count: FIVE WRONG TRIES IN ALL close both ways until
        # the node starts again, not five for each. Three here and two
        # there: neither route had five of its own. (The fault: a count of
        # its own for the key's route, which gives a guesser ten tries.)
        wrong = {'password': PASSWORD + '!'}
        for path in [begin_key, begin_passkey, begin_key, begin_passkey, begin_key]:
            self.assertTrue(admin.state()['armed'], path)
            reply = admin.post(path, wrong)
            self.assertEqual((reply.status_code, reply.json()), (403, {'error': 'Wrong password'}), path)
        self.assertFalse(admin.state()['armed'])
        for path in [begin_key, begin_passkey]:
            self.assertEqual(admin.post(path, right).status_code, 409, path)
        # Until the node starts again
        restart(a)
        self.assertTrue(admin.state()['armed'])

        # THE RIGHT PASSWORD: a challenge, the admin host and the vault's
        # challenge, and nothing else; and the password is not spent by it
        reply = admin.post(begin_key, right)
        self.assertEqual(reply.status_code, 200, reply.text)
        begun = reply.json()
        self.assertEqual(sorted(begun), ['challenge', 'rpId', 'vault'])
        self.assertEqual(begun['rpId'], admin.host)
        self.assertEqual(sorted(begun['vault']), ['nonce', 'publicKey'])
        self.assertEqual((len(unb64(begun['vault']['publicKey'])), len(unb64(begun['vault']['nonce']))), (65, 32))
        self.assertNotIn('Set-Cookie', reply.headers)
        self.assertTrue(admin.state()['armed'])

        def set_up(begun, signer, purpose='enroll', host=None):
            '''A set-up of `key` whose proof is `signer`'s, made for `purpose` at `host`'''
            body = admin.finish_body(signer, begun, purpose, host)
            body['publicKey'] = b64(key.spki())
            return admin.post(finish_key, body)
        def nothing_was_set_up(reply, why):
            self.assertEqual(reply.status_code, 400, why + ': ' + reply.text)
            self.assertNotIn('Set-Cookie', reply.headers, why)
            state = admin.state()
            self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed']), (False, False, True), why)
        # A PROOF THAT IS NOT THIS KEY'S, FOR THIS SET-UP, AT THIS HOST sets
        # nothing up and spends nothing: one made for a sign-in ...
        nothing_was_set_up(set_up(begun, key, purpose='sign-in'), 'a proof made for a sign-in')
        # ... (whose challenge was used up by it: the right proof comes too late)
        nothing_was_set_up(set_up(begun, key), 'a challenge that was used')
        # ... one made for another host, and one that another key made
        begun = admin.post(begin_key, right).json()
        nothing_was_set_up(set_up(begun, key, host='x-admin.b'), 'a proof made for another host')
        begun = admin.post(begin_key, right).json()
        nothing_was_set_up(set_up(begun, other), "another key's proof")

        # SET UP: the visitor is signed in, the state says that the admin is
        # a key, and the node's vault is made by the key's unlock secret as
        # by a passkey's
        spare = admin.post(begin_key, right).json()
        reply = admin.enroll_key(key)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(reply.json(), {'signedIn': True, 'vault': 'made'})
        session = dict(REMOTE, **session_of(reply))
        state = admin.state(session)
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed'], state['signedIn'], state['authorized']),
                         (True, True, False, True, True))
        # (To anybody: that the admin is a key, and no more of it.)
        state = admin.state(REMOTE)
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed'], state['signedIn'], state['authorized']),
                         (True, True, False, False, False))
        # The session is an admin's
        for path in ['/config', '/admin_accounts', '/native/admin/status']:
            self.assertEqual(admin.get(path, session).status_code, 200, path)
            self.assertEqual(admin.get(path, REMOTE).status_code, 401, path)
        # The vault knows the admin by the key's identifier, where a passkey's id stands
        view = admin.vault(session)
        self.assertEqual((view['state'], view['development'], view['thisCredential'], view['canUnlock']),
                         ('unlocked', False, {'id': key.id.hex(), 'status': 'sealed'}, True))

        # THE PASSWORD IS SPENT: a second set-up is refused, with the
        # password again and with a challenge that was given before the
        # first set-up was done; and the admin is the key it was
        self.assertEqual(admin.post(begin_key, right).status_code, 409)
        body = admin.finish_body(other, spare, 'enroll')
        body['publicKey'] = b64(other.spki())
        reply = admin.post(finish_key, body)
        self.assertEqual(reply.status_code, 409, reply.text)
        self.assertNotIn('Set-Cookie', reply.headers)
        self.assertEqual(admin.sign_in_key(other).status_code, 403)
        # ... and after a restart with the same password
        restart(a)
        state = admin.state()
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed']), (True, True, False))
        self.assertEqual(admin.post(begin_key, right).status_code, 409)
        self.assertEqual(admin.post(begin_passkey, right).status_code, 409)
        # The restart locked the vault the key made, and the key unlocks it
        reply = admin.sign_in_key(key)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'unlocked'}))

        # Neither the password nor the key nor its unlock secret is in the log
        log = log_of(a)
        for secret in [PASSWORD, key.key.hex(), key.secret().hex()]:
            self.assertNotIn(secret, log)
        self.nothing_told(admin, key)

    @testutil.psinode_test
    def test_key_sign_in(self, cluster):
        # SIGN-IN BY KEY: the right proof gives a session; anything else is
        # refused, and a proof serves for one challenge of this node, for a
        # sign-in, with the one box it came with.
        a = no_test_mode(cluster, 'a', env={VARIABLE: PASSWORD})
        admin = KeyAdmin(a)
        (key, other) = vector_keys()[:2]
        finish = '/admin-login/key/finish'
        reply = admin.enroll_key(key)
        self.assertEqual(reply.status_code, 200, reply.text)
        first = dict(REMOTE, **session_of(reply))

        # `begin`: the challenge, the admin host and the vault's challenge.
        # Nothing that is made from the key: the page makes its own.
        reply = admin.post('/admin-login/key/begin', {})
        self.assertEqual(reply.status_code, 200, reply.text)
        begun = reply.json()
        self.assertEqual(sorted(begun), ['challenge', 'rpId', 'vault'])
        self.assertEqual(begun['rpId'], admin.host)
        self.assertEqual(sorted(begun['vault']), ['nonce', 'publicKey'])
        self.assertNotIn('Set-Cookie', reply.headers)

        # The admin's key: a session, and the vault's word with it
        reply = admin.post(finish, admin.finish_body(key, begun, 'sign-in'))
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'unlocked'}))
        session = dict(REMOTE, **session_of(reply))
        state = admin.state(session)
        self.assertEqual((state['signedIn'], state['authorized'], state['keyAdmin']), (True, True, True))
        self.assertEqual(admin.get('/config', session).status_code, 200)

        def refused(reply, why, words=NOT_THE_KEY):
            '''403 in the node's words (`words`; None: whatever it says), and no session'''
            self.assertEqual(reply.status_code, 403, why + ': ' + reply.text)
            if words is not None:
                self.assertEqual(reply.json(), {'error': words}, why)
            self.assertNotIn('Set-Cookie', reply.headers, why)

        # A KEY THAT IS NOT THE ADMIN'S, well-formed and with a proof of
        # its own: the node's words, and no session
        refused(admin.sign_in_key(other), "a key that is not the admin's")

        # A CHALLENGE IS GOOD ONCE: the request that signed in, sent again ...
        body = admin.finish_body(key, admin.key_begin(), 'sign-in')
        self.assertEqual(admin.post(finish, body).status_code, 200)
        refused(admin.post(finish, body), 'a challenge used twice', None)
        # ... and a challenge that a refused try used is not good for the right proof
        begun = admin.key_begin()
        refused(admin.post(finish, admin.finish_body(other, begun, 'sign-in')), "another key's proof")
        refused(admin.post(finish, admin.finish_body(key, begun, 'sign-in')), 'a challenge that a refused try used', None)

        # THE ADMIN'S OWN SIGNATURE, MADE FOR SOMETHING ELSE, is not a
        # sign-in here: for another host, and for the purpose "enroll"
        refused(admin.sign_in_key(key, host='x-admin.b'), 'a proof made for another host')
        refused(admin.sign_in_key(key, purpose='enroll'), 'a proof made for a set-up')
        # ... nor with another box than the one it was made over (the same
        # secret sealed again), nor with the box left out
        begun = admin.key_begin()
        body = admin.finish_body(key, begun, 'sign-in')
        body['box'] = b64(admin.box_for(key, begun))
        refused(admin.post(finish, body), 'a proof made over another box')
        body = admin.finish_body(key, admin.key_begin(), 'sign-in')
        del body['box']
        refused(admin.post(finish, body), 'a proof made over a box that was not sent')

        # None of that locked anybody out or ended a session
        self.assertEqual(admin.get('/config', first).status_code, 200)
        self.assertEqual(admin.get('/config', session).status_code, 200)
        self.assertEqual(admin.vault(session)['state'], 'unlocked')

        # A restart locks the vault. A key that is not the admin's leaves
        # it locked; the admin's unlocks it.
        restart(a)
        self.assertEqual(admin.vault(session)['state'], 'locked')
        refused(admin.sign_in_key(other), "a key that is not the admin's, on a locked node")
        self.assertEqual(admin.vault(session)['state'], 'locked')
        reply = admin.sign_in_key(key)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'unlocked'}))
        self.assertEqual(admin.vault(session)['state'], 'unlocked')

        # Sign out, and in again with the key
        session = dict(REMOTE, **session_of(reply))
        self.assertEqual(admin.post('/admin-login/out', None, session).status_code, 204)
        self.assertFalse(admin.state(session)['signedIn'])
        self.assertEqual(admin.get('/config', session).status_code, 401)
        reply = admin.sign_in_key(key)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(admin.get('/config', dict(REMOTE, **session_of(reply))).status_code, 200)

        log = log_of(a)
        for secret in [key.key.hex(), key.secret().hex()]:
            self.assertNotIn(secret, log)
        self.nothing_told(admin, key)

    @testutil.psinode_test
    def test_nothing_of_the_key_is_told(self, cluster):
        # NOTHING THAT IS MADE FROM THE KEY IS TOLD TO A CALLER WITHOUT A
        # SESSION: not the public key and not the identifier that is its
        # hash. A person may set up a key of their own that can be guessed,
        # and either value would let a guess be tested without the node.
        # Every reply here to a caller that shows no session is searched
        # for both, in each spelling (`told_of`); the other cases end with
        # the same search of their own replies, refusals included.
        a = no_test_mode(cluster, 'a', env={VARIABLE: PASSWORD})
        admin = KeyAdmin(a)
        (key, other) = vector_keys()[:2]
        reply = admin.enroll_key(key)
        self.assertEqual(reply.status_code, 200, reply.text)
        session = dict(REMOTE, **session_of(reply))

        # What anybody may ask, asked over the node's socket and as a remote visitor
        for headers in [{}, REMOTE]:
            state = admin.state(headers)
            self.assertEqual((state['enrolled'], state['keyAdmin'], state['signedIn'], state['authorized']),
                             (True, True, False, False))
            reply = admin.post('/admin-login/key/begin', {}, headers)
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(sorted(reply.json()), ['challenge', 'rpId', 'vault'])
            # (A passkey's `begin` names the admin's identifier: on this
            # node it is refused before it says anything.)
            self.assertEqual(admin.post('/admin-login/begin', {}, headers).status_code, 409)
            self.assertEqual(admin.get('/vault', headers).status_code, 401)
            self.assertEqual(admin.get('/config', headers).status_code, 401)
            self.assertEqual(admin.post('/admin-login/token', None, headers).status_code, 401)
            for path in ['/admin-login/enroll/begin', '/admin-login/key/enroll/begin']:
                self.assertEqual(admin.post(path, {'password': PASSWORD}, headers).status_code, 409, path)
            self.assertEqual(admin.get('/', headers).status_code, 200)
        # The refusals of a sign-in, and a sign-in itself
        self.assertEqual(admin.sign_in_key(other).status_code, 403)
        self.assertEqual(admin.sign_in_key(key, purpose='enroll').status_code, 403)
        body = admin.finish_body(key, admin.key_begin(), 'sign-in')
        self.assertEqual(admin.post('/admin-login/key/finish', body).status_code, 200)
        self.assertEqual(admin.post('/admin-login/key/finish', body).status_code, 403)

        # THE SEARCH FINDS WHAT IT LOOKS FOR: the key's own session is told
        # its identifier (the vault lists its admins by it) ...
        own = admin.get('/vault', session)
        self.assertEqual(own.status_code, 200, own.text)
        self.assertIn('the identifier in hex', told_of(key, own))
        # ... and nobody without it was told anything
        self.nothing_told(admin, key)

    @testutil.psinode_test
    def test_one_admin_of_one_kind(self, cluster):
        # A NODE HAS ONE ADMIN, OF ONE KIND: where the admin is a key the
        # passkey's routes refuse, and where it is a passkey the key's do,
        # each in words that say which it is.
        a = no_test_mode(cluster, 'a', env={VARIABLE: PASSWORD})
        admin = KeyAdmin(a)
        (key, other) = vector_keys()[:2]
        self.assertEqual(admin.enroll_key(key).status_code, 200)
        passkey = Passkey()
        challenge = b64(os.urandom(32))
        client = admin.client_data('webauthn.get', challenge)
        auth = admin.auth_data(0x05)
        assertion = {'challenge': challenge, 'credentialId': b64(passkey.id), 'clientDataJSON': b64(client),
                     'authenticatorData': b64(auth), 'signature': b64(passkey.sign(auth, client))}
        for (path, body) in [('/admin-login/begin', {}), ('/admin-login/finish', assertion)]:
            reply = admin.post(path, body)
            self.assertEqual((reply.status_code, reply.json()), (409, {'error': ADMIN_IS_KEY}), path)
            self.assertNotIn('Set-Cookie', reply.headers, path)
        # Nor is a passkey enrolled beside the key (the password is spent, and the admin is set up)
        self.assertEqual(admin.post('/admin-login/enroll/begin', {'password': PASSWORD}).status_code, 409)
        enrolment = {'challenge': challenge, 'credentialId': b64(passkey.id),
                     'clientDataJSON': b64(admin.client_data('webauthn.create', challenge)),
                     'authenticatorData': b64(admin.auth_data(0x45)),
                     'publicKey': b64(passkey.spki()), 'algorithm': -7}
        reply = admin.post('/admin-login/enroll/finish', enrolment)
        self.assertIn(reply.status_code, (400, 409), reply.text)
        self.assertNotIn('Set-Cookie', reply.headers)
        # The admin is the key it was
        state = admin.state()
        self.assertEqual((state['enrolled'], state['keyAdmin']), (True, True))
        self.assertEqual(admin.sign_in_key(key).status_code, 200)
        self.nothing_told(admin, key)

        # A node whose admin is a passkey
        b = no_test_mode(cluster, 'b', env={VARIABLE: PASSWORD})
        other_admin = KeyAdmin(b)
        self.assertEqual(other_admin.enroll(passkey).status_code, 200)
        state = other_admin.state()
        self.assertEqual((state['enrolled'], state['keyAdmin']), (True, False))
        challenge = b64(os.urandom(32))
        proof = {'challenge': challenge, 'signature': b64(key.prove('sign-in', other_admin.host, challenge))}
        set_up = {'challenge': challenge, 'publicKey': b64(key.spki()),
                  'signature': b64(key.prove('enroll', other_admin.host, challenge))}
        for (path, body) in [('/admin-login/key/enroll/begin', {'password': PASSWORD}),
                             ('/admin-login/key/enroll/finish', set_up),
                             ('/admin-login/key/begin', {}),
                             ('/admin-login/key/finish', proof)]:
            reply = other_admin.post(path, body)
            self.assertEqual((reply.status_code, reply.json()), (409, {'error': ADMIN_IS_PASSKEY}), path)
            self.assertNotIn('Set-Cookie', reply.headers, path)
        # The admin is the passkey it was
        state = other_admin.state()
        self.assertEqual((state['enrolled'], state['keyAdmin']), (True, False))
        self.assertEqual(other_admin.sign_in(passkey).status_code, 200)

    # A TEST NODE, AND THE START RULE. A test node has no way in of its own:
    # the key serves it as it serves any other node.
    #
    # The first case: a browser signs in to a TEST node without a passkey
    # prompt. A test node that is armed with the one-time password is set up
    # and signed in to by key like any other node, and no passkey route is
    # asked anything.
    #
    # The second: a way in without a passkey does not let a node that is NOT
    # a test node start without the means to set its admin up. With no admin
    # and no one-time password that can set one up (none, or one too short)
    # it still does not start; a key, like a passkey, is set up only behind
    # that password, and once it is, the node starts without it.

    @testutil.psinode_test
    def test_key_on_a_test_node(self, cluster):
        (a,) = cluster.complete('a', env={VARIABLE: PASSWORD})
        admin = KeyAdmin(a)
        (key, other) = vector_keys()[:2]
        state = admin.state()
        self.assertEqual((state['enrolled'], state['armed'], state['keyAdmin']), (False, True, False))
        # (It is a test node: its vault was unlocked by the node's test option.)
        view = admin.vault()
        self.assertEqual((view['state'], view['development']), ('unlocked', True))
        # A browser that is not on the node's socket is nobody yet
        routes = ['/config', '/admin_accounts', '/native/admin/status']
        self.assertFalse(admin.state(REMOTE)['authorized'])
        for path in routes:
            self.assertEqual(admin.get(path, REMOTE).status_code, 401, path)
        # A test node has no password of its own: the route that took one is gone
        reply = admin.post('/admin-login/dev-password', {'password': PASSWORD})
        self.assertEqual((reply.status_code, reply.json()), (404, {'error': 'No such route'}))
        self.assertNotIn('Set-Cookie', reply.headers)

        # Set up by key: the one-time password and the key. No passkey's
        # route is asked anything, here or below.
        reply = admin.enroll_key(key)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(reply.json()['signedIn'], True)
        session = dict(REMOTE, **session_of(reply))
        state = admin.state(session)
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed'], state['signedIn'], state['authorized']),
                         (True, True, False, True, True))
        for path in routes:
            self.assertEqual(admin.get(path, session).status_code, 200, path)
            self.assertEqual(admin.get(path, REMOTE).status_code, 401, path)
        # A change, from the admin page with the session
        grant = {'account': 'alice', 'admin': True}
        self.assertEqual(admin.post('/admin_accounts', grant, REMOTE).status_code, 401)
        self.assertEqual(admin.post('/admin_accounts', grant, session).status_code, 200)
        self.assertEqual(admin.get('/admin_accounts', session).json(), ['alice'])
        self.assertEqual(admin.post('/admin_accounts', {'account': 'alice', 'admin': False}, session).status_code, 200)

        # Out, and in again with the key (and not with another)
        self.assertEqual(admin.post('/admin-login/out', None, session).status_code, 204)
        self.assertFalse(admin.state(session)['signedIn'])
        self.assertEqual(admin.get('/config', session).status_code, 401)
        reply = admin.sign_in_key(other)
        self.assertEqual((reply.status_code, reply.json()), (403, {'error': NOT_THE_KEY}))
        reply = admin.sign_in_key(key)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(reply.json()['signedIn'], True)
        session = dict(REMOTE, **session_of(reply))
        for path in routes:
            self.assertEqual(admin.get(path, session).status_code, 200, path)
        # The key's own session is told its identifier; the node's socket,
        # which is a test node's administrator and reads the same state, is not
        view = admin.vault(session)
        self.assertEqual((view['development'], view['thisCredential']['id']), (True, key.id.hex()))
        reply = admin.get('/vault')
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(told_of(key, reply), [])

        # A CHANGE TO THE TEST NODE'S VAULT, FROM THE KEY'S SESSION. The vault
        # says `development` and asks for no touch; the key that was set up
        # here waits in it and unlocks nothing, so a touch of it would be
        # none the vault takes. The admin page sends none on such a node,
        # and the node asks for none: one secret is set, read back and
        # taken away. (The fault: a touch asked of a session on a test
        # node, 400, so that the admin who signed in can change nothing.)
        self.assertEqual((view['state'], view['thisCredential']['status']), ('unlocked', 'waiting'))
        self.assertEqual(view['secrets'], [])
        change = {'label': 'x-signup.github', 'value': 'typed-by-the-admin'}
        reply = admin.post('/vault/set-secret', change, session)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertNotIn('typed-by-the-admin', reply.text)
        self.assertEqual(reply.json()['secrets'], ['x-signup.github'])
        self.assertEqual(admin.vault(session)['secrets'], ['x-signup.github'])
        # (the node's one vault: its socket reads the same)
        self.assertEqual(admin.vault()['secrets'], ['x-signup.github'])
        # Only an admin: not a browser with no session, nor the session's
        # cookie on a request that is not the admin page's own
        gone = {'label': 'x-signup.github'}
        self.assertEqual(admin.post('/vault/remove-secret', gone, REMOTE).status_code, 401)
        self.assertIn(admin.post('/vault/remove-secret', gone, session, origin='https://evil.example').status_code,
                      (401, 403))
        self.assertEqual(admin.vault(session)['secrets'], ['x-signup.github'])
        # A touch on a node that asks for none is no request of the page's
        touched = dict(gone, touch={'nonce': 'AA', 'box': 'AA'})
        self.assertEqual(admin.post('/vault/remove-secret', touched, session).status_code, 400)
        reply = admin.post('/vault/remove-secret', gone, session)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(admin.vault(session)['secrets'], [])

        # The admin is kept: the node starts without the password, and the key signs in
        restart(a, None)
        state = admin.state()
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed']), (True, True, False))
        reply = admin.sign_in_key(key)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(admin.get('/config', dict(REMOTE, **session_of(reply))).status_code, 200)
        self.nothing_told(admin, key)

    @testutil.psinode_test
    def test_key_on_a_port(self, cluster):
        # A NODE SERVED ON A PORT THAT IS NOT 80 OR 443, not a test node. A
        # browser's requests name the host with the port; the page's own
        # host (location.hostname) is the name without it, and that is what
        # a proof names. The node checks a proof against the host a request
        # came to, without its port, so the key is set up and signs in
        # there. (The fault this catches: the node or the page counting the
        # port into the host of a proof, which no case on the UNIX socket,
        # where there is no port, would show.)
        need_tls(self)
        port = free_port()
        self.assertNotIn(port, (80, 443))
        a = cluster.make_node('a', listen=[tls_listener(port)], start=False, extra_args=TLS,
                              env={VARIABLE: PASSWORD})
        a.insecure_test_mode = False
        a.start()
        admin = TcpKeyAdmin(a, port)
        (key, other) = vector_keys()[:2]
        with_port = '%s:%d' % (admin.host, port)
        self.assertEqual(admin.host, 'x-admin.psibase.localhost')
        self.assertEqual(admin.origin, 'https://' + with_port)

        # Set-up: the answer names the admin host as the page has it (no
        # port), and the proof over that host is taken
        reply = admin.post('/admin-login/key/enroll/begin', {'password': PASSWORD})
        self.assertEqual(reply.status_code, 200, reply.text)
        begun = reply.json()
        self.assertEqual(begun['rpId'], admin.host)
        body = admin.finish_body(key, begun, 'enroll')
        body['publicKey'] = b64(key.spki())
        reply = admin.post('/admin-login/key/enroll/finish', body)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'made'}), reply.text)
        session = session_of(reply)
        state = admin.state(session)
        self.assertEqual((state['signedIn'], state['authorized'], state['keyAdmin']), (True, True, True))
        self.assertEqual(admin.get('/config', session).status_code, 200)
        self.assertEqual(admin.get('/config').status_code, 401)
        self.assertEqual(admin.post('/admin-login/out', None, session).status_code, 204)

        # Sign-in, the same
        begun = admin.key_begin()
        self.assertEqual(begun['rpId'], admin.host)
        reply = admin.post('/admin-login/key/finish', admin.finish_body(key, begun, 'sign-in'))
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'unlocked'}), reply.text)
        self.assertEqual(admin.get('/config', session_of(reply)).status_code, 200)

        # A proof that names the host WITH the port is not one for this
        # node (no page makes one: its own host has no port), nor is another
        # key's; neither gives a session
        for (who, host) in [(key, with_port), (other, None)]:
            reply = admin.sign_in_key(who, host=host)
            self.assertEqual((reply.status_code, reply.json()), (403, {'error': NOT_THE_KEY}), host)
            self.assertNotIn('Set-Cookie', reply.headers)
        self.nothing_told(admin, key)

    @testutil.psinode_test
    def test_key_reset_option(self, cluster):
        # THE RESET OPTION ON A NODE WHOSE ADMIN IS A SECRET KEY.
        # --admin-reset-passkey forgets the node's admin, whatever it signs
        # in with, and every session; and it is refused where that would
        # leave a vault that nothing opens.

        # ON A TEST NODE, whose vault was opened by the node's test option
        # and loses nothing: the key and its session are forgotten, and
        # the same one-time password arms again.
        (a,) = cluster.complete('a', env={VARIABLE: PASSWORD})
        admin = KeyAdmin(a)
        (key, other) = vector_keys()[:2]
        reply = admin.enroll_key(key)
        self.assertEqual(reply.status_code, 200, reply.text)
        session = dict(REMOTE, **session_of(reply))
        state = admin.state(session)
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['signedIn']), (True, True, True))
        before = len(log_of(a))
        restart(a, PASSWORD, ['--admin-reset-passkey'])
        state = admin.state(session)
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed'], state['signedIn'], state['authorized']),
                         (False, False, True, False, False))
        self.assertEqual(admin.get('/config', session).status_code, 401)
        # Nobody signs in by key: the node has no admin
        reply = admin.post('/admin-login/key/begin', {})
        self.assertEqual((reply.status_code, reply.json()), (409, {'error': 'This node has no admin yet'}))
        # WHAT THE START SAYS. (Its sentence names a passkey whatever the
        # admin was: the option's name does too.)
        said = ' '.join(log_of(a)[before:].split())
        self.assertIn('The admin passkey and every admin session were forgotten (--admin-reset-passkey).', said)
        self.assertNotIn(PASSWORD, said)
        # Another key is set up behind the same password, and the first signs nobody in
        reply = admin.enroll_key(other)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(admin.sign_in_key(key).status_code, 403)
        self.assertEqual(admin.sign_in_key(other).status_code, 200)

        # ON A NODE THAT IS NOT A TEST NODE, whose vault the key made: the
        # node does not start with the option, says why, and forgets nothing.
        b = no_test_mode(cluster, 'b', env={VARIABLE: PASSWORD})
        admin = KeyAdmin(b)
        reply = admin.enroll_key(key)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'made'}))
        session = dict(REMOTE, **session_of(reply))
        b.shutdown()
        b.env[VARIABLE] = PASSWORD
        b.extra_args = ['--admin-reset-passkey']
        before = len(log_of(b))
        with self.assertRaises(Exception):
            b.start()
        b.shutdown(force=True)
        # (The words are the passkey's on a node whose admin is a key too.)
        self.assertIn(RESET_REFUSED, ' '.join(log_of(b)[before:].split()))
        b.extra_args = []
        b.start()
        state = admin.state(session)
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['signedIn']), (True, True, True))
        reply = admin.sign_in_key(key)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'unlocked'}))
        self.assertEqual(admin.sign_in_key(other).status_code, 403)

    @testutil.psinode_test
    def test_key_start_rule(self, cluster):
        # A node that is not a test node, on its UNIX socket alone (behind a
        # proxy that serves https), as in test_start_rule.
        a = cluster.make_node('a', env={VARIABLE: None}, start=False)
        a.insecure_test_mode = False
        admin = KeyAdmin(a)
        (key, other) = vector_keys()[:2]

        def start(password):
            if hasattr(a, 'child') and a.child.poll() is None:
                a.shutdown()
            a.env[VARIABLE] = password
            a.start()
        def refused(password):
            '''Starts the node, which must stop by itself; returns what it wrote'''
            before = len(log_of(a))
            with self.assertRaises(Exception):
                start(password)
            self.assertIsNotNone(a.child.poll())
            self.assertGreater(a.child.returncode, 0)
            text = log_of(a)[before:]
            if password:
                self.assertNotIn(password, text)
            return text

        # No admin, and nothing that can set one up: it does not start, and says why
        self.assertIn(VARIABLE + ' is not set', refused(None))
        self.assertIn('is too short', refused('tooshort-pw-1'))

        # With the one-time password it starts, armed, and is set up by key
        start(PASSWORD)
        state = admin.state()
        self.assertEqual((state['enrolled'], state['armed'], state['keyAdmin'], state['authorized']),
                         (False, True, False, False))
        reply = admin.enroll_key(key)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'made'}))

        # An admin who is a key is an admin: the node starts without the
        # variable, and with the spent password, which sets nothing up
        start(None)
        state = admin.state()
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed']), (True, True, False))
        reply = admin.sign_in_key(key)
        self.assertEqual((reply.status_code, reply.json()), (200, {'signedIn': True, 'vault': 'unlocked'}))
        start(PASSWORD)
        state = admin.state()
        self.assertEqual((state['enrolled'], state['keyAdmin'], state['armed']), (True, True, False))
        self.assertEqual(admin.post('/admin-login/key/enroll/begin', {'password': PASSWORD}).status_code, 409)
        self.assertEqual(admin.sign_in_key(other).status_code, 403)
        self.assertNotIn(PASSWORD, log_of(a))
        self.nothing_told(admin, key)

if __name__ == '__main__':
    testutil.main()

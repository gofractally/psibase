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

class Passkey:
    '''A P-256 key that answers as an authenticator would'''
    def __init__(self):
        from cryptography.hazmat.primitives.asymmetric import ec
        self.private = ec.generate_private_key(ec.SECP256R1())
        self.id = b'python-passkey'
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
    def enroll(self, passkey, password=PASSWORD):
        begin = self.post('/admin-login/enroll/begin', {'password': password})
        begin.raise_for_status()
        challenge = begin.json()['challenge']
        return self.post('/admin-login/enroll/finish', {
            'challenge': challenge,
            'credentialId': b64(passkey.id),
            'clientDataJSON': b64(self.client_data('webauthn.create', challenge)),
            'authenticatorData': b64(self.auth_data(0x45)),
            'publicKey': b64(passkey.spki()),
            'algorithm': -7})
    def sign_in(self, passkey):
        begin = self.post('/admin-login/begin', {})
        begin.raise_for_status()
        challenge = begin.json()['challenge']
        client = self.client_data('webauthn.get', challenge)
        auth = self.auth_data(0x05)
        return self.post('/admin-login/finish', {
            'challenge': challenge,
            'credentialId': b64(passkey.id),
            'clientDataJSON': b64(client),
            'authenticatorData': b64(auth),
            'signature': b64(passkey.sign(auth, client))})

class TcpAdmin(Admin):
    '''The same over loopback TCP, with no forwarding header: a browser or
    a script on the node's own machine, over the node's https listener (a
    node serves nothing over plain HTTP on a port).'''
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

# A node serves nothing over plain HTTP on a port (rust/node/psinode/VAULT.md,
# section 8a): a test node with a TCP listener listens with https, with the
# development CA's certificate for psibase.localhost (PSIBASE_CA names the
# CA's directory; ~/.psibase-dev-ca if it is not set). The tests here are of
# x-admin, not of TLS: the client does not check the certificate.
DEV_CA = os.environ.get('PSIBASE_CA') or os.path.expanduser('~/.psibase-dev-ca')
TLS = ['--tls-cert', os.path.join(DEV_CA, 'psibase.localhost.pem'),
       '--tls-key', os.path.join(DEV_CA, 'psibase.localhost.key')]

def need_tls(test):
    if not all(os.path.exists(path) for path in TLS[1::2]):
        test.skipTest('no development certificate for psibase.localhost in ' + DEV_CA)

def tls_listener(port):
    return 'https://127.0.0.1:%d' % port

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
        self.assertEqual(state, {'enrolled': False, 'armed': False, 'signedIn': False,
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
        (a,) = cluster.complete('a', env={VARIABLE: PASSWORD})
        admin = Admin(a)
        passkey = Passkey()

        # A remote visitor is nobody; the pages are public and the routes are not
        self.assertEqual(a.put('/login-test.html', service='x-admin', data='the login page',
                               headers={'Content-Type': 'text/html'}).status_code, 200)
        reply = admin.get('/login-test.html', REMOTE)
        self.assertEqual(reply.status_code, 200)
        self.assertEqual(reply.text, 'the login page')
        self.assertEqual(a.put('/login-test.html', service='x-admin', data='another page',
                               headers=dict(REMOTE, **{'Content-Type': 'text/html'})).status_code, 401)
        for path in ['/config', '/admin_accounts', '/native/admin/status', '/native/admin/perf', '/services/x-admin']:
            self.assertEqual(admin.get(path, REMOTE).status_code, 401, path)

        # Enrol
        reply = admin.enroll(passkey)
        self.assertEqual(reply.status_code, 200, reply.text)
        self.assertEqual(reply.json(), {'signedIn': True})
        session = session_of(reply)
        state = admin.state(dict(REMOTE, **session))
        self.assertEqual(state, {'enrolled': True, 'armed': False, 'signedIn': True,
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
        self.assertEqual(admin.get('/admin_accounts').json(), [])
        self.assertEqual(admin.post('/admin_accounts', grant, remote).status_code, 200)
        self.assertEqual(admin.get('/admin_accounts').json(), ['alice'])
        self.assertEqual(admin.post('/admin_accounts', {'account': 'alice', 'admin': False}, remote).status_code, 200)
        # The cookie is the admin host's own
        self.assertEqual(a.get('/identity_gate', service='x-http', headers=remote).status_code, 401)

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
            login = admin.get('/admin_login', remote)
            self.assertEqual(login.status_code, 200, login.text)
            self.assertLessEqual(login.json()['expires'], time.time() + 601)
            return (reply.json()['token'], login.json()['access_token'])

        self.assertEqual(peers(None), 401)
        self.assertEqual(packages(None), 401)
        self.assertEqual(stats(None), 401)
        self.assertEqual(admin.post('/admin-login/token', None, REMOTE).status_code, 401)

        # A caller with no admin session gets the chain token it always got
        standing = admin.get('/admin_login').json()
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
        restart(a, PASSWORD, ['--admin-reset-passkey'])
        self.assertEqual(peers(token), 401)
        self.assertEqual(stats(chain_token), 401)
        self.assertEqual(stats(standing['access_token']), 200)
        self.assertFalse(admin.state()['enrolled'])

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
    def test_start_rule(self, cluster):
        # A node that listens on a TCP address starts only with a passkey
        # or with a one-time password that can enrol one. Otherwise it
        # stops with a message that says what to do.
        need_tls(self)
        port = free_port()
        a = cluster.make_node('a', listen=[tls_listener(port)], env={VARIABLE: None}, start=False, extra_args=TLS)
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
                         'https://x-admin.a:%d/' % port, '--admin-reset-passkey', 'UNIX socket']:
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

        # A node on its UNIX socket alone needs neither, and the socket is its administrator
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

if __name__ == '__main__':
    testutil.main()

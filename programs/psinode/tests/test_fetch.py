#!/usr/bin/python

import testutil
import unittest
import os
import threading
import datetime
from services import XAdmin
from http.server import *
import ssl
import socket

expected = "Lorem ipsum dolor sit amet"

class RequestHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = expected.encode('utf-8')
        self.send_response(200)
        self.send_header('Content-Type', 'text/plain')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

class NotUtf8Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = expected.encode('utf-8')
        self.send_response(200)
        # http.server writes header values as latin-1: the bytes FF FE
        self.send_header('Content-Type', '\xff\xfe')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

def raw_request(socketpath, request):
    """Sends bytes to the node and returns the status code of the reply, or None if
    the node closed the connection without one."""
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
        sock.settimeout(10)
        sock.connect(socketpath)
        sock.sendall(request)
        data = b''
        while b'\r\n' not in data:
            chunk = sock.recv(4096)
            if not chunk:
                break
            data += chunk
    if not data.startswith(b'HTTP/1.1 '):
        return None
    return int(data[9:12])

class ChallengingHandler(BaseHTTPRequestHandler):
    """Answers with the one authentication challenge its server was told to give: with
    the status and the further headers it was told to give, if it was told any."""
    def do_GET(self):
        body = expected.encode('utf-8')
        self.send_response(getattr(self.server, 'status', 200))
        self.send_header('Content-Type', 'text/plain')
        self.send_header('Content-Length', str(len(body)))
        self.send_header('WWW-Authenticate', self.server.challenge)
        for name, value in getattr(self.server, 'more_headers', []):
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body)

class RecordingHandler(BaseHTTPRequestHandler):
    """Keeps the headers of each request it is sent, and answers with cookies of its own."""
    def do_GET(self):
        self.server.received.append(self.headers)
        body = expected.encode('utf-8')
        self.send_response(200)
        self.send_header('Content-Type', 'text/plain')
        self.send_header('Content-Length', str(len(body)))
        for cookie in self.server.set_cookies:
            self.send_header('Set-Cookie', cookie)
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, format, *args):
        pass

def cookie_names(headers):
    """The names of the cookies of a request, in order"""
    result = []
    for value in headers.get_all('Cookie') or []:
        for item in value.split(';'):
            result.append(item.strip().partition('=')[0])
    return result

class HTTPSServer(HTTPServer):
    def __init__(self, certfile):
        self.certfile = certfile
        super().__init__(('', 0), RequestHandler)
    def server_activate(self):
        super().server_activate()
        context = ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
        context.load_cert_chain(self.certfile)
        self.base_socket = self.socket
        self.socket = context.wrap_socket(self.socket, server_side=True)

def make_certificate(filename):
    from cryptography.hazmat.primitives import hashes
    from cryptography.hazmat.primitives.asymmetric import ec
    from cryptography.hazmat.primitives.serialization import Encoding, PrivateFormat, NoEncryption
    from cryptography import x509
    from cryptography.x509.oid import NameOID
    key = ec.generate_private_key(ec.SECP256R1())
    subject = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "localhost")])
    builder = x509.CertificateBuilder()
    builder = builder.subject_name(subject)
    builder = builder.issuer_name(subject)
    builder = builder.public_key(key.public_key())
    # The name a client checks is the subjectAltName's (RFC 6125; browsers
    # since 2017). OpenSSL falls back on the common name when there is
    # none; the Rust node's TLS does not.
    builder = builder.add_extension(
        x509.SubjectAlternativeName([x509.DNSName("localhost")]), critical=False)
    builder = builder.serial_number(x509.random_serial_number())
    now = datetime.datetime.now(datetime.timezone.utc)
    builder = builder.not_valid_before(now)
    builder = builder.not_valid_after(now + datetime.timedelta(hours=1))
    cert = builder.sign(key, hashes.SHA256())
    with open(filename, "wb") as f:
        f.write(cert.public_bytes(Encoding.PEM))
        f.write(key.private_bytes(Encoding.PEM, PrivateFormat.PKCS8, NoEncryption()))

class TestFetch(unittest.TestCase):
    @testutil.psinode_test
    def test_proxy(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])

        with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"x-admin.%s" % a.hostname, "endpoint": a.socketpath, "spin": 100000}) as reply:
            reply.raise_for_status()

        with a.get('/config', service='x-proxy') as reply:
            reply.raise_for_status()
            cfg = reply.json()

        self.assertEqual(cfg, XAdmin(a).get_config())

    @testutil.psinode_test
    def test_http(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])

        server = HTTPServer(('', 0), RequestHandler)

        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.server_address[1]}) as reply:
                reply.raise_for_status()

            with a.get('/', service='x-proxy') as reply:
                reply.raise_for_status()
                result = reply.text

            self.assertEqual(result, expected)
        finally:
            server.shutdown()
            t.join()
            server.server_close()

    # On an answer of this node, `WWW-Authenticate: Bearer` with an `error`
    # means one thing: the node passed over the sign-in token the request
    # carried (gofractally/psibase#2817). A server behind the proxy is sent
    # no token of this network, so a challenge of that form from it says
    # nothing true of the request's token, and the node takes that
    # challenge off. Every other challenge of the server's is passed on as
    # it came, also one that stands in the same header as the one taken
    # off: a header's value is a list of challenges, and only the challenge
    # of the sign's form goes.
    #
    # Before this: the challenges of the second list below reached the
    # client too. And before the challenge alone was taken off, the whole
    # header went with it: a server's `Basic` challenge beside a `Bearer
    # error` one never reached the client (the value another node of this
    # kind sends where its own sign joined a challenge).
    #
    # Fails if a header that holds a challenge of the sign's form is taken
    # off whole, and if such a challenge is left in a value that holds
    # another. Fails too if a word that does not begin a member of the
    # list is taken for a scheme's name: the two last values of the second
    # list are passed on then, and the last of the first is taken off.
    @testutil.psinode_test
    def test_proxy_upstream_bearer_error_challenge_is_taken_off(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])

        server = HTTPServer(('', 0), ChallengingHandler)
        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.server_address[1]}) as reply:
                reply.raise_for_status()

            def through_the_proxy(challenge):
                server.challenge = challenge
                with a.get('/', service='x-proxy') as reply:
                    reply.raise_for_status()
                    self.assertEqual(reply.text, expected, challenge)
                    return reply.headers.get('WWW-Authenticate')

            # Passed on: another scheme; Bearer with no `error`; the word
            # inside a quoted value, which is no parameter; and another
            # scheme's `error`, after a parameter of it whose value is the
            # bare word "bearer", or ends in it (a parameter's value names
            # no scheme: only the first word of a member of the list does)
            for kept in ['Basic realm="up"', 'Bearer realm="up"', 'Bearer realm="error=x"',
                         'Basic realm=bearer, error=x', 'Basic realm=a/bearer, error=x']:
                self.assertEqual(through_the_proxy(kept), kept)
            # Taken off: the form of the node's own sign, however it is
            # spelled, with every parameter of that challenge. The value
            # of `error` may be a bare word, and so may the value of a
            # parameter before it: `realm=up` names no scheme, and the
            # `error` after it is still Bearer's. So it is where that bare
            # value holds a character no word has (`a/b`), and where the
            # scheme carries a word and no parameter before the comma
            # (`Bearer x`): a client that reads the list member by member
            # takes the `error` after either for Bearer's. Where the header
            # holds nothing else, no header reaches the client
            for taken in ['Bearer error="invalid_token"',
                          'bearer realm="up", ERROR = "insufficient_scope"',
                          'Bearer error=invalid_token',
                          'Bearer realm=up, error="invalid_token"',
                          'Bearer error="a", Bearer error="b"',
                          'Bearer realm=a/b, error="invalid_token"',
                          'Bearer x, error="invalid_token"']:
                self.assertIsNone(through_the_proxy(taken), taken)
            # ONLY THAT CHALLENGE: what else the header's value holds is
            # passed on, wherever in the list the challenge stood: last,
            # first, between two others, and beside a Bearer challenge
            # that has no `error`
            for sent, left in [
                    ('Basic realm="up", Bearer error="invalid_token"', 'Basic realm="up"'),
                    ('Bearer error="invalid_token", Basic realm="up"', 'Basic realm="up"'),
                    ('Basic realm="a", Bearer error="x", error_description="y", Digest realm="b"',
                     'Basic realm="a", Digest realm="b"'),
                    ('Bearer realm="psibase", Bearer error="invalid_token"',
                     'Bearer realm="psibase"')]:
                self.assertEqual(through_the_proxy(sent), left, sent)
        finally:
            server.shutdown()
            t.join()
            server.server_close()

    # THE SIGN STANDS BESIDE THE ANSWER'S OWN CHALLENGE
    # (gofractally/psibase#2817). A client is sent ONE `WWW-Authenticate`
    # header: a node writes a reply's headers one name at a time and keeps
    # the last value of a name. So where an answer challenges already, in
    # another form than the sign's (here a server behind the proxy that
    # asks for a password: 401, `Basic`), and the request carried a sign-in
    # token that was passed over, the sign joins that challenge in the one
    # header, as one more challenge of its list. The same for the names a
    # page of another origin may read (`Access-Control-Expose-Headers`):
    # the header's name joins the LAST list the answer gave, which is the
    # one the client is sent.
    #
    # Before this: the sign was a header of its own and took the
    # challenge's place (a browser was never asked for the password), and
    # the name joined the first of several lists, which the client is not
    # sent.
    #
    # Fails if the sign is added as a second header of the name, and if
    # the name is added to another list than the last.
    @testutil.psinode_test
    def test_proxy_upstream_challenge_stays_beside_the_sign(self, cluster):
        from predicates import new_block
        from services import Transact
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install_local(['XProxy'])
        a.wait(new_block())

        server = HTTPServer(('', 0), ChallengingHandler)
        server.status = 401
        server.challenge = 'Basic realm="up"'
        server.more_headers = [('Access-Control-Expose-Headers', 'X-One'),
                               ('Access-Control-Expose-Headers', 'X-Two')]
        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            upstream = "localhost:%d" % server.server_address[1]
            # outside: no service of the chain has this name
            with a.post('/register_server', service='x-http',
                        json={"service": 'outside', "server": "x-proxy"}) as reply:
                reply.raise_for_status()
            with a.post('/set_origin_server', service='x-proxy',
                        json={"subdomain": 'outside', "host": upstream}) as reply:
                reply.raise_for_status()

            # Two sign-ins of alice's, one of which she gives up
            transact = Transact(a)
            good = transact.login('alice')
            ended = transact.login('alice')
            with a.post('/logout', 'transact',
                        headers={'Authorization': 'Bearer ' + ended}) as reply:
                reply.raise_for_status()

            def answered(headers):
                """(every WWW-Authenticate header, the names of every list of exposed names)
                the client is sent for the server's 401, asked with these headers"""
                with a.get('/', service='outside', headers=headers) as reply:
                    self.assertEqual((reply.status_code, reply.text), (401, expected), headers)
                    lists = reply.raw.headers.getlist('Access-Control-Expose-Headers')
                    return (reply.raw.headers.getlist('WWW-Authenticate'),
                            [name.strip() for value in lists for name in value.split(',')])

            # No token, and a token that is a session: the server's
            # challenge as it came. (Of its two lists of names the client
            # is sent the last, with or without a token.)
            for headers in [{}, {'Authorization': 'Bearer ' + good}]:
                challenges, exposed = answered(headers)
                self.assertEqual(challenges, ['Basic realm="up"'], headers)
                self.assertIn('X-Two', exposed, headers)
                self.assertNotIn('X-One', exposed, headers)
                self.assertNotIn('WWW-Authenticate', exposed, headers)
            # A token that was passed over, as the bearer and in the session
            # cookie: both challenges, in the one header, and the header's
            # name in the list the client is sent
            for headers in [{'Authorization': 'Bearer ' + ended},
                            {'Cookie': '__Host-SESSION=' + ended}]:
                challenges, exposed = answered(headers)
                self.assertEqual(challenges,
                                 ['Basic realm="up", Bearer error="invalid_token"'], headers)
                self.assertIn('X-Two', exposed, headers)
                self.assertIn('WWW-Authenticate', exposed, headers)

            # THE VALUE ANOTHER NODE OF THIS KIND SENDS where its own sign
            # joined a challenge, come through this node's proxy. The
            # `Bearer error` in it is that node's word about a token this
            # node was never shown: it is taken off, and the server's
            # challenge beside it stays. Where this request's own token was
            # passed over, this node's sign joins the challenge: once.
            #
            # Before only the challenge was taken off: the whole header
            # went, so the first answer had no challenge at all and the
            # second the sign alone.
            server.challenge = 'Basic realm="up", Bearer error="invalid_token"'
            challenges, exposed = answered({})
            self.assertEqual(challenges, ['Basic realm="up"'])
            self.assertNotIn('WWW-Authenticate', exposed)
            challenges, exposed = answered({'Authorization': 'Bearer ' + ended})
            self.assertEqual(challenges, ['Basic realm="up", Bearer error="invalid_token"'])
            self.assertIn('WWW-Authenticate', exposed)

            # SEVERAL `Cache-Control` HEADERS ON ONE ANSWER. The sign is on
            # no answer a cache may keep, and what a cache is told is what
            # the client is sent: the last of them. So the sign goes by
            # the last. First `no-store`, last `max-age=60`: the client is
            # sent `max-age=60`, and no sign. The other way round: it is
            # sent `no-store`, and the sign.
            #
            # Before the rule went by the last, `no-store` in any of them
            # was enough, and the first answer carried the sign beside
            # `max-age=60`. Fails if the rule goes by any header but the
            # last.
            def kept_by(headers):
                """(every Cache-Control header, every WWW-Authenticate header) the client is
                sent, asked with these headers"""
                with a.get('/', service='outside', headers=headers) as reply:
                    self.assertEqual((reply.status_code, reply.text), (401, expected), headers)
                    return (reply.raw.headers.getlist('Cache-Control'),
                            reply.raw.headers.getlist('WWW-Authenticate'))
            server.challenge = 'Basic realm="up"'
            server.more_headers = [('Cache-Control', 'no-store'), ('Cache-Control', 'max-age=60')]
            self.assertEqual(kept_by({'Authorization': 'Bearer ' + ended}),
                             (['max-age=60'], ['Basic realm="up"']))
            server.more_headers = [('Cache-Control', 'max-age=60'), ('Cache-Control', 'no-store')]
            self.assertEqual(kept_by({'Authorization': 'Bearer ' + ended}),
                             (['no-store'], ['Basic realm="up", Bearer error="invalid_token"']))

            # A WORD INSIDE A QUOTED STRING IS NO DIRECTIVE. The members of
            # `Cache-Control` are parted by commas, and a member may carry
            # a quoted string with commas of its own. This value has three
            # members and none is `no-store`: a cache may keep the answer,
            # so it gets no sign.
            #
            # Before the list was read with its quoted strings stepped
            # over, it was cut at every comma and the piece ` no-store`
            # counted: the answer carried the sign. Fails if a comma
            # inside a quoted string parts the list.
            quoted = 'public, max-age=60, ext="a, no-store, b"'
            server.more_headers = [('Cache-Control', quoted)]
            self.assertEqual(kept_by({'Authorization': 'Bearer ' + ended}),
                             ([quoted], ['Basic realm="up"']))

            # A STORE BETWEEN THE SERVER AND THE CLIENT may go by a header
            # of its own, `CDN-Cache-Control` or `Surrogate-Control`, and
            # keep an answer by it whatever `Cache-Control` tells the
            # client. An answer that carries either gets no sign, also
            # beside `Cache-Control: no-store`.
            #
            # Before: `no-store` was enough, and the sign went on an answer
            # such a store may keep. Fails if either header is not looked
            # at.
            for name in ['CDN-Cache-Control', 'Surrogate-Control']:
                server.more_headers = [('Cache-Control', 'no-store'), (name, 'max-age=60')]
                self.assertEqual(kept_by({'Authorization': 'Bearer ' + ended}),
                                 (['no-store'], ['Basic realm="up"']), name)

            # TWO `WWW-Authenticate` HEADERS ON ONE ANSWER. The client is
            # sent the last of them, with a token or without: the earlier
            # one reached no client before there was a sign, and reaches
            # none now. The sign joins the last, the one that is sent.
            #
            # Passes before and after the mends of this file's other
            # steps: it holds what the code did already. Fails if the sign
            # joins another header than the last (the client is sent the
            # last without it), and if it is added as a header of its own
            # (the client is sent the sign alone).
            server.challenge = 'Basic realm="up"'
            server.more_headers = [('WWW-Authenticate', 'Digest realm="two"')]
            self.assertEqual(answered({})[0], ['Digest realm="two"'])
            self.assertEqual(answered({'Authorization': 'Bearer ' + ended})[0],
                             ['Digest realm="two", Bearer error="invalid_token"'])
            # Where the last of them holds nothing but a challenge of the
            # sign's form, that header goes and the one before it is the
            # last: it is sent, and the sign joins it. Fails if a header
            # left empty stays in the answer.
            server.more_headers = [('WWW-Authenticate', 'Bearer error="upstream"')]
            self.assertEqual(answered({})[0], ['Basic realm="up"'])
            self.assertEqual(answered({'Authorization': 'Bearer ' + ended})[0],
                             ['Basic realm="up", Bearer error="invalid_token"'])
        finally:
            server.shutdown()
            t.join()
            server.server_close()

    @testutil.psinode_test
    def test_https(self, cluster):
        certfile = os.path.join(cluster.dir, "cert.pem")
        make_certificate(certfile)

        (a,) = cluster.complete(*testutil.generate_names(1), trustfile=certfile)

        a.install_local(['XProxy'])

        server = HTTPSServer(certfile)

        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.server_address[1], "tls": {}}) as reply:
                reply.raise_for_status()

            with a.get('/', service='x-proxy') as reply:
                reply.raise_for_status()
                result = reply.text

            self.assertEqual(result, expected)
        finally:
            server.shutdown()
            t.join()
            server.server_close()

    @testutil.psinode_test
    def test_https_fail_cert(self, cluster):
        certfile = os.path.join(cluster.dir, "cert.pem")
        make_certificate(certfile)

        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])

        server = HTTPSServer(certfile)

        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.server_address[1], "tls": {}}) as reply:
                reply.raise_for_status()

            with a.get('/', service='x-proxy', timeout=4) as reply:
                status = reply.status_code

            self.assertEqual(status, 502)
        finally:
            server.shutdown()
            t.join()
            server.server_close()

    # A proxied subdomain's server is somebody else's: it is sent the visitor's
    # request without anything this network gave the browser to say who the
    # visitor is, and it sets no such thing on a host of this network.
    @testutil.psinode_test
    def test_proxy_credentials(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer'])
        a.install_local(['XProxy'])

        server = HTTPServer(('', 0), RecordingHandler)
        server.received = []
        server.set_cookies = []
        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            upstream = "localhost:%d" % server.server_address[1]
            # outside: no service of the chain has this name
            # (A name the chain has a server of its own for, such as transact, is not
            # tried here: the request is offered to that server first and answered by
            # it, and nothing this test can see says what it was given. The arm that
            # was here took either outcome for a pass.)
            # x-proxy: the proxy's own host, where the admin's requests carry the admin's authority
            for subdomain in ['outside']:
                with a.post('/register_server', service='x-http', json={"service": subdomain, "server": "x-proxy"}) as reply:
                    reply.raise_for_status()
            for subdomain in ['outside', 'x-proxy']:
                with a.post('/set_origin_server', service='x-proxy', json={"subdomain": subdomain, "host": upstream}) as reply:
                    reply.raise_for_status()

            sent = ('theme=dark; __Host-SESSION=s; __Secure-VISITOR=v; __Secure-ANON=n; __Host-ADMIN=x; '
                    '__Host-TRANSIT-key=t; __Host-VE-1=e; __Host-SIGNED=g; __Host-SIGNUP-T-1=u; '
                    '__HOST-SESSION=h; __secure-visitor=w; __Host-anything=y; other=1')
            for subdomain in ['outside', 'x-proxy']:
                server.received.clear()
                with a.get('/nothing-here', service=subdomain, headers={'Cookie': sent, 'Authorization': 'Bearer b', 'X-Mine': 'kept'}) as reply:
                    status = reply.status_code
                    text = reply.text
                self.assertEqual(status, 200, subdomain)
                self.assertEqual(text, expected, subdomain)
                self.assertEqual(len(server.received), 1, subdomain)
                got = server.received[0]
                self.assertEqual(cookie_names(got), ['theme', 'other'], subdomain)
                self.assertEqual(got.get_all('Cookie'), ['theme=dark; other=1'], subdomain)
                self.assertIsNone(got.get('Authorization'), subdomain)
                self.assertEqual(got.get('X-Mine'), 'kept', subdomain)

            # Only this network's: with nothing of the site's own, no Cookie header at all
            server.received.clear()
            with a.get('/nothing-here', service='outside', headers={'Cookie': '__Host-SESSION=s; __Secure-VISITOR=v'}) as reply:
                self.assertEqual(reply.status_code, 200)
            self.assertIsNone(server.received[0].get('Cookie'))

            # What the server sets: its own cookies, for its own host only
            root = a.hostname
            server.set_cookies = ['site=1; Path=/',
                                  '__Host-SESSION=planted; Path=/; Secure',
                                  '__Secure-VISITOR=planted; Domain=%s; Path=/; Secure' % root,
                                  '__secure-anon=planted; Path=/; Secure',
                                  '__Host-ADMIN=planted; Path=/; Secure',
                                  ' __Host-TRANSIT-key=planted; Path=/; Secure',
                                  # A cookie with an empty name: a browser that keeps one sends it
                                  # back as its bare value, which reads as the named cookie.
                                  '=__Host-SESSION=planted; Path=/; Secure',
                                  '=__Secure-VISITOR=planted; Path=/; Secure',
                                  ' =__Host-SESSION=planted2; Path=/; Secure',
                                  '\t =__secure-anon=planted; Path=/; Secure',
                                  '=plain; Path=/',
                                  # No `=` at all: the whole of it is the value of a nameless cookie
                                  '__Host-SESSION; Path=/; Secure',
                                  'wide=1; Domain=%s; Path=/' % root,
                                  'wider=1; Path=/; domain = .%s; HttpOnly' % root]
            for subdomain in ['outside']:
                with a.get('/nothing-here', service=subdomain) as reply:
                    self.assertEqual(reply.status_code, 200, subdomain)
                    self.assertEqual(reply.raw.headers.getlist('Set-Cookie'),
                                     ['site=1; Path=/', 'wide=1; Path=/', 'wider=1; Path=/; HttpOnly'], subdomain)
        finally:
            server.shutdown()
            t.join()
            server.server_close()

    # A host with a server on the chain, answered by the chain's HTTP service
    # or through x-proxy, which asks the server as that service would. The
    # account the server is told is the session's, unless a page of another
    # origin asks without a token of its own (nobody); what a page of another
    # app's host asks is refused; and an account is charged only for what is
    # served as that account. Three cases share what follows.
    WHO_ASKS = 'whoasks'

    def who_asks(self, cluster, through_proxy):
        """A chain with a service on the host WHO_ASKS that answers every request with the
        account it was told is asking (packages/system/Transact/test/GetUser.cpp), as JSON;
        with `through_proxy`, the host goes through x-proxy. Returns what the cases ask with."""
        import shutil, tempfile, time, types
        from predicates import new_block
        from services import Transact
        from test_psibase import TestPackage, make_package_repository
        from test_usage import identity, forwarded_api, wait_for
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.install_local(['XProxy'])

        wasms = testutil.args.test_wasms or os.path.dirname(shutil.which(testutil.args.psinode))
        with open(os.path.join(wasms, 'GetUser.wasm'), 'rb') as f:
            wasm = f.read()
        HOST = self.WHO_ASKS
        apps = TestPackage('WhoAsks', '1.0.0').service(HOST, wasm=wasm, server=HOST)
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['WhoAsks'], sources=[dir])
        a.push_action(HOST, 'http', 'setOwnAddress', {'ownAddress': True})
        a.wait(new_block())
        token = Transact(a).login('alice')
        if through_proxy:
            with a.post('/register_server', service='x-http', json={"service": HOST, "server": "x-proxy"}) as reply:
                reply.raise_for_status()

        REFUSED = "a page may not ask another app's host"
        def page_of(label):
            return 'https://%s.%s' % (label, a.hostname)
        def client(address, **credentials):
            api = forwarded_api(a, address)
            api.session.headers.update(credentials)
            return api
        def ask(api, headers={}):
            """(status, the account the server was told) of a request to the host"""
            with api.get('/', service=HOST, headers=headers) as reply:
                if reply.status_code == 403:
                    self.assertIn(REFUSED, reply.json()['error'], headers)
                    self.assertEqual(reply.headers.get('Cache-Control'), 'no-store')
                    return 403, None
                if reply.status_code != 200:
                    return reply.status_code, reply.text
                return reply.status_code, reply.json()
        def requests_of(name):
            row = identity(a, name)
            return int(row['total']['requests']) if row else 0
        def settled(name):
            """The count of an identity once it has stopped changing (rows are written once a second)"""
            last = requests_of(name)
            while True:
                time.sleep(1.5)
                now = requests_of(name)
                if now == last:
                    return now
                last = now
        other = page_of('explorer')
        return types.SimpleNamespace(
            a=a, ask=ask, client=client, page_of=page_of, other=other,
            identity=identity, wait_for=wait_for, requests_of=requests_of, settled=settled,
            cookie={'Cookie': '__Host-SESSION=' + token},
            bearer={'Authorization': 'Bearer ' + token},
            # A page of another app's host, known by its Origin, by the browser's label, or both
            between=[{'Origin': other},
                     {'Sec-Fetch-Site': 'same-site', 'Origin': other},
                     {'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Dest': 'image', 'Referer': other + '/page'},
                     {'Sec-Fetch-Site': 'same-site'}])

    def who_asks_refused(self, t, address):
        """Refused: a page of another app's host, whatever it carries. Returns how many were asked."""
        by_cookie, by_token = t.client(address, **t.cookie), t.client(address, **t.bearer)
        for headers in t.between:
            self.assertEqual(t.ask(by_cookie, headers), (403, None), headers)
            self.assertEqual(t.ask(by_token, headers), (403, None), headers)
        self.assertEqual(t.ask(by_cookie, {'Origin': t.page_of('supervisor2')}), (403, None))
        return 2 * len(t.between) + 1

    def who_asks_served_as_nobody(self, t, address):
        """Served as nobody: nobody; and the cookie on a request that names another origin.
        Returns how many were asked."""
        by_cookie, nobody = t.client(address, **t.cookie), t.client(address)
        self.assertEqual(t.ask(nobody), (200, None))
        for source in [t.page_of('supervisor'), 'https://elsewhere.example', 'null']:
            self.assertEqual(t.ask(by_cookie, {'Origin': source}), (200, None), source)
        return 1 + 3

    def who_asks_served_as_account(self, t, address):
        """Served as the account: a client that names no origin, the host's own page, the
        token from the supervisor's page (with the label or without), and a link from
        another app (a top-level navigation: no Origin). Returns how many were asked."""
        navigate = {'Sec-Fetch-Mode': 'navigate', 'Accept': 'text/html'}
        by_cookie, by_token = t.client(address, **t.cookie), t.client(address, **t.bearer)
        self.assertEqual(t.ask(by_cookie), (200, 'alice'))
        self.assertEqual(t.ask(by_token), (200, 'alice'))
        self.assertEqual(t.ask(by_cookie, {'Origin': t.page_of(self.WHO_ASKS)}), (200, 'alice'))
        self.assertEqual(t.ask(by_token, {'Origin': t.page_of('supervisor')}), (200, 'alice'))
        self.assertEqual(t.ask(by_token, {'Sec-Fetch-Site': 'same-site', 'Origin': t.page_of('supervisor')}), (200, 'alice'))
        self.assertEqual(t.ask(by_cookie, {**navigate, 'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Dest': 'document', 'Referer': t.other + '/'}), (200, 'alice'))
        return 6

    def who_asks_charged(self, t, alice_before, first, unserved, second=None, served=0):
        """What was not served as the account is counted against the address it came from
        (`first`) and not against the account; what was (from `second`), against the account
        and not against the address."""
        t.wait_for(lambda: t.requests_of('ip:' + first) >= unserved)
        self.assertEqual(t.requests_of('ip:' + first), unserved)
        if served:
            t.wait_for(lambda: t.requests_of('account:alice') >= alice_before + served)
        self.assertEqual(t.settled('account:alice'), alice_before + served)
        if second is not None:
            self.assertIsNone(t.identity(t.a, 'ip:' + second))

    # The host as the chain's HTTP service answers it
    @testutil.psinode_test
    def test_chain_server_who_asks(self, cluster):
        t = self.who_asks(cluster, through_proxy=False)
        first, second = '203.0.113.110', '203.0.113.111'
        alice_before = t.settled('account:alice')
        unserved = self.who_asks_served_as_nobody(t, first) + self.who_asks_refused(t, first)
        served = self.who_asks_served_as_account(t, second)
        self.who_asks_charged(t, alice_before, first, unserved, second, served)

    # The same host through x-proxy: what a page of another app's host asks
    # is refused there too, and is charged to no account
    @testutil.psinode_test
    def test_proxy_chain_server_refusals(self, cluster):
        t = self.who_asks(cluster, through_proxy=True)
        first = '203.0.113.120'
        alice_before = t.settled('account:alice')
        refused = self.who_asks_refused(t, first)
        self.who_asks_charged(t, alice_before, first, refused)

    # ... and what is served there is served as the same account, or nobody,
    # and charged the same.
    # Expected to fail: the chain server cannot be called by x-proxy until it may call as the HTTP service (remove the marker then).
    @unittest.expectedFailure
    @testutil.psinode_test
    def test_proxy_chain_server_served_as(self, cluster):
        t = self.who_asks(cluster, through_proxy=True)
        first, second = '203.0.113.130', '203.0.113.131'
        alice_before = t.settled('account:alice')
        unserved = self.who_asks_served_as_nobody(t, first)
        served = self.who_asks_served_as_account(t, second)
        self.who_asks_charged(t, alice_before, first, unserved, second, served)

    # host, method and contentType of HttpRequest, contentType of HttpReply and the
    # name of an HttpHeader are declared UTF-8. Bytes from the network that are not
    # UTF-8 must be answered with an error and must not stop the node.
    @testutil.psinode_test
    def test_request_not_utf8(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        host = ('x-admin.%s' % a.hostname).encode()

        okay = b'GET /config HTTP/1.1\r\nHost: ' + host + b'\r\nConnection: close\r\n\r\n'
        self.assertEqual(raw_request(a.socketpath, okay), 200)

        bad_host = b'GET /config HTTP/1.1\r\nHost: \xff\xfe.' + host + b'\r\nConnection: close\r\n\r\n'
        self.assertEqual(raw_request(a.socketpath, bad_host), 400)

        bad_content_type = (b'POST /config HTTP/1.1\r\nHost: ' + host +
                            b'\r\nContent-Type: text/\xff\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}')
        self.assertEqual(raw_request(a.socketpath, bad_content_type), 400)

        # A header name and a method are tokens (ASCII): the HTTP parser refuses the
        # request before it becomes an HttpRequest. Today the node closes the
        # connection without a reply, as for any request it cannot parse.
        bad_name = b'GET /config HTTP/1.1\r\nHost: ' + host + b'\r\nX-\xff: 1\r\nConnection: close\r\n\r\n'
        self.assertIn(raw_request(a.socketpath, bad_name), (400, None))

        bad_method = b'G\xffT /config HTTP/1.1\r\nHost: ' + host + b'\r\nConnection: close\r\n\r\n'
        self.assertIn(raw_request(a.socketpath, bad_method), (400, None))

        # The node still answers
        self.assertEqual(raw_request(a.socketpath, okay), 200)
        XAdmin(a).get_config()

    @testutil.psinode_test
    def test_reply_not_utf8(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])

        server = HTTPServer(('', 0), NotUtf8Handler)

        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.server_address[1]}) as reply:
                reply.raise_for_status()

            with a.get('/', service='x-proxy', timeout=10) as reply:
                status = reply.status_code

            # The response is treated as a failed read
            self.assertEqual(status, 502)
        finally:
            server.shutdown()
            t.join()
            server.server_close()

        # The node still answers
        XAdmin(a).get_config()

if __name__ == '__main__':
    testutil.main()

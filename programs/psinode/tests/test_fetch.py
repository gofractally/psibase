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

class PresentedHandler(RequestHandler):
    """Keeps the certificate the client presented with each request (None: it presented none)."""
    def do_GET(self):
        self.server.presented.append(self.connection.getpeercert(binary_form=True))
        super().do_GET()
    def log_message(self, format, *args):
        pass

class HTTPSServer(HTTPServer):
    # client_ca: the server asks its clients for a certificate, and takes
    # one that this file vouches for (a client may still present none)
    def __init__(self, certfile, handler=RequestHandler, client_ca=None):
        self.certfile = certfile
        self.client_ca = client_ca
        self.presented = []
        # The server name each client asked for in its hello (None: it
        # named none)
        self.names = []
        super().__init__(('', 0), handler)
    def server_activate(self):
        super().server_activate()
        context = ssl.create_default_context(ssl.Purpose.CLIENT_AUTH)
        context.load_cert_chain(self.certfile)
        if self.client_ca is not None:
            context.verify_mode = ssl.CERT_OPTIONAL
            context.load_verify_locations(cafile=self.client_ca)
        context.sni_callback = lambda connection, name, context: self.names.append(name)
        self.base_socket = self.socket
        self.socket = context.wrap_socket(self.socket, server_side=True)

# The same servers, listening on this machine's IPv6 addresses
class HTTPServerV6(HTTPServer):
    address_family = socket.AF_INET6

class HTTPSServerV6(HTTPSServer):
    address_family = socket.AF_INET6

def make_certificate(filename, names=('localhost',)):
    """A certificate that signs itself, and its key. names: what its subjectAltName
    has, host names and addresses (none: it has no subjectAltName)."""
    import ipaddress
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
    def general_name(name):
        try:
            return x509.IPAddress(ipaddress.ip_address(name))
        except ValueError:
            return x509.DNSName(name)
    if names:
        builder = builder.add_extension(
            x509.SubjectAlternativeName([general_name(name) for name in names]), critical=False)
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

    # The name of a server is looked for in its certificate's
    # subjectAltName and nowhere else: a certificate that names the server
    # only as its subject's common name is refused, whatever the TLS
    # library of the node does by itself (OpenSSL 3 takes the common name
    # when there is no subjectAltName; the Rust node's TLS never does).
    @testutil.psinode_test
    def test_https_common_name_only(self, cluster):
        certfile = os.path.join(cluster.dir, "cert.pem")
        make_certificate(certfile, names=())

        (a,) = cluster.complete(*testutil.generate_names(1), trustfile=certfile)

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

    # The status of a GET through x-proxy to a server whose certificate the
    # node trusts and that has `names`, reached as `host` at `endpoint`
    # (this machine's own address unless the test says otherwise, whatever
    # the name: nothing is looked up; None: the node is given the host
    # only). self.asked_for: the server names the server was asked for.
    def https_status(self, cluster, names, host, endpoint='127.0.0.1:%d', server_type=HTTPSServer):
        certfile = os.path.join(cluster.dir, "cert.pem")
        make_certificate(certfile, names=names)

        (a,) = cluster.complete(*testutil.generate_names(1), trustfile=certfile)

        a.install_local(['XProxy'])

        server = server_type(certfile)
        port = server.server_address[1]
        origin = {"subdomain":"x-proxy", "host":"%s:%d" % (host, port), "tls": {}}
        if endpoint is not None:
            origin["endpoint"] = endpoint % port

        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json=origin) as reply:
                reply.raise_for_status()

            with a.get('/', service='x-proxy', timeout=4) as reply:
                return reply.status_code
        finally:
            server.shutdown()
            t.join()
            server.server_close()
            self.asked_for = list(server.names)

    # A certificate the node trusts, for another host
    @testutil.psinode_test
    def test_https_other_host(self, cluster):
        self.assertEqual(self.https_status(cluster, ('localhost.example', 'other'), 'localhost'), 502)

    # A wildcard stands for one whole label, the first, with two labels or
    # more after it
    @testutil.psinode_test
    def test_https_wildcard(self, cluster):
        self.assertEqual(self.https_status(cluster, ('*.node.localhost',), 'www.node.localhost'), 200)
        # The server is told the name it is reached by
        self.assertEqual(self.asked_for, ['www.node.localhost'])

    @testutil.psinode_test
    def test_https_wildcard_part_of_a_label(self, cluster):
        self.assertEqual(self.https_status(cluster, ('w*.node.localhost',), 'www.node.localhost'), 502)

    @testutil.psinode_test
    def test_https_wildcard_two_labels(self, cluster):
        self.assertEqual(self.https_status(cluster, ('*.node.localhost',), 'a.www.node.localhost'), 502)

    @testutil.psinode_test
    def test_https_wildcard_one_label_after(self, cluster):
        self.assertEqual(self.https_status(cluster, ('*.localhost',), 'www.localhost'), 502)

    # A server reached by its address: the address is looked for among the
    # addresses of the certificate, not among its names
    @testutil.psinode_test
    def test_https_address(self, cluster):
        self.assertEqual(self.https_status(cluster, ('127.0.0.1',), '127.0.0.1'), 200)
        # and it is not sent as a server name: that is a host name only
        # (RFC 6066, section 3)
        self.assertEqual(self.asked_for, [None])

    @testutil.psinode_test
    def test_https_address_not_in_certificate(self, cluster):
        self.assertEqual(self.https_status(cluster, ('localhost', '127.0.0.2'), '127.0.0.1'), 502)

    # An IPv6 address stands in brackets in a host (`[::1]:8080`). The
    # address without them is what the node connects to and what the
    # certificate must have.
    @testutil.psinode_test
    def test_https_address_v6(self, cluster):
        self.assertEqual(self.https_status(cluster, ('::1',), '[::1]', endpoint=None, server_type=HTTPSServerV6), 200)
        self.assertEqual(self.asked_for, [None])

    @testutil.psinode_test
    def test_https_address_v6_at_an_endpoint(self, cluster):
        self.assertEqual(self.https_status(cluster, ('::1',), '[::1]', endpoint='[::1]:%d', server_type=HTTPSServerV6), 200)
        self.assertEqual(self.asked_for, [None])

    @testutil.psinode_test
    def test_https_address_v6_not_in_certificate(self, cluster):
        self.assertEqual(self.https_status(cluster, ('localhost', '127.0.0.1', '::2'), '[::1]', endpoint='[::1]:%d', server_type=HTTPSServerV6), 502)

    @testutil.psinode_test
    def test_http_address_v6(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))

        a.install_local(['XProxy'])

        server = HTTPServerV6(('', 0), RequestHandler)

        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"[::1]:%d" % server.server_address[1]}) as reply:
                reply.raise_for_status()

            with a.get('/', service='x-proxy') as reply:
                reply.raise_for_status()
                result = reply.text

            self.assertEqual(result, expected)
        finally:
            server.shutdown()
            t.join()
            server.server_close()

    # The certificate and key a node is given (tls-cert, tls-key) are its
    # listeners': they say who the node is to the clients that connect to
    # it. A server the node connects to, at an address a service chose,
    # is not shown them, also when it asks for a client certificate.
    @testutil.psinode_test
    def test_https_presents_no_client_certificate(self, cluster):
        certfile = os.path.join(cluster.dir, "cert.pem")
        make_certificate(certfile)
        nodecert = os.path.join(cluster.dir, "node.pem")
        make_certificate(nodecert)

        (a,) = cluster.complete(*testutil.generate_names(1), trustfile=certfile,
                                extra_args=['--tls-cert', nodecert, '--tls-key', nodecert])

        a.install_local(['XProxy'])

        server = HTTPSServer(certfile, PresentedHandler, client_ca=nodecert)

        t = threading.Thread(target=server.serve_forever)
        t.start()
        try:
            with a.post('/set_origin_server', service='x-proxy', json={"subdomain":"x-proxy", "host":"localhost:%d" % server.server_address[1], "tls": {}}) as reply:
                reply.raise_for_status()

            with a.get('/', service='x-proxy') as reply:
                reply.raise_for_status()
                result = reply.text

            self.assertEqual(result, expected)
            self.assertEqual(server.presented, [None])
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
            # transact: the chain has a server for it, which has nothing at /nothing-here
            # x-proxy: the proxy's own host, where the admin's requests carry the admin's authority
            for subdomain in ['outside', 'transact']:
                with a.post('/register_server', service='x-http', json={"service": subdomain, "server": "x-proxy"}) as reply:
                    reply.raise_for_status()
            for subdomain in ['outside', 'transact', 'x-proxy']:
                with a.post('/set_origin_server', service='x-proxy', json={"subdomain": subdomain, "host": upstream}) as reply:
                    reply.raise_for_status()

            sent = ('theme=dark; __Host-SESSION=s; __Secure-VISITOR=v; __Secure-ANON=n; __Host-ADMIN=x; '
                    '__Host-TRANSIT-key=t; __Host-VE-1=e; __Host-SIGNED=g; __Host-SIGNUP-T-1=u; '
                    '__HOST-SESSION=h; __secure-visitor=w; __Host-anything=y; other=1')
            for subdomain in ['outside', 'transact', 'x-proxy']:
                server.received.clear()
                with a.get('/nothing-here', service=subdomain, headers={'Cookie': sent, 'Authorization': 'Bearer b', 'X-Mine': 'kept'}) as reply:
                    status = reply.status_code
                    text = reply.text
                if subdomain == 'transact' and status != 200:
                    # Where the chain has a server for the name, the request is
                    # offered to it first. Whatever comes of that, the origin
                    # server is sent nothing, or the request as below.
                    self.assertEqual(server.received, [], subdomain)
                    continue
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
                                  'wide=1; Domain=%s; Path=/' % root,
                                  'wider=1; Path=/; domain = .%s; HttpOnly' % root]
            for subdomain in ['outside', 'transact']:
                with a.get('/nothing-here', service=subdomain) as reply:
                    if subdomain == 'transact' and reply.status_code != 200:
                        self.assertEqual(reply.raw.headers.getlist('Set-Cookie'), [], subdomain)
                        continue
                    self.assertEqual(reply.status_code, 200, subdomain)
                    self.assertEqual(reply.raw.headers.getlist('Set-Cookie'),
                                     ['site=1; Path=/', 'wide=1; Path=/', 'wider=1; Path=/; HttpOnly'], subdomain)
        finally:
            server.shutdown()
            t.join()
            server.server_close()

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

#!/usr/bin/env python3
"""The HTTP differential of plan T19: the same requests to a C++ psinode and
to the Rust node at the same block, compared.

It is a follower hook of rust/node/psinode-difftest/capture/capture_chain.py
(`--follower-hook <this file>`): the capture calls `run` when the producer
of its `single` scenario has stopped and the follower (a C++ node that
produces nothing) is still running at its head. `run`

1. starts `psinode-http-serve` (the Rust node of this crate) on a new
   database, which installs the node-local services and applies the
   captured chain up to the follower's head,
2. sends every request of the corpus to both nodes over their unix sockets,
   one connection per request unless the case says otherwise,
3. compares status, header fields and body bytes, and
4. writes `<out>/http-exchanges.json` (every request with both answers) and
   `<out>/http-diff.txt` (the differences, and the measurements of the
   limit and timeout cases).

What is not compared, and why:

* `Server` (the C++ sends Beast's version; plan 2.12) and `Date` (neither
  node sends one);
* the order of header fields and the case of their names (plan 2.12);
* the bodies of `/native/admin/perf` and `/native/admin/metrics`
  (process statistics) and of requests marked `volatile` below, each with
  its reason.

Environment: PSINODE_HTTP_SERVE (the Rust binary; default the dev build of
the node workspace), PSINODE_HTTP_SECTIONS (comma-separated subset of
corpus,transactions,watchdog,websocket,limits,timeouts).

Every process started here is stopped by PID before `run` returns, and
every wait has its own timeout.
"""

import json
import os
import socket
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
ROOT = 'psibase.localhost'
# The token service: the app whose host most cases ask (the raw requests
# below name its host in full)
SERVICE = 'tokens'
EXCLUDED_HEADERS = ('server', 'date')


# ---- one exchange ----------------------------------------------------------

def read_response(sock, timeout):
    """One response from the socket: dict with status, headers, body; or
    {'closed': True} if the peer closed first; 'timeout' if nothing came."""
    sock.settimeout(timeout)
    data = b''
    try:
        while b'\r\n\r\n' not in data:
            chunk = sock.recv(65536)
            if not chunk:
                return {'closed': True, 'partial': data.decode('latin-1')} if data else {'closed': True}
            data += chunk
        head, rest = data.split(b'\r\n\r\n', 1)
        lines = head.split(b'\r\n')
        status_line = lines[0].decode('latin-1')
        headers = []
        for line in lines[1:]:
            name, _, value = line.partition(b':')
            headers.append([name.decode('latin-1'), value.strip().decode('latin-1')])
        length = None
        for name, value in headers:
            if name.lower() == 'content-length':
                length = int(value)
        status = int(status_line.split(' ')[1])
        if length is None:
            if status == 101:
                return {'status': status, 'status_line': status_line, 'headers': headers, 'body': '',
                        'rest': rest.hex()}
            # until close
            while True:
                chunk = sock.recv(65536)
                if not chunk:
                    break
                rest += chunk
        else:
            while len(rest) < length:
                chunk = sock.recv(65536)
                if not chunk:
                    break
                rest += chunk
        return {'status': status, 'status_line': status_line, 'headers': headers,
                'body': rest[:length if length is not None else len(rest)].hex(),
                'extra': rest[length:].hex() if length is not None and len(rest) > length else ''}
    except socket.timeout:
        return {'timeout': True, 'partial': data.decode('latin-1')}
    except OSError:
        # reset, broken pipe, not connected: the peer closed
        return {'closed': True, 'reset': True}


def exchange(path, raw, timeout=30):
    """Sends `raw` on a new connection and reads one response."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    try:
        s.connect(path)
        try:
            s.sendall(raw)
        except socket.timeout:
            return {'timeout': True, 'sending': True}
        except OSError:
            # The node closed while this was still sending.
            pass
        return read_response(s, timeout)
    finally:
        s.close()


def request(method, target, host, headers=(), body=b'', version='1.1'):
    lines = ['%s %s HTTP/%s' % (method, target, version)]
    if host is not None:
        lines.append('Host: ' + host)
    for name, value in headers:
        lines.append('%s: %s' % (name, value))
    if body or method in ('POST', 'PUT'):
        lines.append('Content-Length: %d' % len(body))
    return ('\r\n'.join(lines) + '\r\n\r\n').encode('latin-1') + body


def without_times(value):
    """A transaction trace without the time each action took."""
    if isinstance(value, dict):
        return {k: without_times(v) for k, v in value.items() if k != 'totalTime'}
    if isinstance(value, list):
        return [without_times(v) for v in value]
    return value


def normalized(resp, volatile=False, own=None, trace=False):
    """What is compared of a response. volatile: not the body. own: a text
    that names the node itself (its socket path), replaced. trace: the body
    is the reply of a push (a PushReply, which holds a transaction trace),
    compared without the trace's times."""
    if 'status' not in resp:
        return {k: v for k, v in resp.items() if k in ('closed', 'timeout')}
    headers = sorted([n.lower(), v] for n, v in resp['headers'] if n.lower() not in EXCLUDED_HEADERS)
    body = resp['body']
    length = True
    if own:
        body = bytes.fromhex(body).replace(own.encode(), b'<own socket>').hex()
        length = False
    if trace:
        try:
            body = json.dumps(without_times(json.loads(bytes.fromhex(body))), sort_keys=True)
            length = False
        except ValueError:
            pass
    out = {'status': resp['status'], 'headers': headers, 'body': body}
    if volatile:
        out['body'] = None
        length = False
    if not length:
        out['headers'] = [h for h in headers if h[0] != 'content-length']
    return out


# ---- the corpus --------------------------------------------------------------

SERVICES = ['accounts', 'auth-any', 'auth-sig', 'auth-delegate', SERVICE, 'nft', 'producers',
            'transact', 'transact+1', 'setcode', 'packages', 'sites', 'explorer', 'events', 'invite',
            'staged-tx', 'common-api', 'homepage', 'supervisor', 'chainmail', 'cpu-limit', 'virtual-server',
            'x-admin', 'x-http', 'x-peers', 'x-packages', 'x-transact', 'x-run', 'x-db', 'x-sites', 'x-usage',
            'alice', 'loopercap', 'nosuchsvc']

GRAPHQL = {
    'accounts': ['{ getAccount(accountName: "alice") { accountNum authService } }',
                 '{ getAccount(accountName: "nobodyhere") { accountNum } }'],
    SERVICE: ['{ token(tokenId: 1) { id precision } }',
              '{ address(tokenId: 1, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0") { amount } }',
              '{ nosuchfield }', '{ token(tokenId: 1) { id '],
    # (asked as nobody, as every case here is: the producers' queries
    # answer an account that is signed in, so what the two nodes are
    # compared on is the refusal, through `http`'s own /graphql for a
    # service that publishes a pql schema)
    'producers': ['{ network { producers { account } pending { producers { account } } } }'],
    'explorer': ['{ blocks(last: 3) { edges { node { header { blockNum previous producer } } } } }',
                 '{ __schema { queryType { name } } }'],
    'auth-sig': ['{ account(name: "alice") { account } }'],
    'packages': ['{ installed(first: 50) { edges { node { name version } } } }'],
    'transact': ['{ __typename }'],
    'events': ['{ __typename }'],
    'sites': ['{ __typename }'],
    'staged-tx': ['{ __typename }'],
    'x-peers': ['{ __typename }', '{ peers { id } }'],
    'x-packages': ['{ __typename }', '{ installed(first: 50) { edges { node { name version } } } }'],
    'x-admin': ['{ __typename }'],
}


def corpus():
    """(name, raw request bytes, options). Options: volatile (reason)."""
    cases = []

    def add(name, method, target, service=None, headers=(), body=b'', host=None, version='1.1', **opts):
        if host is None:
            host = ROOT if service is None else '%s.%s' % (service, ROOT)
        elif host is False:
            host = None
        cases.append((name, request(method, target, host, headers, body, version), opts))

    JSON = [('Content-Type', 'application/json')]

    # -- the native endpoints (handle_request.cpp:716-870)
    add('native status', 'GET', '/native/admin/status', 'x-admin')
    add('native status, HTTP/1.0', 'GET', '/native/admin/status', 'x-admin', version='1.0')
    add('native status, HTTP/1.0 keep-alive', 'GET', '/native/admin/status', 'x-admin',
        headers=[('Connection', 'keep-alive')], version='1.0')
    add('native status, Connection: close', 'GET', '/native/admin/status', 'x-admin', headers=[('Connection', 'close')])
    add('native status, POST', 'POST', '/native/admin/status', 'x-admin')
    add('native status, HEAD', 'HEAD', '/native/admin/status', 'x-admin')
    add('native status, query string', 'GET', '/native/admin/status?x=1', 'x-admin')
    add('native status on the root host', 'GET', '/native/admin/status')
    add('native status on a chain service host', 'GET', '/native/admin/status', 'transact')
    add('native status on another local host', 'GET', '/native/admin/status', 'x-peers')
    add('native status on an unknown host', 'GET', '/native/admin/status', host='x-admin.example.com')
    add('native perf', 'GET', '/native/admin/perf', 'x-admin', volatile='process statistics')
    add('native perf, POST', 'POST', '/native/admin/perf', 'x-admin')
    add('native metrics', 'GET', '/native/admin/metrics', 'x-admin', volatile='process statistics')
    add('native metrics, POST', 'POST', '/native/admin/metrics', 'x-admin')
    add('native keys', 'GET', '/native/admin/keys', 'x-admin')
    add('native keys, DELETE', 'DELETE', '/native/admin/keys', 'x-admin')
    add('native keys, POST text/plain', 'POST', '/native/admin/keys', 'x-admin',
        headers=[('Content-Type', 'text/plain')], body=b'{}')
    add('native keys, POST without Content-Type', 'POST', '/native/admin/keys', 'x-admin', body=b'{}')
    add('native keys/devices', 'GET', '/native/admin/keys/devices', 'x-admin')
    add('native keys/devices, POST', 'POST', '/native/admin/keys/devices', 'x-admin')
    add('native keys/unlock, GET', 'GET', '/native/admin/keys/unlock', 'x-admin')
    add('native keys/unlock, POST text/plain', 'POST', '/native/admin/keys/unlock', 'x-admin',
        headers=[('Content-Type', 'text/plain')], body=b'x')
    add('native keys/lock, GET', 'GET', '/native/admin/keys/lock', 'x-admin')
    add('native keys/lock, POST text/plain', 'POST', '/native/admin/keys/lock', 'x-admin',
        headers=[('Content-Type', 'text/plain')], body=b'x')
    add('native push_boot, GET', 'GET', '/native/admin/push_boot', 'x-admin')
    add('native push_boot, POST application/json', 'POST', '/native/admin/push_boot', 'x-admin', headers=JSON, body=b'[]')
    add('native push_boot, cross origin', 'POST', '/native/admin/push_boot', 'x-admin',
        headers=[('Content-Type', 'application/octet-stream'), ('Origin', 'http://evil.example')], body=b'\x00')
    add('native push_boot, same origin', 'POST', '/native/admin/push_boot', 'x-admin',
        headers=[('Content-Type', 'application/octet-stream'), ('Origin', 'http://x-admin.' + ROOT)], body=b'\xff' * 9)
    add('native push_boot, garbage', 'POST', '/native/admin/push_boot', 'x-admin',
        headers=[('Content-Type', 'application/octet-stream')], body=b'\xff' * 9)
    add('native push_boot, no Content-Type', 'POST', '/native/admin/push_boot', 'x-admin', body=b'\xff' * 9)
    add('native log without upgrade', 'GET', '/native/admin/log', 'x-admin')
    add('native unknown', 'GET', '/native/admin/nothing', 'x-admin')
    add('native unknown, POST', 'POST', '/native/admin/nothing', 'x-admin', headers=JSON, body=b'{}')
    add('native root', 'GET', '/native/', 'x-admin')
    add('native without slash', 'GET', '/native', 'x-admin')
    add('native other', 'GET', '/native/other/status', 'x-admin')

    # -- the root host and /common
    # A site's files are kept in Files, compressed, and sent as stored to a
    # client that takes Brotli; one that does not is told so (406). Both are
    # compared: the file's bytes as sent, and the refusal.
    BROTLI = [('Accept-Encoding', 'br')]
    add('root /', 'GET', '/', headers=BROTLI)
    add('root /, HEAD', 'HEAD', '/', headers=BROTLI)
    add('root /index.html', 'GET', '/index.html', headers=BROTLI)
    add('root /, no Brotli', 'GET', '/')
    add('root /, HEAD, no Brotli', 'HEAD', '/')
    add('root /index.html, no Brotli', 'GET', '/index.html')
    for target in ['/common/rootdomain', '/common/thisservice', '/common/tapos/head', '/common/common-lib.js',
                   '/common/chainid', '/common/nosuch', '/common/', '/common']:
        add('root %s' % target, 'GET', target, headers=BROTLI)
        add('%s %s' % (SERVICE, target), 'GET', target, SERVICE, headers=BROTLI)
        add('x-admin %s' % target, 'GET', target, 'x-admin', headers=BROTLI)
    for host in [None, SERVICE, 'x-admin']:
        add('%s /common/common-lib.js, no Brotli' % (host or 'root'), 'GET', '/common/common-lib.js', host)
    add('common pack/Transaction, malformed', 'POST', '/common/pack/Transaction', SERVICE, headers=JSON, body=b'{')
    add('common pack/SignedTransaction, empty object', 'POST', '/common/pack/SignedTransaction', SERVICE,
        headers=JSON, body=b'{}')

    # -- every service: /, a missing file, its GraphQL endpoint
    for service in SERVICES:
        add('%s /' % service, 'GET', '/', service)
        add('%s /nosuchfile.txt' % service, 'GET', '/nosuchfile.txt', service)
        add('%s GET /graphql' % service, 'GET', '/graphql', service)
        add('%s POST /graphql __typename' % service, 'POST', '/graphql', service,
            headers=[('Content-Type', 'application/graphql')], body=b'{ __typename }')
        add('%s /action_templates' % service, 'GET', '/action_templates', service)
    for service, queries in GRAPHQL.items():
        for i, query in enumerate(queries):
            add('%s graphql %d (json)' % (service, i), 'POST', '/graphql', service, headers=JSON,
                body=json.dumps({'query': query}).encode())
            add('%s graphql %d (graphql)' % (service, i), 'POST', '/graphql', service,
                headers=[('Content-Type', 'application/graphql')], body=query.encode())
    add('token service graphql by GET', 'GET', '/graphql?query=%7B%20__typename%20%7D', SERVICE)
    add('token service graphql, malformed JSON', 'POST', '/graphql', SERVICE, headers=JSON, body=b'{"query": ')
    add('token service graphql, JSON without query', 'POST', '/graphql', SERVICE, headers=JSON, body=b'{}')
    add('token service graphql, wrong content type', 'POST', '/graphql', SERVICE,
        headers=[('Content-Type', 'text/plain')], body=b'{ __typename }')
    add('token service graphql, empty body', 'POST', '/graphql', SERVICE, headers=JSON)

    # -- pack_action and schema helpers
    add('accounts pack_action/newAccount', 'POST', '/pack_action/newAccount', 'accounts', headers=JSON,
        body=json.dumps({'name': 'zed', 'authService': 'auth-any', 'mode': 2}).encode())
    add('accounts pack_action/newAccount, malformed', 'POST', '/pack_action/newAccount', 'accounts', headers=JSON, body=b'{"name":')
    add('accounts pack_action/newAccount, missing member', 'POST', '/pack_action/newAccount', 'accounts', headers=JSON, body=b'{}')
    add('accounts pack_action/nosuch', 'POST', '/pack_action/nosuch', 'accounts', headers=JSON, body=b'{}')
    add('accounts pack_action/newAccount by GET', 'GET', '/pack_action/newAccount', 'accounts')
    for service in [SERVICE, 'accounts', 'transact', 'nosuchsvc']:
        add('packages /schema?service=%s' % service, 'GET', '/schema?service=%s' % service, 'packages')
        add('%s /schema' % service, 'GET', '/schema', service)

    # -- static content, with what a browser sends
    BROWSER = [('Accept', 'text/html,application/xhtml+xml'), ('Accept-Encoding', 'gzip, deflate, br'),
               ('Sec-Fetch-Dest', 'document'), ('Sec-Fetch-Mode', 'navigate'), ('Sec-Fetch-Site', 'none')]
    for service in ['homepage', 'supervisor', 'x-admin', 'explorer', SERVICE, 'docs', 'chainmail']:
        add('%s / as a browser' % service, 'GET', '/', service, headers=BROWSER)
    add('x-admin /index.html', 'GET', '/index.html', 'x-admin')
    add('x-admin /favicon.svg', 'GET', '/favicon.svg', 'x-admin')
    add('x-admin /psibase.svg, gzip', 'GET', '/psibase.svg', 'x-admin', headers=[('Accept-Encoding', 'gzip')])
    add('x-admin /config', 'GET', '/config', 'x-admin', own=True)
    add('x-admin /services', 'GET', '/services', 'x-admin')
    add('x-admin /nosuch', 'GET', '/nosuch', 'x-admin')
    add('x-peers /peers', 'GET', '/peers', 'x-peers')
    add('x-packages /packages', 'GET', '/packages', 'x-packages')
    add('x-http /', 'GET', '/', 'x-http')

    # -- hosts
    add('no Host header', 'GET', '/', host=False)
    add('no Host header, HTTP/1.0', 'GET', '/common/rootdomain', host=False, version='1.0')
    add('unknown root host', 'GET', '/', host='example.com')
    add('unknown root host, service', 'GET', '/', host=SERVICE + '.example.com')
    add('root host with a port', 'GET', '/common/rootdomain', host=ROOT + ':8080')
    add('service host with a port', 'GET', '/common/thisservice', host='%s.%s:8080' % (SERVICE, ROOT))
    add('host in upper case', 'GET', '/common/thisservice', host=SERVICE.upper() + '.' + ROOT.upper())
    add('two-level subdomain', 'GET', '/', host='a.' + SERVICE + '.' + ROOT)
    add('empty Host', 'GET', '/', host='')
    add('Host that is not UTF-8', 'GET', '/', host='tok\xffens.' + ROOT)
    add('Content-Type that is not UTF-8', 'POST', '/graphql', SERVICE, headers=[('Content-Type', 'text/\xff')], body=b'x')
    add('absolute-form target', 'GET', 'http://%s.%s/common/thisservice' % (SERVICE, ROOT), host='ignored.example')
    add('absolute-form target, https, userinfo', 'GET', 'https://u:p@%s.%s/common/thisservice' % (SERVICE, ROOT), host=ROOT)
    add('absolute-form target without a path', 'GET', 'http://%s.%s' % (SERVICE, ROOT), host=ROOT)
    add('asterisk-form', 'OPTIONS', '*', SERVICE)
    add('target that is neither', 'GET', SERVICE + '/x', SERVICE)
    add('authority-form', 'CONNECT', '%s.%s:80' % (SERVICE, ROOT), SERVICE)

    # -- methods
    for method in ['PUT', 'DELETE', 'OPTIONS', 'HEAD', 'PATCH', 'TRACE', 'FOO', 'get']:
        add('%s /common/thisservice' % method, method, '/common/thisservice', SERVICE)
        add('%s /native/admin/status' % method, method, '/native/admin/status', 'x-admin')

    # -- CORS: a page of one service asks another
    add('preflight from a sibling', 'OPTIONS', '/graphql', SERVICE,
        headers=[('Origin', 'http://accounts.' + ROOT), ('Access-Control-Request-Method', 'POST'),
                 ('Access-Control-Request-Headers', 'content-type, authorization')])
    add('query from a sibling', 'POST', '/graphql', SERVICE,
        headers=[('Origin', 'http://accounts.' + ROOT), ('Content-Type', 'application/graphql')], body=b'{ __typename }')
    add('query from a stranger', 'POST', '/graphql', SERVICE,
        headers=[('Origin', 'http://evil.example'), ('Content-Type', 'application/graphql')], body=b'{ __typename }')
    add('query from a sibling to a local service', 'GET', '/peers', 'x-peers', headers=[('Origin', 'http://accounts.' + ROOT)])
    add('query with Origin null', 'GET', '/common/thisservice', SERVICE, headers=[('Origin', 'null')])
    add('private header is not forwarded', 'GET', '/common/thisservice', SERVICE, headers=[('Proxy-Authorization', 'Basic eDp5')])
    add('cookies and authorization', 'GET', '/common/thisservice', SERVICE,
        headers=[('Cookie', '__Host-SESSION=abc'), ('Authorization', 'Bearer abc')])

    # -- transactions refused before they run
    OCTET = [('Content-Type', 'application/octet-stream')]
    add('push_transaction, empty', 'POST', '/push_transaction', 'transact', headers=OCTET)
    add('push_transaction, garbage', 'POST', '/push_transaction', 'transact', headers=OCTET, body=b'\xff' * 40)
    add('push_transaction, JSON', 'POST', '/push_transaction', 'transact', headers=JSON, body=b'{}')
    add('push_transaction by GET', 'GET', '/push_transaction', 'transact')
    # RTransact, which answers push_transaction for the host `transact`, is the
    # account transact+1 (it was r-transact): its own host
    add('push_transaction on transact+1', 'POST', '/push_transaction', 'transact+1', headers=OCTET, body=b'\x00')
    add('login without a token', 'POST', '/login', 'transact', headers=JSON, body=b'{}')
    add('logout', 'POST', '/logout', 'transact')
    return cases


# ---- the Rust node -------------------------------------------------------------

class RustNode:
    def __init__(self, work, out, build, head, hosts, log, config=None, extra=(), peer=None):
        self.dir = os.path.join(work, 'rust-http')
        self.sock = os.path.join(work, 'rust-http.sock')
        self.log_path = log
        self.dump = os.path.join(out, 'rust.subjective.dump')
        self.unified = os.environ.get('PSINODE_HTTP_RS')
        if self.unified:
            # The node binary: it gets the chain from the C++ follower as a
            # peer, not from the capture's files, and serves while it runs.
            import shutil
            shutil.rmtree(self.dir, ignore_errors=True)
            if os.path.exists(self.sock):
                os.remove(self.sock)
            os.makedirs(self.dir)
            if config:
                shutil.copy(config, os.path.join(self.dir, 'config'))
            env = dict(os.environ)
            env['PSINODE_RS_PREFIX'] = build
            artifacts = '/tmp/psinode-rs-fixtures-cache/rust-artifacts'
            os.makedirs(artifacts, exist_ok=True)
            args = [self.unified, self.dir, '-l', self.sock, '--insecure-test-mode']
            for host in hosts:
                args += ['--host', host]
            args += list(extra) + ['--artifacts', artifacts, '--reconnect-seconds', '2']
            self.head = head
            self.logfile = open(log, 'w')
            self.args, self.env, self.peer = args, env, peer
            self.child = subprocess.Popen(args + ['--peer', peer], env=env, stdin=subprocess.DEVNULL,
                                          stdout=subprocess.DEVNULL, stderr=self.logfile)
            return
        binary = os.environ.get('PSINODE_HTTP_SERVE',
                                os.path.join(REPO, 'rust', 'node', 'target', 'debug', 'psinode-http-serve'))
        if not os.path.exists(binary):
            raise Exception('%s not found: cargo build -p psinode-http in rust/node' % binary)
        env = dict(os.environ)
        env.update({
            'PSINODE_HTTP_PREFIX': build,
            'PSINODE_HTTP_REPLAY': '%s:%s' % (os.path.join(out, 'a.snapshot'), os.path.join(out, 'tap-a.p2pcap')),
            'PSINODE_HTTP_UNTIL': str(head),
            'PSINODE_HTTP_ARTIFACTS': '/tmp/psinode-rs-fixtures-cache/rust-artifacts',
            'PSINODE_HTTP_DUMP': self.dump,
        })
        os.makedirs(env['PSINODE_HTTP_ARTIFACTS'], exist_ok=True)
        # The follower's configuration file and options, so that what the
        # services publish of the configuration is the same.
        import shutil
        shutil.rmtree(self.dir, ignore_errors=True)
        if os.path.exists(self.sock):
            os.remove(self.sock)
        os.makedirs(self.dir)
        if config:
            shutil.copy(config, os.path.join(self.dir, 'config'))
        args = [binary, self.dir, '-l', self.sock]
        for host in hosts:
            args += ['--host', host]
        args += extra
        self.logfile = open(log, 'w')
        # Its standard input is a pipe this process holds: if this process
        # dies, the node sees the end of it and stops.
        self.child = subprocess.Popen(args, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                      stderr=self.logfile)

    def wait_listening(self, timeout):
        import select
        deadline = time.time() + timeout
        if self.unified:
            # Serving, and at the follower's head.
            last = None
            while time.time() < deadline:
                if self.child.poll() is not None:
                    raise Exception('the Rust node exited with %s; see %s' % (self.child.returncode, self.log_path))
                if os.path.exists(self.sock):
                    try:
                        resp = exchange(self.sock, request('GET', '/native/admin/rs/status', 'x-admin.' + ROOT), 20)
                        last = json.loads(bytes.fromhex(resp['body']))['head']['blockNum']
                        if last >= self.head and self.peer and os.environ.get('PSINODE_HTTP_RS_KEEP_PEER'):
                            return
                        if last >= self.head and self.peer:
                            # It has the chain. Started again without the
                            # peer, so that neither node has a peer while
                            # they are compared (x-peers on the Rust node
                            # does not know the node's own connections, and
                            # the C++ node would list the Rust node).
                            self.child.terminate()
                            self.child.wait(timeout=20)
                            os.remove(self.sock) if os.path.exists(self.sock) else None
                            self.peer = None
                            self.child = subprocess.Popen(self.args, env=self.env, stdin=subprocess.DEVNULL,
                                                          stdout=subprocess.DEVNULL, stderr=self.logfile)
                            time.sleep(1.0)
                            continue
                        if last >= self.head:
                            return
                    except Exception:
                        pass
                time.sleep(0.5)
            raise Exception('the Rust node did not reach block %s within %d s (at %s); see %s'
                            % (self.head, timeout, last, self.log_path))
        line = b''
        while time.time() < deadline:
            if self.child.poll() is not None:
                raise Exception('the Rust node exited with %s; see %s' % (self.child.returncode, self.log_path))
            ready, _, _ = select.select([self.child.stdout], [], [], 0.5)
            if ready:
                chunk = os.read(self.child.stdout.fileno(), 4096)
                line += chunk
                if b'listening' in line:
                    return
        raise Exception('the Rust node did not start serving within %d s; see %s' % (timeout, self.log_path))

    def stop(self):
        if self.child.poll() is None:
            self.child.terminate()
            try:
                self.child.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()
        self.logfile.close()


# ---- sections ----------------------------------------------------------------

def compare(name, raw, opts, cpp_sock, rust_sock, results, timeout=30):
    cpp = exchange(cpp_sock, raw, timeout)
    rust = exchange(rust_sock, raw, timeout)
    volatile = opts.get('volatile')
    trace = opts.get('trace', False)
    own = opts.get('own', False)
    equal = (normalized(cpp, volatile, cpp_sock if own else None, trace) ==
             normalized(rust, volatile, rust_sock if own else None, trace))
    how = volatile or ('the node\'s own socket path replaced' if own else None) or \
        ('a transaction trace: without the times of its actions' if trace else None)
    results.append({'name': name, 'request': raw.hex(), 'cpp': cpp, 'rust': rust, 'equal': equal,
                    'volatile': how})
    return equal


def describe(resp):
    if 'sequence' in resp:
        return '\n      ' + '\n      '.join(json.dumps(x) for x in resp['sequence'])
    if 'status' not in resp:
        return json.dumps({k: v for k, v in resp.items()})
    body = bytes.fromhex(resp['body'])
    headers = sorted([n.lower(), v] for n, v in resp['headers'] if n.lower() not in EXCLUDED_HEADERS)
    return '%d %s\n      body (%d bytes): %r' % (resp['status'], headers, len(body), body[:300])


def transactions(capture, b):
    """Transactions that are refused before inclusion: (name, packed)."""
    import psibase
    cases = []

    def trx(actions, claims=()):
        return psibase.Transaction(b.get_tapos(), list(actions), list(claims))

    def packed(t, proofs=None):
        if proofs is not None:
            t = psibase.SignedTransaction(b.pack_transaction(t), list(proofs))
        return b.pack_signed_transaction(t)

    def own(account):
        return {'trustee': account, 'beneficiary': account, 'kind': 0, 'tag': '0'}

    # A claim for 33 zero bytes, which are no key. It names the code that
    # checks a secp256k1 key by the hash this chain's node gives for it now.
    code_hash = b.checkers().get(psibase.AccountNumber.parse('verify-k1'))
    if code_hash is None:
        raise Exception("this chain's node lists no code for `verify-k1`: no claim can name it")
    claim = {'verifier': code_hash.hex(), 'rawData': '00' * 33}
    nosuch = psibase.Action('alice', SERVICE, 'nosuchmethod', rawData=b'')
    cases.append(('claim without proof (RTransact: proofs and claims must have same size)',
                  packed(trx([nosuch], [claim]), [])))
    cases.append(('proof without claim', packed(trx([nosuch]), [b'\x11' * 64])))
    cases.append(('action on a missing service', packed(trx([psibase.Action('alice', 'missingsvc', 'frob', rawData=b'')]))))
    cases.append(('missing method', packed(trx([nosuch]))))
    cases.append(('insufficient balance',
                  packed(trx([psibase.Action('carolcapa', SERVICE, 'transfer',
                                             {'token_id': 1, 'from': own('carolcapa'), 'to': own('bob'),
                                              'amount': {'value': 1000000000000}, 'memo': 'too much',
                                              'data': '', 'flags': 0, 'terms': 0})]))))
    cases.append(('unknown sender', packed(trx([psibase.Action('nobodyhere', SERVICE, 'transfer', rawData=b'')]))))
    cases.append(('bad signature', packed(trx([nosuch], [claim]), [b'\x11' * 64])))
    cases.append(('no actions', packed(trx([]))))
    expired = psibase.Transaction(b.get_tapos(), [nosuch], [])
    return cases, expired


def run(capture, scenario, a, b, out, heads):
    report = []
    results = []
    measurements = {}
    sections = os.environ.get('PSINODE_HTTP_SECTIONS', 'corpus,transactions,watchdog,websocket,limits,timeouts').split(',')
    head = heads['b']
    if head is None:
        raise Exception('the follower has no head')
    if heads['a'] is None or heads['a']['blockNum'] != head['blockNum']:
        report.append('note: the producer stopped at block %s and the follower is at %s; the Rust node is '
                      'given the chain up to the follower\'s head' % (heads['a'] and heads['a']['blockNum'], head['blockNum']))
    work = os.path.join(capture.work, scenario)
    rust = RustNode(work, out, capture.build, head['blockNum'], [b.hostname, ROOT],
                    os.path.join(out, 'logs', 'rust-http.log'), config=os.path.join(b.dir, 'config'),
                    extra=['--p2p'] if b.p2p else [], peer=b.socketpath)
    try:
        t = time.time()
        rust.wait_listening(int(os.environ.get('PSINODE_HTTP_START_TIMEOUT', '420')))
        report.append('the Rust node applied %d blocks and served after %.1f s' % (head['blockNum'] - 1, time.time() - t))
        cpp_sock, rust_sock = b.socketpath, rust.sock

        # The C++ node must still be where it was.
        now = capture.head(b)
        if now is None or now['blockNum'] != head['blockNum']:
            raise Exception('the follower moved from block %s to %s' % (head['blockNum'], now and now['blockNum']))

        if 'corpus' in sections:
            for name, raw, opts in corpus():
                compare(name, raw, opts, cpp_sock, rust_sock, results)

        if 'transactions' in sections:
            cases, _ = transactions(capture, b)
            for name, packed in cases:
                # A transaction that fails its trial run is answered at
                # once, whichever level it was to wait for (outcome
                # trial_failed: packages/system/Transact/PUSH-LEVELS.md).
                for wait_for, timeout in (('block', 40), ('final', 40)):
                    raw = request('POST', '/push_transaction?wait_for=%s' % wait_for, 'transact.' + ROOT,
                                  [('Content-Type', 'application/octet-stream')], packed)
                    compare('push_transaction (%s): %s' % (wait_for, name), raw, {'trace': True},
                            cpp_sock, rust_sock, results, timeout=timeout)

        if 'watchdog' in sections:
            import psibase
            loop = psibase.Transaction(b.get_tapos(), [psibase.Action('loopercap', 'loopercap', 'run', rawData=b'')], [])
            raw = request('POST', '/push_transaction?wait_for=block', 'transact.' + ROOT,
                          [('Content-Type', 'application/octet-stream')], b.pack_signed_transaction(loop))
            for which, sock in (('cpp', cpp_sock), ('rust', rust_sock)):
                t = time.time()
                resp = exchange(sock, raw, 60)
                measurements['endless loop through push_transaction, %s' % which] = {
                    'seconds': round(time.time() - t, 3), 'answer': describe(resp)}
            compare('push_transaction: endless loop', raw, {'trace': True}, cpp_sock, rust_sock, results, timeout=60)

        if 'websocket' in sections:
            websockets(capture, cpp_sock, rust_sock, results, measurements)
        if 'limits' in sections:
            limits(cpp_sock, rust_sock, results, measurements)
        if 'timeouts' in sections:
            timeouts(cpp_sock, rust_sock, measurements)

        # Both must still answer.
        for which, sock in (('cpp', cpp_sock), ('rust', rust_sock)):
            resp = exchange(sock, request('GET', '/native/admin/status', 'x-admin.' + ROOT), 20)
            if resp.get('status') != 200:
                report.append('AFTER THE RUN %s does not answer: %r' % (which, resp))
    finally:
        rust.stop()
        different = [r for r in results if not r['equal']]
        report.append('%d requests, %d equal, %d different' % (len(results), len(results) - len(different), len(different)))
        volatile = [r for r in results if r['volatile']]
        report.append('%d of them not compared byte for byte:' % len(volatile))
        for r in volatile:
            report.append('  %s: %s' % (r['name'], r['volatile']))
        for r in different:
            report.append('DIFFERENT: %s\n  request: %r\n  C++:  %s\n  Rust: %s' % (
                r['name'], bytes.fromhex(r['request'])[:300], describe(r['cpp']), describe(r['rust'])))
        report.append('measurements:')
        for k, v in measurements.items():
            report.append('  %s: %s' % (k, json.dumps(v)))
        with open(os.path.join(out, 'http-exchanges.json'), 'w') as f:
            json.dump({'root': ROOT, 'head': head, 'results': results, 'measurements': measurements}, f, indent=1)
        with open(os.path.join(out, 'http-diff.txt'), 'w') as f:
            f.write('\n'.join(report) + '\n')
        print('\n'.join('    ' + line for line in report[:12]), flush=True)
    if any(not r['equal'] for r in results):
        raise Exception('%d of %d HTTP exchanges differ; see %s' % (
            sum(1 for r in results if not r['equal']), len(results), os.path.join(out, 'http-diff.txt')))
    return True


# ---- WebSockets --------------------------------------------------------------

def ws_frame(opcode, payload, fin=True):
    import struct
    head = bytes([(0x80 if fin else 0) | opcode])
    mask = b'\x12\x34\x56\x78'
    n = len(payload)
    if n < 126:
        head += bytes([0x80 | n])
    elif n < 65536:
        head += bytes([0x80 | 126]) + struct.pack('>H', n)
    else:
        head += bytes([0x80 | 127]) + struct.pack('>Q', n)
    return head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload))


class WsClient:
    """A WebSocket client over a unix socket, with a fixed key so that two
    servers give the same handshake reply."""
    def __init__(self, path, host, target, timeout=20, extra=()):
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.settimeout(timeout)
        self.s.connect(path)
        self.buf = b''
        lines = ['GET %s HTTP/1.1' % target, 'Host: ' + host, 'Upgrade: websocket', 'Connection: Upgrade',
                 'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==', 'Sec-WebSocket-Version: 13']
        lines += ['%s: %s' % h for h in extra]
        self.s.sendall(('\r\n'.join(lines) + '\r\n\r\n').encode())
        self.handshake = read_response(self.s, timeout)
        self.buf = bytes.fromhex(self.handshake.get('rest', '')) if self.handshake.get('status') == 101 else b''

    def _need(self, n):
        while len(self.buf) < n:
            chunk = self.s.recv(65536)
            if not chunk:
                raise EOFError()
            self.buf += chunk
        out, self.buf = self.buf[:n], self.buf[n:]
        return out

    def recv(self):
        """One message: (opcode, payload), fragments joined; pings answered."""
        import struct
        opcode, payload = None, b''
        while True:
            b0, b1 = self._need(2)
            n = b1 & 0x7f
            if n == 126:
                n = struct.unpack('>H', self._need(2))[0]
            elif n == 127:
                n = struct.unpack('>Q', self._need(8))[0]
            if b1 & 0x80:
                raise Exception('a server frame is masked')
            data = self._need(n)
            op = b0 & 0x0f
            if op == 9:
                self.s.sendall(ws_frame(10, data))
                continue
            if op == 10:
                continue
            if op == 8:
                return (8, data)
            if op != 0:
                opcode = op
            payload += data
            if b0 & 0x80:
                return (opcode, payload)

    def send(self, opcode, payload, fin=True):
        self.s.sendall(ws_frame(opcode, payload, fin))

    def close(self):
        self.s.close()


def websockets(capture, cpp_sock, rust_sock, results, measurements):
    """The echo service of the C++ test packages (WSEcho.psi, used by
    programs/psinode/tests/test_websocket.py), installed on both nodes
    through x-admin as the Python tests install it; then the same messages
    to both and the sequences of what comes back compared."""
    import zipfile
    package = os.path.join(capture.build, 'test-packages', 'WSEcho.psi')
    if not os.path.exists(package):
        measurements['websocket'] = 'skipped: %s not found' % package
        return
    with zipfile.ZipFile(package) as z:
        code = z.read('service/x-echo.wasm')
        info = json.loads(z.read('service/x-echo.json'))
    flags = ''.join('%s%s=1' % ('?' if i == 0 else '&', f) for i, f in enumerate(info.get('flags', [])))
    install = []
    if info.get('server'):
        install.append(('install WSEcho: register_server', request(
            'POST', '/register_server', 'x-http.' + ROOT, [('Content-Type', 'application/json')],
            json.dumps({'service': 'x-echo', 'server': info['server']}).encode())))
    install.append(('install WSEcho: PUT /services/x-echo%s' % flags, request(
        'PUT', '/services/x-echo' + flags, 'x-admin.' + ROOT, [('Content-Type', 'application/wasm')], code)))
    for name, raw in install:
        compare(name, raw, {'section': 'websocket'}, cpp_sock, rust_sock, results, timeout=60)

    def session(sock, script):
        seen = []
        try:
            ws = WsClient(sock, 'x-echo.' + ROOT, '/echo')
        except Exception as e:
            return [['connect failed', repr(e)]]
        hs = ws.handshake
        seen.append(['handshake', hs.get('status'),
                     sorted([n.lower(), v] for n, v in hs.get('headers', []) if n.lower() not in EXCLUDED_HEADERS)])
        if hs.get('status') != 101:
            seen.append(['body', hs.get('body')])
            ws.close()
            return seen
        try:
            for step in script:
                if step[0] == 'send':
                    ws.send(step[1], step[2], *step[3:])
                elif step[0] == 'recv':
                    op, data = ws.recv()
                    seen.append(['message', op, len(data), __import__('hashlib').sha256(data).hexdigest()[:16],
                                 data[:40].decode('latin-1')])
        except EOFError:
            seen.append(['closed'])
        except socket.timeout:
            seen.append(['timeout'])
        ws.close()
        return seen

    big = bytes(range(256)) * 300
    scripts = {
        'text messages echoed': [x for m in [b'lorem', b'ipsum', b'dolor', b'sit', b'amet']
                                 for x in (('send', 1, m), ('recv',))],
        'binary, empty and large messages': [('send', 2, b'\x00\x01\x02'), ('recv',), ('send', 1, b''), ('recv',),
                                             ('send', 2, big), ('recv',), ('send', 1, b'x' * 70000), ('recv',)],
        'a fragmented message': [('send', 1, b'frag', False), ('send', 0, b'ment', False), ('send', 0, b'ed', True), ('recv',)],
        'a ping between messages': [('send', 1, b'a'), ('recv',), ('send', 9, b'p'), ('send', 1, b'b'), ('recv',)],
        'two messages before reading': [('send', 1, b'one'), ('send', 1, b'two'), ('recv',), ('recv',)],
        'close from the client': [('send', 1, b'bye'), ('recv',), ('send', 8, b'\x03\xe8'), ('recv',)],
    }
    for name, script in scripts.items():
        cpp = session(cpp_sock, script)
        rust = session(rust_sock, script)
        results.append({'name': 'websocket: ' + name, 'request': b''.hex(), 'cpp': {'sequence': cpp},
                        'rust': {'sequence': rust}, 'equal': cpp == rust, 'volatile': None})
    # An upgrade request where no service takes it, and one with a wrong version.
    for name, host, target in [('upgrade on a path that is not a WebSocket', 'x-admin.' + ROOT, '/config'),
                               ('upgrade on an unknown service', 'nosuchsvc.' + ROOT, '/'),
                               ('upgrade on the native status endpoint', 'x-admin.' + ROOT, '/native/admin/status')]:
        raw = ('GET %s HTTP/1.1\r\nHost: %s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n'
               'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n' % (target, host)).encode()
        compare('websocket: ' + name, raw, {'section': 'websocket',
                                             'volatile': 'see /config' if target == '/config' else None},
                cpp_sock, rust_sock, results)


# ---- limits and timeouts -------------------------------------------------------

def head_of_size(total):
    """A request whose head (request line, fields, the empty line) is exactly `total` bytes."""
    base = 'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-Pad: ' % ROOT
    pad = total - len(base) - 4
    return (base + 'a' * pad + '\r\n\r\n').encode()


def answered(sock, raw, timeout=20):
    resp = exchange(sock, raw, timeout)
    return 'status' in resp, resp


def malformed_cases():
    """Requests at the edges of what an HTTP/1 parser takes: (name, bytes)."""
    R = ROOT.encode()
    return [
        ('bad chunk size', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nTransfer-Encoding: chunked\r\n\r\nzz\r\n' % ROOT.encode()),
        ('two Content-Length fields', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\na' % ROOT.encode()),
        ('Content-Length and chunked', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n0\r\n\r\n' % ROOT.encode()),
        ('negative Content-Length', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: -1\r\n\r\n' % ROOT.encode()),
        ('HTTP/2.0', b'GET / HTTP/2.0\r\nHost: %s\r\n\r\n' % ROOT.encode()),
        ('HTTP/0.9', b'GET /\r\n\r\n'),
        ('bare LF line ends', b'GET /native/admin/status HTTP/1.1\nHost: x-admin.%s\n\n' % ROOT.encode()),
        ('two spaces in the request line', b'GET  /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\n\r\n' % ROOT.encode()),
        ('a space in a field name', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nBad Name: x\r\n\r\n' % ROOT.encode()),
        ('a field without a colon', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nNoColon\r\n\r\n' % ROOT.encode()),
        ('an obsolete folded field', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-A: a\r\n b\r\n\r\n' % ROOT.encode()),
        ('binary garbage', b'\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03' + b'\x00' * 64 + b'\r\n\r\n'),
        ('a control byte in the target', b'GET /a\x01b HTTP/1.1\r\nHost: %s\r\n\r\n' % ROOT.encode()),
        ('a high byte in the target', b'GET /a\xffb HTTP/1.1\r\nHost: tokens.%s\r\n\r\n' % ROOT.encode()),
        ('a lower-case method', b'get /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\n\r\n' % ROOT.encode()),
        ('an empty line before the request', b'\r\nGET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\n\r\n' % ROOT.encode()),
        ('Content-Length repeated with other values', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab' % R),
        ('Content-Length as a list of equal values', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nContent-Length: 14, 14\r\n\r\n{ __typename }' % R),
        ('Content-Length as a list of unequal values', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: 14, 15\r\n\r\n{ __typename }' % R),
        ('Content-Length with a plus sign', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: +14\r\n\r\n{ __typename }' % R),
        ('Content-Length in hexadecimal', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: 0xe\r\n\r\n{ __typename }' % R),
        ('Content-Length beyond 64 bits', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: 99999999999999999999999\r\n\r\n' % R),
        ('empty Content-Length', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length:\r\n\r\n' % R),
        ('a body on a GET', b'GET /common/thisservice HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: 3\r\n\r\nabc' % R),
        ('a fold with a tab, twice', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-A: a \r\n\t b\r\n   c\r\n\r\n' % R),
        ('a folded Host', b'GET /native/admin/status HTTP/1.1\r\nHost:\r\n x-admin.%s\r\n\r\n' % R),
        ('a fold right after the request line', b'GET /native/admin/status HTTP/1.1\r\n Host: x-admin.%s\r\n\r\n' % R),
        ('a space before the colon', b'GET /native/admin/status HTTP/1.1\r\nHost : x-admin.%s\r\n\r\n' % R),
        ('an empty field value', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-Empty:\r\n\r\n' % R),
        ('a high byte in a field value', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-A: caf\xe9\r\n\r\n' % R),
        ('a control byte in a field value', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-A: a\x01b\r\n\r\n' % R),
        ('DEL in a field value', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-A: a\x7fb\r\n\r\n' % R),
        ('a tab in a field value', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-A: a\tb\r\n\r\n' % R),
        ('a NUL in a field value', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-A: a\x00b\r\n\r\n' % R),
        ('a bare CR in a field value', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nX-A: a\rb\r\n\r\n' % R),
        ('two Host fields', b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\nHost: tokens.%s\r\n\r\n' % (R, R)),
        ('DEL in the target', b'GET /a\x7fb HTTP/1.1\r\nHost: tokens.%s\r\n\r\n' % R),
        ('a tab in the request line', b'GET\t/native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\n\r\n' % R),
        ('a space after the version', b'GET /native/admin/status HTTP/1.1 \r\nHost: x-admin.%s\r\n\r\n' % R),
        ('HTTP/1.2', b'GET /native/admin/status HTTP/1.2\r\nHost: x-admin.%s\r\n\r\n' % R),
        ('HTTP/1.10', b'GET /native/admin/status HTTP/1.10\r\nHost: x-admin.%s\r\n\r\n' % R),
        ('http/1.1 in lower case', b'GET /native/admin/status http/1.1\r\nHost: x-admin.%s\r\n\r\n' % R),
        ('a method with a bad character', b'G(T /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\n\r\n' % R),
        ('a method of 300 letters', b'G' * 300 + b' /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\n\r\n' % R),
        ('an empty target', b'GET  HTTP/1.1\r\nHost: x-admin.%s\r\n\r\n' % R),
        ('chunked in upper case, with an extension and a trailer', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nTransfer-Encoding: CHUNKED\r\n\r\nE;x=y\r\n{ __typename }\r\n0\r\nX-T: v\r\n\r\n' % R),
        ('gzip, chunked', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nTransfer-Encoding: gzip, chunked\r\n\r\ne\r\n{ __typename }\r\n0\r\n\r\n' % R),
        ('chunked, gzip', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nTransfer-Encoding: chunked, gzip\r\n\r\ne\r\n{ __typename }\r\n0\r\n\r\n' % R),
        ('Transfer-Encoding: identity with a length', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nTransfer-Encoding: identity\r\nContent-Length: 14\r\n\r\n{ __typename }' % R),
        ('a chunk size with a space', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nTransfer-Encoding: chunked\r\n\r\ne \r\n{ __typename }\r\n0\r\n\r\n' % R),
        ('a chunk size of 17 digits', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nTransfer-Encoding: chunked\r\n\r\n0000000000000000e\r\n{ __typename }\r\n0\r\n\r\n' % R),
        ('a chunk ended by LF', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nTransfer-Encoding: chunked\r\n\r\ne\n{ __typename }\n0\n\n' % R),
        ('Expect: 100-continue', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nExpect: 100-continue\r\nContent-Length: 14\r\n\r\n{ __typename }' % R),
        ('truncated head, then close', b'GET /native/admin/status HTTP/1.1\r\nHost: x-adm'),
    ]


def limits(cpp_sock, rust_sock, results, measurements):
    # The largest head that is answered, by bisection.
    for which, sock in (('cpp', cpp_sock), ('rust', rust_sock)):
        lo, hi = 1024, 70000
        ok_lo, _ = answered(sock, head_of_size(lo))
        ok_hi, _ = answered(sock, head_of_size(hi))
        if not ok_lo or ok_hi:
            measurements['largest head answered, %s' % which] = 'not between %d and %d (%s, %s)' % (lo, hi, ok_lo, ok_hi)
            continue
        while hi - lo > 1:
            mid = (lo + hi) // 2
            ok, _ = answered(sock, head_of_size(mid))
            if ok:
                lo = mid
            else:
                hi = mid
        _, refused = answered(sock, head_of_size(hi))
        measurements['largest head answered, %s' % which] = {'bytes': lo, 'one more': describe(refused)}
    # Many small fields within the limit.
    many = ('GET /native/admin/status HTTP/1.1\r\nHost: x-admin.%s\r\n' % ROOT +
            ''.join('h%d: v\r\n' % i for i in range(500)) + '\r\n').encode()
    compare('500 header fields (%d bytes)' % len(many), many, {'section': 'limits'}, cpp_sock, rust_sock, results)
    # The body limit: declared sizes around 20 MiB. Only the head is sent
    # for the refused one; the accepted one is sent whole.
    limit = 20 * 1024 * 1024
    over = ('POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nContent-Length: %d\r\n\r\n'
            % (ROOT, limit + 1)).encode()
    compare('Content-Length one over the body limit (head only)', over, {'section': 'limits'}, cpp_sock, rust_sock, results)
    exact = ('POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\nContent-Length: %d\r\n\r\n'
             % (ROOT, limit)).encode() + b'{ __typename }' + b' ' * (limit - 14)
    compare('a body of exactly the limit', exact, {'section': 'limits'}, cpp_sock, rust_sock, results, timeout=90)
    chunk = b'10000\r\n' + b' ' * 65536 + b'\r\n'
    chunked_over = ('POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\n'
                    'Transfer-Encoding: chunked\r\n\r\n' % ROOT).encode() + chunk * (limit // 65536 + 1) + b'0\r\n\r\n'
    compare('a chunked body over the limit', chunked_over, {'section': 'limits'}, cpp_sock, rust_sock, results, timeout=90)
    chunked_ok = ('POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Type: application/graphql\r\n'
                  'Transfer-Encoding: chunked\r\n\r\ne\r\n{ __typename }\r\n0\r\n\r\n' % ROOT).encode()
    compare('a chunked body', chunked_ok, {'section': 'limits'}, cpp_sock, rust_sock, results)
    for name, raw in malformed_cases():
        if name == 'truncated head, then close':
            # send and half-close: the node sees the end of the stream
            for which, sock in (('cpp', cpp_sock), ('rust', rust_sock)):
                s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
                s.settimeout(20)
                s.connect(sock)
                try:
                    s.sendall(raw)
                    s.shutdown(socket.SHUT_WR)
                except OSError:
                    pass
                measurements['%s, %s' % (name, which)] = describe(read_response(s, 20))
                s.close()
            continue
        compare('malformed: %s' % name, raw, {'section': 'limits'}, cpp_sock, rust_sock, results)
    # Pipelining: three requests in one write, three replies in order.
    one = request('GET', '/native/admin/status', 'x-admin.' + ROOT)
    two = request('GET', '/common/thisservice', SERVICE + '.' + ROOT)
    for which, sock in (('cpp', cpp_sock), ('rust', rust_sock)):
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.settimeout(20)
        s.connect(sock)
        try:
            s.sendall(one + two + one)
        except OSError:
            pass
        got = []
        buf = b''
        try:
            while len(got) < 3:
                chunk = s.recv(65536)
                if not chunk:
                    break
                buf += chunk
                while b'\r\n\r\n' in buf:
                    head, rest = buf.split(b'\r\n\r\n', 1)
                    length = [int(l.split(b':')[1]) for l in head.split(b'\r\n') if l.lower().startswith(b'content-length')][0]
                    if len(rest) < length:
                        break
                    got.append((head.split(b'\r\n')[0].decode(), rest[:length].decode('latin-1')))
                    buf = rest[length:]
        except OSError:
            pass
        s.close()
        measurements['pipelining three requests, %s' % which] = got


def timeouts(cpp_sock, rust_sock, measurements):
    """How long each node keeps a connection that says nothing, one that
    stops in the middle of a head, and one that is idle after a reply."""
    def until_closed(sock, first, limit=30):
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(sock)
        t = time.time()
        if first:
            try:
                s.sendall(first)
            except OSError:
                pass
        s.settimeout(limit)
        got = b''
        try:
            while True:
                chunk = s.recv(65536)
                if not chunk:
                    break
                got += chunk
        except socket.timeout:
            s.close()
            return {'closed': False, 'after': limit, 'received': len(got)}
        except OSError:
            pass
        s.close()
        return {'closed': True, 'seconds': round(time.time() - t, 2), 'received': len(got),
                'first line': got.split(b'\r\n')[0].decode('latin-1') if got else ''}
    for name, first in [
        ('a connection that sends nothing', b''),
        ('a head that stops in the middle', b'GET /native/admin/status HTTP/1.1\r\nHost: x-adm'),
        ('a body that stops in the middle', b'POST /graphql HTTP/1.1\r\nHost: tokens.%s\r\nContent-Length: 100\r\n\r\nabc' % ROOT.encode()),
        ('idle after a reply (keep-alive)', request('GET', '/native/admin/status', 'x-admin.' + ROOT)),
    ]:
        for which, sock in (('cpp', cpp_sock), ('rust', rust_sock)):
            measurements['%s, %s' % (name, which)] = until_closed(sock, first)
    # A slow client: one byte of the head every 0.5 s (slowloris), bounded.
    slow = b'GET /native/admin/status HTTP/1.1\r\nHost: x-admin.' + ROOT.encode() + b'\r\nX-Slow: '
    for which, sock in (('cpp', cpp_sock), ('rust', rust_sock)):
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(sock)
        t = time.time()
        closed = None
        try:
            s.sendall(slow)
        except OSError:
            closed = 0
        for _ in range(40):
            if closed is not None:
                break
            time.sleep(0.5)
            try:
                s.sendall(b'a')
            except OSError:
                closed = round(time.time() - t, 2)
                break
        s.close()
        measurements['a byte every 0.5 s, %s' % which] = {'closed after': closed}


# ---- standalone ----------------------------------------------------------------

def record_unbooted(build, out_path):
    """Starts a C++ node on a new, empty database (no chain is booted),
    sends it the requests of the corpus that need no chain, and writes its
    answers to `out_path`: the recorded exchanges the crate's offline test
    (tests/recorded.rs) replays against a Rust node on an empty database.
    A body over 2,000 bytes is recorded by its length and SHA-256."""
    import hashlib
    import tempfile
    sys.path.insert(0, os.path.join(REPO, 'programs', 'psinode', 'tests'))
    sys.path.insert(0, os.path.join(REPO, 'external', 'psio', 'python', 'src'))
    import psinode
    os.environ.setdefault('PSIBASE_NATIVE_AOT_CACHE', '/tmp/psinode-rs-fixtures-cache/native-aot')
    work = tempfile.mkdtemp(prefix='psinode-rs-http-rec-', dir='/tmp')
    node = psinode.Node(executable=os.path.join(build, 'psinode'), dir=os.path.join(work, 'n'), hostname='n',
                        start=False, extra_args=['--http-timeout', '4'])
    recorded = []
    try:
        node.start()
        cases = [(name, raw, opts) for name, raw, opts in corpus()
                 if not opts.get('volatile') and not opts.get('own')]
        cases += [('malformed: ' + name, raw, {}) for name, raw in malformed_cases()
                  if name != 'truncated head, then close']
        for name, raw, opts in cases:
            resp = exchange(node.socketpath, raw, 20)
            entry = {'name': name, 'request': raw.hex()}
            if 'status' in resp:
                body = bytes.fromhex(resp['body'])
                entry['status'] = resp['status']
                entry['headers'] = sorted([n.lower(), v] for n, v in resp['headers']
                                          if n.lower() not in EXCLUDED_HEADERS)
                if len(body) > 2000:
                    entry['body_sha256'] = hashlib.sha256(body).hexdigest()
                    entry['body_len'] = len(body)
                else:
                    entry['body'] = body.hex()
            elif resp.get('closed'):
                entry['closed'] = True
            else:
                continue
            recorded.append(entry)
    finally:
        child = getattr(node, 'child', None)
        try:
            node.shutdown()
        except Exception:
            pass
        if child is not None and child.poll() is None:
            child.kill()
            child.wait()
        import shutil
        shutil.rmtree(work, ignore_errors=True)
    with open(out_path, 'w') as f:
        json.dump({'root': ROOT, 'http_timeout': '4', 'exchanges': recorded}, f, indent=0)
    print('%d exchanges recorded in %s' % (len(recorded), out_path))


def main():
    """Runs the comparison again on a capture that was kept (`--keep`): the
    C++ follower is restarted in place on its own database directory (it
    produces nothing), the Rust node is given the captured chain again.

        PSINODE_HTTP_LIVE=1 python3 http_diff.py --capture DIR [--build BUILD]

    DIR holds `out/single` and `work/single` of capture_chain.py. Without
    PSINODE_HTTP_LIVE it does nothing: it starts a C++ node."""
    import argparse
    parser = argparse.ArgumentParser(description=main.__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--capture')
    parser.add_argument('--record-unbooted', metavar='FILE',
                        help='instead: record the answers of a C++ node without a chain (see record_unbooted)')
    parser.add_argument('--build', default=os.environ.get('PSINODE_CPP_BUILD'),
                        help='the C++ build directory (default: $PSINODE_CPP_BUILD; there is no other default)')
    parser.add_argument('--time-limit', type=int, default=1400)
    args = parser.parse_args()
    if not args.build:
        parser.error('the C++ build directory is not named: pass --build <dir> or set PSINODE_CPP_BUILD (the CMake build directory: psinode, psitest, share/psibase/packages, rust/release/psibase)')
    if not os.environ.get('PSINODE_HTTP_LIVE'):
        print('set PSINODE_HTTP_LIVE=1 to start a C++ node and compare')
        return 0
    import signal
    signal.alarm(args.time_limit)
    if args.record_unbooted:
        record_unbooted(os.path.abspath(args.build), args.record_unbooted)
        return 0
    if not args.capture:
        parser.error('--capture or --record-unbooted')
    sys.path.insert(0, os.path.join(REPO, 'programs', 'psinode', 'tests'))
    sys.path.insert(0, os.path.join(REPO, 'external', 'psio', 'python', 'src'))
    import psinode
    os.environ.setdefault('PSIBASE_NATIVE_AOT_CACHE', '/tmp/psinode-rs-fixtures-cache/native-aot')
    work = os.path.realpath(os.path.join(args.capture, 'work'))
    out = os.path.realpath(os.path.join(args.capture, 'out', 'single'))
    meta = json.load(open(os.path.join(out, 'meta.json')))
    follower = [n for n in os.listdir(os.path.join(work, 'single'))
                if n.isdigit() and os.path.isdir(os.path.join(work, 'single', n))][0]

    class Capture:
        pass
    capture = Capture()
    capture.build = os.path.abspath(args.build)
    capture.work = work
    capture.head = lambda node: node.get_block_header()
    b = psinode.Node(executable=os.path.join(capture.build, 'psinode'), dir=os.path.join(work, 'single', follower),
                     hostname=follower, start=False)
    b.psibase = os.path.join(capture.build, 'rust', 'release', 'psibase')
    status = 0
    try:
        b.start()
        head = b.get_block_header()
        if meta.get('heads', {}).get('b') and meta['heads']['b']['blockNum'] != head['blockNum']:
            raise Exception('the follower is at block %s, not at %s' % (head['blockNum'], meta['heads']['b']['blockNum']))
        run(capture, 'single', None, b, out, {'a': head, 'b': head})
    except Exception as e:
        print('http_diff: %s' % e)
        status = 1
    finally:
        child = getattr(b, 'child', None)
        try:
            b.shutdown()
        except Exception:
            pass
        if child is not None and child.poll() is None:
            child.kill()
            child.wait()
    print(open(os.path.join(out, 'http-diff.txt')).read() if os.path.exists(os.path.join(out, 'http-diff.txt')) else '')
    return status


if __name__ == '__main__':
    sys.exit(main())

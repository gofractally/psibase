#!/usr/bin/env python3
"""Configuration changes, restart and shutdown through x-admin, against a
running `psinode-rs` (rust/node/psinode/ADMIN-CONFIG.md; gofractally/psibase#2389).

One node, no chain: x-admin serves `/config` and `/shutdown` on a node that
has not booted. The node listens on a unix socket in its scratch directory
(the socket is the administrator) and on a loopback port with https (the
development CA's certificate for psibase.localhost; nothing is served over
plain HTTP on a port), where nobody is the administrator without a passkey
session.

  admin_config_live.py --build <C++ build tree> --psinode-rs <binary>
                       --work <scratch directory> --out <report directory>

What it does, and checks after each step:

  1. Starts the node on a config file with a comment, options that are not
     part of the host configuration (usage-window, ui-events, a psinode-rs
     thread option) and a key nobody knows.
       - it starts (the unknown key is a warning in the log, not a stop).
  2. GET /config, then PUT /config with `http_timeout` changed, the console
     logger's filter changed from info to debug, and a second unix socket
     added to `listen`.
       - the reply is 200 and GET /config gives the new values back;
       - the config file has the three changes and every other line as it
         was, in the same order, and no temporary file is left beside it;
       - the logger changed while the node runs: "Handled HTTP request"
         (a debug record) is not in the log before the change and is after;
       - the new listener is NOT open (listeners change at a restart) and
         the log says so.
  2a. (A1) PUT /config with a new pipe logger, a changed command of the
     pipe logger the node runs, a new file logger, a changed filename, a new
     local logger: each
     refused with 403 and words that name the logger and the rule; the
     marker file the commands would make never appears; nothing changes.
     (The pipe and file loggers of the config file itself are repeated
     unchanged by the PUT of step 2, which is taken.)
  2b. (A2) Over loopback TCP with no credential (the node has a TCP
     listener and is administered by passkey: the enrolment password is
     set): GET /config, PUT /config, POST /shutdown with and without
     restart are answered 401 and nothing changes; before and after the
     restart. Before anything: the same node WITHOUT the enrolment
     password does not start at all, so "loopback TCP on a node without a
     passkey" is not a state a node of these packages can be in.
  2c. PUT /config with a Host header that is not one of the node's names
     (DNS rebinding), over the unix socket so that only the name decides:
     not served as x-admin (a redirect), nothing changes.
  3. PUT /config with a document the node must refuse (a logger filter that
     does not parse): the reply is not 200, the file and GET /config are unchanged.
  4. POST /shutdown {"restart": true}.
       - the same process (same pid) starts again and logs "Restart";
       - GET /config has the changed values; the config file is byte for
         byte what it was before the restart;
       - the second socket now answers: the listener was applied at restart;
       - the debug filter is still in force.
  5. POST /shutdown {}: the node exits with status 0 and "Shutdown".

The node is stopped by pid however the script ends; nothing outside --work
and --out is written.
"""
import argparse
import http.client
import json
import os
import signal
import socket
import ssl
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402

HOST = 'x-admin.psibase.localhost'

CONFIG = '''# psinode-rs: the config file of the admin-config live test
p2p      = off
host     = psibase.localhost
# kept: a comment of the operator, above an option the document does not hold
usage-window = 1800
ui-events = off
query-threads = 3
no-such-option = kept # a key nobody knows
service-threads = 2

http-timeout = 4s

[logger.stderr]
type   = console
filter = Severity >= info
format = [{Severity}]: {Message}{?RequestMethod:: {RequestMethod} {RequestTarget}{?: {ResponseStatus}}}

[logger.sink]
type    = pipe
filter  = Severity >= error
format  = {Message}
command = cat > /dev/null

[logger.file]
type     = file
filter   = Severity >= error
format   = {Message}
filename = node-file.log
'''

# Lines that no step may change.
KEPT = ['# psinode-rs: the config file of the admin-config live test',
        'host     = psibase.localhost',
        '# kept: a comment of the operator, above an option the document does not hold',
        'usage-window = 1800',
        'ui-events = off',
        'query-threads = 3',
        'no-such-option = kept # a key nobody knows',
        'service-threads = 2',
        '[logger.stderr]',
        'type   = console']


class UnixHTTPConnection(http.client.HTTPConnection):
    def __init__(self, path, timeout=10):
        super().__init__('localhost', timeout=timeout)
        self.path = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self.path)


# The TCP listener's certificate (PSIBASE_CA names the development CA's
# directory; ~/.psibase-dev-ca if it is not set). The checks here are of
# x-admin, not of TLS: the client does not check the certificate.
DEV_CA = os.environ.get('PSIBASE_CA') or os.path.expanduser('~/.psibase-dev-ca')
TLS = ['--tls-cert', os.path.join(DEV_CA, 'psibase.localhost.pem'),
       '--tls-key', os.path.join(DEV_CA, 'psibase.localhost.key')]


def tls_listener(port):
    return ['-l', 'https://127.0.0.1:%d' % port] + TLS


def request(sock, method, target, body=None, host=HOST, tcp=None):
    """(status, body text) of a request to x-admin over a unix socket, or
    (tcp: a port) over loopback TCP (https), with no credential of any kind."""
    if tcp:
        context = ssl.create_default_context()
        context.check_hostname = False
        context.verify_mode = ssl.CERT_NONE
        conn = http.client.HTTPSConnection('127.0.0.1', tcp, timeout=10, context=context)
    else:
        conn = UnixHTTPConnection(sock)
    try:
        headers = {'Host': host}
        if body is not None:
            headers['Content-Type'] = 'application/json'
        conn.request(method, target, body=body, headers=headers)
        reply = conn.getresponse()
        return reply.status, reply.read().decode('utf-8', 'replace')
    finally:
        conn.close()


def free_port():
    s = socket.socket()
    s.bind(('127.0.0.1', 0))
    port = s.getsockname()[1]
    s.close()
    return port


ENROLL_PASSWORD = 'admin-config-live-one-time-password'


class Test:
    def __init__(self, args):
        self.args = args
        self.dir = os.path.join(args.work, 'node')
        self.sock = os.path.join(args.work, 's1')
        self.sock2 = os.path.join(args.work, 's2')
        self.log_path = os.path.join(args.out, 'node.log')
        self.config_path = os.path.join(self.dir, 'config')
        self.child = None
        self.checks = []
        self.port = free_port()
        self.marker = os.path.join(args.work, 'pipe-logger-ran')
        # --old-x-admin: the packages of --build are older than the fix
        # that lets a node start on a key nobody knows (x-admin stops it).
        self.unknown = 'no-such-option = kept # a key nobody knows'
        self.config_text = CONFIG.replace(self.unknown + '\n', '') if args.old_x_admin else CONFIG
        self.kept = [line for line in KEPT if not (args.old_x_admin and line == self.unknown)]
        self.deadline = time.monotonic() + args.time_limit

    def check(self, ok, what):
        self.checks.append((bool(ok), what))
        print('%s  %s' % ('ok  ' if ok else 'FAIL', what), flush=True)
        return ok

    def log(self):
        with open(self.log_path, errors='replace') as f:
            return f.read()

    def config(self):
        with open(self.config_path) as f:
            return f.read()

    def wait(self, what, cond, timeout=60):
        end = min(time.monotonic() + timeout, self.deadline)
        while True:
            try:
                value = cond()
            except (OSError, http.client.HTTPException):
                value = None
            if value:
                return value
            if time.monotonic() > end:
                self.check(False, 'timed out waiting for ' + what)
                raise TimeoutError(what)
            if self.child.poll() is not None:
                self.check(False, 'the node exited (status %s) while waiting for %s' % (self.child.returncode, what))
                raise TimeoutError(what)
            time.sleep(0.1)

    def ready(self, sock):
        status, body = request(sock, 'GET', '/native/admin/status')
        return status == 200 and 'startup' not in json.loads(body)

    def get_config(self, sock=None):
        status, body = request(sock or self.sock, 'GET', '/config')
        if status != 200:
            raise OSError('GET /config: %s %s' % (status, body))
        return json.loads(body)

    def start(self):
        os.makedirs(self.dir)
        with open(self.config_path, 'w') as f:
            f.write(self.config_text)
        env = dict(os.environ)
        env['PSINODE_RS_PREFIX'] = self.args.build
        # A TCP listener: the node is administered by passkey (x-admin does
        # not start it without the means to enrol one). The unix socket
        # stays the administrator; over TCP nobody is, without a session.
        env['PSIBASE_ADMIN_ENROLL_PASSWORD'] = ENROLL_PASSWORD
        with open(self.log_path, 'w') as log:
            argv = [self.args.psinode_rs, self.dir, '--insecure-test-mode', '-l', self.sock] + tls_listener(self.port)
            if self.args.artifacts:
                # An option of the command line that no rewrite puts into
                # the file: the restart must keep it.
                argv += ['--artifacts', self.args.artifacts]
            self.child = subprocess.Popen(argv,
                                          stdout=log, stderr=subprocess.STDOUT, env=env)
        print('node pid %d' % self.child.pid, flush=True)

    def stop(self):
        child = self.child
        if child is None or child.poll() is not None:
            return
        os.kill(child.pid, signal.SIGTERM)
        try:
            child.wait(timeout=10)
        except subprocess.TimeoutExpired:
            os.kill(child.pid, signal.SIGKILL)
            child.wait()

    def unentitled(self, when):
        """A2: a caller with no credential, over loopback TCP, on a node
        administered by passkey: refused, and nothing changes."""
        port = self.port
        text, config = self.config(), self.get_config()
        answers = [
            ('GET /config', request(None, 'GET', '/config', tcp=port)),
            ('PUT /config', request(None, 'PUT', '/config', json.dumps(dict(config, http_timeout=1000000)), tcp=port)),
            ('POST /shutdown', request(None, 'POST', '/shutdown', '{}', tcp=port)),
            ('POST /shutdown {"restart": true}', request(None, 'POST', '/shutdown', '{"restart":true}', tcp=port)),
            # (the node has no such route; what it answers is on record)
            ('POST /restart', request(None, 'POST', '/restart', '{}', tcp=port)),
        ]
        for what, (status, body) in answers:
            wanted = (401, 403, 404) if what == 'POST /restart' else (401, 403)
            self.check(status in wanted, '%s: over loopback TCP with no credential, %s is refused (%s)' % (when, what, status))
        time.sleep(1)
        self.check(self.child.poll() is None and self.config() == text and self.get_config() == config
                   and ']: Shutdown requested' not in self.log()[self.log_mark:],
                   '%s: and nothing changed: the node runs, the file and the configuration are as they were' % when)

    def no_passkey_start(self):
        """A2, the other case: a node that listens on TCP with no passkey
        and no means to enrol one. Today: it does not start, so "loopback
        TCP without a passkey" is not a state a node can be in."""
        directory = os.path.join(self.args.work, 'no-passkey')
        os.makedirs(directory)
        with open(os.path.join(directory, 'config'), 'w') as f:
            f.write(self.config_text)
        env = dict(os.environ)
        env['PSINODE_RS_PREFIX'] = self.args.build
        env.pop('PSIBASE_ADMIN_ENROLL_PASSWORD', None)
        # (without --insecure-test-mode: a test node's vault says
        # `development`, and x-admin starts such a node on a TCP listener)
        argv = [self.args.psinode_rs, directory, '-l', os.path.join(self.args.work, 's3')] + tls_listener(free_port())
        if self.args.artifacts:
            argv += ['--artifacts', self.args.artifacts]
        try:
            done = subprocess.run(argv, env=env, capture_output=True, text=True, timeout=120)
            output, code = done.stdout + done.stderr, done.returncode
        except subprocess.TimeoutExpired as e:
            output, code = str(e.stdout) + str(e.stderr), None
        self.check(code == 1 and 'This node has no admin passkey and cannot enrol one' in output,
                   'a node with a TCP listener, no passkey and no enrolment password does not start (status %s): '
                   'loopback TCP without a passkey is not a state a node of these packages can be in. '
                   'The node\'s last words: %s' % (code, (output.strip().splitlines() or ['(nothing)'])[-1][:300]))

    def run(self):
        self.log_mark = 0
        self.no_passkey_start()
        self.start()
        # 1.
        self.wait('the node to answer', lambda: self.ready(self.sock), 300)
        if not self.args.old_x_admin:
            self.check(True, 'the node starts on a config file with a key nobody knows')
            self.check('Unknown option in the config file: no-such-option' in self.log(),
                       'the unknown key is a warning in the log')

        # 2.
        before = self.get_config()
        self.check(before['http_timeout'] == 4000000 and before['loggers']['stderr']['filter'] == 'Severity >= info',
                   'GET /config: http_timeout 4 s, the filter at info (%s)' % json.dumps(before)[:300])
        self.check('Handled HTTP request' not in self.log(), 'no debug record in the log before the change')
        changed = json.loads(json.dumps(before))
        changed['http_timeout'] = 7000000
        changed['loggers']['stderr']['filter'] = 'Severity >= debug'
        changed['listen'] = before['listen'] + [{'protocol': 'local', 'path': self.sock2}]
        status, body = request(self.sock, 'PUT', '/config', json.dumps(changed))
        self.check(status == 200, 'PUT /config: 200 (%s %s)' % (status, body[:200]))
        after = self.get_config()
        self.check(after['http_timeout'] == 7000000 and after['loggers']['stderr']['filter'] == 'Severity >= debug'
                   and len(after['listen']) == len(before['listen']) + 1,
                   'GET /config gives the changed values back')
        want = ['http-timeout = 7 s', 'filter = Severity >= debug', 'listen = ' + self.sock2]
        text = self.wait('the config file to be rewritten',
                         lambda: (lambda t: t if all('\n' + w + '\n' in t for w in want) else None)(self.config()))
        lines = text.split('\n')
        self.check(all(line in lines for line in self.kept), 'every other line of the config file is as it was: %s'
                   % [line for line in self.kept if line not in lines])
        self.check([line for line in lines if line in self.kept] == self.kept, 'in the same order')
        self.check('p2p = off' in ' '.join(text.split()) and '# p2p' not in text, 'p2p is still off, not commented out')
        self.check(sorted(os.listdir(self.dir)).count('config') == 1
                   and not [n for n in os.listdir(self.dir) if n.startswith('.config')],
                   'no temporary file beside the config file')
        self.wait('a debug record in the log', lambda: (request(self.sock, 'GET', '/config')[0] == 200
                                                           and 'Handled HTTP request' in self.log()), 20)
        self.check(True, 'the logger changed while the node runs: debug records are written')
        self.check('Loggers reloaded' in self.log(), 'the log says the loggers were reloaded')
        self.check(not os.path.exists(self.sock2), 'the added listener is not open before a restart')
        self.check('the listeners change when the node restarts' in self.log(), 'and the log says so')

        # A1: what may not be set over HTTP. A pipe logger runs its command
        # with /bin/sh as the node's user; a file logger writes where it is
        # told. Both are the operator's, in the config file or on the
        # command line; a document that adds or changes one is refused.
        def refused(what, change, words):
            doc = json.loads(json.dumps(changed))
            change(doc['loggers'])
            status, body = request(self.sock, 'PUT', '/config', json.dumps(doc))
            self.check(400 <= status < 500 and all(w in body for w in words),
                       '%s is refused with a 4xx that names the logger and the rule (%s %s)' % (what, status, body[:200]))
        refused('a new pipe logger', lambda l: l.update(evil={'type': 'pipe', 'command': 'touch ' + self.marker}),
                ['evil', 'pipe', 'config file'])
        refused('a changed command of the pipe logger the node runs',
                lambda l: l['sink'].update(command='touch ' + self.marker), ['sink', 'pipe', 'config file'])
        refused('a new file logger', lambda l: l.update(drop={'type': 'file', 'filename': self.marker}),
                ['drop', 'file', 'config file'])
        refused('a changed filename of the file logger the node has',
                lambda l: l['file'].update(filename=self.marker), ['file', 'config file'])
        refused('a new local logger (a unix datagram socket of the client\'s choice)',
                lambda l: l.update(sock={'type': 'local', 'path': os.path.join(self.args.work, 'any.sock')}),
                ['sock', 'local', 'config file'])
        time.sleep(2)
        self.check(not os.path.exists(self.marker), 'and no command ran, no file was made: %s does not exist' % self.marker)
        self.check(self.get_config() == after and self.config() == text,
                   'and neither the configuration nor the file changed')
        self.check(sorted(after['loggers']) == ['file', 'sink', 'stderr'],
                   '(the pipe and the file logger of the config file were repeated unchanged by the PUT of step 2, which was taken)')

        # A2.
        self.unentitled('before the restart')

        # The Host header (DNS rebinding: a page of another origin whose
        # name resolves to 127.0.0.1 sends its own name as Host). Asked
        # over the unix socket, which is the administrator, so that only
        # the name decides.
        for name in ['x-admin.attacker.example', 'attacker.example', '127.0.0.1:%d' % self.port]:
            status, body = request(self.sock, 'PUT', '/config', json.dumps(dict(after, http_timeout=1000000)), host=name)
            got = self.get_config()
            self.check(status != 200 and got == after,
                       'PUT /config with Host: %s is not served as x-admin (%s) and changes nothing' % (name, status))

        # 3.
        bad = json.loads(json.dumps(changed))
        bad['loggers']['stderr']['filter'] = 'Severity >= loud'
        status, body = request(self.sock, 'PUT', '/config', json.dumps(bad))
        self.check(status != 200, 'a document with a filter that does not parse is refused (%s %s)' % (status, body[:200]))
        self.check(self.get_config() == after and self.config() == text,
                   'and neither the configuration nor the file changed')

        # 4.
        pid = self.child.pid
        status, body = request(self.sock, 'POST', '/shutdown', '{"restart":true}')
        self.check(status == 200, 'POST /shutdown {"restart": true}: 200 (%s %s)' % (status, body[:200]))
        self.wait('the restart', lambda: ']: Restart\n' in self.log(), 60)
        self.wait('the node to answer again', lambda: self.ready(self.sock), 300)
        self.check(self.child.poll() is None and self.child.pid == pid, 'the same process (pid %d) runs the new node' % pid)
        restarted = self.get_config()
        self.check(restarted['http_timeout'] == 7000000 and restarted['loggers']['stderr']['filter'] == 'Severity >= debug',
                   'after the restart GET /config has the changed values')
        self.check(self.config() == text, 'the config file is byte for byte what it was before the restart')
        self.wait('the second socket', lambda: self.ready(self.sock2), 30)
        self.check(self.get_config(self.sock2)['http_timeout'] == 7000000,
                   'the added listener answers after the restart')
        self.log_mark = len(self.log())
        self.unentitled('after the restart')
        marker = len(self.log())
        self.wait('a debug record after the restart',
                  lambda: request(self.sock, 'GET', '/config')[0] == 200 and 'Handled HTTP request' in self.log()[marker:], 20)
        self.check(True, 'the debug filter is in force after the restart')

        # 5.
        status, body = request(self.sock, 'POST', '/shutdown', '{}')
        self.check(status == 200, 'POST /shutdown {}: 200')
        try:
            code = self.child.wait(timeout=60)
        except subprocess.TimeoutExpired:
            code = None
        self.check(code == 0, 'the node exits with status 0 (%s)' % code)
        self.check(self.log().rstrip().endswith(']: Shutdown'), 'and its last word is "Shutdown"')
        self.check(not os.path.exists(self.marker), 'the marker of the refused loggers never appeared')


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--build', required=True, help='a C++ build tree (share/psibase/packages: the node-local services)')
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--work', required=True, help='scratch directory (short: it holds unix sockets)')
    parser.add_argument('--out', required=True, help='where the node log and the report go')
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--artifacts', help='where the node keeps compiled services (default: in its directory)')
    parser.add_argument('--old-x-admin', action='store_true',
                        help='the x-admin of --build stops a node on a key it does not know: leave that key out')
    parser.add_argument('--time-limit', type=int, default=600)
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    os.makedirs(args.out, exist_ok=True)
    test = Test(args)
    try:
        test.run()
    except TimeoutError:
        pass
    finally:
        test.stop()
    failed = [what for ok, what in test.checks if not ok]
    with open(os.path.join(args.out, 'report.json'), 'w') as f:
        json.dump({'checks': len(test.checks), 'failed': failed}, f, indent=1)
    if failed:
        print('--- the node log', flush=True)
        try:
            print(test.log()[-20000:], flush=True)
        except OSError:
            pass
        socket_paths.finish(args.work, False, args.keep, [args.out])
        print('FAILED: %d of %d checks' % (len(failed), len(test.checks)), flush=True)
        return 1
    socket_paths.finish(args.work, True, args.keep, [args.out])
    print('PASSED: %d checks' % len(test.checks), flush=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())

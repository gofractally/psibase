#!/usr/bin/env python3
"""Configuration changes, restart and shutdown through x-admin, against a
running `psinode-rs` (rust/node/psinode/ADMIN-CONFIG.md; gofractally/psibase#2389).

One node, no chain: x-admin serves `/config` and `/shutdown` on a node that
has not booted. The node listens on a unix socket in its scratch directory
(the socket is the administrator: no password, no port).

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
import subprocess
import sys
import time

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


def request(sock, method, target, body=None):
    """(status, body text) of a request to x-admin over a unix socket."""
    conn = UnixHTTPConnection(sock)
    try:
        headers = {'Host': HOST}
        if body is not None:
            headers['Content-Type'] = 'application/json'
        conn.request(method, target, body=body, headers=headers)
        reply = conn.getresponse()
        return reply.status, reply.read().decode('utf-8', 'replace')
    finally:
        conn.close()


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
        # (a unix socket only: the node needs no enrolment password)
        env.pop('PSIBASE_ADMIN_ENROLL_PASSWORD', None)
        with open(self.log_path, 'w') as log:
            argv = [self.args.psinode_rs, self.dir, '-l', self.sock]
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

    def run(self):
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
                   and len(after['listen']) == 2,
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


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--build', required=True, help='a C++ build tree (share/psibase/packages: the node-local services)')
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--work', required=True, help='scratch directory (short: it holds unix sockets)')
    parser.add_argument('--out', required=True, help='where the node log and the report go')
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
        print('FAILED: %d of %d checks' % (len(failed), len(test.checks)), flush=True)
        return 1
    print('PASSED: %d checks' % len(test.checks), flush=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())

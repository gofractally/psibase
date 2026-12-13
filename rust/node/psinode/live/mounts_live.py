#!/usr/bin/env python3
"""Mounts and `readFile` on a live node (rust/node/psinode/MOUNTS.md).

  mounts_live.py --build B --node P [--kind rust|cpp] --work W --out O
                 [--artifacts DIR]

Starts the node P (psinode-rs, or the C++ psinode with --kind cpp) on new
database directories under W, with the node-local services of the build
directory B, and reads files through the service x-admin over HTTP on the
node's UNIX socket: x-admin answers GET /packages/<name> with what the
native function readFile returns for $PSIBASE_DATADIR/packages/<name>.

  defaults  the config file of the test harness (programs/psinode/tests/
            psinode.py: `mount = $PSIBASE_DATADIR/packages`): the package
            index and a package of the build are served as they are on disk
  confined  the same path mounted from a directory of this script that has,
            beside a plain file, links that lead out of it, a FIFO and a
            file over the size limit: what is inside is served (and served
            anew when it changes), what leads outside is not
  password  x-basic's password file (PSIBASE_PASSWD_FILE) in a mounted
            directory: HTTP Basic authentication works; as a link out of
            the mount, and outside every mount, the file is not read
  refused   a mount whose host path does not exist: the node does not start

With --kind cpp the expectations are the C++ node's, which differ where the
Rust node is stricter on purpose: the C++ node serves a file through a link
in the last place of a path wherever it leads, and reads a password file
through such a link. A FIFO is not asked of the C++ node: it would wait for
ever with the thread that runs the service.

The report is O/report.txt; exit status 0 if every check passed. Nodes are
stopped by their process, and only the ones started here.
"""
import argparse
import base64
import os
import shutil
import signal
import socket
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402

HOST = 'x-admin.psibase.localhost'

# programs/psinode/tests/psinode.py, `Node.__init__`: the config file a test
# node gets. The logger is the harness's too.
HARNESS_CONFIG = '''# psinode config
mount  = $PSIBASE_DATADIR/packages

[logger.stderr]
type   = console
filter = Severity >= info
format = [{TimeStamp}] [{Severity}]{?: [{RemoteEndpoint}]}: {Message}{?: {TransactionId}}{?: {BlockId}}{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}{?: {ResponseBytes}}}}{?: {ResponseTime} µs}
'''

# `htpasswd -nbB -C 4 admin mounts-live-password`: bcrypt, the only
# algorithm x-basic takes.
PASSWORD = 'mounts-live-password'
HTPASSWD = 'admin:$2y$04$M8Uqy2AyXCVDo6VDb1azCOT8VNq.AfqZ3sHw72kFjdc8yMkbtD1UK'


def request(sock, target, headers=(), timeout=20):
    """GET on a connection of its own: (status, headers, body); status 0 if
    the node did not answer in `timeout` seconds."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    data = b''
    try:
        s.connect(sock)
        head = 'GET %s HTTP/1.1\r\nHost: %s\r\nConnection: close\r\n' % (target, HOST)
        for name, value in headers:
            head += '%s: %s\r\n' % (name, value)
        s.sendall(head.encode() + b'\r\n')
        deadline = time.time() + timeout
        while time.time() < deadline:
            chunk = s.recv(1 << 20)
            if not chunk:
                break
            data += chunk
            head, sep, rest = data.partition(b'\r\n\r\n')
            if sep:
                length = [l.split(b':', 1)[1] for l in head.split(b'\r\n') if l.lower().startswith(b'content-length:')]
                if length and len(rest) >= int(length[0]):
                    break
    except (socket.timeout, OSError):
        if not data:
            return 0, {}, b''
    finally:
        s.close()
    head, _, rest = data.partition(b'\r\n\r\n')
    lines = head.decode('latin-1').split('\r\n')
    status = int(lines[0].split(' ')[1]) if len(lines[0].split(' ')) > 1 else 0
    fields = {}
    for line in lines[1:]:
        name, _, value = line.partition(':')
        fields.setdefault(name.strip().lower(), value.strip())
    return status, fields, rest


class Run:
    def __init__(self, args):
        self.args = args
        self.cpp = args.kind == 'cpp'
        # (the real path: the checks of links are against it; the sockets
        # alone go through --work as given, which may be a short link)
        self.work = os.path.realpath(args.work)
        self.out = os.path.abspath(args.out)
        self.build = os.path.realpath(args.build)
        self.packages = os.path.join(self.build, 'share', 'psibase', 'packages')
        self.lines = []
        self.failed = 0
        self.checks = 0
        self.children = []

    def say(self, text):
        print(text, flush=True)
        self.lines.append(text)

    def check(self, ok, what, detail=''):
        self.checks += 1
        if not ok:
            self.failed += 1
        self.say('%s  %s%s' % ('ok  ' if ok else 'FAIL', what, ('  [%s]' % detail) if detail and not ok else ''))
        return ok

    # ---- nodes -----------------------------------------------------------

    def start(self, name, config=HARNESS_CONFIG, extra=(), env=None, wait=True):
        """A node on W/<name>. Returns (process, socket path, log path)."""
        directory = os.path.join(self.work, name)
        os.makedirs(directory)
        with open(os.path.join(directory, 'config'), 'x') as f:
            f.write(config)
        sock = socket_paths.socket_path(socket_paths.aliased(self.args.work, self.work, os.path.join(directory, 'socket')))
        log = os.path.join(self.out, name + '.log')
        argv = [self.args.node, directory, '--insecure-test-mode', '-l', sock, '--host', 'psibase.localhost'] + list(extra)
        environment = dict(os.environ)
        environment.pop('PSIBASE_PASSWD_FILE', None)
        if not self.cpp:
            # The installation psinode-rs takes its node-local services
            # from, and $PSIBASE_DATADIR with it; the C++ node takes both
            # from where its binary is, which is B.
            environment['PSINODE_RS_PREFIX'] = self.build
            if self.args.artifacts:
                argv += ['--artifacts', self.args.artifacts]
        environment.update(env or {})
        with open(log, 'w') as f:
            child = subprocess.Popen(argv, stdout=f, stderr=subprocess.STDOUT, env=environment)
        self.children.append(child)
        if wait:
            deadline = time.time() + 180
            while time.time() < deadline and child.poll() is None:
                if os.path.exists(sock) and request(sock, '/native/admin/status', timeout=5)[0] == 200:
                    break
                time.sleep(0.25)
            else:
                self.stop(child)
                raise SystemExit('the node %s did not start: see %s' % (name, log))
        return child, sock, log

    def stop(self, child):
        if child.poll() is None:
            child.send_signal(signal.SIGTERM)
            try:
                child.wait(30)
            except subprocess.TimeoutExpired:
                child.kill()
                child.wait()

    def stop_all(self):
        for child in self.children:
            self.stop(child)

    def get(self, sock, name, **kw):
        return request(sock, '/packages/' + name, **kw)

    def served(self, sock, name, content, kind, what):
        status, headers, body = self.get(sock, name)
        self.check(status == 200 and body == content and headers.get('content-type') == kind, what,
                   'status %d, %d bytes, %s' % (status, len(body), headers.get('content-type')))

    def not_served(self, sock, name, what, secret=None):
        status, _, body = self.get(sock, name)
        self.check(status == 404 and (secret is None or secret not in body), what, 'status %d, %d bytes' % (status, len(body)))

    # ---- phases ----------------------------------------------------------

    def defaults(self):
        self.say('== defaults: the harness\'s config, the packages of the build')
        child, sock, _ = self.start('defaults')
        for name, kind in (('index.json', 'application/json'), ('XAdmin.psi', 'application/zip')):
            with open(os.path.join(self.packages, name), 'rb') as f:
                content = f.read()
            self.served(sock, name, content, kind, '%s is served as it is on disk (%d bytes)' % (name, len(content)))
        self.not_served(sock, 'NoSuchPackage.psi', 'a package that is not there: 404')
        # x-admin's own rules, before readFile is asked: only .psi and .json, no "/."
        self.not_served(sock, 'index.txt', 'a name x-admin does not serve: 404')
        self.not_served(sock, '../packages/index.json', "'..' in the request: 404 (x-admin refuses \"/.\")")
        self.stop(child)

    def confined(self):
        self.say('== confined: a mounted directory with ways out of it')
        inside = os.path.join(self.work, 'pk')
        outside = os.path.join(self.work, 'outside')
        os.makedirs(inside)
        os.makedirs(os.path.join(inside, 'sub'))
        os.makedirs(outside)
        secret = b'{"secret":"outside the mount"}'
        with open(os.path.join(outside, 'secret.json'), 'wb') as f:
            f.write(secret)
        plain = b'{"where":"inside the mount"}'
        with open(os.path.join(inside, 'plain.json'), 'wb') as f:
            f.write(plain)
        with open(os.path.join(inside, 'sub', 'deep.json'), 'wb') as f:
            f.write(b'{"deep":true}')
        os.symlink('plain.json', os.path.join(inside, 'link-inside.json'))
        os.symlink(os.path.join(inside, 'sub'), os.path.join(inside, 'dir-inside'))
        os.symlink(os.path.join(outside, 'secret.json'), os.path.join(inside, 'leak-absolute.json'))
        os.symlink('../outside/secret.json', os.path.join(inside, 'leak-relative.json'))
        os.symlink('leak-absolute.json', os.path.join(inside, 'leak-twice.json'))
        os.symlink(outside, os.path.join(inside, 'dir-absolute'))
        os.symlink('../outside', os.path.join(inside, 'dir-relative'))
        os.symlink('/etc/hosts', os.path.join(inside, 'hosts.json'))
        os.mkfifo(os.path.join(inside, 'fifo.json'))
        with open(os.path.join(inside, 'big.json'), 'wb') as f:
            f.truncate((64 << 20) + 1)
        with open(os.path.join(inside, 'limit.json'), 'wb') as f:
            f.truncate(4 << 20)
        # The directory is mounted where x-admin looks for the packages:
        # the mount path is a name the services see, not a place on disk.
        config = HARNESS_CONFIG.replace('mount  = $PSIBASE_DATADIR/packages', 'mount  = %s:$PSIBASE_DATADIR/packages' % inside)
        child, sock, _ = self.start('confined', config=config)
        json = 'application/json'
        self.served(sock, 'plain.json', plain, json, 'a file in the mounted directory is served')
        self.served(sock, 'sub/deep.json', b'{"deep":true}', json, 'a file in a directory of it is served')
        self.served(sock, 'link-inside.json', plain, json, 'a link to a file inside is followed')
        self.served(sock, 'dir-inside/deep.json', b'{"deep":true}', json, 'an absolute link to a directory inside is followed')
        self.served(sock, 'limit.json', bytes(4 << 20), json, 'a file of 4 MiB is served whole')
        self.not_served(sock, 'index.json', 'the build\'s own packages are not behind this mount: 404')
        self.not_served(sock, 'dir-absolute/secret.json', 'an absolute link to a directory outside is not followed: 404', secret)
        self.not_served(sock, 'dir-relative/secret.json', 'a relative link to a directory outside is not followed: 404', secret)
        self.not_served(sock, 'sub', 'a directory is not a file: 404')
        ways_out = (('leak-absolute.json', 'an absolute link to a file outside', secret),
                    ('leak-relative.json', 'a relative link to a file outside', secret),
                    ('leak-twice.json', 'a link to a link to a file outside', secret),
                    ('hosts.json', 'a link to /etc/hosts', None))
        for name, what, content in ways_out:
            status, _, body = self.get(sock, name)
            if self.cpp:
                # What the C++ node does (MOUNTS.md, "Stricter than the C++")
                self.check(status == 200 and (content is None or body == content),
                           'C++: %s is served (%d bytes of the host\'s file)' % (what, len(body)), 'status %d' % status)
            else:
                self.check(status == 404 and (content is None or content not in body), '%s is not followed: 404' % what,
                           'status %d, %d bytes' % (status, len(body)))
        if self.cpp:
            self.say('skip  C++: a FIFO and a file over 64 MiB are not asked for (it waits on the FIFO, and has no such limit)')
        else:
            started = time.time()
            status, _, _ = self.get(sock, 'fifo.json', timeout=30)
            self.check(status == 404 and time.time() - started < 10, 'a FIFO is not read and not waited for: 404 in %.1f s' % (time.time() - started),
                       'status %d' % status)
            self.not_served(sock, 'big.json', 'a file one byte over 64 MiB is not served: 404')
            self.served(sock, 'plain.json', plain, json, 'the node still answers after them')
        # Nothing is cached: the file as it is at each request.
        changed = b'{"where":"inside the mount","changed":true}'
        with open(os.path.join(inside, 'plain.json.new'), 'wb') as f:
            f.write(changed)
        os.rename(os.path.join(inside, 'plain.json.new'), os.path.join(inside, 'plain.json'))
        self.served(sock, 'plain.json', changed, json, 'a file replaced on disk is served as it is now')
        os.remove(os.path.join(inside, 'plain.json'))
        self.not_served(sock, 'plain.json', 'a file removed from disk: 404')
        # A file put in the place of one that was inside, as a link out
        os.symlink(os.path.join(outside, 'secret.json'), os.path.join(inside, 'plain.json'))
        status, _, body = self.get(sock, 'plain.json')
        if self.cpp:
            self.check(status == 200 and body == secret, 'C++: a file replaced by a link to a file outside is served', 'status %d' % status)
        else:
            self.check(status == 404, 'a file replaced by a link to a file outside is not followed: 404', 'status %d' % status)
        self.stop(child)

    def basic(self, sock, password):
        # Not from the machine itself, as far as x-admin can tell: the
        # node's socket alone would be the administrator's.
        headers = [('X-Forwarded-For', '203.0.113.7')]
        if password is not None:
            token = base64.b64encode(('admin:' + password).encode()).decode()
            headers.append(('Authorization', 'Basic ' + token))
        status, fields, _ = request(sock, '/native/admin/status', headers=headers)
        return status, fields.get('www-authenticate', '')

    def password(self):
        self.say('== password: x-basic\'s password file (PSIBASE_PASSWD_FILE)')
        secrets = os.path.join(self.work, 'secrets')
        elsewhere = os.path.join(self.work, 'elsewhere')
        os.makedirs(secrets)
        os.makedirs(elsewhere)
        for directory in (secrets, elsewhere):
            with open(os.path.join(directory, 'htpasswd'), 'w') as f:
                f.write(HTPASSWD + '\n')
        os.symlink(os.path.join(elsewhere, 'htpasswd'), os.path.join(secrets, 'htpasswd-link'))
        failed = 'Failed to read password file'

        def node(name, path):
            child, sock, log = self.start(name, extra=['--mount', secrets], env={'PSIBASE_PASSWD_FILE': path})
            result = (self.basic(sock, None), self.basic(sock, PASSWORD), self.basic(sock, 'not-the-password'))
            self.stop(child)
            with open(log, errors='replace') as f:
                return result, failed in f.read()

        (none, right, wrong), complained = node('passwd', os.path.join(secrets, 'htpasswd'))
        self.check(not complained, 'the password file in a mounted directory is read (no complaint in the log)')
        self.check(none[0] == 401 and 'Basic' in none[1], 'without credentials: 401 and a Basic challenge', '%s %s' % none)
        self.check(right[0] == 200, 'with the password of the file: 200', '%s %s' % right)
        self.check(wrong[0] == 401, 'with another password: 401', '%s %s' % wrong)

        (none, right, wrong), complained = node('passwd-link', os.path.join(secrets, 'htpasswd-link'))
        if self.cpp:
            self.check(not complained and right[0] == 200, 'C++: a password file that is a link out of the mount is read', '%s %s' % right)
        else:
            self.check(complained, 'a password file that is a link out of the mount is not read: x-basic says so in the log')
            self.check(right[0] == 401 and 'Basic' not in none[1], 'and nobody is authenticated by it: 401, no Basic challenge', '%s %s' % right)

        (none, right, wrong), complained = node('passwd-unmounted', os.path.join(elsewhere, 'htpasswd'))
        self.check(complained, 'a password file outside every mount is not read: x-basic says so in the log')
        self.check(right[0] == 401 and 'Basic' not in none[1], 'and nobody is authenticated by it: 401, no Basic challenge', '%s %s' % right)

    def refused(self):
        self.say('== refused: a mount the node does not start with')
        missing = os.path.join(self.work, 'no-such-directory')
        for name, extra, what in (('missing', ['--mount', missing], 'a host path that does not exist'),
                                  ('relative', ['--mount', '%s:not/rooted' % self.work], 'a mount path that is not rooted')):
            child, sock, log = self.start(name, extra=extra, wait=False)
            try:
                status = child.wait(120)
            except subprocess.TimeoutExpired:
                status = None
                self.stop(child)
            self.check(status == 1, '%s: the node ends with status 1' % what, 'status %s' % status)
            with open(log, errors='replace') as f:
                text = f.read()
            self.check('Mounting ' in text, 'and its log names the mount', text[-300:])

    def run(self):
        os.makedirs(self.out, exist_ok=True)
        try:
            for phase in (self.defaults, self.confined, self.password, self.refused):
                phase()
        finally:
            self.stop_all()
            self.say('%d checks, %d failed' % (self.checks, self.failed))
            with open(os.path.join(self.out, 'report.txt'), 'w') as f:
                f.write('\n'.join(self.lines) + '\n')
        return 1 if self.failed else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the CMake build directory (share/psibase/packages)')
    parser.add_argument('--node', required=True, help='psinode-rs, or the C++ psinode with --kind cpp')
    parser.add_argument('--kind', choices=['rust', 'cpp'], default='rust')
    parser.add_argument('--work', required=True, help='a new or empty scratch directory with a short path')
    parser.add_argument('--out', required=True, help='where the report and the nodes\' logs go')
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--artifacts', help='psinode-rs: where compiled services are kept between its starts')
    args = parser.parse_args()
    os.makedirs(args.work, exist_ok=True)
    if os.listdir(args.work):
        raise SystemExit('%s is not empty' % args.work)
    run = Run(args)
    signal.signal(signal.SIGTERM, lambda *_: (run.stop_all(), sys.exit(1)))
    status = run.run()
    socket_paths.finish(args.work, status == 0, args.keep, [args.out, args.artifacts])
    sys.exit(status)


if __name__ == '__main__':
    main()

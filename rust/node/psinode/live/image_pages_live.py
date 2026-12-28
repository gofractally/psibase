#!/usr/bin/env python3
"""A chain started from an image serves the pages the chain it was cut from
served (gofractally/psibase#3522), on real nodes.

  a  a psinode-rs that produces a chain booted with `Minimal` (which brings
     the file store and the pages of the base: every app's pages and client
     plugin are files of the store's replicated tier)
  b  a psinode-rs on a new directory that `psinode-rs-load-snapshot` filled
     from the file `psinode-rs-create-snapshot` made of a's directory

Four addresses are asked of a, each of which must answer 200 there: the
page of `accounts`, the page of `ipfs`, `/common/common-lib.js` of
`common-api`, and one file of the store by its content id (the first file
the listing of `accounts`' pages names). The producer then signs a state
(`transact::setSnapTime`), a is stopped, the file is made and loaded, b is
started on what was loaded, and the same four are asked of b.

Checked: the file is made and loaded; b answers each of the four with the
status and the bytes a answered. b produces nothing: a page is answered at
the block of the image.

WHAT IT SHOWS. A snapshot file carries the bytes of the store's replicated
chunks (rows of the write-only database, between `service` and `native`)
and a load takes them, each held to the state that names it. With
programs that do neither, the image holds each chunk's small row (rows of
`service`) and not its bytes, and b answers the three pages with 500,
"FAULT in the file store: <content id> is named by a folder but its chunk
is missing", and the file asked for by its id with 404: what this script
was written to show, and failed with until both programs had the rule.
With a writer that carries the rows and a loader that does not take them,
the load is refused ("Unexpected database id: 1"); with a loader that
checks them and does not write them, b answers as without them.

  image_pages_live.py --build <build dir> --tools <dir of the node's programs> --work <empty dir>
                      [--host <name>.localhost] [--keep]

The build directory gives `rust/release/psibase` and
`share/psibase/packages`; the tools directory gives `psinode-rs`,
`psinode-rs-create-snapshot` and `psinode-rs-load-snapshot`. Nothing
listens on TCP: each node is reached through the unix socket in its
directory. No key is made or read: the producer has none, and signs with
the empty signature. Only the Python standard library.
"""
import argparse
import hashlib
import http.client
import json
import os
import socket
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402

PRODUCER = 'prod'
PACKAGES = ['Minimal']
# The account whose listed pages give the file asked for by its id.
LISTED = 'accounts'


def limited(argv, seconds):
    return ['perl', '-e', 'alarm shift; exec @ARGV', str(seconds)] + list(argv)


class Node:
    """A psinode-rs in its directory, reached through its unix socket."""

    def __init__(self, args, name, producer=False):
        self.args = args
        self.name = name
        self.dir = os.path.join(args.work, name)
        self.socket = socket_paths.socket_path(os.path.join(self.dir, 'socket'))
        self.log_path = os.path.join(args.work, name + '.log')
        self.producer = producer
        self.child = None

    def start(self):
        os.makedirs(self.dir, exist_ok=True)
        argv = [os.path.join(self.args.tools, 'psinode-rs'), self.dir, '--insecure-test-mode', '-l', self.socket,
                '--host', self.args.host, '--artifacts', os.path.join(self.args.work, 'artifacts')]
        if self.producer:
            argv += ['-p', PRODUCER]
        env = dict(os.environ, PSINODE_RS_PREFIX=self.args.build)
        log = open(self.log_path, 'a')
        self.child = subprocess.Popen(limited(argv, self.args.node_seconds), stdout=log, stderr=log, env=env)
        deadline = time.time() + 120
        while time.time() < deadline:
            if self.child.poll() is not None:
                raise Exception('%s stopped with status %s: see %s' % (self.name, self.child.returncode, self.log_path))
            try:
                self.get('x-admin', '/native/admin/rs/status', timeout=5)
                return self
            except Exception:
                time.sleep(0.2)
        raise Exception('%s did not answer in 120 s' % self.name)

    def stop(self):
        if self.child is not None and self.child.poll() is None:
            self.child.terminate()
            try:
                self.child.wait(60)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()
        self.child = None

    def log(self):
        with open(self.log_path, errors='replace') as f:
            return f.read()

    def get(self, service, target, timeout=60):
        """(status, body) of GET http://[<service>.]<host><target>, the body
        as it is sent to a client that takes Brotli."""
        host = ('%s.' % service if service else '') + self.args.host
        connection = http.client.HTTPConnection('localhost', timeout=timeout)
        connection.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        connection.sock.settimeout(timeout)
        try:
            connection.sock.connect(self.socket)
            connection.request('GET', target, headers={'Host': host, 'Connection': 'close', 'Accept-Encoding': 'br'})
            reply = connection.getresponse()
            return reply.status, reply.read()
        finally:
            connection.close()

    def head(self):
        return json.loads(self.get('x-admin', '/native/admin/rs/status', timeout=10)[1])['head']['blockNum']

    def node_args(self):
        return ['-a', 'http://%s/' % self.args.host, '--proxy', 'unix:' + self.socket]


def wait(what, f, limit):
    deadline = time.time() + limit
    while time.time() < deadline:
        try:
            value = f()
            if value:
                return value
        except Exception:
            pass
        time.sleep(0.5)
    raise Exception('timed out after %d s: %s' % (limit, what))


def said(r):
    return (r.stdout + r.stderr).strip().replace('\n', ' | ')[-600:]


def shown(body):
    """A reply's body for a line of this script: the words of a node's
    error reply (a service's are given as the hex of their bytes), or the
    start of the body."""
    try:
        error = json.loads(body)['error']
        if not isinstance(error, dict):
            return str(error)
        return error.get('message') or bytes.fromhex(error['bytes']).decode()
    except Exception:
        return repr(body[:200])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='gives rust/release/psibase and share/psibase/packages')
    parser.add_argument('--tools', required=True, help='the directory of psinode-rs and its two snapshot programs')
    parser.add_argument('--work', required=True, help='scratch directory (must not exist or be empty)')
    parser.add_argument('--host', default='psibase.localhost', help='the host name of the test network')
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--node-seconds', type=int, default=1500, help='the most a node of this run lives')
    args = parser.parse_args()
    args.build = os.path.abspath(args.build)
    args.tools = os.path.abspath(args.tools)
    args.work = socket_paths.work_path(args.work)
    os.makedirs(args.work, exist_ok=True)
    if os.listdir(args.work):
        sys.exit('--work must be empty')
    psibase = os.path.join(args.build, 'rust', 'release', 'psibase')
    tool_env = dict(os.environ, PSINODE_RS_PREFIX=args.build)
    nodes = []
    failures = []

    def check(ok, text):
        print(('ok    ' if ok else 'FAIL  ') + text, flush=True)
        if not ok:
            failures.append(text)
        return ok

    def tool(name, argv, seconds=600):
        started = time.time()
        r = subprocess.run(limited([os.path.join(args.tools, name)] + argv, seconds), capture_output=True, text=True,
                           env=tool_env)
        return r, time.time() - started

    try:
        a = Node(args, 'a', producer=True).start()
        nodes.append(a)
        source = '--package-source=' + os.path.join(args.build, 'share', 'psibase', 'packages')
        started = time.time()
        r = subprocess.run(limited([psibase, 'boot'] + a.node_args() + ['-p', PRODUCER, source] + PACKAGES, 900),
                           capture_output=True, text=True)
        if not check(r.returncode == 0, 'boot %s in %.0f s%s' % (' '.join(PACKAGES), time.time() - started,
                                                              '' if r.returncode == 0 else ': ' + said(r))):
            raise Exception('no chain')
        wait('a has a chain', lambda: a.head() >= 3, 120)

        # ---- the four addresses, on the chain the image is cut from ----------
        status, listing = a.get('ipfs', '/@%s/site' % LISTED)
        if not check(status == 200, 'a lists the pages of %s: %d' % (LISTED, status)):
            raise Exception('no listing: %r' % listing[:200])
        by_id = next(entry['handle'] for entry in json.loads(listing)['entries'] if entry['kind'] == 'file')
        asked = [('accounts', '/'), ('ipfs', '/'), ('common-api', '/common/common-lib.js'), ('ipfs', '/ipfs/' + by_id)]

        def name(address):
            return 'http://%s%s%s' % (address[0] + '.' if address[0] else '', args.host, address[1])

        before = {}
        for address in asked:
            status, body = a.get(*address)
            before[address] = (status, body)
            check(status == 200 and len(body) > 0, 'a answers %s: %d, %d bytes, sha256 %s'
                  % (name(address), status, len(body), hashlib.sha256(body).hexdigest()[:16]))
        if failures:
            raise Exception('the chain the image is cut from does not answer the four addresses')

        # ---- a signed state, and the image of it ----------------------------
        actions = os.path.join(args.work, 'snap.json')
        with open(actions, 'w') as f:
            json.dump([{'sender': 'transact', 'service': 'transact', 'method': 'setSnapTime', 'data': {'seconds': 1}}], f)
        r = subprocess.run(limited([psibase, 'push'] + a.node_args() + [actions], 120), capture_output=True, text=True)
        check(r.returncode == 0, 'setSnapTime 1%s' % ('' if r.returncode == 0 else ': ' + said(r)))
        wait('the producer verified a state checksum', lambda: 'Verified state checksum' in a.log(), 120)
        # (the pages again, at the block the image will be of or after it:
        # what a answers must not have changed under the test)
        for address in asked:
            check(a.get(*address) == before[address], 'a answers %s the same after the signed state' % name(address))
        a.stop()
        image = os.path.join(args.work, 'chain.snapshot')
        r, seconds = tool('psinode-rs-create-snapshot', [a.dir, image])
        made = check(r.returncode == 0 and os.path.exists(image), 'psinode-rs-create-snapshot in %.1f s: %s' % (seconds, said(r)))
        if made:
            print('      the image: %d bytes' % os.path.getsize(image), flush=True)

        # ---- a chain started from the image ---------------------------------
        b = Node(args, 'b')
        if made:
            r, seconds = tool('psinode-rs-load-snapshot', ['--artifacts', os.path.join(args.work, 'artifacts'), b.dir, image])
            loaded = check(r.returncode == 0, 'psinode-rs-load-snapshot in %.1f s: %s' % (seconds, said(r)))
            if loaded:
                b.start()
                nodes.append(b)
                for address in asked:
                    status, body = b.get(*address)
                    same = (status, body) == before[address]
                    check(same, 'the chain from the image answers %s as the chain it was cut from: %d, %d bytes%s'
                          % (name(address), status, len(body), '' if same else ': ' + shown(body)))
    except Exception as e:
        check(False, 'the run: %r' % (e,))
    finally:
        for node in nodes:
            node.stop()
    socket_paths.finish(args.work, not failures, args.keep)
    print('FAILED: %d' % len(failures) if failures else 'PASSED')
    sys.exit(1 if failures else 0)


if __name__ == '__main__':
    main()

#!/usr/bin/env python3
"""clpsi against a node of the new transaction form (gofractally/psibase#3275),
with nobody at the keyboard: the smallest walk that shows a sign-in taken and
one signed transaction applied.

It starts a node of its own in a run folder of its own, boots a chain there,
makes an account whose key is in a scratch vault, and shows three things:

  1. a sign-in signed by a key that is NOT the account's is refused by the
     node (so the walk is seen to tell refused from taken on this node);
  2. the sign-in with the account's key is taken (a sign-in names no block:
     index 0, 32 zero bytes, the flag that keeps it out of every block). The
     walk itself then asks the node what only that account is answered (its
     own balance), with the token of the sign-in and without it;
  3. ONE transaction by the account, sent through the tokens plugin the chain
     itself serves, is applied: clpsi reads the node's signing head, makes
     the header for it and signs for the block the head names. That it is on
     the chain is read from the node afterwards by the walk itself, with
     that token, not taken from clpsi.

THE NODE IS A TEST-MODE NODE (--insecure-test-mode: its vault is open with no
passkey and its socket is its admin) and listens on its unix socket ONLY: no
port, no certificate. A node as a person starts one is walked in a browser
(packages/local/XAdmin/ui/e2e/production-walk.mjs).

Usage:
  CLPSI_NODE=<build folder> python3 new_form_walk.py

Environment:
  CLPSI_NODE      a build folder: rust/rust-node-target/release/psinode-rs,
                  rust/release/psibase, rust/release/clpsi with vault.wasm
                  beside it, share/psibase/packages     [none: must be given]
  CLPSI_WALK_LOG  a file that does not exist yet: every line printed is
                  written there too                               [no file]

What it leaves: nothing. The run folder (mkdtemp under /tmp) holds the chain,
the vault's home and the HOME every child is given; the node is ended by the
handle it was started with, the vault by `clpsi vault stop`, and the folder
is removed after the node has ended. Nothing of the home of whoever runs it
is read or written. Exit 0: all three shown. Exit 1: one was not; the last
lines say which, with the words that were given.
"""
import http.client
import json
import os
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import time

BUILD = os.environ.get('CLPSI_NODE')
if not BUILD:
    sys.exit('CLPSI_NODE is not set: a build folder (see the head of rust/clpsi/tests/new_form_walk.py)')
NODE = BUILD + '/rust/rust-node-target/release/psinode-rs'
PSIBASE = BUILD + '/rust/release/psibase'
CLPSI = BUILD + '/rust/release/clpsi'
PACKAGES = BUILD + '/share/psibase/packages'
# A host name of the walk's own: nothing a browser or another chain on this machine uses.
HOST = 'clpsi-new-form.localhost'
LOG = os.environ.get('CLPSI_WALK_LOG')
# Where alice stands with the network's token, as the tokens service says: no row until she accepts it.
BALANCE = 'query { address(tokenId: 1, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0") { amount } }'


class Failed(Exception):
    """A step did not go as the walk needs; the text is what was said."""


def say(text=''):
    print(text, flush=True)
    if LOG:
        with open(LOG, 'a') as file:
            file.write(text + '\n')


def said(result):
    """What a command wrote, each line as it is."""
    for stream, text in (('out', result.stdout), ('err', result.stderr)):
        for line in text.strip().splitlines():
            say('      %s: %s' % (stream, line))


class OverSocket(http.client.HTTPConnection):
    """The node's unix socket: plain http, the service named by the Host of the request."""

    def __init__(self, path):
        super().__init__('localhost', timeout=30)
        self.path = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self.path)


class Walk:
    def __init__(self, run):
        self.run = run
        self.chain, self.home, self.socket = run + '/chain', run + '/home', run + '/chain/socket'
        for folder in (self.chain, self.home, run + '/user', run + '/tmp'):
            os.mkdir(folder)
        # Every child's whole environment: nothing of whoever runs the walk but PATH.
        self.env = {'PATH': os.environ.get('PATH', '/usr/bin:/bin'), 'HOME': run + '/user', 'TMPDIR': run + '/tmp',
                    'CLPSI_HOME': self.home, 'CLPSI_PASSPHRASE': 'not a secret: a walk', 'CLPSI_PASSPHRASE_STORE': 'file',
                    'CLPSI_PRIVATE': '1', 'CLPSI_LOG': self.home + '/dev.log', 'PSINODE_RS_PREFIX': BUILD,
                    'PSIBASE_ADMIN_ENROLL_PASSWORD': secrets.token_hex(12)}
        self.node_log = open(run + '/node.log', 'wb')
        self.node = subprocess.Popen([NODE, self.chain, '--producer', 'prod', '--host', HOST, '--listen', self.socket,
                                      '--insecure-test-mode'], env=self.env, stdin=subprocess.DEVNULL,
                                     stdout=self.node_log, stderr=subprocess.STDOUT)

    def command(self, words, stdin, seconds):
        how = {'input': stdin} if stdin is not None else {'stdin': subprocess.DEVNULL}
        return subprocess.run(words, env=self.env, capture_output=True, text=True, timeout=seconds, **how)

    def tool(self, *args, stdin=None):
        return self.command([PSIBASE, *args, '-a', 'http://%s/' % HOST, '--proxy', 'unix:' + self.socket], stdin, 600)

    def clpsi(self, *args, stdin=None):
        return self.command([CLPSI, '-a', 'http://%s/' % HOST, '--proxy', 'unix:' + self.socket, *args], stdin, 180)

    def must(self, result, what):
        """A step of the setup: its output, or its own words where it failed."""
        if result.returncode != 0:
            raise Failed('%s: exit %d: %s' % (what, result.returncode, (result.stderr or result.stdout).strip()[-800:]))
        say('  set up: ' + what)
        return result.stdout

    def ask(self, service, method, path, body=None, headers=None):
        """One request to the node, not through clpsi or the tool: (status, body)."""
        connection = OverSocket(self.socket)
        try:
            connection.request(method, path, body=body, headers=dict({'Host': '%s.%s' % (service, HOST)}, **(headers or {})))
            reply = connection.getresponse()
            return reply.status, reply.read()
        finally:
            connection.close()

    def until(self, what, probe, seconds=60):
        """Tries until `probe` gives something, the node ends, or the time is over."""
        end = time.time() + seconds
        while True:
            try:
                found = probe()
            except (OSError, http.client.HTTPException):
                found = None
            if found:
                return found
            if self.node.poll() is not None:
                raise Failed('the node ended (exit %s) before %s' % (self.node.returncode, what))
            if time.time() > end:
                raise Failed('%s: not within %d s' % (what, seconds))
            time.sleep(0.1)

    def head(self):
        status, body = self.ask('transact', 'GET', '/common/tapos/head', headers={'Accept': 'application/octet-stream'})
        return body if status == 200 else None

    def balance(self, token=None):
        """The tokens service's answer to BALANCE, asked by the walk itself: as nobody, or with a bearer token."""
        headers = {'Content-Type': 'application/graphql'}
        if token:
            headers['Authorization'] = 'Bearer ' + token
        status, body = self.ask('tokens', 'POST', '/graphql', body=BALANCE.encode(), headers=headers)
        return '%d %s' % (status, body.decode(errors='replace').strip())

    def logged(self, word):
        """The lines of clpsi's own log (the scratch home's) that have `word`: the last few."""
        try:
            lines = open(self.home + '/dev.log', errors='replace').read().splitlines()
        except OSError:
            lines = []
        return [line for line in lines if word in line.lower()][-5:]

    def walk(self):
        self.until('its socket was there', lambda: os.path.exists(self.socket))
        source = ['--package-source', PACKAGES]
        self.must(self.tool('boot', '-p', 'prod', *source, 'DevDefault'), 'a chain booted with DevDefault')
        head = self.until('the chain had a head', self.head)
        say('  the node answers GET /common/tapos/head with %d bytes' % len(head))
        self.must(self.tool('install', *source, '--local', '-y', 'XIndex', 'XEvents'), 'XIndex and XEvents on the node')
        self.must(self.tool('install', *source, '-y', 'Tokens'), 'the Tokens package')
        self.must(self.clpsi('vault', 'unlock', '--password-stdin', stdin='not a secret: a walk\'s vault\n'), 'a scratch vault, unlocked')
        public = self.must(self.clpsi('key', 'generate', 'alice'), 'a key `alice` made in the vault')
        self.must(self.clpsi('key', 'generate', 'other'), 'a key `other` made in the vault: no account has it')
        with open(self.run + '/alice.pub', 'w') as file:
            file.write(public.strip() + '\n')
        self.must(self.tool('create', '-k', self.run + '/alice.pub', 'alice'), 'the account alice, on the key `alice`')
        fuel = [{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
                 'data': {'token_id': 1, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': '0'},
                          'to': {'trustee': 'vserver', 'beneficiary': 'alice', 'kind': 31, 'tag': '0'},
                          'amount': {'value': 1000000}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0}}]
        self.must(self.tool('push', '-', stdin=json.dumps(fuel)), 'fuel for alice, from the treasury')

        say()
        say('1. A SIGN-IN SIGNED BY A KEY THAT IS NOT THE ACCOUNT\'S: clpsi login alice --key other')
        refused = self.clpsi('login', 'alice', '--key', 'other')
        say('   exit %d' % refused.returncode)
        said(refused)
        for line in self.logged('login'):
            say('      clpsi\'s log: ' + line)
        if refused.returncode == 0:
            raise Failed('a sign-in as alice signed by a key that is not hers was TAKEN')
        say('   REFUSED, as it must be. (The sentence is clpsi\'s for the node\'s refusal of that key.)')

        say()
        say('2. THE SIGN-IN: clpsi login alice')
        signed = self.clpsi('login', 'alice')
        say('   exit %d' % signed.returncode)
        said(signed)
        if signed.returncode != 0 or 'signed in as alice' not in signed.stdout + signed.stderr:
            raise Failed('the sign-in as alice was not taken')
        said(self.clpsi('whoami'))
        # What only alice is answered: her own balance. The walk asks the node itself, with the token the
        # node gave at this sign-in (clpsi keeps it in the scratch home's session.json; it is not printed).
        with open(self.home + '/session.json') as file:
            token = json.load(file).get('token')
        if not token:
            raise Failed('clpsi kept no token of the sign-in')
        nobody, before = self.balance(), self.balance(token)
        say('   the walk itself asks the node for alice\'s balance of token 1:')
        say('      with no token: ' + nobody)
        say('      with the token of this sign-in: ' + before)
        if 'permission denied' not in nobody or 'permission denied' in before or '"address":null' not in before.replace(' ', ''):
            raise Failed('the node does not answer the token of the sign-in as alice and nobody else')
        say('   TAKEN: the node answers that token as alice (no balance yet), and refuses the same request without it.')

        say()
        say('3. ONE TRANSACTION: clpsi call tokens accept_token {"token": 1} --yes')
        called = self.clpsi('call', 'tokens', 'accept_token', json.dumps({'token': 1}), '--yes')
        say('   exit %d' % called.returncode)
        said(called)
        applied = [line for line in called.stderr.splitlines() if line.startswith('clpsi: applied in block ')]
        if called.returncode != 0 or not applied:
            raise Failed('the transaction was not applied')
        after = self.until('the node showed what the transaction changed', lambda: [now for now in [self.balance(token)] if now != before], 30)[0]
        say('   after, the node says of that balance, asked by the walk itself: ' + after)
        if '"amount"' not in after:
            raise Failed('the node does not show the balance the transaction makes: ' + after)
        say('   APPLIED (%s), and the node shows the balance it made.' % applied[-1][len('clpsi: '):])

    def vault_gone(self, seconds=10):
        """The vault process of the scratch home, asked to stop: whether the pid it wrote for itself is gone."""
        try:
            pid = int(open(self.home + '/vault.pid').read().strip())
        except (OSError, ValueError):
            pid = None
        for words in (['broker', 'stop'], ['vault', 'stop']):
            try:
                self.command([CLPSI, *words], None, 30)
            except (OSError, subprocess.TimeoutExpired):
                pass
        end = time.time() + seconds
        while pid is not None and subprocess.run(['ps', '-p', str(pid)], capture_output=True).returncode == 0:
            if time.time() > end:
                return False
            time.sleep(0.1)
        return True

    def end(self):
        """The vault asked to stop, the node ended by its handle and waited for; only then the folder goes."""
        gone = self.vault_gone()
        self.node.terminate()
        try:
            self.node.wait(30)
        except subprocess.TimeoutExpired:
            self.node.kill()
            self.node.wait()
        self.node_log.close()
        if gone:
            shutil.rmtree(self.run)
            say('ended: the node (exit %s) and the vault; the run folder is removed' % self.node.returncode)
        else:
            say('NOT STOPPED: the vault process of %s; the run folder is NOT removed' % self.home)
        return gone


def main():
    for needed in (NODE, PSIBASE, CLPSI, CLPSI[:-len('clpsi')] + 'vault.wasm', PACKAGES):
        if not os.path.exists(needed):
            sys.exit('CLPSI_NODE has no ' + needed[len(BUILD) + 1:])
    if LOG:
        try:
            open(LOG, 'x').close()
        except FileExistsError:
            sys.exit('CLPSI_WALK_LOG names a file that exists: name a new one')
    say('clpsi on a node of the new transaction form. THE NODE IS A TEST-MODE NODE (--insecure-test-mode: its vault')
    say('is open with no passkey, its socket is its admin), reached over its unix socket only. The production-mode')
    say('run is the browser walk\'s.')
    run = tempfile.mkdtemp(prefix='clpsi-new-form-', dir='/tmp')
    try:
        walk = Walk(run)
    except OSError as error:
        # (No node was started: nothing to wait for.)
        shutil.rmtree(run)
        say('FAILED: the node could not be started: %s' % error)
        return 1
    failed = None
    try:
        walk.walk()
    except (Failed, OSError, subprocess.TimeoutExpired) as error:
        failed = '%s' % error
    finally:
        if failed:
            try:
                tail = open(run + '/node.log', errors='replace').read().splitlines()[-25:]
            except OSError:
                tail = []
            say()
            say('the node\'s last lines:')
            for line in tail:
                say('      node: ' + line)
        gone = walk.end()
    say()
    if failed:
        say('FAILED: ' + failed)
    else:
        say('RESULT: the sign-in under another key was refused; the sign-in was taken; one transaction was applied and is on the chain.')
    return 0 if not failed and gone else 1


if __name__ == '__main__':
    sys.exit(main())

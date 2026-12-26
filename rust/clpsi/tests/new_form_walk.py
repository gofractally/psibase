#!/usr/bin/env python3
"""clpsi against a node of the new transaction form (gofractally/psibase#3275),
with nobody at the keyboard: the smallest walk that shows a sign-in taken, one
signed transaction applied, and a plugin handed what its own actions answered
(gofractally/psibase#3303) from a real node's reply.

It starts a node of its own in a run folder of its own, boots a chain there,
makes two accounts whose keys are in a scratch vault, and shows six things:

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
     that token, not taken from clpsi. clpsi's own log then says what the
     plugin was handed for it: one answer for each action the plugin added,
     each of 0 bytes (the action returns nothing, and then the node's reply
     has no list at all: every answer is empty, which is not "no answers");
  4. one more, whose action RETURNS a value (the tokens plugin's `create`:
     the service gives the new token's number): clpsi's log says the plugin
     was handed an answer longer than 0 bytes for it, read from the list in
     the node's reply. That the token is there, and alice's, is read from
     the node by the walk itself;
  5. AN ACCOUNT WHOSE KEY IS STORED WITH ANOTHER CHECKER THAN ITS TYPE'S
     DEFAULT (bob: a P-256 key stored with verify-br1, where the default of
     the type is verify-r1) signs in and has one transaction applied. The
     claim of a stored key names the checker the account's record holds
     beside that key (8 bytes: the id of the code that checks it; the walk
     holds them to the ids `clpsi checkers` reads from the node's list),
     read from the node just before each signing by a prepared question
     (rust/clpsi/src/checker.rs); the auth service counts no other claim. A
     client that names the default checker of the key's type for every key
     is refused by the node at this step, at the sign-in. The node's whole
     list of checkers is shown first, as `clpsi checkers` prints it: which
     checkers a chain has, and the code each holds, is the chain's to say,
     so none of it is held;
  6. clpsi's own log says of every claim made in steps 1 to 5 where its
     checker was taken from: the place of the account's record the key
     stands at, or that no record holds the key (step 1's key, which is no
     account's). The line has no key and no checker.

What a plugin is handed is clpsi's to say and nobody else's: steps 3 and 4
read it from the line clpsi writes in its log for every applied transaction
(driver.rs, `OwnActions::said`), which has lengths and no answer's value.

THE NODE IS A TEST-MODE NODE (--insecure-test-mode: its vault is open with no
passkey and its socket is its admin) and listens on its unix socket ONLY: no
port, no certificate. A node as a person starts one is walked in a browser
(packages/local/XAdmin/ui/e2e/production-walk.mjs).

Usage:
  CLPSI_NODE=<build folder> python3 new_form_walk.py

Environment:
  CLPSI_NODE        a build folder: rust/rust-node-target/release/psinode-rs,
                    rust/release/psibase, share/psibase/packages. Nothing is
                    written there                       [none: must be given]
  CLPSI_WALK_CLPSI  the clpsi to walk with, the vault's module beside it as
                    vault.wasm: for a build folder that has no clpsi of its
                    own     [the build folder's rust/release/clpsi]
  CLPSI_WALK_LOG    a file that does not exist yet: every line printed is
                    written there too                             [no file]

What it leaves: nothing. The run folder (mkdtemp under /tmp) holds the chain,
the vault's home and the HOME every child is given; the node is ended by the
handle it was started with, the vault by `clpsi vault stop`, and the folder
is removed after the node has ended. Nothing of the home of whoever runs it
is read or written. Exit 0: all six shown. Exit 1: one was not; the last
lines say which, with the words that were given.
"""
import http.client
import json
import os
import re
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
CLPSI = os.environ.get('CLPSI_WALK_CLPSI') or BUILD + '/rust/release/clpsi'
PACKAGES = BUILD + '/share/psibase/packages'
# A host name of the walk's own: nothing a browser or another chain on this machine uses.
HOST = 'clpsi-new-form.localhost'
LOG = os.environ.get('CLPSI_WALK_LOG')
# Where an account stands with the network's token, as the tokens service says: no row until it accepts it.
BALANCE = 'query { address(tokenId: 1, trustee: "%s", beneficiary: "%s", kind: 0, tag: "0") { amount } }'
# What an account's auth-sig record holds beside its owner key and beside its active key: `checker`, the 8 bytes each is
# stored with (the id of the code that checks its signatures; in a text answer a list of 8 numbers). The walk asks in
# text: it has no compiler for the prepared question clpsi posts to /pql. clpsi's own asking is what steps 1 to 5 run.
RECORD = 'query { account(name: "%s") { owner { checker } active { checker } } }'
# clpsi's line in its own log for every claim it makes for a key (rust/clpsi/src/checker.rs, `TakenFrom`): whose claim,
# and where its checker was taken from. Nothing else is in it: no key, no checker.
CLAIM = "the claim's checker for "
FROM_RECORD = CLAIM + '%s: the one its record holds beside the %s key'
NO_RECORD = CLAIM + '%s: no record holds this key'
# A token's public record, by its number: null where there is none.
TOKEN = 'query { token(tokenId: %d) { issuer precision } }'
# clpsi's line in its own log for an applied transaction (driver.rs, `OwnActions::said`): the block, how many actions
# were pushed, where the submitting plugin's own stand among them, and how many answers it was handed, of how many
# bytes each. (Where it was handed none the line ends otherwise, with what the node's reply looked like.)
HANDED = re.compile(r"transaction [0-9a-f]{64}: applied in block (\d+)\. Actions pushed: (\d+); the submitting plugin's own: "
                    r"\[([0-9, ]*)\]; answers handed to it: (\d+), of \[([0-9, ]*)\] bytes$")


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
        # For step 6: each signing of the walk, the line the walk expects of it in clpsi's log, and the lines there are.
        self.claimed = []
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

    def balance(self, token=None, account='alice'):
        """The tokens service's answer to BALANCE for `account`, asked by the walk itself: as nobody, or with a bearer token."""
        headers = {'Content-Type': 'application/graphql'}
        if token:
            headers['Authorization'] = 'Bearer ' + token
        status, body = self.ask('tokens', 'POST', '/graphql', body=(BALANCE % (account, account)).encode(), headers=headers)
        return '%d %s' % (status, body.decode(errors='replace').strip())

    def stored(self, account):
        """The auth-sig service's answer to RECORD for `account`, asked by the walk itself as nobody."""
        status, body = self.ask('auth-sig', 'POST', '/graphql', body=(RECORD % account).encode(), headers={'Content-Type': 'application/graphql'})
        return '%d %s' % (status, body.decode(errors='replace').strip())

    @staticmethod
    def beside(answer):
        """The 8 bytes an answer of `stored` shows beside the owner key and beside the active key, each as 16 hex digits;
        None where the answer is no record with them."""
        try:
            record = json.loads(answer.split(' ', 1)[1])['data']['account']
            return [bytes(record[place]['checker']).hex() for place in ('owner', 'active')]
        except (IndexError, KeyError, TypeError, ValueError):
            return None

    def checker(self, name):
        """The id of the code the checker account `name` holds now, as `clpsi checkers` reads it from the node's own list
        (GET /common/checkers): 16 hex digits."""
        said = self.clpsi('checkers', name)
        found = re.fullmatch(r'([0-9a-f]{16})\n', said.stdout)
        if said.returncode != 0 or not found:
            raise Failed('clpsi checkers %s: exit %d: %s' % (name, said.returncode, (said.stderr or said.stdout).strip()[-400:]))
        return found.group(1)

    def claims(self):
        """Every line of clpsi's own log that says where a claim's checker was taken from, in the log's order."""
        try:
            lines = open(self.home + '/dev.log', errors='replace').read().splitlines()
        except OSError:
            lines = []
        return [line for line in lines if CLAIM in line]

    def signing(self, what, expected, *args):
        """A clpsi command that signs for an account. The lines clpsi's log gained while it ran, of where a claim's
        checker was taken from, are kept with the line the walk expects there: step 6 shows and checks them."""
        before = len(self.claims())
        result = self.clpsi(*args)
        self.claimed.append((what, expected, self.claims()[before:]))
        return result

    def logged(self, word):
        """The lines of clpsi's own log (the scratch home's) that have `word`: the last few."""
        try:
            lines = open(self.home + '/dev.log', errors='replace').read().splitlines()
        except OSError:
            lines = []
        return [line for line in lines if word in line.lower()][-5:]

    def token(self, number):
        """The tokens service's public answer about the token of that number, asked by the walk itself as nobody."""
        status, body = self.ask('tokens', 'POST', '/graphql', body=(TOKEN % number).encode(), headers={'Content-Type': 'application/graphql'})
        return '%d %s' % (status, body.decode(errors='replace').strip())

    def handed(self, applied, so_far):
        """What clpsi's own log says the submitting plugin was handed for the transaction clpsi just told the person
        of (`applied`: "clpsi: applied in block N"): where its own actions stand among those pushed, and how many
        bytes each answer handed to it is. The log has one such line for each transaction applied through clpsi,
        `so_far` of them by now. A line that says NO answers were handed on ends the walk, with the line: it says
        what the node's reply looked like."""
        lines = self.logged('answers handed to it')
        for line in lines[-1:]:
            say('      clpsi\'s log: ' + line)
        if len(lines) != so_far:
            raise Failed('clpsi\'s log has %d lines of what a plugin was handed; %d transactions were applied through it' % (len(lines), so_far))
        found = HANDED.search(lines[-1])
        if not found:
            raise Failed('clpsi handed the plugin NO ANSWERS for an applied transaction: ' + lines[-1])
        block, pushed, own, count, lengths = found.groups()
        own, lengths = [int(n) for n in own.split(',') if n.strip()], [int(n) for n in lengths.split(',') if n.strip()]
        if applied != 'clpsi: applied in block ' + block:
            raise Failed('the line of clpsi\'s log is of block %s, and clpsi said: %s' % (block, applied))
        if not own or len(lengths) != len(own) or int(count) != len(own) or max(own) >= int(pushed):
            raise Failed('the plugin was not handed one answer for each action it added: ' + lines[-1])
        return own, lengths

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
        # bob's key is of the same type as alice's (P-256). The tool stores it with the second checker the chain has
        # for that type (its `VERIFIER=KEY`): bob's record holds verify-br1 beside it, where the type's default is verify-r1.
        public = self.must(self.clpsi('key', 'generate', 'bob'), 'a key `bob` made in the vault')
        with open(self.run + '/bob.pub', 'w') as file:
            file.write(public.strip() + '\n')
        self.must(self.tool('create', '-k', 'verify-br1=' + self.run + '/bob.pub', 'bob'), 'the account bob, on the key `bob`, STORED WITH THE CHECKER verify-br1')
        for account in ('alice', 'bob'):
            fuel = [{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
                     'data': {'token_id': 1, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': '0'},
                              'to': {'trustee': 'vserver', 'beneficiary': account, 'kind': 31, 'tag': '0'},
                              'amount': {'value': 1000000}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0}}]
            self.must(self.tool('push', '-', stdin=json.dumps(fuel)), 'fuel for %s, from the treasury' % account)

        say()
        say('1. A SIGN-IN SIGNED BY A KEY THAT IS NOT THE ACCOUNT\'S: clpsi login alice --key other')
        refused = self.signing('the sign-in as alice under the key `other`', NO_RECORD % 'alice', 'login', 'alice', '--key', 'other')
        say('   exit %d' % refused.returncode)
        said(refused)
        for line in self.logged('login'):
            say('      clpsi\'s log: ' + line)
        if refused.returncode == 0:
            raise Failed('a sign-in as alice signed by a key that is not hers was TAKEN')
        say('   REFUSED, as it must be. (The sentence is clpsi\'s for the node\'s refusal of that key.)')

        say()
        say('2. THE SIGN-IN: clpsi login alice')
        signed = self.signing('the sign-in as alice', FROM_RECORD % ('alice', 'owner'), 'login', 'alice')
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
        called = self.signing('alice\'s transaction (accept_token)', FROM_RECORD % ('alice', 'owner'),
                              'call', 'tokens', 'accept_token', json.dumps({'token': 1}), '--yes')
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
        own, lengths = self.handed(applied[-1], 1)
        if any(lengths):
            raise Failed('`accept` returns nothing, and the plugin was handed an answer that is not empty: of %s bytes' % lengths)
        say('   HANDED: %d, one for each action the plugin added (at %s of the transaction), each empty: the action returns' % (len(own), own))
        say('   nothing. clpsi found the run of the transaction in the node\'s reply, which then has no list of answers.')

        say()
        say('4. A TRANSACTION WHOSE ACTION RETURNS A VALUE: clpsi call tokens create {"precision": 4, "max_issued": "1000"} --yes')
        # The number the next token gets: the first the node says is no token's yet (asked by the walk itself).
        number, answer = 0, ''
        while '"token":null' not in answer.replace(' ', ''):
            number += 1
            answer = self.token(number)
            if not answer.startswith('200 ') or '"errors"' in answer or number > 200:
                raise Failed('the node did not answer about token %d: %s' % (number, answer))
        say('   before, the node says of token %d, asked by the walk itself: %s' % (number, answer))
        made = self.signing('alice\'s transaction (create)', FROM_RECORD % ('alice', 'owner'),
                            'call', 'tokens', 'create', json.dumps({'precision': 4, 'max_issued': '1000'}), '--yes')
        say('   exit %d' % made.returncode)
        said(made)
        applied = [line for line in made.stderr.splitlines() if line.startswith('clpsi: applied in block ')]
        if made.returncode != 0 or not applied:
            raise Failed('the transaction was not applied')
        there = self.until('the node showed the token', lambda: [now for now in [self.token(number)] if '"token":null' not in now.replace(' ', '')], 30)[0]
        say('   after: ' + there)
        if '"issuer":"alice"' not in there.replace(' ', ''):
            raise Failed('the node does not show a token of alice\'s at that number: ' + there)
        own, lengths = self.handed(applied[-1], 2)
        if len(own) != 1 or lengths[0] == 0:
            raise Failed('`create` returns the new token\'s number, and the plugin was not handed it: answers of %s bytes for its actions at %s' % (lengths, own))
        say('   HANDED: an answer of %d bytes for the one action the plugin added (at %d of the transaction): what `create`' % (lengths[0], own[0]))
        say('   returned, read from the list in the node\'s reply. Its value is not in the log.')

        say()
        say('5. AN ACCOUNT WHOSE KEY IS STORED WITH ANOTHER CHECKER THAN ITS TYPE\'S DEFAULT: clpsi login bob, then one transaction')
        # The node's whole list, as it answers it now: shown, and nothing of it is held (which checkers a chain has, and
        # the code each holds, is the chain's to say). The two this step tells apart are then asked for by name.
        listed = self.clpsi('checkers')
        if listed.returncode != 0:
            raise Failed('clpsi checkers: exit %d: %s' % (listed.returncode, (listed.stderr or listed.stdout).strip()[-400:]))
        say('   the node\'s list of checkers (GET /common/checkers), each entry as `clpsi checkers` prints it:')
        for line in listed.stdout.splitlines():
            say('      ' + line)
        ids = dict((name, self.checker(name)) for name in ('verify-r1', 'verify-br1'))
        for name in ('verify-r1', 'verify-br1'):
            say('   the node lists for %s, as `clpsi checkers` reads it, the code %s' % (name, ids[name]))
        if ids['verify-r1'] == ids['verify-br1']:
            raise Failed('the node lists one code for verify-r1 and for verify-br1: this step cannot tell their claims apart')
        held = dict((account, self.stored(account)) for account in ('alice', 'bob'))
        for account in ('alice', 'bob'):
            say('   the node says of %s\'s record, asked by the walk itself: %s' % (account, held[account]))
        if (self.beside(held['alice']) != [ids['verify-r1']] * 2
                or self.beside(held['bob']) != [ids['verify-br1']] * 2):
            raise Failed('the node does not show the id of verify-r1\'s code beside both of alice\'s keys and the id of '
                         'verify-br1\'s beside both of bob\'s')
        signed = self.signing('the sign-in as bob', FROM_RECORD % ('bob', 'owner'), 'login', 'bob')
        say('   exit %d' % signed.returncode)
        said(signed)
        if signed.returncode != 0 or 'signed in as bob' not in signed.stdout + signed.stderr:
            raise Failed('the sign-in as bob was not taken: the node takes his key only with a claim that names verify-br1, '
                         'the checker his record holds beside it')
        with open(self.home + '/session.json') as file:
            token = json.load(file).get('token')
        if not token:
            raise Failed('clpsi kept no token of the sign-in as bob')
        before = self.balance(token, 'bob')
        say('   the walk itself asks the node for bob\'s balance of token 1, with the token of this sign-in: ' + before)
        if 'permission denied' in before or '"address":null' not in before.replace(' ', ''):
            raise Failed('the node does not answer the token of the sign-in as bob')
        called = self.signing('bob\'s transaction (accept_token)', FROM_RECORD % ('bob', 'owner'),
                              'call', 'tokens', 'accept_token', json.dumps({'token': 1}), '--yes')
        say('   exit %d' % called.returncode)
        said(called)
        applied = [line for line in called.stderr.splitlines() if line.startswith('clpsi: applied in block ')]
        if called.returncode != 0 or not applied:
            raise Failed('bob\'s transaction was not applied')
        after = self.until('the node showed what bob\'s transaction changed', lambda: [now for now in [self.balance(token, 'bob')] if now != before], 30)[0]
        say('   after, the node says of that balance, asked by the walk itself: ' + after)
        if '"amount"' not in after:
            raise Failed('the node does not show the balance bob\'s transaction makes: ' + after)
        say('   TAKEN AND APPLIED (%s): both claims named the checker bob\'s record holds beside his key, and the node' % applied[-1][len('clpsi: '):])
        say('   counted them. (It counts no claim of that key that names verify-r1, the default of the key\'s type.)')

        say()
        say('6. WHERE EACH CLAIM\'S CHECKER WAS TAKEN FROM, as clpsi\'s own log says it for every signing above')
        for what, expected, lines in self.claimed:
            for line in lines:
                say('      clpsi\'s log, %s: %s' % (what, line))
            if not lines:
                raise Failed('clpsi\'s log does not say where the checker was taken from for %s' % what)
            if any(line != expected for line in lines):
                raise Failed('clpsi\'s log does not say of %s: %s' % (what, expected))
        say('   SAID for each of the %d signings, and nothing else in the line: the place of the record the key stands at;' % len(self.claimed))
        say('   for the key that is no account\'s, that no record holds it.')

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
    for needed in (NODE, PSIBASE, PACKAGES):
        if not os.path.exists(needed):
            sys.exit('CLPSI_NODE has no ' + needed[len(BUILD) + 1:])
    # (clpsi's vault process finds its module beside the program it was started from.)
    for needed in (CLPSI, os.path.join(os.path.dirname(CLPSI), 'vault.wasm')):
        if not os.path.exists(needed):
            sys.exit('there is no ' + needed + ': the clpsi to walk with, and vault.wasm beside it (CLPSI_WALK_CLPSI)')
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
        say('RESULT: the sign-in under another key was refused; the sign-in was taken; one transaction was applied and is on the chain;')
        say('the plugin was handed what its own actions answered, read from the node\'s replies: nothing, and a value; an account')
        say('whose key is stored with another checker than its type\'s default signed in and had a transaction applied; clpsi\'s')
        say('log says of every claim where its checker was taken from.')
    return 0 if not failed and gone else 1


if __name__ == '__main__':
    sys.exit(main())

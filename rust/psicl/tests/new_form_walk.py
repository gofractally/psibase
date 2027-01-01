#!/usr/bin/env python3
"""psicl against a node of the new transaction form (gofractally/psibase#3275),
with nobody at the keyboard: the smallest walk that shows a sign-in taken, one
signed transaction applied, and a plugin handed what its own actions answered
(gofractally/psibase#3303) from a real node's reply.

It starts a node of its own in a run folder of its own, boots a chain there,
makes accounts whose keys are in a scratch vault, and shows thirteen things:

  1. a sign-in signed by a key that is NOT the account's is refused by the
     node (so the walk is seen to tell refused from taken on this node);
  2. the sign-in with the account's key is taken (a sign-in names no block:
     index 0, 32 zero bytes, the flag that keeps it out of every block). The
     walk itself then asks the node what only that account is answered (its
     own balance), with the token of the sign-in and without it;
  3. ONE transaction by the account, sent through the tokens plugin the chain
     itself serves, is applied: psicl reads the node's signing head, makes
     the header for it and signs for the block the head names. That it is on
     the chain is read from the node afterwards by the walk itself, with
     that token, not taken from psicl. psicl's own log then says what the
     plugin was handed for it: one answer for each action the plugin added,
     each of 0 bytes (the action returns nothing, and then the node's reply
     has no list at all: every answer is empty, which is not "no answers");
  4. one more, whose action RETURNS a value (the tokens plugin's `create`:
     the service gives the new token's number): psicl's log says the plugin
     was handed an answer longer than 0 bytes for it, read from the list in
     the node's reply. That the token is there, and alice's, is read from
     the node by the walk itself;
  5. AN ACCOUNT WHOSE KEY IS STORED WITH ANOTHER CHECKER THAN ITS TYPE'S
     DEFAULT (bob: a P-256 key stored with verify-br1, where the default of
     the type is verify-r1) signs in and has one transaction applied. The
     claim of a stored key names the checker the account's record holds
     beside that key (32 bytes: the hash of the code that checks it; the
     walk holds them to the hashes `psicl checkers` reads from the node's
     list),
     read from the node just before each signing by a prepared question
     (rust/psicl/src/checker.rs); the auth service counts no other claim. A
     client that names the default checker of the key's type for every key
     is refused by the node at this step, at the sign-in. The node's whole
     list of checkers is shown first, as `psicl checkers` prints it: which
     checkers a chain has, and the code each holds, is the chain's to say,
     so none of it is held;
  6. A QUESTION TO A SERVICE'S /pql BY THE OTHER TWO ROADS (the record's
     question of step 5 is the first). A plugin's read over http: nothing
     more is run for it; the walk tells what the tokens service answers
     GET /pql-schema, whose queries are pql only, so every read of steps 3
     to 5 went that road. A SUBSCRIPTION: bob is first sent one unit of the
     token from the chain's treasury, which waits for his decision (the
     wallet's first screen does not count a token one holds nothing of, and
     he accepts nothing here); then the wallet's own view is opened with
     nobody at it (`psicl open tokens --headless`) until it says it is live
     and that one transfer waits. The wallet makes that count, and the head
     block it names, only of what its subscription brings, and psicl
     answers a subscription only with what came over the event socket: the
     count is held, and the token's name on the screen as a name only (a
     token's details may also come by a plain read). No log line of psicl's
     says that a subscription was made; the step tells whether the node's
     log has one;
  7. THE SIGN-IN SCREEN of the full-screen terminal: on the landing page
     `s`, and another account's row pressed. Its trial sign-in
     (driver.rs, `try_sign_in`) and the sign-in the terminal then makes
     reach the same signing as `psicl login`, and say so in the log;
  8. AN ACCOUNT WHOSE ACTIVE KEY IS ANOTHER THAN ITS OWNER KEY (carol): a
     secp256k1 owner key, a P-256 active key stored with verify-br1, so the
     two places of her record hold different hashes. A sign-in and a
     transaction under the active key, a sign-in under the owner key (a
     secp256k1 signature by the vault): each claim names the hash of its own
     place. The terminal cannot change a key (auth-sig's client plugin only
     reads), so the changes of steps 8 to 10 are sent with the tool, signed
     by her owner key: a key THE WALK MAKES NEW AT EVERY RUN from the
     system's random source, in a file of the run folder that only its
     owner reads, which goes with the folder and is never printed;
  9. A KEY'S CHECKER REPLACED, THEN THE KEY. The same active key stored with
     its type's default checker: the next sign-in and transaction are taken
     only with the new hash, so the record was read again, not remembered
     (and the node's word to the token of the sign-in before the change is
     told). Then another active key: the old one is refused, as a key no
     record holds, and the new one taken. What the node says after that
     change to the token of a sign-in made under the key that was replaced
     is told, not held (gofractally/psibase#2817);
 10. THE OWNER KEY REPLACED: requested by the owner key, it WAITS and the
     account is paused (what the node and psicl say to a sign-in then is
     TOLD, not held); confirmed by her partner, the old owner key is
     refused and the new one taken;
 11. A KEY NO RECORD HOLDS, TAKEN: dan's auth service takes every claim
     (auth-any). The key of step 1, with the same hash, signs in as dan and
     has a transaction applied: the code of that hash is run and says yes.
     It proves nothing about who dan is;
 12. A CHECKER ACCOUNT GIVEN OTHER CODE, as the walk's last act on its
     chain: the tool gives verify-r1 the code of a test service that takes
     no signature (the build folder's test-services/VerifyMirror), sent as
     the account itself; the walk sends it fuel first, since an account the
     chain's own packages made has nothing to pay with (who pays is not
     the step's subject). The node's list then has another hash for
     verify-r1 and the same for every other checker. alice's record still
     holds the hash her key was stored with, whose code no checker account
     holds any more: her sign-in is taken and a transaction of hers applied,
     checked by the code of that hash. dan's key is in no record, so its
     claim names the code verify-r1 holds NOW: that sign-in is refused, in
     the node's words for a proof the claim's code did not accept. An
     account made while the other code stands (erin) is told, not held;
 13. psicl's own log says of every claim it made for a signing the walk
     holds, in steps 1 to 12, where its checker was taken from: the place
     of the account's record the key stands at, or that no record holds
     the key. The line has no key and no checker.

NOT SHOWN: a PRIOR owner key (a record has one only when a change of the
owner key took effect unconfirmed, after its pause of an hour at least);
evidence claims.

What a plugin is handed is psicl's to say and nobody else's: steps 3 and 4
read it from the line psicl writes in its log for every applied transaction
(driver.rs, `OwnActions::said`), which has lengths and no answer's value.

THE PLANTED FAULTS. The lines a find would turn on (a hash beside a key, the
place a claim's checker was taken from, the token a screen lists, what
became of a sign-in) are held by `Walk.hold`, each with a planted fault: a
wrong expectation. Every line of psicl's log that step 13 compares has one.
PSICL_WALK_PLANTS=1 holds that too, in the same comparison at the same
line, which must then turn red; the walk says so of each and goes on. Such
a walk ends well only if every planted fault turned its line red.

THE NODE IS A TEST-MODE NODE (--insecure-test-mode: its vault is open with no
passkey and its socket is its admin) and listens on its unix socket ONLY: no
port, no certificate. A node as a person starts one is walked in a browser
(packages/local/XAdmin/ui/e2e/production-walk.mjs).

Usage:
  PSICL_NODE=<build folder> python3 new_form_walk.py

Environment:
  PSICL_NODE        a build folder: rust/rust-node-target/release/psinoder,
                    rust/release/psibase, share/psibase/packages,
                    test-services/VerifyMirror.wasm and its -schema.json.
                    Nothing is written there            [none: must be given]
  PSICL_WALK_PSICL  the psicl to walk with, the vault's module beside it as
                    vault.wasm: for a build folder that has no psicl of its
                    own     [the build folder's rust/release/psicl]
  PSICL_WALK_LOG    a file that does not exist yet: every line printed is
                    written there too                             [no file]
  PSICL_WALK_PLANTS 1: the planted faults are held too (see above)   [not]

What it leaves: nothing. The run folder (mkdtemp under /tmp) holds the chain,
the vault's home and the HOME every child is given; the node is ended by the
handle it was started with, the vault by `psicl vault stop`, and the folder
is removed after the node has ended. Nothing of the home of whoever runs it
is read or written. Exit 0: all thirteen shown (with the planted faults: and
each of them red). Exit 1: one was not; the last lines say which, with the
words that were given.
"""
import base64
import hashlib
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

BUILD = os.environ.get('PSICL_NODE')
if not BUILD:
    sys.exit('PSICL_NODE is not set: a build folder (see the head of rust/psicl/tests/new_form_walk.py)')
NODE = BUILD + '/rust/rust-node-target/release/psinoder'
PSIBASE = BUILD + '/rust/release/psibase'
PSICL = os.environ.get('PSICL_WALK_PSICL') or BUILD + '/rust/release/psicl'
PACKAGES = BUILD + '/share/psibase/packages'
# A host name of the walk's own: nothing a browser or another chain on this machine uses.
HOST = 'psicl-new-form.localhost'
LOG = os.environ.get('PSICL_WALK_LOG')
# Where an account stands with the network's token, as the tokens service says: no row until it accepts it.
BALANCE = 'query { address(tokenId: 1, trustee: "%s", beneficiary: "%s", kind: 0, tag: "0") { amount } }'
# What an account's auth-sig record holds beside its owner key and beside its active key: `checker`, the 32 bytes each is
# stored with (the hash of the code that checks its signatures; in a text answer its 64 hex digits). The walk asks in
# text: it has no compiler for the prepared question psicl posts to /pql. psicl's own asking is what steps 1 to 5 run.
RECORD = 'query { account(name: "%s") { owner { checker } active { checker } } }'
# psicl's line in its own log for every claim it makes for a key (rust/psicl/src/checker.rs, `TakenFrom`): whose claim,
# and where its checker was taken from. Nothing else is in it: no key, no checker.
CLAIM = "the claim's checker for "
FROM_RECORD = CLAIM + '%s: the one its record holds beside the %s key'
NO_RECORD = CLAIM + '%s: no record holds this key'
# A token's public record, by its number: null where there is none.
TOKEN = 'query { token(tokenId: %d) { issuer precision } }'
# psicl's line in its own log for an applied transaction (driver.rs, `OwnActions::said`): the block, how many actions
# were pushed, where the submitting plugin's own stand among them, and how many answers it was handed, of how many
# bytes each. (Where it was handed none the line ends otherwise, with what the node's reply looked like.)
HANDED = re.compile(r"transaction [0-9a-f]{64}: applied in block (\d+)\. Actions pushed: (\d+); the submitting plugin's own: "
                    r"\[([0-9, ]*)\]; answers handed to it: (\d+), of \[([0-9, ]*)\] bytes$")
# THE COMMAND'S OWN "applied in block N" LINE, as psicl says it on its error stream: bare, or with a colon and what it
# counts where the command sent several transactions. The line more that psicl says for an app whose plugin sent one of
# its own accord ("...: a transaction <app> sent of its own accord while this command ran") is not the command's: no match.
OWN_APPLIED = re.compile(r'psicl: applied in block (\d+)(?:: of the \d+ transactions this command sent, .*)?$')
# The planted faults are held too (`Walk.hold`).
PLANTS = os.environ.get('PSICL_WALK_PLANTS') == '1'
# What `say` never writes: the text of a private key the walk made for itself.
SECRETS = []
# An account's record as far as a change of its keys shows in it. Asked by the walk only to see THAT a change it sent is
# what the node answers from now; its answer is never printed.
CHANGE = 'query { account(name: "%s") { owner { checker key seq } active { checker key seq } pending { pauseSeconds } } }'
# What an account's record says of a change that waits, of its partner and of prior owner keys: told, never held.
STATE = 'query { account(name: "%s") { state partner pending { owner { checker } active { checker } } priorOwners { checker } } }'
# The wallet's own word, on its view, for a subscription that was answered and is open (packages/user/Tokens/client-plugin,
# `show::liveness`); the number of the head block follows.
LIVE = 'Live · head block'
# psicl's sentence for an applied `accept_token` names the token (step 5): the name the wallet's view must list in step 6.
ACCEPTED = re.compile(r'You accepted ([^\s:"]+):')
# A test service the build folder has beside its packages: code that answers for a claim only where the proof is the
# claim's own bytes in reverse order, so it takes no signature (packages/psibase_tests, VerifyMirror). Step 12 gives it
# to a checker account of the walk's own chain.
MIRROR = BUILD + '/test-services/VerifyMirror'
# The node's own words where the code a sign-in's claim names did not accept its proof (the Transact package's door for
# a sign-in). psicl passes them on after its own "the network did not sign in".
NOT_ACCEPTED = "the claim's code did not accept the proof"


class Failed(Exception):
    """A step did not go as the walk needs; the text is what was said."""


def say(text=''):
    for secret in SECRETS:
        text = text.replace(secret, '(a private key the walk made: not shown)')
    print(text, flush=True)
    if LOG:
        with open(LOG, 'a', encoding='utf-8') as file:
            file.write(text + '\n')


def spki_hex(pem):
    """A public key's DER (SubjectPublicKeyInfo) as hex, which is how an action's JSON writes a key."""
    return base64.b64decode(''.join(line for line in pem.strip().splitlines() if not line.startswith('-----'))).hex()


def wif_key():
    """A NEW secp256k1 private key from the system's random source, as the text wallets write one (WIF, compressed:
    base58 with its check), which is what the tool and `psicl key import` read from a file."""
    payload = b'\x80' + secrets.token_bytes(32) + b'\x01'
    data = payload + hashlib.sha256(hashlib.sha256(payload).digest()).digest()[:4]
    digits = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'
    number, text = int.from_bytes(data, 'big'), ''
    while number:
        number, digit = divmod(number, 58)
        text = digits[digit] + text
    return text


def lists(screen, name):
    """Whether a screen shows `name` as a word of its own (the bar's `psicl` and the network's name are no such word)."""
    return re.search(r'(?<![\w-])%s(?![\w-])' % re.escape(name), screen) is not None


def said(result):
    """What a command wrote, each line as it is."""
    for stream, text in (('out', result.stdout), ('err', result.stderr)):
        for line in text.strip().splitlines():
            say('      %s: %s' % (stream, line))


def own_applied(stderr):
    """psicl's line for THE COMMAND'S OWN applied transaction among what it wrote to its error stream (`OWN_APPLIED`),
    whole. None where it said no such line: no transaction of the command's own was applied."""
    own = [line for line in stderr.splitlines() if OWN_APPLIED.match(line)]
    return own[-1] if own else None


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
                    'PSICL_HOME': self.home, 'PSICL_PASSPHRASE': 'not a secret: a walk', 'PSICL_PASSPHRASE_STORE': 'file',
                    'PSICL_PRIVATE': '1', 'PSICL_LOG': self.home + '/dev.log', 'PSINODE_RS_PREFIX': BUILD,
                    'PSIBASE_ADMIN_ENROLL_PASSWORD': secrets.token_hex(12)}
        # For step 13: each signing of the walk, the line the walk expects of it in psicl's log, the lines there are, the
        # planted fault of that expectation, and whether there must be a line at all.
        self.claimed = []
        # Each planted fault that was held (PSICL_WALK_PLANTS=1): which line, and whether it turned red.
        self.planted = []
        # carol's owner key, made by the walk for this run (step 8): the one file here that holds a private key.
        self.owner_file = run + '/carol-owner.wif'
        # The keys the vault made for carol, each as an action's JSON writes it.
        self.keys = {}
        self.node_log = open(run + '/node.log', 'wb')
        self.node = subprocess.Popen([NODE, self.chain, '--producer', 'prod', '--host', HOST, '--listen', self.socket,
                                      '--insecure-test-mode'], env=self.env, stdin=subprocess.DEVNULL,
                                     stdout=self.node_log, stderr=subprocess.STDOUT)

    def command(self, words, stdin, seconds):
        how = {'input': stdin} if stdin is not None else {'stdin': subprocess.DEVNULL}
        # (A screen has characters that are not ASCII: read as what they are, whatever the locale of whoever runs the walk.)
        return subprocess.run(words, env=self.env, capture_output=True, encoding='utf-8', errors='replace', timeout=seconds, **how)

    def tool(self, *args, stdin=None):
        return self.command([PSIBASE, *args, '-a', 'http://%s/' % HOST, '--proxy', 'unix:' + self.socket], stdin, 600)

    def psicl(self, *args, stdin=None):
        return self.command([PSICL, '-a', 'http://%s/' % HOST, '--proxy', 'unix:' + self.socket, *args], stdin, 180)

    def must(self, result, what, told='  set up: '):
        """A step of the setup: its output, or its own words where it failed."""
        if result.returncode != 0:
            raise Failed('%s: exit %d: %s' % (what, result.returncode, (result.stderr or result.stdout).strip()[-800:]))
        say(told + what)
        return result.stdout

    def ask(self, service, method, path, body=None, headers=None):
        """One request to the node, not through psicl or the tool: (status, body)."""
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
        """The 32 bytes an answer of `stored` shows beside the owner key and beside the active key, each as 64 hex digits;
        None where the answer is no record with them."""
        try:
            record = json.loads(answer.split(' ', 1)[1])['data']['account']
            return [bytes.fromhex(record[place]['checker']).hex() for place in ('owner', 'active')]
        except (IndexError, KeyError, TypeError, ValueError):
            return None

    def checker(self, name):
        """The hash of the code the checker account `name` holds now, as `psicl checkers` reads it from the node's own list
        (GET /common/checkers): 64 hex digits. NOT RUN IN THIS FORM: no walk has met a node whose list gives whole hashes."""
        said = self.psicl('checkers', name)
        found = re.fullmatch(r'([0-9a-f]{64})\n', said.stdout)
        if said.returncode != 0 or not found:
            raise Failed('psicl checkers %s: exit %d: %s' % (name, said.returncode, (said.stderr or said.stdout).strip()[-400:]))
        return found.group(1)

    def claims(self):
        """Every line of psicl's own log that says where a claim's checker was taken from, in the log's order."""
        try:
            lines = open(self.home + '/dev.log', errors='replace').read().splitlines()
        except OSError:
            lines = []
        return [line for line in lines if CLAIM in line]

    def listed(self):
        """The node's list of checkers as `psicl checkers` prints it: for each account the hash of the code it holds now."""
        shown = self.psicl('checkers')
        rows = [line.split() for line in shown.stdout.splitlines() if line.strip()]
        if shown.returncode != 0 or not rows or any(len(row) != 2 for row in rows):
            raise Failed('psicl checkers: exit %d: %s' % (shown.returncode, (shown.stderr or shown.stdout).strip()[-400:]))
        return dict(rows)

    def signing(self, what, expected, *args, fault):
        """A psicl command that signs for an account. The lines psicl's log gained while it ran, of where a claim's
        checker was taken from, are kept with the line the walk expects there: step 13 shows and holds them.
        `fault`: the planted fault of that expectation (another line, which the log must not have there)."""
        before = len(self.claims())
        result = self.psicl(*args)
        self.claimed.append((what, expected, self.claims()[before:], fault, True))
        return result

    def hold(self, what, found, wanted, fault, holds=lambda found, expected: found == expected):
        """HELD: `found` is what is `wanted`, or the walk ends here, with both. `fault` is the planted fault of this
        line: a wrong expectation. A walk started with PSICL_WALK_PLANTS=1 holds it too, in the same comparison at
        this line, which must turn red on it: that is said and counted, and the walk goes on (the chain is as it
        should be). A fault this line takes for right is said and counted too: the line would hold nothing."""
        if not holds(found, wanted):
            raise Failed('%s: found %s, where %s is held' % (what, found, wanted))
        if PLANTS:
            red = not holds(found, fault)
            self.planted.append((what, red))
            say('   PLANTED FAULT, %s: %s held in place of %s: %s' % (what, fault, wanted, 'RED at this line, as it must be' if red
                                                                    else 'NOT RED: THIS LINE HOLDS NOTHING'))

    def opened(self, size, keys, *app):
        """`psicl open [app] --headless`: the full-screen terminal with nobody at it, `keys` its script (rust/psicl
        README). With what it wrote: the lines its log gained of where a claim's checker was taken from (a session
        that opens asks the node once whether it still takes the key of whoever is signed in: driver.rs, `check_key`)."""
        before = len(self.claims())
        result = self.psicl('open', *app, '--headless', '--size', size, '--keys', keys)
        return result, self.claims()[before:]

    def session_token(self, account):
        """The token of the sign-in psicl just made (it keeps it in the scratch home's session.json; it is not printed)."""
        with open(self.home + '/session.json') as file:
            token = json.load(file).get('token')
        if not token:
            raise Failed('psicl kept no token of the sign-in as ' + account)
        return token

    def taken(self, what, expected, account, *key, fault):
        """`psicl login <account> [--key <name>]`, which the node must TAKE: the token of that sign-in."""
        signed = self.signing(what, expected, 'login', account, *key, fault=fault)
        say('   %s: psicl login %s: exit %d' % (what, ' '.join((account,) + key), signed.returncode))
        said(signed)
        if signed.returncode != 0 or 'signed in as ' + account not in signed.stdout + signed.stderr:
            raise Failed(what + ' was not taken')
        return self.session_token(account)

    def refused(self, what, expected, account, *key, fault):
        """`psicl login <account> [--key <name>]`, which the node must REFUSE."""
        result = self.signing(what, expected, 'login', account, *key, fault=fault)
        say('   %s: psicl login %s: exit %d' % (what, ' '.join((account,) + key), result.returncode))
        said(result)
        if result.returncode == 0:
            raise Failed(what + ' was TAKEN')
        return result

    def applied(self, what, expected, method, data, fault):
        """One transaction through the tokens plugin by whoever is signed in, which must be applied: psicl's own
        words for it (the command's own "applied in block N" line: `own_applied`)."""
        called = self.signing(what, expected, 'call', 'tokens', method, json.dumps(data), '--yes', fault=fault)
        say('   %s: psicl call tokens %s %s --yes: exit %d' % (what, method, json.dumps(data), called.returncode))
        said(called)
        applied = own_applied(called.stderr)
        if called.returncode != 0 or not applied:
            raise Failed(what + ' was not applied')
        return applied[len('psicl: '):]

    def balance_made(self, token, account, before):
        """The balance row a transaction of `account` made, asked of the node by the walk itself with the account's token."""
        after = self.until('the node showed what the transaction of %s changed' % account,
                           lambda: [now for now in [self.balance(token, account)] if now != before], 30)[0]
        say('   after, the node says of that balance, asked by the walk itself: ' + after)
        if '"amount"' not in after:
            raise Failed('the node does not show the balance the transaction of %s makes: %s' % (account, after))

    def bills(self):
        """The account the chain names as billing, asked of the node by the walk itself as nobody (`billingService` of
        transact's query service: the answer psicl's own read takes); '' where the chain names none. The walk holds
        no name of its own for it, and an answer that does not say it ends the walk."""
        status, body = self.ask('transact', 'POST', '/graphql', body=b'query { billingService }', headers={'Content-Type': 'application/graphql'})
        try:
            answer = json.loads(body)
            said = 0 if answer.get('errors') else answer['data']['billingService']
        except (ValueError, KeyError, TypeError, AttributeError):
            said = 0
        if said is not None and not isinstance(said, str):
            raise Failed('the node did not say who bills: %d %s' % (status, body.decode(errors='replace').strip()[:300]))
        return said or ''

    def fuel(self, account):
        """Fuel for `account` from the treasury, into what the account the chain names as billing holds for it. WHERE
        THE CHAIN NAMES NOBODY, nobody bills: nothing is sent, and the setup says so. Whether fuel was sent. (`bills`
        and this were TURNED BY READING, NOT RUN, when the walk stopped naming the billing account.)"""
        bills = self.bills()
        if not bills:
            say('  set up: no fuel for %s: the chain names no billing service' % account)
            return False
        fuel = [{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
                 'data': {'token_id': 1, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': '0'},
                          'to': {'trustee': bills, 'beneficiary': account, 'kind': 31, 'tag': '0'},
                          'amount': {'value': 1000000}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0}}]
        self.must(self.tool('push', '-', stdin=json.dumps(fuel)), 'fuel for %s, from the treasury' % account)
        return True

    def vault_key(self, name):
        """A P-256 key made in the scratch vault under `name`: kept as an action's JSON writes it, its public text in
        a file of the run folder (the path)."""
        public = self.must(self.psicl('key', 'generate', name), 'a key `%s` made in the vault' % name)
        with open(self.run + '/' + name + '.pub', 'w') as file:
            file.write(public.strip() + '\n')
        self.keys[name] = spki_hex(public)
        return self.run + '/' + name + '.pub'

    def spec(self, name, verifier=None):
        """A key of `self.keys` as auth-sig takes one: with the checker it is to be stored with (none: its type's default)."""
        return {'key': self.keys[name], 'seq': 0, 'verifier': verifier}

    def changes(self, account):
        """The node's answer to CHANGE for `account`, asked by the walk itself as nobody: never printed."""
        status, body = self.ask('auth-sig', 'POST', '/graphql', body=(CHANGE % account).encode(), headers={'Content-Type': 'application/graphql'})
        return '%d %s' % (status, body.decode(errors='replace').strip())

    def state(self, account):
        """The node's answer to STATE for `account`, asked by the walk itself as nobody."""
        status, body = self.ask('auth-sig', 'POST', '/graphql', body=(STATE % account).encode(), headers={'Content-Type': 'application/graphql'})
        return '%d %s' % (status, body.decode(errors='replace').strip())

    def record_change(self, what, sender, method, data, signed_by=None):
        """One action of auth-sig that changes carol's record, sent WITH THE TOOL (the terminal has no command that
        changes a key): signed by the key in the file `signed_by`, or sent as an account that needs none. It
        returns once the node answers a question about her record otherwise than before."""
        before = self.changes('carol')
        if not before.startswith('200 ') or '"errors"' in before:
            raise Failed('the node does not answer the walk\'s question about carol\'s record: ' + before)
        action = [{'sender': sender, 'service': 'auth-sig', 'method': method, 'data': data}]
        signer = ['-s', signed_by] if signed_by else []
        self.must(self.tool('push', *signer, '-', stdin=json.dumps(action)), what, '   the tool: ')
        self.until('the node answered from carol\'s changed record', lambda: self.changes('carol') != before, 30)

    def free_token(self):
        """The number the next token gets: the first the node says is no token's yet (asked by the walk itself)."""
        number, answer = 0, ''
        while '"token":null' not in answer.replace(' ', ''):
            number += 1
            answer = self.token(number)
            if not answer.startswith('200 ') or '"errors"' in answer or number > 200:
                raise Failed('the node did not answer about token %d: %s' % (number, answer))
        return number

    def log_lines(self):
        """Every line of psicl's own log (the scratch home's)."""
        try:
            return open(self.home + '/dev.log', errors='replace').read().splitlines()
        except OSError:
            return []

    def node_lines(self, since):
        """The lines the node's log gained after its first `since` bytes."""
        with open(self.run + '/node.log', 'rb') as file:
            file.seek(since)
            return file.read().decode(errors='replace').splitlines()

    def logged(self, word):
        """The lines of psicl's own log (the scratch home's) that have `word`: the last few."""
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
        """What psicl's own log says the submitting plugin was handed for the transaction psicl just told the person
        of (`applied`: the command's own "psicl: applied in block N" line, `own_applied`; its block is the number
        before any colon): where its own actions stand among those pushed, and how many
        bytes each answer handed to it is. The log has one such line for each transaction applied through psicl,
        `so_far` of them by now. A line that says NO answers were handed on ends the walk, with the line: it says
        what the node's reply looked like."""
        lines = self.logged('answers handed to it')
        for line in lines[-1:]:
            say('      psicl\'s log: ' + line)
        if len(lines) != so_far:
            raise Failed('psicl\'s log has %d lines of what a plugin was handed; %d transactions were applied through it' % (len(lines), so_far))
        found = HANDED.search(lines[-1])
        if not found:
            raise Failed('psicl handed the plugin NO ANSWERS for an applied transaction: ' + lines[-1])
        block, pushed, own, count, lengths = found.groups()
        own, lengths = [int(n) for n in own.split(',') if n.strip()], [int(n) for n in lengths.split(',') if n.strip()]
        if OWN_APPLIED.match(applied).group(1) != block:
            raise Failed('the line of psicl\'s log is of block %s, and psicl said: %s' % (block, applied))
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
        self.must(self.psicl('vault', 'unlock', '--password-stdin', stdin='not a secret: a walk\'s vault\n'), 'a scratch vault, unlocked')
        public = self.must(self.psicl('key', 'generate', 'alice'), 'a key `alice` made in the vault')
        self.must(self.psicl('key', 'generate', 'other'), 'a key `other` made in the vault: no account has it')
        with open(self.run + '/alice.pub', 'w') as file:
            file.write(public.strip() + '\n')
        self.must(self.tool('create', '-k', self.run + '/alice.pub', 'alice'), 'the account alice, on the key `alice`')
        # bob's key is of the same type as alice's (P-256). The tool stores it with the second checker the chain has
        # for that type (its `VERIFIER=KEY`): bob's record holds verify-br1 beside it, where the type's default is verify-r1.
        public = self.must(self.psicl('key', 'generate', 'bob'), 'a key `bob` made in the vault')
        with open(self.run + '/bob.pub', 'w') as file:
            file.write(public.strip() + '\n')
        self.must(self.tool('create', '-k', 'verify-br1=' + self.run + '/bob.pub', 'bob'), 'the account bob, on the key `bob`, STORED WITH THE CHECKER verify-br1')
        for account in ('alice', 'bob'):
            self.fuel(account)

        say()
        say('1. A SIGN-IN SIGNED BY A KEY THAT IS NOT THE ACCOUNT\'S: psicl login alice --key other')
        refused = self.signing('the sign-in as alice under the key `other`', NO_RECORD % 'alice', 'login', 'alice', '--key', 'other',
                               fault=FROM_RECORD % ('alice', 'owner'))
        say('   exit %d' % refused.returncode)
        said(refused)
        for line in self.logged('login'):
            say('      psicl\'s log: ' + line)
        if refused.returncode == 0:
            raise Failed('a sign-in as alice signed by a key that is not hers was TAKEN')
        say('   REFUSED, as it must be. (The sentence is psicl\'s for the node\'s refusal of that key.)')

        say()
        say('2. THE SIGN-IN: psicl login alice')
        signed = self.signing('the sign-in as alice', FROM_RECORD % ('alice', 'owner'), 'login', 'alice', fault=NO_RECORD % 'alice')
        say('   exit %d' % signed.returncode)
        said(signed)
        if signed.returncode != 0 or 'signed in as alice' not in signed.stdout + signed.stderr:
            raise Failed('the sign-in as alice was not taken')
        said(self.psicl('whoami'))
        # What only alice is answered: her own balance. The walk asks the node itself, with the token the
        # node gave at this sign-in (psicl keeps it in the scratch home's session.json; it is not printed).
        with open(self.home + '/session.json') as file:
            token = json.load(file).get('token')
        if not token:
            raise Failed('psicl kept no token of the sign-in')
        nobody, before = self.balance(), self.balance(token)
        say('   the walk itself asks the node for alice\'s balance of token 1:')
        say('      with no token: ' + nobody)
        say('      with the token of this sign-in: ' + before)
        if 'permission denied' not in nobody or 'permission denied' in before or '"address":null' not in before.replace(' ', ''):
            raise Failed('the node does not answer the token of the sign-in as alice and nobody else')
        say('   TAKEN: the node answers that token as alice (no balance yet), and refuses the same request without it.')

        say()
        say('3. ONE TRANSACTION: psicl call tokens accept_token {"token": 1} --yes')
        called = self.signing('alice\'s transaction (accept_token)', FROM_RECORD % ('alice', 'owner'),
                              'call', 'tokens', 'accept_token', json.dumps({'token': 1}), '--yes', fault=NO_RECORD % 'alice')
        say('   exit %d' % called.returncode)
        said(called)
        applied = own_applied(called.stderr)
        if called.returncode != 0 or not applied:
            raise Failed('the transaction was not applied')
        after = self.until('the node showed what the transaction changed', lambda: [now for now in [self.balance(token)] if now != before], 30)[0]
        say('   after, the node says of that balance, asked by the walk itself: ' + after)
        if '"amount"' not in after:
            raise Failed('the node does not show the balance the transaction makes: ' + after)
        say('   APPLIED (%s), and the node shows the balance it made.' % applied[len('psicl: '):])
        own, lengths = self.handed(applied, 1)
        if any(lengths):
            raise Failed('`accept` returns nothing, and the plugin was handed an answer that is not empty: of %s bytes' % lengths)
        say('   HANDED: %d, one for each action the plugin added (at %s of the transaction), each empty: the action returns' % (len(own), own))
        say('   nothing. psicl found the run of the transaction in the node\'s reply, which then has no list of answers.')

        say()
        say('4. A TRANSACTION WHOSE ACTION RETURNS A VALUE: psicl call tokens create {"precision": 4, "max_issued": "1000"} --yes')
        # The number the next token gets: the first the node says is no token's yet (asked by the walk itself).
        number, answer = 0, ''
        while '"token":null' not in answer.replace(' ', ''):
            number += 1
            answer = self.token(number)
            if not answer.startswith('200 ') or '"errors"' in answer or number > 200:
                raise Failed('the node did not answer about token %d: %s' % (number, answer))
        say('   before, the node says of token %d, asked by the walk itself: %s' % (number, answer))
        made = self.signing('alice\'s transaction (create)', FROM_RECORD % ('alice', 'owner'),
                            'call', 'tokens', 'create', json.dumps({'precision': 4, 'max_issued': '1000'}), '--yes',
                            fault=NO_RECORD % 'alice')
        say('   exit %d' % made.returncode)
        said(made)
        applied = own_applied(made.stderr)
        if made.returncode != 0 or not applied:
            raise Failed('the transaction was not applied')
        there = self.until('the node showed the token', lambda: [now for now in [self.token(number)] if '"token":null' not in now.replace(' ', '')], 30)[0]
        say('   after: ' + there)
        if '"issuer":"alice"' not in there.replace(' ', ''):
            raise Failed('the node does not show a token of alice\'s at that number: ' + there)
        own, lengths = self.handed(applied, 2)
        if len(own) != 1 or lengths[0] == 0:
            raise Failed('`create` returns the new token\'s number, and the plugin was not handed it: answers of %s bytes for its actions at %s' % (lengths, own))
        say('   HANDED: an answer of %d bytes for the one action the plugin added (at %d of the transaction): what `create`' % (lengths[0], own[0]))
        say('   returned, read from the list in the node\'s reply. Its value is not in the log.')

        say()
        say('5. AN ACCOUNT WHOSE KEY IS STORED WITH ANOTHER CHECKER THAN ITS TYPE\'S DEFAULT: psicl login bob, then one transaction')
        # The node's whole list, as it answers it now: shown, and nothing of it is held (which checkers a chain has, and
        # the code each holds, is the chain's to say). The two this step tells apart are then asked for by name.
        listed = self.psicl('checkers')
        if listed.returncode != 0:
            raise Failed('psicl checkers: exit %d: %s' % (listed.returncode, (listed.stderr or listed.stdout).strip()[-400:]))
        say('   the node\'s list of checkers (GET /common/checkers), each entry as `psicl checkers` prints it:')
        for line in listed.stdout.splitlines():
            say('      ' + line)
        hashes = dict((name, self.checker(name)) for name in ('verify-r1', 'verify-br1'))
        for name in ('verify-r1', 'verify-br1'):
            say('   the node lists for %s, as `psicl checkers` reads it, the code %s' % (name, hashes[name]))
        if hashes['verify-r1'] == hashes['verify-br1']:
            raise Failed('the node lists one code for verify-r1 and for verify-br1: this step cannot tell their claims apart')
        self.hashes = hashes
        held = dict((account, self.stored(account)) for account in ('alice', 'bob'))
        for account in ('alice', 'bob'):
            say('   the node says of %s\'s record, asked by the walk itself: %s' % (account, held[account]))
        if (self.beside(held['alice']) != [hashes['verify-r1']] * 2
                or self.beside(held['bob']) != [hashes['verify-br1']] * 2):
            raise Failed('the node does not show the hash of verify-r1\'s code beside both of alice\'s keys and the hash of '
                         'verify-br1\'s beside both of bob\'s')
        signed = self.signing('the sign-in as bob', FROM_RECORD % ('bob', 'owner'), 'login', 'bob', fault=NO_RECORD % 'bob')
        say('   exit %d' % signed.returncode)
        said(signed)
        if signed.returncode != 0 or 'signed in as bob' not in signed.stdout + signed.stderr:
            raise Failed('the sign-in as bob was not taken: the node takes his key only with a claim that names verify-br1, '
                         'the checker his record holds beside it')
        with open(self.home + '/session.json') as file:
            token = json.load(file).get('token')
        if not token:
            raise Failed('psicl kept no token of the sign-in as bob')
        before = self.balance(token, 'bob')
        say('   the walk itself asks the node for bob\'s balance of token 1, with the token of this sign-in: ' + before)
        if 'permission denied' in before or '"address":null' not in before.replace(' ', ''):
            raise Failed('the node does not answer the token of the sign-in as bob')
        called = self.signing('bob\'s transaction (accept_token)', FROM_RECORD % ('bob', 'owner'),
                              'call', 'tokens', 'accept_token', json.dumps({'token': 1}), '--yes', fault=NO_RECORD % 'bob')
        say('   exit %d' % called.returncode)
        said(called)
        applied = own_applied(called.stderr)
        if called.returncode != 0 or not applied:
            raise Failed('bob\'s transaction was not applied')
        after = self.until('the node showed what bob\'s transaction changed', lambda: [now for now in [self.balance(token, 'bob')] if now != before], 30)[0]
        say('   after, the node says of that balance, asked by the walk itself: ' + after)
        if '"amount"' not in after:
            raise Failed('the node does not show the balance bob\'s transaction makes: ' + after)
        say('   TAKEN AND APPLIED (%s): both claims named the checker bob\'s record holds beside his key, and the node' % applied[len('psicl: '):])
        say('   counted them. (It counts no claim of that key that names verify-r1, the default of the key\'s type.)')
        # The token's name, as psicl's sentence for that transaction says it: what the wallet's view must list in step 6.
        named = ACCEPTED.search(called.stdout)

        self.roads(named.group(1) if named else None)
        self.sign_in_screen()
        token = self.owner_and_active()
        self.replaced(token)
        self.owner_replaced()
        self.no_record_taken()
        self.checker_replaced()

        say()
        say('13. WHERE EACH CLAIM\'S CHECKER WAS TAKEN FROM, as psicl\'s own log says it for every signing above that the walk holds')
        shown = 0
        for what, expected, lines, fault, needed in self.claimed:
            for line in lines:
                say('      psicl\'s log, %s: %s' % (what, line))
            shown += len(lines)
            if not lines and needed:
                raise Failed('psicl\'s log does not say where the checker was taken from for %s' % what)
            if not lines:
                say('      psicl\'s log, %s: no line (the screen was left before that check came to its signing)' % what)
            else:
                self.hold('psicl\'s log of ' + what, lines, [expected] * len(lines), [fault] * len(lines))
        say('   SAID in each of the %d lines above, one for every claim psicl made there, and nothing else in the line: the place' % shown)
        say('   of the record the key stands at; for a key no record holds, that no record holds it.')

    def roads(self, name):
        say()
        say('6. A QUESTION TO A SERVICE\'S /pql BY THE OTHER TWO ROADS: a plugin\'s read over http, and a subscription')
        status, body = self.ask('tokens', 'GET', '/pql-schema')
        say('   road 2, a read over http: the tokens service answers GET /pql-schema with %d, %d bytes, asked by the walk itself.' % (status, len(body)))
        say('   Its queries are pql only, so every read of the tokens plugin in steps 3 to 5 was posted to its /pql by psicl.')
        say('   Nothing more is run for that road: those steps are it.')
        if not name:
            raise Failed('psicl\'s sentence for bob\'s transaction does not name the token he accepted: step 6 has no name to look for')
        # The wallet's first screen counts the tokens one holds SOMETHING of (a balance of nothing is not listed: bob's,
        # since step 5) and the transfers that wait for one's decision. So bob is sent the least there is of token 1
        # from the chain's own treasury before the view opens. He set nothing about what arrives, so that transfer
        # WAITS for him (the tokens service keeps it at an address of its own; his balance does not move): the count
        # of waiting transfers is what the view must come to show. bob does not accept it.
        one = [{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
                'data': {'token_id': 1, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': '0'},
                         'to': {'trustee': 'bob', 'beneficiary': 'bob', 'kind': 0, 'tag': '0'},
                         'amount': {'value': 1}, 'memo': 'one unit', 'data': '', 'flags': 0, 'terms': 0}}]
        self.must(self.tool('push', '-', stdin=json.dumps(one)), 'bob is sent 1 unit of token 1 from the treasury: it waits for his decision', '   the tool: ')
        say('   road 3, a subscription: psicl open tokens --headless, as bob, until the wallet\'s view says `%s` and that 1 transfer waits' % LIVE)
        logged, node_at = len(self.log_lines()), os.path.getsize(self.run + '/node.log')
        opened, lines = self.opened('130x30', 'until:%s until:1_transfer_waiting_for_you dump' % LIVE.replace(' ', '_'), 'tokens')
        self.claimed.append(('the check of bob\'s key that a session makes when it opens (step 6)', FROM_RECORD % ('bob', 'owner'), lines,
                             NO_RECORD % 'bob', False))
        say('   exit %d' % opened.returncode)
        screen = opened.stdout.split('----\n')[0]
        for line in screen.splitlines():
            if line.strip():
                say('      screen: ' + line.rstrip())
        for line in opened.stderr.strip().splitlines():
            say('      err: ' + line)
        own = [line for line in self.log_lines()[logged:] if 'subscri' in line.lower() or 'event socket' in line.lower()]
        node = [line for line in self.node_lines(node_at) if 'x-events' in line.lower() or 'subscri' in line.lower()]
        for line in own[:5]:
            say('      psicl\'s log: ' + line)
        for line in node[:5]:
            say('      the node\'s log: ' + line)
        say('   lines of a log that speak of the event socket or of a subscription while the view was open: psicl\'s %d, the node\'s %d' % (len(own), len(node)))
        if opened.returncode != 0 or LIVE not in screen:
            raise Failed('the wallet\'s view did not come to say that it is live and that a transfer waits: its subscription was not answered, or is not open')
        # ("Nothing is waiting for you" where none waits: the count is then 0.)
        waiting = re.search(r'(\d+) transfers? waiting for you', screen)
        self.hold('the count of waiting transfers in the title of the wallet\'s view', waiting.group(1) if waiting else '0', '1', '0')
        self.hold('the token the wallet\'s view names for bob', screen, name, name + 'x', lists)
        tokens, head = re.search(r'·\s+(\d+) tokens?\b', screen), re.search(re.escape(LIVE) + r' (\d+)', screen)
        say('   TOLD: the title\'s count of tokens is %s, and the head block it names is %s.'
            % (tokens.group(1) if tokens else '?', head.group(1) if head else '?'))
        say('   HELD, by the screen: `%s`, and 1 transfer waits. THE COUNT SHOWS THE ROAD: the wallet\'s plugin makes its view, and' % LIVE)
        say('   so both counts of its title, `Live` and the head block, only of what its one subscription brings (the Tokens')
        say('   client plugin, state.rs: `follow`, `publish`, `heard`), and psicl answers a subscription only with what came over')
        say('   the event socket (driver.rs: `subscription`, `Driver::socket_event`); so the query was made by the events service')
        say('   as a request to the tokens service\'s /pql, said to be application/x-pql, and answered. The token\'s name (%s) is' % name)
        say('   held as a name only: a token\'s details may also come by a plain read (state.rs, `supply_missing`).')
        if not node:
            say('   No line of a log says that a subscription was made: psicl writes none, and the node\'s log has none.')

    def sign_in_screen(self):
        say()
        say('7. THE SIGN-IN SCREEN OF THE FULL-SCREEN TERMINAL: psicl open --headless as bob (the landing page), `s`, and alice\'s row pressed')
        # (A row of the screen: the name of a key of the vault in 14 columns, and what it is.)
        row = 'alice'.ljust(14) + ' its key is in'
        opened, lines = self.opened('110x30', 'until:another_account s until:its_key_is_in dump clickon:%s dump' % row.replace(' ', '_'))
        hers = [line for line in lines if line.startswith(CLAIM + 'alice:')]
        self.claimed.append(('the sign-in as alice on the sign-in screen (its trial, and the sign-in the terminal then makes)',
                             FROM_RECORD % ('alice', 'owner'), hers, NO_RECORD % 'alice', True))
        self.claimed.append(('the check of bob\'s key that a session makes when it opens (step 7)', FROM_RECORD % ('bob', 'owner'),
                             [line for line in lines if line not in hers], NO_RECORD % 'bob', False))
        say('   exit %d' % opened.returncode)
        for part in opened.stdout.split('----\n'):
            for line in part.splitlines():
                if 'its key is in' in line or 'signed in' in line or 'Asking the network' in line:
                    say('      screen: ' + line.strip())
        for line in opened.stderr.strip().splitlines():
            say('      err: ' + line)
        who = self.psicl('whoami')
        said(who)
        if opened.returncode != 0 or 'signed in as alice' not in opened.stderr or not who.stdout.startswith('alice on '):
            for line in opened.stdout.splitlines():
                if line.strip():
                    say('      screen: ' + line.rstrip())
            raise Failed('the sign-in as alice on the sign-in screen was not taken')
        say('   TAKEN on the screen: this home is signed in as alice now. psicl made %d claims for her on the way (step 13 has' % len(hers))
        say('   their lines): the screen\'s trial sign-in, which keeps no token, and the sign-in itself.')

    def owner_and_active(self):
        say()
        say('8. AN ACCOUNT WHOSE ACTIVE KEY IS ANOTHER THAN ITS OWNER KEY: carol (owner: secp256k1; active: P-256, stored with verify-br1)')
        # Her owner key: new at every run, from the system's random source. Its text is in ONE file of the run folder,
        # which only its owner reads and which goes with the folder; `say` writes it nowhere.
        SECRETS.append(wif_key())
        with os.fdopen(os.open(self.owner_file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), 'w') as file:
            file.write(SECRETS[-1] + '\n')
        public = self.must(self.psicl('key', 'import', self.owner_file, '--name', 'carol'),
                           'a secp256k1 key the walk made for this run, taken into the vault as `carol`', '   ')
        with open(self.run + '/carol.pub', 'w') as file:
            file.write(public.strip() + '\n')
        self.must(self.tool('create', '-k', self.run + '/carol.pub', 'carol'),
                  'the account carol, on that key as owner and as active; her partner is the tool\'s sender (root)', '   the tool: ')
        self.fuel('carol')
        self.vault_key('carol-act')
        hashes = self.hashes
        hashes['verify-k1'] = self.checker('verify-k1')
        say('   the node lists for verify-k1, as `psicl checkers` reads it, the code %s' % hashes['verify-k1'])
        if len(set(hashes.values())) != 3:
            raise Failed('the node lists one code for two of verify-k1, verify-r1 and verify-br1: this step cannot tell their claims apart')
        self.record_change('carol\'s active key set to the key `carol-act`, STORED WITH THE CHECKER verify-br1 (auth-sig setActive, signed by her owner key)',
                           'carol', 'setActive', {'active': self.spec('carol-act', 'verify-br1')}, self.owner_file)
        record = self.stored('carol')
        say('   the node says of carol\'s record, asked by the walk itself: ' + record)
        self.hold('the hashes carol\'s record holds beside her owner key and beside her active key', self.beside(record),
                  [hashes['verify-k1'], hashes['verify-br1']], [hashes['verify-k1'], hashes['verify-r1']])
        token = self.taken('the sign-in as carol under her active key', FROM_RECORD % ('carol', 'active'), 'carol', '--key', 'carol-act',
                           fault=FROM_RECORD % ('carol', 'owner'))
        before = self.balance(token, 'carol')
        if 'permission denied' in before or '"address":null' not in before.replace(' ', ''):
            raise Failed('the node does not answer the token of the sign-in as carol: ' + before)
        block = self.applied('carol\'s transaction under her active key (accept_token)', FROM_RECORD % ('carol', 'active'),
                             'accept_token', {'token': 1}, fault=FROM_RECORD % ('carol', 'owner'))
        self.balance_made(token, 'carol', before)
        token = self.taken('the sign-in as carol under her owner key (a secp256k1 signature by the vault)', FROM_RECORD % ('carol', 'owner'),
                           'carol', fault=FROM_RECORD % ('carol', 'active'))
        say('   TAKEN under each key, and the transaction under the active key APPLIED (%s): the node counts a claim only with' % block)
        say('   the hash its record holds beside THAT key, and the two places hold different hashes.')
        return token

    def replaced(self, token):
        hashes = self.hashes
        say()
        say('9. A KEY\'S CHECKER REPLACED, THEN THE KEY: the record is read again at every signing, not remembered')
        self.record_change('THE SAME active key, stored with the default checker of its type now (auth-sig setActive, signed by her owner key)',
                           'carol', 'setActive', {'active': self.spec('carol-act')}, self.owner_file)
        say('   the node says to the token of the sign-in BEFORE that change, asked by the walk itself for carol\'s balance: ' + self.balance(token, 'carol'))
        record = self.stored('carol')
        say('   the node says of carol\'s record, asked by the walk itself: ' + record)
        self.hold('the hashes carol\'s record holds after the checker of her active key was replaced', self.beside(record),
                  [hashes['verify-k1'], hashes['verify-r1']], [hashes['verify-k1'], hashes['verify-br1']])
        kept = self.taken('the sign-in as carol under the same active key, its checker replaced', FROM_RECORD % ('carol', 'active'),
                          'carol', '--key', 'carol-act', fault=FROM_RECORD % ('carol', 'owner'))
        number = self.free_token()
        block = self.applied('carol\'s transaction after that change (create)', FROM_RECORD % ('carol', 'active'),
                             'create', {'precision': 4, 'max_issued': '1000'}, fault=FROM_RECORD % ('carol', 'owner'))
        there = self.until('the node showed the token', lambda: [now for now in [self.token(number)] if '"token":null' not in now.replace(' ', '')], 30)[0]
        say('   after, the node says of token %d, asked by the walk itself: %s' % (number, there))
        if '"issuer":"carol"' not in there.replace(' ', ''):
            raise Failed('the node does not show a token of carol\'s at that number: ' + there)
        say('   TAKEN AND APPLIED (%s) with the hash the record holds NOW: the same key, and the claims of step 8 named another.' % block)
        self.vault_key('carol-act2')
        self.record_change('ANOTHER active key: `carol-act2`, stored with the default checker of its type (auth-sig setActive, signed by her owner key)',
                           'carol', 'setActive', {'active': self.spec('carol-act2')}, self.owner_file)
        # The token of the sign-in made under `carol-act`, presented now that another key stands in its place, for what
        # only carol is answered. No rule says what the node must do with it (gofractally/psibase#2817): told, not held.
        answer = self.balance(kept, 'carol')
        say('   TOLD, NOT HELD (gofractally/psibase#2817): the token of the sign-in made under the active key `carol-act`, presented by')
        say('   the walk itself AFTER that key was replaced by another, for carol\'s own balance (nobody else is answered it): ' + answer)
        say('   So the node %s.' % ('ANSWERED that token AS CAROL' if '"amount"' in answer else
                                    'answered that token as it answers nobody' if 'permission denied' in answer else
                                    'REFUSED that token'))
        self.refused('the sign-in as carol under the active key that was replaced', NO_RECORD % 'carol', 'carol', '--key', 'carol-act',
                     fault=FROM_RECORD % ('carol', 'active'))
        self.taken('the sign-in as carol under her new active key', FROM_RECORD % ('carol', 'active'), 'carol', '--key', 'carol-act2',
                   fault=NO_RECORD % 'carol')
        say('   REFUSED under the key that was replaced (no record holds it now), TAKEN under the one that replaced it.')

    def owner_replaced(self):
        hashes = self.hashes
        say()
        say('10. THE OWNER KEY REPLACED: requested by the owner key, it WAITS (the account is paused); then her partner confirms it')
        self.vault_key('carol-own2')
        self.record_change('a change of carol\'s owner key to `carol-own2` REQUESTED (auth-sig requestOwnerChange, signed by her owner key)',
                           'carol', 'requestOwnerChange', {'owner': self.spec('carol-own2'), 'active': self.spec('carol-act2')}, self.owner_file)
        say('   while the change waits, the node says of carol, asked by the walk itself: ' + self.state('carol'))
        waits = self.signing('the sign-in as carol under her owner key while the change of it waits', FROM_RECORD % ('carol', 'owner'), 'login', 'carol',
                             fault=NO_RECORD % 'carol')
        say('   psicl login carol, while the change waits: exit %d' % waits.returncode)
        said(waits)
        say('   TOLD, NOT HELD: the node %s that sign-in; the words above are psicl\'s for it.' % ('REFUSED' if waits.returncode else 'TOOK'))
        self.record_change('the change CONFIRMED by carol\'s partner (auth-sig confirm, sent as root)', 'root', 'confirm', {'account': 'carol'})
        say('   after, the node says of carol, asked by the walk itself: ' + self.state('carol'))
        record = self.stored('carol')
        say('   and of her record: ' + record)
        self.hold('the hashes carol\'s record holds after her owner key was replaced', self.beside(record),
                  [hashes['verify-r1'], hashes['verify-r1']], [hashes['verify-k1'], hashes['verify-r1']])
        self.refused('the sign-in as carol under the owner key that was replaced', NO_RECORD % 'carol', 'carol',
                     fault=FROM_RECORD % ('carol', 'owner'))
        self.taken('the sign-in as carol under her new owner key', FROM_RECORD % ('carol', 'owner'), 'carol', '--key', 'carol-own2',
                   fault=FROM_RECORD % ('carol', 'active'))
        say('   REFUSED under the owner key that was replaced (no record holds it: a confirmed change leaves no prior owner),')
        say('   TAKEN under the one that replaced it.')

    def no_record_taken(self):
        say()
        say('11. A KEY NO RECORD HOLDS, TAKEN: dan\'s auth service takes every claim (auth-any); psicl login dan --key other')
        self.must(self.tool('create', '-i', 'dan'), 'the account dan, on auth-any: no key is its own', '   the tool: ')
        self.fuel('dan')
        token = self.taken('the sign-in as dan under the key `other`', NO_RECORD % 'dan', 'dan', '--key', 'other', fault=FROM_RECORD % ('dan', 'owner'))
        before = self.balance(token, 'dan')
        say('   the walk itself asks the node for dan\'s balance of token 1, with the token of this sign-in: ' + before)
        if 'permission denied' in before or '"address":null' not in before.replace(' ', ''):
            raise Failed('the node does not answer the token of the sign-in as dan')
        block = self.applied('dan\'s transaction under the key `other` (accept_token)', NO_RECORD % 'dan', 'accept_token', {'token': 1},
                             fault=FROM_RECORD % ('dan', 'owner'))
        self.balance_made(token, 'dan', before)
        say('   TAKEN AND APPLIED (%s): the key and the hash step 1 was refused with for alice. No record holds the key, so its' % block)
        say('   claim names the code the node\'s list gives for the key\'s type; the node ran that code and it said yes. It proves')
        say('   nothing about who dan is: his auth service takes every claim.')

    def checker_replaced(self):
        say()
        say('12. A CHECKER ACCOUNT GIVEN OTHER CODE: verify-r1 is given code that takes no signature; then a key stored before, and a key no record holds')
        before = self.listed()
        old = before.get('verify-r1')
        record = self.stored('alice')
        say('   before: the node lists for verify-r1 the code %s, and says of alice\'s record, asked by the walk itself: %s' % (old, record))
        if old is None or self.beside(record) != [old] * 2:
            raise Failed('alice\'s record does not hold, beside both keys, the hash of the code verify-r1 holds: this step has nothing to show')
        # WHO PAYS is not this step's subject. An account the chain's own packages made has nothing to pay with for a
        # transaction of its own (the node refuses it: "verify-r1 has insufficient resource balance"), so the walk sends
        # it fuel from the treasury first, as it does for every account it makes. (Where the chain names no billing
        # service nothing is sent, and nothing is said of paying: nobody bills.)
        if self.fuel('verify-r1'):
            say('   (THE WALK PAID for what follows: verify-r1 was sent fuel from the treasury, as every account the walk makes is. An')
            say('   account the chain\'s own packages made has nothing to pay with for a transaction of its own, and the node refuses')
            say('   it then; who pays is not this step\'s subject.)')
        # The tool, as the account itself and with no key: the chain was booted with none, so anybody acts for the accounts
        # its own packages made.
        self.must(self.tool('deploy', 'verify-r1', MIRROR + '.wasm', MIRROR + '-schema.json'),
                  'verify-r1 is given the code of the test service VerifyMirror (setcode setCode, sent as verify-r1 itself, no key)', '   the tool: ')
        after = self.until('the node\'s list of checkers changed', lambda: [now for now in [self.listed()] if now != before], 30)[0]
        say('   after, the node\'s list of checkers, each entry as `psicl checkers` prints it:')
        for name in after:
            say('      %s %s' % (name, after[name]))
        new = after.get('verify-r1')
        self.hold('whether the node still lists verify-r1, and whether with the code it held before', ('verify-r1' in after, new == old),
                  (True, False), (True, True))
        others = lambda hashes: sorted((name, code) for name, code in hashes.items() if name != 'verify-r1')
        wrong = dict(before)
        wrong['verify-k1'] = new
        self.hold('the hashes the node lists for the other checkers', others(after), others(before), others(wrong))

        # A KEY STORED BEFORE: alice's record names the code her key was stored with, which is verify-r1's no more.
        record = self.stored('alice')
        say('   the node says of alice\'s record after that, asked by the walk itself: ' + record)
        self.hold('the hashes alice\'s record holds after verify-r1 was given other code', self.beside(record), [old] * 2, [new] * 2)
        self.hold('whether a checker account of the node\'s list still holds the code alice\'s record names', old in after.values(), False, True)
        self.taken('the sign-in as alice, whose record names code that verify-r1 holds no more', FROM_RECORD % ('alice', 'owner'), 'alice',
                   fault=NO_RECORD % 'alice')
        number = self.free_token()
        block = self.applied('alice\'s transaction after verify-r1 was given other code (create)', FROM_RECORD % ('alice', 'owner'),
                             'create', {'precision': 4, 'max_issued': '1000'}, fault=NO_RECORD % 'alice')
        there = self.until('the node showed the token', lambda: [now for now in [self.token(number)] if '"token":null' not in now.replace(' ', '')], 30)[0]
        say('   after, the node says of token %d, asked by the walk itself: %s' % (number, there))
        if '"issuer":"alice"' not in there.replace(' ', ''):
            raise Failed('the node does not show a token of alice\'s at that number: ' + there)
        say('   TAKEN AND APPLIED (%s): a key stored before goes on being checked by the code its record names, whatever its' % block)
        say('   checker account holds now.')

        # A KEY NO RECORD HOLDS: its claim names the code the list gives for the key's type NOW, which takes no signature.
        result = self.signing('the sign-in as dan under the key `other`, after verify-r1 was given other code', NO_RECORD % 'dan',
                              'login', 'dan', '--key', 'other', fault=FROM_RECORD % ('dan', 'owner'))
        say('   the sign-in as dan under the key `other`, which no record holds: psicl login dan --key other: exit %d' % result.returncode)
        said(result)
        outcome = ('taken' if result.returncode == 0 else
                   'refused: ' + NOT_ACCEPTED if NOT_ACCEPTED in result.stderr else
                   'not signed in, and not in the node\'s words for a proof the claim\'s code did not accept')
        self.hold('what became of the sign-in as dan under a key no record holds, its claim naming the code verify-r1 holds now',
                  outcome, 'refused: ' + NOT_ACCEPTED, 'taken')
        say('   REFUSED, in the node\'s own words for a proof the claim\'s code did not accept: no record holds that key, so its claim')
        say('   named the code the node\'s list gives for the key\'s type NOW. (Step 11: the same key for the same account, taken')
        say('   while verify-r1 held its own code.)')

        # TOLD, NOT HELD: an account made while the other code stands. No rule of the walk says what becomes of it.
        path = self.vault_key('erin')
        made = self.tool('create', '-k', path, 'erin')
        say('   the tool: an account erin, on a P-256 key `erin` made now, stored as alice\'s was (the default checker of its type): exit %d' % made.returncode)
        if made.returncode != 0:
            said(made)
            say('   TOLD, NOT HELD: no such account was made; the words above are the tool\'s.')
            return
        say('   the node says of erin\'s record, asked by the walk itself: ' + self.stored('erin'))
        logged = len(self.claims())
        told = self.psicl('login', 'erin')
        say('   psicl login erin: exit %d' % told.returncode)
        said(told)
        for line in self.claims()[logged:]:
            say('      psicl\'s log: ' + line)
        say('   TOLD, NOT HELD: the node %s that sign-in.' % ('REFUSED' if told.returncode else 'TOOK'))

    def vault_gone(self, seconds=10):
        """The vault process of the scratch home, asked to stop: whether the pid it wrote for itself is gone."""
        try:
            pid = int(open(self.home + '/vault.pid').read().strip())
        except (OSError, ValueError):
            pid = None
        for words in (['broker', 'stop'], ['vault', 'stop']):
            try:
                self.command([PSICL, *words], None, 30)
            except (OSError, subprocess.TimeoutExpired):
                pass
        end = time.time() + seconds
        while pid is not None and subprocess.run(['ps', '-p', str(pid)], capture_output=True).returncode == 0:
            if time.time() > end:
                return False
            time.sleep(0.1)
        return True

    def end(self):
        """The vault asked to stop, the node ended by its handle and waited for; only then the folder goes. The file
        with the private key the walk made goes first, and whatever becomes of the folder."""
        try:
            os.remove(self.owner_file)
        except FileNotFoundError:
            pass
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
    for needed in (NODE, PSIBASE, PACKAGES, MIRROR + '.wasm', MIRROR + '-schema.json'):
        if not os.path.exists(needed):
            sys.exit('PSICL_NODE has no ' + needed[len(BUILD) + 1:])
    # (psicl's vault process finds its module beside the program it was started from.)
    for needed in (PSICL, os.path.join(os.path.dirname(PSICL), 'vault.wasm')):
        if not os.path.exists(needed):
            sys.exit('there is no ' + needed + ': the psicl to walk with, and vault.wasm beside it (PSICL_WALK_PSICL)')
    if LOG:
        try:
            open(LOG, 'x').close()
        except FileExistsError:
            sys.exit('PSICL_WALK_LOG names a file that exists: name a new one')
    say('psicl on a node of the new transaction form. THE NODE IS A TEST-MODE NODE (--insecure-test-mode: its vault')
    say('is open with no passkey, its socket is its admin), reached over its unix socket only. The production-mode')
    say('run is the browser walk\'s.')
    run = tempfile.mkdtemp(prefix='psicl-new-form-', dir='/tmp')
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
        say('whose key is stored with another checker than its type\'s default signed in and had a transaction applied; the wallet\'s')
        say('view came to be live; the sign-in screen signed in; an account signed under its active key and under its owner key,')
        say('each claim with the hash of its own place; a replaced checker and replaced keys were followed at the next signing; a key')
        say('no record holds was taken for an account that takes every claim; a checker account was given other code: a key stored')
        say('before went on signing by the code its record names, and the key no record holds was refused by the code that account')
        say('holds now; psicl\'s log says of every claim where its checker was taken from.')
    if PLANTS:
        # A walk with the planted faults in: it ends well only if each of them turned its line red.
        say()
        say('THE PLANTED FAULTS: %d were held, each in place of what is right, at its own line:' % len(walk.planted))
        for what, red in walk.planted:
            say('   %s: %s' % ('RED    ' if red else 'NOT RED', what))
        if failed or not walk.planted or not all(red for _, red in walk.planted):
            say('NOT EVERY PLANTED FAULT WAS REACHED AND RED: see above.')
            return 1
        say('EVERY PLANTED FAULT TURNED ITS LINE RED.')
    return 0 if not failed and gone else 1


if __name__ == '__main__':
    sys.exit(main())

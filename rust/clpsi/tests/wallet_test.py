#!/usr/bin/env python3
"""clpsi against a real node, with nobody at the keyboard.

Boots a chain from a built tree's runtime pieces, makes and funds two
accounts whose keys are in clpsi's vault, and checks, through `clpsi call`,
`clpsi session` and the headless terminal:

  M1  the runtime: request/reply, plugin to plugin through the broker, who
      is asking, a persistent table across starts of the program
  M2  the tokens2 client plugin's reads, live: a balance changes after a
      transfer made with the `psibase` tool, told by an event, not polled
  M3  its commands, each one transaction
  M4  the terminal wallet: screens, a live balance, clpsi's own question
      (the vault's passphrase, once per run) in its reserved colour
  C2  one transaction across plugins, and when the user is asked: never for
      their own view on its own service, always for what crosses apps

Usage:
  wallet_test.py [--keep] [--tcp]

Environment (defaults in brackets):
  CLPSI        the clpsi binary        [~/psibase-clpsi-target/rust/release/clpsi]
  CLPSI_NODE   psinode, rust/release/psibase, share/psibase/packages   [~/psibase-clpsi-node]
  CLPSI_DEV    a directory with client-plugin.wasm and cli.view.wasm of tokens2   [/tmp/clpsi-dev/tokens2]
  CLPSI_ECHO   a directory with the echo test plugin's client-plugin.wasm        [/tmp/clpsi-dev/echo]
  CLPSI_PORT   [8693]      CLPSI_CHAIN  [/tmp/clpsi-test-chain]

--keep leaves the node running when the script ends.
--tcp also checks the node over TLS on TCP with a bearer token (the
development certificate authority in ~/.psibase-dev-ca), not only over
the unix socket.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HOME = os.path.expanduser('~')
HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..'))
CLPSI = os.environ.get('CLPSI', HOME + '/psibase-clpsi-target/rust/release/clpsi')
NODE = os.environ.get('CLPSI_NODE', HOME + '/psibase-clpsi-node')
DEV = os.environ.get('CLPSI_DEV', '/tmp/clpsi-dev/tokens2')
ECHO = os.environ.get('CLPSI_ECHO', '/tmp/clpsi-dev/echo')
PORT = os.environ.get('CLPSI_PORT', '8693')
CHAIN = os.environ.get('CLPSI_CHAIN', '/tmp/clpsi-test-chain')
PSIBASE = NODE + '/rust/release/psibase'
API = ['-a', 'http://psibase.localhost/', '--proxy', 'unix:' + CHAIN + '/socket']
PASSPHRASE = 'not a secret: a test'

checks = 0


def check(condition, what):
    global checks
    if not condition:
        raise AssertionError(what)
    checks += 1
    print('  ok  ' + what)


def psibase(*args, stdin=None):
    result = subprocess.run([PSIBASE, *args, *API], input=stdin, capture_output=True, text=True)
    if result.returncode != 0:
        raise AssertionError('psibase %s: %s' % (' '.join(args), result.stderr.strip()[-600:]))
    return result.stdout


def push(actions):
    psibase('push', '-', stdin=json.dumps(actions))


def boot():
    stop()
    if os.path.exists(CHAIN):
        # Never deleted: moved where it can be looked at.
        os.makedirs('/tmp/trash', exist_ok=True)
        shutil.move(CHAIN, '/tmp/trash/clpsi-chain-%d' % int(time.time()))
    print('booting a chain in %s on port %s' % (CHAIN, PORT))
    subprocess.run(['bash', REPO + '/tools/page-load/boot-chain.sh', NODE, PORT, CHAIN], check=True,
                   stdout=subprocess.DEVNULL)
    packages = ['--package-source', NODE + '/share/psibase/packages']
    psibase('install', *packages, '--local', '-y', 'XIndex', 'XEvents')
    psibase('install', *packages, '-y', 'Tokens2')
    # `prod` may have the accounts the command line makes funded as a
    # sign-up is: 100.0000 PSI and fuel.
    push([{'sender': 'prod', 'service': 'genesis', 'method': 'set_sponsor',
           'data': {'account': 'prod', 'enabled': True}}])


def stop():
    try:
        os.kill(int(open(CHAIN + '/psinode.pid').read()), 15)
        time.sleep(1)
    except (OSError, ValueError):
        pass


class User:
    """An account whose key is in a vault of its own (a CLPSI_HOME)."""

    def __init__(self, name, tcp=False):
        self.name = name
        self.home = tempfile.mkdtemp(prefix='clpsi-home-%s-' % name)
        self.env = dict(os.environ, CLPSI_HOME=self.home, CLPSI_PASSPHRASE=PASSPHRASE,
                        CLPSI_LOG=self.home + '/dev.log')
        self.node = (['-a', 'https://psibase.localhost:' + PORT, '--cacert', HOME + '/.psibase-dev-ca/ca.pem']
                     if tcp else API)
        self.dev = ['--dev', 'tokens2=' + DEV, '--dev', 'echo=' + ECHO, '--dev', 'echo2=' + ECHO]

    def clpsi(self, *args, ok=True):
        result = subprocess.run([CLPSI, *self.node, *self.dev, *args], env=self.env, capture_output=True,
                                text=True, timeout=120)
        if ok and result.returncode != 0:
            raise AssertionError('clpsi %s: %s' % (' '.join(args), result.stderr.strip()))
        return result.stdout if ok else result

    def call(self, service, method, args=None, yes=False):
        out = self.clpsi('call', service, method, json.dumps(args or {}), *(['--yes'] if yes else []))
        return json.loads(out)

    def create(self):
        """A key made in the vault, an account made with it, funded."""
        public = self.clpsi('key', 'generate', self.name)
        check('BEGIN PUBLIC KEY' in public, '%s: a key is made in the vault' % self.name)
        path = self.home + '/%s.pub' % self.name
        open(path, 'w').write(public.strip() + '\n')
        psibase('create', '-k', path, self.name)
        push([{'sender': 'prod', 'service': 'genesis', 'method': 'welcome', 'data': {'account': self.name}}])
        out = self.clpsi('login', self.name)
        check('signed in as ' + self.name in out, '%s signs in: the node gives a token' % self.name)

    def session(self, service='tokens2', yes=False):
        return Session(self, service, yes)

    def headless(self, keys, size='100x30', yes=False, locked=False):
        """`locked`: nothing answers the vault's question but the keys."""
        env = self.env
        if locked:
            self.env = {k: v for k, v in env.items() if k != 'CLPSI_PASSPHRASE'}
        try:
            result = self.clpsi('open', 'tokens2', '--headless', '--size', size, '--keys', keys,
                                *(['--yes'] if yes else []), ok=False)
        finally:
            self.env = env
        if result.returncode != 0:
            raise AssertionError('headless `%s`: %s\n%s' % (keys, result.stderr.strip(), result.stdout))
        return result.stdout


class Session:
    """`clpsi session`: one live client plugin, driven by lines."""

    def __init__(self, user, service, yes):
        args = [CLPSI, *user.node, *user.dev, 'session', service] + (['--yes'] if yes else [])
        self.process = subprocess.Popen(args, env=user.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.PIPE, text=True, bufsize=1)

    def line(self, text, timeout=60):
        self.process.stdin.write(text + '\n')
        self.process.stdin.flush()
        result = []
        reader = threading.Thread(target=lambda: result.append(self.process.stdout.readline()), daemon=True)
        reader.start()
        reader.join(timeout)
        if not result or not result[0]:
            raise AssertionError('no answer to `%s`: %s' % (text, self.process.stderr.read() if self.process.poll() is not None else 'still running'))
        return json.loads(result[0])

    def call(self, method, args=None):
        reply = self.line('call %s %s' % (method, json.dumps(args or {})))
        if 'error' in reply:
            raise AssertionError('%s: %s' % (method, reply['error']))
        return reply['ok']

    def fails(self, method, args=None):
        reply = self.line('call %s %s' % (method, json.dumps(args or {})))
        return reply.get('error')

    def wait(self, event, seconds=30):
        reply = self.line('wait %s %d' % (event, seconds), timeout=seconds + 10)
        if 'error' in reply:
            raise AssertionError('waiting for %s: %s' % (event, reply['error']))
        return reply['args']

    def drain(self):
        """Forgets the events emitted so far."""
        reply = self.line('events')
        while 'ok' not in reply:
            reply = json.loads(self.process.stdout.readline())

    def close(self):
        self.process.stdin.close()
        self.process.wait(10)


PAGE = {'page': {'first': 10}}


def balance_of(session, token=1):
    for edge in session.call('balances', PAGE)['edges']:
        if edge['node']['token']['id'] == token:
            return edge['node']['amount']
    return None


def until(session, wanted, what, seconds=30):
    """Waits, by the plugin's events and not by asking again and again,
    until the balance is `wanted`."""
    end = time.time() + seconds
    while True:
        got = balance_of(session)
        if got == wanted:
            return check(True, what)
        if time.time() > end:
            raise AssertionError('%s: the balance is %s, not %s' % (what, got, wanted))
        session.wait('balance_changed', seconds)


def give(account, units):
    """A transfer from the treasury, made with the `psibase` tool."""
    own = lambda who: {'trustee': who, 'beneficiary': who, 'kind': 0, 'tag': ''}
    push([{'sender': 'prod', 'service': 'tokens2', 'method': 'transfer',
           'data': {'token_id': 1, 'from': own('prod'), 'to': own(account), 'amount': {'value': units},
                    'memo': 'from the treasury', 'data': '', 'requireAck': False}}])


def m1_runtime(alice):
    print('M1: the runtime')
    described = alice.clpsi('describe', 'echo')
    check('echo(text: string) -> string' in described.replace('utf8', 'string'), 'describe lists a method with its types')
    check('echoed(' in described and 'Counter' in described, 'describe lists events and tables')
    check(alice.call('echo', 'echo', {'text': 'hello'}) == 'hello', 'a request is answered')
    check(alice.call('echo', 'echo', ['positional']) == 'positional', 'arguments may be an array')
    who = alice.call('echo', 'who')
    check(who['user'] == 'alice' and who['service'] == 'echo', 'login told the plugin its user and its own name')
    check(who['sender'] == 'echo/view' and who['origin'] == 'echo', 'the sender is stamped by the broker: the app\'s own view')
    check(len(who['chain']) == 64, 'and which network')
    relayed = alice.call('echo', 'relay', {'to': 'echo2'})
    check(relayed['service'] == 'echo2', 'a plugin reaches another plugin, loaded when first addressed')
    check(relayed['sender'] == 'echo' and relayed['origin'] == 'echo', 'which sees the plugin as its sender and the first app as the origin')
    first = alice.call('echo', 'count', {'name': 'a'})
    second = alice.call('echo', 'count', {'name': 'a'})
    check(second == first + 1, 'a persistent table outlives the program (%d, then %d)' % (first, second))
    tables = os.path.join(alice.home, who['chain'], 'alice', 'echo', 'tables')
    check(os.path.exists(tables) and oct(os.stat(tables).st_mode & 0o777) == '0o600', 'in a private file under the chain, the user and the service')
    failed = alice.clpsi('call', 'echo', 'fail', '{"why":"because"}', ok=False)
    check(failed.returncode != 0 and 'because' in failed.stderr, 'a failure is the caller\'s failure')
    wrong = alice.clpsi('call', 'echo', 'echo', '{"text":5}', ok=False)
    check(wrong.returncode != 0, 'arguments of the wrong type are refused before anything is sent')


def c2_transactions(alice):
    print('C2: one transaction across plugins; when the user is asked')
    # The echo plugin is two apps here, `echo` and `echo2`. Neither is a
    # service on the chain, so what is signed is refused there: the checks
    # are on what reached the signing, and on whether anybody was asked.
    def call(method, args, yes=False):
        return alice.clpsi('call', 'echo', method, json.dumps(args), *(['--yes'] if yes else []), ok=False)
    own = call('act', {'method': 'ping', 'data': ''})
    check(own.returncode != 0 and 'approval' not in own.stderr,
          'a plugin\'s transaction for its own view is signed without a question (the chain then refuses it: %s)'
          % own.stderr.strip()[-60:])
    crossing = call('act_with', {'with': 'echo2', 'method': 'ping', 'their_method': 'pong'})
    check(crossing.returncode != 0 and 'crosses apps' in crossing.stderr,
          'a transaction two apps added to is not signed without the user\'s approval')
    approved = call('act_with', {'with': 'echo2', 'method': 'ping', 'their_method': 'pong'}, yes=True)
    check(approved.returncode != 0 and 'crosses apps' not in approved.stderr, 'with --yes it is signed (and refused by the chain)')
    log = open(alice.home + '/dev.log').read()
    check('echo.ping + echo2.pong' in log, 'one transaction with each plugin\'s action under its own service: echo.ping + echo2.pong')
    grabbed = alice.call('echo', 'tempt', {'with': 'echo2'})
    check('only the plugin that opened' in grabbed, 'a plugin that was handed a transaction cannot submit it')
    stray = call('join', {'handle': 12345, 'method': 'pong'})
    check(stray.returncode != 0 and 'no such transaction' in stray.stderr, 'a handle that names nothing adds nothing')


def m2_reads(alice, bob):
    print('M2: the wallet, read side, live')
    described = alice.clpsi('describe', 'tokens2')
    for name in ['summary()', 'balances(page:', 'history(token:', 'balance_changed(', 'synced(block:']:
        check(name in described, 'describe tokens2 lists ' + name.rstrip('(:'))
    a = alice.session()
    summary = a.call('summary')
    check(summary['user'] == 'alice' and summary['status'] == 'live' and summary['block'] > 0,
          'summary: alice, live, as of block %d' % summary['block'])
    page = a.call('balances', PAGE)
    check(page['edges'][0]['node']['token']['symbol'] == 'psi' and page['edges'][0]['node']['amount'] == '100.0000',
          'balances: 100.0000 PSI, with the token\'s details')
    check(page['pageInfo']['hasNextPage'] is False and page['edges'][0]['cursor'] != '', 'a page has cursors and says there is no more')
    check(a.fails('balances', {'page': {}}) is not None, 'a page without a size is refused')
    check(a.call('token', {'id': 1})['precision'] == 4, 'token by number')
    check(a.call('find_token', {'name': 'PSI'})['id'] == 1, 'token by symbol')
    check(a.call('find_token', {'name': 'nosuchsym'}) is None, 'no such token')
    check(a.call('owned_tokens', PAGE)['edges'] == [], 'alice owns no token')
    a.drain()

    block = a.call('summary')['block']
    give('alice', 250000)
    changed = a.wait('balance_changed')
    check(changed['balance']['amount'] == '125.0000', 'a transfer made with the psibase tool is told by an event: 125.0000')
    check(balance_of(a) == '125.0000', 'and the next read says so')
    a.wait('synced')
    check(a.call('summary')['block'] > block, 'the block moved on')
    at = a.call('summary')['block']
    history = a.call('history', {'token': 0, 'page': {'first': 5}})
    newest = history['edges'][0]['node']
    check(newest['amount'] == '25.0000' and newest['effect'] == 'incoming' and newest['from_holder'] == 'prod',
          'history, newest first: +25.0000 from prod')
    check(history['block'] >= at,
          'the history page was read at a block (%d) no older than the wallet\'s (%d)' % (history['block'], at))
    older = a.call('history', {'token': 0, 'page': {'first': 1}})
    check(older['pageInfo']['hasNextPage'], 'history is paged')
    rest = a.call('history', {'token': 0, 'page': {'first': 5, 'after': older['pageInfo']['endCursor']}})
    check(rest['edges'] and rest['edges'][0]['node'] != newest, 'and the next page continues after the cursor')
    return a


def m3_commands(alice, bob, a):
    print('M3: commands')
    b = bob.session()
    check(balance_of(b) == '100.0000', 'bob has 100.0000 PSI')
    # bob has not said what to do with deposits of PSI: a transfer waits.
    # Neither session was started with --yes: the user's own view asking
    # its own app's plugin is not asked per transaction.
    receipt = a.call('send', {'token': 1, 'to': 'bob', 'amount': '5', 'memo': 'lunch', 'require_ack': True})
    check(len(receipt['transaction']) == 64, 'send: one transaction, its id comes back, and nothing was asked')
    request = a.call('requests', PAGE)['edges'][0]['node']
    check(request['status'] == 'confirmed' and 'send 5 PSI to bob' in request['what'], 'the request is recorded as confirmed')
    b.wait('escrow_changed')
    waiting = b.call('waiting', PAGE)['edges']
    check(len(waiting) == 1 and waiting[0]['node']['incoming'] and waiting[0]['node']['amount'] == '5.0000'
          and waiting[0]['node']['memo'] == 'lunch', 'it waits for bob: 5.0000 PSI, "lunch"')
    check(b.call('summary')['waiting_for_me'] == 1, 'bob\'s summary counts it')
    until(a, '120.0000', 'alice\'s balance is 120.0000 while it waits')
    check(a.call('waiting', PAGE)['edges'][0]['node']['incoming'] is False, 'and alice sees it as sent by her')
    transfer = waiting[0]['node']
    b.call('accept', {'token': 1, 'creditor': 'alice', 'tag': transfer['tag']})
    until(b, '105.0000', 'bob accepts: 105.0000')
    check(b.call('waiting', PAGE)['edges'] == [], 'nothing waits any more')

    # Declined, and taken back.
    a.call('send', {'token': 1, 'to': 'bob', 'amount': '2', 'memo': 'no', 'require_ack': True})
    b.wait('escrow_changed')
    tag = b.call('waiting', PAGE)['edges'][0]['node']['tag']
    b.call('decline', {'token': 1, 'creditor': 'alice', 'tag': tag})
    until(a, '120.0000', 'bob declines: alice has it back')
    a.call('send', {'token': 1, 'to': 'bob', 'amount': '3', 'memo': '', 'require_ack': True})
    until(a, '117.0000', 'another waits')
    tag = a.call('waiting', PAGE)['edges'][0]['node']['tag']
    a.call('cancel', {'token': 1, 'debitor': 'bob', 'tag': tag})
    until(a, '120.0000', 'alice takes it back')
    check(a.fails('cancel', {'token': 1, 'debitor': 'bob', 'tag': tag}) is not None, 'which cannot be done twice')

    # bob lets PSI arrive; then a plain send lands at once.
    b.call('set_token_state', {'token': 1, 'state': 'accept'})
    b.wait('balance_changed')
    check(b.call('balances', PAGE)['edges'][0]['node']['state'] == 'accept', 'set_token_state: bob accepts PSI')
    a.call('send', {'token': 1, 'to': 'bob', 'amount': '1.5', 'memo': '', 'require_ack': False})
    until(b, '106.5000', 'a plain send to bob lands: 106.5000')
    a.call('burn', {'token': 1, 'amount': '0.5', 'memo': ''})
    until(a, '118.0000', 'burn: alice has 118.0000')

    error = a.fails('send', {'token': 1, 'to': 'bob', 'amount': '1000000', 'memo': '', 'require_ack': False})
    check(error is not None, 'a transaction the chain refuses is a failure with its reason: ' + str(error)[:60])
    request = a.call('requests', {'page': {'first': 1}})['edges'][0]['node']
    check(request['status'] == 'failed' and request['error'], 'and a request that says failed')
    check(a.fails('send', {'token': 1, 'to': 'bob', 'amount': 'x', 'memo': '', 'require_ack': False}) is not None,
          'an amount that is not one is refused by the plugin')

    # A token shown though none is held: kept on this device.
    a.call('watch', {'token': 1, 'on': True})
    a.close()
    b.close()


def m4_terminal(alice, bob):
    print('M4: the terminal wallet')
    screen = alice.headless('until:PSI')
    print(screen)
    check('clpsi' in screen.splitlines()[0] and 'alice @ psibase.localhost' in screen.splitlines()[0],
          'clpsi\'s bar: the app, the user, the network')
    check('● live' in screen.splitlines()[0], 'and that it is live')
    check('PSI' in screen and '118.0000' in screen, 'Balances: PSI 118.0000')
    check('current as of block' in screen, 'the view says as of which block')

    # A balance changes on screen after a transfer from another account.
    def later():
        time.sleep(3)
        give('alice', 70000)
    threading.Thread(target=later, daemon=True).start()
    screen = alice.headless('until:118.0000 until:125.0000')
    check('125.0000' in screen, 'the balance changes on screen when somebody pays alice')

    screen = alice.headless('until:PSI dump 3 until:WHEN until:+7.0000 dump 2 until:Nothing_waits dump 4 until:asked_for_nothing dump')
    parts = screen.split('----\n')
    check('from the treasury' in parts[1] and '+7.0000' in parts[1], 'Activity: the payment, newest first')
    check('Nothing waits' in parts[2], 'Waiting: nothing')
    check('You have asked for nothing' in parts[3], 'Requests: nothing in this session')

    screen = alice.headless('until:PSI Enter until:decimals dump Esc')
    check('Token PSI' in screen and 'decimals      4' in screen, 'a token\'s details')

    # The send form. Nothing is asked per transaction; the vault's
    # passphrase is, once in a run, by clpsi and in its colour.
    secret = 'text:' + PASSPHRASE.replace(' ', '_')
    keys = ('until:PSI s text:bob Tab text:2.25 Tab Tab text:coffee dump Enter '
            'until:Passphrase_of_your_key dump colours %s Enter until:Sent dump '
            's text:bob Tab text:0.25 Tab Tab Enter until:Sent_0.25 dump' % secret)
    screen = alice.headless(keys, locked=True)
    parts = screen.split('----\n')
    check('Send' in parts[0] and 'bob' in parts[0] and '2.25' in parts[0], 'the send form')
    asked = parts[1]
    check('clpsi asks, for the app tokens2' in asked and 'Sign this transaction' not in asked,
          'clpsi asks for the passphrase of the key, not whether to sign')
    check(PASSPHRASE not in screen, 'what is typed into it is not shown')
    check('⚠ clpsi asks' in asked.splitlines()[-1], 'the status bar says who is asking')
    colours = parts[2].splitlines()
    check(colours[-1].startswith('####'), 'the status bar is in the reserved colour')
    check(any('#' in line for line in colours[5:-1]), 'and so is the question')
    check('Sent 2.25 PSI to bob' in parts[3], 'the transaction is sent once the vault is open')
    check('Sent 0.25 PSI to bob' in parts[4] and 'Passphrase' not in parts[4],
          'a second transaction in the same run asks nothing: the vault is unlocked once')
    check('122.5000' in alice.headless('until:122.5000'), 'and the balance shows both')

    # The vault stays locked: nothing is sent.
    screen = alice.headless('until:PSI s text:bob Tab text:1 Tab Tab Enter until:Passphrase_of_your_key Esc until:stayed_locked',
                            locked=True)
    check('stayed locked' in screen, 'Esc at the passphrase: nothing is signed')
    check('122.5000' in alice.headless('until:122.5000 wait:1500'), 'and nothing was sent')

    # The command line.
    screen = alice.headless('until:PSI : text:send_bob_0.75_psi_thanks Enter until:Sent')
    check('Sent 0.75 PSI to bob' in screen, ':send bob 0.75 psi thanks')
    b = bob.session()
    until(b, '109.7500', 'bob received all three: 109.7500')
    b.close()

    # No view can draw in clpsi's colour or outside its region: see the unit
    # tests of screen.rs; here, that nothing of the view's is orange.
    screen = alice.headless('until:PSI colours')
    rows = screen.split('----\n')[0].splitlines()
    check(not any('#' in row for row in rows), 'with no question open nothing on screen is in the reserved colour')


def served(alice):
    """The modules from the app's own site on the chain, not from disk."""
    print('served from the chain')
    # Billing is on: the app's account needs fuel to store its files.
    push([{'sender': 'prod', 'service': 'tokens2', 'method': 'transfer',
           'data': {'token_id': 1, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': ''},
                    'to': {'trustee': 'vserver', 'beneficiary': 'tokens2', 'kind': 2, 'tag': ''},
                    'amount': {'value': 100000000}, 'memo': 'fuel', 'data': '', 'requireAck': False}}])
    for name in ['client-plugin.wasm', 'cli.view.wasm']:
        psibase('upload', '-S', 'tokens2', '-t', 'application/wasm', DEV + '/' + name, '/' + name)
    alice.dev = ['--dev', 'echo=' + ECHO]
    summary = alice.call('tokens2', 'summary')
    check(summary['user'] == 'alice' and summary['status'] == 'live',
          'the client plugin is fetched from tokens2\'s site (signed in: the identity gate lets it through)')
    cached = [name for name in os.listdir(alice.home + '/cache') if name.endswith('.wasm')]
    check(len(cached) == 1, 'and kept by its hash: ' + cached[0][:16] + '…')
    check('PSI' in alice.headless('until:PSI'), 'the view too')
    nobody = User('nobody')
    nobody.dev = []
    refused = nobody.clpsi('describe', 'tokens2', ok=False)
    check(refused.returncode != 0 and '401' in refused.stderr,
          'somebody not signed in is refused the file by the identity gate (401)')


def tcp(alice_name):
    print('over TCP and TLS, with a bearer token')
    user = User(alice_name + 't', tcp=True)
    user.create()
    s = user.session()
    summary = s.call('summary')
    check(summary['status'] == 'live', 'the event socket works over TLS on TCP with a bearer token')
    s.drain()
    give(user.name, 10000)
    check(s.wait('balance_changed')['balance']['amount'] == '101.0000', 'and delivers events')
    s.close()


def main():
    for path in [CLPSI, PSIBASE, DEV + '/client-plugin.wasm', DEV + '/cli.view.wasm', ECHO + '/client-plugin.wasm']:
        if not os.path.exists(path):
            sys.exit('missing: %s (see rust/clpsi/README.md for the build)' % path)
    boot()
    try:
        alice, bob = User('alice'), User('bob')
        alice.create()
        bob.create()
        m1_runtime(alice)
        c2_transactions(alice)
        a = m2_reads(alice, bob)
        m3_commands(alice, bob, a)
        m4_terminal(alice, bob)
        served(alice)
        if '--tcp' in sys.argv:
            tcp('carol')
        print('\nall %d checks passed' % checks)
    finally:
        if '--keep' not in sys.argv:
            stop()


if __name__ == '__main__':
    main()

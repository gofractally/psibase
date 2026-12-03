#!/usr/bin/env python3
"""The bridges' client plugins against a real node, with nobody at the keyboard.

Boots a chain of its own, installs the ETH bridge with its relay and the
generic signing service, and plays the OTHER chain from files: the Ethereum
side is `demo/ethbridge/vault-fixture.json` (real receipts and account proofs
of a local EVM, made once), the beacon chain is the synthetic test committee
(`ethrelay-core`'s example `dev_beacon`, whose slots are set to the clock of
this run), the three custody providers are the real `signing-daemon` with the
fixture's throwaway seeds. No Ethereum node, no Ethereum key.

What goes through the client plugin (`clpsi call`, `clpsi session`, the
headless terminal) and what does not is said in each phase:

  E0  the node's proof watchdog: what psinode's DEFAULT (200 ms) does with a
      transaction that carries an Ethereum proof, printed with the time it
      took: a bootstrap proof, and a finality update with its BLS signature.
      (Both are applied on this engine: the test needs no --proof-timeout-ms.)
  E1  summary and card: a bridge that is not set up says so; set up, the
      vault, the chain, the fees, the three signers; as of a block
  E2  the deposit is DESCRIBED for the user's own Ethereum wallet: to, value,
      data (the signed-in account's number), a command line; nothing is sent
  E3  PROOFS THROUGH THE BRIDGE'S OWN PLUGIN (`prove`: the bridge's action
      with its evidence, `host.submit_with`): refused first, each before or
      by the chain and with nothing changed: a proof that sets the bridge
      up (the operator's), a witness over the chain's bound, a witness that
      does not prove its fact (the chain's verify service refuses it).
      Then the fixture's deposit proof is published by carol, a third
      account (anybody may: she earns the bounty), with `clpsi call`: the
      client says what the transaction carried and which verify services
      the chain lets the bridge's plugin name; a second time is the
      service's refusal.
      LIVE: that deposit reaches a session that was already open BY THE
      BRIDGE'S EVENTS, with a notice in words; it is in the user's
      deposits, by owner; the credit is HELD FOR THE USER BY THE BRIDGE
      (`ethbridge.<user>.16` at tokens2), not in their balance
  E4  withdraw THROUGH THE PLUGIN: taken from what the bridge holds (one
      action of this service, nobody asked); and, when that is not enough,
      ONE transaction across two apps: the wallet's plugin deposits exactly
      what is missing, then withdraw (the user is shown it); paged by owner;
      cancel THROUGH THE PLUGIN puts the allowance back
  E5  a batch made, the providers' signatures gathered, THROUGH THE PLUGIN;
      the call that executes it is the fixture's calldata, byte for byte;
      the call that collects an allocation
  E6  the batch finalized by its proof, published FROM THE TERMINAL VIEW
      (Relay, p, a file's path): a proof source's answer of two steps, the
      finality update and then the receipt, each a transaction with its
      evidence, the second sent when the first was applied; the open
      session learns it by the bridge's events, with no read; what no
      event of the bridge's says (Ethereum's finality, a provider's
      signature) is read on `refresh`
  E7  the terminal view: six screens, keys and the pointer, a call shown,
      a withdrawal typed, a batch opened

Usage:
  bridge_test.py [--keep] [--watchdog-only]

Environment (defaults in brackets):
  CLPSI          the clpsi binary   [~/psibase-webclient-target/rust/release/clpsi]
  CLPSI_NODE     psinode, rust/release/psibase, share/psibase/packages   [~/psibase-clpsi-node-own]
  BRIDGE_TARGET  where the bridge packages and tools were built   [~/psibase-bridges-target]
                   wasm32-wasip1/release/packages/{EthBridge,Signing}.psi
                   tools/<host>/debug/{ethbridge-relayer,signing-daemon,examples/dev_beacon}
  BRIDGE_DEV     a directory with ethbridge/client-plugin.wasm and cli.view.wasm, and
                 tokens2/client-plugin.wasm (the wallet's plugin adds the deposit)   [/tmp/bridge-dev]
  BRIDGE_PACKAGED  1: clpsi is not given the bridge's modules: it loads them from
                 the bridge's site, as the installed package serves them   [unset]
  CLPSI_PORT     [8763] (and the next one, plain HTTP on loopback, for the tools)
  CLPSI_CHAIN    [/tmp/bridge-chain]
  BRIDGE_PROOF_MS  a proof watchdog other than psinode's default (200), if a
                 slower engine needs one   [unset]

REAL here: psinode and the packages; the EVM receipts and account proofs
(recorded once from a local EVM); verify-eth's checks, the BLS signature
included; the three signing daemons; clpsi, its broker and its vault.
SYNTHETIC: the beacon committee (a test key, 512 times) and its slots; and
there is no Ethereum node, so nothing is broadcast: the batch's completion is
the fixture's recorded receipt.

--keep leaves the node running when the script ends.
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
import zipfile

HOME = os.path.expanduser('~')
os.environ.setdefault('CLPSI', HOME + '/psibase-webclient-target/rust/release/clpsi')
os.environ.setdefault('CLPSI_NODE', HOME + '/psibase-clpsi-node-own')
os.environ.setdefault('CLPSI_PORT', '8763')
os.environ.setdefault('CLPSI_CHAIN', '/tmp/bridge-chain')
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wallet_test as w  # noqa: E402  (the helpers: check, psibase, push, User, Session)

REPO = w.REPO
NODE = w.NODE
CHAIN = w.CHAIN
PORT = int(w.PORT)
HTTP_PORT = PORT + 1
TARGET = os.environ.get('BRIDGE_TARGET', HOME + '/psibase-bridges-target')
DEV = os.environ.get('BRIDGE_DEV', '/tmp/bridge-dev')
PROOF_MS = os.environ.get('BRIDGE_PROOF_MS')
PACKAGED = os.environ.get('BRIDGE_PACKAGED') == '1'
HOST = subprocess.check_output(['rustc', '-vV'], text=True).split('host: ')[1].splitlines()[0]
TOOLS = TARGET + '/tools/' + HOST + '/debug'
RELAYER = TOOLS + '/ethbridge-relayer'
DAEMON = TOOLS + '/signing-daemon'
BEACON = TOOLS + '/examples/dev_beacon'
PACKAGES = CHAIN + '-packages'
WORK = CHAIN + '-work'
HTTP_API = 'http://psibase.localhost:%d/' % HTTP_PORT
EVM = json.load(open(REPO + '/demo/ethbridge/vault-fixture.json'))
FIXTURE = json.load(open(REPO + '/demo/ethbridge/relay-fixture.json'))
PROVIDERS = ['sigone', 'sigtwo', 'sigtri']
# The signing deployment and the providers' seeds the fixture's vault was
# deployed for (EthBridge/service/src/tests.rs uses the same).
DEPLOYMENT = '11' * 32
SEEDS = ['01' * 32, '02' * 32, '03' * 32]
check = w.check


def keypair(name):
    """A P-256 key in a private file, and its public half."""
    os.makedirs(WORK + '/keys', mode=0o700, exist_ok=True)
    private, public = WORK + '/keys/%s.pem' % name, WORK + '/keys/%s.pub' % name
    if not os.path.exists(private):
        subprocess.run(['openssl', 'genpkey', '-algorithm', 'EC', '-pkeyopt', 'ec_paramgen_curve:P-256', '-out', private],
                       check=True, capture_output=True)
        os.chmod(private, 0o600)
        subprocess.run(['openssl', 'pkey', '-in', private, '-pubout', '-out', public], check=True, capture_output=True)
    return private, public


def fuel(account):
    """Billing is on: an account that sends transactions needs fuel."""
    own = {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': ''}
    w.push([{'sender': 'prod', 'service': 'tokens2', 'method': 'transfer',
             'data': {'token_id': 1, 'from': own, 'to': {'trustee': 'vserver', 'beneficiary': account, 'kind': 2, 'tag': ''},
                      'amount': {'value': 100000000}, 'memo': 'fuel', 'data': '', 'requireAck': False}}])


def account(name):
    """An account with a key of its own in a file, funded."""
    private, public = keypair(name)
    w.psibase('create', '-k', public, name)
    w.push([{'sender': 'prod', 'service': 'genesis', 'method': 'welcome', 'data': {'account': name}}])
    return private


def push_as(sender, actions):
    """Actions signed with the sender's key file."""
    result = subprocess.run([w.PSIBASE, 'push', '--sign', keypair(sender)[0], '-', *w.API], input=json.dumps(actions),
                            capture_output=True, text=True)
    if result.returncode != 0:
        raise AssertionError('push as %s: %s' % (sender, result.stderr.strip()[-600:]))


def act(sender, service, method, data):
    return {'sender': sender, 'service': service, 'method': method, 'data': data}


def submit(actions, proofs, signer='publisher', ok=True):
    """A transaction with Ethereum evidence: each proof's claim and witness
    travel with it. This is the relayer (`EthBridge/relayer`), used here
    for what an operator does once (the relay's anchor, the bridge's
    `init`) and for E0; the proofs a user publishes go through the
    bridge's own plugin (`prove`)."""
    path = WORK + '/bundle.json'
    json.dump({'actions': actions, 'witnesses': [p['witness'] for p in proofs]}, open(path, 'w'))
    result = subprocess.run([RELAYER, 'submit', HTTP_API, path, keypair(signer)[0]], capture_output=True, text=True, timeout=300)
    try:
        trace = json.loads(result.stdout)
    except ValueError:
        trace = {}
    error = trace.get('error') or (result.returncode and (result.stderr.strip()[-800:] or result.stdout.strip()[-800:])) or None
    if ok and error:
        raise AssertionError('a transaction with evidence was refused: %s' % error)
    # The block it is in, as the relayer says it (the node's Psibase-In-Block):
    # what a process started next passes as --at-least-block.
    global APPLIED
    said = [line for line in result.stderr.splitlines() if line.startswith('ethbridge-relayer: applied in block ')]
    if said:
        APPLIED = int(said[-1].split()[-1])
    return error


APPLIED = 0


def packages():
    """The runtime's packages and the bridge's, in one source."""
    if os.path.exists(PACKAGES):
        os.makedirs('/tmp/trash', exist_ok=True)
        shutil.move(PACKAGES, '/tmp/trash/bridge-packages-%d' % int(time.time()))
    os.makedirs(PACKAGES)
    source = NODE + '/share/psibase/packages'
    index = [e for e in json.load(open(source + '/index.json')) if e['name'] not in ('Signing', 'EthBridge', 'BtcBridge')]
    for entry in index:
        os.symlink(source + '/' + entry['file'], PACKAGES + '/' + entry['file'])
    for name in ['Signing', 'EthBridge']:
        out = PACKAGES + '/' + name + '.psi'
        shutil.copyfile(TARGET + '/wasm32-wasip1/release/packages/' + name + '.psi', out)
        meta = json.loads(zipfile.ZipFile(out).read('meta.json'))
        meta.update(file=name + '.psi', sha256=hashlib.sha256(open(out, 'rb').read()).hexdigest())
        index.append(meta)
    json.dump(index, open(PACKAGES + '/index.json', 'w'))


def start_node(proof_ms):
    """psinode on the chain's directory again, with a proof watchdog."""
    w.stop()
    args = [NODE + '/psinode', CHAIN, '--producer', 'prod', '--host', 'psibase.localhost',
            '--listen', 'https://127.0.0.1:%d' % PORT, '--listen', 'http://127.0.0.1:%d' % HTTP_PORT, '--listen', CHAIN + '/socket',
            '--tls-cert', HOME + '/.psibase-dev-ca/psibase.localhost.pem', '--tls-key', HOME + '/.psibase-dev-ca/psibase.localhost.key']
    if proof_ms:
        args += ['--proof-timeout-ms', str(proof_ms)]
    try:
        os.unlink(CHAIN + '/socket')
    except OSError:
        pass
    process = subprocess.Popen(args, cwd=NODE, stdin=subprocess.DEVNULL, stdout=open(CHAIN + '/node.log', 'a'), stderr=subprocess.STDOUT,
                               start_new_session=True)
    open(CHAIN + '/psinode.pid', 'w').write(str(process.pid))
    for _ in range(120):
        if os.path.exists(CHAIN + '/socket'):
            break
        time.sleep(0.5)
    # Producing again: a read answers.
    for _ in range(60):
        try:
            w.psibase('list')
            return
        except AssertionError:
            time.sleep(1)
    raise AssertionError('the node did not come back; see %s/node.log' % CHAIN)


def boot():
    w.stop()
    os.makedirs('/tmp/trash', exist_ok=True)
    for path in [CHAIN, WORK]:
        if os.path.exists(path):
            shutil.move(path, '/tmp/trash/%s-%d' % (os.path.basename(path), int(time.time())))
    os.makedirs(WORK)
    packages()
    print('booting a chain in %s on port %d' % (CHAIN, PORT))
    subprocess.run(['bash', REPO + '/tools/page-load/boot-chain.sh', NODE, str(PORT), CHAIN], check=True, stdout=subprocess.DEVNULL)
    source = ['--package-source', PACKAGES]
    w.psibase('install', *source, '--local', '-y', 'XIndex', 'XEvents')
    w.psibase('install', *source, '-y', 'Tokens2')
    w.push([act('prod', 'genesis', 'set_sponsor', {'account': 'prod', 'enabled': True})])
    w.psibase('install', *source, '-y', 'EthBridge')
    # The tools (the relayer, the signing daemons) reach the node over TCP with
    # no session: this chain answers whoever asks.
    host = 'x-http.psibase.localhost:%d' % PORT
    subprocess.run(['curl', '-sS', '--resolve', host + ':127.0.0.1', '-X', 'PUT', 'https://%s/identity_gate' % host,
                    '-H', 'Content-Type: application/json', '-d', '{"required":false}', '-o', '/dev/null'], check=True)
    for service in ['ethbridge', 'ethrelay', 'signhash']:
        fuel(service)


def beacon(block, slot, network, bootstrap=False):
    """The synthetic committee's proof that `block` is finalized at `slot`."""
    data = {'network': network, 'block': block, 'slot': slot, 'bootstrap': bootstrap}
    result = subprocess.run([BEACON], input=json.dumps(data), capture_output=True, text=True, check=True)
    return json.loads(result.stdout)


def slot_now(network):
    return (int(time.time()) - network['genesis_time']) // 12 - 3


def providers_sign():
    """One pass of each custody provider's daemon: it publishes its key or
    its signature for whatever is asked of it and irreversible."""
    for i, provider in enumerate(PROVIDERS):
        result = subprocess.run([DAEMON, 'once', WORK + '/signer-%d.json' % i], capture_output=True, text=True, timeout=120)
        if result.returncode != 0:
            raise AssertionError('signing daemon %s: %s' % (provider, (result.stderr or result.stdout).strip()[-600:]))


def until(what, read, seconds=60):
    """Until `read()` is true: for what the CHAIN has to do (irreversibility,
    a daemon's transaction), never for a client plugin to notice something."""
    end = time.time() + seconds
    while True:
        value = read()
        if value:
            return value
        if time.time() > end:
            raise AssertionError('waited %d s for: %s' % (seconds, what))
        time.sleep(1)


class Alice(w.User):
    """A user whose key is in a file too, so that the `psibase` tool can
    send what the plugin does not send yet."""

    def __init__(self, name):
        super().__init__(name)
        # BRIDGE_PACKAGED=1: the bridge's two modules are NOT given to clpsi: it takes
        # `/client-plugin.wasm` and `/cli.view.wasm` from the bridge's site, where the
        # installed PACKAGE put them.
        self.dev = ['--dev', 'tokens2=' + DEV + '/tokens2']
        if not PACKAGED:
            self.dev += ['--dev', 'ethbridge=' + DEV + '/ethbridge']

    def create(self):
        private = account(self.name)
        self.clpsi('key', 'import', private, '--name', self.name)
        out = self.clpsi('login', self.name)
        check('signed in as ' + self.name in out, '%s signs in: the node gives a token' % self.name)


def e0_watchdog(network):
    """psinode's default proof watchdog against an Ethereum proof."""
    print('E0  the proof watchdog')
    block = EVM['config']['block']
    anchor = slot_now(network)
    proof = beacon(block, anchor, network, bootstrap=True)
    init = act('ethrelay', 'ethrelay', 'init', {
        'network_json': json.dumps(network), 'checkpoint': proof['fact']['fact']['beacon'], 'fact_json': json.dumps(proof['fact']),
        'history_limit': 32, 'trust_slots': 57344, 'live_slots': 256})
    started = time.time()
    error = submit([init], [proof], ok=False)
    took = time.time() - started
    print('  a bootstrap proof (SSZ branches, no signature) under the default watchdog (200 ms): %.1f s: %s' % (took, error or 'APPLIED'))
    lines = ['bootstrap %.1f s: %s' % (took, error or 'APPLIED')]
    updated = False
    if error is None:
        # The costly kind: a finality update, 512 BLS public keys aggregated and one pairing check.
        # (A later slot than the anchor's: the test beacon chain's clock is this run's.)
        until('the next beacon slot', lambda: slot_now(network) > anchor, 30)
        update = beacon(EVM['deposit']['block'], slot_now(network), network)
        started = time.time()
        refused = submit([act('publisher', 'ethrelay', 'update', {'fact_json': json.dumps(update['fact'])})], [update], ok=False)
        took = time.time() - started
        print('  a finality update (a BLS sync-committee signature) under the default watchdog: %.1f s: %s' % (took, refused or 'APPLIED'))
        lines.append('update %.1f s: %s' % (took, refused or 'APPLIED'))
        updated = refused is None
    open(WORK + '/watchdog.txt', 'w').write('\n'.join(lines) + '\n')
    return init, proof, error, updated


def setup(network, init, proof, applied):
    """The relay anchored, the custody keys published, the bridge bound to
    the fixture's vault: what a deployment's operator does once."""
    if not applied:
        submit([init], [proof])
    w.push([act('signhash', 'signhash', 'init', {'deployment': DEPLOYMENT, 'providers': PROVIDERS}),
            act('ethbridge', 'ethbridge', 'requestKeys', {'providers': PROVIDERS})])
    os.makedirs(WORK + '/secrets', mode=0o700, exist_ok=True)
    for i, provider in enumerate(PROVIDERS):
        key = WORK + '/secrets/signer-%d.key' % i
        open(os.open(key, os.O_WRONLY | os.O_CREAT, 0o600), 'w').write(json.dumps({'deployment': DEPLOYMENT, 'seed': SEEDS[i]}))
        json.dump({'node_url': 'http://127.0.0.1:%d' % HTTP_PORT, 'host': 'signhash.psibase.localhost:%d' % HTTP_PORT, 'chain_url': HTTP_API,
                   'cli': w.PSIBASE, 'provider': provider, 'key_path': key, 'auth_key_path': keypair(provider)[0],
                   'deployment': DEPLOYMENT, 'journal': WORK + '/secrets/journal-%d.json' % i}, open(WORK + '/signer-%d.json' % i, 'w'))

    def published():
        providers_sign()
        custody = json.loads(get('/snapshot'))['custody']
        return all(k['key'] for k in custody) and signing_keys_ready()
    until('the providers publish their custody keys', published, 120)
    submit([act('ethbridge', 'ethbridge', 'init', {
        'chain_id': 1337, 'deployment': EVM['deployment'], 'vault': EVM['vault'], 'block': EVM['config']['block']['hash'],
        'account_fact': json.dumps(FIXTURE['proofs']['account']['fact']), 'configured_fact': json.dumps(FIXTURE['proofs']['config']['fact']),
        'treasury': 'treasury', 'batch_size': 1, 'withdrawal_fee': 1000})],
        [FIXTURE['proofs']['account'], FIXTURE['proofs']['config']])


def get(path, service='ethbridge'):
    """A GET of a service's own host, as the legacy page makes it."""
    import urllib.request
    request = urllib.request.Request('http://127.0.0.1:%d%s' % (HTTP_PORT, path), headers={'Host': '%s.psibase.localhost:%d' % (service, HTTP_PORT)})
    with urllib.request.urlopen(request, timeout=60) as reply:
        return reply.read().decode()


def graphql(query, service='ethbridge'):
    """A GraphQL query of a service's own host, WITH NO SESSION: what
    anybody is answered. A refusal by status is `{'errors': [...]}` too."""
    import urllib.error
    import urllib.request
    request = urllib.request.Request('http://127.0.0.1:%d/graphql' % HTTP_PORT, data=json.dumps({'query': query}).encode(),
                                     headers={'Host': '%s.psibase.localhost:%d' % (service, HTTP_PORT), 'Content-Type': 'application/json'})
    try:
        with urllib.request.urlopen(request, timeout=60) as reply:
            return json.loads(reply.read().decode())
    except urllib.error.HTTPError as error:
        return {'errors': [{'message': 'HTTP %d' % error.code}], 'data': None}


def get_status(path, service='ethbridge'):
    import urllib.error
    try:
        get(path, service)
        return 200
    except urllib.error.HTTPError as error:
        return error.code


def signing_keys_ready():
    try:
        state = json.loads(get('/snapshot', 'signhash'))
    except Exception:
        return True  # the signing service's own snapshot is not what is tested here
    keys = state.get('keys') or []
    return all(k.get('public_root') for k in keys) if keys else True


def e1_summary(alice, initialized):
    # A new process, right after the relayer's transaction: it reads no
    # earlier than the block that transaction is in.
    s = alice.call('ethbridge', 'summary', at_least=APPLIED if initialized else 0)
    if initialized:
        check(APPLIED > 0 and s['block'] >= APPLIED, 'E1 a new process reads no earlier than the block the relayer\'s transaction is in (%d): block %d' % (APPLIED, s['block']))
    if not initialized:
        check(s['sync'] == 'live' and not s['initialized'] and s['block'] > 0, 'E1 a bridge that is not set up says so, as of a block (%d)' % s['block'])
        card = alice.call('ethbridge', 'card')
        check('not set up' in ' '.join(card['lines']), 'E1 its card says so')
        return
    check(s['initialized'] and s['user'] == 'alice' and s['vault'] == '0x' + EVM['vault'] and s['chain_id'] == '1337',
          'E1 set up: the vault and the Ethereum chain (%s on %s), as of block %d' % (s['vault'], s['chain_id'], s['block']))
    check(s['withdrawal_fee_text'] == '0.00001000 ETH' and s['fee_bps'] == 10 and s['publisher_bps'] == 5000 and s['batch_size'] == 1,
          'E1 the fees and the batch size')
    check([x['address'] for x in s['signers']] == ['0x' + a for a in EVM['signer_addresses']] and [x['provider'] for x in s['signers']] == PROVIDERS,
          'E1 the three custody signers are the fixture vault\'s, each with its provider')
    card = alice.call('ethbridge', 'card', at_least=APPLIED)
    check(card['title'] == 'ETH Bridge' and 'Ethereum chain 1337' in card['lines'][0], 'E1 the card: %s' % card['lines'][0])


def e2_deposit_request(alice):
    call = alice.call('ethbridge', 'deposit_request', {'amount': '0.01'})
    check(call['to'] == '0x' + EVM['vault'] and call['chain_id'] == '1337', 'E2 the deposit goes to the vault on chain 1337')
    check(call['value_wei'] == str(1000000 * 10**10) and call['value_text'] == '0.01000000 ETH', 'E2 its value is exact: %s wei' % call['value_wei'])
    recipient = int(call['data'][10:], 16)
    check(call['data'].startswith('0x13765838') and len(call['data']) == 2 + 8 + 64, 'E2 its data is deposit(uint64) with one argument')
    # The fixture's deposit was made for alice: the recipient in its receipt's log is the number in the data.
    check('%064x' % recipient in json.dumps(FIXTURE['proofs']['deposit']['fact']),
          'E2 the recipient is the signed-in account\'s number (%d), the one the fixture\'s deposit for alice names' % recipient)
    check('cast send 0x' + EVM['vault'] in call['command'] and '--value ' + call['value_wei'] in call['command'], 'E2 a ready command line: nothing was sent')
    refused = alice.clpsi('call', 'ethbridge', 'deposit_request', json.dumps({'amount': '0.000000001'}), ok=False)
    check(refused.returncode != 0 and 'eight decimal places' in refused.stderr, 'E2 an amount finer than 10 gwei is refused in words')
    return recipient


# The accounts of the EthBridge package, all the bridge's owner's (`ethbridge+1` is its query service).
VERIFIERS = {'ethbridge', 'ethbridge+1', 'ethrelay', 'verify-eth'}


def prove(user, steps):
    """`prove` of the bridge's own plugin, by `clpsi call`: the finished process."""
    path = WORK + '/steps-%d.json' % int(time.time() * 1000)
    json.dump({'steps': json.dumps(steps, separators=(',', ':'))}, open(path, 'w'))
    # (The argument is a file's worth of JSON: within what a command line holds.)
    return user.clpsi('call', 'ethbridge', 'prove', open(path).read(), ok=False)


def e3_proofs(carol, network, updated):
    """Proofs through the bridge's own plugin: what is refused, then the
    fixture's deposit, published by somebody who is not its owner."""
    print('E3  proofs through the bridge\'s own plugin')
    deposit = {'fact': FIXTURE['proofs']['deposit']['fact'], 'witness': FIXTURE['proofs']['deposit']['witness'],
               'block': EVM['deposit']['block']['hash'], 'batch': None, 'child': None}
    before = json.loads(get('/snapshot'))['config']
    # Refused by the plugin, before anything is signed.
    setup_proof = {'fact': FIXTURE['proofs']['account']['fact'], 'witness': FIXTURE['proofs']['account']['witness']}
    refused = prove(carol, setup_proof)
    check(refused.returncode != 0 and "its operator's" in refused.stderr, 'E3 a proof that sets the bridge up is not a client\'s to publish: ' + refused.stderr.strip()[-90:])
    fat = json.loads(json.dumps(deposit))
    fat['witness']['witness']['nodes'].append('00' * 100000)
    refused = prove(carol, fat)
    check(refused.returncode != 0 and 'a witness is at most 196608 bytes' in refused.stderr,
          'E3 a witness over the chain\'s bound is refused by the plugin (the host\'s bound, 1 MiB, is never reached): ' + refused.stderr.strip()[-70:])
    refused = prove(carol, dict(deposit, block=None))
    check(refused.returncode != 0 and 'names the Ethereum block' in refused.stderr, 'E3 a receipt\'s proof without its block is refused in words')
    # Refused by the CHAIN: the claim is the fact's, the witness proves another receipt.
    wrong = dict(deposit, witness=FIXTURE['proofs']['completed']['witness'])
    refused = prove(carol, wrong)
    check(refused.returncode != 0 and 'clpsi: chain:' in refused.stderr,
          'E3 a witness that does not prove its fact is the chain\'s refusal (verify-eth): ' + refused.stderr[refused.stderr.find('clpsi: chain:'):].strip()[:150])
    check(json.loads(get('/snapshot'))['config'] == before, 'E3 nothing of that reached the bridge')
    # What the chain lets the bridge's plugin name, as the client read it.
    said = [line for line in w.log_of(carol).splitlines() if 'evidence may name the verify services' in line]
    named = set(said[-1].split('verify services ')[-1].replace(',', ' ').split()) if said else set()
    check(named == VERIFIERS, 'E3 the verify services the chain says are ethbridge\'s, exactly: %s (the plugin names verify-eth)' % ', '.join(sorted(named)))
    # The deposit: the finality update first if the relay does not have the block yet, as a proof source answers.
    steps = [deposit]
    if not updated:
        finalized = int(json.loads(get('/snapshot'))['relay']['finalized_slot'])
        until('the next beacon slot', lambda: slot_now(network) > finalized, 30)
        update = beacon(EVM['deposit']['block'], slot_now(network), network)
        steps.insert(0, {'fact': update['fact'], 'witness': update['witness']})
    done = prove(carol, {'pending': False, 'steps': steps, 'already_credited': 0})
    receipts = json.loads(done.stdout) if done.returncode == 0 else []
    check(done.returncode == 0 and len(receipts) == len(steps) and receipts[-1]['text'].startswith('Deposit proof published') and receipts[-1]['block'] > 0,
          'E3 the deposit\'s proof published THROUGH THE BRIDGE\'S OWN PLUGIN by carol: %s' % (done.stderr.strip()[-300:] if done.returncode else receipts[-1]['text'] + ', block %d' % receipts[-1]['block']))
    size = len(json.dumps(FIXTURE['proofs']['deposit']['witness'], separators=(',', ':')).encode())
    carried = [line for line in done.stderr.splitlines() if 'carries evidence' in line]
    check(carried and 'for verify-eth' in carried[-1], 'E3 clpsi says what the transaction carried: %s (the fixture\'s witness is %d bytes)' % (carried[-1].strip() if carried else 'nothing', size))
    global APPLIED
    APPLIED = receipts[-1]['block']
    # (Not at once: a node trial-runs a transaction on its last head, which can be the
    # block before the one the deposit is in, and what such a transaction is then
    # reported as is the client's and the node's matter, not this test's.)
    until('the bridge\'s query has the deposit', lambda: json.loads(get('/snapshot'))['config'] != before, 30)
    time.sleep(2)
    again = prove(carol, deposit)
    check(again.returncode != 0 and 'already credited' in again.stderr, 'E3 the same deposit a second time is the service\'s refusal: ' + again.stderr.strip()[-70:])


def e3_deposit(alice, bob, carol, network, updated):
    """The fixture's deposit, finalized, and proved through the bridge's own
    plugin by a third account, while a session of the plugin is open: its
    owner's, and somebody else's."""
    other = bob.session('ethbridge')
    check(other.call('summary')['sync'] == 'live', 'E3 bob, who has nothing to do with it, has a live session too')
    other.drain()
    session = alice.session('ethbridge')
    before = session.call('summary')
    check(before['sync'] == 'live' and before['reserve_text'] == '0.00000000 ETH', 'E3 a signed-in session is live, as of block %d' % before['block'])
    session.drain()
    e3_proofs(carol, network, updated)
    told = session.wait('notice')
    check('was credited' in told['text'] and '0.00999000 ETH' in told['text'] and 'holds' in told['text'],
          'E3 LIVE: the open session is told by the bridge\'s event, in words: %s' % told['text'])
    session.wait('state_changed')
    s = session.call('summary')
    check(s['reserve_text'] == '0.01000000 ETH' and s['sync'] == 'live' and s['block'] > before['block'],
          'E3 LIVE: its state moved with the event, no read: the vault holds %s, block %d' % (s['reserve_text'], s['block']))
    # PUBLIC events reach a session that sent no transaction and owns nothing here; the owner's do not.
    other.wait('state_changed')
    theirs = other.call('summary')
    check(theirs['reserve_text'] == '0.01000000 ETH' and theirs['sync'] == 'live',
          'E3 LIVE for everybody: bob\'s session, which sent nothing, got the public stateChanged: %s' % theirs['reserve_text'])
    told_bob = other.line('wait notice 3', timeout=15)
    check('error' in told_bob, 'E3 the owner\'s event (depositCredited, to alice only) did NOT reach bob')
    check(other.fails('held') is None and other.call('held')['units'] == '0', 'E3 bob is told what the bridge holds for BOB: nothing')
    other.close()
    held = session.call('held')
    check(held['units'] == '999000', 'E3 the credit is HELD FOR THE USER BY THE BRIDGE: %s (as of block %d)' % (held['text'], held['block']))
    mine = session.call('deposits', {'page': {'last': 10}})
    check(len(mine['edges']) == 1 and mine['block'] > 0, 'E3 the user\'s deposits, by owner, read at block %d' % mine['block'])
    d = mine['edges'][0]['node']
    check(d['owner'] == 'alice' and d['amount_text'] == '0.01000000 ETH' and d['credited_text'] == '0.00999000 ETH' and d['publisher'] == 'carol'
          and d['bounty_text'] == '0.00000500 ETH', 'E3 deposit %s: %s, %s credited, %s to its publisher %s' % (d['id'], d['amount_text'], d['credited_text'], d['bounty_text'], d['publisher']))
    check(session.call('deposit', {'id': d['id']}) == d, 'E3 one deposit by its id is the same row')
    session.close()
    # PRIVATE: a deposit is its owner's. Bob, signed in, is listed none of
    # alice's and is refused her row; nobody without a session is answered
    # a list, a row or what is held; the REST lists are gone.
    other = bob.session('ethbridge')
    theirs = other.call('deposits', {'page': {'last': 10}})
    check(theirs['edges'] == [] and theirs['block'] > 0, 'E3 PRIVATE: bob\'s deposits are bob\'s own: none (alice\'s is listed to nobody else)')
    error = other.fails('deposit', {'id': d['id']})
    check(error and 'permission denied' in error, 'E3 PRIVATE: alice\'s deposit by its id is refused to bob: %s' % (error or '').splitlines()[0][:110])
    other.close()
    for query in ('{ deposits(owner: "alice", first: 5) { edges { node { id owner amount } } } }',
                  '{ deposits(first: 5) { edges { node { id owner amount } } } }',
                  '{ deposit(id: "%s") { owner amount credited } }' % d['id'],
                  '{ heldFor(owner: "alice") }'):
        reply = graphql(query)
        check(reply.get('errors') and 'alice' not in json.dumps(reply.get('data')) and '999000' not in json.dumps(reply.get('data')),
              'E3 PRIVATE: with no session, refused: %s' % query[:60])
    gone = {path: get_status(path) for path in ('/deposits', '/deposits?limit=100', '/deposit?id=%s' % d['id'], '/withdrawals', '/batches')}
    check(all(status != 200 for status in gone.values()), 'E3 PRIVATE: the REST lists and rows answer nobody: %s' % gone)
    said = graphql('{ depositCredited(id: "%s") no: depositCredited(id: "999") }' % d['id'])
    check(said.get('data') == {'depositCredited': True, 'no': False},
          'E3 public, for whoever publishes proofs: THAT the vault\'s deposit %s was proved here (no account, no amount)' % d['id'])
    # What the bridge holds for somebody is told to that account only.
    refused = get_status('/held')
    check(refused == 401, 'E3 what the bridge holds for an account is not told to somebody who is not signed in (HTTP %d)' % refused)


def e4_withdrawals(alice):
    token = alice.call('ethbridge', 'summary')['token']
    address = '0x' + EVM['payments'][0]['address']
    # No --yes: a transaction of the user's own view on its own service is not asked about.
    session = alice.session('ethbridge')
    session.drain()
    receipt = session.call('withdraw', {'address': address, 'amount': '0.008'})
    check(receipt['block'] > 0, 'E4 withdraw THROUGH THE PLUGIN, from what the bridge holds: one action, nobody asked, applied in block %d' % receipt['block'])
    session.wait('state_changed')
    s = session.call('summary')
    check(s['escrow_text'] == '0.00801000 ETH', 'E4 LIVE: the amount and the fee are locked: %s' % s['escrow_text'])
    check(session.call('held')['units'] == '198000', 'E4 and left what the bridge holds for the user: 0.00198000 ETH remain')
    session.close()
    # The user takes the rest into their own balance: the WALLET's command
    # (what is held for an account is the account's to withdraw).
    alice.call('tokens2', 'withdraw', {'token': token, 'custodian': 'ethbridge', 'kind': 16, 'tag': '', 'amount': '0.00198'})
    session = alice.session('ethbridge', yes=True)
    until('the bridge holds nothing for the user', lambda: session.call('held')['units'] == '0', 20)
    check(True, 'E4 the user took the rest into their balance with the wallet: the bridge holds 0 for them')
    session.drain()
    # Now nothing is held: the wallet's plugin adds a deposit of exactly
    # what is missing, in the same transaction (shown to the user: --yes).
    receipt = session.call('withdraw', {'address': address, 'amount': '0.0005'})
    check(receipt['block'] > 0, 'E4 withdraw with nothing held: ONE transaction across two apps (the wallet\'s deposit, then withdraw), block %d' % receipt['block'])
    session.wait('state_changed')
    check(session.call('summary')['escrow_text'] == '0.00852000 ETH' and session.call('held')['units'] == '0',
          'E4 exactly what was missing was put in and locked (0.00051000 ETH more); nothing is left held')
    page = session.call('withdrawals', {'page': {'last': 1}})
    check(len(page['edges']) == 1 and page['pageInfo']['hasPreviousPage'] and page['edges'][0]['node']['amount_text'] == '0.00050000 ETH',
          'E4 the newest of the user\'s withdrawals, one row a page, and "more"')
    newest = page['edges'][0]['node']
    older = session.call('withdrawals', {'page': {'last': 1, 'before': page['pageInfo']['startCursor']}})
    first = older['edges'][0]['node']
    check(first['amount_text'] == '0.00800000 ETH' and not older['pageInfo']['hasPreviousPage'] and first['address'] == address,
          'E4 the page before it: the first withdrawal, and nothing older')
    check(newest['can_cancel'] and newest['status_text'] == 'queued', 'E4 a queued withdrawal of one\'s own can be cancelled')
    session.drain()
    receipt = session.call('cancel', {'request': newest['id']})
    check(len(receipt['transaction']) == 64 and receipt['block'] > 0, 'E4 cancel THROUGH THE PLUGIN: one transaction, applied in block %d' % receipt['block'])
    session.wait('activity_changed')
    again = session.call('withdrawals', {'page': {'last': 1}})['edges'][0]['node']
    check(again['status_text'] == 'cancelled' and not again['can_cancel'], 'E4 LIVE: the session then reads it cancelled')
    check(session.call('held')['units'] == '51000', 'E4 the cancelled allowance is held for the user again: 0.00051000 ETH')
    error = session.fails('cancel', {'request': newest['id']})
    check(error and 'cannot be cancelled' in error, 'E4 cancelling it twice is the chain\'s refusal, in the service\'s words: %s' % error.splitlines()[0])
    error = session.fails('withdraw', {'address': address, 'amount': '5'})
    check(error is not None, 'E4 a withdrawal the user cannot pay for is refused: %s' % (error or '').splitlines()[0][:90])
    session.close()
    # PRIVATE: which Ethereum address an account withdraws to is on no chain but this one,
    # and is answered to that account only.
    for query in ('{ withdrawals(owner: "alice", first: 5) { edges { node { id owner address amount } } } }',
                  '{ withdrawals(first: 5) { edges { node { id owner address amount } } } }',
                  '{ withdrawal(id: "%s") { owner address amount } }' % first['id']):
        reply = graphql(query)
        check(reply.get('errors') and EVM['payments'][0]['address'] not in json.dumps(reply.get('data')),
              'E4 PRIVATE: with no session, refused: %s' % query[:62])
    return first['id']


def e5_batch(alice):
    session = alice.session('ethbridge')
    session.drain()
    receipt = session.call('make_batch')
    check(receipt['block'] > 0, 'E5 make_batch THROUGH THE PLUGIN, applied in block %d' % receipt['block'])
    session.wait('state_changed')
    check(session.call('summary')['active_batch'] == '0', 'E5 the state read after it names the outstanding batch')
    batch = session.call('batch', {'nonce': '0'})
    check(batch['digest'] == EVM['digest'], 'E5 its digest is the fixture\'s EIP-712 digest')
    check(batch['gathered'] == [False] * 3 and not batch['ready'] and 'waiting for the signing providers' in batch['stage'],
          'E5 nothing is signed yet: %s' % batch['stage'])
    error = session.fails('batch_call', {'nonce': '0'})
    check(error and 'two signatures' in error, 'E5 a batch that is not signed has no call to execute')

    # The providers sign once the request is irreversible: the chain's work.
    def two_published():
        providers_sign()
        return sum(session.call('batch', {'nonce': '0'})['published']) >= 2
    until('two providers publish their signatures', two_published, 120)
    batch = session.call('batch', {'nonce': '0'})
    check('ready to gather' in batch['stage'], 'E5 published signatures are seen when the batch is READ AGAIN (no event says so): %s' % batch['stage'])
    for signer in [0, 1]:
        session.call('gather', {'batch': '0', 'signer': signer})
    batch = session.call('batch', {'nonce': '0'})
    check(batch['gathered'][:2] == [True, True] and batch['ready'], 'E5 two signatures gathered THROUGH THE PLUGIN: %s' % batch['stage'])
    call = session.call('batch_call', {'nonce': '0'})
    check(call['data'] == '0x' + EVM['calldata'] and call['to'] == '0x' + EVM['vault'] and call['value_wei'] == '0',
          'E5 the call that executes it is the fixture\'s calldata, byte for byte (%d bytes)' % (len(EVM['calldata']) // 2))
    claim = session.call('claim_call', {'recipient': '0x' + EVM['payments'][0]['address']})
    check(claim['data'] == '0xddeae033' + EVM['payments'][0]['address'].rjust(64, '0'), 'E5 the call that collects the recipient\'s allocation')
    error = session.fails('gather', {'batch': '7', 'signer': 0})
    check(error and 'Unknown ETH batch' in error, 'E5 gathering for a batch that does not exist is the chain\'s refusal: %s' % (error or '')[:70])
    session.close()


def e6_complete(alice, carol, network, request):
    session = alice.session('ethbridge')
    before = session.call('summary')
    session.drain()
    finalized = int(session.call('summary')['finalized_slot'])
    until('the next beacon slot', lambda: slot_now(network) > finalized, 30)
    update = beacon(EVM['completed']['block'], slot_now(network), network)
    # What a proof source answers for the transaction that executed the batch:
    # the finality that covers its block, then its receipt. In a file, which
    # carol names on the terminal view's Relay screen.
    path = WORK + '/completed-steps.json'
    json.dump({'pending': False, 'txid': '0x' + '00' * 32, 'steps': [
        {'fact': update['fact'], 'witness': update['witness'], 'block': None, 'batch': None, 'child': None},
        {'fact': FIXTURE['proofs']['completed']['fact'], 'witness': FIXTURE['proofs']['completed']['witness'],
         'block': EVM['completed']['block']['hash'], 'batch': 0, 'child': None}]}, open(path, 'w'))
    screen = carol.headless('until:Custody 6 until:Publish_a_proof dump p text:%s Enter until:proofs_published dump' % path, app='ethbridge')
    w.show('E6 a proof published from the terminal view', screen)
    check('p   Publish a proof' in screen and '2 proofs published; the last: Batch 0\'s execution on Ethereum published' in screen,
          'E6 the TERMINAL VIEW publishes a proof source\'s answer from a file: two steps, the finality update (%d bytes of witness) and the receipt'
          % len(json.dumps(update['witness'], separators=(',', ':'))))
    refused = carol.headless('until:Custody 6 until:Publish_a_proof p text:%s Enter until:of_2: dump' % path, app='ethbridge')
    flat = ' '.join(refused.split())
    said = flat[flat.rfind('step '):][:230] if 'of 2:' in flat else ''
    check(said and ('nothing was published' in flat or 'before it were published' in flat),
          'E6 the same file again: the chain refuses, and the view says at which step and what was published: %s' % (said or refused[-300:]))
    # The open session learns it by the bridge's events: no read.
    def settled():
        session.wait('state_changed')
        return session.call('summary')['active_batch'] == ''
    until('the completion reaches the session by events', settled, 60)
    now = session.call('summary')
    check(now['sync'] == 'live' and now['active_batch'] == '' and now['reserve_text'] == '0.00200000 ETH' and now['block'] > before['block'],
          'E6 LIVE: no batch outstanding, %s left in the vault, block %d: by events, with no read' % (now['reserve_text'], now['block']))
    check(now['finalized_slot'] == before['finalized_slot'],
          'E6 NOT in any event of the bridge\'s: Ethereum\'s finality (ethrelay\'s): alice\'s session still says slot %s' % now['finalized_slot'])
    after = session.call('refresh')
    check(int(after['finalized_slot']) > int(before['finalized_slot']), 'E6 refresh reads it: slot %s' % after['finalized_slot'])
    batch = session.call('batch', {'nonce': '0'})
    check(batch['finalized'] and batch['block'] == EVM['completed']['block']['hash'], 'E6 the batch is finalized by the Ethereum block of its proof')
    check(batch['payments'] == [{'address': '0x' + EVM['payments'][0]['address'], 'amount_text': '0.00800000 ETH'}],
          'E6 PRIVATE: a batch says its payments as Ethereum sees them, and not whose they are: %s' % batch['payments'])
    hidden = graphql('{ batch(nonce: "0") { requests payments { request } } }')
    check(hidden.get('errors') and not hidden.get('data'), 'E6 PRIVATE: a batch has no request ids to give anybody')
    mine = session.call('withdrawals', {'page': {'first': 10}})
    status = {x['node']['id']: x['node']['status_text'] for x in mine['edges']}
    check(status[request] == 'allocated on Ethereum' and 'cancelled' in status.values(), 'E6 the user\'s withdrawals: %s' % status)
    session.close()


def e7_terminal(alice):
    screen = alice.headless('until:Custody dump', app='ethbridge')
    w.show('E7 the Bridge screen', screen)
    check('ETH Bridge' in screen and '0x' + EVM['vault'] in screen and 'live  ·  block' in screen,
          'E7 the Bridge screen: the vault, and that it is live as of a block')
    screen = alice.headless('until:Custody 2 until:Say_how_much d text:0.01 Enter until:Nothing_was_sent dump', app='ethbridge')
    w.show('E7 a deposit, described', screen)
    check('Nothing was sent' in screen and 'value   0.01000000 ETH' in screen and 'cast send 0x' + EVM['vault'] in screen,
          'E7 Deposit: d, an amount, Enter: the transaction for the user\'s own Ethereum wallet')
    screen = alice.headless('until:Custody clickon:Activity until:Your_withdrawals dump Tab until:Your_deposits dump', app='ethbridge')
    w.show('E7 Activity, by the pointer', screen)
    check('allocated on Ethereum' in screen and 'cancelled' in screen and 'Your deposits' in screen and '0.00999000 ETH' in screen,
          'E7 pointing at a tab opens it: the user\'s withdrawals, and Tab their deposits')
    screen = alice.headless('until:Custody 5 until:All_batches Enter until:Signer_1 dump Esc until:All_batches 6 until:Keep_the_bridge dump', app='ethbridge')
    w.show('E7 Explorer and Relay', screen)
    check('Batch 0' in screen and 'gathered' in screen and 'finalized' in screen and 'Make a batch' in screen,
          'E7 Explorer: a batch opened with Enter, its signers; Esc back; Relay')
    address = '0x' + EVM['payments'][0]['address']
    screen = alice.headless('until:Custody 3 until:0.00051000_ETH dump w text:%s Enter text:0.0002 Enter until:asked_for dump' % address, app='ethbridge')
    w.show('E7 a withdrawal, typed', screen)
    check('The bridge holds for you   0.00051000 ETH' in screen and 'Withdrawal of 0.00020000 ETH to ' + address + ' asked for' in screen,
          'E7 Withdraw: what the bridge holds for the user; w, an address, an amount: asked for (taken from what is held)')


def main():
    for path in [w.CLPSI, w.PSIBASE, RELAYER, DAEMON, BEACON, DEV + '/ethbridge/client-plugin.wasm', DEV + '/ethbridge/cli.view.wasm',
                 DEV + '/tokens2/client-plugin.wasm',
                 TARGET + '/wasm32-wasip1/release/packages/EthBridge.psi', TARGET + '/wasm32-wasip1/release/packages/Signing.psi']:
        if not os.path.exists(path):
            sys.exit('missing: %s (see the head of this file)' % path)
    boot()
    try:
        # Slot 9000 of the test beacon chain is now.
        network = {'genesis_root': '01' * 32, 'genesis_time': int(time.time()) // 12 * 12 - 9000 * 12,
                   'forks': [{'epoch': 0, 'version': '05000000', 'electra': True}]}
        for name in PROVIDERS + ['treasury', 'publisher']:
            account(name)
        # Started again with the plain HTTP listener the tools use (and the
        # node's default proof watchdog, unless BRIDGE_PROOF_MS says another).
        start_node(PROOF_MS)
        init, proof, error, updated = e0_watchdog(network)
        if '--watchdog-only' in sys.argv:
            return
        alice, bob, carol = Alice('alice'), Alice('bob'), Alice('carol')
        alice.create()
        bob.create()
        carol.create()
        e1_summary(alice, initialized=False)
        setup(network, init, proof, applied=error is None)
        e1_summary(alice, initialized=True)
        e2_deposit_request(alice)
        e3_deposit(alice, bob, carol, network, updated)
        request = e4_withdrawals(alice)
        e5_batch(alice)
        e6_complete(alice, carol, network, request)
        e7_terminal(alice)
        print('\n%d checks passed' % w.checks)
    finally:
        for user in w.USERS:
            try:
                user.clpsi('vault', 'stop', ok=False)
            except Exception:
                pass
        if '--keep' not in sys.argv:
            w.stop()


if __name__ == '__main__':
    main()

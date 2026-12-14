#!/usr/bin/env python3
"""clpsi between TWO live networks (gofractally/psibase#2449): a send to
somebody on another network is finished by clpsi itself, in one run. No
carrier program runs and no script does the second half: the checks are on
what the terminal shows.

It boots the open/closed pair with the bridge's own script
(packages/user/Bridge/live/open-closed.sh, without CARRIER), makes alice
on `open`, alice (another key) and bob on `closed`, and checks:

  N1  one home, two networks: `clpsi key import` + `clpsi login <account>
      --network <address>` (the two commands of the guide) beside the
      home's own session; `whoami` lists both; the home's own is untouched
  N2  nobody signed in on the other network: `clpsi send` sends, says so
      plainly, prints the link, and tries nothing there
  N3  signed in on both: `clpsi send 10 PSI to bob@closed…` says where from
      and where to first, asks once (the first time: naming the network's
      address and the name it has confirmed), and ends "Arrived on …"
  N4  the second send to that network asks only "Send?"; `--yes` asks nothing
  N5  what is refused, in words: an account not signed in as `--from`, a
      network not signed in on as `--from`, the same network, an address
      that is no network
  N6  `clpsi logout --network`: the session beside is gone, the home's stays
  N7  the bridge's full-screen view: a send typed there ends "Arrived on …"
      on its screen, after clpsi's own question (SKIPPED where the bridge's
      view of the tree under test does not ask the client to carry)

Usage:
  two_networks_test.py [--keep]

Environment:
  CLPSI        the clpsi binary (vault.wasm beside it)                      [must be given]
  PAIR_BUILD   a build tree: rust/release/psibase, the Rust node, the packages (with Merkle,
               Relay, Bridge) and the relay's carrier program, which the boot uses once to
               register each network on the other (it is not left running)   [must be given]
  PAIR_WORK    where the two networks' files go; new or empty               [<PAIR_BUILD>/demo/clpsi-two]
  PORT_OPEN, PORT_CLOSED                                                    [8871, 8873]
  PSIBASE_CA   the directory of the certificate authority that signs
               open.localhost and closed.localhost (ca.pem, ca.key)         [must be given]
  PAIR_RUNNING=1  the pair of PAIR_WORK runs already (a run with --keep left it): it is not booted

--keep leaves the two nodes running (their PIDs are in PAIR_WORK/a/psinode.pid and b/).
Otherwise the two nodes this run booted are stopped, each by its PID.
"""
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import wallet_test as wt  # noqa: E402  (the vault's unlock for a scratch home, and its end by its own pid)
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..'))


def given(name, what):
    value = os.environ.get(name)
    if not value:
        sys.exit('%s is not set: %s (see the head of %s)' % (name, what, __file__))
    return value


CLPSI = given('CLPSI', 'the clpsi binary to test')
BUILD = os.path.realpath(given('PAIR_BUILD', 'a build tree with the node, the psibase tool and the packages'))
WORK = os.environ.get('PAIR_WORK', BUILD + '/demo/clpsi-two')
PORT = {'open': os.environ.get('PORT_OPEN', '8871'), 'closed': os.environ.get('PORT_CLOSED', '8873')}
CA_DIR = given('PSIBASE_CA', 'the directory of the certificate authority the two networks are booted with')
CA = CA_DIR + '/ca.pem'
DIR = {'open': WORK + '/a', 'closed': WORK + '/b'}
HOST = {'open': 'open.localhost', 'closed': 'closed.localhost'}
ADDRESS = {name: HOST[name] + ':' + PORT[name] for name in HOST}
API = {name: 'https://' + ADDRESS[name] for name in HOST}
PSIBASE = BUILD + '/rust/release/psibase'
LIVE = REPO + '/packages/user/Bridge/live'
FUEL = REPO + '/packages/user/Relay/live/fuel.sh'
PASSPHRASE = 'not a secret: a test'

checks = 0
skipped = 0


def check(condition, what, shown=''):
    global checks
    if not condition:
        raise AssertionError(what + ('\n--- the terminal showed ---\n' + shown if shown else ''))
    checks += 1
    print('  ok  ' + what, flush=True)


# (Nothing is signed: the pair is booted without an account key, so the
# producer's account is on auth-any, and it is the producers' accounts that
# prove the producers' authority. A block key signs blocks and nothing else.)
def psibase(network, *args, stdin=None):
    command = [PSIBASE, *args, '-a', 'http://%s/' % HOST[network], '--proxy', 'unix:%s/socket' % DIR[network]]
    result = subprocess.run(command, input=stdin, capture_output=True, text=True, cwd=BUILD)
    if result.returncode != 0:
        raise AssertionError('psibase %s on %s: %s' % (' '.join(args), network, (result.stderr or result.stdout).strip()[-800:]))
    return result.stdout


def boot():
    if os.path.exists(WORK) and os.listdir(WORK):
        sys.exit('%s exists and is not empty: name a new PAIR_WORK, or PAIR_RUNNING=1 for a pair that runs' % WORK)
    print('booting open and closed (a few minutes); the log is %s/boot.log' % WORK, flush=True)
    env = dict(os.environ, PORT_OPEN=PORT['open'], PORT_CLOSED=PORT['closed'], PSIBASE_CA=CA_DIR)
    env.pop('CARRIER', None)
    result = subprocess.run([LIVE + '/open-closed.sh', BUILD, WORK], env=env, capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit('the pair did not boot:\n' + (result.stdout + result.stderr)[-2000:])


def stop():
    for name in DIR:
        try:
            pid = int(open(DIR[name] + '/psinode.pid').read().strip())
            os.kill(pid, signal.SIGTERM)
            print('stopped the node of %s (pid %d)' % (name, pid))
        except (OSError, ValueError) as error:
            print('the node of %s was not stopped: %s' % (name, error))


class Home:
    """One clpsi home: the person's terminal."""

    def __init__(self):
        self.dir = tempfile.mkdtemp(prefix='clpsi-two-')
        self.env = dict(os.environ, CLPSI_HOME=self.dir + '/home', CLPSI_PASSPHRASE=PASSPHRASE, CLPSI_PRIVATE='1', CLPSI_NO_BROWSER='1')
        self.env.pop('CLPSI_LOG', None)
        self.env['CLPSI_LOG'] = self.dir + '/clpsi.log'
        # (The home's vault is locked until its password is given: unlocked here, for a scratch home only.)
        os.makedirs(self.env['CLPSI_HOME'], exist_ok=True)
        wt.unlock_vault(self.env)

    def run(self, *args, stdin='', timeout=240):
        """One clpsi command: (exit code, everything it showed, in order)."""
        result = subprocess.run([CLPSI, *args], env=self.env, input=stdin, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=timeout)
        return result.returncode, result.stdout

    def ok(self, *args, stdin=''):
        code, shown = self.run(*args, stdin=stdin)
        if code != 0:
            raise AssertionError('clpsi %s: %s' % (' '.join(args), shown.strip()[-1500:]))
        return shown

    def stop(self):
        wt.stop_vault(self.env)
        shutil.rmtree(self.dir, ignore_errors=True)


def account(network, name, public_pem_path):
    psibase(network, 'create', '-k', public_pem_path, name)
    subprocess.run([FUEL, BUILD, DIR[network], HOST[network], name], check=True, capture_output=True)


def lines_of(shown):
    return [line.rstrip() for line in shown.strip().splitlines() if line.strip()]


def main():
    keep = '--keep' in sys.argv
    booted = False
    if os.environ.get('PAIR_RUNNING') != '1':
        boot()
        booted = True
    home = Home()
    try:
        run(home)
        print('%d checks passed' % checks + (', %d skipped' % skipped if skipped else ''))
    finally:
        if keep:
            # (With --keep the home stays too, with clpsi's own log: for looking into a failure.)
            wt.stop_vault(home.env)
            print('the home of this run: ' + home.dir)
        else:
            home.stop()
        if booted and not keep:
            stop()


def run(home):
    global skipped
    here, there = ADDRESS['open'], ADDRESS['closed']
    suffix = '%d' % (int(time.time()) % 100000)
    # (New names for each run on a pair that was kept.)
    alice, bob = 'alice' + suffix, 'bob' + suffix
    cacert = ['--cacert', CA]

    # ---- the accounts: alice on open; alice (another key) and bob on closed ----
    public = home.ok('key', 'generate', alice)
    open(home.dir + '/open.pub', 'w').write(public.strip() + '\n')
    account('open', alice, home.dir + '/open.pub')
    # Her key on closed is a FILE she has, as the guide's two commands take it.
    subprocess.run(['openssl', 'genpkey', '-algorithm', 'EC', '-pkeyopt', 'ec_paramgen_curve:P-256', '-out', home.dir + '/closed.pem'], check=True, capture_output=True)
    subprocess.run(['openssl', 'pkey', '-in', home.dir + '/closed.pem', '-pubout', '-out', home.dir + '/closed.pub'], check=True, capture_output=True)
    account('closed', alice, home.dir + '/closed.pub')
    # bob is somebody else's: an account with a key this terminal does not hold.
    subprocess.run(['openssl', 'genpkey', '-algorithm', 'EC', '-pkeyopt', 'ec_paramgen_curve:P-256', '-out', home.dir + '/bob.pem'], check=True, capture_output=True)
    subprocess.run(['openssl', 'pkey', '-in', home.dir + '/bob.pem', '-pubout', '-out', home.dir + '/bob.pub'], check=True, capture_output=True)
    psibase('closed', 'create', '-k', home.dir + '/bob.pub', bob)
    # Something to send: the network's own token, PSI, as a new account is welcomed with.
    token = int(open(DIR['open'] + '/psi-token').read().strip())
    psibase('open', 'push', '-', stdin=json.dumps([{'sender': 'prod', 'service': 'tokens', 'method': 'transfer', 'data': {
        'token_id': token, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': ''}, 'to': {'trustee': alice, 'beneficiary': alice, 'kind': 0, 'tag': ''},
        'amount': {'value': 1000000}, 'memo': 'for the test', 'data': '', 'flags': 0, 'terms': 0}}]))

    print('N1  one home, two networks')
    shown = home.ok('-a', API['open'], *cacert, 'login', alice)
    check('signed in as ' + alice in shown, 'alice signs in on open: the home\'s own network', shown)
    claim_welcome(home, alice)
    check(lines_of(home.ok('whoami')) == ['%s on %s' % (alice, API['open'])], 'whoami: one network')

    print('N2  nobody signed in on the other network')
    to_bob = '%s@%s' % (bob, there)
    code, shown = home.run('send', '1', 'PSI', 'to', to_bob, '--yes')
    said = lines_of(shown)
    check(said[0] == 'From %s on %s to %s on %s: 1 PSI' % (alice, here, bob, there), 'the first line says where from, where to and what', shown)
    check(any(re.fullmatch(r'You have not sent to %s from here before\. To %s, which calls itself "closed[a-z-]*"\.' % (re.escape(there), re.escape(there)), line) for line in said),
          'a network not sent to before is named: its address and the name it has confirmed', shown)
    check('Sent 1 PSI to %s.' % to_bob in said, 'it is sent', shown)
    check('You are not signed in on %s in this terminal, so it waits there.' % there in said, 'and clpsi says plainly that nobody is signed in there', shown)
    at = said.index('It arrives when somebody with an account on %s opens:' % there)
    check(said[at + 1].strip().startswith('https://bridge.%s/receive?from=' % there) and '&n=' in said[at + 1] and '&body=' in said[at + 1],
          'with the link somebody with an account there opens', shown)
    check('clpsi login <account> --network %s --key <key name>' % there in shown, 'and the two commands that sign in there', shown)
    check(code == 0 and 'Arrived' not in shown, 'nothing is tried there, and nothing is said to have arrived', shown)
    plain(shown)

    print('N1  (again) the two commands of the guide')
    shown = home.ok('key', 'import', home.dir + '/closed.pem', '--name', 'alice-closed')
    check('BEGIN PUBLIC KEY' in shown, 'clpsi key import: her key for closed is in the vault', shown)
    shown = home.ok('login', alice, '--network', there, '--key', 'alice-closed')
    check(shown.strip() == 'signed in as %s on %s. What you send to somebody there now arrives by itself.' % (alice, there), 'clpsi login --network: signed in there too', shown)
    check(lines_of(home.ok('whoami')) == ['%s on %s' % (alice, API['open']), '%s on %s' % (alice, API['closed'])], 'whoami lists both, the home\'s own first')
    session = json.load(open(home.dir + '/home/session.json'))
    check(session['api'] == API['open'] and session['user'] == alice and session['key'] == alice, 'the home\'s own session is untouched')
    side = home.dir + '/home/networks/%s.json' % there.replace(':', '_')
    check(os.stat(side).st_mode & 0o777 == 0o600 and json.load(open(side))['key'] == 'alice-closed', 'the session beside it is a file only its owner reads, and names its own key')

    code, shown = home.run('login', bob, '--network', there)
    check(code != 0 and 'this terminal holds no key named `%s`' % bob in shown and 'passkey' in shown and 'clpsi key import <your key file> --name %s' % bob in shown
          and 'clpsi login %s --network %s --key %s' % (bob, there, bob) in shown, 'an account this terminal holds no key for: said plainly, with the two commands', shown)
    code, shown = home.run('login', bob, '--network', there, '--key', 'alice-closed')
    check(code != 0 and '%s does not take the key `alice-closed` for %s' % (there, bob) in shown, 'a key that is not the account\'s: said plainly', shown)

    print('N3  signed in on both: it arrives by itself')
    # (A second network is asked about once more here only because N2's yes was `--yes`: that is a yes too.)
    code, shown = home.run('send', '10', 'PSI', 'to', to_bob, stdin='y\ny\n')
    said = lines_of(shown)
    check(said[0] == 'From %s on %s to %s on %s: 10 PSI' % (alice, here, bob, there), 'the first line says where from, where to and what', shown)
    check('Your account %s on %s completes the delivery.' % (alice, there) in said, 'it says whose account finishes it there', shown)
    check(shown.count('Send? [y/N]') == 1, 'it asks once', shown)
    check('Your wallet asks: ' in shown and shown.count('Approve? [y/N]') == 1, 'the wallet\'s own question is shown in the wallet\'s words, and answered at the terminal', shown)
    check('Sent 10 PSI to %s.' % to_bob in said, 'it is sent', shown)
    check(said[-1] == 'Arrived on %s.' % there and code == 0, 'and it ends: Arrived on %s.' % there, shown)
    check('You have not sent to' not in shown, 'a network sent to before is not introduced again', shown)
    plain(shown)

    print('N4  --yes asks nothing; --details says more')
    code, shown = home.run('send', '2', 'PSI', to_bob, '--yes', '--details')
    said = lines_of(shown)
    check(said[0].startswith('From %s on %s to %s on %s: 2 PSI' % (alice, here, bob, there)) and 'Send?' not in shown, 'with --yes the first line is still said, and nothing is asked', shown)
    check('Arrived on %s.' % there in said and code == 0, 'it arrives (written without "to")', shown)
    check(any(line.startswith('details: transaction ') for line in said) and any(line.startswith('details: transfer ') for line in said), '--details adds the transaction and the transfer', shown)
    code, shown = home.run('send', '1', 'PSI', 'to', to_bob, stdin='n\n')
    check(code != 0 and lines_of(shown)[-1].endswith('Nothing was sent.') and 'Sent 1 PSI' not in shown, 'a no sends nothing', shown)

    print('N5  what is refused, in words')
    code, shown = home.run('send', '1', 'PSI', 'to', to_bob, '--from', '%s@%s' % (bob, there), '--yes')
    check(code != 0 and 'this terminal is signed in on %s as %s, not as %s' % (there, alice, bob) in shown and 'clpsi login %s --network %s' % (bob, there) in shown,
          '--from an account this terminal is not signed in as: refused, with what to run', shown)
    code, shown = home.run('send', '1', 'PSI', 'to', to_bob, '--from', '%s@third.example' % alice, '--yes')
    check(code != 0 and 'this terminal is not signed in on third.example' in shown and 'clpsi login <account> --network third.example' in shown,
          '--from a network this terminal is not signed in on: refused, with what to run', shown)
    code, shown = home.run('send', '1', 'PSI', 'to', '%s@%s' % (bob, here), '--yes')
    check(code != 0 and 'is on the network you send from' in shown and 'clpsi tokens' in shown, 'the same network: an ordinary transfer, and the wallet is named', shown)
    code, shown = home.run('send', '1', 'PSI', 'to', bob, '--yes')
    check(code != 0 and 'name@network' in shown, 'a receiver without a network: how it is written', shown)
    code, shown = home.run('send', '1', 'PSI', 'to', '%s@nowhere.localhost:1' % bob, '--yes')
    check(code != 0 and 'nowhere.localhost:1 could not be found from %s' % here in shown and 'Sent' not in shown, 'an address that is no network: nothing is sent', shown)
    # From the other network: its own session is the source. (Nothing of PSI is hers there: the refusal is the wallet's or the bridge's, after the first line.)
    code, shown = home.run('send', '1', 'PSI', 'to', '%s@%s' % (alice, here), '--from', '%s@%s' % (alice, there), '--yes')
    check(lines_of(shown)[0] == 'From %s on %s to %s on %s: 1 PSI' % (alice, there, alice, here), '--from the session beside: the source is the other network', shown)

    print('N7  the bridge\'s full-screen view')
    view(home, alice, bob, here, there)

    print('N6  clpsi logout --network')
    shown = home.ok('logout', '--network', there)
    check(shown.strip() == 'signed out of %s (was %s)' % (there, alice), 'signed out there', shown)
    check(lines_of(home.ok('whoami')) == ['%s on %s' % (alice, API['open'])] and not os.path.exists(side), 'the home\'s own session stays')
    code, shown = home.run('send', '1', 'PSI', 'to', to_bob, '--yes')
    check(code == 0 and 'You are not signed in on %s in this terminal, so it waits there.' % there in shown and 'Arrived' not in shown, 'and a send waits there again, said plainly', shown)


def plain(shown):
    """No word of how it is done reaches the person."""
    low = shown.lower()
    for word in ('proof', 'provider', 'channel', 'outside host', 'evidence', 'relay', 'chain'):
        check(word not in low.replace('blockchain', ''), 'no "%s" in what the person reads' % word, shown)


def claim_welcome(home, name):
    """The account accepts PSI and claims what the treasury sent it, through its wallet (as wallet_test.py claims a welcome)."""
    page = {'page': {'first': 20}}
    mine = []
    for _ in range(60):
        waiting = json.loads(home.ok('call', 'tokens', 'waiting', json.dumps(page)).strip().splitlines()[-1])
        mine = [e['node'] for e in waiting['edges'] if e['node']['incoming'] and e['node']['creditor'] == 'prod']
        if mine:
            break
        time.sleep(0.5)
    check(len(mine) == 1, '%s: 100 PSI from the treasury wait for her' % name)
    home.ok('call', 'tokens', 'accept', json.dumps({'token': mine[0]['token_id'], 'creditor': 'prod', 'tag': mine[0]['tag'], 'memo': ''}), '--yes')
    home.ok('call', 'tokens', 'set_token_state', json.dumps({'token': mine[0]['token_id'], 'state': 'accept'}), '--yes')


def view(home, alice, bob, here, there):
    """`clpsi open bridge --headless`: the send form, typed; clpsi's own question; "Arrived on …" on the screen."""
    global skipped
    source = REPO + '/packages/user/Bridge/cli-view/src/lib.rs'
    if not (os.path.exists(source) and '"carry"' in open(source).read()):
        skipped += 3
        print('  NOTE: 3 checks SKIPPED: the bridge\'s view of this tree does not ask the client to carry (it is on the bridge\'s branch). To run them: this test on a tree that has it.')
        return
    # A network not said yes to from the VIEW's side: forget the yes of the sends above, so that clpsi's own question is seen.
    os.remove(home.dir + '/home/networks/sent-to.json')
    to = '%s@%s' % (bob, there)
    keys = ' '.join(['until:send', 's', 'until:Enter_send', 'text:PSI', 'Tab', 'text:3', 'Tab', 'text:' + to, 'Enter', 'until:a_approve_once', 'a', 'until:Finish_what_you_send', 'dump', 'Enter', 'until:Arrived_on_' + there, 'dump'])
    code, shown = home.run('open', 'bridge', '--headless', '--size', '120x40', '--keys', keys, timeout=300)
    check('Finish what you send to %s, which calls itself "closed' % there in shown and 'as your account %s there?' % alice in shown,
          'the view\'s send: clpsi itself asks, once, naming the address and the confirmed name', shown[-6000:])
    check('Arrived on %s.' % there in shown, 'and the view shows: Arrived on %s.' % there, shown[-6000:])
    code, shown = home.run('open', 'bridge', '--headless', '--size', '120x40', '--keys',
                           ' '.join(['until:send', 's', 'until:Enter_send', 'text:PSI', 'Tab', 'text:1', 'Tab', 'text:' + to, 'Enter', 'until:a_approve_once', 'a', 'until:Arrived_on_' + there, 'dump']), timeout=300)
    check('Arrived on %s.' % there in shown and 'Finish what you send' not in shown, 'a second send from the view arrives with no question', shown[-6000:])


if __name__ == '__main__':
    main()

#!/usr/bin/env python3
# THIS SCRIPT IS HEAD'S (the line that carries every app). ON THIS LINE, THE
# BASE, IT CANNOT RUN. ONE THING BELOW WAS TURNED FOR THIS LINE, BY READING,
# NOT RUN: the script names no billing account, and sets no variable of
# psicl's that names one (psicl has none any more). Wherever it wrote the
# account's name it takes the chain's answer (`bills`, below `push`): one
# read of transact's query service, once a run. NOTHING OF THAT IS CLAIMED
# AS RUN, and nothing else is turned by reading. WHY it cannot run, by
# reading (it was not run here), three things this tree does not carry:
#  1. www's two modules. It refuses to start without them, and
#     rust/psicl/dev-build.sh cannot make them here (no www crates).
#  2. MONEY. An account it makes with `create` is funded by
#     `genesis.release` (`welcome`) and claims that from `genesis`; the
#     boot script it calls (tools/page-load/boot-chain.sh) pushes to
#     `genesis` too. No package of this tree makes `genesis`.
#  3. THE HOME SCREEN AS www's VIEW, in more phases than give `--dev www=`.
#     C6 gives none and waits for the Invite card (`until:Invite`), for the
#     bar `www`, and for the view's words before it presses `s`
#     (`until:another_account s`); C18 waits for the view's "block #" on
#     the signed-out page. This line has no www and no Invite.
# WHAT WAITS for the day it is turned: the home screen of this line is
# psicl's own list, whose bar names the key `s` in as many words as it has
# room for. At this script's own width (headless, 100 columns, no way back
# named in the corner) the bar reads "s another account" with somebody
# signed in, whether or not the vault has an account to switch to; at 80
# columns it reads "s account". And psicl's way-back corner names an app as
# the list does, by the name a person reads, where this script waits for
# the wallet's account's name (`F1 back to tokens`). So do psicl's notices
# about an app, where this script waits for that account's name too
# (`tokens was updated on the network`).
# AND, SINCE THE SCRIPT NAMES NO BILLING ACCOUNT (turned by reading, not
# run), two more things wait for a run:
#  - C11's "dry" loop ("With nobody keeping fuel up ... dry runs dry") and
#    its one check. It had a psicl that asks nobody for fuel, by a
#    variable of psicl's that named who bills, set empty. psicl has no
#    such variable and nothing does that now: as written, the billing
#    app's plugin is asked there and refills, and the check does not hold.
#    The loop stands as it was, less the line that set the variable. How
#    that part is walked, or that it leaves and what the figures of the
#    checks after it then are, is settled with a run and not by reading.
#  - The fuel phases (C15, C17, the last part of C16, C11) drive the
#    billing app's OWN plugin and view by the names the app that billed
#    had when they were written: its calls `fuel`, `auto_fill`,
#    `set_auto_fill` and `fill`, its card and page "Resources", its action
#    `refresh_res`, the kind 31 its fuel is held under, and its modules,
#    given with `--dev <account>=$PSICL_APPS/<account>`. Only the
#    account's name is the chain's answer now; the rest is as it was, and
#    rust/psicl/dev-build.sh lays out no such modules.
"""psicl against a real node, with nobody at the keyboard.

Boots a chain from a built tree's runtime pieces, makes and funds two
accounts whose keys are in psicl's vault, and checks, through `psicl call`,
`psicl session` and the headless terminal:

  M1  the runtime: request/reply, plugin to plugin through the broker, who
      is asking, a persistent table across starts of the program
  M2  the tokens client plugin's reads, live: a balance changes after a
      transfer made with the `psibase` tool, told by an event, not polled
  M3  its commands, each one transaction
  M4  the terminal wallet: screens, a live balance, psicl's own question
      (the vault's passphrase, once per run) in its reserved colour
  C2  one transaction across plugins, and when the user is asked: never for
      their own view on its own service, always for what crosses apps
  V   the vault: vault.wasm in a process of its own; no module reaches it;
      a key stays unlocked for the psicl that come after; when the process
      is killed the passphrase is asked for again
  C3b one app asks another for the user's data, with permission: the wallet
      asks Profiles for a display name; the client brings PROFILES' OWN
      VIEW to the front, which explains the request and takes the answer;
      the permission is kept, shown and revoked; and the same without a
      view to present (the request stays on record, the caller asks again)
  C4  the wallet complete: a token created with its issuer's name of it,
      minted, sent, taken back; its icon (stored in the Files app); a token accepted
      and the issuer's say over its holders; standing permissions
      for another app (the echo plugin as a "shop") and its read of the
      balances, each asked of the wallet and DECIDED IN THE WALLET'S OWN
      VIEW (presented in a terminal; on record and decided in another run
      where no view can be presented): allowed, declined, left undecided,
      taken back
  C5  the terminal wallet: the Waiting screen's keys, the Issuer and
      Permissions screens, a token made by its form, an icon from a file
  C6  psicl as a shell: the home screen, apps live in the background, a
      notice on the frame, `psicl apps`, switching account
  C7  a query the node refuses: said, reads fail, the next one held for the
      person's next moment in the app
  C8  a running module that changed is started again
  C9  the landing page is an app (www): signed out, the network and its
      head ticking; signing in on the client's own screen (a key in the
      vault and its passphrase; a key file that is not the account's is
      refused in words); signed in, the apps as cards, the wallet's card
      live; Enter opens an app, F1 comes back; signing out

Usage:
  wallet_test.py [--keep] [--tcp]

Environment (defaults in brackets):
  PSICL        the psicl binary (dev-build.sh says where it is)        [none: must be given]
  PSICL_NODE   psinode, rust/release/psibase, share/psibase/packages   [none: must be given]
  PSICL_DEV    a directory with client/client-plugin.wasm and cli/cli.wasm of tokens   [$TMPDIR/psicl-dev/tokens]
  PSICL_ECHO   a directory with the echo test plugin's client/client-plugin.wasm        [$TMPDIR/psicl-dev/echo]
  PSICL_APPS   a directory with nft/, sites/, profiles/, shop/ (each a client/client-plugin.wasm; shop/ also the echo view)   [$TMPDIR/psicl-dev]
  PSICL_PORT   [8693]      PSICL_CHAIN  [$TMPDIR/psicl-test-chain]   (TMPDIR: /tmp where it is not set)
  PSICL_HOST   the chain's host name; with another than the default, set PSIBASE_HOST (and
               PSIBASE_CA) to match for the boot script                 [psibase.localhost]
  PSICL_OLD          a psicl built before hit regions existed            [none]
  PSICL_OLD_MODULES  a directory with tokens/cli/cli.wasm built then   [none]

Nothing under a home directory is used unless it is named: without
PSICL_OLD / PSICL_OLD_MODULES the two checks of C14 that an older client
and an older view still work are SKIPPED, a NOTE line says so, and the
last line counts them ("N checks passed, M skipped").

--keep leaves the node running when the script ends.
--from <phase> (c3b, c5 or c6) runs from that phase on the chain and the vaults
a run with --keep left: for working on one phase without the others.
--tcp also checks the node over TLS on TCP with a bearer token, not only
over the unix socket. The certificate authority that signed the node's
certificate is the one the boot script was given: PSIBASE_CA, its
directory (ca.pem in it). It has no default: without it --tcp is refused
before anything is booted.
"""
import http.client
import json
import os
import re
import select
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time

HOME = os.path.expanduser('~')
HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, '..', '..', '..'))


def given(name, what):
    """A path with no default: nothing in anybody's home directory is used unless it is named."""
    value = os.environ.get(name)
    if not value:
        sys.exit('%s is not set: %s (see the head of rust/psicl/tests/wallet_test.py)' % (name, what))
    return value


PSICL = given('PSICL', 'the psicl binary to test')
NODE = given('PSICL_NODE', 'a directory with psinode, rust/release/psibase and share/psibase/packages')
# (Every default is under the temporary directory of whoever runs this: TMPDIR, or /tmp.)
TMP = tempfile.gettempdir()
DEV = os.environ.get('PSICL_DEV', TMP + '/psicl-dev/tokens')
ECHO = os.environ.get('PSICL_ECHO', TMP + '/psicl-dev/echo')
APPS = os.environ.get('PSICL_APPS', TMP + '/psicl-dev')
PORT = os.environ.get('PSICL_PORT', '8693')
CHAIN = os.environ.get('PSICL_CHAIN', TMP + '/psicl-test-chain')
# What a run finds in its way (a chain, a home, an opener of the run before) is never deleted: it is moved
# here, beside the chain, where it can be looked at.
TRASH = CHAIN + '-trash'
PSIBASE = NODE + '/rust/release/psibase'
# The chain's host name: another name (with PSIBASE_HOST and PSIBASE_CA set to match, for
# the boot script) where a node of somebody else's already runs as psibase.localhost.
HOSTNAME = os.environ.get('PSICL_HOST', 'psibase.localhost')
API = ['-a', 'http://' + HOSTNAME + '/', '--proxy', 'unix:' + CHAIN + '/socket']
# --tcp: the certificate authority of the node's certificate, by the name the boot script takes it by. No
# default: a test never reaches for a certificate authority in the home of whoever runs it.
TCP_CA = os.environ.get('PSIBASE_CA', '') + '/ca.pem'
if '--tcp' in sys.argv and not os.path.isfile(TCP_CA):
    sys.exit('--tcp needs PSIBASE_CA, the directory of the certificate authority the chain is booted with '
             '(ca.pem in it): ' + ('it is not set' if not os.environ.get('PSIBASE_CA') else 'there is no ' + TCP_CA))
PASSPHRASE = 'not a secret: a test'
# The password of each test home's vault. It is given to `psicl vault unlock` on standard input: psicl reads
# it from no variable and no file.
VAULT_PASSWORD = 'not a secret: a test vault'


def scratch_home(home):
    """THE TEST-HOME GUARD: a driver starts a vault process only for a home that is a scratch one. Refused
    (AssertionError, and nothing is started): no home said; the home of whoever runs the test (`~/.psicl`) or
    anything in it; a home that is not under a temporary directory. Compared by real path, so a link to the
    real home is the real home."""
    if not home:
        raise AssertionError('no PSICL_HOME is said: a driver never starts a vault for the home of whoever runs it')
    real = os.path.realpath(home)
    own = os.path.realpath(os.path.join(os.path.expanduser('~'), '.psicl'))
    if real == own or real.startswith(own + os.sep):
        raise AssertionError('%s is the real psicl home (%s): a driver never starts a vault there' % (home, own))
    roots = {os.path.realpath(root) for root in ('/tmp', '/private/tmp', '/var/tmp', tempfile.gettempdir())}
    if not any(real.startswith(root + os.sep) for root in roots):
        raise AssertionError('%s is not a scratch home (under none of %s): a driver starts no vault for it' % (home, ', '.join(sorted(roots))))
    return real


def vault_pid(env):
    """The pid the vault process of the home wrote for itself (`<home>/vault.pid`), if that process is a
    `psicl vault serve` that still runs; else None. Never a pid found by name."""
    try:
        pid = int(open(os.path.join(scratch_home(env.get('PSICL_HOME')), 'vault.pid')).read().strip())
    except (OSError, ValueError):
        return None
    said = subprocess.run(['ps', '-p', str(pid), '-o', 'command='], capture_output=True, text=True).stdout
    return pid if 'vault serve' in said else None


def stop_vault(env, wait=5.0):
    """Ends the vault process of the home `env` names: asked to stop; if its own pid (above) still runs after
    `wait` seconds, that pid is ended. True where no vault process of the home is left."""
    pid = vault_pid(env)
    try:
        subprocess.run([PSICL, 'vault', 'stop'], env=env, capture_output=True, timeout=20)
    except subprocess.TimeoutExpired:
        pass
    if pid is None:
        return vault_pid(env) is None
    end = time.time() + wait
    while time.time() < end and vault_pid(env) == pid:
        time.sleep(0.1)
    if vault_pid(env) == pid:
        try:
            os.kill(pid, 15)
        except OSError:
            pass
        time.sleep(0.5)
    return vault_pid(env) is None


# Every home a vault was unlocked for in this run (by its real path), with the environment that names it: a
# user whose home is changed afterwards (a second home for one name) leaves the first one's vault here.
UNLOCKED = {}


def stop_vaults():
    """The cleanup of a run, on every way out: the vault process of every home this run unlocked a vault for,
    and of every home a user of this run has now."""
    envs = dict(UNLOCKED)
    for user in USERS:
        envs.setdefault(os.path.realpath(user.env.get('PSICL_HOME', '')), user.env)
    left = [home for home, env in envs.items() if not stop_vault(env)]
    if left:
        print('NOT STOPPED: the vault process of %s' % ', '.join(left))


def unlock_vault(env):
    """The vault of the home `env` names, unlocked with the test's password (a home's first unlock sets it),
    and not locking itself while a long run leaves it alone. ONLY FOR A SCRATCH HOME (`scratch_home`)."""
    UNLOCKED[scratch_home(env.get('PSICL_HOME'))] = dict(env)
    result = subprocess.run([PSICL, 'vault', 'unlock', '--password-stdin'], input=VAULT_PASSWORD + '\n', env=env,
                            capture_output=True, text=True, timeout=120)
    if result.returncode != 0:
        raise AssertionError('psicl vault unlock: ' + result.stderr.strip())
    subprocess.run([PSICL, 'vault', 'idle', '86400'], env=env, capture_output=True, text=True, timeout=60)


def lock_keys(env):
    """Every key of the home locked, as the tests always did it: the vault process is ended. The next one
    starts with its own lock on, which is not what those tests are about: it is unlocked again, so that what
    is left locked is the keys (each under its passphrase)."""
    if not stop_vault(env):
        raise AssertionError('the vault process of %s did not end' % env.get('PSICL_HOME'))
    unlock_vault(env)

checks = 0
skipped = 0


def check(condition, what):
    global checks
    if not condition:
        raise AssertionError(what)
    checks += 1
    print('  ok  ' + what)


def skip(count, what, how):
    """Checks that were not run: said in one line, and counted on the last one."""
    global skipped
    skipped += count
    print('  NOTE: %d check%s SKIPPED: %s. To run %s: %s' % (count, '' if count == 1 else 's', what, 'it' if count == 1 else 'them', how))


def counted():
    return '%d checks passed' % checks + (', %d skipped' % skipped if skipped else '')


def psibase(*args, stdin=None):
    result = subprocess.run([PSIBASE, *args, *API], input=stdin, capture_output=True, text=True)
    if result.returncode != 0:
        raise AssertionError('psibase %s: %s' % (' '.join(args), result.stderr.strip()[-600:]))
    return result.stdout


def push(actions):
    psibase('push', '-', stdin=json.dumps(actions))


_BILLS = []


def bills():
    """The account the chain names as billing: ASKED OF THE CHAIN, once a run, by a read of transact's query
    service over the node's socket (`query { billingService }`: the answer psicl's own read takes). This script
    names no billing account. What comes here needs one: where the chain names none, or does not say, the run ends
    saying so. TURNED BY READING, NOT RUN (the head of this file)."""
    if not _BILLS:
        link = http.client.HTTPConnection('localhost', timeout=30)
        link.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        link.sock.settimeout(30)
        link.sock.connect(CHAIN + '/socket')
        try:
            link.request('POST', '/graphql', body=b'query { billingService }',
                         headers={'Host': 'transact.' + HOSTNAME, 'Content-Type': 'application/graphql'})
            answer = link.getresponse().read()
        finally:
            link.close()
        try:
            said = json.loads(answer)
            named = None if said.get('errors') else said['data']['billingService']
        except (ValueError, KeyError, TypeError, AttributeError):
            named = None
        if not isinstance(named, str) or not named:
            raise AssertionError('the chain names no billing account, or did not say (transact answered %s): what '
                                 'this script does with fuel needs one' % answer.decode(errors='replace').strip()[:200])
        _BILLS.append(named)
    return _BILLS[0]


def bills_dev():
    """`--dev` for the billing app's modules: a folder of the account's name under $PSICL_APPS."""
    return ['--dev', '%s=%s/%s' % (bills(), APPS, bills())]


def boot():
    stop()
    if os.path.exists(CHAIN):
        # Never deleted: moved where it can be looked at.
        os.makedirs(TRASH, exist_ok=True)
        shutil.move(CHAIN, TRASH + '/psicl-chain-%d' % int(time.time()))
    print('booting a chain in %s on port %s' % (CHAIN, PORT))
    subprocess.run(['bash', REPO + '/tools/page-load/boot-chain.sh', NODE, PORT, CHAIN], check=True,
                   stdout=subprocess.DEVNULL)
    packages = ['--package-source', NODE + '/share/psibase/packages']
    psibase('install', *packages, '--local', '-y', 'XIndex', 'XEvents')
    psibase('install', *packages, '-y', 'Tokens')


def welcome(name):
    """Funds an account the command line made much as a sign-up's invite
    funds one (gofractally/psibase#2532): fuel, from the treasury, and
    100.0000 PSI that a producer releases from what genesis holds
    (`genesis.release`). They wait, held by genesis, until the account
    accepts PSI and claims them (`User.claim_welcome`)."""
    push([{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
           'data': {'token_id': 1, 'from': {'trustee': 'prod', 'beneficiary': 'prod', 'kind': 0, 'tag': '0'},
                    'to': {'trustee': bills(), 'beneficiary': name, 'kind': 31, 'tag': '0'},
                    'amount': {'value': 1000000}, 'memo': 'fuel', 'data': '', 'flags': 0, 'terms': 0}},
          {'sender': 'prod', 'service': 'genesis', 'method': 'release',
           'data': {'to': name, 'amount': {'value': 1000000}}}])


def stop():
    try:
        os.kill(int(open(CHAIN + '/psinode.pid').read()), 15)
        time.sleep(1)
    except (OSError, ValueError):
        pass


USERS = []


# THE NETWORK'S TOKEN IS CALLED WHAT THE WALLET'S PLUGIN CALLS IT (its
# `label`, shown as given): read once from the plugin, never written here,
# so that this test holds whatever the network names its token. In the
# test's own strings `PSI` stands for it: `n('Sent 1.0000 PSI to @bob')`.
_net_label = []


def net_label():
    """The label of the network's token (token 1), as the wallet's plugin gives it."""
    if not _net_label:
        label = USERS[0].call('tokens', 'token', {'id': 1})['label']
        if not label:
            raise AssertionError('the wallet\'s plugin gives the network\'s token no label')
        _net_label.append(label)
    return _net_label[0]


# THE WALLET'S LIST OF TOKENS IS THERE: the heading of its third figure,
# which the terminal view draws only once it holds a token's row
# (cli-view/src/draw.rs, `balances`). The label alone cannot be waited for:
# it is `psi`, and `psicl` is on every screen.
NET_LISTED = 'Held_by_you'


def n(text):
    """`text` with `PSI` (a word of its own) replaced by the network token's
    label; a key script's wait for the wallet's list, `until:PSI`, waits
    for the list's own heading (`NET_LISTED`)."""
    text = re.sub(r'until:PSI(?=\s|$)', 'until:' + NET_LISTED, text)
    return re.sub(r'(?<![A-Za-z])PSI(?![A-Za-z])', lambda _: net_label(), text)


def shows_net(text):
    """Whether `text` names the network's token: its label as a word of
    its own (`psi` is also inside `psicl` and `psibase`)."""
    return re.search(r'(?<![A-Za-z0-9.#-])%s(?![A-Za-z0-9.#-])' % re.escape(net_label()), text) is not None


# THE COMMAND'S OWN "applied in block N" LINE, as psicl says it on its error
# stream: bare, or with a colon and what it counts where the command sent
# several transactions. The line more that psicl says for an app whose
# plugin sent one of its own accord ("...: a transaction <app> sent of its
# own accord while this command ran") is not the command's: no match.
OWN_APPLIED = re.compile(r'psicl: applied in block (\d+)(?:: of the \d+ transactions this command sent, .*)?$')


def applied_block(stderr):
    """The block `psicl call` says THE COMMAND'S OWN transaction was applied
    in: the block the node's reply to the push named, which is the number
    before any colon of the command's own line. 0 if psicl said no such
    line (no transaction of the command's own was applied)."""
    said = [found.group(1) for found in map(OWN_APPLIED.match, stderr.splitlines()) if found]
    return int(said[-1]) if said else 0


class User:
    """An account whose key is in a vault of its own (a PSICL_HOME)."""

    def __init__(self, name, tcp=False):
        self.name = name
        # Beside the chain, so that `--from` finds the vaults of the run before.
        self.home = CHAIN + '-homes/' + name
        if '--from' not in sys.argv and os.path.exists(self.home):
            os.makedirs(TRASH, exist_ok=True)
            shutil.move(self.home, TRASH + '/psicl-home-%s-%d' % (name, int(time.time() * 1000)))
        os.makedirs(self.home, exist_ok=True)
        self.env = dict(os.environ, PSICL_HOME=self.home, PSICL_PASSPHRASE=PASSPHRASE,
                        PSICL_LOG=self.home + '/dev.log',
                        # What psicl keeps of a passphrase it made rests in a file of the
                        # test's home: NEVER in the Keychain of whoever runs the test.
                        PSICL_PASSPHRASE_STORE='file')
        USERS.append(self)
        unlock_vault(self.env)
        self.node = (['-a', 'https://' + HOSTNAME + ':' + PORT, '--ca', os.environ.get('PSIBASE_CA', '')]
                     if tcp else API)
        self.dev = ['--dev', 'tokens=' + DEV, '--dev', 'echo=' + ECHO, '--dev', 'echo2=' + ECHO,
                    # The plugins of the apps the wallet works with, and the
                    # echo plugin once more as another app: a shop.
                    '--dev', 'nft=' + APPS + '/nft',
                    '--dev', 'sites=' + APPS + '/sites', '--dev', 'profiles=' + APPS + '/profiles',
                    '--dev', 'shop=' + APPS + '/shop']

    def psicl(self, *args, ok=True):
        result = subprocess.run([PSICL, *self.node, *self.dev, *args], env=self.env, capture_output=True,
                                text=True, timeout=120)
        if ok and result.returncode != 0:
            raise AssertionError('psicl %s: %s' % (' '.join(args), result.stderr.strip()))
        return result.stdout if ok else result

    def export(self, *args, ok=True, password=VAULT_PASSWORD):
        """`psicl key export`, which asks the VAULT's password every time, unlocked or not: given here as the
        one line of standard input the command takes it from where nobody is at a terminal (`password` None:
        not given at all)."""
        given = [] if password is None else ['--password-stdin']
        result = subprocess.run([PSICL, *self.node, *self.dev, 'key', 'export', *args, *given], env=self.env,
                                input='' if password is None else password + '\n', capture_output=True, text=True, timeout=120)
        if ok and result.returncode != 0:
            raise AssertionError('psicl key export %s: %s' % (' '.join(args), result.stderr.strip()))
        return result.stdout if ok else result

    def lock_keys(self):
        lock_keys(self.env)

    def new_session(self):
        """Ends the user's broker process, if one runs, so that the next
        terminal starts one: new plugin instances, which know nothing of
        what the ones before kept only in memory. For a check that is
        about a plugin's FIRST moments, or about what does not outlive a
        session. (Without it a terminal within the grace of the one
        before attaches to the same plugins: that is the design.)"""
        subprocess.run([PSICL, *self.node, 'broker', 'stop'], env=self.env, capture_output=True)

    def call(self, service, method, args=None, yes=False, at_least=0):
        """`at_least`: read no earlier than that block (a block a call
        before said its transaction was applied in): psicl asks again
        until the node's answer is of that block."""
        out = self.psicl('call', service, method, json.dumps(args or {}), *(['--yes'] if yes else []),
                         *(['--at-least-block', str(at_least)] if at_least else []))
        return json.loads(out)

    def call_applied(self, service, method, args=None, yes=False, at_least=0):
        """A call that sends a transaction: its result, and the number of
        the block the transaction was applied in (psicl says it on its
        error stream, where the node named it: else 0), for `at_least`
        of a later call. `at_least`: the block this call's own
        transaction is to be tried at or after (another process's write
        it depends on): the NODE holds it until its head is there."""
        result = subprocess.run([PSICL, *self.node, *self.dev, 'call', service, method, json.dumps(args or {}), *(['--yes'] if yes else []),
                                 *(['--at-least-block', str(at_least)] if at_least else [])],
                                env=self.env, capture_output=True, text=True, timeout=120)
        if result.returncode != 0:
            raise AssertionError('psicl call %s %s: %s' % (service, method, result.stderr.strip()))
        return json.loads(result.stdout), applied_block(result.stderr)

    def create(self):
        """A key made in the vault, an account made with it, funded."""
        public = self.psicl('key', 'generate', self.name)
        check('BEGIN PUBLIC KEY' in public, '%s: a key is made in the vault' % self.name)
        path = self.home + '/%s.pub' % self.name
        open(path, 'w').write(public.strip() + '\n')
        psibase('create', '-k', path, self.name)
        welcome(self.name)
        out = self.psicl('login', self.name)
        check('signed in as ' + self.name in out, '%s signs in: the node gives a token' % self.name)
        self.claim_welcome()

    def claim_welcome(self):
        """THE ACCOUNT ACCEPTS PSI AND CLAIMS ITS WELCOME PAYMENT, through
        its own wallet (gofractally/psibase#2404): the sign-up accepts
        nothing for an account, so the 100.0000 PSI `genesis.release` sends
        wait, held by genesis, and the account's own balance is 0 until it
        does this. The wallet's `accept` sends the acceptance of the token
        and the claim in one transaction. It then lets PSI land from now
        on, which is what these phases were written against (the welcome
        used to set that for the account). NOT RUN since the change."""
        s = self.session()
        mine = []
        for _ in range(40):
            mine = [e['node'] for e in s.call('waiting', PAGE)['edges'] if e['node']['incoming'] and e['node']['creditor'] == 'genesis']
            if mine:
                break
            time.sleep(0.5)
        check(len(mine) == 1 and mine[0]['amount'] == '100.0000',
              '%s: the welcome payment waits, held by genesis: nothing was accepted for the account' % self.name)
        s.call('accept', {'token': mine[0]['token_id'], 'creditor': 'genesis', 'tag': mine[0]['tag'], 'memo': ''})
        until(s, '100.0000', '%s accepts PSI and claims it: 100.0000' % self.name)
        s.call('set_token_state', {'token': mine[0]['token_id'], 'state': 'accept'})
        s.close()

    def session(self, service='tokens', yes=False):
        return Session(self, service, yes)

    def headless(self, keys, size='100x30', yes=False, locked=False, app='tokens', typed=False):
        """`typed`: nothing answers the vault's question but the keys.
        `locked`: that, and the vault process is ended first, so that the
        key is locked."""
        env = self.env
        if locked:
            self.lock_keys()
        if locked or typed:
            self.env = {k: v for k, v in env.items() if k != 'PSICL_PASSPHRASE'}
        try:
            result = self.psicl('open', *([app] if app else []), '--headless', '--size', size, '--keys', keys,
                                *(['--yes'] if yes else []), ok=False)
        finally:
            self.env = env
        if result.returncode != 0:
            raise AssertionError('headless `%s`: %s\n%s' % (keys, result.stderr.strip(), result.stdout))
        return result.stdout


class Session:
    """`psicl session`: one live client plugin, driven by lines."""

    def __init__(self, user, service, yes):
        args = [PSICL, *user.node, *user.dev, 'session', service] + (['--yes'] if yes else [])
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


# Every psicl of this run has a broker of its own ($PSICL_PRIVATE): no broker process.
PRIVATE = bool(os.environ.get('PSICL_PRIVATE'))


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
    own = lambda who: {'trustee': who, 'beneficiary': who, 'kind': 0, 'tag': '0'}
    push([{'sender': 'prod', 'service': 'tokens', 'method': 'transfer',
           'data': {'token_id': 1, 'from': own('prod'), 'to': own(account), 'amount': {'value': units},
                    'memo': 'from the treasury', 'data': '', 'flags': 0, 'terms': 0}}])


def m1_runtime(alice):
    print('M1: the runtime')
    described = alice.psicl('describe', 'echo')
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
    first, second = int(first), int(second)
    check(second == first + 1, 'a persistent table outlives the program (%d, then %d)' % (first, second))
    tables = os.path.join(alice.home, who['chain'], 'alice', 'echo', 'tables')
    check(os.path.exists(tables) and oct(os.stat(tables).st_mode & 0o777) == '0o600', 'in a private file under the chain, the user and the service')
    failed = alice.psicl('call', 'echo', 'fail', '{"why":"because"}', ok=False)
    check(failed.returncode != 0 and 'because' in failed.stderr, 'a failure is the caller\'s failure')
    wrong = alice.psicl('call', 'echo', 'echo', '{"text":5}', ok=False)
    check(wrong.returncode != 0, 'arguments of the wrong type are refused before anything is sent')


def vault_process(alice):
    print('V: the vault, a process of its own running vault.wasm')
    status = alice.psicl('vault', 'status')
    check('the vault process runs (pid ' in status, 'the vault is a process of its own, started when a key was first needed')
    pid = int(status.split('pid ')[1].split(')')[0])
    mode = oct(os.stat(alice.home + '/vault.sock').st_mode & 0o777)
    check(mode == '0o600', 'its socket is the user\'s alone (%s)' % mode)
    stored = open(alice.home + '/keys/alice.key').read()
    check('pbkdf2-hmac-sha256/aes-256-gcm' in stored and 'PRIVATE KEY' not in stored, 'a key\'s file is as before: encrypted, exportable')
    # A KEY IN CLEAR, ONLY WITH THE VAULT'S PASSWORD, EVERY TIME: the vault here is unlocked, and that is not enough.
    for password, what in [(None, 'with no password given'), ('', 'with an empty one'), (PASSPHRASE, "with the key's passphrase for it"), ('not the password', 'with a wrong one')]:
        refused = alice.export('alice', ok=False, password=password)
        check(refused.returncode != 0 and 'PRIVATE KEY' not in refused.stdout + refused.stderr and "the vault's password" in refused.stderr,
              'key export %s, the vault unlocked: refused, and no key is written (%s)' % (what, refused.stderr.strip()[:90]))
    time.sleep(2)  # (three wrong tries are counted, and the next is taken a second later)
    check('BEGIN PRIVATE KEY' in alice.export('alice'), "and comes out with the vault's password, given for this export")
    said = alice.call('echo', 'poke_vault')
    check('only the broker talks to it' in said, 'a plugin that addresses the vault is refused by the broker: ' + said[:60])
    newer = json.dumps(alice.call('echo', 'ask_newer_host'))
    check('true' in newer and 'no such method: a_service_of_a_newer_host' in newer,
          'a plugin that asks a host service this client lacks is told so in the form it can tell (is_unknown_method): ' + newer[:90])

    # THE DRIVERS' OWN TWO RULES, checked where a vault runs: a vault is started only for a scratch home; and
    # a run's vault is ended by ITS OWN pid where it cannot be asked to stop (never by name).
    def refused(home):
        try:
            unlock_vault(dict(alice.env, PSICL_HOME=home))
        except AssertionError as error:
            return 'vault unlock' not in str(error)
        return False
    link = alice.home + '-link-out'
    if os.path.islink(link):
        os.unlink(link)
    os.symlink('/usr', link)
    own = os.path.join(os.path.expanduser('~'), '.psicl')
    outside = [own, own + '/', own + '/sub', '', os.path.expanduser('~/a-home-that-is-no-scratch-home'), link, link + '/x', '/tmp/../usr/x']
    kept = [home for home in outside if not refused(home)]
    os.unlink(link)
    check(not kept and scratch_home(alice.home) == os.path.realpath(alice.home),
          'the test-home guard: no vault is started for the real ~/.psicl, anything in it, no home, a home outside a temporary directory, or a link out of one%s'
          % (': STARTED FOR %s' % kept if kept else ''))
    running = vault_pid(alice.env)
    os.rename(alice.home + '/vault.sock', alice.home + '/vault.sock.away')
    ended = stop_vault(alice.env, wait=1.0)
    gone = 'vault serve' not in subprocess.run(['ps', '-p', str(running), '-o', 'command='], capture_output=True, text=True).stdout
    for stale in ('/vault.sock.away', '/vault.pid'):
        if os.path.exists(alice.home + stale):
            os.unlink(alice.home + stale)
    check(running == pid and ended and gone, 'a vault process that cannot be asked to stop (its socket is away) is ended by the pid it wrote itself (%s)' % running)
    unlock_vault(alice.env)
    pid = int(alice.psicl('vault', 'status').split('pid ')[1].split(')')[0])
    check(pid != running, 'and the next one is another process')

    send = n('until:PSI s text:bob Tab text:0.01 Tab Tab Enter ')
    # Locked: asked once; the process keeps the key unlocked for the next psicl.
    screen = alice.headless(send + 'until:Passphrase_of_your_key text:%s Enter until:Sent_0.01' % PASSPHRASE.replace(' ', '_'), locked=True)
    check(n('Sent 0.0100 PSI to @bob') in screen, 'unlocked with the passphrase, typed into psicl\'s own question')
    screen = alice.headless(send + 'until:Sent_0.01', typed=True)
    check(n('Sent 0.0100 PSI to @bob') in screen and 'Passphrase' not in screen,
          'another psicl after it signs without the passphrase: the vault process still holds the key unlocked')
    # The vault process dies: its keys are locked.
    os.kill(int(alice.psicl('vault', 'status').split('pid ')[1].split(')')[0]), 9)
    time.sleep(0.5)
    # (The next vault process starts with its lock on; that is unlocked, and the KEY stays locked.)
    unlock_vault(alice.env)
    env = alice.env
    alice.env = {k: v for k, v in env.items() if k != 'PSICL_PASSPHRASE'}
    try:
        refused = alice.psicl('call', 'tokens', 'send', json.dumps({'token': 1, 'to': 'bob', 'amount': '0.01', 'memo': '', 'require_ack': False}), ok=False)
    finally:
        alice.env = env
    check(refused.returncode != 0 and 'the key is locked' in refused.stderr,
          'the vault process killed: a clear failure where nobody can be asked (%s)' % refused.stderr.strip()[-50:])
    screen = alice.headless(send + 'until:Passphrase_of_your_key text:%s Enter until:Sent_0.01' % PASSPHRASE.replace(' ', '_'), typed=True)
    check(n('Sent 0.0100 PSI to @bob') in screen, 'and where somebody is there, the passphrase is asked for again by the new vault process')
    check(int(alice.psicl('vault', 'status').split('pid ')[1].split(')')[0]) != pid, 'which is another process')


def c2_transactions(alice):
    print('C2: one transaction across plugins; when the user is asked')
    # The echo plugin is two apps here, `echo` and `echo2`. Neither is a
    # service on the chain, so what is signed is refused there: the checks
    # are on what reached the signing, and on whether anybody was asked.
    def call(method, args, yes=False):
        return alice.psicl('call', 'echo', method, json.dumps(args), *(['--yes'] if yes else []), ok=False)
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
    described = alice.psicl('describe', 'tokens')
    for name in ['summary()', 'balances(page:', 'history(token:', 'balance_changed(', 'synced(block:']:
        check(name in described, 'describe tokens lists ' + name.rstrip('(:'))
    a = alice.session()
    summary = a.call('summary')
    check(summary['user'] == 'alice' and summary['status'] == 'live' and summary['block'] > 0,
          'summary: alice, live, as of block %d' % summary['block'])
    page = a.call('balances', PAGE)
    check(page['edges'][0]['node']['token']['label'] == net_label() and page['edges'][0]['node']['amount'] == '100.0000',
          'balances: 100.0000 PSI, with the token\'s details')
    check(page['pageInfo']['hasNextPage'] is False and page['edges'][0]['cursor'] != '', 'a page has cursors and says there is no more')
    check(a.fails('balances', {'page': {}}) is not None, 'a page without a size is refused')
    check(a.call('token', {'id': 1})['precision'] == 4, 'token by number')
    check(a.call('find_token', {'name': '#1'})['id'] == 1, 'token by its number as a person types it')
    check(a.call('find_token', {'name': 'alice.nosuch'}) is None, 'no such token')
    # One word is the token of that name issued by the account of that
    # name (the network's token: `psi` of `psi`); capitals are read as small.
    check(a.call('find_token', {'name': net_label()})['id'] == 1 and a.call('find_token', {'name': net_label().upper()})['id'] == 1,
          'the network\'s token by what it is called, in either case')
    for bad in ['0', '', 'alice.', 'not a name']:
        check(a.fails('find_token', {'name': bad}) is not None, 'find_token: `%s` is not a token' % bad)
    check(a.call('issued_tokens', PAGE)['edges'] == [], 'alice issues no token')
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
    check(request['status'] == 'confirmed' and n('send 5 PSI to bob') in request['what'], 'the request is recorded as confirmed')
    b.wait('escrow_changed')
    waiting = b.call('waiting', PAGE)['edges']
    check(len(waiting) == 1 and waiting[0]['node']['incoming'] and waiting[0]['node']['amount'] == '5.0000'
          and waiting[0]['node']['memo'] == 'lunch', 'it waits for bob: 5.0000 PSI, "lunch"')
    check(b.call('summary')['waiting_for_me'] == 1, 'bob\'s summary counts it')
    until(a, '120.0000', 'alice\'s balance is 120.0000 while it waits')
    check(a.call('waiting', PAGE)['edges'][0]['node']['incoming'] is False, 'and alice sees it as sent by her')
    transfer = waiting[0]['node']
    b.call('accept', {'token': 1, 'creditor': 'alice', 'tag': transfer['tag'], 'memo': ''})
    until(b, '105.0000', 'bob accepts: 105.0000')
    check(b.call('waiting', PAGE)['edges'] == [], 'nothing waits any more')

    # Declined, and taken back.
    a.call('send', {'token': 1, 'to': 'bob', 'amount': '2', 'memo': 'no', 'require_ack': True})
    b.wait('escrow_changed')
    tag = b.call('waiting', PAGE)['edges'][0]['node']['tag']
    b.call('decline', {'token': 1, 'creditor': 'alice', 'tag': tag, 'memo': ''})
    until(a, '120.0000', 'bob declines: alice has it back')
    a.call('send', {'token': 1, 'to': 'bob', 'amount': '3', 'memo': '', 'require_ack': True})
    until(a, '117.0000', 'another waits')
    tag = a.call('waiting', PAGE)['edges'][0]['node']['tag']
    a.call('cancel', {'token': 1, 'debitor': 'bob', 'tag': tag, 'memo': ''})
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
    screen = alice.headless(n('until:PSI'))
    print(screen)
    check('psicl' in screen.splitlines()[0] and ('alice @ ' + HOSTNAME) in screen.splitlines()[0],
          'psicl\'s bar: the app, the user, the network')
    check('● live' in screen.splitlines()[0], 'and that it is live')
    check(shows_net(screen) and '118.0000' in screen, 'Balances: PSI 118.0000')
    check('Live · head block' in screen and '@alice' in screen, 'the view says who, that it is live, and the head block (the plugin\'s liveness line)')

    # A balance changes on screen after a transfer from another account.
    def later():
        time.sleep(3)
        give('alice', 70000)
    threading.Thread(target=later, daemon=True).start()
    screen = alice.headless('until:118.0000 until:125.0000')
    check('125.0000' in screen, 'the balance changes on screen when somebody pays alice')

    screen = alice.headless(n('until:PSI dump 3 until:WHEN until:+7.0000 dump 2 until:Nothing_waits dump 4 until:asked_for_nothing dump'))
    parts = screen.split('----\n')
    check('from the treasury' in parts[1] and '+7.0000' in parts[1], 'Activity: the payment, newest first')
    check('Nothing waits' in parts[2], 'Waiting: nothing')
    check('You have asked for nothing' in parts[3], 'Requests: nothing in this session')

    # (UNRUN since the balances were laid out in three groups,
    # gofractally/psibase#2404: the list of tokens shows each token's three
    # figures under "Yours", "Held for you", "Held by you"; Enter opens the
    # token's three groups; its facts are under i.)
    screen = alice.headless(n('until:PSI dump Enter until:HELD_FOR_YOU dump i until:decimals dump Esc Esc'))
    parts = screen.split('----\n')
    check('Yours' in parts[0] and 'Held for you' in parts[0] and 'Held by you' in parts[0], 'the list of tokens: the three figures of each')
    # (Headed by the token's label, as the plugin gives it.)
    check(any(line.strip() == net_label() for line in parts[1].splitlines()) and 'YOURS' in parts[1] and 'HELD FOR YOU  (yours, kept by someone else)' in parts[1]
          and 'HELD BY YOU FOR OTHERS  (theirs, kept by you)' in parts[1], 'a token\'s screen: its balances in three groups')
    fuel = [l for l in parts[1].splitlines() if '@' + bills() in l and 'Fuel' in l]
    check(len(fuel) == 1 and 'only @%s moves it' % bills() in fuel[0], 'fuel is a row under HELD FOR YOU: its trustee, its name, who moves it')
    check('name          %s   (token #1)' % net_label() in parts[2] and 'decimals      4' in parts[2], 'a token\'s facts, under i: its name, its number')

    # The send form. Nothing is asked per transaction; the vault's
    # passphrase is, once in a run, by psicl and in its colour.
    secret = 'text:' + PASSPHRASE.replace(' ', '_')
    keys = (n('until:PSI s text:bob Tab text:2.25 Tab Tab text:coffee dump Enter '
            'until:Passphrase_of_your_key dump colours %s Enter until:Sent dump '
            's text:bob Tab text:0.25 Tab Tab Enter until:Sent_0.25 dump') % secret)
    screen = alice.headless(keys, locked=True)
    parts = screen.split('----\n')
    check('Send' in parts[0] and 'bob' in parts[0] and '2.25' in parts[0], 'the send form')
    asked = parts[1]
    check('psicl asks, for the app tokens' in asked and 'Sign this transaction' not in asked,
          'psicl asks for the passphrase of the key, not whether to sign')
    check(PASSPHRASE not in screen, 'what is typed into it is not shown')
    check('⚠ psicl asks' in asked.splitlines()[-1], 'the status bar says who is asking')
    colours = parts[2].splitlines()
    check(colours[-1].startswith('####'), 'the status bar is in the reserved colour')
    check(any('#' in line for line in colours[5:-1]), 'and so is the question')
    check(n('Sent 2.2500 PSI to @bob: applied in block') in parts[3], 'the transaction is sent once the vault is open')
    check(n('Sent 0.2500 PSI to @bob') in parts[4] and 'Passphrase' not in parts[4],
          'a second transaction in the same run asks nothing: the vault is unlocked once')
    check('122.5000' in alice.headless('until:122.5000'), 'and the balance shows both')

    # The vault stays locked: nothing is sent.
    screen = alice.headless(n('until:PSI s text:bob Tab text:1 Tab Tab Enter until:Passphrase_of_your_key Esc until:stayed_locked'),
                            locked=True)
    check('stayed locked' in screen, 'Esc at the passphrase: nothing is signed')
    check('122.5000' in alice.headless('until:122.5000 wait:1500'), 'and nothing was sent')

    # The command line.
    screen = alice.headless(n('until:PSI : text:send_bob_0.75_#1_thanks Enter until:Sent'))
    check(n('Sent 0.7500 PSI to @bob') in screen, ':send bob 0.75 #1 thanks')
    b = bob.session()
    until(b, '109.7500', 'bob received all three: 109.7500')
    b.close()

    # No view can draw in psicl's colour or outside its region: see the unit
    # tests of screen.rs; here, that nothing of the view's is orange.
    screen = alice.headless(n('until:PSI colours'))
    rows = screen.split('----\n')[0].splitlines()
    check(not any('#' in row for row in rows), 'with no question open nothing on screen is in the reserved colour')


def log_of(user):
    return open(user.home + '/dev.log').read()


def content_id_text(handle):
    """A content id's text: `b`, then its bytes in base32, lower case, no padding."""
    import base64
    return 'b' + base64.b32encode(handle).decode().lower().rstrip('=')


def until_token(session, token, wanted, what, seconds=30):
    end = time.time() + seconds
    while True:
        got = balance_of(session, token)
        if got == wanted:
            return check(True, what)
        if time.time() > end:
            raise AssertionError('%s: the balance is %s, not %s' % (what, got, wanted))
        try:
            session.wait('balance_changed', 5)
        except AssertionError:
            pass


def c4_issuer(alice, bob):
    print('C4: the issuer; a token\'s name, its icon kept in the Files app, and ownership')
    # Commands that cross apps are approved beforehand here (--yes).
    a, b = alice.session(yes=True), bob.session(yes=True)
    check(a.call('issued_tokens', PAGE)['edges'] == [], 'alice issues no token')
    a.drain()
    # A token is created with the name its issuer gives it (small letters,
    # digits and hyphens, a letter first, at most 18; capitals typed are
    # read as small): it is called alice.gold from the start.
    refusal = a.fails('create_named', {'name': 'two words', 'precision': 2, 'max_issued': '1000000', 'issuer_sees_all': False, 'may_proxy': 0})
    check(refusal is not None and 'A token\'s name is 1 to 18 letters, digits and hyphens, starting with a letter, with no two hyphens together.' in str(refusal),
          'create_named: a text that is no name is refused in words before anything is sent: %s' % refusal)
    refusal = a.fails('create_named', {'name': 'q9q9q9q9q9q9q9q9q9', 'precision': 2, 'max_issued': '1000000', 'issuer_sees_all': False, 'may_proxy': 0})
    check(refusal is not None and 'That name is too long to store: a name is kept in 64 bits, and this one needs more. Try a shorter one.' in str(refusal),
          'create_named: a name whose code does not fit is refused in words: %s' % refusal)
    receipt = a.call('create_named', {'name': 'Gold', 'precision': 2, 'max_issued': '1000000', 'issuer_sees_all': False, 'may_proxy': 0})
    check(len(receipt['transaction']) == 64, 'create_named: one transaction')
    # The list follows the service's event (TokenCreated, which names the
    # account that created the token: its issuer, for good), which comes
    # with the block the transaction is in: waited for, not read again on
    # a timer.
    a.wait('issued_changed', 20)
    owned = a.call('issued_tokens', PAGE)['edges']
    check(len(owned) == 1 and owned[0]['node']['issuer'] == 'alice' and owned[0]['node']['precision'] == 2
          and owned[0]['node']['issuer_sees_all'] is False,
          'the new token is in the table of the tokens alice issues, kept current')
    token = owned[0]['node']['id']
    named = owned[0]['node']
    check((named['name'], named['label']) == ('gold', 'alice.gold') and 'group' not in named and 'symbol' not in named,
          'the token is called by its issuer\'s name of it, in small letters: alice.gold')
    check(a.call('find_token', {'name': 'alice.gold'})['id'] == token and a.call('find_token', {'name': 'Alice.GOLD'})['id'] == token,
          'find_token by the issuer\'s name of it, typed in either case')
    refusal = a.fails('create_named', {'name': 'GOLD', 'precision': 0, 'max_issued': '1', 'issuer_sees_all': False, 'may_proxy': 0})
    check(refusal is not None and 'has used this name before' in str(refusal), 'an issuer has no two tokens of one name: %s' % refusal)
    refusal = a.fails('set_issuer_name', {'token': token, 'name': 'silver'})
    check(refusal is not None and 'named already' in str(refusal), 'a name is given once and never changed: %s' % refusal)
    a.call('mint', {'token': token, 'amount': '500', 'memo': 'first'})
    until_token(a, token, '500.00', 'mint: 500.00 of it in alice\'s balance')

    # What another app's plugin may not read of her through nft's.
    peeked = alice.call('shop', 'peek', {'to': 'nft', 'method': 'offers'})
    check(peeked[0] is False and 'may not read the NFTs offered to you or by you' in peeked[1],
          'nft\'s plugin refuses another app\'s plugin (shop) the NFTs on offer to her: %s' % peeked[1])

    # An icon: bytes as hex in JSON. The image is stored in the Files app,
    # in the wallet's folder of alice's own files (apps/tokens/icons/<token>),
    # and the token is given its handle: the 36 bytes of the content id.
    # Room in her files is hers to give, in the Files app's own view.
    png = b'\x89PNG\r\n\x1a\n' + b'0' * 40
    check(a.call('token', {'id': token})['icon'] == '', 'a token without an icon: no bytes')
    # (A process of its own, right after the session above sent several transactions in one second: its
    # sequence for alice starts at the clock, which the session's has run past, and the client then says
    # so and sends nothing again. A person does what it says: tries again.)
    for attempt in range(10):
        try:
            alice.call('ipfs', 'app_set_quota', {'app': 'tokens', 'quota': 1048576}, yes=True)
            break
        except AssertionError as refused:
            if 'signed elsewhere a moment ago: try again' not in str(refused) or attempt == 9:
                raise
            time.sleep(1)
    a.call('set_icon', {'token': token, 'image': png.hex(), 'mime': 'image/png'})
    log = log_of(alice).lower()
    check('tokens.seticon' in log and 'sites.storesys' not in log,
          'set_icon: the image goes to the Files app (ipfs), then tokens.setIcon; nothing is stored through sites')
    handle = bytes.fromhex(a.call('token', {'id': token})['icon'])
    check(len(handle) == 36, 'the token has an icon: a handle of 36 bytes (%d)' % len(handle))
    image = CHAIN + '-icon-c4.png'
    open(image, 'wb').write(png)
    named = subprocess.run([PSIBASE, 'files', 'id', image], check=True, stdout=subprocess.PIPE, encoding='utf-8').stdout.split()[0]
    os.remove(image)
    check(content_id_text(handle) == named,
          'the handle is the content id of the image\'s bytes (%s): outside a page it is read from https://ipfs.<network>/ipfs/%s' % (named, named))
    check(a.fails('set_icon', {'token': token, 'image': (b'x' * 40000).hex(), 'mime': 'image/png'}) is not None, 'an icon over 32 KiB is refused')
    check(bytes.fromhex(a.call('token', {'id': token})['icon']) == handle, 'and the icon it had stays')
    a.call('remove_icon', {'token': token})
    check(a.call('token', {'id': token})['icon'] == '', 'remove_icon: no bytes again')
    stray = alice.psicl('call', 'sites', 'store', json.dumps({'tx': 1, 'path': '/x', 'mime': 'text/plain', 'content': '00'}), ok=False)
    check(stray.returncode != 0 and 'called by a plugin' in stray.stderr, 'sites\' store is another plugin\'s to call, not a view\'s')

    # Sent, and taken back by its issuer.
    # Bob accepts alice's token (agrees to its issuer's terms) before he
    # can say what happens to deposits of it: an act of its own.
    check(b.fails('set_token_state', {'token': token, 'state': 'accept'}) is not None,
          'set_token_state: refused for a token bob has not accepted')
    check(b.call('acceptance_state', {'token': token})['accepted'] is False, 'acceptance: bob has not accepted the token')
    b.call('accept_token', {'token': token})
    b.call('set_token_state', {'token': token, 'state': 'accept'})
    a.call('send', {'token': token, 'to': 'bob', 'amount': '10', 'memo': '', 'require_ack': False})
    until_token(b, token, '10.00', 'send: bob has 10.00 alice.gold')
    bobs = {'trustee': 'bob', 'beneficiary': 'bob', 'kind': 0, 'tag': 0, 'name': ''}
    a.call('take', {'token': token, 'from': bobs, 'amount': '4', 'memo': 'back', 'destroy': False})
    until_token(b, token, '6.00', 'take: the issuer took 4.00 back')
    a.call('set_flag', {'token': token, 'flag': 'unrecallable', 'enabled': True})
    check(a.call('token', {'id': token})['unrecallable'], 'set_flag: unrecallable')
    refusal = a.fails('set_flag', {'token': token, 'flag': 'unrecallable', 'enabled': False})
    check(refusal and 'cannot be turned off again' in refusal and a.call('token', {'id': token})['unrecallable'],
          'set_flag: a right given up is not turned off again, said in words: %s' % refusal)
    check(a.fails('take', {'token': token, 'from': bobs, 'amount': '1', 'memo': '', 'destroy': False}) is not None, 'which the chain then refuses')
    failed = a.call('requests', {'page': {'first': 1}})['edges'][0]['node']
    check(failed['status'] == 'failed' and failed['kind'] == 'chain' and failed['error'],
          'the failure has a kind: refused by the chain, with the service\'s sentence: ' + failed['error'][:50])

    b.drain()
    a.call('deposit_for', {'token': 1, 'custodian': bills(), 'beneficiary': 'bob', 'kind': 31, 'amount': '1', 'memo': 'fuel'})
    check(n('deposit 1 PSI with %s for bob' % bills()) in a.call('requests', {'page': {'first': 1}})['edges'][0]['node']['what'], 'deposit_for: fuel for bob')

    # The issuer is the account that created the token, for good: bob
    # makes one, letting its issuer see all (said at creation or never).
    # It is in bob's list and not in alice's; nothing hands it over.
    b.call('issued_tokens', PAGE)
    b.drain()
    # ITS ISSUER KEEPS ITS SAY OVER WHO HOLDS IT (gofractally/psibase#2464):
    # that right too is given when the token is created or never
    # (`may_proxy` 2), so the token is made with it; a token made without
    # it is open to all and takes no record of a holder. Such a token
    # always lets its issuer see all.
    b.call('create_named', {'name': 'club', 'precision': 0, 'max_issued': '100', 'issuer_sees_all': True, 'may_proxy': 2})
    b.wait('issued_changed', 20)
    theirs = b.call('issued_tokens', PAGE)['edges'][0]['node']
    check(theirs['issuer'] == 'bob' and theirs['issuer_sees_all'] is True and theirs['open_to_all'] is False and theirs['label'] == 'bob.club',
          'create_named: bob issues bob.club, which lets its issuer see all and choose its holders')
    check([e['node']['id'] for e in a.call('issued_tokens', PAGE)['edges']] == [token], 'alice issues her own token and not bob\'s')

    # THE RECORD OF EVERY TRANSFER OF IT, kept for its issuer: a token
    # created to let its issuer see all keeps it from its creation (the
    # one action), and its issuer turns it off and on (`set_history`).
    # Where it keeps none, that is an answer (`kept` false) and no failure.
    check(theirs['keeps_history'] is True, 'create_named: a token that lets its issuer see all keeps a record of its transfers from the start')
    check(b.call('token_history', {'token': theirs['id'], 'page': {'first': 5}})['kept'] is True,
          'token_history: the record is kept, and is read')
    b.drain()
    b.call('set_history', {'token': theirs['id'], 'on': False})
    b.wait('issued_changed', 20)
    check(b.call('token', {'id': theirs['id']})['keeps_history'] is False, 'set_history: off, and the token says so')
    none = b.call('token_history', {'token': theirs['id'], 'page': {'first': 5}})
    check(none['kept'] is False and none['rows']['edges'] == [], 'token_history: a token that keeps no record answers that, with no rows: %r' % none)
    check(a.fails('set_history', {'token': theirs['id'], 'on': True}) is not None, 'set_history is the issuer\'s alone')
    b.drain()
    b.call('set_history', {'token': theirs['id'], 'on': True})
    b.wait('issued_changed', 20)
    check(b.call('token', {'id': theirs['id']})['keeps_history'] is True, 'set_history: on again')
    check(a.fails('set_flag', {'token': theirs['id'], 'flag': 'unrecallable', 'enabled': True}) is not None,
          'a token\'s settings are its issuer\'s alone')

    # The issuer's say over who holds its token. Read from the chain: a
    # read just after a command can be a block short, so it is asked again.
    def stands(session, wanted, what, seconds=20):
        end = time.time() + seconds
        while True:
            got = session.call('acceptance_state', {'token': theirs['id']})
            if (got['accepted'], got['standing'], got['refused']) == wanted:
                return check(True, what)
            if time.time() > end:
                raise AssertionError('%s: %s' % (what, got))
            time.sleep(0.5)
    stands(a, (False, 'none', False), 'acceptance: alice has not accepted bob\'s token, and nothing is recorded for her')
    b.call('deny_holder', {'token': theirs['id'], 'account': 'alice'})
    stands(a, (False, 'rejected', True), 'deny_holder: bob rejected alice in advance, and she is told')
    refusal = a.fails('accept_token', {'token': theirs['id']})
    check(refusal is not None and 'rejected' in str(refusal), 'accept_token: refused in the service\'s words: %s' % refusal)
    b.call('set_flag', {'token': theirs['id'], 'flag': 'approves-holders', 'enabled': True})
    b.call('forget_holder', {'token': theirs['id'], 'account': 'alice'})
    stands(a, (False, 'none', False), 'forget_holder: what bob recorded for alice is taken away')
    b.call('allow_holder', {'token': theirs['id'], 'account': 'alice'})
    stands(a, (False, 'approved', False), 'allow_holder: bob approved alice')
    a.call('accept_token', {'token': theirs['id']})
    stands(a, (True, 'approved', False), 'accept_token: alice holds a balance of bob\'s token, empty')
    b.call('set_flag', {'token': theirs['id'], 'flag': 'open-to-all', 'enabled': True})
    check(b.fails('set_flag', {'token': theirs['id'], 'flag': 'open-to-all', 'enabled': False}) is not None,
          'set_flag: open to all cannot be turned off')

    # A token made without a name (a script's, another app's) is called
    # by its issuer and its number until its issuer names it: once.
    b.drain()
    b.call('create', {'precision': 0, 'max_issued': '5'})
    b.wait('issued_changed', 20)
    plain = [e['node'] for e in b.call('issued_tokens', PAGE)['edges'] if e['node']['name'] == ''][0]
    check(plain['label'] == 'bob.#%d' % plain['id'], 'create: a token with no name is %s' % plain['label'])
    b.call('set_issuer_name', {'token': plain['id'], 'name': 'tin'})
    end = time.time() + 20
    while b.call('token', {'id': plain['id']})['label'] != 'bob.tin' and time.time() < end:
        time.sleep(0.5)
    check(b.call('token', {'id': plain['id']})['label'] == 'bob.tin', 'set_issuer_name: it is bob.tin from now on')
    check(a.fails('set_issuer_name', {'token': plain['id'], 'name': 'mine'}) is not None, 'only its issuer names a token')
    a.close()
    b.close()
    return token


def c4_permissions(alice):
    print('C4: another app (the echo plugin as "shop") asks the wallet; THE WALLET\'S OWN VIEW takes the decision')
    public = alice.home + '/alice.pub'
    psibase('create', '-k', public, 'shop')
    shop = alice.session('shop')                 # no view can be presented here
    wallet = alice.session('tokens')
    before = balance_of(wallet)
    error = shop.fails('shop_charge', {'token': 1, 'amount': '1', 'memo': 'tea'})
    check(error and 'no permission' in error, 'without a permission the shop takes nothing: ' + error[:50])

    # With no view to present, the caller is told needs-user at once, and
    # the request is on the wallet's record (a persistent table).
    asked = {'token': 1, 'each': '2', 'total': '5', 'days': 30}
    error = shop.fails('shop_ask', asked)
    check(error and re.match(r'needs-user: tokens [0-9a-f]{32}: ', error) and 'shop-' not in error and 'Wallet needs your OK: @shop wants ' in error,
          'request_permission with no view to present: needs-user, the app and the request: ' + error[:60])
    error = shop.fails('shop_balances')
    check(error and re.match(r'needs-user: tokens [0-9a-f]{32}: ', error), 'balances_of_user the same: nothing is read before the user decided')
    check('tokens asks:' not in log_of(alice), 'the wallet puts no question through the client (host.ask is the host\'s own)')
    waiting = {e['node']['what']: e['node'] for e in wallet.call('decisions', PAGE)['edges']}
    permission = waiting.get('permission', {})
    check(set(waiting) == {'permission', 'balances'} and all(n['status'] == 'waiting' and n['app'] == 'shop' and n['origin'] == 'shop' for n in waiting.values()),
          'both requests are rows of the wallet\'s persistent table: who asked, from which view, waiting')
    check((permission.get('token'), permission.get('each'), permission.get('total'), permission.get('days')) == (n('PSI'), '2', '5', 30),
          'the permission\'s row holds the limits as they were asked for')
    error = shop.fails('shop_ask', asked)
    check(error and error.split(':')[1] == ' tokens ' + permission['id'], 'asked again before the decision: the same request, not another')

    # Decided in ANOTHER run of the program, in the wallet itself: its
    # Permissions screen lists what waits; r opens it; the wallet explains.
    screen = alice.headless(n('until:PSI 6 until:Waiting_for_your_decision dump r until:asks_to_take_payments_in_PSI dump a until:shop_may_take_payments dump'),
                            size='110x30')
    parts = screen.split('----\n')
    show('P1. the wallet\'s Permissions screen: what waits for a decision', parts[0])
    show('P2. the wallet explains the request', parts[1])
    check(n('@shop asks to take payments in PSI   (r: decide)') in parts[0] and '@shop asks to see your balances   (r: decide)' in parts[0],
          'the wallet lists what waits for the user')
    check(n('at most 2 PSI a payment') in parts[1] and n('at most 5 PSI in any 30 days') in parts[1] and 'Payments go to the account @shop only' in parts[1]
          and 'It asked while you were in the app @shop' in parts[1] and 'a   Allow @shop these payments' in parts[1] and 'd   Decline' in parts[1],
          'the limits are explained by THE WALLET\'S OWN VIEW, with who asked and from where')
    check('@shop may take payments' in parts[2], 'the decision is taken there')
    # The caller asks again (a process that was running all along; nothing
    # was kept in memory): it hears the decision, once.
    check(shop.call('shop_ask', asked) is True, 'the caller, asking again, is answered: allowed')
    check(shop.call('shop_permission', {'token': 1}) == '2.0000 / 5.0000 / 5.0000', 'my_permission: 2.0000 a payment, 5.0000 in 30 days')
    check([e['node']['what'] for e in wallet.call('decisions', PAGE)['edges']] == ['balances'], 'and the request is off the record once its asker heard')

    # In a terminal the wallet's view is PRESENTED: the shop's view is in
    # front, its plugin asks the wallet's for the balances, psicl brings the
    # wallet's view forward and says who asked; allowed, psicl goes back and
    # the broker delivers the shop's request once more.
    shown = alice.headless('until:The_shop b until:asks_to_see_your_balances dump colours a until:BALANCES: dump', app='shop', size='110x30')
    parts = shown.split('----\n')
    show('P3. the shop asked for the balances: the wallet\'s view, presented; psicl\'s frame names the shop', parts[0])
    show('P4. allowed: back in the shop, which has its answer', parts[2])
    check('shop is asking tokens for something of yours. You are now in tokens' in parts[0].splitlines()[0],
          'psicl\'s frame says who asked and where the user now is')
    check('@shop asks to see your balances' in parts[0] and 'it cannot move anything' in parts[0] and 'a   Let @shop see your balances' in parts[0]
          and 'psicl asks' not in parts[0], 'the request is explained and decided in the wallet\'s view (psicl asks nothing itself)')
    colours = parts[1].splitlines()
    check(colours[0].startswith('####') and not any('#' in line for line in colours[1:]), 'the frame is in the reserved colour; nothing the view drew is')
    check('BALANCES:' in parts[2] and shows_net(parts[2]) and 'shop │ alice' in parts[2].splitlines()[0],
          'allowed: back in the shop\'s view, which got the balances (the call was delivered again by the broker)')
    check(any(shows_net(line) for line in shop.call('shop_balances')), 'and remembered on this device: not asked again')
    readers = [e['node'] for e in wallet.call('readers', PAGE)['edges']]
    check(readers == [{'app': 'shop', 'allowed': True}], 'the wallet lists who may read the balances')

    # Taken back (forgotten): asked about again; this time declined, and
    # the refusal is remembered too.
    wallet.call('forget_reader', {'app': 'shop'})
    shown = alice.headless('until:The_shop b until:asks_to_see_your_balances d until:BALANCES: dump', app='shop', size='110x30')
    check('BALANCES: [declined] you did not let shop see your balances' in shown, 'forgotten: presented again; declined: the shop is told so')
    error = shop.fails('shop_balances')
    check(error and error.startswith('declined:'), 'a refusal is remembered too: the app cannot ask until it wears the user down')
    wallet.call('forget_reader', {'app': 'shop'})

    # The permission, taken back in the wallet, is asked for again in a
    # terminal. Left undecided (F1): the caller is told needs-user and the
    # request stays on record. Declined: false, and not brought up again in
    # that run. Allowed: true.
    wallet.call('revoke', {'app': 'shop', 'token': 1})
    check(shop.call('shop_permission', {'token': 1}) is None, 'revoke: taken back, with no transaction')
    shown = alice.headless('until:The_shop p until:asks_to_take_payments F1 until:PERMISSION: dump', app='shop', size='110x30')
    check(re.search(r'PERMISSION: \[needs-user\] tokens [0-9a-f]{32}', shown) and 'shop │ alice' in shown.splitlines()[0],
          'F1 leaves the presented view undecided: back in the shop, which is told needs-user')
    check(['waiting'] == [e['node']['status'] for e in wallet.call('decisions', PAGE)['edges'] if e['node']['what'] == 'permission'],
          'the request still waits in the wallet')
    shown = alice.headless('until:The_shop p until:asks_to_take_payments d until:PERMISSION_DECLINED dump p wait:1500 dump', app='shop', size='110x30')
    parts = shown.split('----\n')
    check('PERMISSION DECLINED' in parts[0] and shop.call('shop_permission', {'token': 1}) is None, 'declined: the shop hears false, and has no permission')
    check(parts[1].count('PERMISSION DECLINED') == 2 and 'asks to take payments' not in parts[1],
          'asked again in the same run: declined at once, the wallet is not brought up again')
    # (Another run: new plugins. "Declined: not again in this run" is the
    # wallet plugin's memory, which lasts as long as the broker process.)
    alice.new_session()
    shown = alice.headless('until:The_shop p until:asks_to_take_payments a until:PERMISSION_GIVEN dump', app='shop', size='110x30')
    check('PERMISSION GIVEN' in shown and shop.call('shop_permission', {'token': 1}) == '2.0000 / 5.0000 / 5.0000',
          'another run: presented again, allowed: the shop hears true and has its permission')
    check(all(e['node']['what'] != 'permission' for e in wallet.call('decisions', PAGE)['edges']), 'nothing of it is left waiting')
    # Only the wallet's own view decides.
    stolen = alice.psicl('call', 'shop', 'relay', '{"to":"tokens"}', ok=False)
    check(stolen.returncode != 0, 'a method the wallet does not have is not one')

    # Payments under it: nobody is asked.
    paid = shop.call('shop_charge', {'token': 1, 'amount': '1.5', 'memo': 'tea'})
    check(len(paid) == 64, 'pay within the limits: a transaction, and no question')
    check(n('a transaction under a permission given before: pay 1.5 PSI to shop') in log_of(alice), 'signed under the standing permission')
    error = shop.fails('shop_charge', {'token': 1, 'amount': '3', 'memo': 'cake'})
    check(error and 'at most 2.0000' in error, 'more than one payment may be is refused: ' + error)
    shop.call('shop_charge', {'token': 1, 'amount': '2', 'memo': 'more tea'})
    error = shop.fails('shop_charge', {'token': 1, 'amount': '2', 'memo': 'again'})
    check(error and '1.5000' in error, 'more than is left of the total is refused: ' + error)
    until(wallet, '%.4f' % (float(before) - 3.5), 'alice paid 3.5000 PSI in all')
    listed = wallet.call('permissions', PAGE)['edges'][0]['node']
    check(listed['app'] == 'shop' and listed['taken'] == '3.5000' and listed['left'] == '1.5000' and len(listed['payments']) == 2,
          'permissions (the wallet\'s own view): shop, 3.5000 taken, 1.5000 left, both payments')
    refused = alice.psicl('call', 'shop', 'relay', '{"to":"tokens"}', ok=False)
    check(refused.returncode != 0, 'a method the wallet does not have is not one')
    own = wallet.fails('pay', {'token': 1, 'amount': '1', 'memo': '', 'expected_user': 'alice'})
    check(own and 'another app' in own, 'pay is for another app\'s plugin: the wallet\'s own view cannot use it')
    other = alice.psicl('call', 'shop', 'who', ok=False)
    check(other.returncode == 0, 'the shop is an app like any other')

    wallet.call('revoke', {'app': 'shop', 'token': 1})
    check(shop.call('shop_permission', {'token': 1}) is None, 'revoke: taken back, with no transaction')
    check(shop.fails('shop_charge', {'token': 1, 'amount': '1', 'memo': 'tea'}) is not None, 'and nothing more is paid')
    wallet.call('allow', {'app': 'shop', 'token': 1, 'each': '1', 'total': '2', 'days': 7})
    check(shop.call('shop_permission', {'token': 1}) == '1.0000 / 2.0000 / 2.0000', 'allow: given from the wallet itself')
    shop.call('shop_give_up', {'token': 1})
    check(wallet.call('permissions', PAGE)['edges'] == [], 'give_up: the app gives it back')
    wallet.call('allow', {'app': 'shop', 'token': 1, 'each': '1', 'total': '2', 'days': 7})
    shop.close()
    wallet.close()


SCREENS = os.environ.get('PSICL_SCREENS')


def show(title, text):
    """A screen of the demonstration, kept for whoever reads the run."""
    if SCREENS:
        with open(SCREENS, 'a') as out:
            out.write('=== %s ===\n%s\n' % (title, text.rstrip('\n')))


def profiles_lists(screen):
    """THE USER'S DECISIONS AS PROFILES' OWN VIEW LISTS THEM, read off a
    screen of it: the apps let read profiles, the apps said no to, the apps
    whose request waits. That view is how a client reads them: it keeps two
    live queries open on Profiles' plugin and draws each answer, and the
    plugin has no call that reads them once (nor can a driver open a live
    query here: `psicl call` and `psicl session` carry one only as a
    prepared request, in bytes).

    The three lists are ONE answer of one query, so a screen that shows a
    row of any of them shows all three as of that answer. A screen with no
    row at all is also the view's before its first answer: a list is read
    as empty only off a screen that shows another's row, or after one that
    showed the row go (`gone:`, or a line only the empty list has)."""
    heads = {'Apps you let read profiles': 'granted', 'Apps you said no to': 'declined', 'Waiting for your decision': 'waiting'}
    lists = {'granted': [], 'declined': [], 'waiting': []}
    at = None
    for line in screen.splitlines():
        text = line.strip()
        head = [key for title, key in heads.items() if text.startswith(title)]
        if head:
            at = head[0]
        elif not text:
            at = None
        elif at == 'waiting':
            row = re.match(r'(\S+) asks to read profiles   \(r: decide\)$', text)
            if row:
                lists[at].append(row.group(1))
        elif at:
            row = re.match(r'(?:▸ )?(\S+) +since \d{4}-\d\d-\d\d', text)
            if row:
                lists[at].append(row.group(1))
    return lists


def c3b_profiles(alice, bob):
    print('C3b: one app asks another for the user\'s data, with permission')
    if SCREENS:
        open(SCREENS, 'w').close()
    # alice says who she is, in the Profiles app's own view.
    alice.call('profiles', 'save', {'profile': {'display_name': '', 'bio': ''}, 'provider': None})
    screen = alice.headless('until:Your_profile until:Account e text:Alice_Liddell Tab text:down_the_rabbit_hole Enter until:Saved dump',
                            app='profiles')
    check('Display name   Alice Liddell' in screen and 'Saved' in screen, 'Profiles has a view of its own: alice sets her display name there')
    show('1. alice, in Profiles: her display name', screen.split('----\n')[0])
    # bob has decided nothing about tokens, whatever was there (this run let
    # it read; a run of this phase that stopped half way may have left a no,
    # or a request that waits): `grant` ends a no and a request of the app,
    # `revoke` takes the permission back. Neither needs anything read. The
    # plugins of a session still running kept the old state in memory: the
    # next terminal starts new ones.
    bob.call('profiles', 'grant', {'app': 'tokens'})
    bob.call('profiles', 'revoke', {'app': 'tokens'})
    bob.new_session()
    a = alice.session()
    a.call('send', {'token': 1, 'to': 'bob', 'amount': '1', 'memo': 'hello', 'require_ack': True})
    a.close()

    # bob opens the wallet: a transfer from alice waits. The wallet's view
    # asks its plugin for alice's display name; the plugin asks Profiles';
    # Profiles has no permission on record for tokens: it writes the
    # request down, has ITS OWN VIEW presented, and answers needs-user.
    # psicl brings Profiles' view to the front; its frame says who asked.
    screen = bob.headless(n('until:PSI dump 2 until:asks_to_read_profiles dump colours a until:Alice_Liddell dump'), size='110x30')
    parts = screen.split('----\n')
    show('2. bob, in the wallet', parts[0])
    asked = parts[1]
    show('3. Profiles\' own view, presented for the request; psicl\'s frame names tokens', asked)
    show('3b. where the reserved colour is (#): the frame, not the view', parts[2])
    bar = asked.splitlines()[0]
    check('tokens is asking profiles for something of yours. You are now in profiles' in bar,
          'psicl\'s frame says who asked and where the user now is (the broker\'s word for both)')
    check('tokens asks to read profiles' in asked and 'their display name' in asked and 'Profiles remembers' in asked,
          'the request is explained by PROFILES\' OWN VIEW: what would be read, and that it is remembered')
    check('It asked while you were in the app tokens (it wanted the profile of alice)' in asked,
          'with what the plugin recorded when it was asked: the origin, and whose profile')
    check('a   Allow tokens to read profiles' in asked and 'd   Don\'t allow' in asked and 'psicl asks' not in asked,
          'the decision is taken in that view (psicl asks nothing itself)')
    colours = parts[2].splitlines()
    check(colours[0].startswith('####') and not any('#' in line for line in colours[1:]),
          'the frame is in the reserved colour; nothing the view drew is')
    named = parts[3]
    show('4. bob allowed it: back in the wallet, the display name beside the account', named)
    check('alice (Alice Liddell)' in named and 'tokens │ bob' in named.splitlines()[0] and '⚠' not in named,
          'allowed: psicl goes back to the wallet, and the name is there (the call was delivered again by the broker)')
    # What Profiles keeps of it, as its own view lists it (another run of the program).
    lists = profiles_lists(bob.headless('until:Apps_you_let until:▸_tokens dump', app='profiles', size='110x30').split('----\n')[0])
    check(lists['granted'] == ['tokens'] and lists['declined'] == [],
          'the permission is kept by Profiles: its own view lists tokens among the apps let read profiles')
    check(lists['waiting'] == [], 'and the request is no longer waiting')

    # Again: no redirect.
    screen = bob.headless(n('until:PSI 2 until:Alice_Liddell dump'), size='110x30')
    show('5. bob opens the wallet again: nothing is asked', screen.split('----\n')[0])
    check('asks to read profiles' not in screen and 'alice (Alice Liddell)' in screen, 'next time nothing is asked: the name is there')
    screen = bob.headless(n('until:PSI s text:alice Tab until:To_alice:_Alice_Liddell dump Esc'), size='110x30')
    check('To alice: Alice Liddell' in screen, 'the send form says whose account the recipient\'s is')

    # bob sees what he granted, in Profiles, and takes it back.
    # (The line the list has only when it is empty: the view's open query was answered anew.)
    screen = bob.headless('until:Apps_you_let until:▸_tokens dump x until:may_no_longer_read until:None._An_app dump', app='profiles', size='110x30')
    parts = screen.split('----\n')
    show('6. bob, in Profiles: what was granted', parts[0])
    show('7. bob takes it back', parts[1])
    check('▸ tokens' in parts[0] and 'since 20' in parts[0], 'Profiles shows that tokens was given access')
    check('tokens may no longer read profiles' in parts[1] and profiles_lists(parts[0])['granted'] == ['tokens']
          and profiles_lists(parts[1])['granted'] == [], 'x takes it back: the list no longer has it')

    # The wallet's next visit is redirected again; this time bob declines.
    screen = bob.headless(n('until:PSI 2 until:asks_to_read_profiles dump d until:WAITS wait:1500 dump 3 until:WHEN wait:1500 dump'), size='110x30')
    parts = screen.split('----\n')
    show('8. taken back: Profiles is presented again', parts[0])
    show('9. bob declines: the wallet shows plain account names, and Profiles is not brought up again', parts[2])
    check('tokens asks to read profiles' in parts[0], 'revoked: Profiles\' view is presented again')
    check('Alice Liddell' not in parts[1] and 'Alice Liddell' not in parts[2], 'declined: the plain account names stay')
    check('asks to read profiles' not in parts[1] and 'asks to read profiles' not in parts[2] and 'tokens │ bob' in parts[2].splitlines()[0],
          'and Profiles is not presented again in this session')
    lists = profiles_lists(bob.headless('until:Apps_you_said_no_to dump', app='profiles', size='110x30').split('----\n')[0])
    check(lists['granted'] == [] and lists['waiting'] == [], 'a refusal grants nothing and leaves no request waiting')
    # THE NO IS KEPT, as a yes is (Profiles' persistent table `Declined`): a new
    # session of the plugins does not ask again, so that an app cannot ask
    # until it wears the user down.
    check(lists['declined'] == ['tokens'], 'the no is kept: Profiles lists tokens among the apps refused')
    bob.new_session()
    screen = bob.headless(n('until:PSI 2 until:WAITS wait:2500 dump'), size='110x30')
    check('asks to read profiles' not in screen and 'Alice Liddell' not in screen and 'tokens │ bob' in screen.splitlines()[0],
          'and in a NEW session of the plugins the app is not asked about again')

    # Left undecided (F1): back in the wallet; the request stays on record.
    # (The user takes the no back in Profiles, `g` on the app said no to,
    # the plugin's `ask_again`: the app is asked about the next time it
    # wants a profile.)
    screen = bob.headless('until:Apps_you_said_no_to until:g:_ask_me_again dump g until:is_asked_about_again gone:Apps_you_said_no_to dump',
                          app='profiles', size='110x30')
    parts = screen.split('----\n')
    check(profiles_lists(parts[0])['declined'] == ['tokens'] and 'tokens is asked about again the next time it wants to read profiles' in parts[1]
          and profiles_lists(parts[1]) == {'granted': [], 'declined': [], 'waiting': []}, 'ask_again forgets the no')
    bob.new_session()
    screen = bob.headless(n('until:PSI 2 until:asks_to_read_profiles F1 until:WAITS wait:1000 dump'), size='110x30')
    check('tokens │ bob' in screen.split('----\n')[0].splitlines()[0] and 'Alice Liddell' not in screen, 'F1 leaves the presented view undecided')
    # (Profiles' own view in another run of the program: the list, and `r`,
    # the request itself. The run ends there: nothing is decided.)
    screen = bob.headless('until:Waiting_for_your_decision dump r until:asks_to_read_profiles dump', app='profiles', size='110x30')
    parts = screen.split('----\n')
    check(profiles_lists(parts[0]) == {'granted': [], 'declined': [], 'waiting': ['tokens']}
          and 'It asked while you were in the app tokens (it wanted the profile of alice)' in parts[1],
          'the request is on record in Profiles: who asked, from which view, for whose profile')

    # Where no view can be presented (and where presenting means leaving,
    # as in a browser): the caller is told needs-user at once; the user
    # decides in Profiles in ANOTHER run of the program; the caller asks
    # again and is answered. Nothing was kept in memory in between.
    # (The request's id is on no screen: this refusal is where a client is
    # told it.)
    needs_user = r'psicl: needs-user: profiles ([0-9a-f]{32}):'
    told = bob.psicl('call', 'tokens', 'profile_of', '{"account":"alice"}', ok=False)
    first = re.match(needs_user, told.stderr.strip())
    check(told.returncode != 0 and first is not None,
          'with no view to present, the caller is told at once: needs-user, the app and a request')
    # (New plugins for the view: a session that was running holds the
    # user's decisions as it read them, and would not list a request that
    # another run of the program made since.)
    bob.new_session()
    screen = bob.headless('until:Waiting_for_your_decision dump r until:asks_to_read_profiles a until:tokens_may_read_profiles dump',
                          app='profiles', size='110x30')
    show('10. the request decided later, in Profiles itself (another run of the program)', screen.split('----\n')[0])
    check(profiles_lists(screen.split('----\n')[0])['waiting'] == ['tokens'] and 'tokens may read profiles' in screen,
          'Profiles lists what waits for a decision, the one request (the caller that asked again made no second); the user decides it there')
    again = bob.call('tokens', 'profile_of', {'account': 'alice'})
    check(again['display_name'] == 'Alice Liddell', 'and the caller, asking again, is answered: the permission is on record')
    # A DECISION NAMES ITS REQUEST, by the id the caller was told (what
    # Profiles' own page for one request sends, where no view is presented).
    # Taken back, tokens asks anew and is told another request. The id of
    # the request decided above decides nothing now; the id just told does.
    bob.call('profiles', 'revoke', {'app': 'tokens'})
    told = bob.psicl('call', 'tokens', 'profile_of', '{"account":"alice"}', ok=False)
    second = re.match(needs_user, told.stderr.strip())
    check(told.returncode != 0 and second is not None and second.group(1) != first.group(1),
          'taken back, the app asks anew: the caller is told another request')
    over = bob.psicl('call', 'profiles', 'answer_request', json.dumps({'id': first.group(1), 'allow': True}), ok=False)
    still = bob.psicl('call', 'tokens', 'profile_of', '{"account":"alice"}', ok=False)
    check(over.returncode != 0 and 'not waiting any more' in over.stderr and still.returncode != 0 and re.match(needs_user, still.stderr.strip()),
          'a decision that names the request decided before is refused, and decides nothing: the app is still not answered')
    bob.call('profiles', 'answer_request', {'id': second.group(1), 'allow': True})
    again = bob.call('tokens', 'profile_of', {'account': 'alice'})
    check(again['display_name'] == 'Alice Liddell', 'the decision that names the request the caller was told is taken: asking again, it is answered')

    # Who may reach what.
    direct = bob.call('profiles', 'profile', {'account': 'alice'})
    check(direct['display_name'] == 'Alice Liddell' and direct['bio'], 'Profiles\' own view reads without being asked about')
    stolen = bob.psicl('call', 'shop', 'relay', '{"to":"profiles"}', ok=False)
    check(stolen.returncode != 0, 'another app\'s plugin cannot decide for the user (answer_request is Profiles\' own view\'s)')
    # What waited is accepted, for the phases after this one.
    b = bob.session()
    for edge in b.call('waiting', PAGE)['edges']:
        if edge['node']['incoming']:
            b.call('accept', {'token': edge['node']['token_id'], 'creditor': edge['node']['creditor'], 'tag': edge['node']['tag'], 'memo': ''})
    b.close()
    alice.call('profiles', 'grant', {'app': 'tokens'})


def c5_terminal(alice, bob, token):
    print('C5: the terminal wallet, every screen')
    # Waiting: a transfer to alice waits (she has not said PSI may arrive).
    b = bob.session()
    for memo in ['one', 'two']:
        b.call('send', {'token': 1, 'to': 'alice', 'amount': '1', 'memo': memo, 'require_ack': True})
    # (Her own payments to the shop wait too, and are listed first.)
    screen = alice.headless(n('until:PSI 2 until:WAITS dump Down Down a until:Accepted_1.0000_PSI_from_@bob'))
    check('@bob sent you' in screen.split('----\n')[0] and 'You sent @shop' in screen.split('----\n')[0], 'Waiting: bob\'s transfers, waiting for alice')
    check(n('Accepted 1.0000 PSI from @bob: applied in block') in screen, 'a accepts the one selected')
    screen = alice.headless(n('until:PSI 2 until:WAITS Down Down d until:Declined;'))
    check(n('Declined; 1.0000 PSI was sent back to @bob') in screen, 'd declines the other')
    a = alice.session()
    a.call('send', {'token': 1, 'to': 'bob', 'amount': '1', 'memo': 'held', 'require_ack': True})
    a.close()
    screen = alice.headless(n('until:PSI 2 until:WAITS a until:c_takes_it_back c until:Cancelled;'))
    check(n('Cancelled; 1.0000 PSI is back in your balance') in screen, 'c takes back what alice sent (and a says it is not hers to accept)')
    b.close()

    # The Issuer screen; a second token, made by its form.
    screen = alice.headless(n('until:PSI 5 until:alice.gold dump'))
    check('alice.gold' in screen and 'RECALLABLE' in screen and 'HOLDERS' in screen, 'Issuer: the tokens alice issues')
    # (A name nobody has: a run with --from comes here more than once.)
    import random
    dog = 'd' + ''.join(random.choice('abcdefghijklmnopqrstuvwxyz') for _ in range(4))
    # (The form of a new token asks its name first: what its issuer calls it.)
    DOG = 'alice.n' + dog
    screen = alice.headless(n('until:PSI 5 until:alice.gold n text:n%s Tab text:0 Tab text:1000 Enter until:%s_created') % (dog, DOG), size='110x40')
    check('%s created' % DOG in screen, 'n makes a token (a form): it is called by its issuer\'s name of it, %s' % DOG)

    # An icon from a file the user names: the client reads it for the view.
    # (Beside the chain. The path is typed into the terminal, where `_` is the space key.)
    icon = CHAIN + '-icon.png'
    check('_' not in icon and ' ' not in icon, 'the icon\'s path (%s) can be typed: no `_`, no blank in the chain\'s path' % icon)
    open(icon, 'wb').write(b'\x89PNG\r\n\x1a\n' + b'1' * 64)
    screen = alice.headless(n('until:PSI : text:icon_%s_%s Enter until:Icon_set_for_%s') % (DOG, icon, DOG), yes=True)
    check('Icon set for %s (72 bytes)' % DOG in screen, ':icon <token> <file>: the client reads the file, the wallet sets it')
    screen = alice.headless(n('until:PSI : text:icon_%s_/etc/nosuchfile.png Enter until:nosuchfile') % DOG)
    check('No such file' in screen, 'a file that is not there is said so')
    os.remove(icon)

    # Permissions.
    screen = alice.headless(n('until:PSI 6 until:shop dump x until:shop_may_no_longer_take_PSI'))
    check('shop' in screen.split('----\n')[0] and 'EACH PAYMENT' in screen, 'Permissions: what shop may take')
    check(n('shop may no longer take PSI') in screen, 'x takes it back')
    keys = '6 until:No_app_may a text:shop Tab text:#1 Tab text:1 Tab text:3 Tab text:7 Enter until:shop_may_take'
    screen = alice.headless(n('until:PSI ') + keys)
    check(n('@shop may take up to 1.0000 PSI a payment, 3.0000 in any 7 days') in screen, 'a allows an app (a form)')



def c6_shell(alice):
    print('C6: psicl as a shell for all of a user\'s apps')
    listed = alice.psicl('apps')
    check('tokens' in listed and 'yes: psicl tokens' in listed and 'nft' in listed, '`psicl apps`: tokens has a plugin and a view; nft a plugin')

    def later():
        time.sleep(6)
        give('alice', 30000)
    threading.Thread(target=later, daemon=True).start()
    # (The landing app draws its cards as their answers come: the screen is looked at once the account's line and the last card are there.)
    keys = n('until:Your_apps until:signed_in_as_alice until:Invite dump 1 until:PSI F1 until:live_in_the_background dump until:You_received dump 1 until:Held_for_you dump')
    screen = alice.headless(keys, app=None)
    parts = screen.split('----\n')
    check('Your apps' in parts[0] and '1  Wallet' in parts[0] and 'signed in as alice' in parts[0], 'no app named: the home screen, with the apps that have a view: %r' % parts[0][:1200])
    # (The home screen is an app of its own now, `www`: C9.)
    check('www' in parts[0].splitlines()[0], 'psicl\'s bar names the landing app: %r' % parts[0].splitlines()[0])
    check('open, live in the background' in parts[1], 'F1: back at home, the wallet stays live behind it')
    bar = parts[2].splitlines()[0]
    check(n('✉ tokens: You received 3.0000 PSI from prod') in bar, 'what its plugin says in the background is a notice on psicl\'s frame: ' + bar.strip()[-60:])
    check('Held for you' in parts[3] and '✉' not in parts[3].splitlines()[0], 'back in the wallet (the same instance), the notice is gone')

    # Another account of the vault: one user per broker, so a new session.
    carla = alice.psicl('key', 'generate', 'carla')
    path = alice.home + '/carla.pub'
    open(path, 'w').write(carla.strip() + '\n')
    psibase('create', '-k', path, 'carla')
    # (The home screen is the landing app's: `s` leads to the sign-in screen, which lists the accounts whose key
    # is in this terminal's vault; choosing one asks for that key's passphrase, typed there.)
    keys = 'until:another_account s until:its_key_is_in dump Down Enter until:The_passphrase_of_the_key_`carla` text:%s Enter wait:4000' % PASSPHRASE.replace(' ', '_')
    result = alice.psicl('open', '--headless', '--keys', keys, ok=False)
    listed = [line for line in result.stdout.splitlines() if 'its key is in this terminal\'s vault' in line]
    check(listed and all(line.replace('▸', ' ').split()[0] == 'carla' for line in listed), 's: the sign-in screen lists who else could sign in, and nobody else: %r' % listed)
    check('alice is signed in at this terminal; signing in as another account ends that session' in result.stdout, 'and says that it ends alice\'s session')
    check(result.returncode == 0 and 'signed in as carla' in result.stderr, 'chosen, with its key\'s passphrase: the session ends and another begins, as carla')
    check('carla on' in alice.psicl('whoami'), 'whoami: carla')
    check(alice.call('echo', 'who')['user'] == 'carla', 'and every plugin is told carla at its start')
    result = alice.psicl('open', '--headless', '--keys', 'until:signed_in_as_carla o', ok=False)
    check('signed out' in result.stderr and 'nobody' in alice.psicl('whoami'), 'o signs out')
    alice.psicl('login', 'alice')
    check(alice.call('echo', 'who')['user'] == 'alice', 'alice again')


def wif_key():
    """A new secp256k1 key in WIF (compressed), made here: base58check."""
    import hashlib
    import secrets
    payload = b'\x80' + secrets.token_bytes(32) + b'\x01'
    data = payload + hashlib.sha256(hashlib.sha256(payload).digest()).digest()[:4]
    digits = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'
    number, text = int.from_bytes(data, 'big'), ''
    while number:
        number, digit = divmod(number, 58)
        text = digits[digit] + text
    return text


def v2_key_types(alice):
    print('V2: the vault takes the key types the chain accepts: a secp256k1 key as WIF and as PEM, besides P-256')
    kay = User('kay')
    wif = wif_key()
    path = kay.home + '/kay.wif'
    open(path, 'w').write(wif + '\n')
    public = kay.psicl('key', 'import', path, '--name', 'kay')
    check('BEGIN PUBLIC KEY' in public, 'key import: a secp256k1 key in WIF is taken; its public key is given')
    open(kay.home + '/kay.pub', 'w').write(public.strip() + '\n')
    psibase('create', '-k', kay.home + '/kay.pub', 'kay')
    welcome('kay')
    out = kay.psicl('login', 'kay')
    check('signed in as kay' in out, 'the node takes the sign-in it signed: the claim names the key as the account stores it')
    # (kay's own PSI: it accepts the token and claims the welcome payment.)
    kay.claim_welcome()
    receipt = kay.call('tokens', 'send', {'token': 1, 'to': 'alice', 'amount': '1', 'memo': 'k1', 'require_ack': False})
    check(len(receipt['transaction']) == 64, 'and a transaction signed with it is applied')
    check(kay.export('kay').strip() == wif and kay.export('kay', '--wif').strip() == wif,
          'key export: out as it came in, and as WIF')
    pem = kay.export('kay', '--pem')
    check('BEGIN PRIVATE KEY' in pem, 'key export --pem: the same key as a PKCS #8 PEM document')
    open(kay.home + '/kay.pem', 'w').write(pem)
    again = kay.psicl('key', 'import', kay.home + '/kay.pem', '--name', 'kay-pem')
    check(again.strip() == public.strip(), 'key import: that PEM file is the same key, with the same public key bytes')
    check(kay.export('kay-pem', '--wif').strip() == wif, 'and goes out as the same WIF')
    # The psibase tool reads what psicl wrote, and psicl what the tool writes.
    for form in ('kay.pem', 'kay.wif'):
        action = [{'sender': 'kay', 'service': 'profiles', 'method': 'setProfile', 'data': {'display_name': form, 'bio': ''}}]
        pushed = subprocess.run([PSIBASE, 'push', '-s', kay.home + '/' + form, '-', *API], input=json.dumps(action), capture_output=True, text=True)
        check(pushed.returncode == 0, 'the psibase tool signs kay\'s transaction with %s as psicl wrote it: the same key, the same claim %s'
              % (form, pushed.stderr.strip()[-80:]))
    # A P-256 key, as before: PEM out and in; and no WIF form.
    p256 = alice.export('alice', '--pem')
    check('BEGIN PRIVATE KEY' in p256, 'a P-256 key goes out as PEM')
    refused = alice.export('alice', '--wif', ok=False)
    check(refused.returncode != 0 and 'only a secp256k1 key has a WIF form' in refused.stderr, 'and has no WIF form, which is said')
    lock_keys(kay.env)


def c7_refused(alice):
    print('C7: a query the node refuses is said, not waited on forever; the plugin\'s next one is held for the person\'s next moment in the app, and no timer asks for it')
    env = alice.env
    HELD = 'tokens: its subscription is held until a moment in it that comes after the wait'
    PASSED = 'tokens: its held subscription is passed on'

    def held(count):
        """Whether the log comes to say `count` holds of the wallet's subscriptions (looked for up to 20 s)."""
        end = time.time() + 20
        while log_of(alice).count(HELD) < count and time.time() < end:
            time.sleep(0.2)
        return log_of(alice).count(HELD) == count

    def one_is_held(was_held, was_passed):
        """Whether the log comes to say ONE MORE hold of the wallet's subscriptions than holds passed on, counted
        from `was_held` and `was_passed` (looked for up to 20 s): the plugin's last subscription is held now, and
        no other. HOWEVER LONG THE COMMANDS BEFORE TOOK: a command is itself a moment, so one that begins after
        the wait passes the held one on, and where the node refuses that one too the next is held (two holds, one
        passed on)."""
        def more():
            log = log_of(alice)
            return (log.count(HELD) - was_held) - (log.count(PASSED) - was_passed)
        end = time.time() + 20
        while more() < 1 and time.time() < end:
            time.sleep(0.2)
        return more() == 1

    def acts_until_passed(s, count):
        """THE PERSON'S COMMANDS IN THE APP, one after another (up to 30 s), until the log says `count` held
        subscriptions were passed on: a command inside the wait passes nothing on, and the first after it does.
        Whether it came to exactly that many."""
        end = time.time() + 30
        while log_of(alice).count(PASSED) < count and time.time() < end:
            s.call('summary')
            time.sleep(0.2)
        return log_of(alice).count(PASSED) == count

    # The next two subscriptions of tokens are sent with a query its
    # service does not answer (a hook of psicl's, for this).
    alice.env = dict(env, PSICL_BREAK_QUERY='tokens:2')
    try:
        was_held, was_passed = log_of(alice).count(HELD), log_of(alice).count(PASSED)
        s = alice.session()
        started = time.time()
        summary = s.call('summary')
        check(summary['status'] == 'failed' and summary['reason'],
              'summary answers, and says so: failed, with the node\'s word: ' + summary['reason'][:70])
        error = s.fails('balances', PAGE)
        check(error and error.startswith('refused:'), 'a read that needs the first answer fails, with the kind `refused`')
        check(time.time() - started < 20, 'at once, not after a timeout')
        # THE PLUGIN ASKED AGAIN AT ONCE, AND THAT ONE IS HELD. (Not counted as "one hold in all": `balances`
        # above is a moment too, and on a slow run it comes after the wait.)
        check(one_is_held(was_held, was_passed), 'the plugin\'s next subscription is held, once: no spin')
        # THE PERSON'S NEXT COMMAND IN THE APP AFTER THE WAIT (2 s) is a moment: the one held is asked for with it.
        # It is the second of the two the service refuses, so the plugin's next is held again (its wait: 4 s).
        check(acts_until_passed(s, was_passed + 1) and held(was_held + 2),
              'a command of the person\'s after the wait passes it on, once; refused again, the next one is held again')
        check(acts_until_passed(s, was_passed + 2), 'and a command after that wait passes the third on')
        s.wait('synced', 60)
        check(s.call('summary')['status'] == 'live' and balance_of(s) is not None,
              'the node answered it: live after %.0f s, and reads answer' % (time.time() - started))
        check(log_of(alice).count(HELD) == was_held + 2 and log_of(alice).count(PASSED) == was_passed + 2,
              'held twice and passed on twice in all: the node was asked three times, as often as the plugin asked and no more')
        s.close()
    finally:
        alice.env = env
    # An answer that cannot be READ (the service answers, and not what the plugin's query was compiled for: a
    # hook of psicl's keeps the compiled reading for the broken query) comes to nothing in the same way: the
    # plugin, which asks again at once, is held in the same way.
    alice.new_session()
    alice.env = dict(env, PSICL_BREAK_QUERY='tokens:2:compiled')
    try:
        was_held, was_passed = log_of(alice).count(HELD), log_of(alice).count(PASSED)
        s = alice.session()
        started = time.time()
        error = s.fails('balances', PAGE)
        check(error and error.startswith('refused:') and 'cannot be read' in error, 'an answer that cannot be read with the schema held: the read fails, kind `refused`: ' + (error or '')[:90])
        check(held(was_held + 1), 'the plugin asked again at once, and that one is held, once: an unreadable answer is not asked for again as fast as the plugin asks')
        check(acts_until_passed(s, was_passed + 1) and held(was_held + 2),
              'a command of the person\'s after the wait passes it on, once; unreadable again, the next one is held again')
        check(acts_until_passed(s, was_passed + 2), 'and a command after that wait passes the third on')
        s.wait('synced', 60)
        check(s.call('summary')['status'] == 'live', 'an answer could be read: live after %.0f s' % (time.time() - started))
        s.close()
    finally:
        alice.env = env
    # On a terminal: the wallet says that it cannot be read; the person's next key in the wallet after the wait
    # has it asked for. (The one `wait:` is the host's own rule, on the terminal's own clock: a key passes a
    # held subscription on 2 s after the one before it came to nothing. Nothing of another process is waited for.)
    screen = None
    alice.env = dict(env, PSICL_BREAK_QUERY='tokens:1')
    try:
        screen = alice.headless(n('until:cannot_be_read_now dump wait:2500 1 until:head_block until:PSI dump'), size='110x30')
    finally:
        alice.env = env
    parts = screen.split('----\n')
    check('cannot be read now: ' in parts[0] and 'The network did not answer the wallet' in parts[0], 'the terminal wallet says the wallet cannot be read, and why')
    check(shows_net(parts[1]) and 'Live · head block' in parts[1], 'and shows it when the person pressed a key after the wait and the node answered')


def c8_module_changed(alice):
    print('C8: a running instance learns that its module changed, and is started again')
    work = tempfile.mkdtemp(prefix='psicl-module-')
    # (An app's modules are at client/client-plugin.wasm and cli/cli.wasm of its directory.)
    for name in ('client/client-plugin.wasm', 'cli/cli.wasm'):
        os.makedirs(os.path.dirname(work + '/' + name), exist_ok=True)
        shutil.copy(DEV + '/' + name, work + '/' + name)
    env, dev = alice.env, alice.dev
    alice.env = dict(env, PSICL_MODULE_CHECK_MS='1000')
    alice.dev = dev + ['--dev', 'tokens=' + work]

    def change(tag):
        # The same module with a custom section more: other bytes, another hash.
        payload = b'\x05psicl' + tag
        with open(work + '/client/client-plugin.wasm', 'ab') as out:
            out.write(b'\x00' + bytes([len(payload)]) + payload)

    def later():
        time.sleep(6)
        change(b'one')
    try:
        threading.Thread(target=later, daemon=True).start()
        screen = alice.headless(n('until:PSI dump until:was_updated_on_the_network until:PSI dump'), size='130x30')
        parts = screen.split('----\n')
        check('was updated' not in parts[0] and 'tokens was updated on the network' in parts[1].splitlines()[0],
              'the terminal says on its frame that the wallet was updated and started again')
        check(shows_net(parts[1]) and 'Live · head block' in parts[1], 'and the new instance rebuilt what it shows from the node')
        check('tokens: its client plugin changed on the network: it is started again' in log_of(alice), 'psicl compared the module with what it started (every second here)')
        s = alice.session('tokens')
        s.call('send', {'token': 1, 'to': 'bob', 'amount': '0.0001', 'memo': 'before', 'require_ack': False})
        check(len(s.call('requests', PAGE)['edges']) == 1, 'a session: one command on the instance\'s record (a transient table)')
        change(b'two')
        deadline = time.time() + 20
        while time.time() < deadline and len(s.call('requests', PAGE)['edges']) != 0:
            time.sleep(0.5)
        check(s.call('requests', PAGE)['edges'] == [] and s.call('summary')['status'] == 'live',
              'the module changed again: a new instance (its transient tables are new), live')
        s.close()
    finally:
        alice.env, alice.dev = env, dev


LANDING = os.environ.get('PSICL_LANDING_SCREENS', CHAIN + '-landing-screens.txt')


def landing(title, text):
    with open(LANDING, 'a') as out:
        out.write('=== %s ===\n%s\n' % (title, text.rstrip('\n')))


def c9_landing(alice, bob):
    print('C9: the landing page is an app (www); signing in is the client\'s own screen')
    import re
    open(LANDING, 'w').close()
    dev = alice.dev
    alice.dev = dev + ['--dev', 'www=' + APPS + '/www']
    try:
        # Signed out: the network, its head ticking, the two actions.
        alice.psicl('logout')
        screen = alice.headless('until:Create_an_account until:block_# dump wait:2500 dump', app=None, size='110x30')
        parts = screen.split('----\n')
        landing('1. signed out: the landing page', parts[0])
        blocks = [int(re.search(r'block #(\d+)', part).group(1)) for part in parts[:2]]
        check('www │ not signed in' in parts[0].splitlines()[0] and HOSTNAME in parts[0] and 'a psibase network' in parts[0],
              'no app named, nobody signed in: the landing page (the app www), with the network')
        check(blocks[1] > blocks[0], 'its head block ticks, with no account: #%d, then #%d' % tuple(blocks))
        # (The wallet is listed by the name the page gives it and what its own plugin says to nobody signed in.
        # This looked for the word "tokens", which only the Symbols app's card had: "Names for tokens".)
        check('▸ Sign in' in parts[0] and 'Create an account' in parts[0] and 'Apps on this network' in parts[0]
              and re.search(r'1  Wallet\n\s+Sign in to see what you hold', parts[0]) is not None,
              'the two actions, and the apps there are')

        # Sign in: the client's own screen. alice's key is in the vault,
        # locked (its process is ended): the client asks for the passphrase.
        # (On the way: the browser sign-in shows its link at once, with no
        # passphrase asked for or given; Esc, and then alice's key, which
        # is under a passphrase that was typed: asked for as before.)
        alice.lock_keys()
        env = alice.env
        alice.env = {k: v for k, v in env.items() if k != 'PSICL_PASSPHRASE'}
        try:
            keys = ('until:Create_an_account Enter until:Sign_in_with_your_browser dump Enter until:Which_account Esc Down Enter '
                    'until:The_passphrase_of_the_key dump text:wrong Enter until:Try_again text:%s Enter' % PASSPHRASE.replace(' ', '_'))
            result = alice.psicl('open', '--headless', '--size', '110x30', '--keys', keys, ok=False)
        finally:
            alice.env = env
        parts = result.stdout.split('----\n')
        landing('2. the client\'s own sign-in screen', parts[0])
        landing('3. the passphrase of a key in the vault', parts[1])
        check('sign in │' in parts[0].splitlines()[0] and 'Sign in with your browser' in parts[0] and 'alice' in parts[0] and 'I have a key file' in parts[0],
              'Sign in: psicl\'s own screen (the frame says so), with the ways in')
        check('The passphrase of the key `alice`' in parts[1], 'a key in the vault that is locked: its passphrase is asked by the client')
        check(result.returncode == 0 and 'signed in as alice' in result.stderr and 'alice on' in alice.psicl('whoami'),
              'a wrong passphrase is said and asked again; the right one signs in: the session ends and alice\'s begins')

        # Signed in: the apps as cards; the wallet's card is live.
        s = alice.session()
        before = balance_of(s)
        s.close()
        after = '%.4f' % (float(before) + 2)
        b = bob.session()

        def later():
            time.sleep(8)
            b.call('send', {'token': 1, 'to': 'alice', 'amount': '2', 'memo': 'for the card', 'require_ack': False})
        threading.Thread(target=later, daemon=True).start()
        keys = n('until:Your_apps until:%s_PSI dump until:%s_PSI dump Enter until:Held_for_you dump F1 until:Your_apps dump') % (before, after)
        screen = alice.headless(keys, app=None, size='110x30')
        b.close()
        parts = screen.split('----\n')
        landing('4. signed in: the apps as cards', parts[0])
        landing('5. bob sent 2 PSI: the wallet\'s card changed', parts[1])
        check('www │ alice' in parts[0].splitlines()[0] and 'signed in as alice' in parts[0] and 'Your apps' in parts[0] and 'Sign in' not in parts[0],
              'signed in: the landing page shows alice\'s apps')
        # (Profile's number is its place in the one list of apps among those shown: not looked at here.)
        check('1  Wallet' in parts[0] and before + n(' PSI') in parts[0] and re.search(r'\d  Profile', parts[0]) is not None,
              'each app as its own client plugin describes itself (card): the wallet says %s PSI' % before)
        check(after + n(' PSI') in parts[1], 'a transfer from bob changes the wallet\'s card while it is shown: %s PSI' % after)
        check('tokens │ alice' in parts[2].splitlines()[0] and '^G home' in parts[2], 'Enter opens the app (the view asked the client); the frame says where one is')
        check('www │ alice' in parts[3].splitlines()[0] and 'open, live in the background' in parts[3], 'F1 comes back to the landing page; the wallet stays live behind it')

        # Sign out: back to the signed-out page.
        result = alice.psicl('open', '--headless', '--keys', 'until:Your_apps o', ok=False)
        check('signed out' in result.stderr and 'nobody' in alice.psicl('whoami'), 'o signs out (the view asks the client)')
        screen = alice.headless('until:Create_an_account dump', app=None, size='110x30')
        check('▸ Sign in' in screen and 'Your apps' not in screen, 'and the landing page is the signed-out one again')

        # A key file that is not the account's: refused, in words; the key
        # does not stay in the vault under that name.
        wrong = alice.home + '/wrong.wif'
        open(wrong, 'w').write(wif_key() + '\n')
        keys = ('until:Create_an_account Enter until:I_have_a_key_file Down Down Down Down Down Down Enter until:Key_file dump '
                'text:bob Tab text:%s Tab text:pw Enter until:is_not_bob dump' % wrong)
        screen = alice.headless(keys, app=None, size='110x30')
        parts = screen.split('----\n')
        landing('6. a key file', parts[0])
        landing('7. a key that is not the account\'s', parts[1])
        check('This key is not bob\'s key on this network' in parts[1] and 'Nothing was signed in' in parts[1],
              'a key file that is not the account\'s key: refused, saying so')
        check('bob' not in alice.psicl('key', 'list').split() and 'nobody' in alice.psicl('whoami'), 'nothing was signed in, and the key is not kept as bob\'s')
        keys = ('until:Create_an_account Enter until:I_have_a_key_file Down Down Down Down Down Down Enter until:Key_file '
                'text:nosuchacct Tab text:%s Tab text:pw Enter until:nosuchacct dump' % wrong)
        screen = alice.headless(keys + ' wait:1500 dump', app=None, size='110x30')
        check('There is no account `nosuchacct` on this network' in screen, 'an account that does not exist: said')
    finally:
        alice.dev = dev
        alice.psicl('login', 'alice')


def c10_browser_sign_in(alice):
    """Signing in through the browser: sign_in_phase.py, with cli_login_page.py as the page."""
    sys.path.insert(0, HERE)
    import sign_in_phase
    sign_in_phase.c10_browser_sign_in(sys.modules[__name__], alice)


def c12_navigation(alice):
    print('C12: the way home is the client\'s; Esc is back; pointing is a key')
    www = ['--dev', 'www=' + APPS + '/www']
    dev = alice.dev
    alice.dev = dev + www
    try:
        # From the landing page into the wallet (a press on its card), Ctrl-G
        # home, F1 back to the wallet, a press on the bar's `psicl` home again.
        # (The wallet's card is waited for by what it says: alice's balance, as C9 waits for it. The
        # label alone is no mark of it on this page: "psi" is in "a psibase network" too.)
        s = alice.session()
        held = balance_of(s)
        s.close()
        screen = alice.headless(n('until:Your_apps until:%s_PSI clickon:Wallet until:Held_for_you dump Ctrl-G until:Your_apps dump '
                                'F1 until:Held_for_you dump clickon:psicl until:Your_apps dump') % held, app=None, size='110x30')
        parts = screen.split('----\n')
        check('Held for you' in parts[0] and 'tokens │ alice' in parts[0].splitlines()[0], 'a press on the wallet\'s card opens the wallet (the card is a hit region for its number)')
        check('Esc back  F1 or ^G home' in parts[0].splitlines()[-1], 'the bar says the way back and the way home')
        check('Your apps' in parts[1] and 'F1 back to tokens' in parts[1].splitlines()[-1], 'Ctrl-G: home; the bar says F1 goes back to the wallet')
        check('Held for you' in parts[2], 'F1 at home: back to the app the user came from')
        check('Your apps' in parts[3], 'a press on the bar\'s `psicl` is the home key')
        # Esc: back one level inside the wallet, and at its top level out to the landing page.
        screen = alice.headless('until:Your_apps 1 until:Held_for_you 6 until:EACH_PAYMENT a until:Let_an_app dump Esc gone:Let_an_app dump '
                                'Esc until:Your_apps dump', app=None, size='110x30')
        parts = screen.split('----\n')
        check('Let an app take payments' in parts[0] and 'Let an app take payments' not in parts[1] and 'EACH PAYMENT' in parts[1],
              'Esc in a form: back one level, still in the wallet')
        check('Your apps' in parts[2], 'Esc at the wallet\'s top level: the landing page')
        check('F1 back to tokens' in parts[2].splitlines()[-1], 'and F1 there goes back to the app just left')
        # A tab is a hit region: a press on it is its number's key.
        screen = alice.headless('until:Your_apps 1 until:Held_for_you clickon:6_Permissions until:EACH_PAYMENT dump clickon:1_Balances until:Held_for_you dump',
                                app=None, size='110x30')
        check('EACH PAYMENT' in screen.split('----\n')[0] and 'Held for you' in screen.split('----\n')[1], 'a press on a tab of the wallet shows that screen')
        # The account on the bar opens the client's own sign-in screen.
        screen = alice.headless('until:Your_apps clickon:alice_@ until:Sign_in_with_your_browser dump Esc', app=None, size='110x30')
        check('sign in │' in screen.splitlines()[0], 'a press on the account in the bar: the client\'s sign-in screen')
        # Rows can be pointed at: the sign-in screen's (the client's own), and a list's in the wallet.
        screen = alice.headless('until:Your_apps clickon:alice_@ until:Sign_in_with_your_browser clickon:I_have_a_key_file until:Key_file dump Esc Esc',
                                app=None, size='110x30')
        check('Key file' in screen, 'a press on a row of the sign-in screen chooses it')
        # (alice.gold's row is not the selected one when the list opens: the network token's is, and one press on that opens it.)
        screen = alice.headless('until:Your_apps 1 until:Held_for_you until:alice.gold clickon:alice.gold wait:600 dump clickon:alice.gold until:What_others_send dump Esc', app=None, size='110x30')
        parts = screen.split('----\n')
        check('Held for you' in parts[0] and 'What others send' not in parts[0] and 'What others send' in parts[1] and 'alice.gold' in parts[1],
              'a press on a row of the wallet selects it, a second opens the token (the row is a hit region: `row:N`)')
    finally:
        alice.dev = dev
    # A view that swallows Esc cannot keep the user in: the shop's test
    # view does nothing with it; the second Esc is the client's.
    alice.dev = dev + www
    try:
        screen = alice.headless('until:Your_apps clickon:shop until:The_shop Esc wait:300 dump Esc until:Your_apps dump', app=None, size='110x30')
        parts = screen.split('----\n')
        check('The shop' in parts[0] and 'Your apps' in parts[1], 'a view that does nothing with Esc is left by the client at the second')
    finally:
        alice.dev = dev


def c13_sub_accounts(alice):
    print('C13: sub-accounts: an amount set apart under a name, held by the user for themselves (tokens escrows alice.alice.<type>.<tag>)')

    # THE NAME IS THE TAG: the tag is the name's 64-bit code, the same code
    # a token's name has (psio::compress_name::name_to_number). The codes
    # of the names this chapter uses, from that coder.
    CODES = {'bare': 8432570, 'gift': 9232819, 'rent': 12590877}
    # A tag that is no name's code (and past what a JSON number holds exactly).
    NUMBERED = 17293822569102704647

    def tag_of(name):
        return CODES[name]

    def own(kind=0, tag=0):
        """An address as the service's action takes it: the tag in decimal digits, 0 for none."""
        return {'trustee': 'alice', 'beneficiary': 'alice', 'kind': kind, 'tag': str(tag)}

    pem = alice.home + '/alice-sub.pem'
    open(pem, 'w').write(alice.export('alice', '--pem'))

    def raw(source, to, units):
        action = [{'sender': 'alice', 'service': 'tokens', 'method': 'transfer',
                   'data': {'token_id': 1, 'from': source, 'to': to, 'amount': {'value': units}, 'memo': 'raw', 'data': '', 'flags': 0, 'terms': 0}}]
        return subprocess.run([PSIBASE, 'push', '-s', pem, '-', *API], input=json.dumps(action), capture_output=True, text=True)

    w = alice.session('tokens')

    def subs():
        return {n['name']: n for n in (e['node'] for e in w.call('sub_accounts', {'page': {'first': 50}})['edges'])}

    def until_sub(name, amount, what):
        deadline = time.time() + 30
        while time.time() < deadline:
            got = subs().get(name)
            if (got or {}).get('amount') == amount or (amount is None and got is None):
                break
            time.sleep(0.4)
        got = subs().get(name)
        check((got is None) if amount is None else (got or {}).get('amount') == amount, what + ' (%s)' % (got or {}).get('amount'))
        return got

    # WITHOUT the user's offer for a type, the service still lets the user
    # open such an escrow, on terms 3 (the trustee and the beneficiary may
    # withdraw): it leaves in part, and is gone when empty. Shown with the
    # service itself (the wallet never makes one this way).
    bare = own(30, tag_of('bare'))
    check(raw(own(), bare, 30000).returncode == 0, 'the service: alice.alice.30.<tag> opens without an offer')
    part = raw(bare, own(), 10000)
    check(part.returncode == 0, 'the service: without the offer a PART can be taken out')
    check(raw(bare, own(), 20000).returncode == 0, 'the service: and the rest')

    # The wallet's sub-accounts: the offer (both may withdraw; keep at zero or not) and the first deposit, one transaction.
    spendable = float(balance_of(w))
    receipt = w.call('create_sub_account', {'token': 1, 'name': 'rent', 'amount': '10', 'keep_when_empty': True})
    check(len(receipt['transaction']) == 64, 'create_sub_account: one transaction')
    check('tokens.setOffer + tokens.transfer' in log_of(alice) or 'tokens.setoffer + tokens.transfer' in log_of(alice).lower(),
          'of two actions: what alice offers for the type, then the transfer that opens it')
    rent = until_sub('rent', '10.0000', 'sub_accounts lists rent with 10.0000')
    check(rent['named'] and rent['keep_when_empty'] and int(rent['tag']) == tag_of('rent') and rent['token'] == n('PSI'),
          'by its name; its tag is the name\'s code, a number (%s)' % rent['tag'])
    # What is typed is lower-cased: `Rent` is the sub-account rent.
    w.call('sub_deposit', {'token': 1, 'name': 'Rent', 'amount': '1'})
    until_sub('rent', '11.0000', 'a capital typed is read as small: Rent is rent')
    w.call('sub_withdraw', {'token': 1, 'name': 'rent', 'amount': '1'})
    until_sub('rent', '10.0000', 'and taken out again')
    until(w, '%.4f' % (spendable - 10), 'what is in it is out of the spendable balance')
    line = [e['node'] for e in w.call('balances', PAGE)['edges'] if e['node']['token']['id'] == 1][0]
    check(line['held_for_me'] == '10.0000', 'and counted as held for alice: %s (the service counts it as held for others too: %s; the wallet shows it once)'
          % (line['held_for_me'], line['held_for_others']))
    w.call('sub_deposit', {'token': 1, 'name': 'rent', 'amount': '5'})
    until_sub('rent', '15.0000', 'sub_deposit: 15.0000')
    w.call('sub_withdraw', {'token': 1, 'name': 'rent', 'amount': '4'})
    until_sub('rent', '11.0000', 'sub_withdraw of a PART: 11.0000 (the offer allows it)')
    w.call('create_sub_account', {'token': 1, 'name': 'trip', 'amount': '6', 'keep_when_empty': False})
    trip = until_sub('trip', '6.0000', 'a second one, not kept when empty')
    check(trip['keep_when_empty'] is False, 'said so in the list')
    w.call('sub_move', {'token': 1, 'from': 'rent', 'to': 'trip', 'amount': '1'})
    until_sub('trip', '7.0000', 'sub_move: from one sub-account to another')
    until_sub('rent', '10.0000', 'and out of the first')
    # One token's sub-accounts: the service's own list of exactly those
    # (`mine` within the token and the trustee), a page at a time.
    # (A page is of the service's rows, and an escrow alice holds for herself that is no sub-account is one of
    # them, left out by the wallet: a page may have fewer rows than were asked for, and none.)
    names, after, pages, last = [], None, 0, None
    while pages < 12:
        last = w.call('sub_accounts_of', {'token': 1, 'page': dict({'first': 1}, **({'after': after} if after else {}))})
        pages += 1
        check(len(last['edges']) <= 1, 'sub_accounts_of(1), first 1: at most one row a page')
        names += [e['node']['name'] for e in last['edges']]
        if not last['pageInfo']['hasNextPage']:
            break
        check(last['pageInfo']['endCursor'] != after, 'and a page that says more follow gives the place to go on from')
        after = last['pageInfo']['endCursor']
    check(sorted(names) == ['rent', 'trip'] and pages >= 2 and not last['pageInfo']['hasNextPage'] and last['block'] > 0,
          'a row a page, to the end: both, each once, and no more (%d pages, block %s): %s' % (pages, last['block'], names))
    check(w.call('sub_accounts_of', {'token': 2, 'page': {'first': 5}})['edges'] == [], 'of a token alice has none in: none')
    error = w.fails('sub_move', {'token': 1, 'from': 'rent', 'to': 'rent', 'amount': '1'})
    check(error and 'itself' in error, 'to itself is refused')
    error = w.fails('sub_deposit', {'token': 1, 'name': 'nosuch', 'amount': '1'})
    check(error and 'no sub-account called nosuch' in error, 'a name that is not one is refused')
    # Emptied: the one not kept is gone, the kept one stays at 0.
    w.call('sub_withdraw', {'token': 1, 'name': 'trip', 'amount': '7'})
    until_sub('trip', None, 'emptied, the one not kept is gone')
    w.call('sub_withdraw', {'token': 1, 'name': 'rent', 'amount': '10'})
    until_sub('rent', '0.0000', 'emptied, the kept one stays at 0.0000 (no action of the service removes it)')
    w.call('sub_deposit', {'token': 1, 'name': 'trip', 'amount': '2'})
    until_sub('trip', '2.0000', 'the one that was gone is made again by putting in (this device remembers its type)')
    # What is no name is refused in words, and nothing is sent: a space
    # inside, another script, a digit first, 19 characters; and a name of
    # the right shape whose code needs more than 64 bits.
    not_a_name = '1 to 18 lower-case letters, digits and hyphens, starting with a letter'
    for name, why in (('two words', not_a_name), ('ééé', not_a_name), ('1st', not_a_name), ('a' * 19, not_a_name),
                      ('q9q9q9q9q9q9q9q9q9', 'too long to store')):
        error = w.fails('create_sub_account', {'token': 1, 'name': name, 'amount': '1', 'keep_when_empty': False})
        check(error and "a sub-account's name" in error and why in error, 'the name %r is refused in words: %s' % (name, (error or '')[:70]))
    check(sorted(subs()) == ['rent', 'trip'], 'and none of them was made')
    # One made elsewhere (another device, which this one never heard of):
    # its name is read back from the ledger, with nothing kept here.
    check(raw(own(), own(16, tag_of('gift')), 30000).returncode == 0, 'a sub-account made elsewhere, by its tag')
    gift = until_sub('gift', '3.0000', 'made elsewhere, it is listed here BY ITS NAME, read from the chain')
    check(gift and gift['named'] and int(gift['tag']) == tag_of('gift'), 'named, with no word of this device')
    w.call('sub_withdraw', {'token': 1, 'name': 'gift', 'amount': '1'})
    until_sub('gift', '2.0000', 'and used by that name')
    # One whose tag is NO NAME'S CODE (made by something other than the
    # wallet) is listed by its tag's number, in decimal digits, whole.
    check(raw(own(), own(16, NUMBERED), 20000).returncode == 0, 'an escrow of alice\'s own under a tag that is no name')
    deadline = time.time() + 30
    while time.time() < deadline and not any(not n['named'] for n in subs().values()):
        time.sleep(0.4)
    unnamed = [n for n in subs().values() if not n['named']]
    check(len(unnamed) == 1 and unnamed[0]['amount'] == '2.0000' and int(unnamed[0]['tag']) == NUMBERED and unnamed[0]['name'] == str(NUMBERED),
          'is listed by its tag\'s decimal number (%s), exact above 2^53, and said not to be a name' % (unnamed and unnamed[0]['name']))
    check(raw(own(16, NUMBERED), own(), 20000).returncode == 0, 'and it is emptied as it was made, by the service\'s action')
    # The offer itself, for a type of the user's own.
    check(len(w.call('set_offer', {'token': 1, 'kind': 40, 'terms': 35})['transaction']) == 64, 'set_offer: what the user offers for a type of their own')
    error = w.fails('set_offer', {'token': 1, 'kind': 2, 'terms': 35})
    check(error and '16 or more' in error, 'not for the service\'s own types')
    w.close()
    # The terminal: screen 7.
    # (`w` takes out of the row that is selected: gift's is pointed at first, since the list begins with the
    # sub-account whose tag is a number, which sorts before every name and holds nothing to take out.)
    screen = alice.headless(n('until:PSI 7 until:SUB-ACCOUNT dump n text:spare Tab text:#1 Tab text:1.5 Tab text:n Enter until:The_sub-account_spare dump '
                            'clickon:gift wait:600 w until:Out_of_the_sub-account Esc'), size='120x30')
    parts = screen.split('----\n')
    show('SUB1. the Sub-accounts screen', parts[0])
    check('7 Sub-accounts' in parts[0] and 'rent' in parts[0] and 'stays when empty' in parts[0] and 'gift' in parts[0],
          'the Sub-accounts screen lists them, and which stay when empty')
    check(n('The sub-account spare holds 1.5000 PSI') in parts[1], 'n makes one (a form)')


def c21_payment_requests(alice, bob):
    print('C21: an app asks the wallet to move the user\'s tokens into ITS transaction; the wallet\'s own view takes the decision')
    # The asking app is the echo test plugin and its view served as the app
    # `nft`: an app whose service has an action anybody may send (`mint`),
    # so that the ONE transaction (the wallet's transfer, the asker's own
    # action) is applied by the chain and not only signed.
    saved = [(user, user.dev) for user in (alice, bob)]
    for user in (alice, bob):
        user.new_session()
        user.dev = asker_dev(user)
    try:
        payment_requests(alice, bob)
    finally:
        for user, dev in saved:
            user.new_session()
            user.dev = dev


def asker_dev(user):
    """The user's `--dev` words with the app `nft` served by the echo test
    plugin and its view (made once, beside the chain)."""
    asker = CHAIN + '-asker/nft'
    if not os.path.exists(asker + '/cli/cli.wasm'):
        for module in ('client/client-plugin.wasm', 'cli/cli.wasm'):
            os.makedirs(os.path.dirname(asker + '/' + module), exist_ok=True)
            shutil.copy(APPS + '/shop/' + module, asker + '/' + module)
    return ['nft=' + asker if word.startswith('nft=') else word for word in user.dev]


NO_REQUEST = 'no-request: there is no such request to decide here'


def payment_requests(alice, bob):
    buy = {'token': 1, 'amount': '1.5', 'to': 'prod', 'memo': 'tea', 'method': 'mint', 'data': '00', 'standing': False, 'back': ''}
    own = lambda account: {'trustee': account, 'beneficiary': account, 'kind': 0, 'tag': 0, 'name': ''}
    one_transaction = 'tokens.transfer + nft.mint'
    sent = lambda: log_of(alice).count(one_transaction)
    shopper = alice.session('nft')                 # no view can be presented here
    wallet = alice.session('tokens')
    start, sent_before = float(balance_of(wallet)), sent()

    # With no view to present the asker is told needs-user and the id, at
    # once; nothing is added to its transaction and nothing is sent.
    error = shopper.fails('shop_buy', buy)
    found = re.match(n(r'needs-user: tokens ([0-9a-f]{32}): Wallet needs your OK: @nft wants to move 1\.5000 PSI\.$'), error or '')
    check(found, 'request_payment with no permission: needs-user and an id of 128 random bits: ' + (error or '')[:50])
    rid = found.group(1)
    check('nft' not in rid and sent() == sent_before, 'the id says nothing of who asked, and no transaction was made')
    again = shopper.fails('shop_buy', buy)
    check(again == error, 'asked again while it waits: the same request, not another')
    r = wallet.call('request', {'id': rid})
    check((r['asker'], r['sender'], r['user'], r['what'], r['token'], r['amount'], r['units']) == ('nft', 'nft', 'alice', 'payment', 1, '1.5000', '15000'),
          'request(id), for the wallet\'s own view: who asked (the broker\'s stamps), the user, the amount as the action carries it and in units')
    check(r['from'] == own('alice') and r['to'] == own('prod') and r['memo'] == 'tea' and r['standing'] is None,
          'from where, to where, the memo, and that no standing permission was asked for')
    check(r['state'] == 'pending' and r['first_time'] is True and r['first_approved'] is None and r['back'] is None and r['expires'] - r['made'] == 900,
          'pending, never approved for this asker and destination, no address before the decision, 15 minutes to decide')
    listed = [e['node'] for e in wallet.call('decisions', PAGE)['edges'] if e['node']['what'] == 'payment']
    check(len(listed) == 1 and listed[0]['id'] == rid and listed[0]['origin'] == 'nft' and listed[0]['amount'] == '1.5000', 'it is among what waits for alice in the wallet')

    # A guessed id, and another user's: refused in the same words, by the
    # read and by the decision.
    check(wallet.fails('request', {'id': '0' * 32}) == NO_REQUEST and wallet.fails('decide', {'id': '0' * 32, 'allow': True}) == NO_REQUEST,
          'a guessed id: ' + NO_REQUEST)
    theirs = bob.session('tokens')
    check(theirs.fails('request', {'id': rid}) == NO_REQUEST and theirs.fails('decide', {'id': rid, 'allow': True}) == NO_REQUEST
          and theirs.fails('decide_standing', {'id': rid, 'each': '1', 'total': '1', 'days': 30}) == NO_REQUEST,
          'another user\'s id (bob, with alice\'s): the same words, and nothing decided')
    check(all(e['node']['what'] != 'payment' for e in theirs.call('decisions', PAGE)['edges']), 'nothing of it is listed for bob')
    theirs.close()
    check(wallet.call('request', {'id': rid})['state'] == 'pending', 'it still waits for alice')

    # Declined (in the wallet, in another moment): the asker, asking again,
    # hears no; nothing is sent; the request is used up.
    check(wallet.call('decide', {'id': rid, 'allow': False}) == {'back': ''}, 'decide(id, no): where to go back (a terminal has no address)')
    check(wallet.call('request', {'id': rid})['state'] == 'declined', 'decided, it still answers until its asker has heard')
    check(shopper.call('shop_buy', buy) == 'declined' and sent() == sent_before, 'the asker hears "declined"; no transaction')
    check(wallet.fails('request', {'id': rid}) == NO_REQUEST, 'a used id: the same words as a guessed one')

    # IN A TERMINAL: the asker's view is in front; its plugin asks; the
    # wallet's approval screen comes to the front by itself; one key
    # approves; the asker's screen is back and its call is answered.
    shown = alice.headless('until:The_shop y until:asks_the_wallet_to_move_your_tokens dump colours a until:BOUGHT: dump wait:1500 dump',
                           app='nft', size='110x34')
    parts = shown.split('----\n')
    asked = parts[0]
    show('PAY1. the asker asked: the wallet\'s approval screen is on top; psicl\'s frame names the asker', asked)
    rows = asked.splitlines()
    check('nft is asking tokens for something of yours. You are now in tokens' in rows[0], 'psicl\'s frame says who asked and where the user now is')
    check('┌' in rows[1] and '@nft' in rows[2] and '└' in rows[3], 'the asking app\'s name is the first and largest thing on the screen: a box of its own')
    check('@nft asks the wallet to move your tokens' in asked and n('Pay     1.5000 PSI') in asked and 'From    your balance (@alice)' in asked
          and 'To      @prod' in asked and 'Memo    tea' in asked, 'exactly what is asked, from the record: amount, from, to, memo')
    check('You have not approved anything for @nft on this device before.' in asked and 'Anyone can make an account' not in asked,
          'the first-approval line (a decline noted nothing); no caution for a request on record')
    check(n('a   Approve 1.5000 PSI for @nft') in asked and 'f   Approve, and let @nft do the like in future (you set the limits)' in asked and 'd   Decline' in asked,
          'the keys: approve once (the name is on the key), approve and allow in future, decline')
    check(not re.search(r'[0-9a-f]{32}', asked) and 'psicl asks' not in asked, 'no id to read or type, and psicl asks nothing itself here')
    colours = parts[1].splitlines()
    check(colours[0].startswith('####') and not any('#' in line for line in colours[1:]), 'the frame is in the reserved colour; nothing the view drew is')
    # gofractally/psibase#2463: the wallet's plugin added its transfer WITH ITS WORD that the user allowed it
    # (the approval just given on its own screen), so psicl asks nothing after it: one screen, one key.
    done = parts[2]
    show('PAY2. approved once: back at the asker, signed with no question of psicl\'s; the asker has its answer', done)
    check('Sign this transaction' not in done and 'psicl asks' not in done and 'Sign this transaction' not in parts[3] and 'psicl asks' not in parts[3],
          'psicl asks nothing itself: the approval on the wallet\'s own screen is the consent')
    check(re.search(r'BOUGHT: paid [0-9a-f]{64}', done) and 'nft │ alice' in done.splitlines()[0], 'the asker\'s screen is back, with the transaction')
    check(sent() == sent_before + 1, 'ONE transaction, with both actions: ' + one_transaction)
    until(wallet, '%.4f' % (start - 1.5), 'it was applied: alice paid 1.5000 PSI')
    check(all(e['node']['what'] != 'payment' for e in wallet.call('decisions', PAGE)['edges']), 'the approval was used up: nothing of it is left')

    # Declined in the terminal: back at the asker, which is told no; the
    # wallet is not brought up again, nothing is signed, nothing applied.
    shown = alice.headless('until:The_shop y until:asks_the_wallet_to_move_your_tokens dump d until:BUY_DECLINED dump wait:1500 dump', app='nft', size='110x34')
    parts = shown.split('----\n')
    check(re.search(r'You first approved @nft here on \d{4}-\d\d-\d\d\.', parts[0]) and 'You have not approved' not in parts[0],
          'a later request for the same asker and destination says when the first approval was')
    check('BUY DECLINED' in parts[1] and 'nft │ alice' in parts[1].splitlines()[0], 'declined: back at the asker, which is told so')
    check(parts[2].count('BUY DECLINED') == 1 and 'asks the wallet' not in parts[2] and 'Sign this transaction' not in parts[2], 'and nothing more happens: no loop')
    check(sent() == sent_before + 1 and balance_of(wallet) == '%.4f' % (start - 1.5), 'no transaction, nothing applied')

    # "And in future": the limits are the user's to set; then the next
    # request needs no screen of the wallet's.
    shown = alice.headless('until:The_shop Y until:asks_the_wallet_to_move_your_tokens dump f until:from_now_on dump Backspace text:3 Enter Enter Enter '
                           'until:BOUGHT: dump', app='nft', size='110x34')
    parts = shown.split('----\n')
    show('PAY4. the limits of "in future", the user\'s to set', parts[1])
    check(n('@nft also asks to do the like in future without asking: 2 PSI a payment, 5 PSI in any 30 days.') in parts[0], 'what the asker proposed is said')
    check('What @nft may pay there without asking, from now on:' in parts[1] and n('At most, a payment (PSI)') in parts[1]
          and n('Enter   Approve 1.5000 PSI and these limits for @nft') in parts[1], 'f: the limits, filled with what was proposed, the user\'s to change')
    check(re.search(r'BOUGHT: paid [0-9a-f]{64}', parts[2]) and sent() == sent_before + 2, 'approved with limits: this payment is made as asked')
    given = [e['node'] for e in wallet.call('payment_permissions', PAGE)['edges']]
    check(len(given) == 1 and (given[0]['app'], given[0]['token'], given[0]['each'], given[0]['total'], given[0]['days'], given[0]['taken']) ==
          ('nft', n('PSI'), '3.0000', '5.0000', 30, '0.0000') and given[0]['to'] == own('prod'),
          'the permission is written with the USER\'s limits (3 a payment, not the 2 proposed), for that app, token and destination')
    shown = alice.headless('until:The_shop y until:BOUGHT: dump', app='nft', size='110x34')
    check('asks the wallet to move' not in shown and 'Sign this transaction' not in shown and 'nft │ alice' in shown.splitlines()[0]
          and re.search(r'BOUGHT: paid [0-9a-f]{64}', shown),
          'the next request needs no screen of the wallet\'s and no question of psicl\'s: the asker stays in front')
    check(sent() == sent_before + 3, 'and is one transaction with both actions again')
    until(wallet, '%.4f' % (start - 4.5), 'alice paid 4.5000 PSI in all')
    given = [e['node'] for e in wallet.call('payment_permissions', PAGE)['edges']]
    check(given[0]['taken'] == '1.5000' and given[0]['left'] == '3.5000' and len(given[0]['payments']) == 1, 'counted against the permission: 1.5000 taken, 3.5000 left')
    screen = alice.headless(n('until:PSI 6 until:EACH_PAYMENT dump'))
    check('@nft → @prod' in screen, 'the wallet\'s Permissions screen lists it, with where it pays')
    # Another destination is outside it: the wallet's screen comes.
    elsewhere = shopper.fails('shop_buy', dict(buy, to='alice.alice.40'))
    check(elsewhere and elsewhere.startswith('needs-user: tokens '), 'another destination is not covered: the user is asked')
    # Taken back in the wallet: asked again.
    wallet.call('revoke_payment', {'app': 'nft', 'token': 1, 'to': own('prod')})
    check(wallet.call('payment_permissions', PAGE)['edges'] == [], 'revoke_payment: taken back, with no transaction')
    shown = alice.headless('until:The_shop y until:asks_the_wallet_to_move_your_tokens d until:BUY_DECLINED dump', app='nft', size='110x34')
    check('BUY DECLINED' in shown and sent() == sent_before + 3, 'taken back: the wallet\'s screen comes again; declined, nothing is sent')
    shopper.close()
    wallet.close()


def c13b_custody(alice, bob):
    print('C13b: what a custodian would do with a deposit, and what it holds: one read of the wallet\'s plugin')
    # alice offered type 40 in C13 (terms 35: its trustee and its beneficiary may withdraw, kept at zero; a beneficiary may always deposit).
    terms = bob.call('tokens', 'custody', {'token': 1, 'custodian': 'alice', 'kind': 40})
    check(terms['takes_deposits'] is True and terms['withdrawable'] is True and terms['whole_only'] is False
          and terms['opened'] is False and terms['held'] == '0.0000' and terms['block'] > 0,
          'custody(alice, 40) for bob: the offer\'s terms, nothing opened, nothing held, read at block %d' % terms['block'])
    # A new offer (3: its trustee and its beneficiary may withdraw, in part), read by bob no earlier than its block.
    receipt, block = alice.call_applied('tokens', 'set_offer', {'token': 1, 'kind': 41, 'terms': 3})
    terms = bob.call('tokens', 'custody', {'token': 1, 'custodian': 'alice', 'kind': 41}, at_least=block)
    check(terms['takes_deposits'] is True and terms['withdrawable'] is True and terms['whole_only'] is False and terms['opened'] is False
          and terms['block'] >= block > 0, 'an offer that takes deposits is said so, as of its block or later (%d >= %d)' % (terms['block'], block))
    terms = bob.call('tokens', 'custody', {'token': 1, 'custodian': 'alice', 'kind': 42})
    check(not terms['takes_deposits'] and not terms['withdrawable'] and not terms['opened'] and terms['held'] == '0.0000',
          'no offer and no escrow: nothing can be deposited there and nothing is held')
    refused = bob.psicl('call', 'tokens', 'custody', json.dumps({'token': 1, 'custodian': 'alice', 'kind': 2}), ok=False)
    check(refused.returncode != 0 and 'a custodian holds deposits under' in refused.stderr, 'a type of the service\'s own is refused in words')
    refused = bob.psicl('call', 'tokens', 'custody', json.dumps({'token': 1, 'custodian': 'bob', 'kind': 40}), ok=False)
    check(refused.returncode != 0 and 'not its own custodian' in refused.stderr, 'and so is the user as their own custodian')


def c14_contract(alice):
    print('C14: the contract has a version; additions are trailing optionals; a module of another version is refused in words')
    dev = alice.dev
    alice.dev = dev + ['--dev', 'www=' + APPS + '/www', '--dev', 'future=' + APPS + '/future']
    try:
        # A view built for a contract this psicl does not know (99): not
        # started; psicl says so where it would have been; the rest works.
        # (Where `future` is among the user's apps is read from the screen: the landing view takes a press or a
        # number for the first nine only, and here there are more, so it is reached with the arrows.)
        listed = alice.headless('until:Your_apps until:future wait:1500 dump', app=None, size='120x30')
        place = [int(found.group(1)) for found in re.finditer(r'^[ ▸] *(\d+)  future *$', listed.split('----\n')[0], re.M)]
        check(len(place) == 1, 'the landing page lists `future` among the apps, once: %s' % place)
        screen = alice.headless('until:Your_apps until:future wait:1500 ' + 'Down ' * (place[0] - 1) + 'Enter until:cannot_be_shown_here dump F1 until:Your_apps 1 until:Held_for_you dump',
                                app=None, size='120x30')
        parts = screen.split('----\n')
        show('V1. a view of a contract this psicl does not know', parts[0])
        check('future cannot be shown here' in parts[0] and 'it was built for a newer psicl than this one: update psicl' in parts[0]
              and 'Your other apps are not affected' in parts[0] and 'The shop' not in parts[0],
              'a view built for a newer contract is not started, and psicl says so in words where it would have been shown')
        check('Held for you' in parts[1], 'the way home is still psicl\'s, and the other apps work')
    finally:
        alice.dev = dev
    # Additive changes: a psicl built BEFORE hit regions existed runs the
    # views of now, and the psicl of now runs views built before.
    # Both are somebody's kept builds: used only when named, never looked for.
    old = os.environ.get('PSICL_OLD')
    before = os.environ.get('PSICL_OLD_MODULES')
    missing = []
    if old:
        if not os.path.exists(old):
            raise AssertionError('PSICL_OLD names no file: %s' % old)
        node = alice.node
        result = subprocess.run([old, *node, '--dev', 'tokens=' + DEV, '--dev', 'profiles=' + APPS + '/profiles', 'open', 'tokens', '--headless',
                                 '--size', '110x30', '--keys', n('until:PSI 6 until:EACH_PAYMENT dump')], env=alice.env, capture_output=True, text=True, timeout=120)
        check(result.returncode == 0 and 'EACH PAYMENT' in result.stdout,
              'a psicl built before hit regions (%s) shows the wallet\'s view of now: it reads the frames and skips what it does not know %s'
              % (old.replace(HOME, '~'), result.stderr.strip()[-120:]))
    else:
        missing.append(('a psicl built before hit regions shows the wallet\'s view of now', 'PSICL_OLD=<that psicl>'))
    if before:
        if not os.path.exists(before + '/tokens/cli/cli.wasm'):
            raise AssertionError('PSICL_OLD_MODULES has no tokens/cli/cli.wasm: %s' % before)
        dev = alice.dev
        alice.dev = dev + ['--dev', 'tokens=' + before + '/tokens']
        try:
            screen = alice.headless(n('until:PSI dump'), size='110x30')
            check('SPENDABLE' in screen, 'the psicl of now shows a view built before hit regions (its frames have none)')
        finally:
            alice.dev = dev
    else:
        missing.append(('the psicl of now shows a view built before hit regions', 'PSICL_OLD_MODULES=<a directory with tokens/cli/cli.wasm built then>'))
    if missing:
        skip(len(missing), 'C14, ' + '; '.join(what for what, _ in missing), 'set ' + ' and '.join(how for _, how in missing))


def transactions(user):
    """The transactions this user's psicl have sent so far, each as the log says it (its actions)."""
    return [line for line in log_of(user).splitlines() if line.startswith('transaction for ')]


def pushed(user):
    """How many transactions this user's psicl have sent so far."""
    return len(transactions(user))


def auto_fill(on, percent, top_up=''):
    """The arguments of the resource plugin's `set_auto_fill`: on or off, the percent
    below which the fuel is filled, the level it is topped up to (units, as digits;
    empty: the account's initial amount), and when (ms)."""
    return {'on': on, 'threshold_percent': percent, 'top_up': str(top_up), 'at': int(time.time() * 1000)}


def c15_resources(alice, bob):
    print('C15: Resources: the user\'s fuel, filling it, and the auto-fill setting, which is this device\'s and no transaction')
    dev = alice.dev
    billing = ['--dev', 'www=' + APPS + '/www'] + bills_dev()
    alice.dev = dev + billing
    others = bob.dev
    bob.dev = others + billing
    try:
        fuel = alice.call(bills(), 'fuel')
        check(fuel['enabled'] and int(fuel['capacity']) > 0 and int(fuel['initial']) >= int(fuel['least']) > 0,
              'fuel(): %s of %s, refilled below %s%%; the initial amount is %s, the least a level may be %s'
              % (fuel['balance_text'], fuel['capacity_text'], fuel['threshold_percent'], fuel['initial_text'], fuel['least_text']))
        bobs = bob.call(bills(), 'auto_fill')
        sent = pushed(alice)
        # A level 7 PSI above the initial amount, filled below 35%: each call
        # is a process of its own, with no memory of the one before, so what
        # the next one reads is what the device keeps.
        level = int(fuel['initial']) + 70000
        change = auto_fill(True, 35, level)
        answer, block = alice.call_applied(bills(), 'set_auto_fill', change)
        check(answer is None and block == 0 and pushed(alice) == sent,
              'set_auto_fill answers nothing and sends NO transaction: psicl names no block, and its log has no transaction more')
        kept = alice.call(bills(), 'auto_fill')
        check(kept == {'on': True, 'threshold_percent': 35, 'top_up': str(level), 'at': change['at']},
              'another process reads it back from the device: on, below 35%%, up to %d units, changed at %d' % (level, kept['at']))
        now = alice.call(bills(), 'fuel')
        check(int(now['capacity']) == level and now['threshold_percent'] == 35 and now['balance'] == fuel['balance'],
              'fuel() says the level and the percent chosen, and the fuel itself is what it was (%s): nothing was paid' % now['balance_text'])
        check(bob.call(bills(), 'auto_fill') == bobs, 'it is alice\'s on this device: what bob keeps (another user, another home) is what it was')
        # What is refused, in words, and leaves what is kept as it was.
        for wrong, words in ((auto_fill(True, 0, level), '1 to 100 percent'), (auto_fill(True, 101, level), '1 to 100 percent'),
                             (auto_fill(True, 35, 0), 'more than nothing'), (auto_fill(True, 35, int(fuel['least']) - 1), 'at least ' + fuel['least_text']),
                             (auto_fill(True, 35, '1.5'), 'a whole number')):
            refused = alice.psicl('call', bills(), 'set_auto_fill', json.dumps(wrong), ok=False)
            check(refused.returncode != 0 and words in refused.stderr, 'refused in words (%s, %s): %s' % (wrong['threshold_percent'], wrong['top_up'], words))
        check(alice.call(bills(), 'auto_fill') == kept, 'and what is kept is what it was')
        # Off: the percent and the level are kept for when it is turned on again; fuel() says 0.
        alice.call(bills(), 'set_auto_fill', dict(change, on=False))
        off = alice.call(bills(), 'auto_fill')
        now = alice.call(bills(), 'fuel')
        check(off['on'] is False and off['threshold_percent'] == 35 and off['top_up'] == str(level) and now['threshold_percent'] == 0
              and int(now['capacity']) == level and pushed(alice) == sent,
              'turned off, with no transaction: the percent and the level are kept, and fuel() says it is not refilled (0%)')
        # Filling by hand is to the level this device keeps.
        refused = alice.psicl('call', bills(), 'fill', '{}', ok=False)
        check(refused.returncode != 0 and 'declined' in refused.stderr, 'fill crosses apps (the wallet\'s transfer): with nobody to approve it, it is not done')
        filled, block = alice.call_applied(bills(), 'fill', yes=True)
        check(len(filled) == 64 and block > 0, 'fill, approved: one transaction of the wallet\'s transfer and the billing app\'s refresh_res')
        after = alice.call(bills(), 'fuel', at_least=block)
        check(int(now['balance']) + 50000 < int(after['balance']) <= level, 'the fuel is up, to the level chosen and no further: %s -> %s of %s'
              % (now['balance_text'], after['balance_text'], after['capacity_text']))
        # The landing page's card, and the view. (A broker that ran before
        # the change would show what its plugin read then: the next one starts anew.)
        alice.new_session()
        screen = alice.headless('until:Your_apps until:Fuel_ dump clickon:Resources until:Your_resources until:Fuel___ until:Auto-fill_is dump '
                                't until:Auto-fill_(on dump Backspace Backspace Backspace text:on Enter until:Kept_on_this_device dump Esc until:Your_apps',
                                app=None, size='120x34')
        parts = screen.split('----\n')
        show('R1. the Resources card on the landing page', parts[0])
        show('R2. the Resources page', parts[1])
        show('R3. the auto-fill setting, being changed', parts[2])
        show('R4. and kept', parts[3])
        check('Resources' in parts[0] and 'Fuel ' in parts[0] and 'not refilled for you on this device' in parts[0],
              'the landing page has a Resources card: the fuel, and that it is not refilled on this device')
        check('Your resources' in parts[1] and '█' in parts[1] and 'Auto-fill is OFF on this device' in parts[1] and 'f   Fill it now' in parts[1]
              and 't   Auto-fill' in parts[1],
              'the Resources page shows the fuel as a bar, says auto-fill is off on this device, and offers to fill it and to change the setting')
        check('Kept on this device. No transaction was sent.' in parts[3] and 'Auto-fill is on: below 35%' in parts[3],
              'the terminal view turns it on again: kept on this device, and said so, with the percent that was kept')
        shown = alice.call(bills(), 'auto_fill')
        check(shown['on'] is True and shown['threshold_percent'] == 35 and shown['top_up'] == str(level) and shown['at'] > change['at'],
              'and that is the one row: another process reads on, below 35%%, up to %d' % level)
        # No level of the user's own: the initial amount again.
        alice.call(bills(), 'set_auto_fill', auto_fill(True, 20))
        back = alice.call(bills(), 'fuel')
        check(back['capacity'] == fuel['initial'] and back['threshold_percent'] == 20, 'with no level of alice\'s own it is the initial amount again: %s, below 20%%' % back['capacity_text'])
    finally:
        alice.dev = dev
        bob.dev = others


def c17_cards_without_polling(alice, bob):
    print('C17: nothing polls: the landing page asks a card when its app says its state changed, and at no other time')
    dev = alice.dev
    alice.dev = dev + ['--dev', 'www=' + APPS + '/www'] + bills_dev()
    asks = lambda: log_of(alice).count('www asks tokens for its card')
    everything = lambda: log_of(alice).count('www asks every app for its card')
    samples = {}
    # (What the wallet's card says when the page opens: alice's balance. See C12.)
    s = alice.session()
    held = balance_of(s)
    s.close()
    try:
        lists = everything()

        def later():
            # While the landing page is open: how often the wallet's card
            # was asked for by the 6th and by the 12th second (in between
            # blocks go by and nothing of alice's changes), then a transfer.
            time.sleep(6)
            samples['at 6 s'] = asks()
            time.sleep(6)
            samples['at 12 s'] = asks()
            bob.call('tokens', 'send', {'token': 1, 'to': 'alice', 'amount': '0.7', 'memo': 'card', 'require_ack': False})
        thread = threading.Thread(target=later, daemon=True)
        thread.start()
        screen = alice.headless(n('until:Your_apps until:%s_PSI wait:19000 dump') % held, app=None, size='110x30')
        thread.join(30)
    finally:
        alice.dev = dev
    check(everything() - lists == 1, 'the cards are all asked for once, when the landing page opens')
    quiet = samples['at 12 s'] - samples['at 6 s']
    check(quiet == 0, 'over six quiet seconds (six blocks) the wallet\'s card is not asked for: %d requests' % quiet)
    amount = [e['node']['amount'] for e in alice.call('tokens', 'balances', PAGE)['edges'] if e['node']['token']['id'] == 1][0]
    check(amount + n(' PSI') in screen.split('----\n')[0], 'a transfer arrives: the card shows the new balance (%s PSI)' % amount)
    after = asks() - samples['at 12 s']
    check(1 <= after <= 3, 'because the wallet\'s plugin said its state changed, and the landing page asked that one card: %d request(s)' % after)


def c16_block_tags(alice):
    print('C16: state is tagged with its block: a plugin does not read again to learn of its own write, and an older answer never replaces it')
    # One session, one instance of Profiles' plugin: each change is
    # followed AT ONCE by a read. The plugin answers from what it wrote,
    # as of the block the transaction was applied in; a query answered at
    # an earlier block (one that was on its way when the push was answered) is
    # dropped by its tag and does not put the old name back.
    p = alice.session('profiles')
    for name in ('Alice One', 'Alice Two', 'Alice Three', 'Alice Liddell'):
        p.call('save', {'profile': {'display_name': name, 'bio': 'down the rabbit hole'}, 'provider': None})
        got = p.call('profile', {'account': alice.name})
        check(got['display_name'] == name, 'set to %s, read at once: %s' % (name, got['display_name']))
        # The mirror goes stale after a minute; forced here by another
        # account's read in between, which changes nothing of alice's.
        p.call('profile', {'account': 'bob'})
        check(p.call('profile', {'account': alice.name})['display_name'] == name, 'and still so after another read')
    p.close()
    # Another process reads this one's write: a token made by one call is
    # in the list the next call reads, no earlier than the block it is in.
    had = len(alice.call('tokens', 'issued_tokens', PAGE)['edges'])
    made, block = alice.call_applied('tokens', 'create', {'precision': 1, 'max_issued': '10'})
    check(made.get('block') == block and block > 0, 'create says the block its transaction is in: %s' % made.get('block'))
    listed = alice.call('tokens', 'issued_tokens', PAGE, at_least=block)['edges']
    check(len(listed) == had + 1, 'issued_tokens --at-least-block %d in another process has the new token: %d -> %d' % (block, had, len(listed)))
    # The same in Resources, where the write is to the device and no
    # transaction: the level set is what a read at once says, and what the
    # device keeps.
    dev = alice.dev
    alice.dev = dev + bills_dev()
    try:
        v = alice.session(bills())
        fuel = v.call('fuel')
        sent = pushed(alice)
        for extra in (30000, 50000, 0):
            level = int(fuel['initial']) + extra
            v.call('set_auto_fill', auto_fill(True, 20, level if extra else ''))
            got = v.call('fuel')
            check(int(got['capacity']) == level and got['threshold_percent'] == 20, 'the level set to %d, read at once: %s' % (level, got['capacity']))
            check(v.call('auto_fill')['top_up'] == (str(level) if extra else ''), 'and kept so (%s)' % ('the initial amount' if not extra else level))
        check(got['balance'] == fuel['balance'] and pushed(alice) == sent, 'three changes, no transaction: the fuel is what it was (%s)' % got['balance_text'])
        v.close()
    finally:
        alice.dev = dev


def c11_fuel(alice, bob):
    print('C11: fuel: the broker asks the resource app\'s plugin before a transaction is signed')
    billing = bills_dev()

    def fuel_of(user):
        return user.call(bills(), 'fuel')

    def made(name, funded):
        user = User(name)
        public = user.psicl('key', 'generate', name)
        open(user.home + '/%s.pub' % name, 'w').write(public.strip() + '\n')
        psibase('create', '-k', user.home + '/%s.pub' % name, name)
        if funded:
            welcome(name)
        user.psicl('login', name)
        if funded:
            # Its 100 PSI are its own once it has accepted PSI and claimed
            # them (two transactions, paid from the fuel it was given).
            user.claim_welcome()
        user.dev = user.dev + billing
        return user

    send = {'token': 1, 'to': 'alice', 'amount': '0.0001', 'memo': 'fuel test', 'require_ack': False}
    # (Names nobody has: a run with --from comes here more than once.)
    tail = ''.join(chr(97 + int(c)) for c in str(int(time.time()) % 100000)) if '--from' in sys.argv else ''

    # An account funded as a sign-up is (a full buffer of fuel, 100 PSI that
    # wait), which has then accepted PSI and claimed them.
    wet = made('wet' + tail, True)
    before = fuel_of(wet)
    check(before['enabled'] and before['token'] == 1 and int(before['balance']) > 0,
          'the billing app\'s plugin says what fuel the user has: %s of %s PSI, refilled below %d%%'
          % (before['balance_text'], before['capacity_text'], before['threshold_percent']))
    # NOTHING IS KEPT ON THIS DEVICE for an account just made: on, below
    # 20%, up to the initial amount (the fuel the account was made with,
    # which the wallet's plugin reads from the token service's history).
    kept = wet.call(bills(), 'auto_fill')
    check(kept == {'on': True, 'threshold_percent': 20, 'top_up': '', 'at': 0},
          'with nothing kept on the device: auto-fill is on, below 20%, with no level of the user\'s own')
    check(before['threshold_percent'] == 20 and int(before['initial']) > 0 and before['capacity'] == before['initial']
          and int(before['initial']) >= int(before['balance']),
          'and the level is the initial amount: %s PSI, the fuel the account was made with (it has %s of it left)' % (before['initial_text'], before['balance_text']))
    wet.call('tokens', 'send', send)
    check('fuel: ' not in log_of(wet), 'fuel well above the threshold: the plugin is asked and adds nothing')
    # wet chooses a level 18 PSI above the initial amount and a threshold of
    # 99%, with auto-fill OFF: the device's setting, changed with no
    # transaction. The fuel is far below the threshold, and nothing is added.
    level = int(before['initial']) + 180000
    sent = pushed(wet)
    _, block = wet.call_applied(bills(), 'set_auto_fill', auto_fill(False, 99, level))
    check(block == 0 and pushed(wet) == sent, 'wet sets a higher level and a threshold of 99%, auto-fill off: no transaction is sent for it')
    low = fuel_of(wet)
    check(int(low['balance']) < level * 99 // 100 and int(low['capacity']) == level and low['threshold_percent'] == 0,
          'the fuel (%s) is below 99%% of the level (%s), and auto-fill is off' % (low['balance_text'], low['capacity_text']))
    time.sleep(11)                                       # what the plugin read is good for ten seconds
    receipt, applied_in = wet.call_applied('tokens', 'send', send)
    check(len(receipt['transaction']) == 64 and 'fuel: ' not in log_of(wet)
          and transactions(wet)[sent:] == ['transaction for tokens (origin tokens): tokens.transfer'],
          'OFF: the next transaction is applied with its one action; no refill is added though the fuel is below the threshold')
    unfilled = wet.call(bills(), 'fuel', at_least=applied_in)
    check(int(unfilled['balance']) <= int(low['balance']), 'and the fuel did not rise: %s -> %s' % (low['balance_text'], unfilled['balance_text']))
    # ON, the same percent and level: again no transaction for the change.
    sent = pushed(wet)
    wet.call(bills(), 'set_auto_fill', auto_fill(True, 99, level))
    low = wet.call(bills(), 'fuel', at_least=applied_in)
    check(pushed(wet) == sent and low['threshold_percent'] == 99 and int(low['capacity']) == level and int(low['balance']) < level * 99 // 100,
          'wet turns auto-fill on (no transaction): the fuel is below the threshold now')
    units = lambda amount: int(amount.replace('.', ''))
    psi = units(wet.call('tokens', 'balances', PAGE, at_least=applied_in)['edges'][0]['node']['amount'])
    time.sleep(11)
    receipt, applied_in = wet.call_applied('tokens', 'send', send)
    check(len(receipt['transaction']) == 64, 'the next transaction is applied')
    log = log_of(wet)
    check('fuel: tokens.transfer + %s.refresh_res added before tokens\'s transaction' % bills() in log,
          'ON: with a refill in the SAME transaction, first: the wallet\'s transfer into the fuel, and the billing app\'s refresh_res')
    # (The log writes a method as its number reads: `refresh_res` comes out as `refreshqres`.)
    check(any(line.startswith('transaction for tokens (origin tokens): tokens.transfer + %s.refresh' % bills()) and line.endswith(' + tokens.transfer')
              for line in log.splitlines()),
          'one transaction of three actions, and the user is not asked about what was added for fuel')
    # (Another process reads this one's write: no earlier than the block
    # the transaction was applied in.)
    full = wet.call(bills(), 'fuel', at_least=applied_in)
    after = units(wet.call('tokens', 'balances', PAGE, at_least=applied_in)['edges'][0]['node']['amount'])
    missing = level - int(low['balance'])
    check(psi - after == missing + 1, 'paid from wet\'s balance: exactly what was missing to the level chosen (%d units), and the 1 unit sent' % missing)
    check(int(low['balance']) + 100000 < int(full['balance']) <= level and level - int(full['balance']) < missing // 10,
          'the fuel was topped up to the level chosen (%s), less what the transaction itself cost: %s -> %s'
          % (full['capacity_text'], low['balance_text'], full['balance_text']))
    # Many transactions: it keeps working, and a refill travels with one whenever the fuel is below the threshold.
    s = wet.session('tokens')
    for i in range(12):
        s.call('send', dict(send, memo='fuel %d' % i))
    s.close()
    check(int(fuel_of(wet)['balance']) > 0, 'a dozen transactions more: every one applied')

    # An account with no fuel at all and nothing to buy it with: its
    # transaction is refused by the chain, and the failure has a kind of
    # its own, which the wallet shows.
    dry = made('dry' + tail, False)
    asked = time.time()
    refused = dry.psicl('call', 'profiles', 'save', '{"profile":{"display_name":"Dry","bio":""},"provider":null}', ok=False)
    check(time.time() - asked < 8, 'the refusal is told at once (the push waits for `block`, not `final`): %.1f s' % (time.time() - asked))
    check(refused.returncode != 0 and refused.stderr.strip().startswith('psicl: out-of-fuel: %s is out of fuel' % dry.name),
          'no fuel and no tokens: out-of-fuel, in words: ' + refused.stderr.strip()[:90])
    # bob buys dry a little fuel (anybody may, for anybody) and sends
    # tokens, which wait for dry to accept: that takes one transaction,
    # which the little fuel pays for.
    bob.call('tokens', 'deposit_for', {'token': 1, 'custodian': bills(), 'beneficiary': dry.name, 'kind': 31, 'amount': '0.3', 'memo': 'a little fuel'})
    bob.call('tokens', 'send', {'token': 1, 'to': dry.name, 'amount': '40', 'memo': 'to buy fuel with', 'require_ack': False})
    d = dry.session('tokens')
    # (bob's transfer is applied; dry's wallet shows it when its block's
    # event has come, which may be a moment after the session started.)
    for _ in range(40):
        if d.call('waiting', PAGE)['edges']:
            break
        time.sleep(0.5)
    for edge in d.call('waiting', PAGE)['edges']:
        node = edge['node']
        if node['incoming']:
            d.call('accept', {'token': node['token_id'], 'creditor': node['creditor'], 'tag': node['tag'], 'memo': ''})
    until(d, '40.0000', 'dry has 40 PSI, and next to no fuel')
    d.close()
    # THIS LOOP AND ITS ONE CHECK WAIT FOR A RUN (the head of this file).
    # It was: with nobody keeping fuel up, dry runs dry within a few
    # transactions. What had a psicl ask nobody was a variable psicl no
    # longer has, set here in one line, which is gone. As the loop stands
    # the billing app's plugin is asked and refills: the check after it
    # does not hold. Nothing here was guessed at: it is as it was, less
    # that line and the two that kept and gave back dry's environment.
    profile = json.dumps({'profile': {'display_name': 'Dry', 'bio': ''}, 'provider': None})
    # Each of these is a process of its own that knows nothing of the one
    # before, and psicl pushes ONCE: so each says the block it reads from
    # and is to be tried after, one later than the transaction before it.
    # (Without it the LAST call below, made 0.2 s after a refusal, has its
    # fuel read answered as of a block before dry's fuel was spent: the
    # plugin adds no refill and the transaction is refused. The client
    # used to hide that by sending a refused transaction again, seconds
    # later.) The first: after a block later than dry's accepting the tokens.
    _, last = bob.call_applied('tokens', 'send', {'token': 1, 'to': 'alice', 'amount': '0.0001', 'memo': 'a block', 'require_ack': False})
    # (How many it takes is the network's prices: 0.3 PSI paid for more than a dozen on 2026-12-11.)
    off, went = None, 0
    for _ in range(40):
        off = dry.psicl('call', 'profiles', 'save', profile, '--at-least-block', str(last + 1), ok=False)
        if off.returncode != 0:
            break
        last, went = applied_block(off.stderr) or last + 1, went + 1
    check(off.returncode != 0 and 'out-of-fuel' in off.stderr,
          'with nobody keeping fuel up: out of fuel after a few transactions (%d applied): %s' % (went, off.stderr.strip()[:60]))
    # dry's initial amount is the little bob bought (the first fuel the
    # account was given, whoever gave it): with nothing kept on the device
    # that is all a refill would fill to. dry chooses 30 PSI instead, below
    # half: with NO FUEL AT ALL, because the setting is no transaction.
    dry.new_session()
    mine = dry.call(bills(), 'fuel')
    check(mine['initial'] == '3000' and mine['capacity'] == mine['initial'] and mine['threshold_percent'] == 20
          and dry.call(bills(), 'auto_fill')['at'] == 0,
          'dry\'s initial amount is the 0.3 PSI of fuel bob bought it; nothing is kept on the device, so that is the level: %s' % mine['capacity_text'])
    sent = pushed(dry)
    _, block = dry.call_applied(bills(), 'set_auto_fill', auto_fill(True, 50, 300000))
    chosen = dry.call(bills(), 'fuel')
    check(block == 0 and pushed(dry) == sent and chosen['capacity'] == '300000' and chosen['threshold_percent'] == 50,
          'out of fuel, dry still sets its own level (%s, below 50%%): it costs nothing, and no transaction is sent' % chosen['capacity_text'])
    # A refill travels IN the transaction that needs it, and the network
    # charges a transaction's bytes before its actions run: what is left
    # must still carry it. With the 0.0062 PSI dry had left on 2026-12-11
    # (a byte cost 0.0001) the transaction with the refill in it was refused
    # as the one without: "insufficient resource balance". So bob buys dry
    # a little fuel once more; it is far below half of dry's level.
    _, bought = bob.call_applied('tokens', 'deposit_for', {'token': 1, 'custodian': bills(), 'beneficiary': dry.name, 'kind': 31, 'amount': '0.3', 'memo': 'a little more fuel'})
    # ...and with the resource app's plugin asked, the same transaction is
    # applied: the fuel is bought in it, from what dry holds, up to that level.
    _, applied_in = dry.call_applied('profiles', 'save', {'profile': {'display_name': 'Dry', 'bio': ''}, 'provider': None}, at_least=max(last + 1, bought))
    got = dry.call(bills(), 'fuel', at_least=applied_in)
    held = dry.call('tokens', 'balances', PAGE, at_least=applied_in)['edges']
    left = float(held[0]['node']['amount']) if held else 0.0
    check(270000 < int(got['balance']) <= 300000 and 9.9 < left < 10.4,
          'asked, the plugin refills in the same transaction and it is applied: dry has %s PSI of fuel, the level it chose '
          '(and %.4f PSI left of 40)' % (got['balance_text'], left))
    check('fuel: tokens.transfer + %s.refresh_res added before profiles\'s transaction' % bills() in log_of(dry),
          'whatever app the transaction is of: here Profiles\', which knows nothing of fuel')
    # In the terminal wallet the failure is shown as what it is.
    parched = made('arid' + tail, False)
    # (Not a send: the wallet's form refuses one of a token there is none of, before anything is signed.)
    screen = parched.headless(n('until:hold_no_tokens : text:send_alice_1_#1 Enter until:You_have_no_PSI dump : text:accept_#1 Enter until:Out_of_fuel dump'), size='130x30')
    check(re.search(n(r'Token: You have no PSI as of block \d+\. Choose a token you hold\.'), screen.split('----\n')[0]) and 'You have 0.0000' not in screen.split('----\n')[0],
          'a send of what there is none of is refused by the form, once, in the plugin\'s words, with the block they are as of')
    check('Out of fuel: %s is out of fuel' % parched.name in screen, 'the terminal wallet says "Out of fuel", and whose')
    show('F1. out of fuel, in the wallet', screen.split('----\n')[1])
    for user in (wet, dry, parched):
        lock_keys(user.env)


def c20_dependent_pair(alice, bob):
    """NEEDS A NODE THAT TAKES `push_transaction?after=N`
    (gofractally/psibase#2368). On an older node the second transaction
    of the pair is trial-run against a head that does not have the first
    yet, and since psicl sends nothing twice it is then refused."""
    print('C20: a dependent pair, back to back: the node holds the second until its head has the first; nothing is sent twice')
    token = alice.call('tokens', 'find_token', {'name': 'alice.gold'})['id']

    def cat_of(user, at_least=0):
        rows = [e['node'] for e in user.call('tokens', 'balances', PAGE, at_least=at_least)['edges'] if e['node']['token']['id'] == token]
        return float(rows[0]['amount']) if rows else 0.0
    had = cat_of(bob)
    # More than bob has: his transaction can only be applied on top of alice's.
    passed_on = '%.2f' % (had + 7)

    def pushes(user):
        return [line for line in open(user.home + '/dev.log').read().splitlines() if 'transaction ' in line and ': pushed once' in line]
    before = len(pushes(bob))
    _, block = alice.call_applied('tokens', 'send', {'token': token, 'to': 'bob', 'amount': '7', 'memo': 'first of two', 'require_ack': False})
    check(block > 0, 'the first: alice sends bob 7.00 alice.gold, applied in block %d' % block)
    # AT ONCE, from another process and another account: bob passes on
    # more than he had before. No read in between, no wait.
    receipt, second = bob.call_applied('tokens', 'send', {'token': token, 'to': 'alice', 'amount': passed_on, 'memo': 'second of two',
                                                           'require_ack': False}, at_least=block)
    check(len(receipt['transaction']) == 64 and second >= block,
          'the second, at once: bob sends on %s alice.gold (more than he had): applied, in block %d' % (passed_on, second))
    mine = pushes(bob)[before:]
    check(len(mine) == 1 and mine[0].rstrip().endswith('to be tried at or after block %d' % block),
          'it was pushed ONCE, for block %d or later (the node held it; psicl sent nothing again): %s' % (block, mine))
    log = open(bob.home + '/dev.log').read()
    check('NOT TRIED' not in log.split(mine[0])[-1], 'and the node did try it')
    check(cat_of(bob, at_least=second) == 0.0, 'bob has no alice.gold left')
    # A refusal is a refusal: said once, in the service's words, within a
    # block or two, and nothing is sent a second time.
    before, asked = len(pushes(bob)), time.time()
    refused = bob.psicl('call', 'tokens', 'send', json.dumps({'token': token, 'to': 'alice', 'amount': '1', 'memo': 'has none', 'require_ack': False}),
                        '--at-least-block', str(second), ok=False)
    took = time.time() - asked
    check(refused.returncode != 0 and len(pushes(bob)) == before + 1,
          'a transaction the chain refuses is pushed once and reported (%.1f s): %s' % (took, refused.stderr.strip()[-80:]))
    # A block the node's head will not reach: the node says "not tried",
    # psicl says that in words, and nothing is sent again.
    before = len(pushes(bob))
    far = bob.psicl('call', 'tokens', 'send', json.dumps({'token': 1, 'to': 'alice', 'amount': '0.01', 'memo': 'too far', 'require_ack': False}),
                    '--at-least-block', str(second + 1000000), ok=False)
    check(far.returncode != 0 and 'the node did not try the transaction, so nothing was applied' in far.stderr and 'Not tried' in far.stderr,
          'a block the node will not reach: "not tried", in the node\'s words: %s' % far.stderr.strip()[-160:])
    check(len(pushes(bob)) == before + 1 and 'NOT TRIED by the node, and not sent again' in open(bob.home + '/dev.log').read(),
          'and it was pushed once')


def c19_broker_process(bob):
    print('C19: the terminal\'s host is a process of its own (stage 1: one terminal attached; `psicl broker serve`)')
    import stat

    def status():
        return bob.psicl('broker', 'status').strip()

    def log():
        return open(bob.home + '/dev.log').read()

    def gone(seconds=15):
        end = time.time() + seconds
        while time.time() < end and status() != 'no broker process runs':
            time.sleep(0.2)
        return status() == 'no broker process runs'

    bob.psicl('broker', 'stop')
    check(gone(), 'no broker process of bob runs to begin with')
    started = log().count('the broker process of bob runs')
    # An attended psicl starts the user's broker process and is a terminal of it.
    first = bob.headless('until:Your_apps dump', size='110x24', app=None)
    check('Your apps' in first and 'second view' not in first, 'a terminal of the broker process shows the home screen, and is no second view')
    check(status() == 'the broker process runs' and log().count('the broker process of bob runs') == started + 1,
          'the broker process was started by the first terminal and outlives it (its grace)')
    socket = [os.path.join(bob.home, 'broker', name) for name in os.listdir(bob.home + '/broker') if name.endswith('.sock')]
    modes = socket and (stat.S_IMODE(os.stat(os.path.dirname(socket[0])).st_mode), stat.S_IMODE(os.stat(socket[0]).st_mode))
    check(len(socket) == 1 and len(os.path.basename(socket[0])) == 21 and modes == (0o700, 0o600),
          'its socket is the user\'s alone: the directory 0700, the socket 0600 (%s)' % (modes and '%o, %o' % modes))
    # The next terminal, within the grace, finds it warm: no second process.
    again = bob.headless(n('until:PSI dump'), size='110x24')
    check(shows_net(again) and log().count('the broker process of bob runs') == started + 1, 'the next terminal attaches to the same process: none was started')
    # A terminal's views are run by the process, outside the broker (which has room for one view per app): the
    # second terminal of this process (the first showed the home screen) got the wallet's view as its own.
    ran = [line for line in log().splitlines() if 'tokens: its view for terminal' in line]
    check(ran and ran[-1].endswith('tokens: its view for terminal 2 is run by the broker process, outside the broker'),
          'the wallet\'s view of that terminal was started by the process for terminal 2, not in the broker: %s' % (ran[-1:] or 'no such line'))
    # A terminal that comes with other settings while nobody is attached: that process ends, and one with the newcomer's settings starts.
    env = bob.env
    bob.env = dict(env, PSICL_MODULE_CHECK_MS='59000')
    try:
        other = bob.headless(n('until:PSI dump'), size='110x24')
    finally:
        bob.env = env
    check(shows_net(other) and 'a terminal came with another `$PSICL_MODULE_CHECK_MS`' in log() and log().count('the broker process of bob runs') == started + 2,
          'a terminal with another setting, nobody attached: the process ends (it names the setting) and a new one starts')
    # With a terminal attached, another with other settings is refused in words that name the setting.
    held = subprocess.Popen([PSICL, *bob.node, *bob.dev, 'open', '--headless', '--size', '110x24', '--keys', 'until:Your_apps wait:8000'],
                            env=dict(env, PSICL_MODULE_CHECK_MS='59000'), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    time.sleep(3)
    refused = bob.psicl('open', 'tokens', '--headless', '--keys', 'dump', ok=False)
    check(refused.returncode != 0 and 'another `$PSICL_MODULE_CHECK_MS`' in refused.stderr and '--private' in refused.stderr,
          'with a terminal attached, one that comes with another setting is refused in words: ' + refused.stderr.strip()[-150:])
    # --private: a broker of the process's own, whatever runs; it is a second view while the broker process has the lock.
    private = bob.psicl('open', '--headless', '--private', '--size', '110x24', '--keys', 'until:Your_apps dump')
    check('bob (second view: separate from the first)' in private.splitlines()[0], '--private runs a broker of its own: a second, separate view while the broker process has the user\'s lock')
    held.communicate(timeout=60)
    # The passphrase a terminal's process was given goes with its hello only over a channel that is the user's alone.
    bob.psicl('broker', 'stop')
    check(gone(), '`psicl broker stop` ends it')
    w = bob.session('tokens')
    before = balance_of(w)
    w.close()
    send = 's text:alice Tab text:0.0001 Tab Tab Enter'
    bob.lock_keys()
    sent = bob.headless(n('until:PSI ') + send + ' wait:3000 dump', size='110x24')
    check('Passphrase of your key' not in sent, 'a locked key and $PSICL_PASSPHRASE in the terminal\'s process: the broker process unlocks with it, nobody is asked')
    bob.lock_keys()
    os.chmod(os.path.dirname(socket[0]), 0o750)
    try:
        asked = bob.headless(n('until:PSI ') + send + ' until:Passphrase_of_your_key dump Esc', size='110x24')
    finally:
        os.chmod(os.path.dirname(socket[0]), 0o700)
    check('Passphrase of your key' in asked and 'the passphrase is not sent' in log(),
          'a directory somebody else can enter: the passphrase is NOT sent, the key counts as locked and the terminal is asked')
    check(PASSPHRASE not in log(), 'the passphrase is in no log')
    w = bob.session('tokens')
    after = balance_of(w)
    w.close()
    check(round(float(before) - float(after), 4) == 0.0001, 'one of the two transfers was signed (with the passphrase of the hello), the other never: %s -> %s' % (before, after))
    bob.psicl('broker', 'stop')


def served(alice):
    """The modules from the app's own site on the chain, not from disk."""
    print('served from the chain')
    # (The wallet's package ships its client plugin and its terminal view in its site, kept in Files: nothing is
    # uploaded here. What the node serves is the package's file, which need not be the build `--dev` names.)
    alice.dev = [arg for i, arg in enumerate(alice.dev) if 'tokens=' not in arg and
                 not (arg == '--dev' and 'tokens=' in alice.dev[i + 1])]
    summary = alice.call('tokens', 'summary')
    check(summary['user'] == 'alice' and summary['status'] == 'live',
          'the client plugin is fetched from tokens\'s site (signed in: the identity gate lets it through)')
    # (Kept under the hash of its bytes. It need not be the only module
    # kept: the plugin of an app this run gives no --dev for, the fuel
    # app's, came from its site too.)
    import hashlib
    import zipfile
    cached = [name for name in os.listdir(alice.home + '/cache') if name.endswith('.wasm')]
    wrong = [name for name in cached if hashlib.sha256(open(alice.home + '/cache/' + name, 'rb').read()).hexdigest() + '.wasm' != name]
    check(cached and not wrong, 'every module kept from the chain is kept under the hash of its own bytes (%d kept) %s' % (len(cached), wrong[:2]))
    brotli = shutil.which('brotli')
    if brotli:
        packed = zipfile.ZipFile(NODE + '/share/psibase/packages/Tokens.psi').read('site/tokens/client/client-plugin.wasm.br')
        mine = hashlib.sha256(subprocess.run([brotli, '-d', '-c'], input=packed, capture_output=True, check=True).stdout).hexdigest() + '.wasm'
        check(mine in cached, 'and the wallet\'s is the one its package put in its site: %s… (%d module%s from the chain kept)' % (mine[:16], len(cached), '' if len(cached) == 1 else 's'))
    else:
        skip(1, 'the module kept is the one the wallet\'s package put in its site', 'have the `brotli` tool on PATH (the package keeps the file compressed)')
    check(shows_net(alice.headless(n('until:PSI'))), 'the view too')
    nobody = User('nobody')
    nobody.env = dict(nobody.env, PSICL_HOME=tempfile.mkdtemp(prefix='psicl-nobody-'))
    nobody.dev = []
    # Nobody is signed in: the identity gate refuses whom the node cannot
    # tell apart (401), so psicl asks for a guest's token with a key it
    # makes for the occasion, and a guest is served an app's files, as a
    # browser nobody is signed in on is.
    guest = nobody.psicl('describe', 'tokens', ok=False)
    check(guest.returncode == 0 and 'summary()' in guest.stdout,
          'with nobody signed in psicl is a guest to the node, and is served the app\'s module')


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


def two_terminals_of_one_process(bob, terminal):
    # Two terminals attached to ONE broker process (one plugin instance, one
    # vault client). What one person is asked is asked at THAT terminal;
    # the passphrase the other terminal gave beforehand is the other's, and
    # does not sign this one's transaction.
    #
    # NO CLOCK DECIDES THE ORDER (`Dumps`). The first terminal (it has
    # $PSICL_PASSPHRASE: it came with its hello) dumps its wallet and waits,
    # no key pressed, for a later block on its title bar. The second is
    # started when the driver HAS that dump, sends, and dumps its open
    # question. The first had written nothing more when the driver had that
    # (`untouched`): its second dump, at the later block, is of a terminal
    # that was attached when the other sent and while the question was open
    # there. And the second had not gone on when the driver had the first's
    # second dump (`untouched` again): it waits ten blocks longer, dumps
    # the question, still open, and only then gives up (Esc) and waits for
    # the question to go from its screen.
    question = 'Passphrase of your key'
    w = bob.session('tokens')
    before = balance_of(w)
    w.close()
    log = lambda: open(bob.home + '/dev.log').read()
    runs = log().count('the broker process of bob runs')

    def play():
        seen = head_of(bob)
        bob.lock_keys()
        env = bob.env
        r = {'own': None, 'asked': None, 'still': None, 'stays': None, 'after': None, 'sure': False, 'open': False, 'out': '', 'other': '', 'errors': ''}
        gave = asked = None
        try:
            # (This one has $PSICL_PASSPHRASE: it came with its hello.)
            gave = Dumps(terminal(n('until:PSI dump %s dump' % block_gate(seen)), app='tokens'))
            r['own'] = gave.dump(0)
            if r['own'] is not None:
                bob.env = {k: v for k, v in env.items() if k != 'PSICL_PASSPHRASE'}
                asked = Dumps(terminal(n('until:PSI s text:alice Tab text:0.01 Tab Tab Enter until:Passphrase_of_your_key dump %s %s dump '
                                         'Esc gone:Passphrase_of_your_key dump' % (block_gate(seen), block_gate(seen, more=1))), app='tokens'))
                r['asked'] = asked.dump(0)
                r['sure'] = gave.untouched(1)
                r['still'] = gave.dump(1)
                r['open'] = asked.untouched(1)
                r['stays'], r['after'] = asked.dump(1), asked.dump(2)
                _, r['errors'] = asked.end()
                r['out'] = asked.text()
            gave.end()
            r['other'] = gave.text()
        finally:
            bob.env = env
            for each in (gave, asked):
                if each is not None:
                    each.stop()
        r['verdict'] = r['own'] is None or r['asked'] is None or (r['sure'] and r['open'])
        r['why not'] = ('the first had gone on when the second\'s question was seen' if not r['sure']
                        else 'the second had gone on when the first\'s second dump was seen')
        r['times'] = ('in seconds since each was started: the first dumped its wallet at %s and, at a later block, at %s (it had %s between them '
                      'when the second\'s open question was seen); the second dumped its question at %s, again at %s (it had %s between them when '
                      'the first\'s second dump was seen), and after Esc at %s'
                      % (gave.when(0), gave.when(1), 'written nothing' if r['sure'] else 'WRITTEN, or may have,',
                         asked.when(0) if asked else 'never', asked.when(1) if asked else 'never',
                         'written nothing' if r['open'] else 'WRITTEN, or may have,', asked.when(2) if asked else 'never'))
        r['screens'] = [('the first terminal (it gave its passphrase beforehand), before the second was started', r['own']),
                        ('the second terminal, which sent: its question', r['asked']),
                        ('the first terminal, at a later block, the question open at the second', r['still']),
                        ('the second terminal, ten blocks later, no key pressed', r['stays']),
                        ('the second terminal after Esc', r['after'])]
        return r

    r, said = by_what_is_seen('two terminals of one broker process', play)
    asked, stays = r['asked'], r['stays']
    said(r['verdict'] and asked is not None and stays is not None and r['after'] is not None and question in asked and question in stays
         and (live_on(stays) or 0) > (live_on(asked) or 0) > 0,
         'two terminals, one broker process: the terminal that sent is asked the passphrase of the key, and the question stays open there')
    said(r['verdict'] and r['own'] is not None and r['still'] is not None and shows_net(r['own'])
         and 'Passphrase' not in r['other'] and 'Sign this' not in r['other'],
         'the other terminal, attached all the while, is asked nothing and shows its own screen')
    check(log().count('the broker process of bob runs') <= runs + 1 and 'second view' not in r['out'] + r['other'],
          'both were terminals of one broker process (none is a second view)')
    w = bob.session('tokens')
    check(balance_of(w) == before and 'Sent' not in r['out'],
          'the passphrase the other terminal gave beforehand did not sign this terminal\'s transaction: nothing was sent (%s)' % before)
    w.close()


class Dumps:
    """A headless terminal's dumps AS THEY COME, each with the time it came
    (seconds since the terminal was started), so that a driver can do
    something between two of them: it waits for what the terminal shows,
    and for no time to pass. It can also be asked whether the terminal has
    written anything it has not read yet (`untouched`): that is how a
    driver knows that what it just did came BEFORE the terminal's next
    dump. The terminal's error output is taken too."""

    def __init__(self, process):
        self.process = process
        self.began = time.monotonic()
        self.dumps = []       # (the screen, when it came), in the order written
        self.unread = b''     # what came after the last whole dump
        self.rest = None      # what was written after the last dump, once the output ended
        self.ended = None     # when the output ended
        self.error = ''
        self.came = threading.Condition()
        # (The pipe itself, not the text reader over it: nothing is ever held where `untouched` cannot see it.)
        self.pipe = process.stdout.fileno()
        self.readers = [threading.Thread(target=self._output, daemon=True), threading.Thread(target=self._errors, daemon=True)]
        for reader in self.readers:
            reader.start()

    def now(self):
        return time.monotonic() - self.began

    def _output(self):
        while True:
            select.select([self.pipe], [], [])
            with self.came:
                data = os.read(self.pipe, 65536)
                if not data:
                    self.rest, self.ended = self.unread.decode('utf-8', 'replace'), self.now()
                    self.came.notify_all()
                    return
                self.unread += data
                while b'\n----\n' in self.unread:
                    screen, _, self.unread = self.unread.partition(b'\n----\n')
                    self.dumps.append((screen.decode('utf-8', 'replace') + '\n', self.now()))
                self.came.notify_all()

    def _errors(self):
        self.error = self.process.stderr.read()

    def _until(self, there, bound):
        # (`bound`: a terminal that has not got there by then is ended, so that no run waits for ever. It is
        # no wait for something to happen: what is waited for is said by the reader, the moment it comes.)
        with self.came:
            if not self.came.wait_for(lambda: there() or self.ended is not None, timeout=bound):
                self.process.kill()
                self.came.wait_for(lambda: self.ended is not None, timeout=10)

    def dump(self, index, bound=120):
        """The screen of the dump number `index` (from 0), waited for. None: the terminal's output ended
        without it."""
        self._until(lambda: len(self.dumps) > index, bound)
        with self.came:
            return self.dumps[index][0] if len(self.dumps) > index else None

    def untouched(self, count):
        """Whether, NOW, the terminal has written nothing after its first `count` dumps: nothing more was
        read, and nothing waits in the pipe (asked of the pipe while the reader is held off). What a driver
        did before it asked this, it did before the terminal's next dump was written."""
        with self.came:
            return (len(self.dumps) == count and not self.unread and self.ended is None
                    and not select.select([self.pipe], [], [], 0)[0])

    def end(self, bound=120):
        """The terminal's end, waited for: (what it wrote after its last dump, its error output)."""
        self._until(lambda: False, bound)
        try:
            self.process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
        for reader in self.readers:
            reader.join(timeout=10)
        return self.rest or '', self.error

    def stop(self):
        """A terminal that still runs is ended: a driver that failed leaves none behind."""
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()

    def text(self):
        """All that the terminal has written, as it wrote it: its dumps and what came after the last."""
        with self.came:
            rest = self.rest if self.rest is not None else self.unread.decode('utf-8', 'replace')
            return ''.join(screen + '----\n' for screen, _ in self.dumps) + rest

    def when(self, index):
        return '%.2f' % self.dumps[index][1] if len(self.dumps) > index else 'never'


def title_of(screen):
    return ((screen or '').splitlines() or [''])[0]


def live_on(screen):
    """The head block a screen's title bar says (`live #<number>`: psicl's
    own frame, on every screen, and it moves with the chain while no key
    is pressed), or None."""
    found = re.search(r'live #(\d+)', title_of(screen))
    return int(found.group(1)) if found else None


def head_of(bob):
    """The head block a terminal of this home shows now."""
    return live_on(bob.headless('until:live_# dump', size='110x24', app=None))


def block_gate(seen, more=0):
    """A key script's wait, WITH NO KEY PRESSED, for a later block of the
    chain on the terminal's own title bar: what a terminal does while the
    driver does something, where a `wait:` once stood for the driver's
    time. The text waited for is `live #<number>` without its last digit:
    it is on the title bar for ten blocks and cannot be stepped over. It
    comes 12 to 21 blocks after `seen` (`more`: ten blocks later for each).

    That the driver was done before the terminal got there is not taken
    for granted: `Dumps.untouched` says so, or the round has no verdict."""
    return 'until:live_#%d' % ((seen + 21) // 10 + more) if seen is not None else 'until:live_#'


def by_what_is_seen(scene, play, again=None):
    """Plays a scene whose ORDER is told by what was seen (`Dumps`), and by
    no clock, until a round has a verdict: at most three times. `play()`
    gives a round: `verdict` (False: the order could not be told, because
    a terminal had gone on before the driver had what it waited for: a
    machine under load; nothing is asserted of such a round), `why not`,
    `times` (said with the round), `screens` ((name, text or None), said
    when a check is red) and `errors` (the terminals' error output).
    `again()` puts back what a round changed, before the next.

    Gives the last round, and a `check` that says what was seen in every
    round when it is red."""
    rounds = []
    while True:
        rounds.append(play())
        r = rounds[-1]
        if r['verdict'] or len(rounds) == 3:
            break
        print('  no verdict (%s): %s, played again. %s' % (r['why not'], scene, r['times']))
        if again is not None:
            again()
    print('  %s: %s' % (scene, r['times']))

    def saw():
        lines = ['WHAT THE CHECK SAW, in %d round%s.' % (len(rounds), '' if len(rounds) == 1 else 's')]
        for number, each in enumerate(rounds):
            lines += ['ROUND %d%s. %s' % (number + 1, '' if each['verdict'] else ' (NO VERDICT: %s)' % each['why not'], each['times'])]
            for name, text in each['screens']:
                if text is None:
                    lines += ['%s: NOT WRITTEN' % name]
                else:
                    lines += ['%s:' % name] + ['    | ' + line.rstrip() for line in text.splitlines() if line.strip()]
            lines += ['the error output: ' + (each['errors'].strip() or '(nothing)')]
        return '\n'.join(lines)

    def said(condition, what):
        check(condition, what if condition else what + '\n' + saw())
    return r, said


def signed_in_elsewhere(bob, terminal, signed_out):
    """Signed in as somebody in another terminal: a terminal that sat there
    (nobody signed in, the landing page, a row chosen) shows nothing new
    while no key is pressed, says who the home is now at its next key, and
    does not go on as them before Enter; the key is not theirs.
    (Where nobody is signed in, a terminal has a broker of its own in
    either mode: nobody tells it, and it reads the home on no clock.)
    `signed_out`: this home's signed-out screen of a moment ago.

    NO CLOCK DECIDES THE ORDER HERE. The check was once a race of two
    clocks: the terminal typed its first key `wait:1500` after its opening
    pause, which on the landing page then lasted its whole 5 s, and the
    driver signed bob in 4 s after starting it. So the key came AFTER the
    sign-in, the terminal rightly said so at that key, and "nothing new
    with no key pressed" was red with nothing wrong in psicl. Now:

      1. The terminal waits until its own screen shows a block of the
         chain (`until:`), takes a key (Down) and dumps. The driver reads
         the terminal's output as it comes, and signs bob in when it HAS
         that dump: the key was before the sign-in.
      2. The terminal then waits for its own screen to show a later block
         of the chain (`until:`; the landing page shows the head block,
         which ticks with no key pressed) and dumps again. When the
         sign-in has returned, the driver asks whether the terminal has
         written anything since its first dump (`Dumps.untouched`):
         nothing, so that second dump, when it comes, was written AFTER
         the sign-in, by a terminal that went on stepping and drawing
         (its block is a later one) with no key pressed. THE NOTICE IS
         NOT ON IT.
      3. The key `1`: the notice, on the whole screen. A second later
         Enter, which ends the session.

    THE FIRST `until:` IS WHAT STEP 2 STANDS ON, and it stands in for no
    pause. A signed-out terminal comes to rest within a moment of its
    start (its opening pause ends when nothing has come to it for 150 ms):
    a guest's subscription to a service's query is failed before anything
    is asked of the node for it, and the next one is held. The landing
    page's subscription to the chain's head is answered at once, with no
    block while none is known, and only the event of the chain's next
    block brings one. A key taken before that is dumped with no block on
    the screen, and "its block is a later one" has nothing to be later
    than.

    A round in which the order cannot be told is no verdict and is played
    again, at most twice (the terminal had already written its second dump
    when the sign-in returned; or it came to its `until:` after the block
    it waits for had gone by: a machine under load). Nothing is asserted
    of such a round.

    The one `wait:` left is before the Enter and is psicl's own rule, on
    the terminal's own clock: an Enter counts 0.7 s after the notice came
    up. Nothing of another process is waited for there.

    A psicl that reads the home's session at a step of its own shows the
    notice in place of the landing page: the block the terminal waits for
    never shows, its `until:` gives up, the notice is on what it wrote
    last, and the check is red. (The first key was `2`, "a number half
    typed": in a list of fewer than twenty apps a `2` opens the second
    app at once. Down leaves the landing page, and its head block, in
    front.)

    A red check says what it saw: of every round the times, the screens
    and the terminal's error output."""
    notice = 'psicl: this home is now signed in as bob (changed in another terminal).'

    def block_on(screen):
        found = re.search(r'block #(\d+)', screen or '')
        return int(found.group(1)) if found else None

    def top(screen):
        return ((screen or '').splitlines() or [''])[0]

    def played(seen):
        # The block the terminal waits for: the landing page says `block #<number>`, and the text waited for
        # is that without its last digit, so it is on the screen for ten blocks and cannot be stepped over.
        # It begins 12 to 21 blocks after `seen`: the terminal's first dump comes when its screen has shown a
        # block and it has taken its key (on no clock of this check's), and the sign-in that follows that dump
        # has to have returned before the block waited for shows.
        tens = (seen + 21) // 10 if seen is not None else None
        waits_for = 'block_#%d' % tens if tens is not None else 'block_#'
        # (The first key waits for a block on the terminal's own screen: the page is drawn before the first
        # block's event has come, and the block on that dump is the one the later block is compared with.)
        other = terminal('until:block_# Down dump until:%s dump text:1 dump wait:1000 Enter' % waits_for)
        shown = Dumps(other)
        r = {'shown': shown, 'waits for': waits_for.replace('_', ' '), 'at': {}, 'sure': False, 'idle': None, 'key': None, 'last': '', 'err': ''}
        try:
            r['before'] = shown.dump(0)
            if r['before'] is not None:
                r['at']['sign-in begun'] = shown.now()
                bob.psicl('login', 'bob')
                r['at']['sign-in ended'] = shown.now()
                r['sure'] = shown.untouched(1)
            r['idle'] = shown.dump(1)
            r['key'] = shown.dump(2)
            r['last'], r['err'] = shown.end()
        finally:
            shown.stop()
        # No verdict: the second dump was (or may have been) written before the sign-in returned; or the
        # terminal gave up waiting for a block that had gone by before it looked, with no notice on its screen.
        late = (r['idle'] is None and 'never showed' in r['err'] and notice not in r['last'] and tens is not None
                and (block_on(r['last']) or 0) >= tens * 10 + 10)
        r['verdict'] = r['before'] is None or (r['sure'] and not late)
        r['why not'] = '' if r['verdict'] else ('the block it waits for had gone by when it looked' if late
                                                else 'it had written past its first dump when the sign-in returned')
        return r

    def times(r):
        def at(name):
            return '%.2f' % r['at'][name] if name in r['at'] else 'never'
        shown = r['shown']
        return ('times, in seconds since the terminal was started: dumped after its key at %s; `psicl login bob` from %s to %s (the terminal had '
                '%s since that dump); it waited for `%s` and dumped, no key pressed, at %s; dumped after the key `1` at %s; its output ended at %s'
                % (shown.when(0), at('sign-in begun'), at('sign-in ended'), 'written nothing' if r['sure'] else 'WRITTEN, or may have,',
                   r['waits for'], shown.when(1), shown.when(2), 'never' if shown.ended is None else '%.2f' % shown.ended))

    rounds = []
    seen = block_on(signed_out)
    while True:
        rounds.append(played(seen))
        r = rounds[-1]
        if r['verdict'] or len(rounds) == 3:
            break
        # Again, from the signed-out home: the round signed bob in.
        print('  no verdict (%s): played again. %s' % (r['why not'], times(r)))
        bob.psicl('logout')
        # (As before the first round: the head block is waited for on the screen, and no time.)
        seen = block_on(bob.headless('until:block_# dump', size='110x24', app=None))
    print('  ' + times(r))
    before, idle, key, err = r['before'], r['idle'], r['key'], r['err']

    def saw():
        def screen(name, text):
            if text is None:
                return ['%s: NOT WRITTEN' % name]
            return (['%s (%s):' % (name, 'THE NOTICE IS ON IT' if notice in text else 'no notice on it')]
                    + ['    | ' + line.rstrip() for line in text.splitlines() if line.strip()])
        lines = ['WHAT THE CHECK SAW, in %d round%s.' % (len(rounds), '' if len(rounds) == 1 else 's')]
        for number, each in enumerate(rounds):
            lines += ['ROUND %d%s. %s' % (number + 1, '' if each['verdict'] else ' (NO VERDICT: %s)' % each['why not'], times(each))]
            lines += screen('the screen before the sign-in (one key was pressed: Down)', each['before'])
            lines += screen('the screen after the sign-in, no key pressed since', each['idle'])
            lines += screen('the screen after the key `1`', each['key'])
            lines += screen('what the terminal wrote after its last dump', each['last'])
            lines += ['the terminal\'s error output: ' + (each['err'].strip() or '(nothing)')]
        return '\n'.join(lines)

    def said(condition, what):
        check(condition, what if condition else what + '\n' + saw())

    said(r['verdict'] and before is not None and idle is not None and 'not signed in' in top(before) and notice not in before
         and 'not signed in' in top(idle) and notice not in idle and (block_on(idle) or 0) > (block_on(before) or 0) > 0,
         'signed in elsewhere as bob: a terminal where nobody is signed in reads the home on no clock: nothing new with no key pressed')
    said(key is not None and notice in key and 'Press Enter to continue as bob.' in key and 'Wallet' not in key,
         'its next key: said on the whole screen, with who, before anything goes on; a key that is not Enter opens nothing as the new user')
    said('this home is now signed in as bob (changed in another terminal)' in err, 'Enter ends the old session, which says why: ' + err.strip()[-70:])


def c18_two_terminals(bob):
    print('C18: two psicl of one user on one home: the user\'s lock, the second view says it is one, and a sign-out in one ends the other\'s session')

    def terminal(keys, app=None):
        return subprocess.Popen([PSICL, *bob.node, *bob.dev, 'open', *([app] if app else []), '--headless', '--size', '110x24', '--keys', keys],
                                env=bob.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)

    def at(when):
        return 'never' if when is None else '%.2f' % when

    # The first has the lock; a second, started while it runs, says on its
    # title bar that it is a second, separate view; when the first is gone
    # the next is the first again.
    # (That the second ran WHILE THE FIRST DID is seen, not timed: it is
    # started when the driver HAS the first's dump of its home screen; the
    # first then waits, no key pressed, for a later block on its own title
    # bar, and it had written nothing more when the second had ended:
    # `Dumps.untouched`.)
    def first_and_second():
        first = Dumps(terminal('until:Your_apps dump %s dump' % block_gate(head_of(bob))))
        r = {'one': None, 'second': '', 'sure': False, 'out': '', 'errors': ''}
        begun = ended = later = None
        try:
            r['one'] = first.dump(0)
            if r['one'] is not None:
                begun = first.now()
                r['second'] = bob.headless('until:Your_apps dump', size='110x24', app=None)
                ended, r['sure'] = first.now(), first.untouched(1)
            later = first.dump(1)
            _, r['errors'] = first.end()
            r['out'] = first.text()
        finally:
            first.stop()
        r['verdict'], r['why not'] = r['one'] is None or r['sure'], 'the first had gone on when the second had ended'
        r['times'] = ('in seconds since the first was started: it dumped its home screen at %s; the second ran from %s to %s (the first had %s '
                      'since that dump); the first dumped again, at a later block, at %s'
                      % (first.when(0), at(begun), at(ended), 'written nothing' if r['sure'] else 'WRITTEN, or may have,', first.when(1)))
        r['screens'] = [('the first, before the second was started', r['one']), ('the second', r['second']),
                        ('the first, at a later block', later)]
        return r

    r, said = by_what_is_seen('the first two terminals', first_and_second)
    out, second = r['out'], r['second']
    said(r['one'] is not None and 'second view' not in out and 'Your apps' in out, 'the first psicl of a user has the lock and says nothing of it')
    if PRIVATE:
        said(r['verdict'] and 'bob (second view: separate from the first)' in title_of(second),
             'a second one says on its title bar that it is a second, separate view: ' + title_of(second).strip()[:70])
    else:
        # One broker process for every terminal of the user: nobody is a second view.
        attached = [line for line in open(bob.home + '/dev.log').read().splitlines() if 'the broker process: terminal' in line and 'attached' in line]
        said(r['verdict'] and 'second view' not in second and 'Your apps' in second and attached and attached[-1].endswith('attached (2 now)'),
             'a second terminal while one is attached is a terminal of the same broker process (no second view): ' + (attached[-1][-40:] if attached else 'no line'))
    lock = [os.path.join(d, 'broker.lock') for d, _, files in os.walk(bob.home) if 'broker.lock' in files]
    check(len(lock) == 1 and lock[0].endswith('/bob/broker.lock'), 'the lock is one file of the user\'s on this home: %s' % [l[len(bob.home):] for l in lock])
    again = bob.headless('until:Your_apps dump', size='110x24', app=None)
    check('second view' not in again, 'with the first gone the next is the first: the lock went with the process')
    if not PRIVATE:
        two_terminals_of_one_process(bob, terminal)
    check(json.loads(bob.psicl('call', 'tokens', 'summary', '{}')) is not None, '`psicl call` takes no lock and is not told of one')

    # OBSERVED (the report's item 2): what one process's plugin wrote to a
    # persistent table, another process's open screen does not hear; its
    # next read has it.
    w = bob.session('tokens')
    w.call('revoke', {'app': 'shop', 'token': 1})
    w.close()
    # (What the open screen shows AFTER the other process wrote is seen,
    # not timed: the permission is given when the driver HAS the dump of
    # the open Permissions screen; the terminal then waits, no key pressed,
    # for a later block on its title bar, and it had written nothing more
    # when the permission was given: `Dumps.untouched`. Then it leaves the
    # screen, enters it again, and waits ten blocks more.)
    def given_elsewhere():
        seen = head_of(bob)
        shown = Dumps(terminal(n('6 until:allow_an_app dump %s dump 1 until:PSI 6 until:allow_an_app %s dump'
                                 % (block_gate(seen), block_gate(seen, more=1))), app='tokens'))
        r = {'open': None, 'idle': None, 'again': None, 'sure': False, 'errors': ''}
        begun = ended = None
        try:
            r['open'] = shown.dump(0)
            if r['open'] is not None:
                begun = shown.now()
                w = bob.session('tokens')
                w.call('allow', {'app': 'shop', 'token': 1, 'each': '1', 'total': '2', 'days': 7})
                w.close()
                ended, r['sure'] = shown.now(), shown.untouched(1)
            r['idle'], r['again'] = shown.dump(1), shown.dump(2)
            _, r['errors'] = shown.end()
        finally:
            shown.stop()
        r['verdict'], r['why not'] = r['open'] is None or r['sure'], 'the terminal had gone on when the permission was given'
        r['times'] = ('in seconds since the terminal was started: it dumped its Permissions screen at %s; the permission was given from %s to %s (the '
                      'terminal had %s since that dump); it dumped again, no key pressed, at a later block, at %s, and, the screen left and entered '
                      'again, ten blocks later at %s' % (shown.when(0), at(begun), at(ended), 'written nothing' if r['sure'] else 'WRITTEN, or may have,',
                                                   shown.when(1), shown.when(2)))
        r['screens'] = [('the Permissions screen before', r['open']), ('at a later block, no key pressed', r['idle']), ('left and entered again', r['again'])]
        return r

    def taken_back():
        w = bob.session('tokens')
        w.call('revoke', {'app': 'shop', 'token': 1})
        w.close()

    r, _ = by_what_is_seen('a permission given in another process', given_elsewhere, again=taken_back)
    if r['verdict'] and r['open'] is not None and r['idle'] is not None:
        print('  observed: a permission given in another process is %s on the open Permissions screen, and %s after the screen is left and entered again'
              % ('NOT shown' if 'shop' not in r['idle'] else 'shown', 'shown' if 'shop' in (r['again'] or '') else 'NOT shown'))
    else:
        print('  NOT observed: what an open Permissions screen shows of a permission given in another process (%s)'
              % (r['why not'] if not r['verdict'] else 'the terminal did not write its screens: ' + r['errors'].strip()[-80:]))
    listed = [e['node']['app'] for e in bob.call('tokens', 'permissions', PAGE)['edges']]
    check(listed == ['shop'], 'what one process wrote is what another process\'s plugin reads next (the table is the home\'s): %s' % listed)
    w = bob.session('tokens')
    w.call('revoke', {'app': 'shop', 'token': 1})
    w.close()

    # A sign-out in one is noticed by the other: at once and with no key
    # pressed where it is a terminal of the user's broker process (the
    # one that signs out tells that process), at its person's next key
    # where it has a broker of its own (--private: nobody tells it, and
    # it reads the home's session on no clock). It is never silent and
    # never mid-command: the whole screen says, in psicl's own frame,
    # what the home is now, and waits for Enter; what was open (here:
    # the question for the key's passphrase, with a transaction behind
    # it, and what is typed into it) is discarded.
    # (An Enter counts 0.7 s after the notice came up: so the wait:1000.
    # It is the terminal's own clock and psicl's own rule, and the one
    # `wait:` here: nothing of another process is waited for by it.)
    #
    # NO CLOCK DECIDES THE ORDER (`Dumps`). The driver signs out when it
    # HAS the terminal's dump of its open question. A terminal of the
    # user's broker process then waits, no key pressed, for the notice
    # itself. A terminal with a broker of its own waits, no key pressed,
    # for a later block on its title bar; it had written nothing more
    # when the sign-out had returned (`Dumps.untouched`), so its next
    # dump was written AFTER the sign-out: the question is still on it,
    # and no notice.
    question, notice = 'Passphrase of your key', 'psicl: this home is now signed out (changed in another terminal).'
    w = bob.session('tokens')
    before = balance_of(w)
    w.close()

    def signed_out_elsewhere():
        waits_for = block_gate(head_of(bob)) if PRIVATE else 'until:this_home_is_now_signed_out'
        bob.lock_keys()
        env = bob.env
        bob.env = {k: v for k, v in env.items() if k != 'PSICL_PASSPHRASE'}
        try:
            shown = Dumps(terminal(n('until:PSI s text:alice Tab text:0.01 Tab Tab Enter until:Passphrase_of_your_key dump %s dump '
                                     'text:%s wait:1000 dump Enter') % (waits_for, PASSPHRASE.replace(' ', '_')), app='tokens'))
        finally:
            bob.env = env
        r = {'asked': None, 'idle': None, 'typed': None, 'sure': False, 'last': '', 'out': '', 'errors': ''}
        begun = ended = None
        try:
            r['asked'] = shown.dump(0)
            if r['asked'] is not None:
                begun = shown.now()
                bob.psicl('logout')
                ended, r['sure'] = shown.now(), shown.untouched(1)
            r['idle'], r['typed'] = shown.dump(1), shown.dump(2)
            r['last'], r['errors'] = shown.end()
            r['out'] = shown.text()
        finally:
            shown.stop()
        # (Where the terminal is told, its second dump waits for the notice itself: the order is that. Where nobody tells it, the order is
        # what it had written when the sign-out returned; and a terminal that came to its wait after the block had gone by says nothing.)
        late = r['idle'] is None and 'never showed' in r['errors'] and notice not in r['last']
        r['verdict'] = r['asked'] is None or not PRIVATE or (r['sure'] and not late)
        r['why not'] = 'the block it waits for had gone by when it looked' if late else 'it had gone on when the sign-out returned'
        r['times'] = ('in seconds since the terminal was started: it dumped its open question at %s; `psicl logout` from %s to %s%s; it waited for %s '
                      'and dumped, no key pressed, at %s; dumped after what was typed at %s; its output ended at %s'
                      % (shown.when(0), at(begun), at(ended),
                         ' (the terminal had %s since that dump)' % ('written nothing' if r['sure'] else 'WRITTEN, or may have,') if PRIVATE else '',
                         '`%s`' % waits_for[len('until:'):].replace('_', ' ') if PRIVATE else 'the notice', shown.when(1), shown.when(2), at(shown.ended)))
        r['screens'] = [('the screen before the sign-out', r['asked']), ('the screen after the sign-out, no key pressed since', r['idle']),
                        ('the screen after what was typed', r['typed']), ('what the terminal wrote after its last dump', r['last'])]
        return r

    r, said = by_what_is_seen('a sign-out in another terminal', signed_out_elsewhere, again=lambda: bob.psicl('login', 'bob'))
    asked, idle, typed, err = r['asked'], r['idle'], r['typed'], r['errors']
    said(asked is not None and question in asked and notice not in asked, 'a transaction waits for the passphrase of its key (an open question)')
    if PRIVATE:
        said(r['verdict'] and idle is not None and notice not in idle and question in idle and (live_on(idle) or 0) > (live_on(asked) or 0) > 0,
             'signed out in another terminal: a terminal with a broker of its own is told by nobody and reads the home on no clock: nothing new with no key pressed')
    else:
        said(idle is not None and notice in idle and 'Press Enter to continue signed out.' in idle and 'Passphrase' not in idle,
             'signed out in another terminal: with no key pressed the whole screen says so and asks for Enter; the question is gone from it')
    said(typed is not None and notice in typed and 'Press Enter to continue signed out.' in typed and 'Passphrase' not in typed,
         'what is typed then goes nowhere: the notice stands until Enter (it came up at the first key, where no key had been pressed)')
    said('this home is now signed out (changed in another terminal)' in err and 'Sent' not in r['out'],
         'Enter ends the session, which says why; nothing was sent: ' + err.strip()[-70:])
    # (The landing page says the head block when it has come from the node: that is waited for, and no time.)
    signed_out = bob.headless('until:block_# dump', size='110x24', app=None)
    check('not signed in' in title_of(signed_out), 'and the next screen of this home is the signed-out one')

    signed_in_elsewhere(bob, terminal, signed_out)
    back = bob.headless('until:Your_apps dump', size='110x24', app=None)
    check('bob @' in back.splitlines()[0] and 'second view' not in back, 'and bob is signed in on this home again, in a first view')
    w = bob.session('tokens')
    check(balance_of(w) == before, 'the transaction that waited for its key when the session ended was never sent: %s' % before)
    w.close()


def main():
    for path in [PSICL, os.path.join(os.path.dirname(PSICL), 'vault.wasm'), PSIBASE, DEV + '/client/client-plugin.wasm', DEV + '/cli/cli.wasm', ECHO + '/client/client-plugin.wasm',
                 APPS + '/nft/client/client-plugin.wasm', APPS + '/sites/client/client-plugin.wasm',
                 APPS + '/profiles/client/client-plugin.wasm', APPS + '/profiles/cli/cli.wasm',
                 APPS + '/shop/client/client-plugin.wasm', APPS + '/shop/cli/cli.wasm',
                 APPS + '/www/client/client-plugin.wasm', APPS + '/www/cli/cli.wasm']:
        if not os.path.exists(path):
            sys.exit('missing: %s (see rust/psicl/README.md for the build)' % path)
    if '--from' in sys.argv:
        try:
            one_phase(sys.argv[sys.argv.index('--from') + 1])
        finally:
            stop_vaults()
        return
    boot()
    try:
        whole_run()
    finally:
        # The vault processes of this run's users end with it, by their own pids.
        stop_vaults()
        if '--keep' not in sys.argv:
            stop()


def one_phase(phase):
    if True:
        alice, bob = User('alice'), User('bob')
        token = (alice.call('tokens', 'find_token', {'name': 'alice.gold'}) or {}).get('id')
        if phase == 'v':
            vault_process(alice)
            return
        if phase == 'v2':
            v2_key_types(alice)
            return
        if phase == 'served':
            served(alice)
            if '--tcp' in sys.argv:
                tcp('carol2')
            return
        if phase == 'c13b':
            c13b_custody(alice, bob)
            return
        if phase == 'c9':
            c9_landing(alice, bob)
            return
        if phase == 'pay':
            c21_payment_requests(alice, bob)
            print('\n%s (pay only)' % counted())
            return
        if phase == 'c13':
            c13_sub_accounts(alice)
            print('\n%s (c13 only)' % counted())
            return
        if phase == 'c10':
            c10_browser_sign_in(alice)
            return
        if phase == 'c14':
            c14_contract(alice)
            return
        if phase == 'c17':
            c17_cards_without_polling(alice, bob)
            return
        if phase == 'c18':
            c18_two_terminals(bob)
            return
        if phase == 'c20':
            c20_dependent_pair(alice, bob)
            return
        if phase == 'c19':
            c19_broker_process(bob)
            return
        if phase == 'c16':
            c16_block_tags(alice)
            return
        if phase == 'c15':
            c15_resources(alice, bob)
            return
        if phase == 'c13':
            c13_sub_accounts(alice)
            return
        if phase == 'c12':
            c12_navigation(alice)
            return
        if phase == 'c11':
            c11_fuel(alice, bob)
            return
        if phase == 'c8':
            c8_module_changed(alice)
            return
        if phase == 'c7':
            c7_refused(alice)
            return
        if phase == 'c4p':
            c4_permissions(alice)
            return
        if phase == 'c3b':
            c3b_profiles(alice, bob)
        if token is None:
            # The run before did not get as far as the issuer's phase.
            print('\n%s (%s only)' % (counted(), phase))
            return
        if phase in ('c3b', 'c5'):
            c5_terminal(alice, bob, token)
        c6_shell(alice)
        print('\n%s (from %s)' % (counted(), phase))
        return


def whole_run():
    if True:
        alice, bob = User('alice'), User('bob')
        alice.create()
        bob.create()
        # The wallet shows display names, which are Profiles' to give: both
        # let it, here, so that the question (checked for itself in C3b)
        # does not open over the screens the other phases look at.
        for user in (alice, bob):
            user.call('profiles', 'grant', {'app': 'tokens'})
        m1_runtime(alice)
        c2_transactions(alice)
        a = m2_reads(alice, bob)
        m3_commands(alice, bob, a)
        m4_terminal(alice, bob)
        vault_process(alice)
        v2_key_types(alice)
        c3b_profiles(alice, bob)
        token = c4_issuer(alice, bob)
        c4_permissions(alice)
        c5_terminal(alice, bob, token)
        c6_shell(alice)
        c7_refused(alice)
        c8_module_changed(alice)
        c9_landing(alice, bob)
        c10_browser_sign_in(alice)
        c11_fuel(alice, bob)
        c12_navigation(alice)
        c13_sub_accounts(alice)
        c13b_custody(alice, bob)
        c21_payment_requests(alice, bob)
        c14_contract(alice)
        c15_resources(alice, bob)
        c16_block_tags(alice)
        c17_cards_without_polling(alice, bob)
        c18_two_terminals(bob)
        c20_dependent_pair(alice, bob)
        if os.environ.get('PSICL_PRIVATE'):
            # The whole run with every psicl a broker of its own ($PSICL_PRIVATE): the phase of the broker process has nothing to look at.
            print('C19: NOT RUN (PSICL_PRIVATE is set: no broker process in this run)')
        else:
            c19_broker_process(bob)
        served(alice)
        if '--tcp' in sys.argv:
            tcp('carol')
        print('\nall ' + counted())


if __name__ == '__main__':
    main()

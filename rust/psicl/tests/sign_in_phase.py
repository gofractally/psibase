# THIS SCRIPT IS HEAD'S (the line that carries every app). ON THIS LINE, THE
# BASE, IT CANNOT RUN, and no line below was turned for this line: nothing
# is turned by reading. WHY, by reading (it was not run here): it is run by
# wallet_test.py, whose head says why that cannot run here; it funds its
# account by wallet_test's `welcome` (`genesis.release`: no package of this
# tree makes `genesis`); and it gives www's view with `--dev www=` and
# reaches the sign-in screen by that view's row "Create an account" and by
# the view's key `s` (this tree has no www crates). Its subject, signing in
# through the browser, is all the client's own and is still on this line.
# It is turned with wallet_test.py, not before.
"""wallet_test.py's phase C10: signing in through the browser, with
cli_login_page.py playing the supervisor's page. `t` is wallet_test itself.

The page acts only after the terminal's first screen dump was written
(`run`): the sign-in screen is captured as it waits, before anything the
page does can change it. Two settings exist to show that this matters:
`PSICL_C10_DUMP_DELAY_MS` lets that long pass before the first dump, and
`PSICL_C10_PAGE_AT_ONCE=1` has the page act as soon as the link exists, as
it did before. With both, the first screen is no longer the waiting one."""
import json
import os
import subprocess
import sys
import threading
import time
import urllib.error

import cli_login_page as page


def spki_hex(pem):
    """A public key's DER (SubjectPublicKeyInfo) as hex, which is how an action's JSON writes it."""
    import base64
    return base64.b64decode(''.join(line for line in pem.strip().splitlines() if not line.startswith('-----'))).hex()


def c10_browser_sign_in(t, alice):
    check, show, User = t.check, t.show, t.User
    print('C10: signing in through the browser: the link, the code, the page\'s POST to 127.0.0.1; the paste only when that fails')
    # dora: an account with a secp256k1 key, as a passkey account has. The
    # key is in the "browser" (this test); her terminal's vault is empty.
    # (A name nobody has: a run with --from comes here more than once.)
    tail = ''.join(chr(97 + int(c)) for c in str(int(time.time()) % 100000)) if '--from' in sys.argv else ''
    name = 'dora' + tail
    wif, maker = t.wif_key(), User('dorakeys' + tail)
    open(maker.home + '/dora.wif', 'w').write(wif + '\n')
    public = maker.psicl('key', 'import', maker.home + '/dora.wif', '--name', 'dora')
    open(maker.home + '/dora.pub', 'w').write(public.strip() + '\n')
    # As with a passkey: the owner key stays in the "browser" (here: a file
    # of the test's); what is handed off is the account's ACTIVE key.
    owner_file = maker.home + '/owner.wif'
    open(owner_file, 'w').write(t.wif_key() + '\n')
    owner_public = maker.psicl('key', 'import', owner_file, '--name', 'owner')
    open(maker.home + '/owner.pub', 'w').write(owner_public.strip() + '\n')
    t.psibase('create', '-k', maker.home + '/owner.pub', name)
    t.welcome(name)

    def set_active(public_pem):
        action = [{'sender': name, 'service': 'auth-sig', 'method': 'setActive',
                   'data': {'active': {'key': spki_hex(public_pem), 'seq': 0, 'verifier': None}}}]
        return subprocess.run([t.PSIBASE, 'push', '-s', owner_file, '-', *t.API], input=json.dumps(action), capture_output=True, text=True)
    made = set_active(public)
    check(made.returncode == 0, 'dora: an account whose owner key stays in the browser; her active key is the one handed off ' + made.stderr.strip()[-120:])
    t.lock_keys(maker.env)
    dora = User(name)
    dora.dev = dora.dev + ['--dev', 'www=' + t.APPS + '/www']
    chain = json.loads(subprocess.run(['curl', '-s', '--unix-socket', t.CHAIN + '/socket', 'http://transact.' + t.HOSTNAME + '/common/chainid'],
                                      capture_output=True, text=True).stdout)
    link_file = dora.home + '/link.txt'
    delay = os.environ.get('PSICL_C10_DUMP_DELAY_MS')
    # (The account is said in the terminal before any link is shown: the code is of the account too.)
    to_screen = ('until:Create_an_account Enter until:Sign_in_with_your_browser Enter until:Which_account text:%s Enter '
                 'until:Type_it_there ' % name + ('wait:%s ' % delay if delay else '') + 'dump ')

    def run(keys, act, to=to_screen, **env):
        """psicl headless at the waiting screen; `act(link, code)` plays the page meanwhile.

        The page acts only once the terminal has written its first screen
        dump (every script here begins with `to_screen`, which ends in one):
        what that dump shows is the screen as it waits, whatever the page
        does next and however long the terminal took to write it."""
        if os.path.exists(link_file):
            os.remove(link_file)
        got, dumped = [], threading.Event()
        if os.environ.get('PSICL_C10_PAGE_AT_ONCE'):
            dumped.set()

        def play():
            deadline = time.time() + 60
            while time.time() < deadline and not (os.path.exists(link_file) and open(link_file).read().count('\n') >= 2):
                time.sleep(0.2)
            if not dumped.wait(max(0.0, deadline - time.time())):
                return
            link, code = open(link_file).read().split('\n')[:2]
            got.append(act(link, code))
        player = threading.Thread(target=play, daemon=True)
        player.start()
        process = subprocess.Popen([t.PSICL, *dora.node, *dora.dev, 'open', '--headless', '--size', '120x30', '--keys', to + keys],
                                   env=dict(dora.env, PSICL_SIGNIN_LINK_FILE=link_file, **env),
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        errors = []
        reader = threading.Thread(target=lambda: errors.append(process.stderr.read()), daemon=True)
        reader.start()
        watchdog = threading.Timer(120, process.kill)
        watchdog.start()
        lines = []
        try:
            # A dump ends with a line `----`; psicl writes its output a line at a time.
            for line in process.stdout:
                lines.append(line)
                if line == '----\n':
                    dumped.set()
            process.wait()
        finally:
            watchdog.cancel()
            dumped.set()
        reader.join(10)
        player.join(30)
        result = subprocess.CompletedProcess(process.args, process.returncode, ''.join(lines), errors[0] if errors else '')
        return result, (got[0] if got else None)

    def sealed_for(link, account=name, key=None, chain_id=None, expires=300, **record):
        public_key, port, nonce, _ = page.parse_link(link)
        return port, nonce, page.seal_record(public_key, nonce, chain_id or chain, account, 'secp256k1', key or wif, int(time.time()) + expires, **record)

    def post(link, code, **how):
        public_key, port, nonce, machine = page.parse_link(link)
        code_ok = page.code_of(public_key, nonce, port, machine, name) == code
        port, nonce, sealed = sealed_for(link, **how)
        status, text = page.post(port, sealed, nonce)
        return code_ok, status, text, port, sealed, nonce

    def refused(port, sealed, nonce):
        try:
            return page.post(port, sealed, nonce)[0] != 200
        except (urllib.error.URLError, OSError):
            return True

    # 1. The loopback delivery. (The person types the terminal's code into the page before the passkey:
    # the stand-in page works the same code out from the link and the account, `code_ok`.)
    result, (code_ok, status, text, port, sealed, nonce) = run('wait:30000', post)
    waiting = result.stdout.split('----\n')[0]
    show('S1. the sign-in screen while it waits for the browser', waiting)
    check('Paste it HERE, in this terminal, and nowhere else: not in a chat, not in a form, not to a person.' in waiting
          and waiting.index('nowhere else') < waiting.index('/cli-login.html#v=3&k='),
          'the screen says where a pasted text belongs BEFORE it shows the link')
    check("The page asks for this terminal's code for %s. Type it there:" % name in waiting and ' left' in waiting
          and 'This terminal tells the page it is on' in waiting
          and 'accounts made with a passkey' in waiting and 'paste the response' not in waiting,
          'the link, the code, the countdown; the paste is not offered up front')
    check(code_ok, 'the code on the screen is the one the page computes from the link (key, nonce, port, machine) and the account')
    link_now = open(link_file).read().split('\n')
    key_now, nonce_now, port_now, machine_now = page.parse_link(link_now[0])[0], page.parse_link(link_now[0])[2], page.parse_link(link_now[0])[1], page.parse_link(link_now[0])[3]
    other_key = page.encode(page.mul(int('33' * 32, 16), page.G))
    check(page.code_of(other_key, nonce_now, port_now, machine_now, name) != link_now[1]
          and page.code_of(key_now, nonce_now, port_now, machine_now, 'alice') != link_now[1],
          'a link with another key, or the same link for another account, has another code than this terminal shows')
    answered = status == 200 and 'signed in as %s on %s. You can close this tab.' % (name, t.HOSTNAME) in text and '<script' not in text
    # (Where it fails, what the terminal answered and said is the finding: the page's status and body, and psicl's own words.)
    check(answered,
          'the page\'s POST to 127.0.0.1 is answered: signed in as dora, named from the record that was unsealed'
          + ('' if answered else ' [the POST was answered with status %r, body %r; psicl said %r]' % (status, text[:800], result.stderr[-800:])))
    check('signed in as ' + name in result.stderr and name + ' on' in dora.psicl('whoami') and name in dora.psicl('key', 'list').split(),
          'the terminal is signed in as dora at once, her key in its vault')
    check(refused(port, sealed, nonce), 'a second request after the first: nobody listens any more')
    # (Her own psi: the account accepts the token and claims the welcome payment, as every new account does.)
    dora.claim_welcome()
    receipt = dora.call('tokens', 'send', {'token': 1, 'to': 'alice', 'amount': '1', 'memo': 'from the browser', 'require_ack': False})
    check(len(receipt['transaction']) == 64, 'and a transaction signed with the handed-off secp256k1 key is applied')
    dora.psicl('logout')

    # 2. What is refused, each with its words.
    result, got = run('wait:1500 dump', lambda link, code: page.post(page.parse_link(link)[1], sealed_for(link)[2], b'not the nonce 16'))
    check(got[0] == 403 and 'did not sign the terminal in' in got[1] and 'Waiting for your browser' in result.stdout.split('----\n')[1],
          'a POST with another nonce is refused (its tab says to look at the terminal) and the terminal goes on waiting')
    result, got = run('until:had_expired dump', lambda link, code: post(link, code, expires=-5))
    check(got[1] == 200 and 'Not signed in' in got[2] and 'The response had expired before it arrived' in result.stdout, 'an expired record: said so')
    result, got = run('until:another_network dump', lambda link, code: post(link, code, chain_id='00' * 32))
    check('Not signed in' in got[2] and 'for another network than the one this terminal is connected to' in result.stdout,
          'a record for another network: said so')
    result, got = run('until:is_not_' + name + ' dump', lambda link, code: post(link, code, key=t.wif_key()))
    check('Not signed in' in got[2] and "This key is not %s's key on this network" % name in result.stdout,
          'a key that is not the account\'s: the node says so, and nothing is signed in')
    result, got = run('until:No_browser_reached dump', lambda link, code: None, PSICL_SIGNIN_TIMEOUT_S='3')
    timed_out = result.stdout.split('----\n')[1]
    check('No browser reached this terminal in time' in timed_out and 'Paste the response' in timed_out,
          'nothing came in time: said so, and the paste is offered')
    # A record for another account than the one the terminal was told; a record with no vault secret; a record of another version.
    result, got = run('until:started_for dump', lambda link, code: post(link, code, account='alice'))
    check('Not signed in' in got[2] and 'is for the account alice, and this sign-in was started for ' + name in ' '.join(result.stdout.split()),
          'a record for another account than the one this terminal showed its code for: refused, said so')
    result, got = run('until:not_a_sign-in_record dump', lambda link, code: post(link, code, secret=None))
    check('Not signed in' in got[2], 'a record with the signing key alone (no vault secret): no sign-in record, nothing is taken in')
    result, got = run('until:different_versions dump', lambda link, code: post(link, code, v=1))
    check('Not signed in' in got[2] and 'Update the older one' in ' '.join(result.stdout.split()),
          'a record of another version: the terminal says the page and psicl are of different versions, and what to do, on a screen 120 wide (the sentence is longer than a row)')
    check('nobody' in dora.psicl('whoami'), 'none of these signed anything in')

    # 3. No POST: the paste, after the code. (The one-time key is fixed for
    # this run, a test hook, so that the text to paste is known beforehand.)
    fixed = dict(PSICL_TEST_SIGN_IN='1', PSICL_SIGNIN_TEST_KEY=page.b64(bytes([0x11]) * 32), PSICL_SIGNIN_TEST_NONCE=page.b64(bytes(range(16))),
                 PSICL_SIGNIN_PASTE_AFTER_S='0')
    public_key = page.encode(page.mul(int('11' * 32, 16), page.G))
    # (`exact:` types the text as it is: `text:` writes a `_` as a space, and a sealed record has them.)
    pasted = page.seal_record(public_key, bytes(range(16)), chain, name, 'secp256k1', wif, int(time.time()) + 300)
    seen = {}

    def keep(link, code):
        key, port, nonce, machine = page.parse_link(link)
        seen.update(port=port, code=code, computed=page.code_of(key, nonce, port, machine, name))
    result, _ = run('wait:1200 dump p until:Paste_the_response dump exact:' + pasted + ' Enter wait:30000', keep, **fixed)
    parts = result.stdout.split('----\n')
    show('S2. the paste, offered after a while', parts[1])
    show('S3. the paste screen', parts[2])
    check('p   the browser is on another computer, or this did not work: paste the response' in parts[1],
          'after a while the waiting screen offers the paste')
    check('That text is this account\'s signing key and what reads everything sealed to it, sealed for this terminal. Paste it only here.' in ' '.join(parts[2].split())
          and 'Anybody who asks you to send it to them is trying to take the account.' in parts[2] and seen['code'] in parts[2]
          and 'If a website, a message or a person gave you the link or the code, stop:' in parts[2]
          and 'only a terminal you started yourself shows them.' in parts[2],
          'the paste screen says what the text is, where it belongs, and names the code the page asks for first')
    check(seen['code'] == seen['computed'], 'the code is that link\'s and the account\'s too')
    check('signed in as ' + name in result.stderr and name + ' on' in dora.psicl('whoami'),
          'the pasted response signs the terminal in: the same record, the same checks')
    check(refused(seen['port'], pasted, bytes(range(16))), 'both: the paste came first, a POST after it reaches nobody')

    # 4. The key is replaced in the "browser": this terminal's no longer matches.
    holder = User('dorakeys2' + tail)
    open(holder.home + '/new.wif', 'w').write(t.wif_key() + '\n')
    new_public = holder.psicl('key', 'import', holder.home + '/new.wif', '--name', 'new')
    open(holder.home + '/new.pub', 'w').write(new_public.strip() + '\n')
    t.lock_keys(holder.env)
    replaced = set_active(new_public)
    check(replaced.returncode == 0, 'the account\'s active key is replaced, with the owner key, as the browser does it ' + replaced.stderr.strip()[-200:])
    args = json.dumps({'token': 1, 'to': 'alice', 'amount': '1', 'memo': '', 'require_ack': False})
    told = dora.psicl('call', 'tokens', 'send', args, ok=False)
    check(told.returncode != 0 and "this account's key was replaced; sign in again" in told.stderr,
          'the account\'s key was replaced: the terminal says so, in those words: ' + told.stderr.strip()[:120])
    check(told.stderr.strip().startswith('psicl: key-replaced:'), 'with a kind of its own: key-replaced')
    again = dora.psicl('login', name, ok=False)
    check(again.returncode != 0 and 'the key was replaced; sign in again' in again.stderr and '400' not in again.stderr,
          'and so does signing in again with the old key, in words only: ' + again.stderr.strip()[:110])
    # Opening psicl says so BEFORE the user acts (the key is unlocked, so
    # the node is asked once whether it still takes it), and leads to the
    # sign-in screen for the same account, with the right words.
    opened = dora.psicl('open', '--dev', 'www=' + t.APPS + '/www', '--headless', '--size', '130x30', '--keys', 'until:key_was_replaced dump', ok=False)
    screen = opened.stdout
    check(name + "'s key was replaced: sign in again" in screen.splitlines()[0] if screen else False,
          'opening psicl after the key was replaced: the frame says so at once ' + opened.stderr.strip()[-100:])
    check("%s's key was replaced, so this terminal can no longer act as %s. Sign in again" % (name, name) in screen and 'Sign in with your browser' in screen
          and 'signing in as another account ends that session' not in screen,
          'and the sign-in screen is up, for signing in again as the same account')
    t.lock_keys(dora.env)

    # 5. Nobody is asked for a passphrase to keep the key under: psicl makes
    # one and keeps it (here: in a file of the test's home, by
    # $PSICL_PASSPHRASE_STORE=file; never in a Keychain).
    import stat
    kept_dir, kept_file = dora.home + '/passphrases', dora.home + '/passphrases/' + name
    check(not os.path.exists(kept_dir) and not os.path.exists(alice.home + '/passphrases'),
          'with $PSICL_PASSPHRASE given (every sign-in above), and for alice whose passphrase was typed (V, C9): nothing was made, nothing is kept')
    given = dora.env
    dora.env = {k: v for k, v in given.items() if k != 'PSICL_PASSPHRASE'}
    small = json.dumps({'token': 1, 'to': 'alice', 'amount': '0.01', 'memo': '', 'require_ack': False})

    def kept():
        return open(kept_file).read() if os.path.exists(kept_file) else None

    def mode(path):
        return stat.S_IMODE(os.lstat(path).st_mode)

    def locked_send(env=None):
        """A transfer by a psicl with no terminal, the vault process ended first: the key is locked."""
        t.lock_keys(dora.env)
        return subprocess.run([t.PSICL, *dora.node, *dora.dev, 'call', 'tokens', 'send', small], env=env or dora.env,
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)

    def written(result):
        log = open(dora.home + '/dev.log', errors='replace').read() if os.path.exists(dora.home + '/dev.log') else ''
        return result.stdout + result.stderr + log + (open(link_file).read() if os.path.exists(link_file) else '')
    try:
        dora.psicl('logout')
        new_wif = open(holder.home + '/new.wif').read().strip()
        # (`to_screen` types the account's name between choosing the browser and the link, and nothing else.)
        result, got = run('wait:30000', lambda link, code: post(link, code, key=new_wif))
        waiting = result.stdout.split('----\n')[0]
        flat = ' '.join(waiting.split())
        show('S4. the sign-in screen with no passphrase given: the link at once', waiting)
        check('/cli-login.html#v=3&k=' in waiting and 'Type it there:' in waiting and 'A passphrase to keep it under' not in waiting,
              'no passphrase given: after the account is said the link is shown AT ONCE, no passphrase was typed and none is asked')
        check('This terminal keeps the key\'s passphrase in a file only you can read: anyone who can read your files can use this account from this machine.' in flat
              and 'If a website, a message or a person gave you a link or a code, stop' in flat,
              'the screen says, plainly, that the passphrase rests in a file; the warning about links and codes is there as before')
        check(got and got[1] == 200 and 'signed in as ' + name in result.stderr and name + ' on' in dora.psicl('whoami'),
              'the page delivers, and the terminal is signed in as dora')
        first = kept()
        check(first is not None and len(first) == 43 and mode(kept_file) == 0o600 and mode(kept_dir) == 0o700 and os.listdir(kept_dir) == [name],
              'the passphrase psicl made is kept: one file, 0600, in a directory that is 0700 (32 random bytes, base64url)')
        check(first is not None and first not in written(result) and 'in a file only you can read' in result.stderr,
              'it is on no screen, in no log and not in the link; that it rests in a file is said once more when the session is over')
        dora.call('profiles', 'grant', {'app': 'tokens'})
        # A second start with the same home: the key is locked, nobody is there to ask, nothing is given.
        sent = locked_send()
        check(sent.returncode == 0 and 'transaction' in sent.stdout, 'a second psicl on that home, the key locked and no passphrase given: it signs, unasked ' + sent.stderr.strip()[-120:])
        t.lock_keys(dora.env)
        screen = dora.headless('until:psi s text:alice Tab text:0.01 Tab Tab Enter until:Sent_0.01', typed=True)
        check('Sent 0.0100 psi to @alice' in screen and 'Passphrase' not in screen,
              'and a terminal opened on it (the key locked again) sends without the question for a passphrase')
        # Signing out removes it; the key nobody could open any more is DELETED (no file of it is left, put aside or not).
        before = set(os.listdir(dora.home + '/keys'))
        out = subprocess.run([t.PSICL, 'logout'], env=dora.env, capture_output=True, text=True, timeout=60)
        after = set(os.listdir(dora.home + '/keys'))
        check(kept() is None and name not in dora.psicl('key', 'list').split(),
              'signing out removes the kept passphrase, and the key it alone could open is no longer the vault\'s')
        check(name + '.key' in before and after <= before - {name + '.key'},
              'that key\'s file is deleted once its passphrase is confirmed gone: nothing of it is left put aside (%s)' % sorted(after - before))
        check(out.returncode == 0 and 'could not be removed' not in out.stderr and 'put aside' not in out.stderr,
              'nothing remains, so signing out says nothing of a passphrase or a file left behind: ' + out.stderr.strip()[-100:])
        result, got = run('wait:30000', lambda link, code: post(link, code, key=new_wif))
        second = kept()
        check('signed in as ' + name in result.stderr and second and second != first, 'signing in again: the link at once again, and a NEW passphrase is kept')
        # Signed in (a terminal of the broker process, unless this run is private): the key is replaced in the
        # browser, the sign-in screen comes up, and the browser hands the new key off to THAT session.
        open(holder.home + '/third.wif', 'w').write(t.wif_key() + '\n')
        third_public = holder.psicl('key', 'import', holder.home + '/third.wif', '--name', 'third')
        t.lock_keys(holder.env)
        check(set_active(third_public).returncode == 0, 'the key is replaced once more, in the browser')
        third_wif = open(holder.home + '/third.wif').read().strip()
        result, got = run('wait:30000', lambda link, code: post(link, code, key=third_wif),
                          to='until:key_was_replaced Enter until:Which_account Enter until:Type_it_there dump ')
        third = kept()
        check(got and got[1] == 200 and 'signed in as ' + name in result.stderr and third and third not in (first, second) and third not in written(result),
              'signed in, the key replaced: the sign-in screen shows the link at once there too, and the new key\'s passphrase is kept (a new one, shown nowhere)' + ' ' + result.stderr.strip()[-160:])
        if not os.environ.get('PSICL_PRIVATE'):
            check('the passphrase lent to the broker process is kept now' in open(dora.home + '/dev.log', errors='replace').read(),
                  'through the broker process: it put the key under the passphrase the terminal lent it, and the TERMINAL kept it (the broker process writes nothing)')
        sent = locked_send()
        check(sent.returncode == 0, 'and it opens the new key for the next psicl, unasked ' + sent.stderr.strip()[-120:])
        # ANOTHER account of this terminal's vault whose key psicl keeps a passphrase for (as a hand-off of
        # alice's key to this home would have left it: her key under a made passphrase, that passphrase in a
        # file of this home). The terminal lends its broker process the passphrase of the SESSION's key only;
        # choosing the other account on the sign-in screen, its key locked, the broker process asks its
        # terminal for that one key's, and nobody is asked for a passphrase.
        made = 'a-made-passphrase-of-43-characters-for-alice'[:43]
        alice_file, alice_kept = dora.home + '/alice.pem', kept_dir + '/alice'
        try:
            open(alice_file, 'w').write(alice.export('alice'))
            taken = subprocess.run([t.PSICL, 'key', 'import', alice_file, '--name', 'alice'], env=dict(dora.env, PSICL_PASSPHRASE=made), capture_output=True, text=True, timeout=60)
            os.remove(alice_file)
            fd = os.open(alice_kept, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
            os.write(fd, made.encode())
            os.close(fd)
            log_at = os.path.getsize(dora.home + '/dev.log') if os.path.exists(dora.home + '/dev.log') else 0

            def switched(to):
                t.lock_keys(dora.env)
                result = subprocess.run([t.PSICL, *dora.node, *dora.dev, 'open', '--dev', 'www=' + t.APPS + '/www', '--headless', '--size', '120x30', '--keys',
                                         'until:s_another_account s until:its_key_is_in_this_terminal Down Enter wait:30000'],
                                        env=dora.env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)
                return ('signed in as ' + to in result.stderr and to + ' on' in dora.psicl('whoami') and 'The passphrase of the key' not in result.stdout
                        and made not in result.stdout + result.stderr and (kept() or '-') not in result.stdout + result.stderr), result.stderr.strip()[-120:]
            ok, said = switched('alice')
            check(taken.returncode == 0 and ok, 'the other account chosen on the sign-in screen, its key locked: signed in as alice, no passphrase asked for or shown ' + said)
            ok, said = switched(name)
            check(ok, 'and back to dora the same way, from alice\'s session ' + said)
            if not os.environ.get('PSICL_PRIVATE'):
                log = open(dora.home + '/dev.log', errors='replace').read()[log_at:]
                check('the broker process asked for what is kept for the key `alice`: lent' in log and 'asked for what is kept for the key `%s`: lent' % name in log,
                      'through the broker process: it was lent the session\'s key\'s passphrase only, and asked its terminal for the other key\'s by name')
                check(made not in log and (kept() or '-') not in log, 'and neither passphrase is in the developer\'s log')
        finally:
            t.lock_keys(dora.env)
            for left in [alice_file, alice_kept, dora.home + '/keys/alice.key']:
                if os.path.exists(left):
                    os.remove(left)
        # A passphrase of the user's own, asked for explicitly: psicl keeps none after it.
        own = 'words of my own'
        changed = subprocess.run([t.PSICL, 'key', 'passphrase', name], input=own + '\n', env=dora.env, capture_output=True, text=True, timeout=60)
        check(changed.returncode == 0 and kept() is None and own not in changed.stdout + changed.stderr,
              '`psicl key passphrase`: the key is put under a passphrase of the user\'s own (read from the input, never an argument) and the kept one is removed ' + changed.stderr.strip()[-100:])
        asked = locked_send()
        check(asked.returncode != 0 and 'the key is locked' in asked.stderr, 'after it nothing opens the key unasked: ' + asked.stderr.strip()[-80:])
        sent = locked_send(env=dict(dora.env, PSICL_PASSPHRASE=own))
        check(sent.returncode == 0 and kept() is None and not os.listdir(kept_dir), 'the user\'s own passphrase opens it, and with one given nothing is kept')
    finally:
        dora.env = given
        t.stop_vault(dora.env)

#!/usr/bin/env python3
"""The landing page on a terminal (www's view) with MORE THAN NINE APPS,
through `clpsi open --headless`, against a node that is already running.

What is checked, each on what the screen shows:

  order   the apps are in the same order in two runs (each with a broker
          process of its own), and that order is the one list's
          (rust/psibase_client_plugin/apps.txt), then the apps it does not
          name by their account's name
  number  an app past the ninth is opened by its two digits; "1" waits for
          a second digit, says so, and opens app 1 when none comes; a
          digit no longer number begins with opens at once
  press   a press on the row of the last app opens it
  scroll  on a terminal of 80x24 the list scrolls with the selection: the
          selected app is on the screen at every step down to the last,
          Enter opens it, and "o signs out" is on the screen all the way

It makes nothing on the chain and no account: the user is whoever is
signed in in $CLPSI_HOME, which must be given (never the user's own
~/.clpsi) and whose vault opens with $CLPSI_PASSPHRASE.

Environment:
  CLPSI            the clpsi binary
  CLPSI_NODE_ARGS  how clpsi reaches the node, e.g.
                   "-a http://net.localhost/ --proxy unix:/path/socket"
  CLPSI_APPS       what rust/clpsi/dev-build.sh wrote: www/, tokens/, shop/, ...
  CLPSI_HOME       a scratch home with a signed-in user
  CLPSI_WWW        another directory for www's modules [$CLPSI_APPS/www]

The apps: those of $CLPSI_APPS that have a view, and the test view of
shop/ three more times under other names (alpha, beta, gamma), none of
which is an account on the chain: at least eleven. The last line counts
the checks; the exit status is 1 if one failed.
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def given(name):
    value = os.environ.get(name)
    if not value:
        sys.exit('%s is not set (see the head of %s)' % (name, __file__))
    return value


CLPSI = given('CLPSI')
NODE = given('CLPSI_NODE_ARGS').split()
APPS = given('CLPSI_APPS')
HOME_DIR = os.path.realpath(given('CLPSI_HOME'))
if HOME_DIR == os.path.realpath(os.path.expanduser('~/.clpsi')):
    sys.exit('CLPSI_HOME is the user\'s own: give a scratch home')
WWW = os.environ.get('CLPSI_WWW', APPS + '/www')
ENV = dict(os.environ, CLPSI_PASSPHRASE_STORE='file', CLPSI_NO_BROWSER='1')

DEV = ['--dev', 'www=' + WWW]
for app in ['tokens', 'symbol', 'profiles', 'contacts', 'ipfs', 'vserver', 'exchange', 'shop', 'future']:
    if os.path.exists('%s/%s/cli/cli.wasm' % (APPS, app)):
        DEV += ['--dev', '%s=%s/%s' % (app, APPS, app)]
for app in ['gamma', 'alpha', 'beta']:
    DEV += ['--dev', '%s=%s/shop' % (app, APPS)]

# The one list: an app's name -> its place, and -> its account.
LISTED = {}
ACCOUNT = {}
for line in open(os.path.join(HERE, '..', '..', 'psibase_client_plugin', 'apps.txt')):
    parts = [part.strip() for part in line.split('|')]
    if len(parts) >= 2 and not line.startswith('#'):
        LISTED[parts[1]] = len(LISTED)
        ACCOUNT[parts[1]] = parts[0]

checks = failed = 0


def check(ok, what, shown=''):
    global checks, failed
    checks += 1
    if not ok:
        failed += 1
    print('  %s  %s' % ('ok  ' if ok else 'FAIL', what))
    if not ok and shown:
        print(shown)


def headless(keys, size, new_broker=False):
    """The screens `dump` wrote and the last one; None if a wait ran out."""
    if new_broker:
        subprocess.run([CLPSI, *NODE, 'broker', 'stop'], env=ENV, capture_output=True)
    result = subprocess.run([CLPSI, *NODE, *DEV, 'open', '--headless', '--size', size, '--keys', keys],
                            env=ENV, capture_output=True, text=True, timeout=300)
    if result.returncode != 0:
        print('      clpsi (%s): %s' % (keys, result.stderr.strip()[-300:]))
        return None
    return result.stdout.split('----\n')


ROW = re.compile(r'^[▸ ] +(\d+)  (.*?)(?:  +open, live in the background)?\s*$')


def apps_of(screen):
    """(number, name) of every app's row on a screen."""
    rows = [ROW.match(line) for line in screen.splitlines()[1:-1]]
    return [(int(row.group(1)), row.group(2).strip()) for row in rows if row]


def in_front(screen):
    """The app the client's bar names."""
    found = re.search(r'clpsi +(\S+) │', screen.splitlines()[0]) if screen else None
    return found.group(1) if found else None


def order():
    print('order: the same in every run, and the one list\'s')
    runs = [headless('until:Your_apps wait:2000 dump', '120x60', new_broker=True) for _ in range(3)]
    if any(run is None for run in runs):
        return check(False, 'the landing page opens'), None
    lists = [apps_of(run[0]) for run in runs]
    names = [name for _, name in lists[0]]
    check(len(names) >= 11, 'at least eleven apps are listed: %d' % len(names), runs[0][0])
    check([number for number, _ in lists[0]] == list(range(1, len(names) + 1)), 'numbered from 1 with no gap')
    check(lists[0] == lists[1] == lists[2], 'three runs, each with a new broker process, list them in one order',
          '\n'.join(str(l) for l in lists))
    # Where each stands in the one list (an app it does not name: after all of them, by its name).
    key = [(LISTED.get(name, len(LISTED)), '' if name in LISTED else name) for name in names]
    check(key == sorted(key) and any(name in LISTED for name in names) and any(name not in LISTED for name in names),
          'the order is the one list\'s (apps.txt), then the apps it does not name by name: %s' % ', '.join(names))
    return names


def number(names):
    print('number: every app is opened by its number')
    count = len(names)
    # Two apps past the ninth that the one list does not name: the bar names them as the row does.
    late = [(i + 1, name) for i, name in enumerate(names) if i >= 9 and name not in LISTED and name != 'future']
    if len(late) < 2:
        return check(False, 'two apps past the ninth to open: %s' % names)
    (n1, a1), (n2, a2) = late[0], late[-1]
    second = ACCOUNT.get(names[1], names[1])
    keys = ('until:Your_apps wait:1500 {d1} until:{a1}_│ dump F1 until:Your_apps {d2} until:{a2}_│ dump '
            'F1 until:Your_apps 1 until:Enter_opens_Wallet dump until:tokens_│ dump '
            'F1 until:Your_apps 1 Enter until:tokens_│ dump F1 until:Your_apps 2 until:{a3}_│ dump').format(
                d1=' '.join(str(n1)), a1=a1, d2=' '.join(str(n2)), a2=a2, a3=second)
    parts = headless(keys, '120x60')
    if parts is None:
        return check(False, 'typing %d opens %s, %d opens %s, 1 waits and opens the wallet (a wait ran out)' % (n1, a1, n2, a2))
    check(in_front(parts[0]) == a1, 'typing %d opens app %d, %s' % (n1, n1, a1), parts[0])
    check(in_front(parts[1]) == a2, 'typing %d opens app %d, %s' % (n2, n2, a2), parts[1])
    said = '1: Enter opens Wallet; or type the next digit (up to %d).' % count
    check(in_front(parts[2]) == 'www' and said in parts[2] and '▸  1  Wallet' in parts[2],
          '1 alone opens nothing yet: app 1 is selected and the page says what happens next', parts[2])
    check(in_front(parts[3]) == 'tokens', 'and with no second digit the wallet opens', parts[3])
    check(in_front(parts[4]) == 'tokens', '1 and Enter opens the wallet without the wait', parts[4])
    check(in_front(parts[5]) == second, '2 begins no longer number: it opens at once (%s)' % second, parts[5])


def press(names):
    print('press: a row past the ninth can be pressed')
    last = len(names)
    name = names[-1]
    parts = headless('until:Your_apps wait:1500 clickon:%d__%s until:%s_│ dump' % (last, name, name), '120x60')
    check(parts is not None and in_front(parts[0]) == name, 'a press on the row of app %d opens it (%s)' % (last, name),
          parts[0] if parts else '')


def scroll(names):
    print('scroll: 80x24, the list follows the selection; signing out stays on the screen')
    count = len(names)
    parts = headless('until:Your_apps wait:1500 dump ' + 'Down dump ' * (count - 1) + 'Enter until:%s_│ dump' % names[-1], '80x24')
    if parts is None:
        return check(False, 'down to the last app and Enter (a wait ran out)')
    steps = parts[:count]
    check(len(apps_of(steps[0])) < count and '↓ more below' in steps[0], 'not every app fits, and the page says there are more below', steps[0])
    shown = [('▸ %2d  %s' % (i + 1, names[i])) in step for i, step in enumerate(steps)]
    check(all(shown), 'the selected app is on the screen at every step down (%d steps)' % count,
          steps[shown.index(False)] if not all(shown) else '')
    kept = ['s signs in as another account   o signs out' in step and len(step.splitlines()) <= 24 for step in steps]
    check(all(kept), '"s signs in as another account   o signs out" is on the screen at every step',
          steps[kept.index(False)] if not all(kept) else '')
    check('↑ more above' in steps[-1] and '%d to %d of %d' % (apps_of(steps[-1])[0][0], count, count) in steps[-1],
          'at the last app the page says which apps are shown and that there are more above', steps[-1])
    check(in_front(parts[count]) == names[-1], 'Enter opens the last app (%s)' % names[-1], parts[count])
    return steps


def main():
    names = order()
    if names and len(names) >= 11:
        number(names)
        press(names)
        steps = scroll(names)
        if steps and '--show' in sys.argv:
            print('\n80x24, as opened:\n' + steps[0] + '\n80x24, at the last app:\n' + steps[-1])
    print('%d checks, %d failed' % (checks, failed))
    sys.exit(1 if failed or not names else 0)


main()

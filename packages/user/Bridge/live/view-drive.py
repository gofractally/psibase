#!/usr/bin/env python3
"""THE BRIDGE'S FULL-SCREEN TERMINAL VIEW, DRIVEN FOR REAL
(gofractally/psibase#2449): `clpsi open bridge` in a pseudo-terminal
(Python's pty), keys written as a keyboard sends them, each screen
written out as text.

    STEPS=<file of steps> view-drive.py <screens.txt> <clpsi> [clpsi's options…] open bridge

A step is one line:
    wait <text>     until the screen shows the text (two minutes at most)
    gone <text>     until it no longer does
    snap <title>    write the screen under that title
    key <name>      Enter, Esc, Down, Up, Tab, CtrlC, or one character
    type <text>     the characters one after another: how a terminal delivers a paste
    sleep <seconds>
A text that the screen breaks over two rows is not found by `wait`:
wait for a part of it that stays on one row.

The small terminal that reads clpsi's bytes back is the `Screen` class of
rust/clpsi/tests/pty_test.py, taken by its text so that nothing else of
that test runs. clpsi needs vault.wasm beside it (rust/clpsi/dev-build.sh
says how), a signed-in account (`clpsi key import`, `clpsi login`), and,
to receive, the other chain's two provider hosts on the account's list
(`clpsi outside allow bridge relay.<provider> --via relay`, and merkle.).
"""
import os, pty, re, select, struct, fcntl, termios, time, sys, codecs, unicodedata

SRC = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..', '..', 'rust', 'clpsi', 'tests', 'pty_test.py')
text = open(SRC).read()
start = text.index('class Screen:'); end = text.index('\ndef wait_exit')
ns = {'re': re, 'codecs': codecs, 'unicodedata': unicodedata}
exec(text[start:end], ns)
Screen = ns['Screen']

COLS, ROWS = 110, 42
OUT = sys.argv[1]
ARGS = sys.argv[2:]

pid, fd = pty.fork()
if pid == 0:
    os.execvp(ARGS[0], ARGS)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', ROWS, COLS, 0, 0))
os.kill(pid, 28)  # SIGWINCH
screen = Screen(COLS, ROWS)
log = open(OUT, 'w')

def pump(seconds):
    until = time.time() + seconds
    while time.time() < until:
        r, _, _ = select.select([fd], [], [], 0.1)
        if r:
            try:
                data = os.read(fd, 65536)
            except OSError:
                return False
            if not data:
                return False
            screen.feed(data)
    return True

def wait(shown, what, seconds=120):
    until = time.time() + seconds
    while time.time() < until:
        pump(0.3)
        if shown(screen.text()):
            return True
    snap('TIMED OUT waiting for: ' + what)
    return False

def snap(title):
    log.write('\n===== ' + title + ' =====\n')
    lines = [l.rstrip() for l in screen.text().split('\n')]
    while lines and not lines[-1]:
        lines.pop()
    log.write('\n'.join(lines) + '\n')
    log.flush()

def keys(data):
    os.write(fd, data if isinstance(data, bytes) else data.encode())

steps = open(os.environ['STEPS']).read().split('\n')
ok = True
for step in steps:
    step = step.rstrip('\n')
    if not step or step.startswith('#'):
        continue
    kind, _, rest = step.partition(' ')
    if kind == 'wait':
        ok = wait(lambda s: rest in s, rest) and ok
    elif kind == 'gone':
        ok = wait(lambda s: rest not in s, 'no more: ' + rest) and ok
    elif kind == 'snap':
        pump(1.0); snap(rest)
    elif kind == 'key':
        keys({'Enter': b'\r', 'Esc': b'\x1b', 'Down': b'\x1b[B', 'Up': b'\x1b[A', 'Tab': b'\t', 'CtrlC': b'\x03'}.get(rest, rest.encode()))
        pump(0.5)
    elif kind == 'type':
        # A paste, as a terminal delivers it: the characters, one after another.
        keys(rest); pump(0.8)
    elif kind == 'sleep':
        pump(float(rest))
keys(b'\x03'); pump(1.5)
try:
    os.kill(pid, 15)
except OSError:
    pass
log.write('\n===== ' + ('ALL WAITS MET' if ok else 'A WAIT TIMED OUT') + ' =====\n')
log.close()
sys.exit(0 if ok else 1)

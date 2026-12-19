#!/usr/bin/env python3
"""The interactive terminal, in a real pseudo-terminal, against a real node.

wallet_test.py drives `clpsi open --headless`: keys as words, the screen as
text. Nobody uses that. This drives what a person uses: `clpsi open` on a
tty, in raw mode, on the alternate screen, with the mouse captured. Each
clpsi here runs in a pseudo-terminal of its own (a session of its own, the
pty its controlling terminal, under a `sh` that stands for the user's
shell); the test writes the bytes a keyboard and a mouse send, changes the
window's size, and reads what clpsi writes back, through a small terminal
(`Screen`, below: cursor moves, clears, the modes; colours ignored).

  P1  attached to the broker process: the landing page draws; arrows,
      Enter, Esc, F1, Ctrl-G; presses of the pointer; the window's size
      changed (TIOCSWINSZ, and the SIGWINCH it sends) redraws at the new size; a second
      `clpsi open` in another pty while the first is attached is a
      second terminal of the same broker process (its keys move nothing
      on the first's screen); Ctrl-C leaves: the tty is as it
      was found (termios equal, the alternate screen left, the cursor
      shown, the mouse let go of); the broker process ends after its
      grace: no process, no socket, the lock free
  P2  a hang-up (the pty's master closed) ends the terminal, and the
      broker process after its grace, as cleanly
  P3  the broker process is nobody's terminal's: a session of its own, no
      controlling terminal; the terminal that started it leaves, another
      attaches within the grace, the first one's pty is closed: the
      second keeps working, with the same process
  P4  an app that does not open: the terminal is told why, in the words
      a private clpsi says, and the broker process stays for the next
  P5  the broker process killed under a terminal: the terminal says so
      on the whole screen, and Enter starts another
  P6  the same as P1 and P2 with `--private` (no broker process)

Nothing here waits by sleeping: every wait is for what the screen shows,
for a process to end, or (once, P5) for the 700 ms in which clpsi itself
does not take Enter on a notice, counted from when the notice was SEEN.

Every clpsi of this test has its own home (CLPSI_HOME: a directory beside
the test's chain, never the user's `~/.clpsi`), its own node (a unix
socket in the chain's directory) and its own port, all passed explicitly.
The processes it ends are the ones it started: it knows their pids.

  CLPSI, CLPSI_NODE, CLPSI_DEV, CLPSI_ECHO, CLPSI_APPS as wallet_test.py;
  CLPSI_PORT [8778], CLPSI_CHAIN [$TMPDIR/clpsi-pty-chain].
  --keep leaves the chain running.
"""
import codecs
import fcntl
import os
import re
import select
import signal
import stat
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unicodedata

os.environ.setdefault('CLPSI_PORT', '8778')
os.environ.setdefault('CLPSI_CHAIN', tempfile.gettempdir() + '/clpsi-pty-chain')
# (What a run of this test is not told by whoever starts it: every clpsi
# of it is a terminal of the broker process unless it says `--private`.)
os.environ.pop('CLPSI_PRIVATE', None)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wallet_test as w  # noqa: E402
check = w.check

WAIT = 90          # the most any one wait takes, in seconds, on a busy machine
SHORT_GRACE = '1500'
LONG_GRACE = '600000'
ENDED = re.compile(r'__ENDED (\d+)__')


class Screen:
    """What a terminal shows of the bytes written to it: enough of one to
    read clpsi's screen back. Characters go where the cursor is; the
    cursor is moved (CSI H, A to D, G, d; CR, LF, BS); the screen and
    lines are cleared (CSI J, K); the alternate screen, the cursor's
    visibility and the mouse modes are noted (CSI ? h / l). Colours and
    styles (CSI m) and everything else are read and ignored."""

    CSI = re.compile(r'\x1b\[([?<>=]?)([0-9;:]*)([ -/]*)([@-~])')
    CSI_OPEN = re.compile(r'\x1b\[[?<>=]?[0-9;:]*[ -/]*')
    MOUSE = (1000, 1002, 1003, 1006, 1015)

    def __init__(self, cols, rows):
        self.decoder = codecs.getincrementaldecoder('utf-8')('replace')
        self.pending = ''
        self.transcript = ''
        self.alternate = False
        self.cursor = True
        self.modes = {}
        self.entered = 0   # how many times the alternate screen was entered
        self.resize(cols, rows)

    def resize(self, cols, rows):
        """A window of another size: empty, so that what is read on it
        afterwards was drawn for it."""
        self.cols, self.rows = cols, rows
        self.cells = [[' '] * cols for _ in range(rows)]
        self.x = self.y = 0

    def clear(self):
        self.cells = [[' '] * self.cols for _ in range(self.rows)]

    def feed(self, data):
        text = self.pending + self.decoder.decode(data)
        self.pending = ''
        i, n = 0, len(text)
        while i < n:
            ch = text[i]
            if ch == '\x1b':
                if i + 1 >= n:
                    self.pending = text[i:]
                    break
                if text[i + 1] == '[':
                    m = self.CSI.match(text, i)
                    if not m:
                        if self.CSI_OPEN.fullmatch(text, i):
                            self.pending = text[i:]
                            break
                        i += 2
                        continue
                    self.csi(m.group(1), m.group(2), m.group(4))
                    i = m.end()
                    continue
                if text[i + 1] == ']':
                    ends = [e for e in (text.find('\x07', i), text.find('\x1b\\', i)) if e >= 0]
                    if not ends:
                        self.pending = text[i:]
                        break
                    i = min(ends) + 1
                    continue
                i += 2
                continue
            if ch == '\r':
                self.x = 0
            elif ch == '\n':
                self.y = min(self.y + 1, self.rows - 1)
            elif ch == '\b':
                self.x = max(0, self.x - 1)
            elif ch >= ' ' and ch != '\x7f':
                self.put(ch)
            i += 1
        consumed = text[:len(text) - len(self.pending)] if self.pending else text
        self.transcript += consumed

    def put(self, ch):
        if unicodedata.combining(ch):
            return
        width = 2 if unicodedata.east_asian_width(ch) in ('W', 'F') else 1
        x = min(self.x, self.cols - 1)
        self.cells[self.y][x] = ch
        if width == 2 and x + 1 < self.cols:
            self.cells[self.y][x + 1] = ''
        self.x = x + width

    def csi(self, private, params, final):
        numbers = [int(p) if p.isdigit() else 0 for p in re.split('[;:]', params)] if params else []
        first = numbers[0] if numbers else 0
        if private == '?' and final in 'hl':
            on = final == 'h'
            for mode in numbers:
                self.modes[mode] = on
                if mode in (47, 1047, 1049):
                    self.alternate = on
                    self.entered += on
                    self.clear()
                    self.x = self.y = 0
                elif mode == 25:
                    self.cursor = on
            return
        if private:
            return
        if final in 'Hf':
            row = numbers[0] if len(numbers) > 0 and numbers[0] else 1
            col = numbers[1] if len(numbers) > 1 and numbers[1] else 1
            self.y, self.x = min(row, self.rows) - 1, min(col, self.cols) - 1
        elif final == 'A':
            self.y = max(0, self.y - (first or 1))
        elif final == 'B':
            self.y = min(self.rows - 1, self.y + (first or 1))
        elif final == 'C':
            self.x = min(self.cols - 1, self.x + (first or 1))
        elif final == 'D':
            self.x = max(0, self.x - (first or 1))
        elif final == 'G':
            self.x = min(self.cols, first or 1) - 1
        elif final == 'd':
            self.y = min(self.rows, first or 1) - 1
        elif final == 'J':
            if first in (2, 3):
                self.clear()
            elif first == 0:
                self.erase(self.y, self.x, self.cols)
                for y in range(self.y + 1, self.rows):
                    self.erase(y, 0, self.cols)
            elif first == 1:
                for y in range(self.y):
                    self.erase(y, 0, self.cols)
                self.erase(self.y, 0, self.x + 1)
        elif final == 'K':
            start, end = {0: (self.x, self.cols), 1: (0, self.x + 1), 2: (0, self.cols)}.get(first, (0, 0))
            self.erase(self.y, start, end)

    def erase(self, y, start, end):
        for x in range(max(0, start), min(self.cols, end)):
            self.cells[y][x] = ' '

    def row(self, y):
        return ''.join(self.cells[y]).rstrip()

    def text(self):
        return '\n'.join(self.row(y) for y in range(self.rows))

    def find(self, text):
        """Where the screen first shows a text: (column, row), or nothing."""
        for y in range(self.rows):
            at = ''.join(self.cells[y]).find(text)
            if at >= 0:
                return at, y
        return None

    def mouse(self):
        return any(self.modes.get(mode) for mode in self.MOUSE)


def wait_exit(pid, seconds):
    """Waits for a process (a child or not) to end, by being told: at most
    `seconds`. True: it has ended (or there was none)."""
    if hasattr(select, 'kqueue'):
        queue = select.kqueue()
        try:
            event = select.kevent(pid, filter=select.KQ_FILTER_PROC, flags=select.KQ_EV_ADD | select.KQ_EV_ONESHOT,
                                  fflags=select.KQ_NOTE_EXIT)
            try:
                return bool(queue.control([event], 1, seconds))
            except ProcessLookupError:
                return True
        finally:
            queue.close()
    if hasattr(os, 'pidfd_open'):
        try:
            fd = os.pidfd_open(pid)
        except ProcessLookupError:
            return True
        try:
            return bool(select.select([fd], [], [], seconds)[0])
        finally:
            os.close(fd)
    end = time.time() + seconds   # (neither: asked, a few times a second)
    while time.time() < end and alive(pid):
        time.sleep(0.05)
    return not alive(pid)


def alive(pid):
    """Whether a process is there and has not ended (a process that ended
    and whose parent has not asked after it yet is not alive)."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    state = subprocess.run(['ps', '-o', 'stat=', '-p', str(pid)], capture_output=True, text=True).stdout.strip()
    return bool(state) and not state.startswith('Z')


def children(pid):
    out = subprocess.run(['pgrep', '-P', str(pid)], capture_output=True, text=True).stdout.split()
    return [int(p) for p in out]


TERMINALS = []


class Terminal:
    """One `clpsi open` in a pseudo-terminal of its own. The pty's slave is
    the controlling terminal of a new session whose leader is a `sh` (the
    user's shell, as far as clpsi can tell): it runs clpsi, says how it
    ended (`__ENDED <code>__`), and stays, holding the tty, so that the
    tty's state after clpsi can be read."""

    def __init__(self, user, *args, cols=100, rows=30, env=None, command='open', browser=False):
        self.user = user
        self.master, self.slave = os.openpty()
        fcntl.ioctl(self.slave, termios.TIOCSWINSZ, struct.pack('HHHH', rows, cols, 0, 0))
        self.before = termios.tcgetattr(self.slave)
        self.screen = Screen(cols, rows)
        # (`browser`: without `--no-browser`. What would be opened is the
        # stand-in first on this test's PATH, never a browser: `main`.)
        command = [w.CLPSI, *user.node, *user.dev, *([] if browser else ['--no-browser']), command, *args]
        script = '"$@"; printf "\\n__ENDED %s__\\n" "$?"; read _'
        self.sh = subprocess.Popen(['/bin/sh', '-c', script, 'sh', *command], stdin=self.slave, stdout=self.slave,
                                   stderr=self.slave, env=env or user.env, start_new_session=True,
                                   preexec_fn=lambda: fcntl.ioctl(0, termios.TIOCSCTTY, 0))
        os.set_blocking(self.master, False)
        TERMINALS.append(self)

    def pump(self, seconds):
        """Reads what was written to the terminal, waiting at most
        `seconds` for some. False: nothing came."""
        if self.master is None or not select.select([self.master], [], [], max(0, seconds))[0]:
            return False
        try:
            data = os.read(self.master, 1 << 16)
        except (BlockingIOError, InterruptedError):
            return True
        except OSError:
            return False
        if not data:
            return False
        self.screen.feed(data)
        return True

    def until(self, shown, what, seconds=WAIT):
        """Waits until the screen is as `shown` says (a text, or a
        function of the screen): for what is drawn, never for time."""
        test = (lambda s: shown in s.text()) if isinstance(shown, str) else shown
        end = time.time() + seconds
        while not test(self.screen):
            left = end - time.time()
            if left <= 0 or (not self.pump(left) and time.time() >= end):
                raise AssertionError('the terminal never showed: %s\n--- its screen (%dx%d) ---\n%s\n--- the end of what was written to it ---\n%r'
                                     % (what, self.screen.cols, self.screen.rows, self.screen.text(), self.screen.transcript[-600:]))
        return self.screen.text()

    def send(self, data):
        os.write(self.master, data)

    def press(self, text):
        """A press and release of the left button on the first place the
        screen shows a text, as a terminal reports them (SGR, 1006)."""
        at = self.screen.find(text)
        if at is None:
            raise AssertionError('the screen does not show `%s` to press on:\n%s' % (text, self.screen.text()))
        x, y = at[0] + 1, at[1] + 1
        self.send(b'\x1b[<0;%d;%dM' % (x, y))
        self.send(b'\x1b[<0;%d;%dm' % (x, y))

    def resize(self, cols, rows):
        """The window's size changes: the tty is told (TIOCSWINSZ), and
        the kernel tells its foreground processes (SIGWINCH), once, as
        for a real window. NOT once more from here: a key that reaches
        clpsi in the same instant as a SIGWINCH is held back until the
        next key (crossterm's reader returns at the signal and does not
        read the tty it was also told of; see the README), and a second
        signal could still be on its way when the redraw is seen and the
        next key sent."""
        self.screen.resize(cols, rows)
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack('HHHH', rows, cols, 0, 0))

    def clpsi(self):
        """The pid of the clpsi on this terminal (the shell's child)."""
        pids = children(self.sh.pid)
        if len(pids) != 1:
            raise AssertionError('the shell of a terminal has one child, clpsi: %s' % pids)
        return pids[0]

    def raw(self):
        """Whether the tty is in raw mode: no line editing, no echo, no signals from keys."""
        lflag = termios.tcgetattr(self.slave)[3]
        return not lflag & (termios.ICANON | termios.ECHO | termios.ISIG)

    def ended(self, seconds=WAIT):
        """Waits until clpsi has ended on this terminal: its exit code."""
        self.until(lambda s: ENDED.search(s.transcript), 'clpsi ended', seconds)
        return int(ENDED.search(self.screen.transcript).group(1))

    def as_found(self):
        """The tty after clpsi, in words: empty if it is as it was found."""
        wrong = []
        now = termios.tcgetattr(self.slave)
        if now != self.before:
            names = ['iflag', 'oflag', 'cflag', 'lflag', 'ispeed', 'ospeed', 'cc']
            wrong.append('termios differs in ' + ', '.join(n for n, a, b in zip(names, now, self.before) if a != b))
        lflag = now[3]
        for name in ('ICANON', 'ECHO', 'ISIG'):
            if not lflag & getattr(termios, name):
                wrong.append(name + ' is off')
        if self.screen.alternate:
            wrong.append('the alternate screen was not left')
        if not self.screen.cursor:
            wrong.append('the cursor is hidden')
        if self.screen.mouse():
            wrong.append('the mouse is still captured: %s' % sorted(m for m in Screen.MOUSE if self.screen.modes.get(m)))
        return '; '.join(wrong)

    def hang_up(self):
        """The terminal's window is closed: the pty's master goes."""
        os.close(self.master)
        self.master = None

    def close(self):
        """The shell is let go of (it waits for one line), and the pty closed."""
        if self.master is not None:
            if self.sh.poll() is None:
                try:
                    os.write(self.master, b'\n')
                except OSError:
                    pass
            self.hang_up()
        if self.slave is not None:
            os.close(self.slave)
            self.slave = None
        if not wait_exit(self.sh.pid, 10):
            # (Ours: the shell this test started, and the clpsi under it.)
            try:
                os.killpg(self.sh.pid, signal.SIGKILL)
            except OSError:
                pass
        self.sh.wait()
        if self in TERMINALS:
            TERMINALS.remove(self)


class Broker:
    """The broker process of the test's user, as the home says it."""

    def __init__(self, user):
        self.user = user
        self.killed = 0   # how many of them this test ended itself (they said nothing last)

    def lock(self):
        found = [os.path.join(d, 'broker.lock') for d, _, files in os.walk(self.user.home) if 'broker.lock' in files]
        return found[0] if len(found) == 1 else None

    def pid(self):
        """The process that holds the user's lock: it wrote its pid there."""
        path = self.lock()
        if not path or not self.lock_held():
            return None
        text = open(path).read().strip()
        return int(text) if text.isdigit() else None

    def lock_held(self):
        path = self.lock()
        if not path:
            return False
        with open(path, 'r+') as file:
            try:
                fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except OSError:
                return True
            fcntl.flock(file, fcntl.LOCK_UN)
            return False

    def sockets(self):
        directory = self.user.home + '/broker'
        return sorted(name for name in os.listdir(directory) if name.endswith('.sock')) if os.path.isdir(directory) else []

    def status(self):
        return self.user.clpsi('broker', 'status').strip()

    def log(self):
        return open(self.user.home + '/dev.log').read() if os.path.exists(self.user.home + '/dev.log') else ''

    def started(self):
        return self.log().count('the broker process of %s runs' % self.user.name)

    def finished(self):
        return self.log().count('the broker process ended')

    def none_left(self, pid, what):
        """After its grace: no process, no socket, the lock free; and it
        ended itself (it says so last), it was not ended."""
        check(wait_exit(pid, WAIT), what + ': the broker process (pid %d) ended after its grace' % pid)
        # (Its last acts, in order: the socket's name is taken away, it
        # says that it ended, the lock goes with the process.)
        check(not alive(pid) and self.sockets() == [] and not self.lock_held(),
              what + ': no process, no socket (%s), and the user\'s lock is free' % (self.sockets() or 'none'))
        check(self.finished() == self.started() - self.killed,
              what + ': it ended itself, in order (it said so): started %d, ended %d, killed by this test %d' % (self.started(), self.finished(), self.killed))
        check(self.status() == 'no broker process runs', what + ': `clpsi broker status` says none runs')

    def stop(self):
        pid = self.pid()
        self.user.clpsi('broker', 'stop')
        if pid:
            wait_exit(pid, WAIT)


def net_row(s):
    """The wallet's list has the row of the network's token: the token's
    label at the start of a line, then its figures. The label is the
    wallet's plugin's word for it (`w.net_label()`, read once in `main`),
    never written here."""
    return re.search(r'(?m)^\s*%s +[0-9]' % re.escape(w.net_label()), s.text()) is not None


def landing(terminal, second_view=False):
    """The landing page of a signed-in user, drawn: its bar. (Nothing is
    read off the screen but by `until`: what was written is read in
    pieces, and a piece may end in the middle of a screen.)"""
    second = '(second view: separate from the first)'
    terminal.until(lambda s: 'Your apps' in s.text() and '▸ 1  Wallet' in s.text() and ' psi' in s.text() and 'Ctrl-C leaves' in s.row(s.rows - 1)
                   and s.row(0).startswith(' clpsi  www │ %s' % terminal.user.name) and (second in s.row(0)) == second_view,
                   'the landing page (Your apps, the wallet\'s card with a balance, the way out)%s' % (', saying it is a second view' if second_view else ''))
    return terminal.screen.row(0)


def tour(terminal, what):
    """What a person does first, by the bytes their keyboard and mouse
    send: the landing page, into an app and back by every way there is."""
    screen = terminal.screen
    name = terminal.user.name
    bar = landing(terminal)
    check(bar.startswith(' clpsi  www │ %s' % name) and '@ ' + w.HOSTNAME in bar,
          what + ': the landing page draws, with clpsi\'s bar over it: `%s`' % bar[:60].strip())
    check(terminal.raw() and screen.alternate and screen.mouse() and not screen.cursor,
          what + ': the tty is in raw mode, on the alternate screen, the mouse captured, the cursor hidden')
    # Arrows: the selection moves, and back.
    terminal.send(b'\x1b[B')
    terminal.until(lambda s: '▸ 2  ' in s.text() and '▸ 1' not in s.text(), 'Down selects the second app')
    terminal.send(b'\x1b[A')
    terminal.until(lambda s: '▸ 1  Wallet' in s.text() and '▸ 2' not in s.text(), 'Up selects the first again')
    check(True, what + ': the arrow keys (ESC [ B, ESC [ A) move the selection down and up')
    # Enter: into the wallet. Ctrl-G: home. F1: back to it. Esc: out of it.
    # (A screen is whole when its last row is the one that goes with it:
    # rows are written from the top.)
    def in_wallet(s):
        return 'Held for you' in s.text() and 'Your apps' not in s.text() and s.row(0).startswith(' clpsi  tokens │ %s' % name) \
            and 'Esc back  F1 or ^G home  Ctrl-C leaves' in s.row(s.rows - 1)

    def at_home(s):
        return 'Your apps' in s.text() and '▸ 1  Wallet' in s.text() and 'Held for you' not in s.text() and s.row(0).startswith(' clpsi  www │ %s' % name) \
            and 'F1 back to tokens  Ctrl-C leaves' in s.row(s.rows - 1)

    terminal.send(b'\r')
    terminal.until(in_wallet, 'Enter opens the wallet; the last row says the ways back')
    check(True, what + ': Enter (CR) opens the wallet; the last row says the ways back')
    terminal.send(b'\x07')
    terminal.until(at_home, 'Ctrl-G: home, and the last row says F1 goes back')
    terminal.send(b'\x1bOP')
    terminal.until(in_wallet, 'F1 at home: back to the wallet')
    check(True, what + ': Ctrl-G (0x07) is home, F1 (ESC O P) at home is back to the wallet')
    terminal.send(b'\x1b')
    terminal.until(at_home, 'Esc at the wallet\'s top level: the landing page')
    check(True, what + ': Esc alone (one byte, 0x1b) leaves the wallet for the landing page')
    # The pointer: a press on the wallet's card, then on the bar's `clpsi`.
    terminal.press('Wallet')
    terminal.until(in_wallet, 'a press on the wallet\'s card opens it')
    terminal.press('clpsi')
    terminal.until(at_home, 'a press on the bar\'s `clpsi`: home')
    check(True, what + ': a press of the pointer (ESC [ < 0 ; x ; y M) on the card opens the wallet, one on the bar\'s `clpsi` is home')
    # The window grows, then shrinks: everything is drawn again for the new size.
    # (How far from the right edge the bar's and the last row's ends are: the same at every size.)
    terminal.until(lambda s: 'live #' in s.row(0), 'the bar says the node is live')
    bar_ends, last_ends = screen.cols - len(screen.row(0)), screen.cols - len(screen.row(screen.rows - 1))
    for cols, rows in ((124, 37), (84, 24)):
        terminal.resize(cols, rows)
        terminal.until(lambda s: 'Your apps' in s.text() and '▸ 1  Wallet' in s.text() and s.row(0).startswith(' clpsi  www')
                       and s.row(rows - 1).endswith('Ctrl-C leaves') and len(s.row(rows - 1)) == cols - last_ends
                       and 'live #' in s.row(0) and len(s.row(0)) == cols - bar_ends,
                       'after a resize to %dx%d: the bar across the new width, the way out in the new last row' % (cols, rows))
        check(True, what + ': the window\'s size changed to %dx%d (TIOCSWINSZ, SIGWINCH): drawn again, the bar %d wide, the last row the %dth'
              % (cols, rows, cols, rows))
    # And it still takes keys at the new size.
    terminal.send(b'\x1b[B')
    terminal.until(lambda s: '▸ 2  ' in s.text(), 'Down after the resizes')
    terminal.send(b'\x1b[A')
    terminal.until(lambda s: '▸ 1  Wallet' in s.text(), 'Up after the resizes')


def leaves(terminal, what, how=b'\x03', named='Ctrl-C (0x03)'):
    terminal.send(how)
    code = terminal.ended()
    wrong = terminal.as_found()
    check(code == 0 and not wrong, what + ': %s leaves (exit %d); the tty is as it was found: termios equal (ICANON, ECHO, ISIG on), '
          'the alternate screen left, the cursor shown, the mouse let go of%s' % (named, code, ' BUT ' + wrong if wrong else ''))
    last = terminal.screen.transcript
    check(last.rfind('\x1b[?1049l') > last.rfind('\x1b[?1049h') >= 0 and last.rfind('\x1b[?25h') > last.rfind('\x1b[?25l')
          and last.rfind('\x1b[?1000l') > last.rfind('\x1b[?1000h') >= 0,
          what + ': the last of each it wrote: ESC [ ? 1049 l, ESC [ ? 25 h, ESC [ ? 1000 l')


def secrets_kept(user, transcripts):
    """Neither the passphrase nor the session's token is in anything
    written: the logs, the broker process's own log, what terminals showed."""
    import json
    token = json.load(open(user.home + '/session.json')).get('token') or ''
    written = {'what the terminals showed': '\n'.join(transcripts)}
    for directory, _, files in os.walk(user.home):
        for name in files:
            if name.endswith('.log'):
                written[os.path.join(directory, name)[len(user.home):]] = open(os.path.join(directory, name), errors='replace').read()
    found = [where for where, text in written.items() if w.PASSPHRASE in text or (len(token) > 16 and token in text)]
    check(len(token) > 16 and not found, 'neither the passphrase nor the session\'s token is in a log or on a screen (%d logs read)%s'
          % (len(written) - 1, ': FOUND in %s' % found if found else ''))


def p1_attached(bob, broker, transcripts):
    print('P1: `clpsi open` in a pty, a terminal of the broker process')
    bob.env['CLPSI_BROKER_GRACE_MS'] = SHORT_GRACE
    started = broker.started()
    first = Terminal(bob)
    tour(first, 'attached')
    bar = first.screen.row(0)
    pid = broker.pid()
    check('second view' not in bar and pid and broker.started() == started + 1 and broker.status() == 'the broker process runs',
          'attached: it is a terminal of the broker process (pid %s), which it started; no second view' % pid)
    # A second `clpsi open`, in another pty, while the first is attached.
    second = Terminal(bob)
    bar = landing(second)
    check('second view' not in bar, 'a second terminal while one is attached is a terminal of the same broker process, and no second view: `%s`' % bar[:70].strip())
    second.send(b'\x1b[B')
    second.until(lambda s: '▸ 2  ' in s.text(), 'the second terminal takes keys')
    first.pump(1)
    check('▸ 2  ' not in first.screen.text(), 'a key at the second terminal moved nothing on the first\'s screen')
    check(broker.pid() == pid and broker.started() == started + 1, 'the second terminal started no broker process: it is attached to the first\'s')
    leaves(second, 'the second terminal')
    second.close()
    first.send(b'\x1b[B')
    first.until(lambda s: '▸ 2  ' in s.text(), 'the first terminal still takes keys')
    check(broker.pid() == pid, 'the first terminal goes on with its broker process when the second terminal has left')
    leaves(first, 'attached')
    broker.none_left(pid, 'after Ctrl-C')
    transcripts += [first.screen.transcript, second.screen.transcript]
    first.close()


def p2_hang_up(bob, broker, transcripts):
    print('P2: a hang-up (the pty\'s master closed) of an attached terminal')
    bob.env['CLPSI_BROKER_GRACE_MS'] = SHORT_GRACE
    terminal = Terminal(bob)
    landing(terminal)
    clpsi, pid = terminal.clpsi(), broker.pid()
    check(pid and pid != clpsi and alive(pid), 'a terminal (pid %d) attached to its broker process (pid %s)' % (clpsi, pid))
    transcripts.append(terminal.screen.transcript)
    terminal.hang_up()
    check(wait_exit(clpsi, WAIT) and wait_exit(terminal.sh.pid, WAIT), 'the pty\'s master closed: the terminal\'s clpsi ended, and its shell')
    broker.none_left(pid, 'after a hang-up')
    terminal.close()


def p3_nobodys_terminal(bob, broker, transcripts):
    print('P3: the broker process is no terminal\'s: the one that started it hangs up, another goes on with it')
    bob.env['CLPSI_BROKER_GRACE_MS'] = LONG_GRACE
    started = broker.started()
    a = Terminal(bob)
    landing(a)
    pid = broker.pid()
    tty = subprocess.run(['ps', '-o', 'tty=', '-p', str(pid)], capture_output=True, text=True).stdout.strip()
    check(pid in children(a.clpsi()) and os.getsid(pid) == pid and os.getsid(pid) != os.getsid(a.clpsi()) and tty in ('??', '?', '-'),
          'the broker process (pid %d), started by a terminal, is in a session of its own (%d; the terminal\'s: %d) and has no controlling terminal (ps says `%s`)'
          % (pid, os.getsid(pid), os.getsid(a.clpsi()), tty))
    log = [name for name in os.listdir(bob.home + '/broker') if name.endswith('.log')]
    mode = log and stat.S_IMODE(os.stat(bob.home + '/broker/' + log[0]).st_mode)
    check(len(log) == 1 and mode == 0o600, 'its error stream is its log, beside its socket, the user\'s alone: %s (%s)' % (log, mode and '%o' % mode))
    # A leaves, within the grace B attaches, then A's window is closed.
    leaves(a, 'the terminal that started it')
    b = Terminal(bob)
    bar = landing(b)
    check('second view' not in bar and broker.pid() == pid and broker.started() == started + 1,
          'another terminal, within the grace, attaches to the same process (pid %d): none was started' % pid)
    transcripts.append(a.screen.transcript)
    a.hang_up()
    check(wait_exit(a.sh.pid, WAIT), 'the pty of the terminal that started the process is closed: its session is over')
    a.close()
    # B keeps working: keys, and an app whose plugin lives in that process.
    b.send(b'\x1b[B')
    b.until(lambda s: '▸ 2  ' in s.text(), 'the other terminal takes keys after the hang-up')
    b.send(b'\x1b[A')
    b.until(lambda s: '▸ 1  Wallet' in s.text(), 'and again')
    b.send(b'\r')
    b.until(lambda s: 'Held for you' in s.text() and net_row(s) and 'Ctrl-C leaves' in s.row(s.rows - 1), 'the wallet opens in the other terminal after the hang-up')
    check(alive(pid) and broker.pid() == pid and 'broker process of this session ended' not in b.screen.text(),
          'the other terminal keeps working (keys, the wallet opens) with the same broker process (pid %d): the hang-up was not its to hear' % pid)
    leaves(b, 'the other terminal')
    transcripts.append(b.screen.transcript)
    b.close()
    check(alive(pid) and broker.status() == 'the broker process runs', 'and the process stays for its grace with nobody attached')


def p4_an_app_that_does_not_open(bob, broker, transcripts):
    print('P4: an app that does not open inside the broker process')
    bob.env['CLPSI_BROKER_GRACE_MS'] = LONG_GRACE
    pid, started = broker.pid(), broker.started()
    check(pid and alive(pid), 'a broker process runs, nobody attached (pid %s)' % pid)

    def refused(*args):
        terminal = Terminal(bob, *args, 'nosuchapp')
        code = terminal.ended()
        said = [line.strip() for line in terminal.screen.transcript.splitlines() if line.strip().startswith('clpsi: ')]
        wrong = terminal.as_found()
        entered = terminal.screen.entered
        transcripts.append(terminal.screen.transcript)
        terminal.close()
        return code, said, wrong, entered

    code, said, wrong, entered = refused()
    check(code == 1 and len(said) == 1 and 'nosuchapp' in said[0], 'the terminal is told why, in words, and ends (exit %d): %s' % (code, said and said[-1][:140]))
    check(not wrong and entered == 0, 'its tty was never taken (no raw mode, no alternate screen)%s' % (' BUT ' + wrong if wrong else ''))
    check(alive(pid) and broker.pid() == pid and broker.started() == started and broker.status() == 'the broker process runs',
          'the broker process stays (the same pid %d; none was started)' % pid)
    check('a terminal\'s first app did not open' in broker.log(), 'and says in the developer\'s log what happened')
    private = refused('--private')
    check(private[0] == 1 and private[1] == said, 'a private clpsi says the same words: %s' % (private[1] and private[1][-1][:140]))
    # The next terminal attaches to the process that stayed, and works.
    terminal = Terminal(bob, 'tokens')
    terminal.until(lambda s: 'Held for you' in s.text() and net_row(s) and 'Ctrl-C leaves' in s.row(s.rows - 1), 'the wallet, opened by name, after the failure')
    check(broker.pid() == pid and broker.started() == started, 'the next terminal attaches to the same process (pid %d) and its app opens' % pid)
    leaves(terminal, 'that terminal')
    transcripts.append(terminal.screen.transcript)
    terminal.close()


def p5_the_process_dies(bob, broker, transcripts):
    print('P5: the broker process ends under an attached terminal')
    bob.env['CLPSI_BROKER_GRACE_MS'] = SHORT_GRACE
    broker.stop()
    terminal = Terminal(bob)
    landing(terminal)
    pid, started = broker.pid(), broker.started()
    # (Ours: the broker process this test's terminal started.)
    os.kill(pid, signal.SIGKILL)
    broker.killed += 1
    terminal.until(lambda s: 'clpsi: the broker process of this session ended.' in s.text() and 'Press Enter to start it again.' in s.text()
                   and 'Your apps' not in s.text() and 'Wallet' not in s.text(), 'the notice that the broker process ended, and nothing else')
    check(True, 'the broker process killed (pid %d): the terminal says so on the whole screen and asks for Enter' % pid)
    # clpsi does not take an Enter that was on its way when the notice came
    # (700 ms from when it put the notice up). It was put up before it was
    # seen here: 800 ms from now is past that, however slow the machine.
    seen = time.time()
    while time.time() - seen < 0.8:
        terminal.pump(0.8 - (time.time() - seen))
    terminal.send(b'\r')
    terminal.until(lambda s: s.entered >= 2 and 'Your apps' in s.text() and '▸ 1  Wallet' in s.text() and ' psi' in s.text(),
                   'Enter: another broker process, and the landing page again')
    again = broker.pid()
    check(again and again != pid and broker.started() == started + 1 and broker.sockets() and len(broker.sockets()) == 1,
          'Enter starts another broker process (pid %s) and the terminal is attached to it: the landing page again; one socket' % again)
    check('the broker process of this session ended' in terminal.screen.transcript.split('\x1b[?1049l')[1],
          'between the two it left the alternate screen and said why on the plain one')
    terminal.send(b'\x1b[B')
    terminal.until(lambda s: '▸ 2  ' in s.text(), 'keys after the restart')
    check(terminal.raw() and terminal.screen.mouse(), 'the terminal takes keys again (raw mode, the mouse captured), with the one reader it had')
    leaves(terminal, 'that terminal')
    transcripts.append(terminal.screen.transcript)
    terminal.close()
    broker.none_left(again, 'after that')


def p6_private(bob, broker, transcripts):
    print('P6: the same with `--private`: a broker in the terminal\'s own process')
    bob.env['CLPSI_BROKER_GRACE_MS'] = SHORT_GRACE
    started = broker.started()
    terminal = Terminal(bob, '--private')
    tour(terminal, 'private')
    check('second view' not in terminal.screen.row(0) and broker.started() == started and broker.sockets() == []
          and broker.pid() == terminal.clpsi() and children(terminal.clpsi()) == [],
          'private: no broker process (none started, no socket, no child); the user\'s lock is the terminal\'s own')
    leaves(terminal, 'private')
    check(not broker.lock_held(), 'private: the lock went with the terminal')
    transcripts.append(terminal.screen.transcript)
    terminal.close()
    terminal = Terminal(bob, '--private')
    landing(terminal)
    clpsi = terminal.clpsi()
    terminal.hang_up()
    check(wait_exit(clpsi, WAIT) and wait_exit(terminal.sh.pid, WAIT) and not broker.lock_held() and broker.sockets() == [],
          'private: a hang-up ends the terminal\'s clpsi; the lock is free, there is no socket')
    terminal.close()


def p7_the_vault_is_no_terminals(bob, broker, transcripts):
    print('P7: the vault process is no terminal\'s: started under a terminal, it outlives that terminal with its key unlocked')

    def vault():
        try:
            pid = int(open(bob.home + '/vault.pid').read().strip())
        except (OSError, ValueError):
            return None
        return pid if alive(pid) else None

    def tty_of(pid):
        return subprocess.run(['ps', '-o', 'tty=', '-p', str(pid)], capture_output=True, text=True).stdout.strip()

    def signs_unasked():
        """Whether a transaction is signed with nobody there to give a
        passphrase (none in the environment, no terminal): only with the
        key unlocked in the vault. A clpsi of its own (--private); the
        chain refuses the action itself (echo has no service), which is
        beside the point: what is looked at is whether the key was there."""
        env = {k: v for k, v in bob.env.items() if k != 'CLPSI_PASSPHRASE'}
        env['CLPSI_PRIVATE'] = '1'
        result = subprocess.run([w.CLPSI, *bob.node, *bob.dev, 'call', 'echo', 'act', w.json.dumps({'method': 'ping', 'data': ''})],
                                env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)
        return 'the key is locked' not in result.stderr, result.stderr.strip()[-100:]

    for name, args, command in (('a `--private` terminal', ('--private',), 'open'), ('`clpsi key list` in a terminal', ('list',), 'key')):
        old = vault()
        subprocess.run([w.CLPSI, *bob.node, 'broker', 'stop'], env=bob.env, capture_output=True, timeout=30)
        bob.clpsi('vault', 'stop')
        check((old is None or wait_exit(old, WAIT)) and vault() is None and not signs_unasked()[0],
              '%s: before it, no vault process runs and the key is locked' % name)
        # (That probe is a clpsi too, and started a vault of its own to ask: ended again, so that the terminal's is the one that starts it.)
        old = vault()
        bob.clpsi('vault', 'stop')
        check(old is None or wait_exit(old, WAIT), '%s: no vault process runs' % name)
        terminal = Terminal(bob, *args, command=command)
        # The vault process this terminal starts is LOCKED: clpsi asks the person at the terminal for the vault's
        # password (and nobody else: the test gave none in the environment), and goes on when it is typed.
        terminal.until("The vault's password:", '%s: the vault it started is locked, and its password is asked at this terminal' % name)
        terminal.send((w.VAULT_PASSWORD + '\r').encode())
        if command == 'open':
            landing(terminal)
            under = terminal.clpsi()
        else:
            check(terminal.ended() == 0, '%s: ended' % name)
            under = None
        pid = vault()
        check(pid is not None, '%s: started a vault process (pid %s)' % (name, pid))
        check(os.getsid(pid) == pid and os.getsid(pid) != terminal.sh.pid and tty_of(pid) in ('??', '?', ''),
              '%s: the vault is in a session of its own, with no terminal (session %s, the terminal\'s %s, tty "%s")'
              % (name, os.getsid(pid), terminal.sh.pid, tty_of(pid)))
        # Its key is unlocked (by a clpsi that has the passphrase: signing in), in that same process.
        bob.clpsi('login', bob.name)
        ok, said = signs_unasked()
        check(vault() == pid and ok, '%s: the key is unlocked in it: %s' % (name, said))
        terminal.hang_up()
        # The hang-up has been delivered when the terminal's own processes have ended from it.
        check((under is None or wait_exit(under, WAIT)) and wait_exit(terminal.sh.pid, WAIT), '%s: the terminal is closed; what ran on it has ended' % name)
        ok, said = signs_unasked()
        check(vault() == pid and ok, '%s: the vault process is still there (pid %s) and its key still unlocked: %s' % (name, pid, said))
        transcripts.append(terminal.screen.transcript)
        terminal.close()
    # The probe tells the two apart: with the vault ended the key IS locked.
    pid = vault()
    bob.clpsi('vault', 'stop')
    check(wait_exit(pid, WAIT) and not signs_unasked()[0], 'and with the vault process ended the key is locked (the same probe says so)')
    # The rest of the run's clean-up signs nothing; the vault and the key are unlocked again for whoever runs after.
    w.unlock_vault(bob.env)
    bob.clpsi('login', bob.name)


def p8_the_link_at_once(bob, broker, transcripts):
    print('P8: signing in with the browser, in a pty: the link at once, no passphrase asked; the next clpsi on that home asks none either')
    import stat
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import cli_login_page as page
    # Bob's key as a browser would hold it (taken out of his vault with the test's passphrase).
    key = bob.export('bob').strip()
    chain = w.json.loads(subprocess.run(['curl', '-s', '--unix-socket', w.CHAIN + '/socket', 'http://transact.' + w.HOSTNAME + '/common/chainid'],
                                        capture_output=True, text=True).stdout)
    # Another terminal home of bob's: an empty vault, nobody signed in, and NO passphrase given.
    # (A short name: the home's broker socket is <scratch>/p-homes/<name>/broker/<16 hex>.sock and must fit a
    # socket path, 103 bytes, at the longest scratch the driver script allows.)
    other = w.User('bob2')
    other.name = 'bob'
    other.dev = bob.dev
    other.env = {k: v for k, v in other.env.items() if k != 'CLPSI_PASSPHRASE'}
    link_file = other.home + '/link.txt'
    other.env['CLPSI_SIGNIN_LINK_FILE'] = link_file
    other.env['CLPSI_BROKER_GRACE_MS'] = SHORT_GRACE
    kept = other.home + '/passphrases/bob'
    there = Broker(other)

    def signs_unasked():
        env = dict(other.env, CLPSI_PRIVATE='1')
        result = subprocess.run([w.CLPSI, *other.node, *other.dev, 'call', 'echo', 'act', w.json.dumps({'method': 'ping', 'data': ''})],
                                env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)
        return 'the key is locked' not in result.stderr, result.stderr.strip()[-100:]
    try:
        terminal = Terminal(other)
        terminal.until(lambda s: 'Create an account' in s.text() and 'Ctrl-C leaves' in s.row(s.rows - 1), 'the landing page with nobody signed in')
        terminal.send(b'\r')
        terminal.until(lambda s: 'I have a key file' in s.text() and '▸ Sign in with your browser' in s.text(), 'clpsi\'s sign-in screen, the browser first')
        terminal.send(b'\r')
        # The account is said first (the code is of the account too); nothing else is typed before the link.
        terminal.until(lambda s: 'Which account is this terminal to act as?' in s.text(), 'the terminal asks which account')
        terminal.send(b'bob\r')
        text = terminal.until(lambda s: '/cli-login.html#v=3&k=' in s.text() and 'Type it there:' in s.text() and 'in a file only you can read' in s.text()
                              and 'Waiting for your browser' in s.text(), 'the link, the code and the countdown, at once')
        check('A passphrase to keep it under' not in text and 'If a website, a message or a person gave you a link or a code, stop' in text,
              'after the account is said the link is shown at once: no passphrase is asked for; the warning about links and codes is on the screen')
        link, code = open(link_file).read().split('\n')[:2]
        public_key, port, nonce, machine = page.parse_link(link)
        check(code in text and page.code_of(public_key, nonce, port, machine, 'bob') == code, 'the code on the screen is the link\'s, for bob')
        status, answer = page.post(port, page.seal_record(public_key, nonce, chain, 'bob', 'p256', key, int(time.time()) + 300), nonce)
        check(status == 200 and 'signed in as bob' in answer, 'the page delivers bob\'s key: its tab is told he is signed in')
        # The session that follows is bob's, in the same terminal.
        landing(terminal)
        secret = open(kept).read() if os.path.exists(kept) else ''
        check(len(secret) == 43 and stat.S_IMODE(os.lstat(kept).st_mode) == 0o600 and stat.S_IMODE(os.lstat(os.path.dirname(kept)).st_mode) == 0o700,
              'the passphrase clpsi made is kept in a file of that home: 0600 in a 0700 directory')
        check(bool(secret) and secret not in terminal.screen.transcript and secret not in open(link_file).read(), 'it was never on the screen, and is not in the link')
        leaves(terminal, 'after the browser sign-in')
        transcripts.append(terminal.screen.transcript)
        terminal.close()
        # A second start on the same home, the key locked: straight to bob's landing page, and it signs unasked.
        pid = there.pid()
        subprocess.run([w.CLPSI, *other.node, 'broker', 'stop'], env=other.env, capture_output=True, timeout=30)
        other.lock_keys()
        check(pid is None or wait_exit(pid, WAIT), 'that home\'s broker process and vault process are ended: the key is locked')
        again = Terminal(other)
        landing(again)
        text = again.until(lambda s: 'Your apps' in s.text() and 'Ctrl-C leaves' in s.row(s.rows - 1), 'bob\'s landing page')
        check('passphrase' not in text.lower() and 'passphrase' not in again.screen.transcript.lower(), 'a second `clpsi` on that home opens bob\'s account: no passphrase is asked for')
        ok, said = signs_unasked()
        check(ok, 'and bob\'s key signs there with nothing given and nobody asked: %s' % said)
        # Signing out, on the landing page: the kept passphrase goes.
        again.send(b'o')
        again.until(lambda s: 'Create an account' in s.text() and 'Ctrl-C leaves' in s.row(s.rows - 1), 'signed out: the landing page with nobody signed in')
        check(not os.path.exists(kept) and 'bob' not in other.clpsi('key', 'list').split(),
              'signing out removes the kept passphrase; the key only it could open is no longer in that vault')
        check([f for f in os.listdir(other.home + '/keys') if f.startswith('bob.')] == [],
              'and that key\'s file is deleted, not left put aside: nothing can open it once the passphrase is gone')
        leaves(again, 'after signing out')
        transcripts.append(again.screen.transcript)
        again.close()
        # Bob's own home, where his passphrase was GIVEN: nothing was ever kept.
        check(not os.path.exists(bob.home + '/passphrases'), 'bob\'s first home, whose passphrase was given ($CLPSI_PASSPHRASE): nothing is kept there')
    finally:
        pid = there.pid()
        subprocess.run([w.CLPSI, *other.node, 'broker', 'stop'], env=other.env, capture_output=True, timeout=30)
        if pid:
            wait_exit(pid, 10)
        w.lock_keys(other.env)


def p9_another_app_asks_for_a_payment(bob, broker, transcripts):
    print('P9: an app asks the wallet to move tokens: the approval screen comes by itself, one key approves, the asker is back')
    saved = bob.dev
    bob.new_session()
    bob.dev = w.asker_dev(bob)
    try:
        terminal = Terminal(bob, 'nft', cols=110, rows=34)
        last = lambda s: 'Ctrl-C leaves' in s.row(s.rows - 1)
        terminal.until(lambda s: 'The shop' in s.text() and s.row(0).startswith(' clpsi  nft │ bob') and last(s), 'the asking app\'s own view')
        # y: its plugin opens a transaction and asks the wallet's plugin for
        # the payment. Nothing is typed after that but ONE key.
        terminal.send(b'y')
        terminal.until(lambda s: '@nft asks the wallet to move your tokens' in s.text() and 'a   Approve 1.5000 psi for @nft' in s.text()
                       and 'd   Decline' in s.text() and 'You are now in tokens' in s.row(0) and 'F1 back, undecided' in s.row(s.rows - 1),
                       'the wallet\'s approval screen, in front by itself, naming the asker on the approve key')
        asked = terminal.screen.text()
        check('Pay     1.5000 psi' in asked and 'From    your balance (@bob)' in asked and 'To      @prod' in asked and 'Memo    tea' in asked,
              'the screen came by itself, with exactly what is asked: 1.5000 psi from @bob to @prod, memo tea')
        check('You have not approved anything for @nft on this device before.' in asked and not re.search(r'[0-9a-f]{32}', asked),
              'it says this is the first approval for @nft here, and shows no id')
        terminal.send(b'a')
        # (gofractally/psibase#2463: the wallet's plugin said the user allowed its transfer, so clpsi asks nothing more.)
        terminal.until(lambda s: re.search(r'BOUGHT: paid [0-9a-f]{64}', s.text()) and 'The shop' in s.text() and s.row(0).startswith(' clpsi  nft │ bob') and last(s),
                       'the asker\'s screen, with its transaction')
        check('tokens.transfer + nft.mint' in w.log_of(bob), 'the asker\'s screen is back with ONE transaction of both actions: tokens.transfer + nft.mint')
        # A second time, declined: back at the asker, told no.
        terminal.send(b'y')
        terminal.until(lambda s: 'You first approved @nft here on ' in s.text() and 'd   Decline' in s.text() and 'F1 back, undecided' in s.row(s.rows - 1), 'asked again: it says when the first approval was')
        terminal.send(b'd')
        terminal.until(lambda s: 'BUY DECLINED' in s.text() and s.row(0).startswith(' clpsi  nft │ bob') and last(s), 'declined: the asker\'s screen, told no')
        check(w.log_of(bob).count('tokens.transfer + nft.mint') == 1, 'declined with one key: back at the asker, and nothing more was signed')
        leaves(terminal, 'the asker\'s terminal')
        transcripts.append(terminal.screen.transcript)
        terminal.close()
    finally:
        bob.new_session()
        bob.dev = saved


def p10_a_browser_is_each_terminals_own(bob, broker, transcripts):
    print('P10: two terminals of one broker process, one with --no-browser and one without: a browser is opened for the second, never for the first')
    opened = OPENER + '/opened.txt'
    said = lambda: open(opened).read().split('\n')[:-1] if os.path.exists(opened) else []
    check(said() == [], 'nothing was handed to the system\'s opener (this test\'s stand-in for it) before this phase')
    bob.env['CLPSI_BROKER_GRACE_MS'] = SHORT_GRACE
    # A broker process of this phase's own.
    before = broker.pid()
    if before:
        broker.stop()
        check(wait_exit(before, WAIT), 'the broker process of the phase before is ended')
    started = broker.started()
    at_menu = lambda s: 'I have a key file' in s.text() and '▸ Sign in with your browser' in s.text()
    at_link = lambda s: '/cli-login.html#v=3&k=' in s.text() and 'Waiting for your browser' in s.text()
    at_account = lambda s: 'Which account is this terminal to act as?' in s.text()
    key_of = lambda link: link.split('k=', 1)[1][:16]
    quiet = Terminal(bob)
    landing(quiet)
    loud = Terminal(bob, browser=True)
    landing(loud)
    pid = broker.pid()
    check(pid and broker.started() == started + 1 and 'second view' not in quiet.screen.row(0) + loud.screen.row(0),
          'both are terminals of one broker process (pid %s), started once; they differ only in --no-browser' % pid)
    # The terminal with --no-browser: the link is shown, and nothing is opened.
    quiet.send(b's')
    quiet.until(at_menu, 'clpsi\'s sign-in screen on the terminal with --no-browser')
    quiet.send(b'\r')
    quiet.until(at_account, 'which account, on the terminal with --no-browser')
    quiet.send(b'bob\r')
    quiet.until(at_link, 'the link, on the terminal with --no-browser')
    time.sleep(2)
    check(said() == [], 'the terminal with --no-browser: the link is on its screen and no browser is opened')
    # The other terminal of the same process: its link is opened.
    loud.send(b's')
    loud.until(at_menu, 'clpsi\'s sign-in screen on the terminal without --no-browser')
    loud.send(b'\r')
    loud.until(at_account, 'which account, on the terminal without --no-browser')
    loud.send(b'bob\r')
    text = loud.until(at_link, 'the link, on the terminal without --no-browser')
    end = time.time() + WAIT
    while said() == [] and time.time() < end:
        time.sleep(0.2)
    links = said()
    check(len(links) == 1 and '/cli-login.html#v=3&k=' in links[0] and key_of(links[0]) in text and key_of(links[0]) not in quiet.screen.text(),
          'the terminal without it, attached to the SAME process: its own link is handed to the opener, once (%d), and it is not the other terminal\'s link' % len(links))
    # The first again, after the second: its own word still holds.
    quiet.send(b'\x1b')
    quiet.until(lambda s: at_menu(s) and 'The sign-in was cancelled' in s.text(), 'the sign-in cancelled on the terminal with --no-browser')
    quiet.send(b'\r')
    quiet.until(at_account, 'which account, again')
    quiet.send(b'bob\r')
    quiet.until(at_link, 'a new link on the terminal with --no-browser')
    time.sleep(2)
    check(said() == links and broker.pid() == pid,
          'the terminal with --no-browser asks for a link again AFTER the other one opened a browser: still none is opened for it (the setting is the terminal\'s, not the process\'s)')
    for terminal, what in ((quiet, 'the terminal with --no-browser'), (loud, 'the terminal without it')):
        terminal.send(b'\x1b')
        terminal.until(lambda s: at_menu(s) and 'The sign-in was cancelled' in s.text(), 'the sign-in cancelled')
        terminal.send(b'\x1b')
        landing(terminal)
        leaves(terminal, what + ', after its sign-in screen')
        transcripts.append(terminal.screen.transcript)
        terminal.close()
    check(said() == links, 'and nothing more was opened')
    broker.none_left(pid, 'after both left')


OPENER = None


def stand_in_for_the_opener():
    """No browser is opened by this test: the programs clpsi hands a link
    to (`open`, `xdg-open`) are stand-ins of the test's own, FIRST on the
    PATH of every process it starts; each writes the link it was given to
    a file. (Before any clpsi is started, and for the whole run.)"""
    global OPENER
    OPENER = os.path.realpath(w.CHAIN + '-opener')
    if os.path.exists(OPENER):
        os.makedirs(w.TRASH, exist_ok=True)
        os.rename(OPENER, w.TRASH + '/clpsi-opener-%d' % int(time.time() * 1000))
    os.makedirs(OPENER)
    for name in ('open', 'xdg-open'):
        path = os.path.join(OPENER, name)
        with open(path, 'w') as file:
            file.write('#!/bin/sh\nprintf \'%%s\\n\' "$1" >> "%s/opened.txt"\n' % OPENER)
        os.chmod(path, 0o755)
    os.environ['PATH'] = OPENER + os.pathsep + os.environ.get('PATH', '')
    found = subprocess.run(['/bin/sh', '-c', 'command -v open; command -v xdg-open'], capture_output=True, text=True).stdout.split()
    if found != [os.path.join(OPENER, 'open'), os.path.join(OPENER, 'xdg-open')]:
        sys.exit('the stand-in for the system\'s opener is not first on the PATH (%s): not run' % found)


def main():
    home = os.path.realpath(w.CHAIN + '-homes')
    # (What is kept from: a person's own clpsi home. Scratch elsewhere under the home directory is fine: on
    # some machines every folder a run may write, TMPDIR included, is under it.)
    own = os.path.realpath(os.path.join(os.path.expanduser('~'), '.clpsi'))
    if w.PORT in ('8573', '8593', '8603', '8613', '8713') or home == own or home.startswith(own + os.sep) or os.environ.get('CLPSI_HOME'):
        sys.exit('this test runs on a chain, a port and clpsi homes of its own: not port %s, not homes in %s, and with no CLPSI_HOME given' % (w.PORT, home))
    for path in [w.CLPSI, os.path.join(os.path.dirname(w.CLPSI), 'vault.wasm'), w.PSIBASE, w.DEV + '/client/client-plugin.wasm', w.DEV + '/cli/cli.wasm',
                 w.APPS + '/profiles/cli/cli.wasm', w.APPS + '/shop/cli/cli.wasm', w.APPS + '/www/client/client-plugin.wasm', w.APPS + '/www/cli/cli.wasm']:
        if not os.path.exists(path):
            sys.exit('missing: %s (rust/clpsi/dev-build.sh builds the modules; see the head of wallet_test.py)' % path)
    stand_in_for_the_opener()
    w.boot()
    bob = w.User('bob')
    broker = Broker(bob)
    transcripts = []
    try:
        bob.create()
        # (The network token's label, asked of the wallet's plugin here, in a
        # clpsi of its own, before any broker process is counted.)
        w.net_label()
        bob.dev = bob.dev + ['--dev', 'www=' + w.APPS + '/www']
        p1_attached(bob, broker, transcripts)
        p2_hang_up(bob, broker, transcripts)
        p3_nobodys_terminal(bob, broker, transcripts)
        p4_an_app_that_does_not_open(bob, broker, transcripts)
        p5_the_process_dies(bob, broker, transcripts)
        p6_private(bob, broker, transcripts)
        p7_the_vault_is_no_terminals(bob, broker, transcripts)
        p10_a_browser_is_each_terminals_own(bob, broker, transcripts)
        p8_the_link_at_once(bob, broker, transcripts)
        p9_another_app_asks_for_a_payment(bob, broker, transcripts)
        secrets_kept(bob, transcripts)
        print('\n%d checks passed' % w.checks)
    finally:
        # What this test started, and nothing else: its terminals' shells
        # (with the clpsi under them), its user's broker process, its
        # user's vault process.
        for terminal in list(TERMINALS):
            try:
                terminal.close()
            except Exception:
                pass
        try:
            pid = broker.pid()
            subprocess.run([w.CLPSI, *bob.node, 'broker', 'stop'], env=bob.env, capture_output=True, timeout=30)
            if pid and not wait_exit(pid, 10):
                os.kill(pid, signal.SIGKILL)
        except Exception:
            pass
        w.stop_vaults()
        if '--keep' not in sys.argv:
            w.stop()


if __name__ == '__main__':
    main()

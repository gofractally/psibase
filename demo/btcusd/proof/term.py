#!/usr/bin/env python3
"""A program under a pty, with its screen kept as a terminal would show it.
Lines on stdin:  send <json string> | wait <seconds> <text> | gone <seconds> <text> | dump <title> | quit
Each is answered on stdout by one JSON line. Screens are appended to $TERM_DUMPS."""
import fcntl, json, os, pty, select, struct, sys, termios, threading, time
import pyte

COLS, ROWS = 120, 32
argv = sys.argv[1:]
pid, fd = pty.fork()
if pid == 0:
    os.environ['TERM'] = 'xterm-256color'
    os.execvp(argv[0], argv)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', ROWS, COLS, 0, 0))
screen = pyte.Screen(COLS, ROWS)
stream = pyte.ByteStream(screen)
lock = threading.Lock()
alive = True

def reader():
    global alive
    while True:
        try:
            r, _, _ = select.select([fd], [], [], 0.2)
            if fd in r:
                data = os.read(fd, 65536)
                if not data:
                    break
                with lock:
                    stream.feed(data)
        except OSError:
            break
    alive = False

threading.Thread(target=reader, daemon=True).start()

def text():
    with lock:
        return '\n'.join(line.rstrip() for line in screen.display)

def until(seconds, wanted, present=True):
    end = time.time() + seconds
    while time.time() < end:
        if (wanted in text()) == present:
            return True
        time.sleep(0.1)
    return False

for line in sys.stdin:
    word, _, rest = line.strip().partition(' ')
    if word == 'send':
        os.write(fd, json.loads(rest).encode())
        out = {'ok': True}
    elif word in ('wait', 'gone'):
        seconds, _, wanted = rest.partition(' ')
        out = {'ok': until(float(seconds), wanted, word == 'wait'), 'screen': text()}
    elif word == 'dump':
        shown = '\n'.join(l for l in text().split('\n') if l.strip())
        with open(os.environ.get('TERM_DUMPS', '/dev/null'), 'a') as f:
            f.write('=== %s ===\n%s\n\n' % (rest, shown))
        out = {'ok': True, 'screen': shown}
    elif word == 'quit':
        break
    else:
        out = {'ok': False, 'error': 'what?'}
    print(json.dumps(out), flush=True)
try:
    os.kill(pid, 15)
except OSError:
    pass

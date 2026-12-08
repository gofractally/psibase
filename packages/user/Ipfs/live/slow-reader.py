#!/usr/bin/env python3
"""A file of several chunks and a reader that is slow, and one that stops
(gofractally/psibase#2431 piece 2, #2440).

    PSIBASE_HOST=<name>.lvh.me PSIBASE_CA=<ca dir> slow-reader.py <port> <idle seconds> [account]

Run it after big-file.py, on the same chain: it reads
https://ipfs.<host>:<port>/@<account>/big-5m.bin, which that script left
there. The node must have been started with `--http-timeout <idle seconds>`
(a few seconds, or this takes long).

The node sends such a file a row at a time, and its idle time is for each
part written, not for the reply:

  1. a reader that takes the file slowly, for longer than the idle time in
     all, gets the whole file;
  2. a reader that takes nothing for longer than the idle time is dropped:
     its reply ends short;
  3. the node answers afterwards, and its log has no fault.

Exit 0: all pass.
"""
import hashlib
import os
import socket
import ssl
import sys
import time

PORT = int(sys.argv[1])
IDLE = float(sys.argv[2])
ACCOUNT = sys.argv[3] if len(sys.argv) > 3 else 'bigdemo'
HOST = os.environ['PSIBASE_HOST']
CA = os.path.expanduser(os.environ['PSIBASE_CA'])
NAME = 'ipfs.' + HOST
TARGET = f'/@{ACCOUNT}/big-5m.bin'
SIZE = 5 * 1048576 + 1

failed = 0


def check(what, ok, detail=''):
    global failed
    print(('PASS  ' if ok else 'FAIL  ') + what + (': ' + str(detail) if detail and not ok else ''))
    if not ok:
        failed += 1


def connect(rcvbuf=None):
    raw = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    if rcvbuf:
        # Small, so that what the node has written and this reader has not
        # taken is in the node's hands and not in this socket's.
        raw.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, rcvbuf)
    raw.connect(('127.0.0.1', PORT))
    context = ssl.create_default_context(cafile=os.path.join(CA, 'ca.pem'))
    s = context.wrap_socket(raw, server_hostname=NAME)
    s.sendall(f'GET {TARGET} HTTP/1.1\r\nHost: {NAME}:{PORT}\r\nConnection: close\r\n\r\n'.encode())
    return s


def head_and_rest(s):
    data = b''
    while b'\r\n\r\n' not in data:
        got = s.recv(65536)
        if not got:
            return None, b''
        data += got
    head, rest = data.split(b'\r\n\r\n', 1)
    lines = head.decode('latin-1').split('\r\n')
    fields = {k.lower(): v.strip() for k, v in (line.split(':', 1) for line in lines[1:])}
    return (int(lines[0].split()[1]), fields), rest


def read_all(s, first, pause=0.0, piece=65536):
    total = len(first)
    digest = hashlib.sha256(first)
    while True:
        try:
            got = s.recv(piece)
        except (ConnectionError, ssl.SSLError, socket.timeout):
            break
        if not got:
            break
        total += len(got)
        digest.update(got)
        if pause:
            time.sleep(pause)
    return total, digest.hexdigest()


# the file, read fast: what the others are compared with
s = connect()
head, rest = head_and_rest(s)
ok = head is not None and head[0] == 200 and int(head[1].get('content-length', -1)) == SIZE
check(f'{TARGET} is there: 200 and Content-Length {SIZE}', ok, head)
if not ok:
    sys.exit(1)
total, fast = read_all(s, rest)
s.close()
check('read at once, the whole file arrives', total == SIZE, total)

# 1. slow, but always taking something: about twice the idle time in all
s = connect()
head, rest = head_and_rest(s)
pieces = SIZE / 65536
t = time.time()
total, slow = read_all(s, rest, pause=2 * IDLE / pieces)
took = time.time() - t
s.close()
check(f'a reader that takes {took:.1f} s over the file (idle time {IDLE:.0f} s) gets all of it, the same bytes',
      took > IDLE and total == SIZE and slow == fast, (round(took, 1), total, slow == fast))

# 2. takes a little, then nothing for longer than the idle time
s = connect(rcvbuf=65536)
head, rest = head_and_rest(s)
got = len(rest)
while got < 200000:
    more = s.recv(65536)
    if not more:
        break
    got += len(more)
time.sleep(IDLE + 3)
s.settimeout(IDLE + 10)
t = time.time()
rest_total, _ = read_all(s, b'')
s.close()
check(f'a reader that stops for {IDLE + 3:.0f} s is dropped: its reply ends short ({got + rest_total} of {SIZE} bytes)',
      got + rest_total < SIZE and time.time() - t < IDLE + 5, (got + rest_total, round(time.time() - t, 1)))

# 3. the node is as it was
s = connect()
head, rest = head_and_rest(s)
total, again = read_all(s, rest)
s.close()
check('afterwards the node sends the whole file again', head is not None and head[0] == 200 and total == SIZE and again == fast,
      (head and head[0], total))

print(f'{failed} failed')
sys.exit(1 if failed else 0)

#!/usr/bin/env python3
"""A psinode-rs with file loggers: it logs, the files rotate.

  logging_live.py --psinode-rs <psinode-rs> --build <C++ build tree>
                  --work <scratch directory> [--time-limit SECONDS]

One node on an empty database directory, its HTTP on a unix socket, three
file loggers in its config (rust/node/psinode/LOGGING.md, section 5):

  size   every record, rotated by size (rotationSize) to a counted, dated
         name; at most three rotated files kept (maxFiles)
  timed  every record, rotated every two seconds (rotationTime = PT2S)
  http   the records of channel http, as JSON, never rotated

The node is made to log by requests on its socket (each is one "Handled
HTTP request" record at debug). Checked:

  1. rotation by size: rotated files appear under their target names, no
     file is longer than rotationSize, the counters are consecutive, at
     most maxFiles are kept and the oldest are the ones deleted (a file put
     there by someone else, named like a rotated file, is not), and the
     lines of the kept files and the file being written are whole and in
     order of time (the JSON logger, which is not rotated, is where every
     request is counted: the node writes query strings as `*`);
  2. rotation by time: a record more than two seconds after the first
     rotates the timed file;
  3. the JSON logger has one object for each request, with Request, Response
     and RemoteEndpoint;
  4. the end: SIGTERM, exit status 0, and every file with records has been
     rotated (the final rotation);
  5. the next start counts on from the newest file, and appends nothing to
     a rotated one.

--build is for the node-local services of that build
(share/psibase/packages): without them psinode-rs has no HTTP server, and a
request is not a record.

The admin log stream (`/native/admin/log`, LOGGING.md, section 6) is read
here too: nothing before a configuration, the records its filter passes in
its format, a second configuration, a bad one (closed with 1008), and a
reader that reads nothing.

The node is the script's own: started here, stopped here by its pid.
"""
import argparse
import json
import os
import re
import signal
import socket
import struct
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402

CONFIG = '''# psinode config
[logger.size]
type         = file
filter       = Severity >= debug
format       = [{TimeStamp}] [{Severity}]{?: [{Channel}]}: {Message}{?: {RequestTarget}}
filename     = logs/node.log
target       = logs/old/node-%Y%m%d-%3N.log
rotationSize = 3000
maxFiles     = 3

[logger.timed]
type         = file
filter       = Severity >= debug
format       = {TimeStamp} {Message}
filename     = timed/now.log
target       = timed/t-%H%M%S-%N.log
rotationTime = PT2S

[logger.http]
type     = file
filter   = Channel = http
format   = {Json}
filename = http.json
'''

ROTATION_SIZE = 3000
# A file in the target directory that is not the logger's
FOREIGN = 'node-19990101-000.log'
FOREIGN_TEXT = '[1999-01-01T00:00:00.000Z] [info]: not this node\'s\n'
MAX_FILES = 3


class Failed(Exception):
    pass


def check(condition, what):
    if not condition:
        raise Failed(what)
    print('ok: ' + what, flush=True)


class LogReader:
    """A WebSocket on /native/admin/log, on the node's unix socket."""

    def __init__(self, path):
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.settimeout(10)
        self.s.connect(path)
        self.s.sendall(b'GET /native/admin/log HTTP/1.1\r\nHost: x-admin.psibase.localhost\r\n'
                       b'Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n'
                       b'Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n')
        self.data = b''
        while b'\r\n\r\n' not in self.data:
            chunk = self.s.recv(4096)
            if not chunk:
                break
            self.data += chunk
        head, _, self.data = self.data.partition(b'\r\n\r\n')
        status = head.split(b'\r\n')[0].decode(errors='replace')
        check(' 101 ' in status and b's3pPLMBiTxaQ9kYGzzhZRbK+xOo=' in head,
              'the upgrade of /native/admin/log is accepted: "%s"' % status)

    def send(self, text):
        payload = text.encode()
        mask = os.urandom(4)
        head = bytes([0x81])
        head += bytes([0x80 | len(payload)]) if len(payload) < 126 else bytes([0x80 | 126]) + struct.pack('>H', len(payload))
        self.s.sendall(head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload)))

    def frames(self, quiet):
        """What arrives until nothing has for `quiet` seconds:
        [(1, text) | (8, (code, reason))]."""
        out = []
        self.s.settimeout(quiet)
        while True:
            while True:
                data = self.data
                if len(data) < 2:
                    break
                n, at = data[1] & 0x7f, 2
                if n == 126:
                    if len(data) < 4:
                        break
                    n, at = struct.unpack('>H', data[2:4])[0], 4
                elif n == 127:
                    if len(data) < 10:
                        break
                    n, at = struct.unpack('>Q', data[2:10])[0], 10
                if len(data) < at + n:
                    break
                opcode, payload, self.data = data[0] & 0x0f, data[at:at + n], data[at + n:]
                if opcode == 1:
                    out.append((1, payload.decode()))
                elif opcode == 8:
                    out.append((8, (struct.unpack('>H', payload[:2])[0], payload[2:].decode())))
            try:
                chunk = self.s.recv(65536)
            except (socket.timeout, ConnectionError):
                return out
            if not chunk:
                return out
            self.data += chunk

    def close(self):
        self.s.close()


class Node:
    def __init__(self, args):
        self.args = args
        self.dir = os.path.join(args.work, 'node')
        self.socketpath = socket_paths.socket_path(os.path.join(self.dir, 'socket'))
        self.child = None
        os.makedirs(self.dir, exist_ok=True)
        with open(os.path.join(self.dir, 'config'), 'w') as f:
            f.write(CONFIG)

    def start(self):
        if os.path.exists(self.socketpath):
            os.remove(self.socketpath)
        # (--artifacts: the compiled services go to the scratch directory)
        argv = [self.args.psinode_rs, self.dir, '--insecure-test-mode', '-l', self.socketpath, '--host', 'psibase.localhost',
                '--artifacts', os.path.join(self.args.work, 'artifacts')]
        env = dict(os.environ)
        env['PSINODE_RS_PREFIX'] = os.path.abspath(self.args.build)
        with open(os.path.join(self.args.work, 'stderr.txt'), 'a') as err:
            self.child = subprocess.Popen(argv, stdout=err, stderr=err, env=env)
        deadline = time.time() + self.args.start_limit
        while time.time() < deadline:
            if self.child.poll() is not None:
                raise Failed('the node exited at start with status %d' % self.child.returncode)
            if self.request('/native/admin/status', quiet=True) is not None:
                return
            time.sleep(0.2)
        raise Failed('the node did not answer on its socket in %d s' % self.args.start_limit)

    def request(self, target, quiet=False, headers=''):
        """The status line of the answer, or None."""
        try:
            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
                s.settimeout(10)
                s.connect(self.socketpath)
                s.sendall(('GET %s HTTP/1.1\r\nHost: x-admin.psibase.localhost\r\n%sConnection: close\r\n\r\n'
                           % (target, headers)).encode())
                data = b''
                while b'\r\n' not in data:
                    chunk = s.recv(4096)
                    if not chunk:
                        break
                    data += chunk
                return data.split(b'\r\n')[0].decode(errors='replace') or None
        except OSError as e:
            if not quiet:
                print('request %s: %s' % (target, e), flush=True)
            return None

    def stop(self):
        if self.child is None or self.child.poll() is not None:
            return self.child.returncode if self.child else None
        self.child.send_signal(signal.SIGTERM)
        try:
            return self.child.wait(timeout=60)
        except subprocess.TimeoutExpired:
            self.child.kill()
            self.child.wait()
            raise Failed('the node did not stop within 60 s of SIGTERM')

    def path(self, *parts):
        return os.path.join(self.dir, *parts)


def listing(directory):
    """The log files of a directory (not the collector's manifest)."""
    if not os.path.isdir(directory):
        return []
    return sorted(name for name in os.listdir(directory) if not name.startswith('.') and name != FOREIGN)


def read(path):
    with open(path, errors='replace') as f:
        return f.read()


LINE = re.compile(r'^\[(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z)\] \[(debug|info|notice|warning|error|critical)\]( \[[^\]]+\])?: .+$')
ROTATED = re.compile(r'^node-(\d{8})-(\d{3,})\.log$')


def whole_lines(path):
    text = read(path)
    check(text.endswith('\n') or not text, '%s ends with a whole line' % os.path.basename(path))
    lines = text.splitlines()
    bad = [line for line in lines if not LINE.match(line)]
    check(not bad, '%s: %d lines, each a whole record%s' % (os.path.basename(path), len(lines), '' if not bad else ': ' + repr(bad[:2])))
    return lines


def run(args):
    node = Node(args)
    try:
        old = node.path('logs', 'old')
        # Not the logger's, though its pattern could have made the name:
        # never collected.
        os.makedirs(old, exist_ok=True)
        foreign = os.path.join(old, FOREIGN)
        with open(foreign, 'w') as f:
            f.write(FOREIGN_TEXT)
        node.start()
        # 1. By size. Each request is a record of about 110 bytes.
        sent = 0
        deadline = time.time() + args.time_limit
        seen = set()
        while time.time() < deadline:
            for _ in range(20):
                node.request('/native/admin/status?n=%d' % sent, quiet=True)
                sent += 1
            names = listing(old)
            seen.update(names)
            if len(names) > MAX_FILES:
                raise Failed('more than %d rotated files are kept: %s' % (MAX_FILES, names))
            if node.child.poll() is not None:
                raise Failed('the node exited with status %d' % node.child.returncode)
            if len(seen) >= MAX_FILES + 3:
                break
        check(True, 'never more than %d rotated files were kept' % MAX_FILES)
        check(len(seen) >= MAX_FILES + 3, 'the size logger rotated at least %d times (%d requests)' % (MAX_FILES + 3, sent))
        names = listing(old)
        check(all(ROTATED.match(name) for name in names), 'rotated files are named by the target pattern: %s' % names)
        today = time.strftime('%Y%m%d', time.gmtime())
        check(all(ROTATED.match(name).group(1) in (today, time.strftime('%Y%m%d', time.gmtime(time.time() - 3600))) for name in names),
              'the date in the names is the UTC date')
        counters = [int(ROTATED.match(name).group(2)) for name in names]
        check(counters == list(range(counters[0], counters[0] + len(counters))), 'the kept files have consecutive counters: %s' % counters)
        all_counters = sorted(int(ROTATED.match(name).group(2)) for name in seen)
        check(all_counters == list(range(1, len(all_counters) + 1)),
              'the counter started after the name that was taken (000) and never skipped')
        check(counters[-1] == all_counters[-1], 'the files deleted are the oldest')
        manifest = read(os.path.join(old, '.node-%Y%m%d-%3N.log.rotated')).split()
        check(manifest == names, 'the manifest names the rotated files that are kept, and nothing else')
        sizes = [os.path.getsize(os.path.join(old, name)) for name in names]
        check(all(0 < size <= ROTATION_SIZE for size in sizes), 'no rotated file is longer than rotationSize: %s' % sizes)
        lines = []
        for name in names:
            lines += whole_lines(os.path.join(old, name))
        lines += whole_lines(node.path('logs', 'node.log'))
        stamps = [LINE.match(line).group(1) for line in lines]
        check(stamps == sorted(stamps), 'the records of the kept files and the open file are in order of time')
        check(sum('Handled HTTP request' in line for line in lines) > 10, 'the requests are records')

        # 2. By time: the first record more than two seconds after the
        # schedule was set rotates the file.
        before = set(listing(node.path('timed')))
        time.sleep(2.5)
        node.request('/native/admin/status?timed', quiet=True)
        after = set(listing(node.path('timed')))
        check(len(after - before) >= 1, 'the timed logger rotated after two seconds: %s' % sorted(after - before))
        check(all(re.match(r'^t-\d{6}-\d+\.log$', name) for name in after - {'now.log'}), 'timed files are named by their pattern')

        # 3. JSON records of the requests
        # (One object a record, but not one line: the C++ JSON format ends
        # the Bytes and Time members with a newline, and so does this.)
        records, text, at = [], read(node.path('http.json')), 0
        decoder = json.JSONDecoder()
        while at < len(text):
            record, end = decoder.raw_decode(text, at)
            records.append(record)
            at = end
            while at < len(text) and text[at].isspace():
                at += 1
        requests = [r for r in records if r.get('Message') == 'Handled HTTP request']
        check(len(requests) >= sent, 'the JSON logger has a record for each of the %d requests (%d)' % (sent, len(requests)))
        sample = requests[-1]
        check(sample['Request']['Method'] == 'GET' and sample['Request']['Target'].startswith('/native/admin/status')
              and isinstance(sample['Response']['Status'], int) and 'RemoteEndpoint' in sample
              and re.match(r'^\d{4}-\d\d-\d\dT', sample['TimeStamp']) and sample['Severity'] in ('debug', 'info'),
              'a request record has Request, Response, RemoteEndpoint, TimeStamp and Severity')

        # 3b. The admin log stream (LOGGING.md, section 6)
        reader = LogReader(node.socketpath)
        node.request('/native/admin/status?before', quiet=True)
        check(reader.frames(0.7) == [], 'a reader of /native/admin/log is sent nothing before it has sent a configuration')
        reader.send(json.dumps({'filter': 'Channel = http', 'format': '{Json}'}))
        time.sleep(0.3)
        for i in range(5):
            node.request('/native/admin/status?stream%d' % i, quiet=True)
        got = [json.loads(text) for opcode, text in reader.frames(1.0) if opcode == 1]
        targets = [r['Request']['Target'] for r in got if r.get('Message') == 'Handled HTTP request']
        check([t for t in targets if '?stream' in t] == ['/native/admin/status?stream%d' % i for i in range(5)],
              'configured, it gets each record its filter passes as one text message, in order: %s' % targets)
        # (The JSON format has no Channel member; the http channel's records
        # are the requests.)
        check(all('Request' in r for r in got), 'and no record its filter does not pass: %s' % [r for r in got if 'Request' not in r][:2])
        reader.send(json.dumps({'filter': 'Channel = http', 'format': '{Severity}|{Message}'}))
        time.sleep(0.3)
        node.request('/native/admin/status?again', quiet=True)
        texts = [text for opcode, text in reader.frames(1.0) if opcode == 1]
        check(texts and all(re.match(r'^(debug|info)\|Handled HTTP request$', t) for t in texts),
              'a second configuration replaces the first: %s' % texts[-3:])
        reader.close()

        bad = LogReader(node.socketpath)
        bad.send('{"filter": "Severity >="}')
        closes = [text for opcode, text in bad.frames(2.0) if opcode == 8]
        check(len(closes) == 1 and closes[0][0] == 1008 and closes[0][1],
              'a configuration that does not parse closes the socket with code 1008 and a reason: %s' % closes)
        bad.close()

        # A reader that takes nothing holds nobody up, and is forgotten
        # when it goes.
        idle = LogReader(node.socketpath)
        idle.send(json.dumps({'filter': 'Severity >= debug', 'format': '{Json}'}))
        t = time.time()
        for i in range(400):
            node.request('/native/admin/status?idle%d' % i, quiet=True)
        check(time.time() - t < 30 and node.request('/native/admin/status') is not None,
              'with a reader that reads nothing, 400 requests are answered (%.1f s)' % (time.time() - t))
        idle.close()
        check(node.request('/native/admin/status') is not None, 'and after it has gone')

        # 4. The end
        # (A request's record is written after its reply: let the last one
        # land, or it may rotate the file between the listing and the stop.)
        time.sleep(0.5)
        # (And leave room in the open file for what the node logs as it
        # stops: a file that fills then is rotated by size first, and the
        # counter below is one more.)
        for i in range(200):
            path = node.path('logs', 'node.log')
            if os.path.exists(path) and os.path.getsize(path) < ROTATION_SIZE // 2:
                break
            node.request('/native/admin/status?room=%d' % i, quiet=True)
            time.sleep(0.05)
        open_lines = whole_lines(node.path('logs', 'node.log'))
        newest = max(int(ROTATED.match(name).group(2)) for name in listing(old))
        status = node.stop()
        check(status == 0, 'the node stopped with status 0 on SIGTERM (%s)' % status)
        check(not os.path.exists(node.path('logs', 'node.log')), 'the file being written was rotated at the end')
        check(not os.path.exists(node.path('timed', 'now.log')), 'the timed file was rotated at the end')
        names = listing(old)
        last = 'node-%s-%03d.log' % (time.strftime('%Y%m%d', time.gmtime()), newest + 1)
        check(len(names) <= MAX_FILES and names[-1][-7:] == last[-7:], 'its rotated name has the next counter: %s (expected %s; open file had %d lines)' % (names, last, len(open_lines)))
        final = whole_lines(os.path.join(old, names[-1]))
        check(final[:len(open_lines)] == open_lines, 'the rotated file is the file that was being written')
        check(os.path.getsize(node.path('http.json')) > 0, 'a file with no target and no pattern stays where it is')
        kept_before = {name: read(os.path.join(old, name)) for name in names}

        # 5. The next start
        node.start()
        for i in range(5):
            node.request('/native/admin/status?again=%d' % i, quiet=True)
        check(all(read(os.path.join(old, name)) == text for name, text in kept_before.items() if name in listing(old)),
              'nothing is appended to a rotated file by the next run')
        check(os.path.exists(node.path('logs', 'node.log')), 'the next run writes the file again')
        status = node.stop()
        check(status == 0, 'the node stopped with status 0 again (%s)' % status)
        counters = sorted(int(ROTATED.match(name).group(2)) for name in listing(old))
        check(counters[-1] == newest + 2, 'the next run counted on from the newest file: %s' % counters)
        check(len(counters) <= MAX_FILES, 'and kept at most %d' % MAX_FILES)
        check(read(foreign) == FOREIGN_TEXT, 'the file in the target directory that the node did not rotate is as it was')
    finally:
        try:
            node.stop()
        except Failed as e:
            print('at the end: %s' % e, flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--build', required=True, help='the C++ build tree, for its node-local services')
    parser.add_argument('--work', required=True, help='a scratch directory (short: it holds a unix socket)')
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--time-limit', type=int, default=300, help='seconds for the rotations to be seen')
    parser.add_argument('--start-limit', type=int, default=600, help='seconds for the node to answer (a first start installs its services)')
    args = parser.parse_args()
    args.psinode_rs = os.path.abspath(args.psinode_rs)
    args.work = os.path.abspath(args.work)
    os.makedirs(args.work, exist_ok=True)
    try:
        run(args)
    except Failed as e:
        print('FAILED: %s' % e, flush=True)
        for name in ('stderr.txt',):
            path = os.path.join(args.work, name)
            if os.path.exists(path):
                print('---- %s\n%s' % (name, read(path)[-4000:]), flush=True)
        socket_paths.finish(args.work, False, args.keep)
        sys.exit(1)
    socket_paths.finish(args.work, True, args.keep)
    print('logging_live: passed', flush=True)


if __name__ == '__main__':
    main()

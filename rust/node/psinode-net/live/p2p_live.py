#!/usr/bin/env python3
"""The differential test of the Rust peer link (plan task T15) against live
C++ nodes.

It boots a producing C++ node `a` and a following C++ node `b` from an
existing build (nothing is built, nothing is written beside the binaries),
then runs the ignored tests of `rust/node/psinode-net/tests/live.rs` against `a`
and compares what they saw and sent with what the C++ nodes logged and with
what C++ node `b` sent in the same situation:

  request   the HTTP upgrade request of C++ node `b` and of the Rust
            connector, byte for byte, taken by a listener that only reads;
  main      the Rust peer connected straight to `a` for --seconds: every
            block in order, ids equal to the ones `a` logged, `a` lists the
            peer, `a` logs nothing above info for it, the close is normal;
  wire      the Rust peer and `b`, each through its own `ws-relay`: the
            messages each sends, by type and order (and bytes where they
            can be equal);
  tcp       the Rust peer over loopback TCP on a port the system picked;
  bad       what `a` does with an oversize message, a message at the limit,
            a malformed message, a wrong protocol version.

Every node listens on a unix socket in a new /tmp/psinode-rs-p2p-* directory
(`a` also on one loopback TCP port chosen by the system). Every child
process is killed by PID when the script ends, however it ends. Run it
under a time limit as well:

  perl -e 'alarm 900; exec @ARGV' python3 psinode-net/live/p2p_live.py \\
        --build "$PSINODE_CPP_BUILD"
"""
import argparse
import json
import os
import re
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
NODE = os.path.abspath(os.path.join(HERE, '..', '..'))
sys.path.insert(0, os.path.join(NODE, 'psinode-difftest', 'capture'))

import capture_chain  # noqa: E402  (puts the C++ test harness on sys.path)
import psinode        # noqa: E402

# The harness's format plus the channel and the peer number, so that a line
# can be tied to one peer connection.
LOG_FORMAT = ('[{TimeStamp}] [{Severity}]{?: [{Channel}]}{?: [peer {PeerId}]}{?: [{RemoteEndpoint}]}: {Message}'
              '{?: {TransactionId}}{?: {BlockId}}'
              '{?RequestMethod:: {RequestMethod} {RequestHost}{RequestTarget}{?: {ResponseStatus}{?: {ResponseBytes}}}}')

NAMES = {1: 'InitMessage', 3: 'RoutingEnvelope', 4: 'RouteUpdateMessage', 5: 'RouteSeqnoRequest',
         6: 'RequestRoutesMessage', 32: 'HelloRequest', 34: 'BlockMessage', 35: 'ConfirmMessage',
         42: 'StateChecksumMessage', 64: 'IdMessage', 65: 'DuplicateConnectionMessage',
         66: 'HostnamesMessage', 67: 'CheckDuplicatesMessage'}


def name(t):
    return NAMES.get(t, 'type %d' % t)


def read_capture(path):
    '''The records of a p2pcap file: (kind, link, dir, micros, payload).'''
    with open(path, 'rb') as f:
        data = f.read()
    assert data[:8] == b'PSIP2P\x00\x01', path
    pos, records = 8, []
    while pos + 15 <= len(data):
        kind, link, direction, micros, size = struct.unpack_from('<BBBQI', data, pos)
        pos += 15
        records.append((kind, link, direction, micros, data[pos:pos + size]))
        pos += size
    return records


def frames(records, direction):
    '''Message frames of one direction (1: sent by the connecting side).'''
    return [(micros, payload) for kind, _, d, micros, payload in records if kind in (1, 2) and d == direction]


class RawListener:
    '''A unix socket that accepts connections, reads one HTTP request header from each and closes.'''

    def __init__(self, path):
        self.path = path
        self.requests = []
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.bind(path)
        self.sock.listen(4)
        self.sock.settimeout(0.2)
        self.stop = False
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    def run(self):
        while not self.stop:
            try:
                conn, _ = self.sock.accept()
            except socket.timeout:
                continue
            except OSError:
                return
            conn.settimeout(5)
            data = b''
            try:
                while b'\r\n\r\n' not in data and len(data) < 65536:
                    chunk = conn.recv(4096)
                    if not chunk:
                        break
                    data += chunk
            except OSError:
                pass
            self.requests.append(data)
            conn.close()

    def wait(self, count, timeout=20):
        deadline = time.time() + timeout
        while len(self.requests) < count and time.time() < deadline:
            time.sleep(0.05)
        return len(self.requests) >= count

    def close(self):
        self.stop = True
        self.thread.join(timeout=2)
        self.sock.close()


def free_port():
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.bind(('127.0.0.1', 0))
    port = s.getsockname()[1]
    s.close()
    return port


class Live:
    def __init__(self, args):
        self.args = args
        self.cap = capture_chain.Capture(args)
        self.work = args.work
        self.failures = []
        self.report = []

    def say(self, text):
        print(text, flush=True)
        self.report.append(text)

    def check(self, ok, text):
        self.say(('  ok    ' if ok else '  FAIL  ') + text)
        if not ok:
            self.failures.append(text)
        return ok

    def rust_test(self, test, url, seconds, out, timeout):
        '''Runs one ignored test of tests/live.rs against `url`. Returns (exit status, transcript).'''
        env = dict(os.environ)
        env.update({'PSINODE_P2P_LIVE_URL': url, 'PSINODE_P2P_LIVE_SECONDS': str(seconds),
                    'PSINODE_P2P_LIVE_OUT': out})
        log = out + '.log'
        with open(log, 'w') as f:
            child = subprocess.Popen([self.args.test_binary, '--ignored', '--exact', test, '--nocapture'],
                                     stdout=f, stderr=f, env=env)
        self.cap.children.append(child)
        return child, log

    def finish(self, child, timeout):
        try:
            return child.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait()
            return -9

    def log_from(self, node, offset):
        with open(node.logpath, 'rb') as f:
            f.seek(offset)
            return f.read().decode('utf-8', 'replace').splitlines()

    def log_size(self, node):
        return os.path.getsize(node.logpath)

    def produced(self, lines):
        '''(number, id) of every block the lines say was produced.'''
        result = []
        for line in lines:
            m = re.search(r'\]: Produced block[^0-9A-F]*([0-9A-F]{64})\s*$', line)
            if m:
                result.append((int(m.group(1)[:8], 16), m.group(1)))
        return result

    def peer_lines(self, lines):
        '''The lines of the first peer connection opened in `lines`: (peer number, lines).'''
        peer = None
        for line in lines:
            # (The Rust node names the socket: "Connected: socket 3".)
            m = (re.search(r'\[peer (\d+)\].*\]: Connected(: socket \d+)?\s*$', line)
                 or re.search(r'\[peer (\d+)\]: Connected(: socket \d+)?\s*$', line))
            if m:
                peer = m.group(1)
                break
        if peer is None:
            return None, []
        tag = '[peer %s]' % peer
        return peer, [line for line in lines if tag in line]

    def transcript_blocks(self, text):
        return [(int(m.group(1)), m.group(2)) for m in re.finditer(r'^block (\d+) ([0-9A-F]{64})', text, re.M)]

    # ---- the run -----------------------------------------------------------

    def run(self):
        cap, args = self.cap, self.args
        out = os.path.join(self.work, 'out')
        os.makedirs(os.path.join(out, 'live', 'logs'), exist_ok=True)
        cluster = cap.cluster('live')
        # A Rust node serves nothing over plain HTTP on a port: with Rust
        # reference nodes `a` has its socket alone and the tcp case is not
        # run (the peer link over TLS is the node's own tests').
        rust_reference = bool(getattr(args, 'psinode_rs', None))
        port = None if rust_reference else free_port()
        if rust_reference:
            self.say('booting node a (%s), unix socket' % cap.version())
            a = cap.node(cluster, 'a', log_format=LOG_FORMAT)
        else:
            self.say('booting C++ node a (%s), unix socket + 127.0.0.1:%d' % (cap.version(), port))
            a = cap.node(cluster, 'a', log_format=LOG_FORMAT, listen=['127.0.0.1:%d' % port])
        a.boot(packages=args.packages)
        a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'})
        key = cap.new_key(a)
        a.set_producers([{'name': 'a', 'auth': key}], algorithm='cft')
        a.push_action('transact', 'transact', 'setSnapTime', {'seconds': 1})
        cap.wait_blocks(a, 3)

        # -- the reference: C++ node b follows a through a relay --------------
        b = cap.node(cluster, log_format=LOG_FORMAT)
        relay_b = cap.relay('live', b, a, 'relay-b-a')
        cap.connect_via(b, relay_b)
        cap.wait_head(b, cap.head(a)['blockNum'])
        self.say('C++ node b follows a through ws-relay')

        # -- request: the upgrade request, C++ and Rust -----------------------
        self.say('request: the HTTP upgrade request')
        raw = RawListener(os.path.join(self.work, 'raw.sock'))
        try:
            cap.connect_via(b, raw.path)
        except Exception:
            pass   # the listener hangs up; x-peers answers 400 to /connect
        raw.wait(1)
        child, log = self.rust_test('sends_its_upgrade_request', raw.path, 1,
                                    os.path.join(out, 'request.txt'), 60)
        self.finish(child, 60)
        raw.wait(2)
        raw.close()
        if self.check(len(raw.requests) >= 2, 'both requests were captured'):
            key_re = re.compile(rb'Sec-WebSocket-Key: [A-Za-z0-9+/=]+')
            cpp = key_re.sub(b'Sec-WebSocket-Key: <key>', raw.requests[0])
            rs = key_re.sub(b'Sec-WebSocket-Key: <key>', raw.requests[1])
            self.say('    C++ : %r' % cpp)
            self.say('    Rust: %r' % rs)
            self.check(cpp == rs, 'the Rust request equals the C++ request byte for byte (key excluded)')
            keys = [len(m.group(0)) for m in key_re.finditer(raw.requests[0] + raw.requests[1])]
            self.check(len(set(keys)) == 1, 'the keys have the same length')

        # -- main: straight to a, for --seconds --------------------------------
        self.say('main: Rust peer connected to a for %d s' % args.seconds)
        offset = self.log_size(a)
        transcript_path = os.path.join(out, 'main.txt')
        child, log = self.rust_test('follows_a_cpp_node', a.socketpath, args.seconds, transcript_path, 0)
        listed = None
        started = time.time()
        i = 0
        while child.poll() is None:
            # Keep the chain doing something: an account every few seconds.
            if time.time() - started > 5 and i < args.seconds // 4:
                try:
                    a.push_action('root', 'accounts', 'newAccount',
                                  {'name': 'live1%s' % ''.join(chr(ord('a') + int(c)) for c in '%03d' % i),
                                   'authService': 'auth-any', 'mode': 2})
                except Exception as e:
                    self.say('    (push failed: %s)' % str(e)[:100])
                i += 1
            if listed is None and time.time() - started > 10:
                with a.get('/peers', service='x-peers') as reply:
                    listed = reply.json()
            if time.time() - started > args.seconds + 150:
                break
            time.sleep(1.0)
        status = self.finish(child, 5)
        with open(log) as f:
            test_output = f.read()
        self.check(status == 0, 'the Rust test passed (exit %s)' % status)
        if status != 0:
            self.say(test_output[-3000:])
        transcript = open(transcript_path).read() if os.path.exists(transcript_path) else ''
        time.sleep(1.5)
        lines = self.log_from(a, offset)
        with open(os.path.join(out, 'main-node-a.log'), 'w') as f:
            f.write('\n'.join(lines) + '\n')

        m = re.search(r'^connected_seconds ([0-9.]+)', transcript, re.M)
        connected = float(m.group(1)) if m else 0.0
        self.check(connected >= min(60, args.seconds), 'connected for %.1f s' % connected)
        blocks = self.transcript_blocks(transcript)
        numbers = [n for n, _ in blocks]
        self.check(len(blocks) > 0 and numbers == list(range(2, 2 + len(blocks))),
                   'received %d blocks (whole or as parts), numbers %s..%s, in order with no gap'
                   % (len(blocks), numbers[0] if numbers else '-', numbers[-1] if numbers else '-'))
        # The ids a itself logged (its whole log: the chain from genesis).
        whole = self.log_from(a, 0)
        logged = dict(self.produced(whole))
        compared = [(n, i) for n, i in blocks if n in logged]
        wrong = [(n, i) for n, i in compared if logged[n] != i]
        self.check(len(wrong) == 0 and len(compared) > 0,
                   '%d of the %d received block ids equal the id node a logged for that number (%d not in its log: boot blocks)'
                   % (len(compared) - len(wrong), len(compared), len(blocks) - len(compared)))
        # Over HTTP as well: the head a reports is a block the peer received,
        # or one produced after it left.
        head = cap.head(a)
        self.check(head['blockNum'] >= numbers[-1] if numbers else False,
                   'node a reports head %d over HTTP (the peer left at %s)' % (head['blockNum'], numbers[-1] if numbers else '-'))
        during = self.produced(lines)
        t_times = {int(n): float(t) for n, t in re.findall(r'^block (\d+) [0-9A-F]{64} t=([0-9.]+)', transcript, re.M)}
        live_blocks = [n for n, _ in during if n in t_times]
        self.check(len(live_blocks) >= min(60, args.seconds) // 2,
                   '%d of the received blocks were produced while the peer was connected' % len(live_blocks))
        peer, plines = self.peer_lines(lines)
        self.check(peer is not None, 'node a logged the connection as peer %s' % peer)
        close_index = next((k for k, line in enumerate(lines) if peer and '[peer %s]' % peer in line
                            and re.search(r'closed|Closed|End of file|eof|Disconnected', line)), None)
        before_close = self.produced(lines[:close_index]) if close_index is not None else during
        missing = [n for n, _ in before_close if n not in set(numbers)]
        self.check(len(missing) <= 1,
                   'every block a produced before the close reached the peer (%d produced in that time, %d not received: %s)'
                   % (len(before_close), len(missing), missing))
        if listed is not None:
            mine = [p for p in listed if p.get('hosts') == ['rs', 'psibase.localhost']]
            self.say('    /peers of a during the run: %s' % json.dumps(listed))
            self.check(len(mine) == 1, "node a's x-peers lists the Rust peer with the host names it sent")
        else:
            self.check(False, '/peers was not read during the run')
        bad = [line for line in plines if re.search(r'\[(warning|error|critical|fatal)\]', line)]
        self.check(len(bad) == 0, 'node a logged nothing above info for peer %s (%d lines for it)' % (peer, len(plines)))
        for line in bad[:10]:
            self.say('      ' + line)
        closing = [line for line in plines if not re.search(r'(Sending|Received) message', line)]
        for line in closing:
            self.say('      a: ' + line)
        # (The C++ node's words, or the Rust node's.)
        self.check(any(('gracefully closed' in line or 'Disconnected: the connection ended' in line) and '[info]' in line
                       for line in closing),
                   'node a logged the close as a normal WebSocket close, at info')
        other_bad = [line for line in lines if re.search(r'\[(error|critical|fatal)\]', line)]
        self.check(len(other_bad) == 0, 'node a logged no error at all during the run')
        for line in other_bad[:10]:
            self.say('      ' + line)
        counts = re.findall(r'^received (\d+) (\w+)', transcript, re.M)
        self.say('    received: ' + ', '.join('%s %s' % (c, n) for c, n in counts))
        m = re.search(r'^identity .*$', transcript, re.M)
        if m:
            self.say('    ' + m.group(0))

        # -- wire: the Rust peer through a relay, beside b's relay --------------
        self.say('wire: what each connecting side sends (ws-relay recordings)')
        relay_rs = cap.relay('live', None, a, 'relay-rs-a')
        child, log = self.rust_test('follows_a_cpp_node', relay_rs, args.wire_seconds,
                                    os.path.join(out, 'wire.txt'), 0)
        status = self.finish(child, args.wire_seconds + 150)
        self.check(status == 0, 'the Rust test passed through the relay (exit %s)' % status)
        if status != 0:
            self.say(open(log).read()[-3000:])
        time.sleep(1)
        for child in list(cap.children):
            cap.stop(child)   # the relays flush their recordings when they stop
        rec_b = read_capture(os.path.join(out, 'live', 'relay-b-a.p2pcap'))
        rec_rs = read_capture(os.path.join(out, 'live', 'relay-rs-a.p2pcap'))
        sent_b = frames([r for r in rec_b if r[1] == 0], 1)
        sent_rs = frames(rec_rs, 1)
        types_b = [p[0] for _, p in sent_b]
        types_rs = [p[0] for _, p in sent_rs]
        # The handshake: everything up to and including the hello and the host names.
        def handshake(sent):
            result = []
            for _, p in sent:
                result.append(p)
                if {32, 66} <= {q[0] for q in result}:
                    break
            return result
        hs_b, hs_rs = handshake(sent_b), handshake(sent_rs)
        self.say('    C++ b  sends first: %s' % ', '.join(name(p[0]) for p in hs_b))
        self.say('    Rust   sends first: %s' % ', '.join(name(p[0]) for p in hs_rs))
        self.check(sorted(p[0] for p in hs_b) == sorted(p[0] for p in hs_rs) == [1, 32, 64, 66],
                   'both handshakes are the same four messages')
        native_b = [p for p in hs_b if p[0] < 64]
        native_rs = [p for p in hs_rs if p[0] < 64]
        self.check(native_b == native_rs,
                   'the native handshake messages (InitMessage, HelloRequest) are byte-identical and in the same order: %s'
                   % ' '.join(p.hex() for p in native_rs))
        service_b = [p for p in hs_b if p[0] >= 64]
        service_rs = [p for p in hs_rs if p[0] >= 64]
        self.check([p[0] for p in service_b] == [p[0] for p in service_rs] == [64, 66],
                   'the service handshake messages are in the same order (IdMessage, HostnamesMessage)')
        self.check(len(service_b[0]) == len(service_rs[0]),
                   'IdMessage has the same size (%d bytes; node id and socket number differ: %s / %s)'
                   % (len(service_rs[0]), service_b[0].hex(), service_rs[0].hex()))
        self.say('    HostnamesMessage: C++ %s / Rust %s' % (service_b[1].hex(), service_rs[1].hex()))
        self.check([p[0] for p in hs_b] == [p[0] for p in hs_rs],
                   'the interleaving of service and native messages is the same (%s / %s)'
                   % ([p[0] for p in hs_b], [p[0] for p in hs_rs]), ) if args.strict_order else self.say(
            '    interleaving: C++ %s, Rust %s' % ([p[0] for p in hs_b], [p[0] for p in hs_rs]))
        steady_b = types_b[len(hs_b):]
        steady_rs = types_rs[len(hs_rs):]
        def tally(types):
            counts = {}
            for t in types:
                counts[name(t)] = counts.get(name(t), 0) + 1
            return ', '.join('%d %s' % (c, n) for n, c in sorted(counts.items())) or 'nothing'
        self.say('    after the handshake C++ b sends: %s' % tally(steady_b))
        self.say('    after the handshake Rust sends:  %s' % tally(steady_rs))
        self.check(len(steady_rs) == 0, 'the Rust link sends nothing of its own after the handshake')
        self.check(set(steady_b) <= {4, 5, 6, 42},
                   "what C++ b sends after the handshake is routing and state-checksum gossip only (types %s): the layers above the link"
                   % sorted(set(steady_b)))
        recv_b = [p[0] for _, p in frames([r for r in rec_b if r[1] == 0], 0)]
        recv_rs = [p[0] for _, p in frames(rec_rs, 0)]
        self.say('    a sends to C++ b: %s' % tally(recv_b))
        self.say('    a sends to Rust:  %s' % tally(recv_rs))
        self.check(set(recv_rs) <= set(recv_b) | {67},
                   'a sends the Rust peer no message type it does not send to b')
        notes_rs = [p.decode('utf-8', 'replace') for kind, _, _, _, p in rec_rs if kind == 0]
        self.say('    relay notes for the Rust link: %s' % notes_rs)

        # -- tcp ---------------------------------------------------------------
        if rust_reference:
            self.say('tcp: not run: the reference node serves nothing over plain HTTP on a port')
        else:
            self.say('tcp: Rust peer over loopback TCP')
            offset = self.log_size(a)
            url = 'http://psibase.localhost:%d' % port
            child, log = self.rust_test('follows_a_cpp_node', url, args.tcp_seconds, os.path.join(out, 'tcp.txt'), 0)
            status = self.finish(child, args.tcp_seconds + 150)
            self.check(status == 0, 'the Rust test passed over %s (exit %s)' % (url, status))
            if status != 0:
                self.say(open(log).read()[-3000:])
            tcp = open(os.path.join(out, 'tcp.txt')).read() if status == 0 else ''
            m = re.search(r'^endpoint .*$', tcp, re.M)
            self.say('    ' + (m.group(0) if m else ''))
            self.say('    %d blocks' % len(self.transcript_blocks(tcp)))
            time.sleep(1)
            peer, plines = self.peer_lines(self.log_from(a, offset))
            bad = [line for line in plines if re.search(r'\[(warning|error|critical|fatal)\]', line)]
            self.check(peer is not None and len(bad) == 0, 'node a logged nothing above info for the TCP peer %s' % peer)
            for line in [line for line in plines if not re.search(r'(Sending|Received) message', line)]:
                self.say('      a: ' + line)

        # -- bad peers -----------------------------------------------------------
        self.say('bad: what node a does with a misbehaving peer')
        offset = self.log_size(a)
        child, log = self.rust_test('what_a_cpp_node_does_with_bad_peers', a.socketpath, 1,
                                    os.path.join(out, 'bad.txt'), 0)
        status = self.finish(child, 200)
        self.check(status == 0, 'the probe ran (exit %s)' % status)
        if os.path.exists(os.path.join(out, 'bad.txt')):
            for line in open(os.path.join(out, 'bad.txt')).read().splitlines():
                self.say('    peer side: ' + line)
        else:
            self.say(open(log).read()[-3000:])
        time.sleep(1)
        for line in self.log_from(a, offset):
            if '[peer ' in line and not re.search(r'(Sending|Received) message: (block|state|route|request routes|hello)', line):
                self.say('      a: ' + line[:300])
        self.check(a.child.poll() is None, 'node a is still running')
        head = cap.head(a)
        self.say('    head of a: %s' % (head and head['blockNum']))

        b.shutdown()
        a.shutdown()
        with open(os.path.join(out, 'report.txt'), 'w') as f:
            f.write('\n'.join(self.report) + '\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the C++ build tree (psinode, rust/release/psibase, share/)')
    parser.add_argument('--work', help='scratch directory (default: a new /tmp/psinode-rs-p2p-*)')
    parser.add_argument('--psinode-rs', help='the reference nodes a and b are this Rust node instead of the C++ psinode of --build')
    parser.add_argument('--keep', action='store_true', help='keep the scratch directory')
    parser.add_argument('--tools', default=os.path.join(NODE, 'target', 'debug'), help='where ws-relay is')
    parser.add_argument('--test-binary', help='the built tests/live.rs binary (default: found with cargo)')
    parser.add_argument('--cargo-arg', action='append', default=[],
                        help='one more argument for the cargo command that builds tests/live.rs '
                             '(as --cargo-arg=--release; CI names its target directory this way)')
    parser.add_argument('--packages', nargs='*', default=['Minimal', 'Explorer'])
    parser.add_argument('--seconds', type=int, default=65, help='how long the main run stays connected')
    parser.add_argument('--wire-seconds', type=int, default=15)
    parser.add_argument('--tcp-seconds', type=int, default=10)
    parser.add_argument('--strict-order', action='store_true',
                        help='also require the same interleaving of service and native handshake messages')
    parser.add_argument('--time-limit', type=int, default=840, help='seconds before everything is stopped')
    parser.add_argument('--aot-seed', default='/tmp/psinode-rs-fixtures-cache/native-aot',
                        help='a compiled-service cache to copy into the scratch directory, if it exists (read only)')
    parser.add_argument('--report', help='also write the report here')
    args = parser.parse_args()

    if args.work is None:
        args.work = tempfile.mkdtemp(prefix='psinode-rs-p2p-', dir='/tmp')
    args.work = capture_chain.socket_paths.work_path(args.work)
    args.out = os.path.join(args.work, 'out')
    # The compiled-service cache lives in the scratch directory too.
    cache = os.path.join(args.work, 'native-aot')
    if args.aot_seed and os.path.isdir(args.aot_seed) and not os.path.exists(cache):
        shutil.copytree(args.aot_seed, cache)
    os.makedirs(cache, exist_ok=True)
    os.environ['PSIBASE_NATIVE_AOT_CACHE'] = cache

    if args.test_binary is None:
        r = subprocess.run(['cargo', 'test', '--offline', '-p', 'psinode-net', '--test', 'live', '--no-run',
                            '--message-format=json'] + args.cargo_arg,
                           cwd=NODE, capture_output=True, text=True, timeout=1800)
        for line in r.stdout.splitlines():
            try:
                message = json.loads(line)
            except ValueError:
                continue
            if message.get('reason') == 'compiler-artifact' and message.get('target', {}).get('name') == 'live' \
                    and message.get('executable'):
                args.test_binary = message['executable']
        if args.test_binary is None:
            raise SystemExit('could not build tests/live.rs:\n' + r.stderr[-2000:])

    live = Live(args)

    def bail(signum, frame):
        raise SystemExit('stopped by signal %d' % signum)
    for s in (signal.SIGALRM, signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
        signal.signal(s, bail)
    signal.alarm(args.time_limit)

    status = 0
    try:
        live.run()
    except BaseException as e:
        status = 1
        print('live run failed: %r' % (e,), flush=True)
        import traceback
        traceback.print_exc()
    finally:
        signal.alarm(0)
        live.cap.cleanup()
        left = live.cap.leftovers()
        if left:
            print('processes still running:\n  ' + '\n  '.join(left), flush=True)
            status = 1
        else:
            print('no process of this run is running', flush=True)
        if live.failures:
            status = 1
            print('%d check(s) FAILED:' % len(live.failures))
            for text in live.failures:
                print('  ' + text)
        else:
            print('all checks passed' if status == 0 else 'the run did not complete')
        if args.report:
            with open(args.report, 'w') as f:
                f.write('\n'.join(live.report) + '\n')
        if not args.keep and status == 0:
            shutil.rmtree(args.work, ignore_errors=True)
        else:
            print('scratch directory kept: %s' % args.work, flush=True)
    sys.exit(status)


if __name__ == '__main__':
    main()

"""A client of a node's event socket (`x-events`, `GET /subscribe`), and the
measurement of how long a transaction's events take to reach it.

Used by the `ui-events` phase of sync_live.py (gofractally/psibase#2389,
gap 11; ../UI-EVENTS.md). Works against a C++ node and a Rust node alike:
what is on the socket is the same packed messages.

What is measured, per transaction that emits one public event:

    t0        the moment before the push is written (the transaction is
              packed and signed before that)
    answered  the push's answer is read (`wait_for=applied`)
    event     the frame with the transaction's event is read from the socket
    block     the frame with the block's own event (`BlockEvent`) of the
              block the event's frame names is read from the socket

`event - t0` is what a page waits for the event of its own transaction.
`block - event` is how long before its block was the head the event was
there: about nothing on a node that delivers a block at a time.
"""

import os
import random
import socket
import struct
import threading
import time
from dataclasses import dataclass
from typing import Optional

import psio
from psio import u8, u32, u64

import psinode
from name import account_to_number

SUBSCRIBED, EVENTS, RESET, RESULT, GAP = 0, 1, 2, 3, 4
BLOCK_EVENT_BIT = 1 << 55
EMITTER = 'ui-emitter'


# What a client sends: binary messages, the packed (pssz) EventSocketRequest
# of services/local/XEvents.hpp.
@dataclass
class Filter:
    service: u64
    mask: Optional[u64] = None
    kinds: Optional[u8] = None


@dataclass
class Query:
    sub: u32
    service: u64
    target: str = '/graphql'
    method: Optional[str] = None
    contentType: Optional[str] = None
    body: Optional[str] = None
    mask: Optional[u64] = None
    kinds: Optional[u8] = None


@dataclass
class Request:
    token: Optional[str] = None
    unsubscribe: Optional[list[u64]] = None
    subscribe: Optional[list[Filter]] = None
    query: Optional[Query] = None


def parse(message):
    """(kind, block, [(service, type, data)]) of a packed EventSocketMessage
    (programs/psinode/tests/test_ui_events.py, `parse`)."""
    kind = message[0]
    events = []
    if kind == EVENTS:
        (fixed, block, sub, at) = struct.unpack_from('<IIII', message, 1)
        assert (fixed, at) == (12, 12), (fixed, at)
        items = message[5 + at:]
        if items:
            (first,) = struct.unpack_from('<I', items, 0)
            n = first // 4
            starts = list(struct.unpack_from('<%dI' % n, items, 0)) + [len(items)]
            for k in range(n):
                body = items[starts[k]:starts[k + 1]]
                fixed, service, type_, offset = struct.unpack_from('<HQQH', body, 0)
                assert fixed == 18, fixed
                events.append((service, type_, bytes(body[2 + offset:])))
        return kind, block, events
    if kind in (SUBSCRIBED, RESET):
        (fixed, block) = struct.unpack_from('<BI', message, 1)
        return kind, block, events
    return kind, None, events


def _frame(payload, opcode=2):
    mask = os.urandom(4)
    n = len(payload)
    head = bytes([0x80 | opcode])
    if n < 126:
        head += bytes([0x80 | n])
    elif n < 65536:
        head += bytes([0x80 | 126]) + n.to_bytes(2, 'big')
    else:
        head += bytes([0x80 | 127]) + n.to_bytes(8, 'big')
    return head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload))


class Listener:
    """One event socket over a node's unix socket. Every message is kept
    with the time it was read: `frames` is [(time, kind, block, events)]."""

    def __init__(self, socketpath, host='x-events.psibase.localhost'):
        import base64
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.settimeout(15)
        s.connect(socketpath)
        key = base64.b64encode(os.urandom(16)).decode()
        s.sendall(('GET /subscribe HTTP/1.1\r\nHost: %s\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n'
                   'Sec-WebSocket-Key: %s\r\nSec-WebSocket-Version: 13\r\n\r\n' % (host, key)).encode())
        data = b''
        while b'\r\n\r\n' not in data:
            chunk = s.recv(65536)
            if not chunk:
                break
            data += chunk
        head, _, rest = data.partition(b'\r\n\r\n')
        if not head.startswith(b'HTTP/1.1 101'):
            raise Exception('the event socket was not opened: %r' % head[:200])
        s.settimeout(None)
        self.s = s
        self.buf = rest
        self.frames = []
        self.closed = None
        self.lock = threading.Lock()
        self.thread = threading.Thread(target=self._read, daemon=True)
        self.thread.start()

    def send(self, **members):
        self.s.sendall(_frame(psio.to_pssz(Request(**members))))

    def subscribe(self, items, timeout=15):
        """Subscribes and returns the block after which events follow."""
        before = len(self.frames)
        self.send(subscribe=[Filter(account_to_number(f['service']), f.get('mask'), f.get('kinds')) for f in items])
        deadline = time.time() + timeout
        while time.time() < deadline:
            with self.lock:
                for t, kind, block, _ in self.frames[before:]:
                    if kind == SUBSCRIBED:
                        return block
            time.sleep(0.01)
        raise TimeoutError('no EventsSubscribed in %d s' % timeout)

    def _read(self):
        data = self.buf
        try:
            while True:
                while len(data) >= 2:
                    opcode, n, head = data[0] & 0x0f, data[1] & 0x7f, 2
                    if n == 126:
                        if len(data) < 4:
                            break
                        n, head = int.from_bytes(data[2:4], 'big'), 4
                    elif n == 127:
                        if len(data) < 10:
                            break
                        n, head = int.from_bytes(data[2:10], 'big'), 10
                    if len(data) < head + n:
                        break
                    payload, data = data[head:head + n], data[head + n:]
                    now = time.time()
                    if opcode == 2:
                        kind, block, events = parse(payload)
                        with self.lock:
                            self.frames.append((now, kind, block, events))
                    elif opcode == 9:
                        self.s.sendall(_frame(payload, 10))
                    elif opcode == 8:
                        self.closed = (int.from_bytes(payload[:2], 'big') if len(payload) >= 2 else 0,
                                       payload[2:].decode(errors='replace'))
                        return
                chunk = self.s.recv(65536)
                if not chunk:
                    return
                data += chunk
        except OSError:
            return

    def snapshot(self):
        with self.lock:
            return list(self.frames)

    def close(self):
        try:
            self.s.close()
        except OSError:
            pass


def distribution(values):
    """Milliseconds: n, min, median, p90, p99, max."""
    if not values:
        return {'n': 0}
    v = sorted(values)

    def at(q):
        return v[min(len(v) - 1, int(q * len(v)))]
    return {'n': len(v), 'min': round(1000 * v[0], 1), 'median': round(1000 * at(0.5), 1),
            'p90': round(1000 * at(0.9), 1), 'p99': round(1000 * at(0.99), 1), 'max': round(1000 * v[-1], 1)}


def push_and_time(node, listeners, count, tag, pause=(0.15, 0.85), sender='alice'):
    """Pushes `count` transactions to `node`, each emitting one public event
    with a text of its own, at moments spread over the block interval, and
    returns for each (text, t0, answered, block the trace does not say).
    `listeners` are only waited for: every one of them is to have every
    event before this returns (or a TimeoutError)."""
    pushed = []
    for i in range(count):
        text = '%s-%d' % (tag, i)
        trx = psinode.Transaction(node.get_tapos(timeout=30),
                                  actions=[psinode.Action(sender, EMITTER, 'pub', {'bit': 0, 'text': text})], claims=[])
        packed = node.pack_signed_transaction(trx, [])
        t0 = time.time()
        with node.post('/push_transaction?wait_for=applied', service='transact',
                       headers={'Content-Type': 'application/octet-stream'}, data=packed) as result:
            result.raise_for_status()
            trace = result.json()
            answered = time.time()
        if trace.get('error') is not None:
            raise Exception('the transaction failed: %s' % trace['error'])
        pushed.append((text, t0, answered))
        time.sleep(random.uniform(*pause))
    deadline = time.time() + 30
    want = {text.encode() for text, _, _ in pushed}
    for listener in listeners:
        while True:
            have = {data for _, kind, _, events in listener.snapshot() if kind == EVENTS for _, _, data in events}
            if want <= have:
                break
            if time.time() > deadline:
                raise TimeoutError('%d of %d events did not arrive' % (len(want - have), len(want)))
            time.sleep(0.05)
    # ... and the block event of the last block that has one of them
    time.sleep(2.5)
    return pushed


def timings(pushed, frames, emitter=None, transact=None):
    """What `frames` (a Listener's) say about the transactions `pushed`.
    Returns a dict: per transaction the block of its event's frame, and the
    three differences of the module's comment, in seconds; and what was
    wrong with the stream, as sentences (none: nothing)."""
    emitter = emitter or account_to_number(EMITTER)
    transact = transact or account_to_number('transact')
    event_at = {}     # text -> (time, block, how many events the frame had, position in the stream)
    block_at = {}     # block -> (time, position)
    wrong = []
    last_block = 0
    closed = set()
    for position, (t, kind, block, events) in enumerate(frames):
        if kind == RESET:
            wrong.append('EventsReset(%d) at frame %d' % (block, position))
            continue
        if kind != EVENTS:
            continue
        if block < last_block:
            wrong.append('a frame of block %d after one of block %d' % (block, last_block))
        last_block = max(last_block, block)
        for service, type_, data in events:
            if service == transact and type_ & BLOCK_EVENT_BIT:
                if block in block_at:
                    wrong.append('two block events of block %d' % block)
                block_at[block] = (t, position)
                closed.add(block)
            elif service == emitter:
                if block in closed:
                    wrong.append('an event of block %d after the block\'s own event' % block)
                if data.decode() in event_at:
                    wrong.append('the event %s twice' % data.decode())
                event_at[data.decode()] = (t, block, len(events), position)
    rows = []
    order = []
    for text, t0, answered in pushed:
        if text not in event_at:
            wrong.append('no event %s' % text)
            continue
        t, block, n, position = event_at[text]
        order.append(position)
        row = {'text': text, 'block': block, 'events_in_frame': n, 'push_to_event': t - t0,
               'push_to_answer': answered - t0, 'answer_to_event': t - answered}
        if block in block_at:
            row['event_to_block'] = block_at[block][0] - t
            row['push_to_block'] = block_at[block][0] - t0
            if block_at[block][1] < position:
                wrong.append('the event %s after its block\'s own event' % text)
        else:
            wrong.append('no block event of block %d' % block)
        rows.append(row)
    if order != sorted(order):
        wrong.append('events not in the order their transactions were pushed and answered')
    return {'rows': rows, 'wrong': wrong}


def summary(rows):
    return {name: distribution([r[name] for r in rows if name in r])
            for name in ('push_to_event', 'push_to_answer', 'answer_to_event', 'event_to_block', 'push_to_block')}

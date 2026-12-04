#!/usr/bin/python

# Database health (gofractally/psibase#2396): the recorder's setting, the
# ring file, a range and the stream of a running node; the record's length
# and a node without a record (gofractally/psibase#2400). The format is
# doc/node-files/health-ring.md; the bytes themselves are checked against
# the example files by HealthTests.

import asyncio
import os
import struct
import subprocess
import tempfile
import time
import unittest

import testutil
import urllib3
import websockets
import websockets.exceptions

RECORD = 384
BUCKET = 8 + 3 * RECORD
RING_SIZE = 4096 + 604800 * RECORD

FIRST, CLOCK_BACK, NO_CHAIN, NO_MEMORY, NO_IO, NO_MACHINE, NO_STORE, WAS_OFF = (1 << i for i in range(8))

def check_of(record):
    '''The sum of the record's bytes but the check's own two, modulo 65536'''
    return (sum(record[:14]) + sum(record[16:])) % 65536

class Record:
    def __init__(self, data):
        assert len(data) == RECORD
        self.data = data
        self.time, self.seq, self.flags, self.check = struct.unpack_from('<QIHH', data, 0)
        (self.head_block, self.blocks_applied, self.transactions_applied, self.head_block_time,
         self.worst_block_us, self.worst_block_number, self.largest_block_bytes,
         self.irreversible_block) = struct.unpack_from('<8I', data, 16)
        self.peers, self.http_connections, self.websockets, self.requests, self.request_time_us = struct.unpack_from('<HHIII', data, 48)
        self.memory = struct.unpack_from('<6Q', data, 64)
        self.cpu_user_us, self.cpu_system_us, self.threads = struct.unpack_from('<IIH', data, 112)
        self.volume_size, self.volume_free = struct.unpack_from('<QQ', data, 128)
        self.machine_memory_mib, self.machine_memory_free_mib, self.load_x100, self.cpus = struct.unpack_from('<IIHH', data, 152)
        self.store_size, self.store_limit, self.limit_kind, self.cannot_grow, self.compactor, self.prior_shutdown = struct.unpack_from('<QQBBBB', data, 168)
        self.sessions, self.recycled_queue = struct.unpack_from('<HH', data, 188)
        (self.segments, self.segments_free, self.segments_active, self.segments_read_only,
         self.segments_pending, self.segments_queued, self.segments_pinned,
         self.segments_compactable) = struct.unpack_from('<8I', data, 192)
        self.operations = struct.unpack_from('<25I', data, 256)
    def valid(self):
        return self.time != 0 and self.check == check_of(self.data)

def health_path(path):
    return '/native/admin/health/' + path

def get_range(node, start, end, points):
    '''The buckets of a range: (bucket start, count, minimum, maximum, mean)'''
    with node.get(health_path('range?from=%d&to=%d&points=%d' % (start, end, points)), service='x-admin') as reply:
        reply.raise_for_status()
        assert reply.headers['Content-Type'] == 'application/octet-stream', reply.headers
        body = reply.content
    first, length, buckets = struct.unpack_from('<QII', body, 0)
    assert len(body) == 16 + buckets * BUCKET, (len(body), buckets)
    result = []
    for i in range(buckets):
        at = 16 + i * BUCKET
        count, zero = struct.unpack_from('<II', body, at)
        assert zero == 0
        records = [Record(body[at + 8 + n * RECORD: at + 8 + (n + 1) * RECORD]) for n in range(3)]
        result.append((first + i * length, count, *records))
    return (first, length, result)

def records_between(node, start, end):
    '''Every record of the seconds [start, end), one bucket a second'''
    assert end - start <= 2000
    (first, length, buckets) = get_range(node, start, end, end - start)
    assert (first, length) == (start, 1)
    return [mean for (_, count, _, _, mean) in buckets if count == 1]

def stream_url(node):
    url = urllib3.util.parse_url(node.url)
    return urllib3.util.Url('ws', url.auth, 'x-admin.' + url.host, url.port, health_path('stream')).url

async def wait_records(node, since, n, timeout=20):
    '''Waits until the ring holds n records from second `since` on'''
    deadline = time.time() + timeout
    while True:
        now = int(time.time())
        found = records_between(node, since, now + 2)
        if len(found) >= n:
            return found
        if time.time() > deadline:
            raise TimeoutError('%d records of %d' % (len(found), n))
        await asyncio.sleep(0.25)

def info_body(capacity, enabled, span=None):
    return ('{"version":1,"recordSize":384,"capacity":%d,"segmentSize":33554432,'
            '"compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":%s%s}'
            % (capacity, 'true' if enabled else 'false', '' if span is None else ',"span":%d' % span))

async def wait_for(what, done, timeout=10):
    deadline = time.time() + timeout
    while not done():
        if time.time() > deadline:
            raise TimeoutError(what)
        await asyncio.sleep(0.1)

async def live_records(stream, n):
    '''The next n records of the stream; segments in between are skipped'''
    live = []
    while len(live) < n:
        message = await asyncio.wait_for(stream.recv(), 10)
        if message[0] == 3:
            continue
        assert message[0] == 1 and len(message) == 1 + RECORD, message[:16]
        live.append(Record(message[1:]))
    return live

async def off_stream_start(stream):
    '''What one who connects while the record is off gets first: no history, the segments if the store gives them, the notice'''
    backfill = await asyncio.wait_for(stream.recv(), 10)
    assert backfill == b'\x02\x00\x00\x00\x00', backfill[:16]
    message = await asyncio.wait_for(stream.recv(), 10)
    if message[0] == 3:
        message = await asyncio.wait_for(stream.recv(), 10)
    assert message == b'\x04recorder off', message[:16]

class TestHealth(unittest.TestCase):
    @testutil.psinode_test
    async def test_health(self, cluster):
        (a,) = cluster.complete('a')

        # The setting: on by default, in the ring file, which is sparse
        with a.get(health_path('recorder'), service='x-admin') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.headers['Content-Type'], 'application/json')
            self.assertEqual(reply.text, '{"enabled":true}')
        ring = os.path.join(a.dir, 'health.ring')
        self.assertEqual(os.path.getsize(ring), RING_SIZE)
        self.assertLess(os.stat(ring).st_blocks * 512, 64 << 20)
        with open(ring, 'rb') as f:
            header = f.read(40)
        self.assertEqual(header[:8], b'psihlth1')
        self.assertEqual(struct.unpack_from('<HHIII', header, 8), (1, RECORD, 4096, 604800, 1000))
        self.assertEqual(header[32], 1)

        # The constants of the format and the store's sizes, as the store
        # holds them (psitri at 207d27eb: 32 MiB segments, 16 and 4 MiB
        # thresholds). The body's bytes are the format's.
        with a.get(health_path('info'), service='x-admin') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.headers['Content-Type'], 'application/json')
            self.assertEqual(reply.text, info_body(604800, True))

        started = int(time.time())
        a.boot(packages=['Minimal', 'Explorer'])

        # Three records, each in the slot of its second
        found = await wait_records(a, started, 3)
        with open(ring, 'rb') as f:
            for r in found:
                f.seek(4096 + (r.time % 604800) * RECORD)
                self.assertEqual(f.read(RECORD), r.data)
        # (a little more, so that the chain has made blocks between records)
        found = await wait_records(a, started, 5)
        now = int(time.time())
        for r in found:
            self.assertTrue(r.valid())
            self.assertTrue(started <= r.time <= now + 1, r.time)
        times = [r.time for r in found]
        self.assertEqual(times, sorted(set(times)))
        self.assertEqual([r.seq for r in found], list(range(found[0].seq, found[0].seq + len(found))))
        last = found[-1]
        self.assertEqual(last.flags & (NO_CHAIN | NO_STORE | NO_MEMORY | NO_MACHINE | NO_IO | CLOCK_BACK), 0, last.flags)
        # the chain
        self.assertGreaterEqual(last.head_block, 2)
        self.assertLessEqual(abs(last.head_block_time - last.time), 3)
        self.assertLessEqual(last.irreversible_block, last.head_block)
        self.assertGreaterEqual(last.irreversible_block, 1)
        self.assertGreaterEqual(sum(r.blocks_applied for r in found), 1)
        self.assertGreaterEqual(max(r.worst_block_number for r in found), 2)
        self.assertGreater(max(r.largest_block_bytes for r in found), 0)
        self.assertGreater(sum(r.requests for r in found), 0)
        self.assertGreater(sum(r.request_time_us for r in found), 0)
        self.assertGreaterEqual(last.http_connections, 0)
        self.assertEqual(last.peers, 0)
        # the store
        self.assertGreater(last.store_size, 0)
        self.assertGreater(last.segments, 0)
        self.assertEqual(last.store_size % last.segments, 0)
        self.assertLessEqual(last.segments_free + last.segments_active + last.segments_read_only
                             + last.segments_pending + last.segments_queued, last.segments + 2)
        self.assertGreaterEqual(last.segments_active, 1)
        self.assertGreaterEqual(last.sessions, 1)
        self.assertIn(last.prior_shutdown, (0, 1, 2, 255))
        self.assertGreater(sum(sum(r.operations) for r in found), 0)
        # the process and the machine
        self.assertGreater(sum(last.memory), 0)
        self.assertGreater(last.threads, 4)
        self.assertGreater(last.cpus, 0)
        self.assertGreater(last.volume_size, 0)
        self.assertGreaterEqual(last.volume_size, last.volume_free)
        self.assertGreater(last.machine_memory_mib, 0)
        self.assertGreater(sum(r.cpu_user_us + r.cpu_system_us for r in found), 0)

        # A range reduced to one bucket: the reduction rules on live records
        (first, length, buckets) = get_range(a, found[0].time, found[-1].time + 1, 1)
        self.assertEqual((first, len(buckets)), (found[0].time, 1))
        (start, count, minimum, maximum, mean) = buckets[0]
        self.assertEqual(count, len(found))
        for r in (minimum, maximum, mean):
            self.assertTrue(r.valid())
            self.assertEqual(r.time, start)
            self.assertEqual(r.prior_shutdown, last.prior_shutdown)
        self.assertEqual((minimum.seq, maximum.seq, mean.seq), (found[0].seq, last.seq, last.seq))
        self.assertEqual((minimum.head_block, maximum.head_block), (found[0].head_block, last.head_block))
        self.assertEqual(minimum.requests, min(r.requests for r in found))
        self.assertEqual(maximum.requests, max(r.requests for r in found))
        self.assertEqual(mean.requests, sum(r.requests for r in found) // len(found))
        flags_or = 0
        for r in found:
            flags_or |= r.flags
        self.assertEqual(maximum.flags, flags_or)

        # Requests that are refused
        def refused(path, status, text=None, method='GET', **kw):
            with a.request(method, health_path(path), service='x-admin', **kw) as reply:
                self.assertEqual(reply.status_code, status, reply.text)
                if text is not None:
                    self.assertEqual(reply.text, text)
        refused('range?from=10&to=10&points=5', 400, 'from must be less than to')
        refused('range?from=1&to=10&points=0', 400, 'points must be 1 to 2000')
        refused('range?from=1&to=10&points=2001', 400, 'points must be 1 to 2000')
        refused('range?from=1&to=10', 400, 'from, to and points are required')
        refused('range', 400, 'from, to and points are required')
        refused('range?from=x&to=10&points=1', 400, 'from must be a whole number')
        refused('range?from=1&to=-10&points=1', 400, 'to must be a whole number')
        refused('range?from=1&from=2&to=10&points=1', 400, 'from is given twice')
        refused('range?from=1&to=10&points=1&step=2', 400, 'Unknown parameter step')
        refused('range?from=1&to=10&points=1', 405, method='POST')
        refused('stream', 400, 'The health stream is a WebSocket: an upgrade is required')
        refused('stream', 405, method='POST')
        refused('recorder', 405, method='POST')
        refused('recorder', 415, method='PUT', data='{"enabled":false}')
        for body in ['', 'false', '{}', '{"enabled":1}', '{"enabled":"false"}',
                     '{"enabled":false,"x":1}', '{"enabled":false} x', '[false]']:
            refused('recorder', 400, 'The body must be {"enabled":true} or {"enabled":false}',
                    method='PUT', data=body, headers={'Content-Type': 'application/json'})
        refused('info', 405, method='POST')
        refused('info', 405, method='PUT', data='{}', headers={'Content-Type': 'application/json'})
        refused('other', 404)
        with a.get(health_path('recorder'), service='x-admin') as reply:
            self.assertEqual(reply.text, '{"enabled":true}')

        # The stream: an upgrade from another origin is refused
        url = stream_url(a)
        with self.assertRaises(websockets.exceptions.InvalidHandshake) as refusal:
            async with websockets.unix_connect(a.socketpath, url, origin='http://elsewhere.example'):
                pass
        # (the exception's shape depends on the version of the module)
        response = getattr(refusal.exception, 'response', None)
        self.assertEqual(response.status_code if response is not None else refusal.exception.status_code, 400)

        # The stream: the backfill, the segments, then a record each second
        async with websockets.unix_connect(a.socketpath, url, compression=None) as stream:
            backfill = await asyncio.wait_for(stream.recv(), 10)
            self.assertIsInstance(backfill, bytes)
            self.assertEqual(backfill[0], 2)
            (count,) = struct.unpack_from('<I', backfill, 1)
            self.assertEqual(len(backfill), 5 + count * RECORD)
            self.assertGreaterEqual(count, len(found))
            sent = [Record(backfill[5 + i * RECORD: 5 + (i + 1) * RECORD]) for i in range(count)]
            self.assertTrue(all(r.valid() for r in sent))
            self.assertEqual([r.time for r in sent], sorted(r.time for r in sent))
            self.assertIn(found[0].data, [r.data for r in sent])

            segments = await asyncio.wait_for(stream.recv(), 10)
            self.assertEqual(segments[0], 3)
            (at, n) = struct.unpack_from('<II', segments, 1)
            self.assertEqual(len(segments), 9 + 8 * n)
            self.assertLessEqual(abs(at - int(time.time())), 2)
            self.assertEqual(n, last.segments)
            states = [struct.unpack_from('<II', segments, 9 + 8 * i) for i in range(n)]
            # at least one segment is being written
            self.assertTrue(any(word & 4 for (word, age) in states))
            self.assertTrue(all(age < 3600 for (word, age) in states))

            live = []
            while len(live) < 3:
                message = await asyncio.wait_for(stream.recv(), 10)
                if message[0] == 3:
                    # (the first sample with a subscriber sends them once more)
                    continue
                self.assertEqual(message[0], 1)
                self.assertEqual(len(message), 1 + RECORD)
                live.append(Record(message[1:]))
            self.assertTrue(all(r.valid() for r in live))
            self.assertEqual([r.time for r in live], [live[0].time, live[0].time + 1, live[0].time + 2])
            self.assertGreater(live[0].time, sent[-1].time)
            # the subscriber is one of the node's WebSockets, and its connection is open
            self.assertGreaterEqual(live[-1].websockets, 1)
            self.assertGreaterEqual(live[-1].http_connections, 1)
            self.assertLessEqual(abs(live[-1].time - time.time()), 2)
            # what is sent is what is written
            self.assertEqual(records_between(a, live[1].time, live[1].time + 1)[0].data, live[1].data)

            # Off: the reply says that the record was removed, the notice,
            # and the file is gone
            with a.put(health_path('recorder'), service='x-admin', json={'enabled': False}) as reply:
                reply.raise_for_status()
                self.assertEqual(reply.text, '{"enabled":false,"removed":true}')
            while True:
                message = await asyncio.wait_for(stream.recv(), 10)
                if message[0] not in (1, 3):
                    break
            self.assertEqual(message, b'\x04recorder off')
            with a.get(health_path('recorder'), service='x-admin') as reply:
                self.assertEqual(reply.text, '{"enabled":false}')
            await wait_for('the file to go', lambda: not os.path.exists(ring))
            # no ring: capacity 0, and `span` is the ring that turning it on would make
            with a.get(health_path('info'), service='x-admin') as reply:
                self.assertEqual(reply.text, info_body(0, False, 604800))
            # The stream goes on from memory: a record each second, written nowhere
            unwritten = await live_records(stream, 3)
            self.assertTrue(all(r.valid() for r in unwritten))
            self.assertEqual([r.time for r in unwritten], [unwritten[0].time + i for i in range(3)])
            self.assertEqual(unwritten[0].flags & WAS_OFF, WAS_OFF)
            self.assertEqual(unwritten[1].flags & (FIRST | WAS_OFF), 0)
            self.assertGreater(unwritten[1].store_size, 0)
            self.assertGreaterEqual(unwritten[1].head_block, last.head_block)
            self.assertLessEqual(abs(unwritten[-1].time - time.time()), 2)
            self.assertFalse(os.path.exists(ring))
            # and a range has no records: what was recorded went with the file
            self.assertEqual(records_between(a, found[0].time, unwritten[-1].time + 1), [])
            # off when it is off: nothing was removed
            with a.put(health_path('recorder'), service='x-admin', json={'enabled': False}) as reply:
                self.assertEqual(reply.text, '{"enabled":false}')

        # One who connects while it is off: no history, the segments, the notice, then records
        async with websockets.unix_connect(a.socketpath, url, compression=None) as stream:
            await off_stream_start(stream)
            self.assertEqual(len(await live_records(stream, 1)), 1)

        # The setting holds across a restart: it is in the config file
        with open(os.path.join(a.dir, 'config')) as f:
            self.assertIn('\nhealth-recorder = off\n', f.read())
        a.shutdown()
        a.start(database_cache_policy='disabled')
        with a.get(health_path('recorder'), service='x-admin') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, '{"enabled":false}')
        restarted = int(time.time())
        await asyncio.sleep(1.5)
        self.assertEqual(records_between(a, restarted, restarted + 2), [])
        self.assertFalse(os.path.exists(ring))

        # On again, without a restart: a new ring of the configured span;
        # the first record after the start says so, and that the recorder
        # was off
        with a.put(health_path('recorder'), service='x-admin', json={'enabled': True}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, '{"enabled":true}')
        await wait_for('the new ring', lambda: os.path.exists(ring) and os.path.getsize(ring) == RING_SIZE)
        with a.get(health_path('info'), service='x-admin') as reply:
            self.assertEqual(reply.text, info_body(604800, True))
        again = await wait_records(a, restarted, 2)
        self.assertEqual(again[0].seq, 0)
        self.assertEqual(again[0].flags & (FIRST | WAS_OFF), FIRST | WAS_OFF)
        self.assertEqual(again[0].blocks_applied, 0)
        self.assertEqual(again[1].flags & (FIRST | WAS_OFF | CLOCK_BACK), 0)
        self.assertEqual(again[1].seq, 1)
        self.assertGreaterEqual(again[1].head_block, last.head_block)
        with open(ring, 'rb') as f:
            self.assertEqual(f.read(33)[32], 1)
        with open(os.path.join(a.dir, 'config')) as f:
            config = f.read()
        self.assertIn('\nhealth-recorder = on\n', config)
        self.assertNotIn('health-recorder = off', config)

        # And on after a restart: a first record, the earlier ones still there
        await wait_records(a, again[1].time + 1, 1)
        before = int(time.time()) + 1
        a.shutdown()
        a.start(database_cache_policy='disabled')
        with a.get(health_path('recorder'), service='x-admin') as reply:
            self.assertEqual(reply.text, '{"enabled":true}')
        deadline = time.time() + 20
        while True:
            fresh = [r for r in records_between(a, before, int(time.time()) + 2) if r.seq == 0]
            if fresh:
                break
            self.assertLess(time.time(), deadline)
            await asyncio.sleep(0.25)
        self.assertEqual(fresh[0].flags & (FIRST | WAS_OFF), FIRST)
        self.assertEqual(records_between(a, again[1].time, again[1].time + 1)[0].data, again[1].data)

    # The record's length (health-span) and a node that keeps none
    # (gofractally/psibase#2400)
    @testutil.psinode_test
    async def test_health_span(self, cluster):
        def size_of(span):
            return 4096 + span * RECORD
        (a,) = cluster.complete('a', extra_args=['--health-span', '120'])
        ring = os.path.join(a.dir, 'health.ring')
        config_path = os.path.join(a.dir, 'config')
        def info():
            with a.get(health_path('info'), service='x-admin') as reply:
                reply.raise_for_status()
                return reply.text
        def capacity_in_file():
            with open(ring, 'rb') as f:
                return struct.unpack_from('<I', f.read(20), 16)[0]

        # Two minutes: the file's length, its header, and what the node says
        started = int(time.time())
        self.assertEqual(os.path.getsize(ring), size_of(120))
        self.assertEqual(capacity_in_file(), 120)
        self.assertEqual(info(), info_body(120, True))
        found = await wait_records(a, started, 3)
        with open(ring, 'rb') as f:
            for r in found:
                f.seek(4096 + (r.time % 120) * RECORD)
                self.assertEqual(f.read(RECORD), r.data)
        # A range wider than the span is clipped to it; one that is older has no records
        now = int(time.time())
        (first, length, buckets) = get_range(a, now - 1000, now + 2, 10)
        self.assertEqual((first, length, len(buckets)), (now + 2 - 120, 12, 10))
        self.assertGreaterEqual(sum(count for (_, count, _, _, _) in buckets), 3)
        (first, length, buckets) = get_range(a, started - 500, started - 400, 4)
        self.assertEqual((first, length), (started - 500, 25))
        self.assertEqual([count for (_, count, _, _, _) in buckets], [0, 0, 0, 0])
        self.assertTrue(all(minimum.data == bytes(RECORD) for (_, _, minimum, _, _) in buckets))

        # Off: the file is gone, the stream still sends
        with a.put(health_path('recorder'), service='x-admin', json={'enabled': False}) as reply:
            self.assertEqual(reply.text, '{"enabled":false,"removed":true}')
        await wait_for('the file to go', lambda: not os.path.exists(ring))
        self.assertEqual(info(), info_body(0, False, 120))
        url = stream_url(a)
        async with websockets.unix_connect(a.socketpath, url, compression=None) as stream:
            await off_stream_start(stream)
            unwritten = await live_records(stream, 2)
            self.assertTrue(all(r.valid() for r in unwritten))
            self.assertEqual(unwritten[1].time, unwritten[0].time + 1)
            self.assertLessEqual(abs(unwritten[1].time - time.time()), 2)
        self.assertFalse(os.path.exists(ring))
        self.assertEqual(sorted(name for name in os.listdir(a.dir) if name.startswith('health')), [])

        # On: a new file of the configured span
        with a.put(health_path('recorder'), service='x-admin', json={'enabled': True}) as reply:
            self.assertEqual(reply.text, '{"enabled":true}')
        await wait_for('the new ring', lambda: os.path.exists(ring) and os.path.getsize(ring) == size_of(120))
        self.assertEqual(info(), info_body(120, True))
        on_at = int(time.time())
        kept = await wait_records(a, on_at, 3)
        self.assertEqual(records_between(a, found[0].time, found[0].time + 1), [])

        # Another span, longer: the records are still there
        a.shutdown()
        a.extra_args = ['--health-span', '300']
        a.start(database_cache_policy='disabled')
        self.assertEqual(os.path.getsize(ring), size_of(300))
        self.assertEqual(capacity_in_file(), 300)
        self.assertEqual(info(), info_body(300, True))
        for r in kept:
            self.assertEqual(records_between(a, r.time, r.time + 1)[0].data, r.data)
        with open(ring, 'rb') as f:
            f.seek(4096 + (kept[0].time % 300) * RECORD)
            self.assertEqual(f.read(RECORD), kept[0].data)
        more = await wait_records(a, int(time.time()) + 1, 2)

        # Shorter, from the config file: the newest minute is kept
        a.shutdown()
        a.extra_args = []
        with open(config_path) as f:
            config = f.read()
        with open(config_path, 'w') as f:
            # (at the top: before any section of the file)
            f.write('health-span = 60\n' + config)
        a.start(database_cache_policy='disabled')
        self.assertEqual(os.path.getsize(ring), size_of(60))
        self.assertEqual(info(), info_body(60, True))
        self.assertEqual(records_between(a, more[-1].time, more[-1].time + 1)[0].data, more[-1].data)
        self.assertFalse(os.path.exists(ring + '.resize'))
        (first, length, buckets) = get_range(a, more[-1].time - 200, more[-1].time + 1, 201)
        self.assertEqual((first, length, len(buckets)), (more[-1].time + 1 - 60, 1, 60))

        # No record at all: no file, and the recorder cannot be turned on
        a.shutdown()
        a.extra_args = ['--health-span', '0']
        a.start(database_cache_policy='disabled')
        self.assertFalse(os.path.exists(ring))
        self.assertEqual(info(), info_body(0, False))
        with a.get(health_path('recorder'), service='x-admin') as reply:
            self.assertEqual(reply.text, '{"enabled":false}')
        with a.put(health_path('recorder'), service='x-admin', json={'enabled': True}) as reply:
            self.assertEqual(reply.status_code, 409)
            self.assertEqual(reply.text, 'health-span is 0: this node keeps no health record')
        now = int(time.time())
        (first, length, buckets) = get_range(a, now - 700000, now, 2)
        self.assertEqual((first, [count for (_, count, _, _, _) in buckets]), (now - 604800, [0, 0]))
        async with websockets.unix_connect(a.socketpath, url, compression=None) as stream:
            await off_stream_start(stream)
            self.assertTrue((await live_records(stream, 1))[0].valid())
        self.assertFalse(os.path.exists(ring))
        a.shutdown()

        # A span that is out of range: the node says so and does not start
        for value in ['59', '604801', '2h']:
            with tempfile.TemporaryDirectory() as dir:
                done = subprocess.run([a.executable, os.path.join(dir, 'db'), '--health-span', value],
                                      stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
                self.assertNotEqual(done.returncode, 0, value)
                self.assertIn('health-span is %s: it is a number of seconds, 60 to 604800 (a week), or 0 for no health record. The node does not start' % value,
                              (done.stdout + done.stderr).decode())

if __name__ == '__main__':
    testutil.main()

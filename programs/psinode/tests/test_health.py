#!/usr/bin/python

# Database health (gofractally/psibase#2396): the recorder's setting, the
# ring file, a range and the stream of a running node. The format is
# doc/node-files/health-ring.md; the bytes themselves are checked against
# the example files by HealthTests.

import asyncio
import os
import struct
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
            self.assertEqual(reply.text,
                             '{"version":1,"recordSize":384,"capacity":604800,"segmentSize":33554432,'
                             '"compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":true}')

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

            # Off: the notice, and nothing more is written
            with a.put(health_path('recorder'), service='x-admin', json={'enabled': False}) as reply:
                reply.raise_for_status()
                self.assertEqual(reply.text, '{"enabled":false}')
            while True:
                message = await asyncio.wait_for(stream.recv(), 10)
                if message[0] != 1:
                    break
            self.assertEqual(message, b'\x04recorder off')
            with a.get(health_path('recorder'), service='x-admin') as reply:
                self.assertEqual(reply.text, '{"enabled":false}')
            off_at = int(time.time()) + 1
            with self.assertRaises(asyncio.TimeoutError):
                await asyncio.wait_for(stream.recv(), 2.5)
            self.assertEqual(records_between(a, off_at, off_at + 2), [])
        with open(ring, 'rb') as f:
            self.assertEqual(f.read(33)[32], 0)

        # One who connects while it is off: the history, then the notice
        async with websockets.unix_connect(a.socketpath, url, compression=None) as stream:
            backfill = await asyncio.wait_for(stream.recv(), 10)
            self.assertEqual(backfill[0], 2)
            self.assertGreaterEqual(struct.unpack_from('<I', backfill, 1)[0], len(found))
            self.assertEqual(await asyncio.wait_for(stream.recv(), 10), b'\x04recorder off')

        # The setting holds across a restart
        a.shutdown()
        a.start(database_cache_policy='disabled')
        with a.get(health_path('recorder'), service='x-admin') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, '{"enabled":false}')
        restarted = int(time.time())
        await asyncio.sleep(1.5)
        self.assertEqual(records_between(a, restarted, restarted + 2), [])

        # On again, without a restart: the first record after the start says
        # so, and that the recorder was off
        with a.put(health_path('recorder'), service='x-admin', json={'enabled': True}) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, '{"enabled":true}')
        again = await wait_records(a, restarted, 2)
        self.assertEqual(again[0].seq, 0)
        self.assertEqual(again[0].flags & (FIRST | WAS_OFF), FIRST | WAS_OFF)
        self.assertEqual(again[0].blocks_applied, 0)
        self.assertEqual(again[1].flags & (FIRST | WAS_OFF | CLOCK_BACK), 0)
        self.assertEqual(again[1].seq, 1)
        self.assertGreaterEqual(again[1].head_block, last.head_block)
        with open(ring, 'rb') as f:
            self.assertEqual(f.read(33)[32], 1)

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
        self.assertEqual(records_between(a, found[0].time, found[0].time + 1)[0].data, found[0].data)

if __name__ == '__main__':
    testutil.main()

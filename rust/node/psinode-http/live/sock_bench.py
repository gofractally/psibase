#!/usr/bin/env python3
"""WebSockets held, WebSocket messages and read requests per second of one
psibase node (the C++ `psinode` or the Rust `psinode-rs`) while it produces
blocks: the baseline of plan T32 and the measurement its later phases repeat.

    python3 rust/node/psinode-http/live/sock_bench.py --work /tmp/psinode-rs-threads-<name> \\
        --impl cpp|rust [--label L] [--service-threads N] \\
        [--do idle,active,get] [--idle-list 1000,2000,10000] ...

One run: a node as `../../psinode/live/tps_bench.py` starts it (single
producer, `-p prod`, a unix socket and a loopback port, a fresh dev chain
booted from the C++ build's packages), the echo service of the C++ test
packages (`WSEcho.psi`: `x-echo`, a node-local service; `/echo` upgrades, and
every message is given to `x-echo::recv` by `x-http::recv` and sent back with
`x-http::send`) installed through `x-admin` the way
`programs/psinode/tests/test_websocket.py` installs it, then, with
`psibase-sockload` over the node's unix socket:

  idle    for each N of --idle-list: N WebSockets opened and held for
          --hold seconds; the node's resident memory before, while they are
          held and after they are closed; whether blocks kept their interval;
  active  --active-sockets sockets, each sending --rate messages a second for
          --seconds: latency percentiles of the echo, blocks, node CPU;
  get     closed-loop requests at each of --connections-list connections:
          `GET /common/tapos/head` of `transact` and a GraphQL POST
          (`explorer`: the last block), requests per second and percentiles.

With --ui-events (the C++ node only: `psinode-rs` has no UI events yet) the
node keeps UI events and serves `x-events`'s `/subscribe`
(gofractally/psibase#2311), and:

  fanout  for each N of --fanout-list: N sockets subscribe to the node's own
          per-block event (`BlockEvent`, public, in the name of `transact`);
          for every block, when the first, the median, the 99th percentile
          and the last socket had its message, counted from the time the node
          logged the block as produced; the node's CPU over the window less
          its CPU when nothing is connected, per block;
  stalled the same with --stalled-sockets sockets that subscribe and never
          read: how many the node closed, and what its metrics say;
  mixture --fanout-list's first N sockets subscribed to the block event; a
          tenth of them signed in as one account and subscribed to
          `ui-emitter` (test package `UiEmitter.psi`), which is pushed one
          `priv` event a second with that account as its audience; and N/20
          connections each sending one GraphQL query a second.

Every number is printed with the machine's load average before it (this
machine is shared). One JSON document on stdout; a table on stderr.
Only the Python standard library; every child under a time limit.
"""

import argparse
import json
import os
import statistics
import subprocess
import sys
import time
import zipfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'psinode', 'live'))
import tps_bench  # noqa: E402
from tps_bench import limited  # noqa: E402

GRAPHQL = '{ blocks(last:1) { edges { node { header { blockNum time } } } } }'


def subscribe_request(services, token=None):
    """The packed `EventSocketRequest` (services/local/XEvents.hpp) that
    subscribes to every event of `services`, as test_ui_events.py builds it."""
    root = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', '..', '..')
    sys.path.insert(0, os.path.join(root, 'external', 'psio', 'python', 'src'))
    sys.path.insert(0, os.path.join(root, 'programs', 'psinode', 'tests'))
    from dataclasses import dataclass
    from typing import Optional
    import psio
    from psio import u8, u32, u64
    from name import account_to_number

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
    return psio.to_pssz(Request(token=token, subscribe=[Filter(account_to_number(s)) for s in services])).hex()


def rss_kb(pid):
    out = subprocess.run(['ps', '-o', 'rss=', '-p', str(pid)], capture_output=True, text=True).stdout.split()
    return int(out[0]) if out else None


def footprint_kb(pid):
    """The process's physical footprint (`footprint`: dirty and compressed
    memory; resident size misses what the system compressed, which on a
    busy machine is much of an idle node), and its dirty malloc memory."""
    try:
        out = subprocess.run(['footprint', str(pid)], capture_output=True, text=True, timeout=60).stdout
    except Exception:
        return None, None
    unit = {'B': 1 / 1024.0, 'KB': 1, 'MB': 1024, 'GB': 1024 * 1024}
    total, malloc = None, 0.0
    for line in out.splitlines():
        part = line.split()
        if 'Footprint:' in part:
            i = part.index('Footprint:')
            total = float(part[i + 1]) * unit.get(part[i + 2], 1)
        elif len(part) >= 8 and part[-1].startswith('MALLOC') or (len(part) >= 8 and 'MALLOC' in part[-2:]):
            try:
                malloc += float(part[0]) * unit.get(part[1], 1)
            except ValueError:
                pass
    return total, malloc


def threads_of(pid):
    out = subprocess.run(['ps', '-M', '-p', str(pid)], capture_output=True, text=True).stdout.splitlines()
    return max(0, len(out) - 1)


class SockBench(tps_bench.Bench):
    def install_echo(self, node):
        """`x-echo` from WSEcho.psi, as test_websocket.py does it."""
        package = os.path.join(self.build, 'test-packages', 'WSEcho.psi')
        with zipfile.ZipFile(package) as z:
            code = z.read('service/x-echo.wasm')
            info = json.loads(z.read('service/x-echo.json'))
        if info.get('server'):
            node.request('POST', '/register_server', service='x-http',
                         body=json.dumps({'service': 'x-echo', 'server': info['server']}).encode(),
                         content_type='application/json')
        flags = '&'.join('%s=1' % f for f in info.get('flags', []))
        node.request('PUT', '/services/x-echo' + ('?' + flags if flags else ''), service='x-admin', body=code,
                     content_type='application/wasm', timeout=120)

    def sockload(self, node, extra, seconds, on_connected=None, docs=None):
        """Runs psibase-sockload; returns its result line. `on_connected` is
        called with the "connected" line while the sockets are open."""
        where = ['--connect', '127.0.0.1:%d' % node.port] if self.args.tcp else ['--unix', node.socketpath]
        argv = [self.args.sockload] + where + ['--threads', str(self.args.client_threads)] + extra
        child = subprocess.Popen(limited(argv, int(seconds) + 240), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.children.append(child)
        result, limits = None, None
        for line in child.stdout:
            try:
                doc = json.loads(line)
            except ValueError:
                continue
            if doc.get('event') == 'limits':
                limits = doc
            elif doc.get('event') == 'connected' and on_connected:
                on_connected(doc)
            elif doc.get('event') == 'result':
                result = doc
            elif docs is not None and doc.get('event'):
                docs[doc['event']] = doc
        child.wait(timeout=60)
        if result is None:
            raise Exception('psibase-sockload: exit %s: %s' % (child.returncode, child.stderr.read()[-600:]))
        result['limits'] = limits
        return result

    def intervals(self, node, start, end):
        produced = node.produced()
        times = [t for (t, _) in produced]
        inside = [b - a for a, b in zip(times, times[1:]) if start < b <= end]
        if not inside:
            return None
        return {'blocks': len(inside), 'median': statistics.median(inside), 'max': max(inside), 'min': min(inside)}

    def windowed(self, node, fn):
        """fn() between two readings of the node's CPU and the block log."""
        load = os.getloadavg()
        cpu0, t0 = tps_bench.cpu_seconds(node.pid), time.time()
        result = fn()
        cpu1, t1 = tps_bench.cpu_seconds(node.pid), time.time()
        time.sleep(1.2)
        result['load_before'] = [round(x, 1) for x in load]
        result['node_cores'] = round(((cpu1[0] - cpu0[0]) + (cpu1[1] - cpu0[1])) / (t1 - t0), 3)
        result['block_interval'] = self.intervals(node, t0, t1)
        return result

    def idle(self, node, sockets):
        a = self.args
        before = rss_kb(node.pid)
        fp_before = footprint_kb(node.pid)
        seen = {}

        def connected(doc):
            time.sleep(min(3.0, a.hold / 2))
            seen['connected'] = doc
            seen['rss_held'] = rss_kb(node.pid)
            seen['fp_held'] = footprint_kb(node.pid)
            seen['threads'] = threads_of(node.pid)

        def run():
            return self.sockload(node, ['--mode', 'ws', '--sockets', str(sockets), '--ramp', str(a.ramp),
                                        '--rate', '0', '--seconds', str(a.hold)], a.hold + sockets / a.ramp, connected)
        result = self.windowed(node, run)
        time.sleep(3)
        after = rss_kb(node.pid)
        held = seen.get('rss_held')
        result.update({'rss_before_kb': before, 'rss_held_kb': held, 'rss_after_kb': after, 'node_threads': seen.get('threads'),
                       'kb_per_socket': round((held - before) / max(1, result['connected']), 2) if held and before else None})
        fp_held, fp_after = seen.get('fp_held') or (None, None), footprint_kb(node.pid)
        if fp_before[0] and fp_held[0]:
            n = max(1, result['connected'])
            result.update({'footprint_before_kb': fp_before[0], 'footprint_held_kb': fp_held[0], 'footprint_after_kb': fp_after[0],
                           'malloc_before_kb': fp_before[1], 'malloc_held_kb': fp_held[1], 'malloc_after_kb': fp_after[1],
                           'footprint_kb_per_socket': round((fp_held[0] - fp_before[0]) / n, 2),
                           'malloc_kb_per_socket': round((fp_held[1] - fp_before[1]) / n, 2)})
            self.note('%s idle %6d: footprint %.0f -> %.0f -> %.0f kB (%.2f kB/socket); malloc regions, dirty: %.0f -> %.0f -> %.0f kB (%.2f kB/socket)'
                      % (node.name, sockets, fp_before[0], fp_held[0], fp_after[0], result['footprint_kb_per_socket'],
                         fp_before[1], fp_held[1], fp_after[1], result['malloc_kb_per_socket']))
        self.note('%s idle %6d: connected %d failed %d closed %d in %.1f s; rss %s -> %s -> %s kB (%s kB/socket); blocks %s; load %s'
                  % (node.name, sockets, result['connected'], result['failed'], result['closed_by_node'], result['connect_s'],
                     before, held, after, result['kb_per_socket'], result['block_interval'], result['load_before']))
        return result

    def active(self, node):
        a = self.args

        def run():
            return self.sockload(node, ['--mode', 'ws', '--sockets', str(a.active_sockets), '--ramp', str(a.ramp),
                                        '--rate', str(a.rate), '--seconds', str(a.seconds), '--warmup', str(a.warmup)],
                                 a.seconds + a.warmup + a.active_sockets / a.ramp)
        result = self.windowed(node, run)
        lat = result['latency']
        self.note('%s active %d x %.1f/s: sent %.0f/s received %.0f/s unanswered %d; p50 %.1f ms p99 %.1f ms max %.1f ms; node %.2f cores; client %.2f cores; blocks %s; load %s'
                  % (node.name, a.active_sockets, a.rate, result['sent_per_s'], result['received_per_s'], result['unanswered'],
                     lat['p50_us'] / 1000, lat['p99_us'] / 1000, lat['max_us'] / 1000, result['node_cores'],
                     result['client_cores'], result['block_interval'], result['load_before']))
        return result

    def threads(self, node):
        """psinode-rs: every thread's counters (`/native/admin/rs/threads`)."""
        if node.kind != 'rust':
            return None
        return json.loads(node.request('GET', '/native/admin/rs/threads', service='x-admin'))

    @staticmethod
    def thread_delta(before, after):
        """What the service threads and the workers did between two readings."""
        if not before or not after or not after.get('server'):
            return None
        out = {'node_thread_requests': after['requests'] - before['requests'],
               'node_thread_locked_sections': after['lockedSections'] - before['lockedSections'],
               'node_thread_published_sections': after['publishedSections'] - before['publishedSections'],
               'node_thread_direct_writes': after['directWrites'] - before['directWrites'],
               'heads_published': after['headVersion'] - before['headVersion']}
        for kind in ('service', 'worker'):
            b = [t for t in before['server']['threads'] if t['kind'] == kind]
            x = [t for t in after['server']['threads'] if t['kind'] == kind]
            for key in ('requests', 'executed', 'execNs', 'toWorker', 'toNode', 'effects', 'restarts', 'timeouts',
                        'busy', 'overruns', 'cutOff', 'lockedSections', 'publishedSections', 'directWrites'):
                out['%s_%s' % (kind, key)] = sum(t[key] for t in x) - sum(t[key] for t in b)
            out['%s_max_away_us' % kind] = max([t['maxAwayNs'] for t in x] + [0]) / 1000.0
            out['%s_moduleMisses' % kind] = sum(t.get('moduleMisses', 0) for t in x) - sum(t.get('moduleMisses', 0) for t in b)
            # run times: counts per bucket, bucket i is [floor << (i-1), floor << i) microseconds
            if x and 'times' in x[0]:
                times = [sum(t['times'][i] for t in x) - sum(t['times'][i] for t in b) for i in range(len(x[0]['times']))]
                floor = x[0]['timesFloorUs']
                total = max(1, sum(times))
                out['%s_times' % kind] = {('<%d' % (floor << i)): times[i] for i in range(len(times)) if times[i]}
                over = lambda us: sum(times[i] for i in range(len(times)) if i and (floor << (i - 1)) >= us) / total
                out['%s_share_over_us' % kind] = {str(us): round(over(us), 4) for us in (992, 1984, 3968, 7936, 15872)}
            out['%s_requests_by_thread' % kind] = [t['requests'] - s['requests'] for t, s in zip(x, b)]
            out['%s_executed_by_thread' % kind] = [t['executed'] - s['executed'] for t, s in zip(x, b)]
        return out

    @staticmethod
    def lock_counts():
        """count_locks.c: {thread name: (locks, allocations)}, or None."""
        path = os.environ.get('COUNT_LOCKS_FILE')
        if not path or not os.path.exists(path):
            return None
        out = {}
        with open(path) as f:
            for line in f:
                part = line.split()
                if part and part[0] == 'thread' and len(part) == 6:
                    locks, allocs = out.get(part[1], (0, 0))
                    out[part[1]] = (locks + int(part[3]), allocs + int(part[5]))
        return out

    def gets(self, node, kind, connections, header=None):
        a = self.args
        extra = ['--mode', 'get', '--connections', str(connections), '--seconds', str(a.get_seconds), '--warmup', '2']
        if kind == 'get':
            extra += ['--service', 'transact', '--path', '/common/tapos/head']
        else:
            extra += ['--service', 'explorer', '--path', '/graphql', '--method', 'POST', '--body', GRAPHQL,
                      '--content-type', 'application/graphql']
        if header:
            extra += ['--header', header]
        before = self.threads(node)
        time.sleep(0.6 if self.lock_counts() else 0)
        locks_before = self.lock_counts()
        result = self.windowed(node, lambda: self.sockload(node, extra, a.get_seconds + 2))
        time.sleep(0.6 if locks_before else 0)
        locks_after = self.lock_counts()
        result['threads'] = self.thread_delta(before, self.threads(node))
        if locks_before and locks_after and result['threads']:
            # Per request the service threads executed: mutex acquisitions
            # and allocations of each kind of thread over the window (the
            # warm-up's requests are in both numbers).
            n = max(1, result['threads']['service_executed'])
            groups = {}
            for name, (locks, allocs) in locks_after.items():
                b = locks_before.get(name, (0, 0))
                group = name.rstrip('0123456789').rstrip('-') or name
                g = groups.setdefault(group, [0, 0])
                g[0] += locks - b[0]
                g[1] += allocs - b[1]
            result['locks'] = {g: {'locks': v[0], 'allocs': v[1], 'locks_per_request': round(v[0] / n, 3),
                                   'allocs_per_request': round(v[1] / n, 2)} for g, v in groups.items() if v[0] or v[1]}
            self.note('  per request executed (%d): %s' % (n, json.dumps(result['locks'])))
        if result['threads']:
            t = result['threads']
            self.note('  threads: service executed %s (by thread %s), to worker %d, to node %d, finished where they ran for what they changed %d, restarts %d, timeouts %d, busy %d; longest away %.0f us; worker executed %d; node thread: %d requests, %d locked sections, %d publications'
                      % (str(t['service_executed']) + ' run times ' + json.dumps(t.get('service_times')) + ' share over (us) ' + json.dumps(t.get('service_share_over_us')) + ' module misses ' + str(t['service_moduleMisses']),
                         t['service_executed_by_thread'], t['service_toWorker'], t['service_toNode'],
                         t['service_effects'], t['service_restarts'], t['service_timeouts'], t['service_busy'],
                         t['service_max_away_us'], t['worker_executed'], t['node_thread_requests'],
                         t['node_thread_locked_sections'], t['node_thread_published_sections']))
        lat = result['latency']
        self.note('%s %s c=%-3d: %7.0f/s p50 %.2f ms p99 %.2f ms; statuses %s; node %.2f cores; client %.2f cores; blocks %s; load %s'
                  % (node.name, kind, connections, result['per_s'], lat['p50_us'] / 1000, lat['p99_us'] / 1000,
                     result['statuses'], result['node_cores'], result['client_cores'], result['block_interval'],
                     result['load_before']))
        return result

    # ---- per-block messages (UI events) --------------------------------------

    def idle_cores(self, node, seconds=5):
        cpu0, t0 = tps_bench.cpu_seconds(node.pid), time.time()
        time.sleep(seconds)
        cpu1, t1 = tps_bench.cpu_seconds(node.pid), time.time()
        return ((cpu1[0] - cpu0[0]) + (cpu1[1] - cpu0[1])) / (t1 - t0)

    def metrics(self, node):
        try:
            text = node.request('GET', '/native/admin/metrics', service='x-admin').decode()
        except Exception as e:
            return {'error': str(e)[-200:]}
        return {line.split()[0]: line.split()[1] for line in text.splitlines()
                if line.startswith('psinode_events') and len(line.split()) == 2}

    def counts(self):
        """(time, allocations, mutex locks) from the node's call counter
        (--count-calls: count_calls.c), or None."""
        path = self.args.counts_file
        if not path or not os.path.exists(path):
            return None
        with open(path, 'rb') as f:
            f.seek(max(0, os.path.getsize(path) - 400))
            lines = f.read().decode().splitlines()
        t, allocs, _, locks, _ = lines[-1].split()
        return int(t) / 1e6, int(allocs), int(locks)

    def fanout(self, node, sockets, extra=(), label='fanout', during=None, services=('transact',)):
        a = self.args
        c0 = self.counts()
        idle = self.idle_cores(node)
        c1 = self.counts()
        seen = {}

        def connected(doc):
            seen['connected'] = doc
            time.sleep(1.5)
            seen['counts'] = self.counts()
            if during:
                seen['during'] = during()

        def run():
            argv = ['--mode', 'ws', '--sockets', str(sockets), '--ramp', str(a.ramp), '--rate', '0', '--service', 'x-events',
                    '--path', '/subscribe', '--hello-hex', subscribe_request(list(services)), '--fanout',
                    '--seconds', str(a.seconds), '--warmup', str(a.warmup)] + list(extra)
            docs = {}
            result = self.sockload(node, argv, a.seconds + a.warmup + sockets / a.ramp, connected, docs)
            result['fanout'] = docs.get('fanout')
            return result
        t0 = time.time()
        result = self.windowed(node, run)
        t1 = time.time()
        c3 = self.counts()
        fan = result.pop('fanout') or {'blocks': [], 'epoch_us': 0}
        produced = {n: t for (t, n) in node.produced()}
        readers = result['connected'] - fan.get('stalled', 0)
        rows = []
        for b in fan['blocks']:
            at = produced.get(b['block'])
            if at is None or b['sockets'] < readers:
                continue
            base = fan['epoch_us'] / 1e6
            rows.append({k: (base + b[k + '_us'] / 1e6 - at) * 1000 for k in ('first', 'p50', 'p99', 'last')})
        summary = {}
        for k in ('first', 'p50', 'p99', 'last'):
            values = sorted(r[k] for r in rows)
            if values:
                summary[k + '_ms'] = {'median': round(statistics.median(values), 2), 'max': round(values[-1], 2)}
        partial = [b for b in fan['blocks'] if b['sockets'] < readers and b['block'] in produced]
        blocks = (result['block_interval'] or {}).get('blocks', 0)
        # The window includes connecting; the CPU per block is over all of it.
        cpu_ms = (result['node_cores'] - idle) * (t1 - t0) * 1000 / max(1, blocks + 1)
        calls = None
        c2 = seen.get('counts')
        if c0 and c1 and c2 and c3 and c3[0] > c2[0] and c1[0] > c0[0]:
            # Per second while the sockets are subscribed, less per second
            # with nothing connected, per socket: per socket per block.
            def rate(x, y, i):
                return (y[i] - x[i]) / (y[0] - x[0])
            calls = {'allocations_per_socket_per_block': round((rate(c2, c3, 1) - rate(c0, c1, 1)) / max(1, readers), 2),
                     'mutex_locks_per_socket_per_block': round((rate(c2, c3, 2) - rate(c0, c1, 2)) / max(1, readers), 2),
                     'idle_allocations_per_s': round(rate(c0, c1, 1)), 'idle_mutex_locks_per_s': round(rate(c0, c1, 2)),
                     'allocations_per_s': round(rate(c2, c3, 1)), 'mutex_locks_per_s': round(rate(c2, c3, 2))}
            self.note('%s %s %d: %s' % (node.name, label, sockets, calls))
        result.update({'label': label, 'readers': readers, 'calls': calls, 'blocks_delivered_to_all': len(rows),
                       'blocks_delivered_to_some': len(partial), 'after_produced': summary, 'idle_cores': round(idle, 3),
                       'cpu_ms_per_block_over_idle': round(cpu_ms, 2),
                       'stalled': {k: fan.get(k) for k in ('stalled', 'stalled_closed', 'stalled_open')},
                       'hello2_messages': fan.get('hello2_messages'), 'metrics': self.metrics(node),
                       'during': seen.get('during')})
        self.note('%s %s %6d: connected %d closed %d; blocks to all %d, to some %d; after produced (median/max ms): first %s p50 %s p99 %s last %s; node %.2f cores (idle %.2f), %.1f ms CPU/block over idle; client %.2f cores; stalled %s; blocks %s; load %s'
                  % (node.name, label, sockets, result['connected'], result['closed_by_node'], len(rows), len(partial),
                     summary.get('first_ms'), summary.get('p50_ms'), summary.get('p99_ms'), summary.get('last_ms'),
                     result['node_cores'], idle, cpu_ms, result['client_cores'], result['stalled'],
                     result['block_interval'], result['load_before']))
        return result

    def mixture(self, node, sockets):
        """Block events to all; a tenth signed in as one account that is sent
        one event a second; N/20 connections with a GraphQL query a second."""
        a = self.args
        names, _, _ = self.accounts(node)
        wif = os.path.join(node.dir, 'key.wif')
        r = node.psibase(['install', '-a', node.url, '-s', node.block_key, '-y', '--package-source',
                          os.path.join(self.build, 'test-packages'), 'UiEmitter'], timeout=300)
        r = node.psibase(['login', '-a', node.url, '-s', wif, names[0]], timeout=60)
        token = r.stdout.strip().split()[-1]
        hello2 = subscribe_request(['transact', 'ui-emitter'], token=token)
        tenth = max(1, sockets // 10)
        stop = []

        def during():
            # While the sockets are open: the queries, and an event a second.
            queries = subprocess.Popen(limited(
                [a.sockload, '--unix', node.socketpath, '--threads', '2', '--mode', 'get', '--connections',
                 str(max(1, sockets // 20)), '--pace', '1', '--seconds', str(a.seconds), '--warmup', str(a.warmup),
                 '--service', 'explorer', '--path', '/graphql', '--method', 'POST', '--body', GRAPHQL,
                 '--content-type', 'application/graphql'], int(a.seconds + a.warmup) + 120),
                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
            self.children.append(queries)
            pushed = failed = 0
            end = time.time() + a.seconds + a.warmup
            while time.time() < end:
                t = time.time()
                try:
                    node.push([{'sender': names[0], 'service': 'ui-emitter', 'method': 'priv',
                                'data': {'bit': 0, 'audience': [names[0]], 'text': 'for one account'}}], sign=wif, name='priv')
                    pushed += 1
                except Exception as e:
                    failed += 1
                    stop.append(str(e)[-200:])
                time.sleep(max(0, 1.0 - (time.time() - t)))
            out, _ = queries.communicate(timeout=120)
            lines = [json.loads(line) for line in out.splitlines() if line.startswith('{')]
            return {'events_pushed': pushed, 'pushes_failed': failed, 'first_failure': stop[:1],
                    'queries': next((d for d in lines if d.get('event') == 'result'), None)}
        result = self.fanout(node, sockets, ['--hello2-hex', hello2, '--hello2-count', str(tenth)], 'mixture', during)
        d = result.get('during') or {}
        q = (d.get('queries') or {})
        self.note('%s mixture: %d sockets signed in got %s event messages (block events included); %s events pushed, %s failed; queries %s/s p50 %s us p99 %s us statuses %s'
                  % (node.name, tenth, result.get('hello2_messages'), d.get('events_pushed'), d.get('pushes_failed'),
                     q.get('per_s'), (q.get('latency') or {}).get('p50_us'), (q.get('latency') or {}).get('p99_us'), q.get('statuses')))
        return result

    def slow_readers(self, node, sockets):
        """A quarter of the subscribers stop reading while every subscriber
        is sent --flood-events public events of --flood-size bytes a second
        (`ui-emitter::many`): the node's resident memory every second, and
        when it closed the ones that do not read."""
        a = self.args
        if not os.path.exists(os.path.join(node.dir, 'key.wif')):
            self.accounts(node)
            node.psibase(['install', '-a', node.url, '-s', node.block_key, '-y', '--package-source',
                          os.path.join(self.build, 'test-packages'), 'UiEmitter'], timeout=300)
        wif = os.path.join(node.dir, 'key.wif')
        sender = 'tps' + 'aa'
        before = rss_kb(node.pid)

        def during():
            series, pushed, failed, first = [], 0, 0, None
            end = time.time() + a.seconds + a.warmup
            start = time.time()
            while time.time() < end:
                t = time.time()
                try:
                    node.push([{'sender': sender, 'service': 'ui-emitter', 'method': 'many',
                                'data': {'count': a.flood_events, 'size': a.flood_size}}], sign=wif, name='many')
                    pushed += 1
                except Exception as e:
                    failed += 1
                    first = first or str(e)[-200:]
                m = self.metrics(node)
                series.append({'t': round(time.time() - start, 1), 'rss_kb': rss_kb(node.pid),
                               'subscribers': m.get('psinode_events_subscribers'),
                               'metrics': {k: v for k, v in m.items() if any(x in k for x in ('shed', 'slow', 'full', 'ended', 'closed', 'dropped'))}})
                time.sleep(max(0, 1.0 - (time.time() - t)))
            return {'pushed': pushed, 'failed': failed, 'first_failure': first, 'series': series}
        stalled = sockets // 4
        result = self.fanout(node, sockets, ['--stalled', str(stalled)], 'slow-readers', during, services=('transact', 'ui-emitter'))
        d = result.get('during') or {}
        series = d.get('series') or []
        result['rss_before_kb'] = before
        peak = max([x['rss_kb'] or 0 for x in series] or [0])
        self.note('%s slow readers: %d of %d do not read, %d x %d bytes a second; pushes %s failed %s (%s); rss before %s, peak %s kB (+%.1f kB per stalled socket); subscribers over time %s; stalled at end %s; metrics %s'
                  % (node.name, stalled, sockets, a.flood_events, a.flood_size, d.get('pushed'), d.get('failed'), d.get('first_failure'),
                     before, peak, (peak - before) / max(1, stalled), [(x['t'], x['subscribers'], x['rss_kb']) for x in series],
                     result['stalled'], result['metrics']))
        return result

    def run(self):
        a = self.args
        tag = '%s-%s' % (a.impl, a.label) if a.label else a.impl
        block_key = os.path.join(self.work, '%s-block.wif' % tag)
        r = subprocess.run(limited([self.psibase, 'key', 'generate'], 30), capture_output=True, text=True, check=True)
        with open(os.open(block_key, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
            f.write(r.stdout.split()[0] + '\n')
        original = tps_bench.limited

        def with_events(argv, seconds=tps_bench.CHILD_LIMIT):
            # tps_bench starts both nodes with `--ui-events off` (the Rust
            # node has none); this run wants them, and room for the sockets.
            argv = list(argv)
            if '--ui-events' in argv:
                argv[argv.index('--ui-events') + 1] = 'on'
                argv += ['--max-websockets', '200000']
            return original(argv, seconds)
        if a.count_calls:
            # dyld drops DYLD_INSERT_LIBRARIES when a system binary (perl) is
            # executed, so the node is started directly; the alarm of this
            # script (its handler ends the children) is its time limit.
            a.counts_file = os.path.join(self.work, '%s.counts' % tag)
            os.environ['DYLD_INSERT_LIBRARIES'] = os.path.abspath(a.count_calls)
            os.environ['COUNT_CALLS_FILE'] = a.counts_file
            inner = with_events if a.ui_events else original
            tps_bench.limited = lambda argv, seconds=tps_bench.CHILD_LIMIT: (
                inner(argv, seconds)[4:] if os.path.basename(argv[0]).startswith('psinode') else original(argv, seconds))
        elif a.ui_events:
            tps_bench.limited = with_events
        try:
            node = tps_bench.Node(self, a.impl, tag, block_key=block_key)
        finally:
            tps_bench.limited = original
            os.environ.pop('DYLD_INSERT_LIBRARIES', None)
            os.environ.pop('COUNT_CALLS_FILE', None)
        node.block_key = block_key
        packages, boot_seconds = self.boot(node)
        self.install_echo(node)
        result = {'impl': a.impl, 'label': a.label, 'service_threads': a.service_threads, 'packages': packages,
                  'boot_seconds': boot_seconds, 'node_threads': threads_of(node.pid), 'rss_idle_kb': rss_kb(node.pid)}
        todo = a.do.split(',')
        if 'get' in todo:
            result['get'] = {}
            for kind in ('get', 'graphql'):
                result['get'][kind] = {c: self.gets(node, kind, c) for c in [int(x) for x in a.connections_list.split(',')]}
        if 'getload' in todo:
            # The same requests while the node takes transfers
            # (`tps_bench.py`'s load: --load-connections connections).
            names, token, pem = self.accounts(node)
            push = ['--mode', 'push', '--sign', pem, '--token-id', str(token), '--ring', '--signers', '4',
                    '--queue', '4096', '--expire-seconds', '60']
            for name in names:
                push += ['--from', name]
            conns = [int(x) for x in a.connections_list.split(',')]
            total = 6 + len(conns) * 2 * (a.get_seconds + 6) + 4
            argv = self.load_argv(node, push + ['-c', str(a.load_connections), '--duration', str(int(total))])
            with open(os.path.join(node.dir, 'load.err'), 'w') as err:
                load = subprocess.Popen(tps_bench.limited(argv, int(total) + 120), stdout=subprocess.PIPE, stderr=err,
                                        text=True, preexec_fn=tps_bench.raise_files)
            self.children.append(load)
            time.sleep(6)
            result['getload'] = {}
            for kind in ('get', 'graphql'):
                result['getload'][kind] = {c: self.gets(node, kind, c) for c in conns}
            out, _ = load.communicate(timeout=total + 200)
            try:
                doc = json.loads(out.strip().splitlines()[-1])
                result['getload']['transfers'] = doc
                self.note('%s transfers during the requests: %s' % (node.name, json.dumps(doc)[:400]))
            except Exception as e:
                self.note('load: %s' % e)
        if 'budget' in todo:
            # Short queries with a few long ones beside them: GETs on
            # --connections-list's first value of connections for the whole
            # time, and GraphQL queries on 4 connections without a hint,
            # with a generous one and with one they cannot meet. Run it
            # with an inline budget between the two kinds
            # (--rs-extra '--query-inline-budget 700').
            result['budget'] = {}
            conns = [int(x) for x in a.connections_list.split(',')][0]
            before = self.threads(node)
            total = 3 * (a.get_seconds + 5) + 4
            where = ['--connect', '127.0.0.1:%d' % node.port] if a.tcp else ['--unix', node.socketpath]
            argv = [a.sockload] + where + ['--threads', '2', '--mode', 'get', '--connections', str(conns),
                                           '--seconds', str(total), '--warmup', '2', '--service', 'transact',
                                           '--path', '/common/tapos/head']
            short = subprocess.Popen(tps_bench.limited(argv, int(total) + 120), stdout=subprocess.PIPE,
                                     stderr=subprocess.DEVNULL, text=True)
            self.children.append(short)
            time.sleep(3)
            for label, header in (('graphql-no-hint', None), ('graphql-hint-50ms', 'Psibase-Query-Budget: 50'),
                                  ('graphql-hint-0.3ms', 'Psibase-Query-Budget: 0.3')):
                result['budget'][label] = self.gets(node, 'graphql', 4, header)
            out, _ = short.communicate(timeout=total + 200)
            for line in out.splitlines():
                try:
                    doc = json.loads(line)
                except ValueError:
                    continue
                if doc.get('event') == 'result':
                    result['budget']['get'] = doc
                    self.note('%s short GETs beside them, c=%d: %.0f/s p50 %.2f ms p99 %.2f ms max %.2f ms; statuses %s'
                              % (node.name, conns, doc['per_s'], doc['latency']['p50_us'] / 1000,
                                 doc['latency']['p99_us'] / 1000, doc['latency'].get('max_us', 0) / 1000, doc['statuses']))
            result['budget']['threads'] = self.thread_delta(before, self.threads(node))
            self.note('%s whole budget run: %s' % (node.name, json.dumps(result['budget']['threads'])))
        if 'active' in todo:
            result['active'] = self.active(node)
        if 'idle' in todo:
            result['idle'] = {}
            for sockets in [int(x) for x in a.idle_list.split(',')]:
                if node.child.poll() is not None:
                    self.note('%s: the node exited with %s' % (node.name, node.child.returncode))
                    break
                try:
                    one = self.idle(node, sockets)
                except Exception as e:
                    self.note('%s idle %d: %s' % (node.name, sockets, str(e)[-300:]))
                    result['idle'][sockets] = {'error': str(e)[-300:]}
                    break
                result['idle'][sockets] = one
                if one['connected'] < sockets or one['closed_by_node']:
                    break
        if 'fanout' in todo:
            result['fanout'] = {}
            for sockets in [int(x) for x in a.fanout_list.split(',')]:
                if node.child.poll() is not None:
                    break
                try:
                    one = self.fanout(node, sockets)
                except Exception as e:
                    self.note('%s fanout %d: %s' % (node.name, sockets, str(e)[-300:]))
                    result['fanout'][sockets] = {'error': str(e)[-300:]}
                    break
                result['fanout'][sockets] = one
                if one['connected'] < sockets or one['closed_by_node']:
                    break
        if 'stalled' in todo:
            try:
                result['stalled'] = self.fanout(node, a.active_sockets, ['--stalled', str(a.stalled_sockets)], 'stalled')
            except Exception as e:
                self.note('stalled: %s' % str(e)[-300:])
        if 'mixture' in todo:
            try:
                result['mixture'] = self.mixture(node, a.active_sockets)
            except Exception as e:
                self.note('mixture: %s' % str(e)[-400:])
                result['mixture'] = {'error': str(e)[-400:]}
        if 'stats' in todo:
            # psinode-rs only: what its requests did to the node-local
            # databases (`/native/admin/rs/threads`), per request.
            def reading():
                return json.loads(node.request('GET', '/native/admin/rs/threads', service='x-admin'))
            result['stats'] = {}
            for kind in ('get', 'graphql'):
                before = reading()
                self.gets(node, kind, 1)
                after = reading()
                # (the two readings are requests themselves: one of them is in the difference)
                n = max(1, after['requests'] - before['requests'])
                per = {k: round((after[k] - before[k]) / n, 3) for k in after if k not in ('requests', 'headVersion', 'server')}
                per['requests'] = n
                per['heads_published'] = after['headVersion'] - before['headVersion']
                result['stats'][kind] = per
                self.note('%s per request (%s): %s' % (node.name, kind, per))
        if 'slow' in todo:
            try:
                result['slow'] = self.slow_readers(node, a.active_sockets)
            except Exception as e:
                self.note('slow readers: %s' % str(e)[-400:])
                result['slow'] = {'error': str(e)[-400:]}
        result['alive_at_end'] = node.child.poll() is None
        log = node.log()
        result['log_tail'] = log[-400:] if not result['alive_at_end'] else ''
        result['warnings'] = log.count('] [warning]')
        result['errors'] = log.count('] [error]') + log.count('] [critical]')
        result['stop_status'] = node.stop()
        result['notes'] = self.notes
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', default=os.environ.get('PSINODE_CPP_BUILD'),
                        help='the C++ build directory (default: $PSINODE_CPP_BUILD; there is no other default)')
    parser.add_argument('--psinode-rs', default='rust/node/target/release/psinode-rs')
    parser.add_argument('--sockload', default='rust/target/release/psibase-sockload')
    parser.add_argument('--load', default='rust/target/release/psibase-load')
    parser.add_argument('--replay', default='')
    parser.add_argument('--work', required=True)
    parser.add_argument('--cache', default='/tmp/psinode-rs-threads-cache')
    parser.add_argument('--service-threads', type=int, default=4)
    parser.add_argument('--impl', choices=['cpp', 'rust'], required=True)
    parser.add_argument('--label', default='')
    parser.add_argument('--do', default='get,active,idle')
    parser.add_argument('--client-threads', type=int, default=4)
    parser.add_argument('--idle-list', default='1000,2000,10000')
    parser.add_argument('--hold', type=float, default=8)
    parser.add_argument('--ramp', type=float, default=2000)
    parser.add_argument('--active-sockets', type=int, default=2000)
    parser.add_argument('--rate', type=float, default=1.0)
    parser.add_argument('--seconds', type=float, default=20)
    parser.add_argument('--warmup', type=float, default=3)
    parser.add_argument('--connections-list', default='1,4,16,64')
    parser.add_argument('--get-seconds', type=float, default=8)
    parser.add_argument('--ui-events', action='store_true')
    parser.add_argument('--count-calls', default='', help='count_calls.dylib: count the node\'s allocations and mutex locks')
    parser.add_argument('--fanout-list', default='1000,2000,10000')
    parser.add_argument('--stalled-sockets', type=int, default=20)
    parser.add_argument('--flood-events', type=int, default=50)
    parser.add_argument('--flood-size', type=int, default=1000)
    parser.add_argument('--accounts', type=int, default=2)
    parser.add_argument('--fuel', type=float, default=500000)
    parser.add_argument('--out', default='')
    parser.add_argument('--rs-extra', default='', help='more options for psinode-rs (the thread options)')
    parser.add_argument('--tcp', action='store_true', help='requests over the loopback port instead of the unix socket')
    parser.add_argument('--load-connections', type=int, default=16, help='getload: connections of the transfer load')
    args = parser.parse_args()
    if not args.build:
        parser.error('the C++ build directory is not named: pass --build <dir> or set PSINODE_CPP_BUILD (the CMake build directory: psinode, psitest, share/psibase/packages, rust/release/psibase)')
    args.sockload = os.path.abspath(args.sockload)
    args.counts_file = ''
    if args.rs_extra:
        os.environ['PSINODE_RS_EXTRA'] = args.rs_extra

    def alarmed(signum, frame):
        raise Exception('time limit')
    import signal
    signal.signal(signal.SIGALRM, alarmed)
    signal.signal(signal.SIGTERM, alarmed)
    bench = SockBench(args)
    try:
        result = bench.run()
    finally:
        bench.cleanup()
    text = json.dumps(result, indent=1)
    if args.out:
        with open(args.out, 'w') as f:
            f.write(text)
    print(text)


if __name__ == '__main__':
    main()

#!/usr/bin/env python3
"""Index requests on a live psinode-rs: a producer and a node that follows
it (psinode-native/INDEX-THREADS.md; gofractally/psibase#2405).

    [PSINODE_INDEX_LIVE_LIB=<idxlib.wasm>] PSINODE_INDEX_LIVE_WASM=<dir> cargo test -p psinode-native --test index_threads \\
        write_live_services -- --ignored
    python3 rust/node/psinode/live/index_requests_live.py --build <C++ build> \\
        --psinode-rs <psinode-rs> --wasm <dir> --work /tmp/psibase-index-<name>

No package of the chain makes an index request yet, so the services are the
test's own, written by the ignored test above and deployed with `psibase
deploy`:

  idxa (thread 3), idxb (thread 2)  store every event they are given
  idxfail (thread 3)                never ends: fails when its gas is gone
  idxtree (thread 1)                the root service: counts its events and the
                                    blocks it ended, and reports both as its
                                    root; flagged as a service that cannot fail
  idxslow (thread 2)                turns a loop for a long time, then stores
  idxlib (thread 3)                 only with PSINODE_INDEX_LIVE_LIB: built
                                    with the Rust service library
                                    (rust/test_indexer), not by the test
  idxemit                           every action asks all of the first four
                                    (and idxlib)
  idxemits                          every action asks idxslow
  idxemitr                          every action asks idxtree 8 times
  idxconf                           TEST ONLY: privileged; its action writes a
                                    native row (IndexConfigRow) that names idxtree as
                                    the root service (no package has an
                                    action for that yet)

No index service is privileged and none names a database: each makes the
call every service makes for its own tables (`db::open` of `service` under
its own account, then importHandles), and the node gives it the database
of its thread.

What it does and checks:

  1. boots the dev chain on a producer, starts a follower, deploys, and
     names the root service;
  2. --count transactions to idxemit: every one is applied; the producer
     logs a failed event for each (idxfail);
  3. one transaction to idxemitr is refused (8 > 7 events for the thread of
     the services that cannot fail);
  4. --slow transactions to idxemits at once: all are applied, and not all
     in one block when the producer put any off;
  5. /native/admin/perf has the member indexThreads with a record for each
     index service;
  6. the follower logs no error, and after both are stopped they are at
     the same head and their three `events` databases hold the same rows,
     among them a row of the table of failed events for each failed event;
  7. the root: the header of the head block, on both, has the root idxtree
     last reported (its count of events, which is --count, and its count of
     blocks ended), and the node counted an end-of-block call.

It prints one JSON object and exits 0 if every check held. Only the Python
standard library; the node and the chain are tps_bench.py's.
"""

import argparse
import json
import os
import re
import struct
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tps_bench  # noqa: E402

INDEX_SERVICES = ['idxa', 'idxb', 'idxfail', 'idxtree', 'idxslow']
EMITTERS = ['idxemit', 'idxemits', 'idxemitr', 'idxconf']
EVENTS_DBS = [17, 18, 19]
SCHEMA = ('{"service":"%s","types":{"package":{"name":"","version":"","attributes":[]},"interfaces":[],'
          '"worlds":[],"uses":[],"types":[]},"actions":{},"history":{},"merkle":{}}')


def read_dump(path):
    """{db: {key: value}} of a --dump-state file."""
    with open(path, 'rb') as f:
        data = f.read()
    at, dbs = 8, {}
    while at < len(data):
        db, key_len = struct.unpack_from('<II', data, at)
        key = data[at + 8:at + 8 + key_len]
        at += 8 + key_len
        (value_len,) = struct.unpack_from('<I', data, at)
        dbs.setdefault(db, {})[key] = data[at + 4:at + 4 + value_len]
        at += 4 + value_len
    return dbs


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the C++ build tree (share/psibase/packages, rust/release/psibase)')
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--wasm', required=True, help='the directory write_live_services wrote')
    parser.add_argument('--work', required=True, help='scratch directory (must not exist or be empty)')
    parser.add_argument('--cache')
    parser.add_argument('--count', type=int, default=40)
    parser.add_argument('--slow', type=int, default=6)
    parser.add_argument('--service-threads', type=int, default=4)
    args = parser.parse_args()
    args.load, args.replay = '/usr/bin/false', None
    args.cache = args.cache or os.path.join(args.work, 'cache')
    os.environ['PSINODE_INDEX_THREADS'] = 'threads'
    bench = tps_bench.Bench(args)
    report, ok = {'load_average_start': os.getloadavg()}, {}
    try:
        block_key = os.path.join(bench.work, 'block.wif')
        r = subprocess.run(tps_bench.limited([bench.psibase, 'key', 'generate'], 30),
                           capture_output=True, text=True, check=True)
        with open(os.open(block_key, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
            f.write(r.stdout.split()[0] + '\n')
        producer = tps_bench.Node(bench, 'rust', 'producer', block_key=block_key)
        producer.block_key = block_key
        bench.boot(producer)
        follower = tps_bench.Node(bench, 'rust', 'follower', producer=False, peers=[producer.socketpath])

        # ---- the services ---------------------------------------------------
        def given(name):
            with open(os.path.join(args.wasm, name)) as f:
                return f.read().strip()

        library = os.path.exists(os.path.join(args.wasm, 'idxlib.wasm'))
        index_services = INDEX_SERVICES + (['idxlib'] if library else [])
        report['library_service'] = library
        for name in index_services + EMITTERS:
            schema = os.path.join(bench.work, name + '-schema.json')
            with open(schema, 'w') as f:
                f.write(SCHEMA % name)
            for attempt in range(8):
                r = producer.psibase(['deploy', '-a', producer.url, '-s', block_key, '-c', '-i', name,
                                      os.path.join(args.wasm, name + '.wasm'), schema], timeout=120, check=False)
                if r.returncode == 0:
                    break
                time.sleep(2)
            else:
                raise Exception('deploy %s: %s' % (name, (r.stdout + r.stderr)[-800:]))
        # `setcode::setFlags` is setcode's own to call, and setcode has no
        # resources to pay for a transaction: the producer runs it as
        # setcode (`transact::runAs`; every account of the dev chain lets
        # anyone act for it).
        # Two flags only: idxtree is a service that cannot fail, and the
        # test's idxconf is privileged. No index service is privileged.
        actions = []
        for name in ['idxtree', 'idxconf']:
            actions.append({'sender': 'prod', 'service': 'transact', 'method': 'runAs',
                            'data': {'action': {'sender': 'setcode', 'service': 'setcode', 'method': 'setFlags',
                                                'rawData': given(name + '.setFlags')}, 'allowedActions': []}})
        producer.push(actions, name='flags')
        # TEST ONLY: idxconf writes the native row (IndexConfigRow) that names
        # idxtree as the root service. It holds from the next block.
        producer.push([{'sender': 'prod', 'service': 'idxconf', 'method': 'go', 'rawData': '00'}], name='root')
        time.sleep(2)
        bench.note('deployed')

        def push_many(service, count, tag):
            """`count` transactions of one action to `service`, at once.
            Returns how many the node said it applied."""
            children = []
            for i in range(count):
                path = os.path.join(producer.dir, '%s-%d.json' % (tag, i))
                with open(path, 'w') as f:
                    # (the action's data is not read: it makes each
                    # transaction another)
                    json.dump([{'sender': 'prod', 'service': service, 'method': 'go',
                                'rawData': '%08x%s' % (i, tag.encode().hex())}], f)
                argv = [bench.psibase, 'push', '-a', producer.url, '--proxy', 'unix:' + producer.socketpath, path]
                children.append(subprocess.Popen(tps_bench.limited(argv, 180), stdout=subprocess.PIPE,
                                                 stderr=subprocess.STDOUT, text=True))
                if len(children) % 8 == 0 and tag == 'std':
                    time.sleep(0.2)
            done, said = 0, []
            for child in children:
                out = child.communicate()[0]
                done += child.returncode == 0
                if child.returncode != 0:
                    said.append(out[-300:])
            return done, said

        # ---- 2: the ordinary load -------------------------------------------
        applied, said = push_many('idxemit', args.count, 'std')
        report['standard'] = {'pushed': args.count, 'applied': applied, 'refusals': said[:2]}
        ok['every standard transaction was applied'] = applied == args.count

        # ---- 3: the thread of the services that cannot fail -----------------
        applied, said = push_many('idxemitr', 1, 'cap')
        report['eight_cannot_fail'] = {'applied': applied, 'said': [text[-200:] for text in said]}
        ok['eight events that cannot fail in a transaction are refused'] = applied == 0

        # ---- 4: the slow service --------------------------------------------
        t = time.time()
        applied, said = push_many('idxemits', args.slow, 'slow')
        report['slow'] = {'pushed': args.slow, 'applied': applied, 'seconds': round(time.time() - t, 1),
                          'refusals': said[:2]}
        ok['every slow transaction was applied'] = applied == args.slow
        time.sleep(3)

        # ---- 5: what the node shows -----------------------------------------
        perf = json.loads(producer.request('GET', '/native/admin/perf', service='x-admin', timeout=20))
        index = perf.get('indexThreads')
        report['perf_indexThreads'] = index
        services = {s['service']: s for s in (index or {}).get('services', [])}
        ok['perf has a record of each index service'] = all(name in services for name in index_services)
        log = producer.log()
        blocks = {}
        for m in re.finditer(r'Block (\d+): index service (\S+): (\d+) events \((\d+) failed\)', log):
            blocks.setdefault(m.group(2), []).append((int(m.group(1)), int(m.group(3)), int(m.group(4))))
        report['blocks_with_idxslow'] = blocks.get('idxslow')
        report['postponed'] = (index or {}).get('postponed')
        failed_logged = sum(n for rows in blocks.values() for _, _, n in rows)
        report['failed_events_in_the_log'] = failed_logged
        ok['an event of idxfail failed for every standard transaction'] = (
            sum(n for _, _, n in blocks.get('idxfail', [])) == args.count)
        ok['no other service failed'] = all(n == 0 for name, rows in blocks.items() if name != 'idxfail'
                                            for _, _, n in rows)
        report['producer_errors'] = [line[-200:] for line in log.splitlines() if '[error]' in line][-3:]
        if report['postponed']:
            ok['what was put off is in a later block'] = len(blocks.get('idxslow', [])) > 1

        # ---- 6: the follower ------------------------------------------------
        # The producer is stopped first and the follower a little later:
        # the follower then has every block, and the two are compared at
        # the head each stored.
        flog = follower.log()
        report['follower_log'] = {'errors': len(re.findall(r'\[error\]', flog)),
                                  'last_errors': [line[-200:] for line in flog.splitlines() if '[error]' in line][-3:]}
        ok['the follower logged no error'] = report['follower_log']['errors'] == 0
        producer.stop()
        time.sleep(4)
        follower.stop()
        dumps, native = {}, int(given('native.db'))
        for node in (producer, follower):
            path = os.path.join(bench.work, node.name + '.dump')
            argv = [bench.psinode_rs, node.dir, '--dump-state', path, '--dump-dbs',
                    ','.join(map(str, EVENTS_DBS + [native]))]
            env = dict(os.environ, PSINODE_RS_PREFIX=bench.build)
            r = subprocess.run(tps_bench.limited(argv, 120), capture_output=True, text=True, env=env)
            if r.returncode != 0:
                raise Exception('dump of %s: %s' % (node.name, (r.stdout + r.stderr)[-600:]))
            dumps[node.name] = (r.stdout.strip(), read_dump(path))
        report['dumps'] = {name: said for name, (said, _) in dumps.items()}
        status = {name: rows.pop(native).get(bytes.fromhex(given('status.key')), b'')
                  for name, (_, rows) in dumps.items()}
        p, f = dumps['producer'][1], dumps['follower'][1]
        same_head = dumps['producer'][0].split(' file=')[0] == dumps['follower'][0].split(' file=')[0]
        ok['both stopped at the same head'] = same_head
        if same_head:
            ok['the events databases are the same on both'] = p == f
        failed_prefix = bytes.fromhex(given('failed.prefix'))
        failed_rows = {db: [(key, value) for key, value in rows.items() if key.startswith(failed_prefix)]
                       for db, rows in p.items()}
        report['rows'] = {db: len(rows) for db, rows in p.items()}
        report['failed_rows'] = {db: len(rows) for db, rows in failed_rows.items()}
        ok['a row of the table of failed events for every failed event'] = (
            sum(len(rows) for rows in failed_rows.values()) == failed_logged and failed_logged > 0)
        # A failed row begins with its block's number and time (after 4
        # bytes of its form). The time is the block's: the same for every
        # row of a block, and a whole second on this chain, which the
        # node's clock never is. (The hour after which a row is erased was
        # not waited for: the test of the rule is
        # a_failed_event_is_read_for_an_hour.)
        times = {}
        for rows in failed_rows.values():
            for _, value in rows:
                block, when = struct.unpack_from('<IQ', value, 4)
                times.setdefault(block, set()).add(when)
        report['failed_row_times'] = {block: sorted(when) for block, when in times.items()}
        ok['a failed row has the time of its block'] = bool(times) and all(
            len(when) == 1 and next(iter(when)) % 1000000 == 0 for when in times.values())
        # ---- 7: the root ----------------------------------------------------
        # idxtree's root is its count of events then its count of blocks
        # ended (4 bytes each, then zeros). The status row of the native
        # database has the header of the head block.
        events = p.get(17, {}).get(bytes.fromhex(given('idxtree.count')), b'')
        ended = p.get(17, {}).get(bytes.fromhex(given('idxtree.ends')), b'')
        root = events + ended + bytes(24)
        report['root'] = {'events': int.from_bytes(events, 'little'), 'blocks_ended': int.from_bytes(ended, 'little'),
                          'root': root.hex(), 'endBlocks': (index or {}).get('endBlocks')}
        ok['the root service was given every event that cannot fail'] = report['root']['events'] == args.count
        ok['the root service ended blocks'] = report['root']['blocks_ended'] > 0 and bool(report['root']['endBlocks'])
        for name in status:
            ok['the head of the %s has the root in its header' % name] = len(root) == 32 and root in status[name]
        if library:
            prefix = bytes.fromhex(given('idxlib.prefix'))
            rows = [key for key in p.get(19, {}) if key.startswith(prefix)]
            report['library_rows'] = len(rows)
            # (a row of its count, and a row for each event)
            ok['the service built with the library stored a row for every event'] = len(rows) == args.count + 1
        report['index_lines'] = [line[-230:] for line in log.splitlines() if 'index service idx' in line][-6:]
    finally:
        bench.cleanup()
    report['checks'] = ok
    report['load_average_end'] = os.getloadavg()
    print(json.dumps(report, indent=1))
    sys.exit(0 if ok and all(ok.values()) else 1)


if __name__ == '__main__':
    main()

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
  idxquery                          TEST ONLY: privileged, registered with
                                    the http service; it answers any HTTP request
                                    to its subdomain with four counts read
                                    from the three `events` databases (no
                                    packaged service serves a query from the
                                    index yet, and the real `db` service
                                    does not open 17 to 19)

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
  7. the root: the header of the head block, on every node, has the root
     idxtree last reported (its count of events and its count of blocks
     ended), and the node counted an end-of-block call;
  8. snapshots: the producer signs state checkpoints (`setSnapTime`); a
     third node that followed is stopped and `psinode-rs-create-snapshot`
     makes a file of its directory; `psinode-rs-load-snapshot` loads the
     file into an empty directory and a node (`joined`) starts there; an
     empty node (`sent`) whose only peer is `joined` is sent the snapshot
     over p2p. More transactions follow. Both nodes then have the
     producer's head (so they computed the same header roots, which
     depend on idxtree's rows in the snapshot) and the same rows in the
     three `events` databases. The file with one byte of an `events` row
     changed is refused by `psinode-rs-load-snapshot`, and so is a file
     that names another state delta of its head.
 12. the only producer started from a snapshot: every node is stopped,
     the file is loaded into an empty directory, the producer starts
     there with no peer and produces blocks.
  9. a query over HTTP: on every node that is left running (the follower,
     the node loaded from the file, the node that was sent the snapshot),
     at the last head, GET http://idxquery.<host>/ gives the four counts,
     and they are the rows a dump of the `events` databases has;
 10. tools: `psinode-rs-verify-store` reads every stopped node's store,
     the `events` databases too; and, if `psinode-replay` is beside the
     node, it executes the chain's blocks from a snapshot file made with
     `--blocks` and compares the signed checksum and every row of
     `service`, `native` and the three `events` databases.
 11. state deltas: `psinode-rs-delta-sync` fills an empty directory from
     the producer's deltas, running no service, and the three `events`
     databases have rows there before any block is run; a node
     (`bydeltas`) starts on it as the producer's peer. More transactions
     follow. It then has the producer's head (so every header it checked
     named the delta it made, and it computed the same header roots),
     the same rows in the three `events` databases, and answers the
     query the same.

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
import socket_paths  # noqa: E402
import tps_bench  # noqa: E402

INDEX_SERVICES = ['idxa', 'idxb', 'idxfail', 'idxtree', 'idxslow']
EMITTERS = ['idxemit', 'idxemits', 'idxemitr', 'idxconf', 'idxquery']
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
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--count', type=int, default=40)
    parser.add_argument('--slow', type=int, default=6)
    parser.add_argument('--more', type=int, default=10, help='transactions after the snapshot')
    parser.add_argument('--service-threads', type=int, default=4)
    args = parser.parse_args()
    args.load, args.replay = '/usr/bin/false', None
    cache_given = bool(args.cache)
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
        # (the node a snapshot file is made of)
        donor = tps_bench.Node(bench, 'rust', 'donor', producer=False, peers=[producer.socketpath])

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
        # idxtree is a service that cannot fail, and the test's idxconf
        # and idxquery are privileged. No index service is privileged.
        actions = []
        for name in ['idxtree', 'idxconf', 'idxquery']:
            actions.append({'sender': 'prod', 'service': 'transact', 'method': 'runAs',
                            'data': {'action': {'sender': 'setcode', 'service': 'setcode', 'method': 'setFlags',
                                                'rawData': given(name + '.setFlags')}, 'allowedActions': []}})
        producer.push(actions, name='flags')
        # idxquery answers the requests to its subdomain: asked by prod, it
        # registers itself with the service `http` (it has no resources
        # to send a transaction of its own).
        producer.push([{'sender': 'prod', 'service': 'idxquery', 'method': 'go', 'rawData': '00'}], name='server')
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

        def query(node):
            """The four counts idxquery reads from the index, over HTTP."""
            data = node.request('GET', '/counts', service='idxquery', timeout=30)
            return data.hex()

        report['query_on_the_producer'] = query(producer)
        ok['the producer answers a query from the index'] = (
            len(report['query_on_the_producer']) == 32
            and int.from_bytes(bytes.fromhex(report['query_on_the_producer'][:8]), 'little') == args.count)

        # ---- 8: snapshots ---------------------------------------------------
        tools = os.path.dirname(bench.psinode_rs)
        tool_env = dict(os.environ, PSINODE_RS_PREFIX=bench.build)

        def tool(name, argv, seconds=300):
            r = subprocess.run(tps_bench.limited([os.path.join(tools, name)] + argv, seconds),
                               capture_output=True, text=True, env=tool_env)
            return r.returncode, (r.stdout + r.stderr)[-600:]

        # The producers sign a state checkpoint every second from now on.
        # (as transact, through `runAs`, like the flags above)
        producer.push([{'sender': 'prod', 'service': 'transact', 'method': 'runAs',
                        'data': {'action': {'sender': 'transact', 'service': 'transact', 'method': 'setSnapTime',
                                            'rawData': given('setSnapTime')}, 'allowedActions': []}}], name='snap')
        time.sleep(6)
        donor.stop()
        snapshot = os.path.join(bench.work, 'chain.snapshot')
        code, text = tool('psinode-rs-create-snapshot', [donor.dir, snapshot])
        report['create_snapshot'] = {'exit': code, 'said': text[-300:]}
        # (the same with the block log, for psinode-replay)
        with_blocks = os.path.join(bench.work, 'blocks.snapshot')
        code_b, text_b = tool('psinode-rs-create-snapshot', ['--blocks', donor.dir, with_blocks])
        report['create_snapshot_with_blocks'] = {'exit': code_b, 'said': text_b[-300:]}
        ok['a snapshot file was made'] = code == 0 and os.path.exists(snapshot)
        with open(snapshot, 'rb') as f:
            file_bytes = f.read()
        # (the rows of the file: database, key, value, and where the value is)
        at, file_rows = 8, []
        while at < len(file_bytes):
            db, key_len = struct.unpack_from('<II', file_bytes, at)
            (value_len,) = struct.unpack_from('<I', file_bytes, at + 8 + key_len)
            file_rows.append((db, at + 12 + key_len, value_len))
            at += 12 + key_len + value_len
        report['snapshot_rows'] = {db: sum(1 for row in file_rows if row[0] == db) for db in sorted({row[0] for row in file_rows})}
        ok['the file has the rows of the three events databases'] = all(
            report['snapshot_rows'].get(db) for db in EVENTS_DBS)

        # A byte of the value of a row of `events1` changed: refused.
        changed = bytearray(file_bytes)
        _, value_at, value_len = next(row for row in file_rows if row[0] == 17 and row[2] > 0)
        changed[value_at + value_len - 1] ^= 1
        tampered = os.path.join(bench.work, 'tampered.snapshot')
        with open(tampered, 'wb') as f:
            f.write(changed)
        artifacts = ['--artifacts', os.path.join(bench.cache, 'rs-artifacts')]
        code, text = tool('psinode-rs-load-snapshot', artifacts + [os.path.join(bench.work, 'tampered'), tampered])
        report['tampered'] = {'exit': code, 'said': text[-200:]}
        ok['a file with a changed events row is refused'] = code != 0 and 'Snapshot checksum failed' in text

        # The file names the state delta of its head, in the checksum the
        # producers signed (doc/consensus/state-deltas.md, section 6a):
        # the last 40 bytes of the footer's checksum row. One byte of the
        # id changed, the rows as they were: the checksum is not the one
        # that was signed, and the file is refused.
        footer_at, footer_len = next((value_at, value_len) for db, value_at, value_len in file_rows
                                     if db == 0xffffffff and value_len in (107, 203))
        report['head_delta_in_the_file'] = file_bytes[footer_at + footer_len - 40:footer_at + footer_len].hex()
        ok['the file names the state delta of its head'] = footer_len in (107, 203)
        changed = bytearray(file_bytes)
        changed[footer_at + footer_len - 40] ^= 1
        other_delta = os.path.join(bench.work, 'other-delta.snapshot')
        with open(other_delta, 'wb') as f:
            f.write(changed)
        code, text = tool('psinode-rs-load-snapshot', artifacts + [os.path.join(bench.work, 'other-delta'), other_delta])
        report['other_delta'] = {'exit': code, 'said': text[-200:]}
        ok['a file that names another state delta of its head is refused'] = (
            code != 0 and 'Snapshot checksum failed' not in text)

        # The file loaded into an empty directory; a node starts there.
        joined_dir = os.path.join(bench.work, 'joined')
        code, text = tool('psinode-rs-load-snapshot', artifacts + [joined_dir, snapshot])
        report['load_snapshot'] = {'exit': code, 'said': text[-300:]}
        ok['the file was loaded'] = code == 0
        make = os.makedirs
        try:
            # (tps_bench.Node makes its directory: this one is there)
            tps_bench.os.makedirs = lambda path, *a, **k: make(path, exist_ok=True)
            joined = tps_bench.Node(bench, 'rust', 'joined', producer=False, peers=[producer.socketpath])
        finally:
            tps_bench.os.makedirs = make
        # An empty node whose only peer is the node loaded from the file,
        # which has no block before the snapshot: it is sent the snapshot.
        sent = tps_bench.Node(bench, 'rust', 'sent', producer=False, peers=[joined.socketpath])
        applied, said = push_many('idxemit', args.more, 'more')
        report['after_the_snapshot'] = {'pushed': args.more, 'applied': applied, 'refusals': said[:2]}
        ok['every transaction after the snapshot was applied'] = applied == args.more
        time.sleep(8)
        log = producer.log()
        report['sent_log'] = [line[-160:] for line in sent.log().splitlines() if 'napshot' in line][-4:]
        ok['the empty node was sent a snapshot'] = 'Verifying snapshot' in sent.log()
        for node in (joined, sent):
            errors = [line[-200:] for line in node.log().splitlines() if '[error]' in line]
            report[node.name + '_errors'] = errors[-3:]
            ok['%s logged no error' % node.name] = not errors

        # ---- 11: a node built from state deltas ------------------------------
        # `psinode-rs-delta-sync` fills an empty directory from the
        # producer's delta stream, running no service; a node then starts
        # there as the producer's peer and runs the blocks from there on
        # its own index threads. The `events` databases are in the deltas
        # (doc/consensus/state-deltas.md, section 14).
        deltas_dir = os.path.join(bench.work, 'bydeltas')
        make(deltas_dir)
        started = time.time()
        code, text = tool('psinode-rs-delta-sync', [deltas_dir, producer.socketpath], 900)
        report['delta_sync'] = {'exit': code, 'seconds': round(time.time() - started, 1), 'said': text[-400:]}
        ok['the deltas were applied to an empty directory'] = code == 0 and 'Head: block ' in text
        # (what the deltas alone gave, before any block is run there)
        path = os.path.join(bench.work, 'bydeltas-before.dump')
        r = subprocess.run(tps_bench.limited([bench.psinode_rs, deltas_dir, '--dump-state', path, '--dump-dbs',
                                              ','.join(map(str, EVENTS_DBS))], 120),
                           capture_output=True, text=True, env=tool_env)
        deltas_alone = read_dump(path) if r.returncode == 0 else {}
        report['rows_from_deltas_alone'] = {db: len(rows) for db, rows in deltas_alone.items()}
        ok['the deltas alone gave rows in the three events databases'] = all(deltas_alone.get(db) for db in EVENTS_DBS)
        try:
            tps_bench.os.makedirs = lambda path, *a, **k: make(path, exist_ok=True)
            bydeltas = tps_bench.Node(bench, 'rust', 'bydeltas', producer=False, peers=[producer.socketpath])
        finally:
            tps_bench.os.makedirs = make
        applied, said = push_many('idxemit', args.more, 'deltas')
        report['after_the_deltas'] = {'pushed': args.more, 'applied': applied, 'refusals': said[:2]}
        ok['every transaction after the join by deltas was applied'] = applied == args.more
        time.sleep(8)
        log = producer.log()
        errors = [line[-200:] for line in bydeltas.log().splitlines() if '[error]' in line]
        report['bydeltas_errors'] = errors[-3:]
        ok['bydeltas logged no error'] = not errors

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
        # ---- 9: a query over HTTP, at the last head -------------------------
        answers = {}
        for node in (follower, joined, sent, bydeltas):
            try:
                answers[node.name] = query(node)
            except Exception as e:  # noqa: BLE001
                answers[node.name] = 'failed: %s' % str(e)[-200:]
        report['query'] = answers
        follower.stop()
        joined.stop()
        sent.stop()
        bydeltas.stop()
        dumps, native = {}, int(given('native.db'))
        for node in (producer, follower, joined, sent, bydeltas):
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
        for name in ('joined', 'sent', 'bydeltas'):
            ok['%s stopped at the producer\'s head' % name] = (
                dumps[name][0].split(' file=')[0] == dumps['producer'][0].split(' file=')[0])
            ok['the events databases of %s are the producer\'s' % name] = dumps[name][1] == p
        failed_prefix = bytes.fromhex(given('failed.prefix'))
        failed_rows = {db: [(key, value) for key, value in rows.items() if key.startswith(failed_prefix)]
                       for db, rows in p.items()}
        report['rows'] = {db: len(rows) for db, rows in p.items()}
        report['failed_rows'] = {db: len(rows) for db, rows in failed_rows.items()}
        ok['a row of the table of failed events for every failed event'] = (
            sum(len(rows) for rows in failed_rows.values()) == failed_logged + 2 * args.more and failed_logged > 0)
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
        # (9, continued) what the query gave is what the databases hold
        counts = b''.join(p.get(db, {}).get(bytes.fromhex(given(name)), b'\xff\xff\xff\xff')
                          for db, name in ((17, 'idxtree.count'), (17, 'idxtree.ends'), (18, 'idxb.count'),
                                           (19, 'idxa.count')))
        report['counts_in_the_databases'] = counts.hex()
        for name, answer in answers.items():
            ok['the query on the %s gives the rows of the index' % name] = answer == counts.hex() and len(counts) == 16
        # ---- 10: tools ------------------------------------------------------
        report['verify_store'] = {}
        for node in (producer, follower, donor, joined, sent, bydeltas):
            code, text = tool('psinode-rs-verify-store', [node.dir], 600)
            report['verify_store'][node.name] = text.strip()[-160:]
            ok['verify-store reads the store of the %s' % node.name] = code == 0 and 'The store is whole' in text
        if os.path.exists(os.path.join(tools, 'psinode-replay')):
            code, text = tool('psinode-replay', ['--quiet', '--database', os.path.join(bench.work, 'replayed')]
                              + artifacts + [with_blocks], 900)
            report['replay'] = {'exit': code, 'said': text[-900:]}
            ok['psinode-replay executes the blocks and finds the same state'] = code_b == 0 and code == 0
        # ---- 7: the root ----------------------------------------------------
        # idxtree's root is its count of events then its count of blocks
        # ended (4 bytes each, then zeros). The status row of the native
        # database has the header of the head block.
        events = p.get(17, {}).get(bytes.fromhex(given('idxtree.count')), b'')
        ended = p.get(17, {}).get(bytes.fromhex(given('idxtree.ends')), b'')
        root = events + ended + bytes(24)
        report['root'] = {'events': int.from_bytes(events, 'little'), 'blocks_ended': int.from_bytes(ended, 'little'),
                          'root': root.hex(), 'endBlocks': (index or {}).get('endBlocks')}
        ok['the root service was given every event that cannot fail'] = report['root']['events'] == args.count + 2 * args.more
        ok['the root service ended blocks'] = report['root']['blocks_ended'] > 0 and bool(report['root']['endBlocks'])
        for name in status:
            ok['the head of the %s has the root in its header' % name] = len(root) == 32 and root in status[name]
        if library:
            prefix = bytes.fromhex(given('idxlib.prefix'))
            rows = [key for key in p.get(19, {}) if key.startswith(prefix)]
            report['library_rows'] = len(rows)
            # (a row of its count, and a row for each event)
            ok['the service built with the library stored a row for every event'] = len(rows) == args.count + 2 * args.more + 1
        report['index_lines'] = [line[-230:] for line in log.splitlines() if 'index service idx' in line][-6:]
        # ---- 12: the only producer, started from a snapshot -------------------
        # Every node is stopped. The file is loaded into an empty directory
        # and the producer (its name, its key) starts there, with no peer:
        # it has no block, no state before its head and no delta file. It
        # names the delta of the snapshot's head from the snapshot and the
        # chain goes on.
        producer.stop()
        reborn_dir = os.path.join(bench.work, 'reborn')
        code, text = tool('psinode-rs-load-snapshot', artifacts + [reborn_dir, snapshot])
        report['reborn_load'] = {'exit': code, 'said': text[-300:]}
        make, extra = os.makedirs, os.environ.get('PSINODE_RS_EXTRA')
        try:
            tps_bench.os.makedirs = lambda path, *a, **k: make(path, exist_ok=True)
            # (A producer that starts on a directory without its consensus
            # record signs nothing for a time, in case another node with
            # its key is running. The one that was is stopped.)
            os.environ['PSINODE_RS_EXTRA'] = ((extra or '') + ' --skip-consensus-record-wait').strip()
            reborn = tps_bench.Node(bench, 'rust', 'reborn', block_key=block_key)
        finally:
            tps_bench.os.makedirs = make
            if extra is None:
                del os.environ['PSINODE_RS_EXTRA']
            else:
                os.environ['PSINODE_RS_EXTRA'] = extra
        snapshot_head = int(report['reborn_load']['said'].split('Head: ')[1][:8], 16) if 'Head: ' in text else None
        deadline = time.time() + 60
        while time.time() < deadline and len(reborn.produced()) < 3:
            time.sleep(1)
        made = [n for _, n in reborn.produced()]
        report['reborn'] = {'snapshot_head': snapshot_head, 'produced': made[:4]}
        # (the first block it makes is the one after the snapshot's head)
        ok['a producer started from the snapshot produces blocks'] = (
            code == 0 and snapshot_head is not None and made[:3] == [snapshot_head + i for i in (1, 2, 3)])
        errors = [line[-200:] for line in reborn.log().splitlines() if '[error]' in line]
        report['reborn_errors'] = errors[-3:]
        ok['reborn logged no error'] = not errors
        reborn.stop()
        code, text = tool('psinode-rs-verify-store', [reborn.dir], 600)
        ok['verify-store reads the store of the reborn'] = code == 0 and 'The store is whole' in text
    finally:
        bench.cleanup()
    report['checks'] = ok
    report['load_average_end'] = os.getloadavg()
    print(json.dumps(report, indent=1))
    socket_paths.finish(args.work, bool(ok) and all(ok.values()), args.keep, [args.cache] if cache_given else [])
    sys.exit(0 if ok and all(ok.values()) else 1)


if __name__ == '__main__':
    main()

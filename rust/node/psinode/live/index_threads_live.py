#!/usr/bin/env python3
"""The history index built on index thread 0 against the one built on the
chain thread (psinode-native/INDEX-THREADS.md; gofractally/psibase#2405),
on a live psinode-rs under a load of signed token transfers.

    python3 rust/node/psinode/live/index_threads_live.py --build <C++ build> \\
        --psinode-rs <psinode-rs> --load <psibase-load> --work /tmp/psibase-index-<name>

For each way of indexing (`PSINODE_INDEX_THREADS` = off, inline, threads)
it starts a fresh single producer, boots the dev chain, makes the accounts
and the token of tps_bench.py, and runs psibase-load for --seconds. Then:

  * every transfer the client was told was applied is in the history index:
    the rows of `history.tokens.transferred` (the `events` service's /sql,
    which reads what x-index stored) grew by exactly that number, and the
    count does not change once the load is over;
  * the node logged no failure of the index;
  * what it reports for each: transfers per second in the window, the
    node's CPU, the block interval.

Exit 0 if every way indexed every transfer. The numbers are one run each on
a machine that may be busy: read the note about load.

With --boot-only there is no load (for a C++ build whose token service is
older than psibase-load): each way boots the chain and the rows of --tables
must be the same in all, and not all zero.

Only the Python standard library; the node, the chain and the load are
tps_bench.py's.
"""

import argparse
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import socket_paths  # noqa: E402
import tps_bench  # noqa: E402

QUERY = b'SELECT COUNT(*) AS n FROM "history.tokens.transferred"'


def transfers_indexed(node):
    """Rows of the tokens service's `transferred` history event."""
    try:
        rows = json.loads(node.request('POST', '/sql', service='events', body=QUERY,
                                       content_type='application/sql', timeout=30))
    except Exception as e:
        # No table before the first event of the kind
        if 'no such table' in str(e):
            return 0
        raise
    return int(rows[0]['n'])


def settled(node, limit=30):
    """The count once two reads a second apart agree."""
    last, deadline = None, time.time() + limit
    while time.time() < deadline:
        now = transfers_indexed(node)
        if now == last:
            return now
        last = now
        time.sleep(1)
    return last


def boot_only(args, mode, bench):
    """With services whose token service the load does not know: the history
    index after the boot alone. The rows of every table named in --tables."""
    block_key = os.path.join(bench.work, 'rust-%s-block.wif' % mode)
    r = tps_bench.subprocess.run(tps_bench.limited([bench.psibase, 'key', 'generate'], 30),
                                 capture_output=True, text=True, check=True)
    with open(os.open(block_key, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), 'w') as f:
        f.write(r.stdout.split()[0] + '\n')
    node = tps_bench.Node(bench, 'rust', 'rust-' + mode, block_key=block_key)
    node.block_key = block_key
    bench.boot(node)
    time.sleep(3)
    counts = {}
    for table in args.tables.split(','):
        query = ('SELECT COUNT(*) AS n FROM "%s"' % table).encode()
        try:
            rows = json.loads(node.request('POST', '/sql', service='events', body=query,
                                           content_type='application/sql', timeout=30))
            counts[table] = int(rows[0]['n'])
        except Exception as e:
            counts[table] = 0 if 'no such table' in str(e) else 'error: %s' % str(e)[-120:]
    log = node.log()
    report = {'mode': mode, 'said': [line for line in log.splitlines() if 'Index threads:' in line][-1:],
              'rows': counts, 'index_failures_logged': log.count('are not indexed')}
    node.stop()
    return report


def one(args, mode):
    os.environ['PSINODE_INDEX_THREADS'] = mode
    args.impl, args.label = 'rust', mode
    bench = tps_bench.Bench(args)
    try:
        if args.boot_only:
            return boot_only(args, mode, bench)
        node, push = bench.setup('rust-' + mode)
        before = settled(node)
        result = bench.measure(node, push, args.connections, 'rust-' + mode)
        after = settled(node)
        log = node.log()
        client = result['client']
        report = {
            'mode': mode,
            'said': [line for line in log.splitlines() if 'Index threads:' in line][-1:],
            'client_accepted': client['accepted'],
            'client_failed': client['failed'],
            'indexed_before': before,
            'indexed_after': after,
            'indexed': after - before,
            'accepted_per_second_in_window': client['replies_per_second_in_window'],
            'node_cores_used': result['node_cpu']['cores_used'],
            'block_interval_seconds': result.get('block_interval_seconds'),
            'load_average': result['load_start'],
            'index_failures_logged': log.count('are not indexed'),
        }
        report['ok'] = (report['indexed'] == report['client_accepted'] and report['client_accepted'] > 0
                        and report['index_failures_logged'] == 0)
        node.stop()
        return report
    finally:
        bench.cleanup()


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--build', required=True, help='the C++ build tree (share/psibase/packages, rust/release/psibase)')
    parser.add_argument('--psinode-rs', required=True)
    parser.add_argument('--load', required=True, help='psibase-load')
    parser.add_argument('--work', required=True, help='scratch directory (must not exist or be empty)')
    parser.add_argument('--keep', action='store_true', help='keep the node directories after a run that passed')
    parser.add_argument('--cache', help='compiled services, kept between runs (default: <work>/cache)')
    parser.add_argument('--modes', default='off,inline,threads')
    parser.add_argument('--seconds', type=int, default=20)
    parser.add_argument('--warmup', type=int, default=8)
    parser.add_argument('--connections', type=int, default=256)
    parser.add_argument('--accounts', type=int, default=16)
    parser.add_argument('--fuel', type=float, default=500000)
    parser.add_argument('--signers', type=int, default=4)
    parser.add_argument('--queue', type=int, default=4096)
    parser.add_argument('--expire-seconds', type=int, default=8,
                     help='seconds a transaction lives after the head block it was signed at: 1 to 8 (gofractally/psibase#2512)')
    parser.add_argument('--service-threads', type=int, default=4)
    parser.add_argument('--boot-only', action='store_true',
                        help='no load: compare the rows of --tables after the boot (for a build whose services are older than psibase-load)')
    parser.add_argument('--tables', default='history.nft.ownerChange,history.tokens.transferred')
    args = parser.parse_args()
    args.replay = None
    cache_given = bool(args.cache)
    args.cache = args.cache or os.path.join(args.work, 'cache')
    reports = []
    for mode in args.modes.split(','):
        reports.append(one(args, mode))
        print(json.dumps(reports[-1]), flush=True)
    if args.boot_only:
        numbers = [r for r in reports if any(isinstance(n, int) and n > 0 for n in r['rows'].values())]
        same = all(r['rows'] == reports[0]['rows'] and r['index_failures_logged'] == 0 for r in reports)
        print('the history index after the boot is %s in %s' % ('the same' if same else 'NOT the same', args.modes))
        socket_paths.finish(args.work, same and len(numbers) == len(reports), args.keep, [args.cache] if cache_given else [])
        sys.exit(0 if same and len(numbers) == len(reports) else 1)
    for r in reports:
        print('%-8s %s: %6d accepted, %6d indexed; %7.0f transfers/s in the window; node %.2f cores; load %.1f'
              % (r['mode'], 'ok  ' if r['ok'] else 'FAIL', r['client_accepted'], r['indexed'],
                 r['accepted_per_second_in_window'], r['node_cores_used'], r['load_average'][0]))
    socket_paths.finish(args.work, all(r['ok'] for r in reports), args.keep, [args.cache] if cache_given else [])
    sys.exit(0 if all(r['ok'] for r in reports) else 1)


if __name__ == '__main__':
    main()

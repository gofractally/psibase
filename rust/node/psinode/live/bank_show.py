#!/usr/bin/env python3
"""bank_show.py <file.jsonl>...: the `load` results of bank_bench.py (a sweep's file, or a work directory's
results.jsonl), one line each: what was offered, what the clients counted, what the blocks hold, the block
interval, the node's cores by thread, the reply times, the load average."""
import json,sys
for line in (l for f in sys.argv[1:] for l in open(f)):
    try: r=json.loads(line)
    except Exception: print(line[:200]); continue
    if r.get('command')!='load': continue
    w=r.get('window') or {}; c=r['client']; t=r.get('node_threads_cores',{})
    print('%-14s rate %5s conn %5s | sub %7d acc %7d incl %7d fail %6d | incl/s %6.0f blk med %5s max %5s int med %.3f max %.3f | cores %.2f main %.2f run %.2f idx %.2f http %.2f delta %.3f merge %.3f | p50 %5.0f p99 %6.0f late %.1f | load %s %s' % (
      r['label'], r['rate'], r['connections'], c['submitted'], c['accepted'], r['included'], c['failed'], w.get('per_second',0),
      w.get('per_block',{}).get('median'), w.get('per_block',{}).get('max'), (w.get('block_interval_seconds') or {}).get('median',0), (w.get('block_interval_seconds') or {}).get('max',0),
      r['node_cpu']['cores_used'], t.get('main',0), t.get('run-0',0)+t.get('run-1',0), t.get('index-0',0), sum(v for k,v in t.items() if k.startswith('http') or k=='psinode-rs-http'), t.get('state-delta',0), t.get('state-delta-merge',0),
      c['latency_ms']['p50'], c['latency_ms']['p99'], c['late_seconds_per_connection'], r['load_start'][0], json.dumps(c['failures'])[:150]))

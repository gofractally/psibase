#!/usr/bin/env python3
"""Runs bft_fuzz or joint_bft_fuzz without AFL.

Built without AFL the fuzzers read one input from stdin: the bytes that
choose every step of the simulated network (fuzz.hpp, bufrng). This feeds
them inputs made from consecutive seeds, one process per input, for a given
time, and keeps every input the fuzzer did not survive (an assertion, an
uncaught exception, a signal, a timeout), so that it can be run again:

    <fuzzer> --log-filter 'Severity >= debug' < findings/<name>

Run it in a directory that holds MockTransact.wasm, VerifyK1.wasm and
VerifyR1.wasm (the build directory):

    python3 libraries/net/test/fuzz_seed_loop.py native/libraries/net/test/bft_fuzz \\
        --seconds 1200 --jobs 4 --findings /tmp/bft_fuzz-findings

The inputs are reproducible: input N of a run is random.Random(N) of the
length the script chose for N. It exits 1 if there was a finding.
"""
import argparse
import os
import random
import subprocess
import sys
import threading
import time

LENGTHS = [64, 256, 1024, 4096, 16384, 65536]


def make_input(seed):
    rng = random.Random(seed)
    return rng.randbytes(LENGTHS[seed % len(LENGTHS)])


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('fuzzer')
    parser.add_argument('--seconds', type=float, default=1200)
    parser.add_argument('--jobs', type=int, default=4)
    parser.add_argument('--first-seed', type=int, default=0)
    parser.add_argument('--timeout', type=float, default=120, help='seconds one input may take')
    parser.add_argument('--findings', default='fuzz-findings')
    parser.add_argument('--max-findings', type=int, default=20, help='stop after this many')
    args = parser.parse_args()

    os.makedirs(args.findings, exist_ok=True)
    deadline = time.time() + args.seconds
    lock = threading.Lock()
    state = {'next': args.first_seed, 'runs': 0, 'bytes': 0, 'findings': []}

    def worker():
        while time.time() < deadline:
            with lock:
                if len(state['findings']) >= args.max_findings:
                    return
                seed = state['next']
                state['next'] += 1
            data = make_input(seed)
            what = None
            try:
                r = subprocess.run([args.fuzzer], input=data, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                                   timeout=args.timeout)
                if r.returncode != 0:
                    what = 'exit %d: %s' % (r.returncode, r.stderr.decode(errors='replace').strip()[-300:])
            except subprocess.TimeoutExpired:
                what = 'timeout after %g s' % args.timeout
            with lock:
                state['runs'] += 1
                state['bytes'] += len(data)
                if what is not None:
                    name = os.path.join(args.findings, 'seed-%d' % seed)
                    with open(name, 'wb') as f:
                        f.write(data)
                    state['findings'].append((seed, what))
                    print('FINDING seed %d (%d bytes, saved as %s): %s' % (seed, len(data), name, what), flush=True)

    threads = [threading.Thread(target=worker) for _ in range(args.jobs)]
    started = time.time()
    for t in threads:
        t.start()
    while any(t.is_alive() for t in threads):
        time.sleep(30)
        with lock:
            print('%6.0f s: %d inputs, %d bytes, %d findings' %
                  (time.time() - started, state['runs'], state['bytes'], len(state['findings'])), flush=True)
    for t in threads:
        t.join()
    print('done: %d inputs (seeds %d to %d), %d bytes, %d findings in %.0f s' %
          (state['runs'], args.first_seed, state['next'] - 1, state['bytes'], len(state['findings']),
           time.time() - started))
    return 1 if state['findings'] else 0


if __name__ == '__main__':
    sys.exit(main())

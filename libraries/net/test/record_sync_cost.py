#!/usr/bin/env python3
"""What one write of the consensus record costs on this machine.

A producer makes its record durable before it signs (ConsensusRecord.hpp,
ConsensusRecordStore::write): the whole record goes to a temporary file,
which is synced, renamed over the old file, and the directory is synced.
This does exactly that, 1,000 times, in the directory given (use the file
system the node's directory is on), and prints the median and the 99th
percentile. No dependencies.

    python3 libraries/net/test/record_sync_cost.py DIRECTORY [--size BYTES] [--count N] [--full]

--size: the size of the record; the default, 600 bytes, is a BFT producer
  of four with the prepares of its best prepared block (64-byte signatures).
  A set of 21 producers is about 1,500 bytes.
--full: where the platform has F_FULLFSYNC (macOS), measure it as well.
  There fsync does not wait for the drive, F_FULLFSYNC does, and it is what
  the nodes use. On Linux fsync is the durable one and the only mode.

A BFT producer writes the record twice for each block (before its prepare
and before its commit) and once for each view change; a CFT producer once
for each election.
"""
import argparse
import fcntl
import os
import sys
import time


def write_record(directory, data, full):
    def sync(fd):
        if full:
            fcntl.fcntl(fd, fcntl.F_FULLFSYNC)
        else:
            os.fsync(fd)
    tmp = os.path.join(directory, 'consensus-record.tmp')
    final = os.path.join(directory, 'consensus-record')
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    try:
        os.write(fd, data)
        sync(fd)
    finally:
        os.close(fd)
    os.rename(tmp, final)
    fd = os.open(directory, os.O_RDONLY)
    try:
        sync(fd)
    finally:
        os.close(fd)


def measure(directory, size, count, full):
    data = os.urandom(size)
    # (not part of the measurement: the first write creates the file)
    write_record(directory, data, full)
    times = []
    for i in range(count):
        data = data[1:] + data[:1]
        start = time.perf_counter()
        write_record(directory, data, full)
        times.append(time.perf_counter() - start)
    times.sort()
    return (times[len(times) // 2] * 1000, times[min(len(times) - 1, len(times) * 99 // 100)] * 1000, times[-1] * 1000)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('directory')
    parser.add_argument('--size', type=int, default=600)
    parser.add_argument('--count', type=int, default=1000)
    parser.add_argument('--full', action='store_true')
    args = parser.parse_args()
    os.makedirs(args.directory, exist_ok=True)
    modes = [('fsync', False)]
    if args.full:
        if hasattr(fcntl, 'F_FULLFSYNC'):
            modes.append(('F_FULLFSYNC', True))
        else:
            print('F_FULLFSYNC: not on this platform (fsync is what the nodes use here)')
    print('%d writes of %d bytes in %s (%s)' % (args.count, args.size, os.path.abspath(args.directory), sys.platform))
    for (name, full) in modes:
        (median, p99, worst) = measure(args.directory, args.size, args.count, full)
        print('%-12s median %8.3f ms   p99 %8.3f ms   max %8.3f ms   two writes per block: %8.3f ms median, %8.3f ms p99'
              % (name, median, p99, worst, 2 * median, 2 * p99))
    for name in ('consensus-record', 'consensus-record.tmp'):
        try:
            os.remove(os.path.join(args.directory, name))
        except FileNotFoundError:
            pass


if __name__ == '__main__':
    main()

#!/usr/bin/env python3
"""What one update of the consensus record costs on this machine.

A producer updates its record before it signs (ConsensusRecord.hpp,
ConsensusRecordStore::update): the record is written into one of the two
slots of a small memory-mapped file, with its checksum last. By default
that is all. Where the database syncs (psinode's database-sync flush or
full) the slot is also forced to the disk before the producer may send:
msync and fsync, and for `full` F_FULLFSYNC where the platform has it
(macOS, where fsync does not wait for the drive).

This does exactly that, 1,000 times for each mode, in the directory given
(use the file system the node's directory is on), and prints the median
and the 99th percentile. No dependencies.

    python3 libraries/net/test/record_sync_cost.py DIRECTORY [--size BYTES] [--count N]

--size: the size of the record; the default, 600 bytes, is a BFT producer
  of four with the prepares of its best prepared block (64-byte signatures).
  A set of 21 producers is about 1,500 bytes.

A BFT producer updates the record twice for each block (before its prepare
and before its commit) and once for each view change; a CFT producer once
for each election.
"""
import argparse
import fcntl
import hashlib
import mmap
import os
import struct
import sys
import time

HEADER = 65536
SLOT = 65536
SIZE = HEADER + 2 * SLOT


def measure(directory, size, count, mode):
    path = os.path.join(directory, 'consensus-record.cost')
    fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_TRUNC, 0o600)
    try:
        os.ftruncate(fd, SIZE)
        m = mmap.mmap(fd, SIZE, mmap.MAP_SHARED, mmap.PROT_READ | mmap.PROT_WRITE)
        payload = os.urandom(size)
        times = []
        for i in range(count + 1):
            payload = payload[1:] + payload[:1]
            start = time.perf_counter()
            # the slot that does not hold the state: the payload, the size,
            # the sequence number, and the checksum last
            slot = HEADER + (i % 2) * SLOT
            head = struct.pack('<QI', i + 1, size)
            m[slot + 44:slot + 44 + size] = payload
            m[slot + 40:slot + 44] = head[8:]
            m[slot + 32:slot + 40] = head[:8]
            m[slot:slot + 32] = hashlib.sha256(head + payload).digest()
            if mode != 'none':
                m.flush(slot, SLOT)  # msync(MS_SYNC)
                if mode == 'full' and hasattr(fcntl, 'F_FULLFSYNC'):
                    fcntl.fcntl(fd, fcntl.F_FULLFSYNC)
                else:
                    os.fsync(fd)
            # (the first update is not counted: it touches the pages)
            if i:
                times.append(time.perf_counter() - start)
        m.close()
    finally:
        os.close(fd)
        os.remove(path)
    times.sort()
    return (times[len(times) // 2] * 1000, times[min(len(times) - 1, len(times) * 99 // 100)] * 1000, times[-1] * 1000)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('directory')
    parser.add_argument('--size', type=int, default=600)
    parser.add_argument('--count', type=int, default=1000)
    args = parser.parse_args()
    os.makedirs(args.directory, exist_ok=True)
    modes = [('none', 'database-sync none (the default): no sync'),
             ('flush', 'database-sync flush: msync, fsync')]
    if hasattr(fcntl, 'F_FULLFSYNC'):
        modes.append(('full', 'database-sync full: msync, F_FULLFSYNC'))
    else:
        print('database-sync full is the same as flush here: this platform has no F_FULLFSYNC, its fsync waits for the drive')
    print('%d updates of %d bytes in %s (%s; in Python: the nodes themselves take less for the copy and the checksum)'
          % (args.count, args.size, os.path.abspath(args.directory), sys.platform))
    for (mode, text) in modes:
        (median, p99, worst) = measure(args.directory, args.size, args.count, mode)
        print('%-42s median %9.4f ms   p99 %9.4f ms   max %9.4f ms   two per block: %9.4f ms median, %9.4f ms p99'
              % (text, median, p99, worst, 2 * median, 2 * p99))


if __name__ == '__main__':
    main()

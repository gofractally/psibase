#!/usr/bin/env python3
"""Uploader for the node's file store (x-ipfs): one file, 1 MiB parts.

    upload.py <node url> <file>     upload it; the last line is its id
    upload.py --id <input>          its id only; nothing is sent anywhere

The id is the one the IPFS profile unixfs-v1-2025 gives the same bytes
(`ipfs add --cid-version=1 --raw-leaves --chunker=size-1048576
--max-file-links=1024`): a file of one part is a raw block; a larger one is
a tree of nodes of at most 1024 links, as the IPFS tools build it (packages/user/Ipfs/FORMAT.md). The nodes are sent first,
from the bottom up, then the parts in order.

An <input> is a file, or one of the test inputs of
packages/user/Ipfs/vectors, which are made here and not read:
`pattern:<size>` (byte i is the top byte of i * 2654435761 mod 2^32) or
`zeros:<size>`.
"""
import base64
import hashlib
import os
import sys
import time
import urllib.error
import urllib.request

PART = 1 << 20
LINKS = 1024


def varint(n):
    out = b''
    while n >= 0x80:
        out += bytes([n & 0x7f | 0x80])
        n >>= 7
    return out + bytes([n])


def cid_bytes(codec, digest):
    return bytes([1, codec, 0x12, 0x20]) + digest


def cid_text(cid):
    return 'b' + base64.b32encode(cid).decode().lower().rstrip('=')


class Pattern:
    """Parts of the pattern, made a part at a time without a loop over its
    bytes: the 2^20 values j * K mod 2^32 are kept as one big number, 64
    bits each, so that adding a part's offset to all of them is one
    addition."""
    K = 2654435761

    def __init__(self):
        value, lanes = 0, bytearray(8 * PART)
        for j in range(PART):
            lanes[8 * j:8 * j + 4] = value.to_bytes(4, 'little')
            value = (value + self.K) & 0xffffffff
        self.base = int.from_bytes(lanes, 'little')
        self.ones = int.from_bytes(b'\x01\0\0\0\0\0\0\0' * PART, 'little')
        self.mask = self.ones * 0xffffffff

    def part(self, index, length):
        offset = (index * PART * self.K) & 0xffffffff
        lanes = ((self.base + self.ones * offset) & self.mask).to_bytes(8 * PART, 'little')
        return lanes[3::8][:length]


class Input:
    """The parts of an input, by index."""
    pattern = None
    # The digests of the parts of made inputs, which repeat: zeros in
    # every part, the pattern every 4096 parts.
    known = {}

    def __init__(self, name):
        kind, _, size = name.partition(':')
        self.made = kind if kind in ('pattern', 'zeros') and size.isdigit() else None
        if self.made:
            self.size = int(size)
            if kind == 'pattern' and Input.pattern is None:
                Input.pattern = Pattern()
        else:
            self.file = open(name, 'rb')
            self.size = os.fstat(self.file.fileno()).st_size
        self.parts = max(1, -(-self.size // PART))

    def length(self, index):
        return min(PART, self.size - index * PART)

    def part(self, index):
        n = self.length(index)
        if self.made == 'zeros':
            return bytes(n)
        if self.made == 'pattern':
            return self.pattern.part(index, n)
        self.file.seek(index * PART)
        return self.file.read(n)

    def digest(self, index):
        n = self.length(index)
        key = (self.made, index % 4096 if self.made == 'pattern' else 0, n) if self.made else None
        if key is not None and key in self.known:
            return self.known[key]
        digest = hashlib.sha256(self.part(index)).digest()
        if key is not None:
            self.known[key] = digest
        return digest


def file_node(links):
    """The node over `links` [(cid, bytes of the file, bytes of all blocks)]
    as the IPFS tools write it."""
    out = b''
    for cid, _, tsize in links:
        link = b'\x0a' + varint(len(cid)) + cid + b'\x12\x00' + b'\x18' + varint(tsize)
        out += b'\x12' + varint(len(link)) + link
    data = b'\x08\x02' + b'\x18' + varint(sum(size for _, size, _ in links))
    data += b''.join(b'\x20' + varint(size) for _, size, _ in links)
    return out + b'\x0a' + varint(len(data)) + data


def tree(source):
    """(the file's id, its nodes [(id, bytes)], children before parents)."""
    level = [(cid_bytes(0x55, source.digest(i)), source.length(i), source.length(i)) for i in range(source.parts)]
    if len(level) == 1:
        return level[0][0], []
    nodes = []
    while True:
        above = []
        for at in range(0, len(level), LINKS):
            group = level[at:at + LINKS]
            node = file_node(group)
            cid = cid_bytes(0x70, hashlib.sha256(node).digest())
            nodes.append((cid, node))
            above.append((cid, sum(g[1] for g in group), len(node) + sum(g[2] for g in group)))
        if len(above) == 1:
            return above[0][0], nodes
        level = above


def request(host, method, target, data=None):
    r = urllib.request.Request(host + target, data=data, method=method)
    r.add_header('Host', 'x-ipfs.psibase.localhost:8099')
    try:
        with urllib.request.urlopen(r) as f:
            return f.status, f.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()


def upload(host, source):
    t0 = time.time()
    root, nodes = tree(source)
    name = cid_text(root)
    if not nodes:
        print(request(host, 'PUT', f'/block/{name}', source.part(0)))
        return name
    for cid, node in nodes:
        status, body = request(host, 'PUT', f'/block/{cid_text(cid)}', node)
        if status not in (200, 201):
            print('node', cid_text(cid), status, body)
            sys.exit(1)
    status, body = request(host, 'GET', f'/file/{name}')
    if body != b'complete':
        for i in range(int(body), source.parts):
            status, body = request(host, 'PUT', f'/file/{name}/{i}', source.part(i))
            if status not in (200, 201):
                print('part', i, status, body)
                sys.exit(1)
    print('uploaded', source.size, 'bytes in', round(time.time() - t0, 2), 's ->', body)
    return name


if __name__ == '__main__':
    if len(sys.argv) == 3 and sys.argv[1] == '--id':
        print(cid_text(tree(Input(sys.argv[2]))[0]))
    elif len(sys.argv) == 3:
        print(upload(sys.argv[1], Input(sys.argv[2])))
    else:
        sys.exit(__doc__)

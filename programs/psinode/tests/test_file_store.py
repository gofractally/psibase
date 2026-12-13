#!/usr/bin/python

import base64
import glob
import hashlib
import os
import unittest

import testutil
from predicates import *
from services import XAdmin


def raw_cid(data):
    '''The id of one raw block: CIDv1, codec raw, sha2-256'''
    cid = bytes([1, 0x55, 0x12, 0x20]) + hashlib.sha256(data).digest()
    return 'b' + base64.b32encode(cid).decode().lower().rstrip('=')


class TestFileStore(unittest.TestCase):
    @testutil.psinode_test
    def test_a_block_is_stored_and_sent_from_its_file(self, cluster):
        '''A node keeps the files of its node-local services beside its
        database (<db>/files/<service>/files/<two characters>/<name>) and
        sends a reply that names one from the file itself.'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        packages = os.path.join(os.path.dirname(testutil.test_packages()), 'share', 'psibase', 'packages')
        XAdmin(a).install(os.path.join(packages, 'XIpfs.psi'))

        # Larger than one piece of a reply (64 KiB), and not all one byte
        data = bytes((i * 131 + (i >> 8)) & 0xff for i in range(300000))
        name = raw_cid(data)

        with a.get('/block/' + name, service='x-ipfs') as reply:
            self.assertEqual(reply.status_code, 404)

        with a.put('/block/' + name, service='x-ipfs', data=data) as reply:
            self.assertIn(reply.status_code, (200, 201), reply.text)

        # It is one file, under the service's name, with the block's bytes
        files = glob.glob(os.path.join(a.dir, '**', 'files', 'x-ipfs', 'files', '*', '*'), recursive=True)
        self.assertEqual(len(files), 1, files)
        with open(files[0], 'rb') as f:
            self.assertEqual(f.read(), data)
        self.assertEqual(glob.glob(os.path.join(a.dir, '**', 'files', 'x-ipfs', 'pending', '*', '*'), recursive=True), [])

        # and the node sends it, whole and to the byte
        with a.get('/block/' + name, service='x-ipfs') as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertEqual(reply.headers['Content-Length'], str(len(data)))
            self.assertEqual(reply.headers['Content-Type'], 'application/vnd.ipld.raw')
            self.assertEqual(reply.content, data)
        with a.head('/block/' + name, service='x-ipfs') as reply:
            self.assertEqual(reply.status_code, 200)

        # The connection serves the next request
        with a.get('/block/' + name, service='x-ipfs') as reply:
            self.assertEqual(reply.content, data)


if __name__ == '__main__':
    testutil.main()

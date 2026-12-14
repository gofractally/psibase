#!/usr/bin/python

import os
import unittest

import testutil
from services import XAdmin


def package():
    return os.path.join(testutil.test_packages(), 'XSendFiles.psi')


def content(seed, size):
    return bytes((i * 131 + (i >> 8) + seed) & 0xff for i in range(size))


class TestSendFiles(unittest.TestCase):
    def send(self, node, stretches, method='GET', kind=None, again=None):
        headers = {'X-Stretches': stretches}
        if again is not None:
            headers['X-Again'] = again
        if kind is not None:
            headers['X-Type'] = kind
        return node.request(method, '/send', service='x-sendfile', headers=headers)

    def send_long(self, node, stretches):
        '''A list too long for a request's head'''
        return node.post('/send', service='x-sendfile', data=stretches.encode(),
                         headers={'Content-Type': 'text/plain'})

    @testutil.psinode_test
    def test_a_reply_is_stretches_of_files_in_order(self, cluster):
        '''A node-local service's reply names stretches of its files; the
        node sends them in order as one body with one length. Every stretch
        is checked before a byte is sent, and a header that is not exactly
        a list of stretches is refused, never cut down.'''
        (a,) = cluster.complete(*testutil.generate_names(1))
        XAdmin(a).install(package())

        # Three files: one larger than a piece of a reply (64 KiB), one
        # small, one empty
        files = {'big': content(1, 300000), 'small': content(2, 1000), 'empty': b''}
        for name, data in files.items():
            with a.put('/file/' + name, service='x-sendfile', data=data) as reply:
                self.assertEqual(reply.status_code, 200, name)

        def expect(stretches):
            return b''.join(files[name][offset:offset + length] for name, offset, length in stretches)

        def text(stretches):
            return ','.join('%s;%d;%d' % s for s in stretches)

        # One stretch is a list of one: a whole file, a part of one
        for stretches in ([('big', 0, 300000)], [('big', 65530, 70000)], [('small', 999, 1)]):
            with self.send(a, text(stretches), kind='video/mp4') as reply:
                self.assertEqual(reply.status_code, 200, stretches)
                self.assertEqual(reply.headers['Content-Length'], str(len(expect(stretches))))
                self.assertEqual(reply.headers['Content-Type'], 'video/mp4')
                self.assertEqual(reply.content, expect(stretches), stretches)
                # The reply's other headers pass; the send-file header does not
                self.assertEqual(reply.headers['X-Kept'], 'yes')
                self.assertEqual(reply.headers['Cache-Control'], 'no-store')
                self.assertNotIn('X-Psibase-Send-File', reply.headers)

        # Many: across files, a file twice, out of order, stretches of no
        # bytes (of an empty file, of a file's end, in the middle)
        many = [('small', 0, 10), ('big', 299990, 10), ('empty', 0, 0), ('big', 0, 150000),
                ('small', 1000, 0), ('small', 500, 500), ('big', 150000, 150000), ('small', 0, 10)]
        with self.send(a, text(many)) as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertEqual(reply.headers['Content-Length'], str(len(expect(many))))
            self.assertEqual(reply.content, expect(many))
        # HEAD: the head, the length, no body
        with self.send(a, text(many), method='HEAD') as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertEqual(reply.headers['Content-Length'], str(len(expect(many))))
            self.assertEqual(reply.content, b'')
        # Nothing but stretches of no bytes: a body of none
        with self.send(a, text([('empty', 0, 0), ('small', 3, 0)])) as reply:
            self.assertEqual((reply.status_code, reply.headers['Content-Length'], reply.content), (200, '0', b''))

        # The most there may be, 1,024, to the byte; one more is refused
        most = [('big' if i % 3 else 'small', (i * 37) % 900, 1 + i % 97) for i in range(1024)]
        with self.send_long(a, text(most)) as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertEqual(reply.headers['Content-Length'], str(len(expect(most))))
            self.assertEqual(reply.content, expect(most))
        with self.send_long(a, text(most + [('small', 0, 1)])) as reply:
            self.assertEqual(reply.status_code, 500, reply.text)
            self.assertNotIn('X-Psibase-Send-File', reply.headers)

        # Checked before the first byte: a file that is not there (first,
        # last, among others), a stretch past its file's end, by one byte
        for stretches in ([('nosuch', 0, 1)], [('small', 0, 10), ('nosuch', 0, 0)],
                          [('big', 0, 300000), ('small', 0, 1000), ('nosuch', 0, 1)]):
            with self.send(a, text(stretches)) as reply:
                self.assertEqual(reply.status_code, 404, stretches)
                self.assertEqual(reply.text, 'The file is not on this node')
        for stretches in ([('small', 0, 1001)], [('small', 1001, 0)], [('empty', 0, 1)],
                          [('big', 0, 300000), ('small', 999, 2)],
                          [('small', 1, 9223372036854775807)],
                          [('small', 9223372036854775807, 9223372036854775807)]):
            with self.send(a, text(stretches)) as reply:
                self.assertEqual(reply.status_code, 500, stretches)
                self.assertEqual(reply.text, 'The file is shorter than expected')

        # A header that is not a list of stretches is refused: empty, an
        # empty item, fields missing or too many, numbers that are none, a
        # name with a control character, a name of none
        for bad in ('', ',', 'small;0;1,', ',small;0;1', 'small;0;1,,small;0;1', 'small', 'small;0',
                    'small;0;1;2', 'small;;1', 'small;0;', 'small;-1;1', 'small;0;1x', 'small;0x0;1',
                    'small;0; 1', 'small;0;99999999999999999999', ';0;1', 'sm\tall;0;1',
                    'small;0;1 ,small;0;1'):
            with self.send(a, bad) as reply:
                self.assertEqual(reply.status_code, 500, repr(bad))
                self.assertNotIn('X-Psibase-Send-File', reply.headers)
                self.assertNotIn(files['small'][:8], reply.content)

        # The header twice is two lists: refused, whichever is which, and
        # neither reaches the client
        for first, second in (('small;0;10', 'small;10;10'), ('small;0;10', 'small;0;10'),
                              ('small;0;10', ''), ('small;0;10', 'nosuch;0;1'), ('x', 'small;0;10')):
            with self.send(a, first, again=second) as reply:
                self.assertEqual(reply.status_code, 500, (first, second))
                self.assertNotIn('X-Psibase-Send-File', reply.headers)
                self.assertNotIn(files['small'][:8], reply.content)

        # A name is a name in the calling service's own files and nothing
        # else: a path, another service's directory, a name the store could
        # not have made are files that are not there. The node's check
        # (FileStore::located), not the HTTP service's, which passes a name
        # on as it is.
        for name in ('../small', '../../x-admin/files/sm/small', '/etc/passwd', 'sm/small',
                     './small', '..', '.', 'small/', 'sm\\small', 'Small', 'small.', 'x' * 129):
            for stretches in (name + ';0;0', name + ';0;1', 'small;0;10,' + name + ';0;1'):
                with self.send(a, stretches) as reply:
                    self.assertEqual(reply.status_code, 404, stretches)
                    self.assertEqual(reply.text, 'The file is not on this node')

        # After all the refusals the node still answers, to the byte
        with self.send(a, text(many)) as reply:
            self.assertEqual(reply.content, expect(many))


if __name__ == '__main__':
    testutil.main()

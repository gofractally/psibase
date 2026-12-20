#!/usr/bin/python

# One execution takes at most 1,024 sequence numbers (gofractally/psibase#2655),
# shown with a real transaction on a running node: signed, pushed over HTTP
# and applied through Transact.
#
# The service is made here, one module for each count: its action calls
# getSequence that many times and nothing else. 1,024 calls are applied,
# 1,025 fail that transaction alone and say why, and the transactions after
# it are applied as before. Two transactions in one block take 1,024 each.

from predicates import *
from psibase import Transaction, Action
from psinode import TransactionError
import testutil
import threading
import unittest

SHARE = 1024
PAST = 'getSequence: this transaction has no more sequence numbers'

def sleb(n):
    out = bytearray()
    while True:
        byte = n & 0x7f
        n >>= 7
        if (n == 0 and not byte & 0x40) or (n == -1 and byte & 0x40):
            out.append(byte)
            return bytes(out)
        out.append(byte | 0x80)

def section(number, body):
    assert len(body) < 128
    return bytes([number, len(body)]) + body

def name(text):
    return bytes([len(text)]) + text.encode()

def looping(times):
    '''A service in the forms of doc/consensus/host-api.json (start:
    (i64) -> (), called: (i64, i64, i64, i32, i32) -> ()) whose every
    action calls getSequence `times` times.'''
    called = (bytes.fromhex('01017f')                    # one local, an i32: the calls left
              + b'\x41' + sleb(times) + b'\x21\x05'      # left = times
              + bytes.fromhex('0340'                     # loop
                              '10001a'                   #   drop(getSequence())
                              '200541016b2205'           #   left = left - 1
                              '0d00'                     #   again while left != 0
                              '0b0b'))
    start = bytes.fromhex('000b')
    return (bytes.fromhex('0061736d01000000')
            + section(1, bytes.fromhex('03' '6000017e' '60017e00' '60057e7e7e7f7f00'))
            + section(2, b'\x01' + name('env') + name('getSequence') + b'\x00\x00')
            + section(3, bytes.fromhex('020102'))
            + section(5, bytes.fromhex('010001'))
            + section(7, b'\x03' + name('start') + b'\x00\x01' + name('called') + b'\x00\x02' + name('memory') + b'\x02\x00')
            + section(10, b'\x02' + bytes([len(start)]) + start + bytes([len(called)]) + called))

class TestSequenceShare(unittest.TestCase):
    def install(self, node, account, times):
        node.push_action(account, 'setcode', 'setCode',
                         {'service': account, 'vmType': 0, 'vmVersion': 0, 'code': looping(times).hex().upper()})

    def run_once(self, node, account):
        # (a new block, so that the same action is a new transaction)
        node.wait(new_block())
        return node.push_action(account, account, 'run', b'')

    @testutil.psinode_test
    def test_a_transaction_takes_no_more_than_its_share(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())

        # The whole share: applied
        self.install(a, 'alice', SHARE)
        self.run_once(a, 'alice')

        # One call more: that transaction fails and says why
        self.install(a, 'bob', SHARE + 1)
        with self.assertRaises(TransactionError) as failed:
            self.run_once(a, 'bob')
        self.assertIn(PAST, failed.exception.trace['error'])

        # The transactions after it have shares of their own
        self.run_once(a, 'alice')
        with self.assertRaises(TransactionError) as failed:
            self.run_once(a, 'bob')
        self.assertIn(PAST, failed.exception.trace['error'])
        self.run_once(a, 'alice')

        # The share is the service's own: one call fewer and bob's is applied
        self.install(a, 'bob', SHARE)
        self.run_once(a, 'bob')

        # Two in ONE block: each has the whole share, whatever the other
        # took. (Pushed together until a block holds both; a block a
        # second, so the first tries nearly always do.)
        for attempt in range(10):
            a.wait(new_block())
            replies = self.together(a, 'alice', 'bob')
            for reply in replies:
                self.assertEqual(reply['outcome'], 'ok', reply.get('error'))
            if replies[0]['block'] == replies[1]['block']:
                break
        else:
            self.fail('no block held both transactions in 10 tries')

    def together(self, node, *accounts):
        packed = [node.pack_signed_transaction(
            Transaction(node.get_tapos(), actions=[Action(account, account, 'run', b'')], claims=[]), [])
                  for account in accounts]
        replies = [None] * len(packed)
        def push(i):
            with node.post('/push_transaction?wait_for=block', service='transact',
                           headers={'Content-Type': 'application/octet-stream'}, data=packed[i]) as result:
                replies[i] = result.json()
        threads = [threading.Thread(target=push, args=(i,)) for i in range(len(packed))]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        return replies

if __name__ == '__main__':
    testutil.main()

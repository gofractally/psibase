#!/usr/bin/python

# A query sent on receipt of the reply that says a transaction is in a block
# reads that block (gofractally/psibase#2419,
# packages/system/Transact/PUSH-LEVELS.md, N1): the service answers
# `wait_for=block` from onBlock of the block, while the block is not the
# head yet, and the node holds that answer until it is. So the caller needs
# no `after`, no Psibase-At-Least-Block and no second try.
#
# On the node that produces the block, and on a node that is sent it.

from predicates import *
from psibase import Transaction, Action
from psinode import push_reply_trace
import testutil
import random
import threading
import time
import unittest

NUM = 'Psibase-Block'
ID = 'Psibase-Block-Id'
ROUNDS = 20

class TestBlockReply(unittest.TestCase):
    @testutil.psinode_test
    def test_a_query_on_receipt_reads_the_block(self, cluster):
        (a, b) = cluster.line(testutil.generate_names(1)[0], None)
        a.boot(packages=['Minimal', 'Explorer'])
        a.wait(new_block())
        b.wait(new_block())
        for (which, node) in [('producer', a), ('follower', b)]:
            # The query is on a connection of its own: it is not the
            # connection's order that puts it after the reply
            asker = node.new_api()
            self.exists(asker, 'root')
            waited = []
            for i in range(ROUNDS):
                # anywhere in the block interval
                time.sleep(random.uniform(0, 1))
                name = 'inblock%s%s' % (which[0], chr(ord('a') + i))
                packed = node.pack_signed_transaction(Transaction(node.get_tapos(timeout=30), actions=[
                    Action('root', 'accounts', 'newAccount', {'name': name, 'authService': 'auth-any', 'mode': 2})],
                    claims=[]), [])
                if node is a:
                    answer = self.push_then_ask(node, asker, name, packed)
                else:
                    # A node that does not produce hands a transaction to
                    # nobody: the producer is given the same bytes, and is
                    # not waited for. b answers its own caller when the
                    # block that has the transaction arrives and is its head.
                    answers = []
                    pusher = threading.Thread(target=lambda: answers.append(self.push_then_ask(node, asker, name, packed)))
                    pusher.start()
                    time.sleep(0.05)
                    with a.post('/push_transaction?wait_for=none', service='transact',
                                headers={'Content-Type': 'application/octet-stream'}, data=packed) as accepted:
                        accepted.raise_for_status()
                        self.assertEqual((accepted.json()['level'], accepted.json()['outcome']), ('none', 'ok'))
                    pusher.join(60)
                    self.assertFalse(pusher.is_alive())
                    self.assertEqual(len(answers), 1)
                    answer = answers[0]
                if isinstance(answer, Exception):
                    raise answer
                (body, stamp, found, read_at, elapsed) = answer
                waited.append(elapsed)
                self.assertEqual((body['level'], body['outcome']), ('block', 'ok'), body)
                block = body['block']
                # The account is there for the query, which was read at the
                # block the reply names or a later one
                self.assertTrue(found, '%s, %s: the reply says block %d, a query sent on receipt was read at block %d and has no such account'
                                % (which, name, block['number'], read_at))
                self.assertGreaterEqual(read_at, block['number'])
                # The reply was sent when its block was published, and is
                # stamped with it
                self.assertEqual(stamp, (block['number'], block['id']))
                # which is the block the chain has at that number
                header = self.header_after(node, block['number'])
                self.assertEqual(header['previous'].lower(), block['id'])
            print('%s: %d pushes answered at the level block, each read by a query sent on receipt; the reply came after %.2f to %.2f s'
                  % (which, ROUNDS, min(waited), max(waited)))

    def push_then_ask(self, node, asker, name, packed):
        '''Pushes at the level block and, on receipt of the reply, asks for
        the account the transaction makes. (the reply's body, its stamp,
        whether the account was there, the block the query was read at, how
        long the push took), or what was raised.'''
        try:
            begin = time.monotonic()
            with node.post('/push_transaction?wait_for=block', service='transact',
                           headers={'Content-Type': 'application/octet-stream'}, data=packed, timeout=45) as reply:
                # At once: nothing is read or waited for first
                (found, read_at) = self.exists(asker, name)
                elapsed = time.monotonic() - begin
                push_reply_trace(reply)
                return (reply.json(), (int(reply.headers[NUM]), reply.headers[ID]), found, read_at, elapsed)
        except Exception as e:
            return e

    def exists(self, api, name):
        '''(whether the account exists, the block the answer was read at)'''
        with api.post('/graphql', service='accounts',
                      json={'query': 'query { getAccount(accountName: "%s") { accountNum } }' % name}) as reply:
            reply.raise_for_status()
            return (reply.json()['data']['getAccount'] is not None, int(reply.headers[NUM]))

    def header_after(self, node, num):
        '''The header of the block after block num'''
        node.wait(lambda n: n.get_block_header()['blockNum'] > num)
        header = node.get_block_header(num + 1)
        self.assertEqual(header['blockNum'], num + 1)
        return header

if __name__ == '__main__':
    testutil.main()

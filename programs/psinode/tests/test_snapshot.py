#!/usr/bin/python

from psinode import Cluster, verifier_for_key_type
import testutil
import predicates
import unittest
import os

class TestSnapshot(unittest.TestCase):
    @testutil.psinode_test
    def test_snapshot(self, cluster):
        prods = cluster.complete(*testutil.generate_names(4))
        (a, b, c, d) = prods
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        # Multisig transactions (and signed transactions in general) are not implemented in python
        a.push_action('root', 'accounts', 'setAuthServ', {'authService': 'auth-any'})
        auth = []
        for p in prods:
            with p.post('/native/admin/keys', service='x-admin', json={"service": verifier_for_key_type("secp256k1")}) as reply:
                reply.raise_for_status()
                print(reply.json())
                auth.append({"name":p.producer, "auth":reply.json()[0]})
        a.set_producers(auth[0:3], algorithm='cft')
        a.wait(predicates.producers_are(prods[0:3]))
        a.set_producers(auth, algorithm='bft')
        a.wait(predicates.producers_are(prods))
        a.push_action('transact', 'transact', 'setSnapTime', {"seconds": 5})
        a.set_producers(auth[0:3], algorithm='cft')
        a.wait(predicates.producers_are(prods[0:3]))
        a.wait(predicates.new_block())
        a.wait(predicates.new_block())
        a.shutdown()
        # Load two nodes from snapshots
        e = cluster.make_node('e', start=False)
        f = cluster.make_node('f', start=False)
        a.run_psibase(['create-snapshot', a.dir, os.path.join(a.dir, 'snapshot')])
        e.run_psibase(['load-snapshot', e.dir, os.path.join(a.dir, 'snapshot')])
        # Make sure that loading from a snapshot leaves a state that is able
        # to create snapshots
        e.run_psibase(['create-snapshot', '--gzip', e.dir, os.path.join(e.dir, 'snapshot')])
        f.run_psibase(['load-snapshot', f.dir, os.path.join(e.dir, 'snapshot')])
        # e and f are names that this test has just made up, on databases
        # that were loaded from a snapshot a moment ago: no node has ever
        # signed as e or f. A producer without a consensus record on a
        # chain it did not boot signs nothing for 5 to 10 minutes; the
        # harness ends that wait only for a node in an empty directory
        # (psinode.py, new_producer), and these are not empty. So it is
        # said here, for this one start, as an operator who had loaded a
        # snapshot for a new producer would say it.
        e.start(skip_record_wait=True)
        f.start(skip_record_wait=True)
        e.connect(f)
        b.connect(e)
        b.connect(f)
        c.connect(e)
        c.connect(f)
        is_synced = predicates.new_block()
        e.wait(is_synced)
        f.wait(is_synced)
        # Beside a seat that has a key the Producers service makes no seat
        # without one, and the producers in force have keys. So e and f
        # each make a key and are named with it, as a to d were above.
        # `missing` is named with a key as well: a second one that f makes.
        # f holds it and proves that for the account, and no node signs
        # with it under that name, since f produces as f. The set is three
        # with two that sign, as it was meant to be.
        seats = []
        for (node, name) in [(e, e.producer), (f, f.producer), (f, 'missing')]:
            with node.post('/native/admin/keys', service='x-admin', json={"service": verifier_for_key_type("secp256k1")}) as reply:
                reply.raise_for_status()
                print(reply.json())
                seats.append({"name":name, "auth":reply.json()[0]})
        self.assertNotEqual(seats[1]['auth'], seats[2]['auth'])
        b.set_producers(seats, algorithm='cft', provers=[e, f])
        b.wait(predicates.producers_are(['e', 'f', 'missing']))
        # Make sure that nodes can sync with a node that loaded a snapshot
        g = cluster.make_node('g')
        h = cluster.make_node('h') # connected to g before g loads a snapshot
        g.connect(h)
        g.connect(e)
        pred = predicates.new_block()
        g.wait(pred)
        h.wait(pred)

        # Check that the x-admin service was set up on the nodes
        # that were created by load-snapshot
        with e.get('/admin_accounts', service='x-admin') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.json(), [])

if __name__ == '__main__':
    testutil.main()

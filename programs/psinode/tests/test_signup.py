#!/usr/bin/python

# x-signup's ticket and finalise address (gofractally/psibase#2390) on a
# running node: the service has the sponsor sign the creation transaction,
# hands it to the node itself, and answers the vault's page when the account
# exists. The service's own test (packages/local/XSignup/test) covers the
# rules; this covers what only a node has: the transaction queue, blocks,
# timers, and a request that is held open.

import testutil
import unittest
import base64
import json
import threading
import time
from hashlib import sha256
from predicates import new_block
from psinode import PrivateKey

SPONSOR = 'sponsor1'

def lines_of(reply):
    '''The lines of a finalise answer'''
    assert reply.status_code == 200, '%d %s' % (reply.status_code, reply.text)
    assert reply.headers['Content-Type'] == 'application/x-ndjson', reply.headers['Content-Type']
    assert reply.text.endswith('\n'), reply.text
    return [json.loads(line) for line in reply.text.splitlines()]

class Guest:
    '''A passkey guest: a key, and the session transact gives for it'''
    def __init__(self, node):
        self.node = node
        key = PrivateKey()
        exp = int(time.time()) + 60
        message = ('psibase guest login\n%s\n%d' % (node.hostname, exp)).encode()
        proof = {'key': key.spki_der().hex(), 'exp': exp, 'sig': key.sign_prehashed(sha256(message).digest()).hex()}
        with node.post('/guest-login', 'transact', json=proof) as reply:
            reply.raise_for_status()
            self.auth = {'Authorization': 'Bearer ' + reply.json()['access_token']}
    def post(self, path, body):
        return self.node.post(path, 'x-signup', json=body, headers=self.auth)
    def link(self):
        '''The provider step, with the development provider'''
        with self.post('/oauth/start', {'provider': 'dev', 'browser': '', 'resume': ''}) as reply:
            reply.raise_for_status()
    def ticket(self):
        with self.post('/ticket', {}) as reply:
            reply.raise_for_status()
            return reply.json()['ticket']
    def accounts(self):
        with self.node.get('/status', 'x-signup', headers=self.auth) as reply:
            reply.raise_for_status()
            return reply.json()['accounts']

class TestSignup(unittest.TestCase):
    @testutil.psinode_test
    def test_finalise(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        vault = {'Origin': 'https://vault.%s' % a.hostname}

        def finalise(body, timeout=60, headers=vault):
            return a.post('/finalise', 'x-signup', json=body, headers=headers, timeout=timeout)
        def keys():
            return {'owner': {'key': PrivateKey().spki_der().hex(), 'seq': 1},
                    'active': {'key': PrivateKey().spki_der().hex(), 'seq': 2}}

        # A node without a chain creates no accounts
        with finalise({'ticket': 'A' * 43}) as reply:
            self.assertEqual(lines_of(reply)[-1]['code'], 'closed')

        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])

        # The node creates accounts: its sponsor account has the key x-keys holds for it
        with a.put('/config', 'x-signup', json={'open': True, 'sponsor': SPONSOR, 'dev_provider': True, 'providers': []}) as reply:
            reply.raise_for_status()
        with a.get('/sponsor', 'x-signup') as reply:
            reply.raise_for_status()
            sponsor_key = reply.json()['key']
        der = base64.b64decode(''.join(line for line in sponsor_key.splitlines() if not line.startswith('-----')))
        spec = {'key': der, 'seq': 0, 'verifier': None}
        a.push_action('root', 'auth-sig', 'newAccount', {'name': SPONSOR, 'owner': spec, 'active': spec})
        def sponsor_ready(node):
            with node.get('/sponsor', 'x-signup') as reply:
                reply.raise_for_status()
                return reply.json()['ready']
        a.wait(sponsor_ready)

        # Only the vault's origin, on the port of the request
        guest = Guest(a)
        guest.link()
        ticket = guest.ticket()
        self.assertEqual(len(ticket), 43)
        body = dict(keys(), ticket=ticket, name='arrival001')
        for origin in [None, 'https://supervisor.%s' % a.hostname, 'http://vault.%s' % a.hostname,
                       'https://vault.%s:8651' % a.hostname, 'https://%s' % a.hostname]:
            headers = {} if origin is None else {'Origin': origin}
            with finalise(body, headers=headers) as reply:
                self.assertEqual(reply.status_code, 403, origin)
                self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
            asking = dict(headers, **{'Access-Control-Request-Method': 'POST', 'Access-Control-Request-Headers': 'content-type'})
            with a.request('OPTIONS', '/finalise', 'x-signup', headers=asking) as reply:
                self.assertEqual(reply.status_code, 403, origin)
                self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
        asking = dict(vault, **{'Access-Control-Request-Method': 'POST', 'Access-Control-Request-Headers': 'content-type'})
        with a.request('OPTIONS', '/finalise', 'x-signup', headers=asking) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], vault['Origin'])
            self.assertEqual(reply.headers['Access-Control-Allow-Methods'], 'POST')
            self.assertEqual(reply.headers['Access-Control-Allow-Headers'].lower(), 'content-type')
            self.assertNotIn('Access-Control-Allow-Credentials', reply.headers)
        ported = {'Host': 'x-signup.%s:8651' % a.hostname}
        with a.request('OPTIONS', '/finalise', 'x-signup', headers=dict(ported, Origin='https://vault.%s:8651' % a.hostname)) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], 'https://vault.%s:8651' % a.hostname)
        with a.request('OPTIONS', '/finalise', 'x-signup', headers=dict(ported, **vault)) as reply:
            self.assertEqual(reply.status_code, 403)
        with a.post('/finalise', 'x-signup', data='nonsense', headers=dict(vault, **{'Content-Type': 'application/json'})) as reply:
            self.assertEqual(reply.status_code, 400)
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], vault['Origin'])

        # The account is created by the node: nothing is pushed from here.
        # The request is held until the account exists, which takes a block or two.
        start = time.monotonic()
        with finalise(body) as reply:
            elapsed = time.monotonic() - start
            lines = lines_of(reply)
            print('created in %g s: %s' % (elapsed, lines))
            self.assertEqual(lines, [{'status': 'submitted'}, {'created': True, 'account': 'arrival001'}])
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], vault['Origin'])
            self.assertEqual(reply.headers['Cache-Control'], 'no-store')
            self.assertNotIn('Access-Control-Allow-Credentials', reply.headers)
            self.assertLess(elapsed, 15)
        self.assertEqual(guest.accounts(), ['arrival001'])
        # Asking again, with the same body, the ticket alone, or another name: the same result
        for again in [body, {'ticket': ticket}, dict(keys(), ticket=ticket, name='arrival002')]:
            with finalise(again) as reply:
                self.assertEqual(lines_of(reply), [{'created': True, 'account': 'arrival001'}])
        with a.get('/check_name?name=arrival002', 'x-signup') as reply:
            self.assertFalse(reply.json()['taken'])

        # Several requests for one ticket at once wait together and are all answered
        guest = Guest(a)
        guest.link()
        ticket = guest.ticket()
        body = dict(keys(), ticket=ticket, name='arrival003')
        answers = [None] * 6
        def ask(i):
            with finalise(body if i == 0 else dict(keys(), ticket=ticket, name='arrival00%d' % (4 + i % 2))) as reply:
                answers[i] = lines_of(reply)
        threads = [threading.Thread(target=ask, args=(i,)) for i in range(len(answers))]
        threads[0].start()
        time.sleep(0.05)
        for t in threads[1:]:
            t.start()
        for t in threads:
            t.join()
        print(answers)
        for lines in answers:
            self.assertEqual(lines[-1], {'created': True, 'account': 'arrival003'})
        self.assertEqual(guest.accounts(), ['arrival003'])
        for name in ['arrival004', 'arrival005']:
            with a.get('/check_name?name=' + name, 'x-signup') as reply:
                self.assertFalse(reply.json()['taken'], name)

        # Two sign-ups ask for one name at the same moment. One gets it. The
        # other's transaction fails on chain, which the service is not told:
        # its request is held for the whole wait, well past the node's idle
        # timeout (4 s in these tests), and then answered not-confirmed. (If
        # it came late enough to see the account, it is told name-taken at once.)
        rivals = [Guest(a), Guest(a)]
        results = [None, None]
        for rival in rivals:
            rival.link()
        tickets = [rival.ticket() for rival in rivals]
        def contend(i):
            begun = time.monotonic()
            with finalise(dict(keys(), ticket=tickets[i], name='contested1'), timeout=90) as reply:
                results[i] = (lines_of(reply)[-1], time.monotonic() - begun)
        threads = [threading.Thread(target=contend, args=(i,)) for i in range(2)]
        for t in threads:
            t.start()
        for t in threads:
            t.join()
        print(results)
        winners = [i for i in range(2) if results[i][0].get('created')]
        self.assertEqual(len(winners), 1, results)
        (lost, waited) = results[1 - winners[0]]
        self.assertIn(lost['code'], ['not-confirmed', 'name-taken'])
        if lost['code'] == 'not-confirmed':
            self.assertGreater(waited, 20)
            self.assertLess(waited, 45)
            # The ticket lives on: with another name it makes its account
            loser = 1 - winners[0]
            with finalise(dict(keys(), ticket=tickets[loser], name='contested2')) as reply:
                self.assertEqual(lines_of(reply)[-1], {'created': True, 'account': 'contested2'})
        self.assertEqual(rivals[winners[0]].accounts(), ['contested1'])

        # A client that goes away while its request is held costs the node nothing it notices
        guest = Guest(a)
        guest.link()
        ticket = guest.ticket()
        try:
            with finalise(dict(keys(), ticket=ticket, name='arrival006'), timeout=0.2):
                pass
        except Exception as e:
            print('left: %s' % type(e).__name__)
        with finalise({'ticket': ticket}) as reply:
            self.assertEqual(lines_of(reply)[-1], {'created': True, 'account': 'arrival006'})
        a.wait(new_block())
        with a.get('/status', 'x-signup') as reply:
            reply.raise_for_status()

if __name__ == '__main__':
    testutil.main()

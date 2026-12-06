#!/usr/bin/python

# Requests between app subdomains, and the /proxy/ route that replaces them
# (gofractally/psibase#2328).

from predicates import *
from test_psibase import TestPackage, make_package_repository
import testutil
import json
import tempfile
import time
import unittest
import urllib3
from services import Transact

NAVIGATE = {'Accept': 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8',
            'Sec-Fetch-Mode': 'navigate'}
REFUSED = "a page may not ask another app's host"
# The token service: answers an account's own balance to that account only
SERVICE = 'tokens2'

class TestProxy(unittest.TestCase):
    @testutil.psinode_test
    def test_between_subdomains(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home', 'hello.txt': 'foo hello'})
        apps.service('bar', data={'index.html': 'bar home'})
        apps.service('qux')
        apps.add_file('script/postinstall.json', json.dumps([
            {'sender': 'qux', 'service': 'http', 'method': 'setRedirect', 'data': {'destination': 'foo'}},
        ]))
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())

        url = urllib3.util.parse_url(a.url)
        port = (':%d' % url.port) if url.port else ''
        def origin(label):
            return '%s://%s.%s%s' % (url.scheme, label, url.host, port)
        def page_of(label, **more):
            '''What a browser sends with a request made by a page of another subdomain.'''
            return {'Sec-Fetch-Site': 'same-site', 'Origin': origin(label), **more}

        # A client that is not a browser sends no label and is not refused
        self.assertResponse(a.get('/hello.txt', 'foo'), 'foo hello')
        # A page of the host itself
        self.assertResponse(a.get('/hello.txt', 'foo', headers={'Sec-Fetch-Site': 'same-origin'}), 'foo hello')
        # Another site entirely is not this rule's business
        self.assertResponse(a.get('/hello.txt', 'foo', headers={'Sec-Fetch-Site': 'cross-site', 'Origin': 'https://example.com'}), 'foo hello')

        # A page of another app: its script, an image tag (no Origin, only a
        # Referer), a request that says nothing of where it came from, a frame
        self.assertRefused(a.get('/hello.txt', 'foo', headers=page_of('bar')))
        self.assertRefused(a.post('/graphql', 'foo', headers=page_of('bar'), json={'query': '{__typename}'}))
        self.assertRefused(a.get('/hello.txt', 'foo', headers={'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Dest': 'image', 'Referer': origin('bar') + '/some/page'}))
        self.assertRefused(a.get('/hello.txt', 'foo', headers={'Sec-Fetch-Site': 'same-site'}))
        self.assertRefused(a.get('/', 'foo', headers={**NAVIGATE, 'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Dest': 'iframe', 'Referer': origin('bar') + '/'}))
        # The network's bare name is another origin too
        self.assertRefused(a.get('/hello.txt', 'foo', headers={'Sec-Fetch-Site': 'same-site', 'Origin': '%s://%s%s' % (url.scheme, url.host, port)}))
        # A preflight is refused like the request it asks about
        self.assertRefused(a.request('OPTIONS', '/hello.txt', 'foo', headers=page_of('bar')))

        # A link from one app to another is a page navigation
        self.assertResponse(a.get('/', 'foo', headers={**NAVIGATE, 'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Dest': 'document', 'Referer': origin('bar') + '/'}), 'foo home')
        # The supervisor acts for the user in every app; the node's own services are the operator's
        self.assertResponse(a.get('/hello.txt', 'foo', headers=page_of('supervisor')), 'foo hello')
        self.assertResponse(a.get('/hello.txt', 'foo', headers=page_of('x-admin')), 'foo hello')
        # A name that merely looks like them is another app
        self.assertRefused(a.get('/hello.txt', 'foo', headers=page_of('supervisor2')))
        self.assertRefused(a.get('/hello.txt', 'foo', headers={'Sec-Fetch-Site': 'same-site', 'Origin': 'https://supervisor.example.com'}))

        # Through its own host, a page asks another service
        self.assertResponse(a.get('/proxy/foo/hello.txt', 'bar'), 'foo hello')
        self.assertResponse(a.get('/proxy/foo/hello.txt', 'bar', headers={'Sec-Fetch-Site': 'same-origin'}), 'foo hello')
        self.assertResponse(a.get('/proxy/foo/', 'bar', headers=NAVIGATE), 'foo home')
        # ... but only from a page of that host
        self.assertRefused(a.get('/proxy/foo/hello.txt', 'bar', headers=page_of('baz')))
        # A name that only redirects is asked where it is served
        self.assertResponse(a.get('/proxy/qux/hello.txt', 'bar'), 'foo hello')
        # What the other service does not have is its own not-found
        with a.get('/proxy/foo/nope.txt', 'bar') as reply:
            self.assertEqual(reply.status_code, 404)
            self.assertEqual(reply.text, "The resource '/nope.txt' was not found")

        # Not a service; the node's own services; a host's own endpoints; a chain of proxies
        for path in ['/proxy/', '/proxy/NotAName/x', '/proxy/x-admin/', '/proxy/foo/common/chainid',
                     '/proxy/foo/proxy/bar/index.html']:
            with a.get(path, 'bar') as reply:
                self.assertEqual(reply.status_code, 404, path)
                self.assertIn('/proxy/', reply.json()['error'], path)

    @testutil.psinode_test
    def test_whoami_and_retired_tokens(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())

        def whoami(api, service='explorer'):
            with api.get('/common/whoami', service) as reply:
                reply.raise_for_status()
                self.assertEqual(reply.headers.get('Cache-Control'), 'no-store')
                return reply.json()['account']
        def as_bearer(token):
            api = a.new_api()
            api.session.headers['Authorization'] = 'Bearer ' + token
            return api
        def as_cookie(token):
            api = a.new_api()
            api.session.headers['Cookie'] = '__Host-SESSION=' + token
            return api

        # Nobody: null, on any host
        self.assertIsNone(whoami(a))
        self.assertIsNone(whoami(a, SERVICE))

        # A host's session, by cookie or by token, is the account it names
        first = Transact(a).login('alice')
        time.sleep(0.01)
        second = Transact(a).login('alice')
        bob = Transact(a).login('bob')
        self.assertNotEqual(first, second)
        self.assertEqual(whoami(as_cookie(first)), 'alice')
        self.assertEqual(whoami(as_bearer(second)), 'alice')
        self.assertEqual(whoami(as_cookie(bob), SERVICE), 'bob')

        # A page of another app does not learn it
        with as_cookie(first).get('/common/whoami', 'explorer', headers={'Sec-Fetch-Site': 'same-site', 'Origin': 'http://evil.example'}) as reply:
            self.assertEqual(reply.status_code, 403)

        # Retiring a token: that token stops, and no other does
        with as_bearer(first).post('/logout', 'transact') as reply:
            reply.raise_for_status()
        self.assertIsNone(whoami(as_cookie(first)))
        self.assertIsNone(whoami(as_bearer(first)))
        self.assertEqual(whoami(as_cookie(second)), 'alice')
        self.assertEqual(whoami(as_cookie(bob)), 'bob')
        # Again, and with a token that is not one: answered the same, nothing changes
        with as_bearer(first).post('/logout', 'transact') as reply:
            reply.raise_for_status()
        with as_bearer(second[:-4] + 'AAAA').post('/logout', 'transact') as reply:
            reply.raise_for_status()
        with a.post('/logout', 'transact') as reply:
            reply.raise_for_status()
        self.assertEqual(whoami(as_cookie(second)), 'alice')

    @testutil.psinode_test
    def test_proxied_request_is_from_nobody(self, cluster):
        # What a service answers only to the user themselves, it does not
        # answer to another app's page asking through /proxy/, although the
        # page's host is signed in as that user.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        token = Transact(a).login('alice')
        query = '{ address(tokenId: 1, trustee: "alice", beneficiary: "alice", kind: 0, tag: "") { trustee } }'
        def ask(api, path, service):
            with api.post(path, service, headers={'Content-Type': 'application/graphql'}, data=query) as reply:
                reply.raise_for_status()
                return reply.json()
        alice = a.new_api()
        alice.session.headers['Cookie'] = '__Host-SESSION=' + token
        # Asked of the token service's own host by alice: answered
        own = ask(alice, '/graphql', SERVICE)
        self.assertNotIn('errors', own, own)
        self.assertEqual(own['data']['address']['trustee'], 'alice')
        # Asked through another app's host, signed in as alice: not answered
        through = ask(alice, '/proxy/' + SERVICE + '/graphql', 'explorer')
        self.assertIn('errors', through, through)
        self.assertIn('permission denied', through['errors'][0]['message'])
        # What it answers anyone, it answers there too
        with alice.post('/proxy/' + SERVICE + '/graphql', 'explorer', headers={'Content-Type': 'application/graphql'}, data='{ __typename }') as reply:
            reply.raise_for_status()
            self.assertNotIn('errors', reply.json())

    def assertResponse(self, response, expected):
        response.raise_for_status()
        self.assertEqual(response.text, expected)

    def assertRefused(self, response):
        self.assertEqual(response.status_code, 403, response.text)
        self.assertIn(REFUSED, response.json()['error'])

if __name__ == '__main__':
    testutil.main()

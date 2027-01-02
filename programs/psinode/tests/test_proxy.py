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
from psinode import PrivateKey
from services import AuthSig, Transact

NAVIGATE = {'Accept': 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8',
            'Sec-Fetch-Mode': 'navigate'}
REFUSED = "a page may not ask another app's host"
# The token service: answers an account's own balance to that account only
SERVICE = 'tokens'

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
            {'sender': 'foo', 'service': 'http', 'method': 'setOwnAddress', 'data': {'ownAddress': True}},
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

        # The Origin a request names says the same as the label, where there is no label:
        # a page of another app, the network's bare name, a form's POST, a preflight
        def named(label, **more):
            return {'Origin': origin(label), **more}
        self.assertRefused(a.get('/hello.txt', 'foo', headers=named('bar')))
        self.assertRefused(a.post('/graphql', 'foo', headers=named('bar'), json={'query': '{__typename}'}))
        self.assertRefused(a.request('OPTIONS', '/hello.txt', 'foo', headers=named('bar')))
        self.assertRefused(a.get('/hello.txt', 'foo', headers={'Origin': '%s://%s%s' % (url.scheme, url.host, port)}))
        self.assertRefused(a.get('/hello.txt', 'foo', headers=named('supervisor2')))
        # ... also with a label that says otherwise, and for a GET that says it takes a page
        self.assertRefused(a.get('/hello.txt', 'foo', headers=named('bar', **{'Sec-Fetch-Site': 'cross-site'})))
        self.assertRefused(a.get('/', 'foo', headers=named('bar', Accept=NAVIGATE['Accept'])))
        # The supervisor and the node's own services are let through as with the label
        self.assertResponse(a.get('/hello.txt', 'foo', headers=named('supervisor')), 'foo hello')
        self.assertResponse(a.get('/hello.txt', 'foo', headers=named('x-admin')), 'foo hello')
        # ... and so are the host's own page, another site, and an origin that is none
        self.assertResponse(a.get('/hello.txt', 'foo', headers=named('foo')), 'foo hello')
        self.assertResponse(a.get('/hello.txt', 'foo', headers={'Origin': 'https://example.com'}), 'foo hello')
        self.assertResponse(a.get('/hello.txt', 'foo', headers={'Origin': 'null'}), 'foo hello')
        # A client that names no origin is asked nothing more: a page load, a Referer without
        # the browser's label, a POST
        self.assertResponse(a.get('/', 'foo', headers={'Accept': NAVIGATE['Accept']}), 'foo home')
        self.assertResponse(a.get('/', 'foo', headers=NAVIGATE), 'foo home')
        self.assertResponse(a.get('/hello.txt', 'foo', headers={'Referer': origin('bar') + '/some/page'}), 'foo hello')
        with a.post('/graphql', 'foo', json={'query': '{__typename}'}) as reply:
            self.assertNotIn(REFUSED, reply.text)
        # A link from one app to another stays a page navigation with an Origin-less GET
        self.assertResponse(a.get('/', 'foo', headers={**NAVIGATE, 'Sec-Fetch-Dest': 'document', 'Referer': origin('bar') + '/'}), 'foo home')

        # Through its own host, a page asks another service
        self.assertResponse(a.get('/proxy/foo/hello.txt', 'bar'), 'foo hello')
        self.assertResponse(a.get('/proxy/foo/hello.txt', 'bar', headers={'Sec-Fetch-Site': 'same-origin'}), 'foo hello')
        # ... data, not its pages (test_proxied_reply_is_data)
        self.assertEqual(a.get('/proxy/foo/', 'bar', headers=NAVIGATE).status_code, 403)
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

        def whoami(api, service='explorer', headers={}):
            with api.get('/common/whoami', service, headers=headers) as reply:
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
        # ... with the browser's label or without it
        url = urllib3.util.parse_url(a.url)
        def page_of(label):
            return '%s://%s.%s%s' % (url.scheme, label, url.host, (':%d' % url.port) if url.port else '')
        for more in [{}, {'Sec-Fetch-Site': 'same-site'}]:
            with as_cookie(first).get('/common/whoami', 'explorer', headers={'Origin': page_of(SERVICE), **more}) as reply:
                self.assertEqual(reply.status_code, 403, more)
                self.assertIn(REFUSED, reply.text)
        # A cookie on a request that names another origin is nobody speaking, also where the
        # request is one that is answered: the supervisor's page, another site's
        for source in [page_of('supervisor'), 'https://example.com', 'null']:
            self.assertIsNone(whoami(as_cookie(first), headers={'Origin': source}), source)
        # The token, which the supervisor attaches itself, is the account from there too
        self.assertEqual(whoami(as_bearer(second), headers={'Origin': page_of('supervisor')}), 'alice')
        # The host's own page, and a client that names no origin, are the account by the cookie
        self.assertEqual(whoami(as_cookie(first), headers={'Origin': page_of('explorer')}), 'alice')
        self.assertEqual(whoami(as_cookie(first)), 'alice')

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
    def test_sign_in_ends_when_the_accounts_keys_change(self, cluster):
        # A sign-in's token is good for 30 days, and is a session only while
        # the account's keys are the ones it was given under
        # (gofractally/psibase#2817). alice signs in and keeps the token; her
        # owner key replaces her active key. The kept token is nobody from
        # then on: a read anybody may make is answered as it is with no token,
        # and a read that only alice is answered is refused as it is for
        # nobody. Before this rule the kept token went on being alice.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())

        def whoami(api, service='explorer'):
            with api.get('/common/whoami', service) as reply:
                reply.raise_for_status()
                return reply.json()['account']
        def as_bearer(token):
            api = a.new_api()
            api.session.headers['Authorization'] = 'Bearer ' + token
            return api
        def as_cookie(token):
            api = a.new_api()
            api.session.headers['Cookie'] = '__Host-SESSION=' + token
            return api
        # What the token service answers to alice alone: her own balance's row
        query = '{ address(tokenId: 1, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0") { trustee } }'
        def own(api):
            with api.post('/graphql', SERVICE, headers={'Content-Type': 'application/graphql'}, data=query) as reply:
                return reply.status_code, reply.json()
        def refused(answer):
            status, body = answer
            return 'errors' in body and 'permission denied' in body['errors'][0]['message']

        # One key, the owner key and the active key of alice's account
        first = PrivateKey()
        AuthSig(a).set_key('alice', first)
        a.wait(new_block())
        kept = Transact(a).login('alice', keys=[first])
        bob = Transact(a).login('bob')
        self.assertEqual(whoami(as_bearer(kept)), 'alice')
        self.assertEqual(whoami(as_cookie(kept)), 'alice')
        self.assertEqual(own(as_bearer(kept))[1]['data']['address']['trustee'], 'alice')
        nobody = own(a.new_api())
        self.assertTrue(refused(nobody), nobody)

        # The owner key gives the account another active key
        second = PrivateKey()
        a.push_action('alice', 'auth-sig', 'setActive',
                      {'active': {'key': second.spki_der(), 'seq': 0, 'verifier': None}}, keys=[first])
        a.wait(new_block())

        # The kept token: nobody, by the header and by the cookie, and not an error
        self.assertIsNone(whoami(as_bearer(kept)))
        self.assertIsNone(whoami(as_cookie(kept)))
        # ... and what only alice is answered is refused as it is for nobody
        ended = own(as_bearer(kept))
        self.assertTrue(refused(ended), ended)
        self.assertEqual(ended[0], nobody[0])
        # Another account's sign-in is not touched
        self.assertEqual(whoami(as_bearer(bob)), 'bob')
        # A sign-in under the new key is alice
        again = Transact(a).login('alice', keys=[second])
        self.assertEqual(whoami(as_bearer(again)), 'alice')
        self.assertEqual(own(as_bearer(again))[1]['data']['address']['trustee'], 'alice')

    @testutil.psinode_test
    def test_proxied_request_is_from_nobody(self, cluster):
        # What a service answers only to the user themselves, it does not
        # answer to another app's page asking through /proxy/, although the
        # page's host is signed in as that user.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        token = Transact(a).login('alice')
        query = '{ address(tokenId: 1, trustee: "alice", beneficiary: "alice", kind: 0, tag: "0") { trustee } }'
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

    @testutil.psinode_test
    def test_proxied_reply_is_data(self, cluster):
        # What comes through /proxy/ is another service's answer, delivered on
        # the asking host: data for that host's page, never a document, a
        # script or a style of that host.
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        # The smallest PNG: one transparent pixel
        png = bytes.fromhex('89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489'
                            '0000000d49444154789c6360000002000001e221bc330000000049454e44ae426082')
        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': '<html><body>foo home<script src="app.js"></script></body></html>',
                                  'app.js': 'window.fooRan = true;',
                                  'style.css': 'body { color: red }',
                                  'pic.svg': '<svg xmlns="http://www.w3.org/2000/svg"><script>1</script></svg>',
                                  'data.json': '{"foo": 1}',
                                  'hello.txt': 'foo hello',
                                  'pic.png': png})
        apps.service('bar', data={'index.html': 'bar home'})
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())

        POLICY = "sandbox; default-src 'none'"
        def assertData(reply, content_type):
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers.get('Content-Type'), content_type)
            self.assertEqual(reply.headers.get('Content-Security-Policy'), POLICY)
            self.assertEqual(reply.headers.get('X-Content-Type-Options'), 'nosniff')
        def assertNotServed(reply, what, status=403):
            self.assertEqual(reply.status_code, status, what)
            self.assertEqual(reply.headers.get('Content-Type'), 'application/json', what)
            self.assertEqual(reply.headers.get('Content-Security-Policy'), POLICY, what)
            self.assertEqual(reply.headers.get('X-Content-Type-Options'), 'nosniff', what)
            self.assertIn('/proxy/', reply.json()['error'], what)
            self.assertNotIn('foo home', reply.text, what)
            self.assertNotIn('fooRan', reply.text, what)

        # On its own host the service's page is its page
        with a.get('/', 'foo') as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertEqual(reply.headers.get('Content-Type'), 'text/html')
            self.assertIn('foo home', reply.text)
            self.assertNotEqual(reply.headers.get('Content-Security-Policy'), POLICY)
        with a.get('/app.js', 'foo') as reply:
            self.assertEqual(reply.status_code, 200)

        # Through another host it is neither a document nor code, whoever asks
        for host in ['bar', 'explorer']:
            for path in ['/proxy/foo/', '/proxy/foo/index.html', '/proxy/foo/app.js',
                         '/proxy/foo/style.css', '/proxy/foo/pic.svg']:
                with a.get(path, host) as reply:
                    assertNotServed(reply, host + path)
                with a.get(path, host, headers={'Accept-Encoding': 'br'}) as reply:
                    assertNotServed(reply, host + path + ' (br)')
        # The hosts that hold sessions and keys for every app answer nothing there
        for host in ['supervisor']:
            for path in ['/proxy/foo/', '/proxy/foo/app.js', '/proxy/foo/data.json', '/proxy/foo/pic.png']:
                with a.get(path, host) as reply:
                    assertNotServed(reply, host + path, status=404)

        # Data is answered, marked as nothing but data
        with a.get('/proxy/foo/data.json', 'bar') as reply:
            assertData(reply, 'application/json')
            self.assertEqual(reply.json(), {'foo': 1})
        with a.get('/proxy/foo/hello.txt', 'bar') as reply:
            assertData(reply, 'text/plain')
            self.assertEqual(reply.text, 'foo hello')
        with a.get('/proxy/foo/pic.png', 'bar') as reply:
            assertData(reply, 'image/png')
            self.assertEqual(reply.content, png)
        with a.post('/proxy/explorer/graphql', 'bar', headers={'Content-Type': 'application/graphql'}, data='{ __typename }') as reply:
            assertData(reply, 'application/json')
            self.assertNotIn('errors', reply.json())
        # ... as a page's script asks for it, or its picture
        with a.get('/proxy/foo/data.json', 'bar', headers={'Sec-Fetch-Site': 'same-origin', 'Sec-Fetch-Mode': 'cors', 'Sec-Fetch-Dest': 'empty'}) as reply:
            assertData(reply, 'application/json')
        with a.get('/proxy/foo/pic.png', 'bar', headers={'Sec-Fetch-Site': 'same-origin', 'Sec-Fetch-Mode': 'no-cors', 'Sec-Fetch-Dest': 'image'}) as reply:
            assertData(reply, 'image/png')

        # A navigation, a frame, a script, a style or a worker is not answered
        # there, whatever the answer would have been
        for dest in ['document', 'iframe', 'frame', 'embed', 'object', 'script', 'style', 'worker',
                     'sharedworker', 'serviceworker']:
            for path in ['/proxy/foo/data.json', '/proxy/foo/pic.png', '/proxy/foo/']:
                with a.get(path, 'bar', headers={'Sec-Fetch-Site': 'same-origin', 'Sec-Fetch-Dest': dest}) as reply:
                    assertNotServed(reply, dest + ' ' + path)
        with a.get('/proxy/foo/data.json', 'bar', headers={**NAVIGATE, 'Sec-Fetch-Site': 'none'}) as reply:
            assertNotServed(reply, 'navigate')

        # A drawing (SVG) is a document when it is opened and a picture when a
        # page draws it: it is answered to a picture element and to nothing else
        # (the dock draws the store's listing icons so).
        IMG = {'Sec-Fetch-Site': 'same-origin', 'Sec-Fetch-Mode': 'no-cors', 'Sec-Fetch-Dest': 'image'}
        with a.get('/proxy/foo/pic.svg', 'bar', headers=IMG) as reply:
            assertData(reply, 'image/svg+xml')
            self.assertIn('<svg', reply.text)
            # ... and a browser does not hand its kept copy to a request of another kind
            self.assertIn('Sec-Fetch-Dest', reply.headers.get('Vary', ''))
        # opened in a tab, read by a script, asked by a client that says nothing
        with a.get('/proxy/foo/pic.svg', 'bar', headers={**NAVIGATE, 'Sec-Fetch-Site': 'none', 'Sec-Fetch-Dest': 'document'}) as reply:
            assertNotServed(reply, 'svg in a tab')
        with a.get('/proxy/foo/pic.svg', 'bar', headers={'Sec-Fetch-Site': 'same-origin', 'Sec-Fetch-Mode': 'cors', 'Sec-Fetch-Dest': 'empty'}) as reply:
            assertNotServed(reply, 'svg by script')
        with a.get('/proxy/foo/pic.svg', 'bar') as reply:
            assertNotServed(reply, 'svg, no metadata')
        # ... and a picture element is given nothing else that is not data
        for path in ['/proxy/foo/', '/proxy/foo/app.js', '/proxy/foo/style.css']:
            with a.get(path, 'bar', headers=IMG) as reply:
                assertNotServed(reply, 'as a picture: ' + path)

        # The vault's pages ask one thing through their host (a prepared query,
        # of the signing service), and the vault's host answers that and
        # nothing else there. The service's door for a prepared query answers
        # every body in its own bytes: one that is no query, as the empty one
        # here, with 1 and its reason. (No query is made up here.)
        with a.post('/proxy/auth-sig/pql', 'vault', headers={'Content-Type': 'application/x-pql'}, data=b'') as reply:
            assertData(reply, 'application/octet-stream')
            self.assertEqual(reply.content[:1], b'\x01', reply.content)
        for path in ['/proxy/foo/data.json', '/proxy/foo/pic.png', '/proxy/foo/', '/proxy/auth-sig/pql/x',
                     '/proxy/auth-sig/', '/proxy/auth-sig/graphql', '/proxy/explorer/graphql']:
            with a.get(path, 'vault') as reply:
                assertNotServed(reply, 'vault' + path, status=404)
        with a.post('/proxy/explorer/graphql', 'vault', headers={'Content-Type': 'application/graphql'}, data='{ __typename }') as reply:
            assertNotServed(reply, 'vault, another service', status=404)

        # What the other service does not have is still not found
        with a.get('/proxy/foo/nope.txt', 'bar') as reply:
            self.assertEqual(reply.status_code, 404)
            self.assertEqual(reply.headers.get('Content-Type'), 'text/plain')
            self.assertEqual(reply.headers.get('Content-Security-Policy'), POLICY)
            self.assertEqual(reply.headers.get('X-Content-Type-Options'), 'nosniff')
            self.assertEqual(reply.text, "The resource '/nope.txt' was not found")

    def assertResponse(self, response, expected):
        response.raise_for_status()
        self.assertEqual(response.text, expected)

    def assertRefused(self, response):
        self.assertEqual(response.status_code, 403, response.text)
        self.assertIn(REFUSED, response.json()['error'])

if __name__ == '__main__':
    testutil.main()

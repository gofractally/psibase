#!/usr/bin/python

from predicates import *
from test_psibase import TestPackage, make_package_repository
import testutil
from services import Transact, Accounts
from name import account_to_number, number_to_account
import json
import re
import tempfile
import types
import unittest

NAVIGATE = {'Accept': 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8'}
# The shared library's files (the default page among them) are kept in Files, compressed, and
# are sent as stored to a client that takes Brotli, as every browser does; one that does not is
# told so (406). These tests do not decode: the page is compared with the file as it is served.
BROTLI = {'Accept-Encoding': 'br'}
PAGE_LOAD = dict(NAVIGATE, **BROTLI)
STYLESHEET = {'Accept': 'text/css,*/*;q=0.1'}

class TestSites(unittest.TestCase):
    @testutil.psinode_test
    def test_default_page(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home'})
        apps.service('bar', data={'about.html': 'bar about', 'style.css': 'bar css'})
        apps.service('baz')
        apps.service('qux')
        apps.add_file('script/postinstall.json', json.dumps([
            {'sender': 'qux', 'service': 'sites', 'method': 'setProxy', 'data': {'proxy': 'bar'}},
        ]))

        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())

        # Browser navigations on accounts without an index get the default page
        page = self.defaultPageFile(a)
        for (path, account) in [('/', 'baz'), ('/a/route', 'baz'), ('/page.html', 'baz'), ('/notes.txt', 'baz'), ('/', 'bar'), ('/', 'nosuchacct')]:
            self.assertDefaultPage(a.get(path, account, headers=PAGE_LOAD, stream=True), page)
        # ... one that does not take Brotli cannot be sent the page: the plain 404. (Said outright:
        # where python has a Brotli module, requests offers br by itself.)
        self.assertPlainNotFound(a.get('/', 'baz', headers=dict(NAVIGATE, **{'Accept-Encoding': 'identity'})), '/')

        # Subresources, fetch(), and CLI clients never get the default page
        for (path, account) in [('/', 'baz'), ('/a/route', 'baz'), ('/plugin.wasm', 'baz'), ('/', 'nosuchacct'), ('/x.wasm', 'nosuchacct')]:
            self.assertPlainNotFound(a.get(path, account), path)
        self.assertPlainNotFound(a.get('/style.css', 'baz', headers=STYLESHEET), '/style.css')
        self.assertPlainNotFound(a.get('/common/nope', 'baz', headers=NAVIGATE), '/common/nope')

        # The default page is served only when the client weighs text/html above text/plain
        for accept in ['TEXT/HTML', 'text/html;q=0.9, text/plain;q=0.5', 'text/plain;q=0.5, text/*;q=0.8, text/html']:
            self.assertDefaultPage(a.get('/', 'baz', headers=dict(BROTLI, Accept=accept), stream=True), page)
        for accept in [None, '', '*/*', 'text/*', 'text/html;q=0', 'text/html;q=0, */*', 'text/html, text/plain', 'text/plain, text/html;q=0.5', 'text/html;q=0.000, text/*;q=0.1']:
            self.assertPlainNotFound(a.get('/', 'baz', headers=dict(BROTLI, Accept=accept)), '/')

        # An account's own content takes precedence, and the default page's assets can't conflict with it
        self.assertResponse(a.get('/about.html', 'bar', headers=NAVIGATE), 'bar about')
        self.assertResponse(a.get('/style.css', 'bar'), 'bar css')
        with a.get('/common/default-pages/style.css', 'bar', headers=BROTLI, stream=True) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.headers['Content-Encoding'], 'br')
            self.assertNotEqual(reply.raw.read(decode_content=False), b'bar css')

        # Accounts with an index or a proxy handle their own misses
        self.assertResponse(a.get('/', 'foo', headers=NAVIGATE), 'foo home')
        self.assertPlainNotFound(a.get('/missing', 'foo', headers=NAVIGATE), '/missing')
        self.assertPlainNotFound(a.get('/', 'qux', headers=NAVIGATE), '/')
        self.assertResponse(a.get('/about.html', 'qux', headers=NAVIGATE), 'bar about')

    @testutil.psinode_test
    def test_content_named_urls(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={
            'index.html': 'foo home',
            'plugin.wasm': 'foo plugin',
            'assets/index-DiwrgTda.js': 'foo script',
            'assets/style-AgyV-iFx.css': 'foo hashed style',
            'assets/index-D_ZJrvOo.js': 'foo other script',
            'assets/logo.svg': 'foo logo',
            'assets/long-filename.css': 'foo style',
            'other/index-DiwrgTda.js': 'foo other',
        })

        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())

        FOREVER = 'max-age=31536000, immutable'

        # A plain URL is checked with the server every time
        with a.get('/plugin.wasm', 'foo') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.headers['Cache-Control'], 'no-cache')
            quoted = reply.headers['ETag']
            self.assertEqual(reply.headers['Vary'], 'Accept-Encoding, Sec-Fetch-Dest')
        # An entity tag is quoted; the version it names is what is inside
        self.assertRegex(quoted, r'^"[0-9A-Fa-f]{16}"$')
        etag = quoted[1:-1]
        # ... and is recognised quoted, weak, bare (as older clients hold it), in a list, or as *
        for held in [quoted, 'W/' + quoted, etag, '"other", ' + quoted, '"other" ,W/' + quoted + ' ', '*']:
            with a.get('/plugin.wasm', 'foo', headers={'If-None-Match': held}) as reply:
                self.assertEqual(reply.status_code, 304, held)
                self.assertEqual(reply.headers['Cache-Control'], 'no-cache')
                self.assertEqual(reply.headers['ETag'], quoted)
        for held in ['"other"', '"' + etag[:-1] + ('1' if etag[-1] == '0' else '0') + '"', '"' + etag + '0"', '', 'W/', '"']:
            with a.get('/plugin.wasm', 'foo', headers={'If-None-Match': held}) as reply:
                self.assertEqual(reply.status_code, 200, held)

        # The same file asked for by its hash can be kept
        with a.get('/plugin.wasm?v=' + etag, 'foo') as reply:
            reply.raise_for_status()
            self.assertEqual(reply.text, 'foo plugin')
            self.assertEqual(reply.headers['Cache-Control'], FOREVER)
            self.assertEqual(reply.headers['ETag'], quoted)
        # A version is hex: its case does not matter
        for v in [etag.lower(), etag.upper()]:
            with a.get('/plugin.wasm?v=' + v, 'foo') as reply:
                reply.raise_for_status()
                self.assertEqual(reply.headers['Cache-Control'], FOREVER, v)
        with a.get('/plugin.wasm?v=' + etag, 'foo', headers={'If-None-Match': quoted}) as reply:
            self.assertEqual(reply.status_code, 304)
            self.assertEqual(reply.headers['Cache-Control'], FOREVER)

        # A hash that is not the content's is answered with the content, to be checked again
        for v in ['0' * 16, etag[:-1], etag + '0', '']:
            with a.get('/plugin.wasm?v=' + v, 'foo') as reply:
                reply.raise_for_status()
                self.assertEqual(reply.text, 'foo plugin')
                self.assertEqual(reply.headers['Cache-Control'], 'no-cache')

        # A bundler's hashed file name under assets/ can be kept; other names can not
        for path in ['/assets/index-DiwrgTda.js', '/assets/style-AgyV-iFx.css', '/assets/index-D_ZJrvOo.js']:
            with a.get(path, 'foo') as reply:
                reply.raise_for_status()
                self.assertEqual(reply.headers['Cache-Control'], FOREVER, path)
        for path in ['/assets/logo.svg', '/assets/long-filename.css', '/other/index-DiwrgTda.js', '/']:
            with a.get(path, 'foo') as reply:
                reply.raise_for_status()
                self.assertEqual(reply.headers['Cache-Control'], 'no-cache', path)

        # A missing hashed name is not found, and nothing about it is kept
        with a.get('/assets/index-Zzzzzzz9.js', 'foo') as reply:
            self.assertEqual(reply.status_code, 404)
            self.assertNotEqual(reply.headers.get('Cache-Control'), FOREVER)

        # Plugin files' hashes in one request: named .wasm files only
        def hashes(*files):
            with a.post('/plugin-hashes', 'sites', json={'files': [{'site': s, 'path': p} for (s, p) in files]}) as reply:
                reply.raise_for_status()
                return reply.json()['hashes']
        answered = hashes(('foo', '/plugin.wasm'), ('foo', '/missing.wasm'), ('nosuchacct', '/plugin.wasm'),
                          ('foo', '/index.html'), ('foo', '/index.html?x.wasm'), ('foo', '/index.html#x.wasm'),
                          ('foo', '/plugin.wasm?v=1'))
        self.assertEqual(answered[0][:16].upper(), etag.upper())
        self.assertEqual(len(answered[0]), 64)
        self.assertEqual(answered[1:], [None] * 6)
        self.assertEqual(hashes(), [])
        with a.post('/plugin-hashes', 'sites', json={'files': [{'site': 'foo', 'path': '/plugin.wasm'}] * 257}) as reply:
            self.assertGreaterEqual(reply.status_code, 400)

    # A browser asks before a request made across apps (a preflight). The
    # answer is the site's own, with the lifetime http-server adds to it
    # (gofractally/psibase#2315): it must be an answer, on every app's host.
    # Head once answered every one of these 500, because the header
    # http-server added was not one it lets a service's reply carry.
    @testutil.psinode_test
    def test_preflight(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home'})
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())

        asking = {'Origin': 'http://bar.psibase.localhost',
                  'Access-Control-Request-Method': 'POST',
                  'Access-Control-Request-Headers': 'content-type'}
        kept = 0
        for (service, path) in [('foo', '/index.html'), ('foo', '/graphql'), ('sites', '/graphql'), ('transact', '/guest-login'),
                                ('transact', '/login'), ('explorer', '/graphql'), ('common-api', '/common/tapos/head')]:
            with a.request('OPTIONS', path, service, headers=asking) as reply:
                self.assertEqual(reply.status_code // 100, 2, '%s%s: %s' % (service, path, reply.text))
                if 'Access-Control-Allow-Origin' in reply.headers:
                    kept += 1
                    self.assertEqual(reply.headers.get('Access-Control-Max-Age'), '7200', service + path)
        # ... and at least the site's own file is one a browser may ask across apps
        self.assertGreater(kept, 0)
        # The lifetime is a preflight's: an ordinary answer carries none
        with a.get('/index.html', 'foo', headers={'Origin': 'http://bar.psibase.localhost'}) as reply:
            reply.raise_for_status()
            self.assertNotIn('Access-Control-Max-Age', reply.headers)

    # A path's content policy belongs to the path (gofractally/psibase#2369):
    # storing the file again keeps it. It once went back to the site's policy
    # without any action that said so.
    @testutil.psinode_test
    def test_path_policy_kept(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home', 'other.html': 'foo other'})
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())

        def policy(path):
            with a.get(path, 'foo', headers=NAVIGATE) as reply:
                reply.raise_for_status()
                return (reply.text, reply.headers['Content-Security-Policy'])

        def store(path, text):
            a.push_action('foo', 'sites', 'storeSys', {'path': path, 'contentType': 'text/html',
                                                        'contentEncoding': None, 'content': text.encode().hex()})

        (_, site) = policy('/other.html')
        strict = "default-src 'none'; frame-ancestors 'none'"
        self.assertNotEqual(site, strict)
        a.push_action('foo', 'sites', 'setCsp', {'path': '/index.html', 'csp': strict})
        a.wait(new_block())
        self.assertEqual(policy('/index.html'), ('foo home', strict))
        self.assertEqual(policy('/other.html'), ('foo other', site))

        # Stored again with other content, and again with the same
        for text in ['foo home, again', 'foo home, again']:
            store('/index.html', text)
            a.wait(new_block())
            self.assertEqual(policy('/index.html'), (text, strict))
        # Storing another path gives it no policy
        store('/other.html', 'foo other, again')
        a.wait(new_block())
        self.assertEqual(policy('/other.html'), ('foo other, again', site))

        # Only deleteCsp takes it away while the file is there ...
        a.push_action('foo', 'sites', 'deleteCsp', {'path': '/index.html'})
        a.wait(new_block())
        self.assertEqual(policy('/index.html'), ('foo home, again', site))
        # ... and removing the file removes its policy with it
        a.push_action('foo', 'sites', 'setCsp', {'path': '/index.html', 'csp': strict})
        a.push_action('foo', 'sites', 'remove', {'path': '/index.html'})
        store('/index.html', 'foo home, new')
        a.wait(new_block())
        self.assertEqual(policy('/index.html'), ('foo home, new', site))

    # A session cookie that is no token is no session, not an error
    # (gofractally/psibase#2383): every request with one was once answered 500.
    @testutil.psinode_test
    def test_session_cookie_that_is_no_token(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])
        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home'})
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())

        garbage = ['abc.def.ghi', 'x', 'a..b', '%%%.%%%.%%%', 'a.b.c.d', 'A' * 2000,
                   'eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.e30.AAAA']
        for value in garbage:
            for cookie in ['__Host-SESSION=' + value, '__Secure-VISITOR=' + value,
                           '__Host-SESSION=%s; __Secure-VISITOR=%s' % (value, value)]:
                with a.get('/index.html', 'foo', headers={'Cookie': cookie}) as reply:
                    self.assertEqual(reply.status_code, 200, cookie[:60])
                    self.assertEqual(reply.text, 'foo home')
            with a.get('/common/tapos/head', 'foo', headers={'Authorization': 'Bearer ' + value}) as reply:
                self.assertNotEqual(reply.status_code, 500, value[:40])

        # With the gate on, such a visitor is a signed-out visitor: sent to enter (the chain as
        # booted has a vault that takes part, so that is the entering page), or refused, never 500
        with a.put('/identity_gate', service='x-http', json={'required': True}) as reply:
            reply.raise_for_status()
        visit = dict(NAVIGATE)
        visit['Sec-Fetch-Mode'] = 'navigate'
        for value in garbage:
            cookie = {'Cookie': '__Host-SESSION=' + value}
            with a.get('/index.html', 'foo', headers=dict(visit, **cookie), allow_redirects=False) as reply:
                self.assertEqual(reply.status_code, 302, value[:40])
                self.assertEqual(reply.headers['Location'], '/common/enter?path=/index.html')
            with a.get('/index.html', 'foo', headers=cookie, allow_redirects=False) as reply:
                self.assertEqual(reply.status_code, 401, value[:40])
        # ... and the last step of sign-in does not set as a session what is not of a token's form
        origin = 'https://supervisor.%s' % a.hostname
        for value in ['abc', 'a b.c.d', 'a..b', 'a.b.c.d', '']:
            with a.post('/common/accept-session', 'foo', data={'token': value, 'path': '/', 'maxAge': '60'}, headers={'Origin': origin}) as reply:
                self.assertEqual(reply.status_code, 400, value)
                self.assertNotIn('Set-Cookie', reply.headers)
        with a.post('/common/accept-session', 'foo', data={'token': 'abc.def.ghi', 'path': '/', 'maxAge': '60'}, headers={'Origin': origin}) as reply:
            self.assertEqual(reply.status_code, 200)

    # A signed-out visit to an app starts on a page of the node's on the
    # app's own host, which holds the vault's frame (gofractally/psibase#2380).
    @testutil.psinode_test
    def test_enter_switch(self, cluster):
        """Switching accounts in place (gofractally/psibase#2390): the supervisor's frame posts
        the entering form to the top window with mode=switch."""
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites', 'TestUsers'])
        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home', 'about.html': 'foo about'})
        apps.service('bar', data={'index.html': 'bar home'})
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())
        origin = lambda service: 'https://%s.%s' % (service, a.hostname)
        transact = Transact(a)
        alice, bob = transact.login('alice'), transact.login('bob')
        entered = {'Cookie': '__Host-SESSION=' + alice}
        form = {'token': bob, 'path': '/about.html?x=1', 'maxAge': '600', 'mode': 'switch'}
        def switch(data=form, who=origin('supervisor'), cookie=entered, app='foo'):
            headers = dict(cookie)
            if who is not None:
                headers['Origin'] = who
            return a.post('/common/enter', app, data=data, headers=headers, allow_redirects=False)

        # From the supervisor's frame, on a host alice is entered on: the node sets the session
        # to the account that was pressed and sends the visitor to the path. No page in between.
        with switch() as reply:
            self.assertEqual(reply.status_code, 303, reply.text)
            self.assertEqual(reply.headers['Location'], '/about.html?x=1')
            self.assertEqual(reply.headers['Cache-Control'], 'no-store')
            self.assertIn('__Host-SESSION=' + bob, reply.headers['Set-Cookie'])
            self.assertIn('HttpOnly', reply.headers['Set-Cookie'])
            self.assertNotIn(bob, reply.text)
        # ... and the host answers as bob from then on
        with a.get('/common/whoami', 'foo', headers={'Cookie': '__Host-SESSION=' + bob}) as reply:
            self.assertIn('bob', reply.text)

        # Not from the app's own page, another app's, another site's, or no page at all
        for who in [None, origin('foo'), origin('bar'), 'http://evil.example', 'http://supervisor.example']:
            with switch(who=who) as reply:
                self.assertEqual(reply.status_code, 403, who)
                self.assertNotIn('Set-Cookie', reply.headers)
                self.assertNotIn('Location', reply.headers)
        # Only where an account is entered now: no session, a cookie that is no session, a token
        # in a header (a script's, not this browser's) or the node's own header sent by a client
        # do not count
        for cookie in [{}, {'Cookie': '__Host-SESSION=abc.def.ghi'}, {'Authorization': 'Bearer ' + alice},
                       {'X-Psibase-Host-Session': 'alice'}]:
            with switch(cookie=cookie) as reply:
                self.assertEqual(reply.status_code, 403, cookie)
                self.assertNotIn('Set-Cookie', reply.headers)
        # The token has to be a live session of an account: otherwise nothing is set and the host
        # stays entered as it was (a token that is no session, one with
        # its signature changed, one with another token's signature)
        for token in ['abc.def.ghi', alice[:-4] + 'AAAA', bob.rsplit('.', 1)[0] + '.' + alice.rsplit('.', 1)[1]]:
            with switch(data=dict(form, token=token)) as reply:
                self.assertEqual(reply.status_code, 403, token)
                self.assertNotIn('Set-Cookie', reply.headers)
                self.assertNotIn('Location', reply.headers)
        # What the form may say
        for bad in [dict(form, mode='other'), dict(form, mode=''), dict(form, visitorOnly='1'),
                    dict(form, path='//evil.example/'), dict(form, path='https://evil.example/'),
                    dict(form, token='a b'), dict(form, token=bob.rsplit('.', 1)[0] + '.'), dict(form, maxAge='x')]:
            with switch(data=bad) as reply:
                self.assertEqual(reply.status_code, 400, bad)
                self.assertNotIn('Set-Cookie', reply.headers)
        # The supervisor's switching page is told, by the node, whether the visitor started the
        # navigation that loaded it (Sec-Fetch-User, which no page can set); it is never kept
        a.push_action('supervisor', 'sites', 'storeSys', {'path': '/switch.html', 'contentType': 'text/html',
                                                           'contentEncoding': None, 'content': b'the switch page'.hex()})
        a.push_action('foo', 'sites', 'storeSys', {'path': '/switch.html', 'contentType': 'text/html',
                                                    'contentEncoding': None, 'content': b'an app page'.hex()})
        a.wait(new_block())
        pressed = {'Sec-Fetch-Dest': 'document', 'Sec-Fetch-Mode': 'navigate', 'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-User': '?1'}
        with a.get('/switch.html?app=foo', 'supervisor', headers=pressed) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers['Server-Timing'], 'psibase-visitor')
            self.assertEqual(reply.headers['Cache-Control'], 'no-store')
        with a.get('/switch.html?app=foo', 'supervisor', headers=dict(pressed, **{'Sec-Fetch-Site': 'same-origin'})) as reply:
            self.assertEqual(reply.headers['Server-Timing'], 'psibase-visitor')
        # ... and only from a page of this network: a pressed link on another website, an address
        # typed or a bookmark is not the visitor choosing an account here
        for headers in [dict(pressed, **{'Sec-Fetch-Site': 'cross-site'}), dict(pressed, **{'Sec-Fetch-Site': 'none'}),
                        {k: v for k, v in pressed.items() if k != 'Sec-Fetch-Site'},
                        {k: v for k, v in pressed.items() if k != 'Sec-Fetch-User'}, dict(pressed, **{'Sec-Fetch-User': '?0'}),
                        dict(pressed, **{'Sec-Fetch-Dest': 'iframe'}), dict(pressed, **{'Sec-Fetch-Dest': 'empty'}), {}]:
            with a.get('/switch.html?app=foo', 'supervisor', headers=headers) as reply:
                self.assertEqual(reply.status_code, 200, headers)
                self.assertNotIn('Server-Timing', reply.headers)
                self.assertEqual(reply.headers['Cache-Control'], 'no-store')
        # Only that page of the supervisor's: not another of its pages, not an app's page of that name
        with a.get('/', 'supervisor', headers=pressed) as reply:
            self.assertNotIn('Server-Timing', reply.headers)
        with a.get('/switch.html', 'foo', headers=dict(pressed, Cookie='__Host-SESSION=' + alice)) as reply:
            self.assertEqual(reply.text, 'an app page')
            self.assertNotIn('Server-Timing', reply.headers)

        # A signed login is exchanged once, may be signed before its account exists, and may not
        # expire far ahead (gofractally/psibase#2390)
        import urllib3
        from psinode import Transaction, Action
        import psio
        def signed_login(account, seconds):
            tapos = a.get_tapos(timeout=seconds, flags=1)
            root = urllib3.util.parse_url(a.url).host
            return a.pack_signed_transaction(Transaction(tapos, actions=[
                Action(account, 'transact', 'loginSys', rawData=psio.to_pssz((root, 0), tuple[str, psio.u32]))], claims=[]), [])
        def present(packed):
            return transact.post('/login', headers={'Content-Type': 'application/octet-stream', 'Accept': 'application/json'}, data=packed)
        once = signed_login('alice', 120)
        with present(once) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('access_token', reply.json())
        with present(once) as reply:
            self.assertEqual(reply.status_code, 400, reply.text)
            self.assertIn('already used', reply.text)
        # another login of the same account is another login
        with present(signed_login('alice', 121)) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
        with present(signed_login('alice', 3600)) as reply:
            self.assertEqual(reply.status_code, 400, reply.text)
            self.assertIn('too far ahead', reply.text)
        # signed before the account exists: refused without being spent, then good once
        early = signed_login('carolina1', 300)
        with present(early) as reply:
            self.assertEqual(reply.status_code, 404, reply.text)
        Accounts(a).new_account('carolina1')
        a.wait(new_block())
        with present(early) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
        with present(early) as reply:
            self.assertEqual(reply.status_code, 400, reply.text)

        # The older route that sets a host's cookie (gofractally/psibase#2393): only the supervisor's
        # origin, the supervisor's own pages included; never a page of the app's own origin, another
        # app's, another site's, or a request that names no origin
        def cookie(body, who=origin('supervisor'), app='foo'):
            headers = {} if who is None else {'Origin': who}
            return a.post('/common/set-host-cookie', app, json=body, headers=headers)
        session = lambda value, age=600: {'name': 'SESSION', 'value': value, 'maxAge': age, 'httpOnly': True}
        for app in ['foo', 'supervisor']:
            with cookie(session(alice), app=app) as reply:
                self.assertEqual(reply.status_code, 200, reply.text)
                self.assertIn('__Host-SESSION=' + alice, reply.headers['Set-Cookie'])
                self.assertIn('HttpOnly', reply.headers['Set-Cookie'])
        for who in [None, origin('foo'), origin('bar'), 'http://evil.example', 'http://supervisor.example']:
            with cookie(session(alice), who=who) as reply:
                self.assertEqual(reply.status_code, 403, who)
                self.assertNotIn('Set-Cookie', reply.headers)
        # The session is set only to a live session of this network; removing it needs none; a
        # cookie of another name is not a session and is set as before
        for value in ['abc.def.ghi', alice[:-4] + 'AAAA', 'x']:
            with cookie(session(value)) as reply:
                self.assertEqual(reply.status_code, 403, value)
                self.assertNotIn('Set-Cookie', reply.headers)
        with cookie(session('', 0)) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('__Host-SESSION=', reply.headers['Set-Cookie'])
            self.assertIn('Max-Age=0', reply.headers['Set-Cookie'])
        with cookie({'name': 'HOSTDB-KEY', 'value': 'anything', 'maxAge': 600, 'httpOnly': False}) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('__Host-HOSTDB-KEY=anything', reply.headers['Set-Cookie'])

        # Without the mode it is the entering page, as before
        with switch(data={k: v for k, v in form.items() if k != 'mode'}) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('data-returning="1"', reply.text)

    @testutil.psinode_test
    def test_entering_page(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home', 'about.html': 'foo about'})
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())
        # (The test's own waiting for a block asks a query without a session,
        # so the gate is open while the chain is being set up.)
        def gate(required):
            with a.put('/identity_gate', service='x-http', json={'required': required}) as reply:
                reply.raise_for_status()
        gate(True)

        # (An origin is believed only when it is secure: https, or a localhost name.)
        origin = lambda service: 'https://%s.%s' % (service, a.hostname)
        visit = dict(NAVIGATE)
        visit['Sec-Fetch-Mode'] = 'navigate'
        def sent_to(path):
            with a.get(path, 'foo', headers=visit, allow_redirects=False) as reply:
                self.assertEqual(reply.status_code, 302, reply.text)
                self.assertEqual(reply.headers['Cache-Control'], 'no-store')
                return reply.headers['Location']

        # The chain as booted has a vault that takes part: Supervisor names Vault, and every
        # set has Supervisor. The entering page, on the app's own host, with the path
        self.assertEqual(sent_to('/about.html?x=1'), '/common/enter?path=/about.html%3Fx%3D1')

        # A vault that takes no part (one from before the entering page: its published site
        # has no frame for it): straight to the sign-in page, as before
        gate(False)
        # (The vault's pages are its PUBLISHED folder: the one its code entry names, which the
        # file store holds. The frame is a file of that folder. `/site` of the vault's files is
        # only where a folder is kept, and changing it publishes nothing: so the frame is taken
        # out there, and the folder that is left is published again as an account publishes
        # its site. The id of the folder kept at `/site` is read from the file store; then, in
        # one transaction, the vault's own setcode.setEntry names that folder (kind 1: the
        # pages; the digest of the id) and ipfs.followEntry makes the file store hold it.)
        import base64
        from psinode import Transaction, Action
        a.push_action('vault', 'ipfs', 'unpin', {'path': '/site/enter.html'})
        with a.get('/@vault/site', 'ipfs') as reply:
            reply.raise_for_status()
            kept = reply.json()
        self.assertNotIn('enter.html', [entry['name'] for entry in kept['entries']])
        # (A folder's id in text, as packages/user/Ipfs/FORMAT.md writes it ("text form", and
        # "Folders"): 59 characters, `b` and then the base32, lower case and not padded, of
        # 01 70 12 20 and the 32 bytes of the digest.)
        raw = base64.b32decode(kept['id'][1:].upper() + '======')
        self.assertEqual((kept['id'][:1], raw[:4], len(raw)), ('b', bytes.fromhex('01701220'), 36), kept['id'])
        a.push_transaction(Transaction(a.get_tapos(), actions=[
            Action('vault', 'setcode', 'setEntry', {'account': 'vault', 'kind': 1, 'hash': raw[4:].hex()}),
            Action('vault', 'ipfs', 'followEntry', {'account': 'vault'})], claims=[]))
        a.wait(new_block())
        gate(True)
        self.assertIn('//supervisor.%s/sign-in.html?app=foo&path=' % a.hostname, sent_to('/about.html?x=1'))

        # The vault's pages as this test reads them, in place of the package's own
        gate(False)
        for path, text in [('/enter.html', 'the frame'), ('/frame.html', 'the own frame'), ('/other.html', 'another page')]:
            a.push_action('vault', 'sites', 'storeSys', {'path': path, 'contentType': 'text/html',
                                                          'contentEncoding': None, 'content': text.encode().hex()})
        # The app's own policy, which must not reach the page (below)
        a.push_action('foo', 'sites', 'setCsp', {'path': '*', 'csp': "default-src *; frame-ancestors *"})
        a.wait(new_block())
        gate(True)

        # With one: the entering page, on the app's own host, with the path
        self.assertEqual(sent_to('/about.html?x=1'), '/common/enter?path=/about.html%3Fx%3D1')
        # ... and only there: the network's bare name is no app's host, and goes to the sign-in page as before
        with a.get('/about.html', headers=visit, allow_redirects=False) as reply:
            self.assertNotIn('/common/enter', reply.headers.get('Location', ''))
        with a.get('/common/enter?path=%2F', headers=visit, allow_redirects=False) as reply:
            self.assertNotEqual(reply.status_code, 200)
        # A target the page would not take as the way back goes to the sign-in page as before
        # (a target of two slashes never reaches the gate: the node makes one of them)
        with a.get('/' + 'a' * 2100, 'foo', headers=visit, allow_redirects=False) as reply:
            self.assertEqual(reply.status_code, 302)
            self.assertIn('/sign-in.html?app=foo', reply.headers['Location'])
        # A page loaded in a frame goes where it went before: the entering page refuses to be framed
        with a.get('/about.html', 'foo', headers=dict(visit, **{'Sec-Fetch-Dest': 'iframe'}), allow_redirects=False) as reply:
            self.assertEqual(reply.status_code, 302)
            self.assertIn('/sign-in.html?app=foo', reply.headers['Location'])
        with a.get('/about.html', 'foo', headers=dict(visit, **{'Sec-Fetch-Dest': 'document'}), allow_redirects=False) as reply:
            self.assertEqual(reply.headers['Location'], '/common/enter?path=/about.html')
        # The vault's entering frame, as a frame's document, loads under an app's page; nothing else of the
        # vault's site does, and no other app's page as a frame
        framed = {'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Mode': 'navigate', 'Sec-Fetch-Dest': 'iframe',
                  'Origin': origin('foo'), 'Referer': origin('foo') + '/common/enter?path=/'}
        gate(False)
        with a.get('/enter.html', 'vault', headers=framed) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.text, 'the frame')
        with a.get('/enter.html', 'vault', headers=dict(framed, **{'Sec-Fetch-Dest': 'script'})) as reply:
            self.assertEqual(reply.status_code, 403)
        with a.get('/index.html', 'foo', headers=dict(framed, Origin=origin('vault'), Referer=origin('vault') + '/')) as reply:
            self.assertEqual(reply.status_code, 403)
        # The vault's own frame, which the supervisor's frame holds: Safari names no source for it when
        # the supervisor's frame is itself under an app's page. As a frame's document it loads, named
        # source or none; as anything else, or any other page of the vault's site, it does not
        unnamed = {'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Mode': 'navigate', 'Sec-Fetch-Dest': 'iframe'}
        for headers in [unnamed, framed]:
            with a.get('/frame.html', 'vault', headers=headers) as reply:
                self.assertEqual(reply.status_code, 200, reply.text)
                self.assertEqual(reply.text, 'the own frame')
        with a.get('/frame.html', 'vault', headers=dict(framed, **{'Sec-Fetch-Dest': 'script', 'Sec-Fetch-Mode': 'no-cors'})) as reply:
            self.assertEqual(reply.status_code, 403)
        with a.get('/frame.html', 'vault', headers=dict(unnamed, **{'Sec-Fetch-Dest': 'image', 'Sec-Fetch-Mode': 'no-cors'})) as reply:
            self.assertEqual(reply.status_code, 403)
        with a.get('/other.html', 'vault', headers=unnamed) as reply:
            self.assertEqual(reply.status_code, 403)
        gate(True)
        # On a port that is not the scheme's own, the page, its policy and the own-host check carry it
        ported = 'foo.%s:8651' % a.hostname
        with a.get('/common/enter?path=/', 'foo', headers=dict(visit, Host=ported)) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('data-root="%s:8651"' % a.hostname, reply.text)
            self.assertIn('frame-src vault.%s:8651 supervisor.%s:8651;' % (a.hostname, a.hostname), reply.headers['Content-Security-Policy'])
        vault_ported = {'Host': 'vault.%s:8651' % a.hostname}
        with a.put('/common/transit/key', 'vault', data='v', headers=dict(vault_ported, Origin='https://vault.%s:8651' % a.hostname)) as reply:
            self.assertEqual(reply.status_code, 204, reply.text)
        with a.put('/common/transit/key', 'vault', data='v', headers=dict(vault_ported, Origin='https://vault.%s' % a.hostname)) as reply:
            self.assertEqual(reply.status_code, 403)
        with a.put('/common/transit/key', 'vault', data='v', headers={'Origin': 'https://vault.%s:8651' % a.hostname}) as reply:
            self.assertEqual(reply.status_code, 403)
        # A request that is not a page load is refused, not redirected
        with a.get('/about.html', 'foo', allow_redirects=False) as reply:
            self.assertEqual(reply.status_code, 401)

        policy = ("default-src 'none'; script-src 'self'; style-src 'self'; frame-src vault.%s supervisor.%s; "
                  "frame-ancestors 'none'; base-uri 'none'; form-action 'none'") % (a.hostname, a.hostname)
        # The app's own policy does not reach the page
        with a.get('/common/enter?path=%2Fabout.html%3Fx%3D1', 'foo', headers=visit) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers['Content-Security-Policy'], policy)
            self.assertEqual(reply.headers['Cache-Control'], 'no-store')
            self.assertNotIn('Set-Cookie', reply.headers)
            self.assertIn('data-app="foo"', reply.text)
            self.assertIn('<html lang="en">', reply.text)
            self.assertIn('role="status"', reply.text)
            self.assertIn('data-root="%s"' % a.hostname, reply.text)
            self.assertIn('data-path="/about.html?x=1"', reply.text)
            self.assertNotIn('data-returning', reply.text)
            self.assertIn('<script src="/common/enter.js"></script>', reply.text)
            self.assertEqual(reply.text.count('<script'), 1)
        with a.get('/common/enter.js', 'foo') as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertTrue(reply.headers['Content-Type'].startswith('text/javascript'))
            self.assertEqual(reply.headers['Cache-Control'], 'no-cache')
            self.assertIn('enter/begin', reply.text)
        # A path that is not on this host is refused; one that needs escaping is escaped
        for bad in ['//evil.example/', '%2F%5Cevil.example', 'http%3A%2F%2Fevil.example', 'about.html', '%2Fa%0Ab']:
            with a.get('/common/enter?path=' + bad, 'foo', headers=visit) as reply:
                self.assertEqual(reply.status_code, 400, bad)
        with a.get('/common/enter?path=%2F%22%3E%3Cscript%3E', 'foo', headers=visit) as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertIn('data-path="/&quot;&gt;&lt;script&gt;"', reply.text)
            self.assertEqual(reply.text.count('<script'), 1)

        # Returning: only the sign-in page says who the visitor is; the NODE sets the session then,
        # and the page, which runs on the app's origin, is never given the token
        form = {'token': 'abc.def.ghi', 'path': '/about.html', 'maxAge': '600'}
        for who in [None, origin('foo'), origin('bar'), 'http://evil.example']:
            headers = {} if who is None else {'Origin': who}
            with a.post('/common/enter', 'foo', data=form, headers=headers) as reply:
                self.assertEqual(reply.status_code, 403, who)
                self.assertNotIn('Set-Cookie', reply.headers)
        with a.post('/common/enter', 'foo', data=form, headers={'Origin': origin('supervisor')}) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers['Content-Security-Policy'], policy)
            self.assertEqual(reply.headers['Cache-Control'], 'no-store')
            self.assertIn('__Host-SESSION=abc.def.ghi', reply.headers['Set-Cookie'])
            self.assertIn('HttpOnly', reply.headers['Set-Cookie'])
            self.assertIn('data-returning="1"', reply.text)
            self.assertNotIn('abc.def.ghi', reply.text)
            self.assertIn('data-path="/about.html"', reply.text)
            self.assertNotIn('data-again', reply.text)
        with a.post('/common/enter', 'foo', data=dict(form, again='1'), headers={'Origin': origin('supervisor')}) as reply:
            self.assertIn('data-again="1"', reply.text)
        for bad in [dict(form, path='//evil.example/'), dict(form, token='a b'), dict(form, maxAge='x'), {'path': '/'}]:
            with a.post('/common/enter', 'foo', data=bad, headers={'Origin': origin('supervisor')}) as reply:
                self.assertEqual(reply.status_code, 400, bad)

        # A value in transit between a host's own page and its own frame: put once, taken once,
        # by that host's pages only, and never any cookie but its own kind
        own = {'Origin': origin('vault')}
        for who in [None, origin('foo'), origin('supervisor'), 'http://evil.example']:
            headers = {} if who is None else {'Origin': who}
            with a.put('/common/transit/key', 'vault', data='sealed', headers=headers) as reply:
                self.assertEqual(reply.status_code, 403, who)
                self.assertNotIn('Set-Cookie', reply.headers)
            with a.post('/common/transit/key/take', 'vault', headers=dict(headers, Cookie='__Host-TRANSIT-key=sealed')) as reply:
                self.assertEqual(reply.status_code, 403, who)
                self.assertNotIn('sealed', reply.text)
        with a.put('/common/transit/key', 'vault', data='sealed-one-time-key', headers=own) as reply:
            self.assertEqual(reply.status_code, 204, reply.text)
            cookie = reply.headers['Set-Cookie']
            self.assertTrue(cookie.startswith('__Host-TRANSIT-key=sealed-one-time-key;'), cookie)
            for attribute in ['Path=/', 'Secure', 'HttpOnly', 'SameSite=Strict', 'Max-Age=120']:
                self.assertIn(attribute, cookie)
        with a.post('/common/transit/key/take', 'vault', headers=dict(own, Cookie='other=1; __Host-TRANSIT-key=sealed-one-time-key')) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.text, 'sealed-one-time-key')
            self.assertEqual(reply.headers['Cache-Control'], 'no-store')
            self.assertIn('__Host-TRANSIT-key=;', reply.headers['Set-Cookie'])
            self.assertIn('Max-Age=0', reply.headers['Set-Cookie'])
        # Nothing there (a browser that took it has none to send)
        with a.post('/common/transit/key/take', 'vault', headers=own) as reply:
            self.assertEqual(reply.status_code, 404)
        # Not a value a cookie carries; not a slot; and the session's cookie is out of reach
        for bad in ['', 'a b', 'x' * 2049, 'a;b']:
            with a.put('/common/transit/key', 'vault', data=bad, headers=own) as reply:
                self.assertEqual(reply.status_code, 400, bad[:10])
        for slot in ['SESSION', 'Key', 'a-b', 'a' * 17, '']:
            with a.put('/common/transit/' + slot, 'vault', data='v', headers=own) as reply:
                self.assertEqual(reply.status_code, 404, slot)
        # A slot reaches its own cookie and no other
        with a.post('/common/transit/session/take', 'vault', headers=dict(own, Cookie='__Host-TRANSIT-key=abc; SESSION=def; __Host-OTHER=ghi')) as reply:
            self.assertEqual(reply.status_code, 404)
            for value in ['abc', 'def', 'ghi']:
                self.assertNotIn(value, reply.text)

        # Slots of a kind, one per app (gofractally/psibase#2390): the one-time public key (read any
        # number of times, half an hour), the sealed keys and the signed sign-in (taken once)
        def slot(method, path, data=None, cookie=None, who=own):
            headers = dict(who)
            if cookie is not None:
                headers['Cookie'] = cookie
            return a.request(method, '/common/transit/' + path, 'vault', data=data, headers=headers)
        for kind, age, most in [('otk', 1800, 256), ('keys', 600, 1024), ('login', 300, 1024)]:
            with slot('PUT', kind + '/tokens', data='v' * most) as reply:
                self.assertEqual(reply.status_code, 204, reply.text)
                cookie = reply.headers['Set-Cookie']
                self.assertTrue(cookie.startswith('__Host-TRANSIT-%s-tokens=%s;' % (kind, 'v' * most)), cookie)
                for part in ['HttpOnly', 'Secure', 'SameSite=Strict', 'Path=/', 'Max-Age=%d' % age]:
                    self.assertIn(part, cookie)
            with slot('PUT', kind + '/tokens', data='v' * (most + 1)) as reply:
                self.assertEqual(reply.status_code, 400, kind)
            with slot('POST', kind + '/tokens/take', cookie='__Host-TRANSIT-%s-tokens=mine; __Host-TRANSIT-%s-www=theirs' % (kind, kind)) as reply:
                self.assertEqual((reply.status_code, reply.text), (200, 'mine'))
                self.assertIn('__Host-TRANSIT-%s-tokens=;' % kind, reply.headers['Set-Cookie'])
                self.assertNotIn('www', reply.headers['Set-Cookie'])
            with slot('POST', kind + '/tokens/take') as reply:
                self.assertEqual(reply.status_code, 404)
            with slot('POST', kind + '/tokens/peek', cookie='__Host-TRANSIT-%s-tokens=mine' % kind) as reply:
                if kind == 'otk':
                    self.assertEqual((reply.status_code, reply.text), (200, 'mine'))
                    self.assertNotIn('Set-Cookie', reply.headers)
                else:
                    self.assertEqual(reply.status_code, 404, kind)
                    self.assertNotIn('mine', reply.text)
            # only this host's own pages
            for who in [{}, {'Origin': origin('foo')}, {'Origin': origin('supervisor')}, {'Origin': 'http://evil.example'}]:
                with slot('PUT', kind + '/tokens', data='v', who=who) as reply:
                    self.assertEqual(reply.status_code, 403, (kind, who))
                    self.assertNotIn('Set-Cookie', reply.headers)
                with slot('POST', kind + '/tokens/take', cookie='__Host-TRANSIT-%s-tokens=mine' % kind, who=who) as reply:
                    self.assertEqual(reply.status_code, 403, (kind, who))
                    self.assertNotIn('mine', reply.text)
        # an app is named as a host spells it; a kind is one of the three
        for bad in ['otk/', 'otk/Tokens', 'otk/a_b', 'otk/' + 'a' * 25, 'other/tokens', 'otk/a/b', 'key/tokens']:
            with slot('PUT', bad, data='v') as reply:
                self.assertEqual(reply.status_code, 404, bad)
        with slot('PUT', 'otk/a-b-9', data='v') as reply:
            self.assertEqual(reply.status_code, 204)
        # What is in transit on a host at once is bounded: the slots ride on every request to it
        full = '; '.join('__Host-TRANSIT-keys-app%d=%s' % (n, 'k' * 1000) for n in range(4))
        with slot('PUT', 'otk/tokens', data='v' * 200, cookie=full) as reply:
            self.assertEqual(reply.status_code, 409, reply.text)
            self.assertNotIn('Set-Cookie', reply.headers)
        with slot('PUT', 'otk/tokens', data='v' * 90, cookie=full) as reply:
            self.assertEqual(reply.status_code, 204, reply.text)
        # ... and replacing a slot counts what it will hold, not what it held
        with slot('PUT', 'keys/app0', data='k' * 1024, cookie=full) as reply:
            self.assertEqual(reply.status_code, 204, reply.text)
        # other cookies of the host are not in transit and are not counted
        with slot('PUT', 'otk/tokens', data='v' * 90, cookie=full + '; __Host-SESSION=' + 's' * 900) as reply:
            self.assertEqual(reply.status_code, 204, reply.text)

        # Signing out leaves nothing of a sign-in in flight on that host
        with a.post('/common/end-session', 'vault', headers={'Origin': origin('supervisor'), 'Cookie': '__Host-TRANSIT-key=abc; __Host-TRANSIT-chosen=def; __Host-TRANSIT-otk-tokens=jkl; __Host-TRANSIT-login-a-b-9=mno; __Host-OTHER=ghi'}) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            cleared = reply.headers['Set-Cookie']
            for name in ['__Host-TRANSIT-key=;', '__Host-TRANSIT-chosen=;', '__Host-TRANSIT-otk-tokens=;', '__Host-TRANSIT-login-a-b-9=;', '__Host-SESSION=;']:
                self.assertIn(name, cleared)
            self.assertNotIn('__Host-OTHER', cleared)

        # ... and only for the supervisor's page or a page of that very host: not another app's page (whose
        # request the browser sends with the cookies, within the site), not another site's form, not a
        # request that names no origin, and not by a GET
        held = '__Host-TRANSIT-key=abc; __Host-SESSION=x'
        for who in [None, origin('foo'), origin('bar'), 'https://evil.example', 'null']:
            headers = {'Cookie': held} if who is None else {'Origin': who, 'Cookie': held}
            with a.post('/common/end-session', 'vault', headers=headers) as reply:
                self.assertEqual(reply.status_code, 403, who)
                self.assertNotIn('Set-Cookie', reply.headers, who)
        with a.get('/common/end-session', 'vault', headers={'Origin': origin('supervisor'), 'Cookie': held}) as reply:
            self.assertNotIn('Set-Cookie', reply.headers)
        # The host's own page ends the host's own session and what is in transit there, and nothing wider
        with a.post('/common/end-session', 'vault', headers={'Origin': origin('vault'), 'Cookie': held}) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            cleared = reply.headers['Set-Cookie']
            self.assertIn('__Host-TRANSIT-key=;', cleared)
            self.assertIn('__Host-SESSION=;', cleared)
            self.assertNotIn('VISITOR', cleared)
        with a.post('/common/end-session', 'vault', headers={'Origin': origin('supervisor'), 'Cookie': held}) as reply:
            self.assertIn('__Secure-VISITOR=;', reply.headers['Set-Cookie'])

        # A session is set for the sign-in page and nobody else: not another app, and not the app's own page
        # (an app's origin is not trusted to say who its visitor is)
        for who in [None, origin('foo'), origin('bar'), origin('vault'), 'http://evil.example']:
            headers = {} if who is None else {'Origin': who}
            with a.post('/common/accept-session', 'foo', data=form, headers=headers) as reply:
                self.assertEqual(reply.status_code, 403, who)
                self.assertNotIn('Set-Cookie', reply.headers)
        with a.post('/common/accept-session', 'foo', data=form, headers={'Origin': origin('supervisor')}) as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertIn('__Host-SESSION=abc.def.ghi', reply.headers['Set-Cookie'])

    # NO SESSION AT A HOST OF THE NODE'S OWN SERVICES (gofractally/psibase#3386).
    # Three doors set a host's session cookie, each for the supervisor's
    # sign-in page alone: POST /common/enter, /common/accept-session and
    # /common/set-host-cookie. They answer at every host that has a server,
    # the hosts of the node's own services among them (x-events, x-peers,
    # x-usage, ...). No page there says who its visitor is by that cookie,
    # and a browser would send it with every request that a page of any app
    # makes of such a host. So no door sets one there. x-admin's host is
    # left as it was: an account listed as an administrator acts by that
    # cookie there. Three cases share what follows.
    def session_doors(self, cluster):
        '''A node, a live session of alice's, and the three doors asked as the supervisor's
        sign-in page asks them: each gives (status, the cookies it set, the text).'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites', 'TestUsers'])
        a.wait(new_block())
        token = Transact(a).login('alice')
        supervisor = {'Origin': 'https://supervisor.%s' % a.hostname}
        def answer(reply):
            with reply:
                return reply.status_code, reply.headers.get('Set-Cookie', ''), reply.text
        def form(more):
            return dict({'token': token, 'path': '/', 'maxAge': '600'}, **more)
        def enter(host, **more):
            return answer(a.post('/common/enter', host, data=form(more), headers=supervisor))
        def accept(host, **more):
            return answer(a.post('/common/accept-session', host, data=form(more), headers=supervisor))
        def set_cookie(host, maxAge=600):
            body = {'name': 'SESSION', 'value': token if maxAge else '', 'maxAge': maxAge, 'httpOnly': True}
            return answer(a.post('/common/set-host-cookie', host, json=body, headers=supervisor))
        return types.SimpleNamespace(a=a, token=token, supervisor=supervisor,
                                     enter=enter, accept=accept, set_cookie=set_cookie)

    @testutil.psinode_test
    def test_no_session_at_a_node_service_host(self, cluster):
        # Fails if a door sets the session at a host of the node's own
        # services: each of the three did. The words tell this refusal from
        # the doors' other refusals.
        #
        # What is asked first is to stay as it is, and fails if the refusal
        # reaches too far: x-admin's host; and an app's host that an operator
        # routes through x-proxy, which the same copy of this code answers as
        # answers the node's own hosts (x-common), and which is an app's host
        # all the same.
        t = self.session_doors(cluster)
        a, doors = t.a, (t.enter, t.accept, t.set_cookie)
        a.install_local(['XProxy'])
        with a.post('/register_server', service='x-http', json={"service": "explorer", "server": "x-proxy"}) as reply:
            reply.raise_for_status()
        for host in ['x-admin', 'explorer']:
            for door in doors:
                status, cookies, text = door(host)
                self.assertEqual(status, 200, (host, door.__name__, text))
                self.assertIn('__Host-SESSION=' + t.token, cookies, (host, door.__name__))
        for host in ['x-events', 'x-peers', 'x-usage']:
            # (The doors are there: this one says so, in its own words, to a
            # request that names no origin.)
            body = {'name': 'SESSION', 'value': t.token, 'maxAge': 600, 'httpOnly': True}
            with a.post('/common/set-host-cookie', host, json=body) as reply:
                self.assertEqual((reply.status_code, reply.text), (403, "Only the supervisor sets a host's cookies"), host)
            for door in doors:
                status, cookies, text = door(host)
                self.assertEqual(status, 403, (host, door.__name__))
                self.assertEqual(text, "No session is set at a host of the node's own services", (host, door.__name__))
                self.assertEqual(cookies, '', (host, door.__name__))
        # THE HOST'S LETTERS. The doors know a host of the node's services
        # by its name as it is written ("x-"). That is enough because x-http
        # reads a host as it is written too: a Host in other letters
        # (X-Events.<network>) names no service, is given to no service, the
        # doors among them, and is answered by x-http itself, which sends
        # the asker on to the network's own name.
        #
        # What x-http is handed, read on the native side of both node
        # programs: the Host as it was written, its port taken off and no
        # letter changed. In the node program written in C++
        # (libraries/psibase_http/handle_request.cpp): `parse_request_target`
        # takes the Host field, `split_port` takes the port off, and that is
        # the request's `data.host`. In the node program written in Rust
        # (rust/node/psinode-http/src/handle_request.rs): the functions of
        # the same two names, and that is the `host` of the request it
        # builds. (A browser writes the name in small letters; these
        # requests are a program's.)
        #
        # Fails if a request whose Host is in other letters reaches a door
        # (any answer but that redirect), or sets a cookie.
        form = {'token': t.token, 'path': '/', 'maxAge': '600'}
        body = {'name': 'SESSION', 'value': t.token, 'maxAge': 600, 'httpOnly': True}
        for written in ['X-Events.' + a.hostname, ('x-events.' + a.hostname).upper()]:
            asked = dict(t.supervisor, Host=written)
            for path, sent in [('/common/enter', {'data': form}), ('/common/accept-session', {'data': form}),
                               ('/common/set-host-cookie', {'json': body})]:
                with a.post(path, 'x-events', headers=asked, allow_redirects=False, **sent) as reply:
                    self.assertEqual(reply.status_code, 302, (written, path, reply.text))
                    self.assertEqual(reply.headers['Location'].split('://', 1)[1], a.hostname + path, (written, path))
                    self.assertNotIn('Set-Cookie', reply.headers, (written, path))

    @testutil.psinode_test
    def test_no_session_at_a_node_service_name_this_node_has_no_service_for(self, cluster):
        # THE DOORS REFUSE BY THE HOST'S NAME, whether or not this node has
        # a service of that name (gofractally/psibase#3386, second reading).
        # A name that begins with "x-" is a name of the node's services, and
        # the chain holds no account so named. Where this node has no
        # service for it (one it has not installed: x-intro is not in a
        # node's first set; or a name nobody has: x-nothing), x-http finds
        # nothing of its own to answer and hands the request to the chain's
        # HTTP service, whose own copy of the doors (common-api) answers
        # /common/ at any well-formed name. That copy set the session: a
        # cookie that would be waiting at the host for a service installed
        # later, or for another node behind the same name that has it.
        #
        # Fails if a door sets the session at such a host: each of the three
        # did, at both names.
        t = self.session_doors(cluster)
        refused = "No session is set at a host of the node's own services"
        set_there = []
        for host in ['x-intro', 'x-nothing']:
            for door in (t.enter, t.accept, t.set_cookie):
                status, cookies, text = door(host)
                if (status, cookies, text) != (403, '', refused):
                    set_there.append((host, door.__name__, status, cookies, text[:80]))
        self.assertEqual(set_there, [])
        # (and what stays answered there, as at every host: a session taken away)
        status, cookies, text = t.set_cookie('x-intro', 0)
        self.assertEqual(status, 200, text)
        self.assertIn('__Host-SESSION=;', cookies)

    @testutil.psinode_test
    def test_visitor_cookie_at_a_node_service_host(self, cluster):
        # What stays answered at every host: the identity that usage is
        # counted under for the whole network's hosts. The form asks for
        # that cookie alone (`visitorOnly`), and no session is set.
        #
        # Fails if the two forms are refused at a host of the node's own
        # services whatever they ask for.
        t = self.session_doors(cluster)
        for host in ['x-events', 'x-admin']:
            for door in (t.enter, t.accept):
                status, cookies, text = door(host, visitorOnly='1')
                self.assertEqual(status, 200, (host, door.__name__, text))
                self.assertIn('__Secure-VISITOR=' + t.token, cookies, (host, door.__name__))
                self.assertNotIn('__Host-SESSION', cookies, (host, door.__name__))

    @testutil.psinode_test
    def test_session_taken_away_at_a_node_service_host(self, cluster):
        # What stays answered at every host: taking a session's cookie away,
        # so that a browser that holds one from before can be rid of it. By
        # the older route with a max age of 0, by signing out, and by either
        # form with a max age of 0 (the cookie is then sent to be dropped).
        #
        # Fails if a door refuses at a host of the node's own services
        # without looking at the max age, or if signing out is refused there.
        t = self.session_doors(cluster)
        host = 'x-events'
        status, cookies, text = t.set_cookie(host, 0)
        self.assertEqual(status, 200, text)
        self.assertIn('__Host-SESSION=;', cookies)
        self.assertIn('Max-Age=0', cookies)
        held = dict(t.supervisor, Cookie='__Host-SESSION=' + t.token)
        with t.a.post('/common/end-session', host, headers=held) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('__Host-SESSION=;', reply.headers['Set-Cookie'])
            self.assertIn('__Secure-VISITOR=;', reply.headers['Set-Cookie'])
        for door in (t.enter, t.accept):
            status, cookies, text = door(host, maxAge='0')
            self.assertEqual(status, 200, (door.__name__, text))
            self.assertIn('__Host-SESSION=' + t.token, cookies, door.__name__)
            # (both cookies of the form: the session's and the visitor's)
            self.assertEqual(cookies.count('Max-Age=0'), 2, (door.__name__, cookies))

    @testutil.psinode_test
    def test_no_session_by_a_redirect_to_a_node_service_host(self, cluster):
        # Another road to the same doors. Any account may have the chain's
        # HTTP service redirect its own host to another name, the name of
        # one of the node's services among them (`setRedirect`). That
        # redirect (307) keeps the method, the body, the path and the query,
        # and is given before /common/ is routed: the sign-in page's form,
        # posted to such an account's host, is sent on to the door of the
        # same path at the node service's host. The door refuses there by
        # whatever road the form came.
        #
        # Fails if a door sets the session at x-events' host for a form that
        # was sent on to it: both did. The redirect is as it was, and is not
        # what is mended.
        t = self.session_doors(cluster)
        a = t.a
        a.push_action('alice', 'http', 'setRedirect', {'destination': 'x-events'})
        a.wait(new_block())
        form = {'token': t.token, 'path': '/', 'maxAge': '600'}
        refused = "No session is set at a host of the node's own services"
        for path in ['/common/enter', '/common/accept-session']:
            with a.post(path, 'alice', data=form, headers=t.supervisor, allow_redirects=False) as reply:
                self.assertEqual(reply.status_code, 307, (path, reply.text))
                self.assertNotIn('Set-Cookie', reply.headers, path)
                sent_on = reply.headers['Location']
            self.assertEqual(sent_on.split('://', 1)[1], 'x-events.%s%s' % (a.hostname, path))
            # A browser that is sent on to another host sends the form again
            # naming no origin ("null", by the Fetch standard; no browser is
            # run here). The door refused that before, as it refuses every
            # form that is not the sign-in page's, and still does.
            with a.post(path, 'x-events', data=form, headers={'Origin': 'null'}) as reply:
                self.assertEqual(reply.status_code, 403, path)
                self.assertNotIn('Set-Cookie', reply.headers, path)
            # The sign-in page does not leave it to the browser: it follows
            # a redirect of the app's name first, and posts the form itself
            # to the host it landed at (resolveAppOrigin, Supervisor/ui/src/
            # sign-in/destination.ts). So: the same form with the same
            # headers, at the address given.
            with a.post(path, 'x-events', data=form, headers=t.supervisor) as reply:
                self.assertEqual(reply.status_code, 403, path)
                self.assertEqual(reply.text, refused, path)
                self.assertNotIn('Set-Cookie', reply.headers, path)

    # A NAME NO ACCOUNT HOLDS (gofractally/psibase#3443). The chain's copy
    # of the doors answers /common/ at a well-formed name under the
    # network's that is not too long for an account's number, whether or
    # not an account of that name exists. A person signed in on the
    # network could so be given a session at <name>.<network> before
    # anybody held the name, and whoever made an account of it later found
    # browsers already entered there as other people's accounts. Two
    # things of the node's:
    #
    #  - GET /common/account-exists?name=<name> says whether an account's
    #    name, as it is written, is that text: the bare JSON true or false.
    #    It is there for a page to ask at its own host before it offers
    #    anything. No page asks it yet: the pages' half of the same issue
    #    follows in its own commits;
    #  - the three doors set no session at a host that reaches them and
    #    whose label no account holds, by that same rule: 404, "No account
    #    holds this host's name". (403 is what the third door answers for a
    #    token that is no session, and the sign-in code of a browser reads
    #    that status so: it drops the token it kept and signs a log-in
    #    anew. This refusal says nothing about the token.)
    #
    # Two names too long for an account's number, which are kept as a hash:
    # such a name is compared as it is written, never by its number.
    LONG_HELD = 'a-name-kept-as-a-hash-1'
    LONG_FREE = 'nobody-holds-this-name-1'

    def make_long_name(self, a):
        '''An account whose name is kept as a hash; and that the two long names are of that kind.'''
        for long_name in (self.LONG_HELD, self.LONG_FREE):
            self.assertEqual(account_to_number(long_name) >> 63, 1, long_name)
        a.push_action('root', 'accounts', 'newNamed', {'name': self.LONG_HELD, 'authService': 'auth-any', 'mode': Accounts.REQUIRE_NEW})
        a.wait(new_block())

    @testutil.psinode_test
    def test_account_exists(self, cluster):
        # Fails if the node does not answer the question (it answered 404:
        # nothing was there), answers it differently at one host than at
        # another, takes a text for an account's name that is not one as it
        # is written, lets a cache keep the answer, or names any page as a
        # reader of it (a page is to ask at its own host).
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites', 'TestUsers'])
        a.wait(new_block())
        self.make_long_name(a)
        # What names a reader of an answer is the Access-Control- family, but
        # for one member. The node stamps every answer that no cache keeps
        # with the block it was read at (Psibase-Block, Psibase-Block-Id),
        # and names those two in Access-Control-Expose-Headers so that a
        # page which may read the answer may read them: that names two
        # headers, and no page. Anything else it exposed is counted.
        stamp = {'psibase-block', 'psibase-block-id'}
        def readers(reply):
            named = sorted(name for name in reply.headers
                           if name.lower().startswith('access-control-') and name.lower() != 'access-control-expose-headers')
            exposed = reply.headers.get('Access-Control-Expose-Headers', '')
            if not {name.strip().lower() for name in exposed.split(',') if name.strip()} <= stamp:
                named.append('Access-Control-Expose-Headers: ' + exposed)
            return named
        def asked(query, host='supervisor', headers={}):
            with a.get('/common/account-exists' + query, host, headers=headers, allow_redirects=False) as reply:
                return reply.status_code, reply.headers.get('Content-Type'), reply.headers.get('Cache-Control'), readers(reply), reply.text
        def answer(value):
            return 200, 'application/json', 'no-store', [], value
        wrong = []
        def expect(value, query, **kw):
            got = asked(query, **kw)
            if got != answer(value):
                wrong.append((query, kw, got[:4], got[4][:60]))
        # The same answer at every host that answers /common/: the sign-in
        # page's and the vault's, an account's with nothing published, a
        # host of the node's own (the node's copy of this code), and a host
        # whose own name no account holds
        for host in ['supervisor', 'vault', 'alice', 'x-admin', 'nobodyhere1']:
            expect('true', '?name=alice', host=host)
            expect('false', '?name=nobodyhere1', host=host)
        # An account with a service, one with none, and one kept as a hash
        for held in ['explorer', 'bob', 'supervisor', self.LONG_HELD]:
            expect('true', '?name=' + held)
        # As it is written: not in other letters, not with anything before
        # or after it, and not by the number of a name that is kept as a
        # hash ("#" and 13 characters)
        literal = number_to_account(account_to_number(self.LONG_HELD))
        self.assertTrue(literal.startswith('#') and len(literal) == 14, literal)
        for free in ['nobodyhere1', self.LONG_FREE, 'Alice', 'ALICE', 'alice%20', '%20alice', 'alice.', 'alic', 'alice1',
                     literal.replace('#', '%23')]:
            expect('false', '?name=' + free)
        # A text that cannot be an account's name is no account's
        for malformed in ['a--b', '-alice', 'alice-', 'al_ice', 'al%2Fice', 'a' * 25, 'a' * 300, '%23', '%2B1']:
            expect('false', '?name=' + malformed)
        # (the name is one field of the query, wherever it stands in it)
        expect('true', '?other=1&name=alice')
        expect('false', '?name=nobodyhere1&other=alice')
        # Whoever asks, no page is named as a reader of the answer: not the
        # host's own page, not the sign-in page asking another host, which
        # the node names as the reader wherever a service says "anyone"
        for origin in ['https://alice.%s' % a.hostname, 'https://supervisor.%s' % a.hostname]:
            expect('true', '?name=alice', host='alice', headers={'Origin': origin})
            expect('false', '?name=nobodyhere1', host='alice', headers={'Origin': origin})
        self.assertEqual(wrong, [])
        # (That look does find a reader where the node names one: the chain's
        # head, asked at the same host by the sign-in page, names that page.)
        sign_in_page = {'Origin': 'https://supervisor.%s' % a.hostname}
        with a.get('/common/tapos/head', 'alice', headers=sign_in_page, allow_redirects=False) as reply:
            self.assertIn('Access-Control-Allow-Origin', readers(reply))
        # No name, or an empty one, is no question: words, which no cache
        # keeps either
        for query in ['', '?', '?name=', '?name=&other=alice', '?other=alice', '?Name=alice']:
            status, content_type, cache, cors, text = asked(query)
            self.assertEqual((status, content_type, cache), (400, 'text/plain', 'no-store'), (query, text))
            self.assertNotIn(text.strip(), ('true', 'false'), query)
            self.assertEqual(cors, [], query)
        # The answer is the chain's as it is now: a name is free until an
        # account is made of it, and held from then on
        self.assertEqual(asked('?name=carolina1'), answer('false'))
        Accounts(a).new_account('carolina1')
        a.wait(new_block())
        self.assertEqual(asked('?name=carolina1'), answer('true'))

    @testutil.psinode_test
    def test_account_exists_on_a_node_with_no_chain(self, cluster):
        # A node with no chain has no accounts to speak of, and does not say
        # "no such account" of any name: a page that read false there would
        # take every name for free.
        #
        # Fails if such a node answers the question at all (200) at a host
        # of its own services: x-admin's and x-http's, the two hosts here
        # at which the node's copy of this code is asked. The other two, an
        # app's host and the bare name, are answered by x-http before any
        # service is asked (302, to x-admin's host) whatever this code does:
        # they say what such a node gives there, and show nothing of the
        # mend. (Not shown failing before the mend: nothing answered the
        # address then.)
        a = cluster.complete(*testutil.generate_names(1))[0]
        for host in ['x-admin', 'x-http', 'alice', None]:
            with a.get('/common/account-exists?name=alice', host, allow_redirects=False) as reply:
                self.assertNotEqual(reply.status_code, 200, (host, reply.text))
                self.assertNotIn(reply.text.strip(), ('true', 'false'), host)

    @testutil.psinode_test
    def test_no_session_at_a_name_no_account_holds(self, cluster):
        # One chain, four steps. Each step is reported under its own name,
        # and a step that fails does not stop the next (subTest). The node's
        # log is printed for a failure that leaves the test, which a step's
        # does not: what a step found is in its own message.
        t = self.session_doors(cluster)
        a, doors = t.a, (t.enter, t.accept, t.set_cookie)
        self.make_long_name(a)
        refused = "No account holds this host's name"
        def entered(host):
            for door in doors:
                status, cookies, text = door(host)
                self.assertEqual(status, 200, (host, door.__name__, text))
                self.assertIn('__Host-SESSION=' + t.token, cookies, (host, door.__name__))
        # (what a door did if it did not refuse so, without the token it
        # was given: its status, the names of the cookies it set, where it
        # sent the visitor, its words)
        def not_refused(host, name, status, headers, text):
            cookies = sorted(set(re.findall('(__(?:Host|Secure)-[A-Za-z0-9-]+)=', headers.get('Set-Cookie', ''))))
            did = (status, cookies, headers.get('Location'), text[:80])
            return [] if did == (404, [], None, refused) else [(host, name) + did]
        def set_at(host):
            found = []
            for door in doors:
                status, cookies, text = door(host)
                found += not_refused(host, door.__name__, status, {'Set-Cookie': cookies}, text)
            return found
        switch = {'token': t.token, 'path': '/', 'maxAge': '600', 'mode': 'switch'}
        held = dict(t.supervisor, Cookie='__Host-SESSION=' + t.token)

        # Fails if a door sets the session at a host whose label no account
        # holds: each of the three did, and the door that switches accounts
        # in place did. The status (404, not the 403 of a token that is no
        # session) and the words tell this refusal from the doors' others.
        #
        # What is asked first is to stay as it is, and fails if the refusal
        # reaches too far: the host of an account with a service, of an
        # account with nothing published, of the sign-in page itself, and of
        # an account whose name is kept as a hash.
        with self.subTest('no session is set'):
            for host in ['explorer', 'alice', 'supervisor', self.LONG_HELD]:
                entered(host)
            set_there = set_at('nobodyhere1') + set_at('carolina1')
            # Switching in place, for a browser that holds a session at such
            # a host from before: the host is not entered as another
            # account, and the visitor is sent nowhere
            with a.post('/common/enter', 'nobodyhere1', data=switch, headers=held, allow_redirects=False) as reply:
                set_there += not_refused('nobodyhere1', 'switch', reply.status_code, reply.headers, reply.text)
            self.assertEqual(set_there, [])

        # A long name nobody holds does not reach the doors at all: the
        # chain's HTTP service finds no account of that spelling behind the
        # number and sends the form on to the front page's host, with no
        # cookie.
        #
        # THIS STEP IS NOT A TEST OF THE MEND. The answer is the HTTP
        # service's and is the same whatever the doors do: the step passed
        # before the mend as it does after. It pins what stands under the
        # mend and under what the documents say of such a host (the doors
        # are not asked there). Fails if the HTTP service comes to answer
        # such a host in any other way.
        with self.subTest('a long name nobody holds does not reach the doors'):
            for path, sent in [('/common/enter', {'data': switch}), ('/common/accept-session', {'data': switch}),
                               ('/common/set-host-cookie', {'json': {'name': 'SESSION', 'value': t.token, 'maxAge': 600, 'httpOnly': True}})]:
                with a.post(path, self.LONG_FREE, headers=t.supervisor, allow_redirects=False, **sent) as reply:
                    self.assertEqual(reply.status_code, 307, (path, reply.text))
                    self.assertNotIn('Set-Cookie', reply.headers, path)

        # The rule is the chain's as it is now: once an account holds the
        # name its host is an account's host, and the others stay refused.
        #
        # Fails if a host stays refused after an account is made of its
        # name, or if making one account opens another name's host.
        with self.subTest('once an account holds the name'):
            Accounts(a).new_account('carolina1')
            a.wait(new_block())
            entered('carolina1')
            self.assertEqual(set_at('nobodyhere1'), [])

        # What stays answered at a host whose label no account holds, as at
        # every host that reaches the doors: taking a session's cookie away
        # (a browser may hold one there from before), by the older route
        # with a max age of 0, by signing out and by either form with a max
        # age of 0; and the identity that usage is counted under, which is
        # the network's and not this host's (`visitorOnly`).
        #
        # A guard: it passed before the mend. Fails if a door refuses at
        # such a host without looking at what it is asked for, or if signing
        # out is refused there. ('nobodyhere1' is nobody's to the end.)
        with self.subTest('a session is taken away'):
            host = 'nobodyhere1'
            status, cookies, text = t.set_cookie(host, 0)
            self.assertEqual(status, 200, text)
            self.assertIn('__Host-SESSION=;', cookies)
            self.assertIn('Max-Age=0', cookies)
            with a.post('/common/end-session', host, headers=held) as reply:
                self.assertEqual(reply.status_code, 200, reply.text)
                self.assertIn('__Host-SESSION=;', reply.headers['Set-Cookie'])
                self.assertIn('__Secure-VISITOR=;', reply.headers['Set-Cookie'])
            for door in (t.enter, t.accept):
                status, cookies, text = door(host, maxAge='0')
                self.assertEqual(status, 200, (door.__name__, text))
                self.assertIn('__Host-SESSION=' + t.token, cookies, door.__name__)
                self.assertEqual(cookies.count('Max-Age=0'), 2, (door.__name__, cookies))
                status, cookies, text = door(host, visitorOnly='1')
                self.assertEqual(status, 200, (door.__name__, text))
                self.assertIn('__Secure-VISITOR=' + t.token, cookies, door.__name__)
                self.assertNotIn('__Host-SESSION', cookies, door.__name__)

    # A VISITOR'S COOKIE THAT STANDS IS LEFT AS IT IS (`ifNoVisitor`;
    # gofractally/psibase#3532). The sign-in page posts the form of the
    # last step of a sign-in to its own host before the person has finished
    # signing in, for the network-wide cookie alone (`visitorOnly`) and with
    # a short max age. A browser may already hold that cookie with a longer
    # life, and the form would replace it. With `ifNoVisitor=1` the route
    # sets the cookie only if this browser has none that stands; where one
    # stands the answer is the same page, and sets nothing.
    #
    # The route is never shown the cookie. The chain's HTTP service tells
    # it whether one stands, by its own reading (the one its gate goes by),
    # in a header that it removes from every request first. A copy of the
    # route that is not told (the node's own, which answers the hosts of
    # the node's services and is not called by that service) refuses the
    # form: it does not set the cookie all the same.
    #
    # One chain; each step is reported under its own name (subTest). The
    # first is asked outside a step, because the others compare with its
    # page.
    @testutil.psinode_test
    def test_accept_session_leaves_a_visitor_cookie_that_stands(self, cluster):
        t = self.session_doors(cluster)
        a = t.a
        transact = Transact(a)
        # bob's sign-in is the visitor this browser has already; the form
        # brings alice's (t.token). A cookie that is set names alice's.
        bobs = transact.login('bob')
        stands = '__Secure-VISITOR=' + bobs
        asked = {'token': t.token, 'path': '/', 'maxAge': '600',
                 'visitorOnly': '1', 'ifNoVisitor': '1'}
        told = 'X-Psibase-Visitor-Stands'
        refused = (400, '', 'Bad sign-in request')
        def ask(form=asked, cookie=None, host='supervisor', more={}):
            '''The form, as the sign-in page posts it: (status, the cookies set, the text)'''
            headers = dict(t.supervisor, **more)
            if cookie is not None:
                headers['Cookie'] = cookie
            with a.post('/common/accept-session', host, data=form, headers=headers) as reply:
                return reply.status_code, reply.headers.get('Set-Cookie', ''), reply.text
        def visitor_set(cookies):
            '''What was set as the visitor's cookie: (its value, its max age), or None'''
            found = re.search(r'__Secure-VISITOR=([^;]*);.*?Max-Age=(\d+)', cookies)
            return found and (found.group(1), found.group(2))
        def said(form):
            return {name: form.get(name) for name in ('visitorOnly', 'ifNoVisitor')}

        # No visitor's cookie on the request: the cookie is set, with the
        # form's max age, and no session with it.
        #
        # A guard: it passed before the route knew the field, which it then
        # passed over. Fails if the route is not told (the form is then
        # refused), or leaves the cookie out where none stands.
        status, cookies, page = ask()
        self.assertEqual(status, 200, page)
        self.assertEqual(visitor_set(cookies), (t.token, '600'), cookies)
        self.assertNotIn('__Host-SESSION', cookies)

        # Fails if the cookie is set where this browser has one that
        # stands, or if the answer differs in its status or its page.
        with self.subTest('a cookie that stands is left as it is'):
            self.assertEqual(ask(cookie=stands), (200, '', page))

        # A cookie that names nobody does not stand, and is replaced: a
        # value that is no token, a token whose signature was changed, and
        # a sign-in that was given up (the same value stood until then).
        #
        # Fails if the route is told of a cookie that is merely there, and
        # not of one that the node reads as somebody.
        with self.subTest('a cookie that names nobody is replaced'):
            given_up = transact.login('bob')
            self.assertEqual(ask(cookie='__Secure-VISITOR=' + given_up), (200, '', page))
            bearer = {'Authorization': 'Bearer ' + given_up}
            with a.post('/logout', 'transact', headers=bearer) as reply:
                reply.raise_for_status()
            for value in ['abc.def.ghi', bobs[:-4] + 'AAAA', given_up]:
                status, cookies, text = ask(cookie='__Secure-VISITOR=' + value)
                self.assertEqual((status, text), (200, page), value[:40])
                self.assertEqual(visitor_set(cookies), (t.token, '600'), value[:40])

        # The field is `1` or it is not there, and it comes with
        # `visitorOnly=1` only: a form that asks for a session is not one
        # that may leave a cookie out. Whether or not a cookie stands.
        #
        # Fails if a form that says anything else is answered as if it had
        # said `1`, or as if it had not asked.
        with self.subTest('what the form may say'):
            no_visitor_only = {k: v for k, v in asked.items() if k != 'visitorOnly'}
            bad = [no_visitor_only, dict(asked, visitorOnly='0')]
            bad += [dict(asked, ifNoVisitor=value) for value in ['0', 'yes', '', 'true', '11']]
            for form in bad:
                for cookie in [None, stands]:
                    self.assertEqual(ask(form, cookie), refused, (said(form), cookie is not None))

        # Only the node says whether a cookie stands. What a request
        # carries under the header's name is removed before the route is
        # asked: "one stands" with no cookie sets the cookie, and "none
        # stands" beside one that stands sets nothing.
        #
        # Fails if a request's own header reaches the route.
        with self.subTest("a request's own header is not believed"):
            status, cookies, text = ask(more={told: '1'})
            self.assertEqual((status, text), (200, page))
            self.assertEqual(visitor_set(cookies), (t.token, '600'), cookies)
            self.assertEqual(ask(cookie=stands, more={told: '0'}), (200, '', page))

        # Without the field the route is as it was: the cookie is set, and
        # one that stands is replaced (a person who signs in to an account
        # is from then on the visitor this browser has).
        #
        # A guard: it passed before. Fails if the route leaves the cookie
        # out because one stands, for a form that did not ask for that.
        with self.subTest('without the field a cookie that stands is replaced'):
            as_before = {k: v for k, v in asked.items() if k != 'ifNoVisitor'}
            status, cookies, text = ask(as_before, stands)
            self.assertEqual((status, text), (200, page))
            self.assertEqual(visitor_set(cookies), (t.token, '600'), cookies)

        # The entering page's post does not take the field. It ignored a
        # field it did not know, so a form that asked there would have had
        # the cookie replaced without a word: it is refused.
        #
        # Fails if /common/enter answers a form with the field as it
        # answers one without it.
        with self.subTest('the entering page refuses the field'):
            for more in [{'ifNoVisitor': '1'}, {'ifNoVisitor': '1', 'visitorOnly': '1'},
                         {'ifNoVisitor': '0'}, {'ifNoVisitor': ''}]:
                self.assertEqual(t.enter('supervisor', **more), refused, more)

        # The node's own copy of the route answers the hosts of the node's
        # services, and x-http calls it with the request as it came: nobody
        # tells it whether a cookie stands, and a header of that name is
        # the client's. So it refuses the form, with or without a cookie,
        # whatever such a header says. (Without the field it sets the
        # cookie there as before: test_visitor_cookie_at_a_node_service_host.)
        #
        # Fails if that copy sets the cookie all the same, leaves it out,
        # or goes by a header that a client sent.
        with self.subTest("the node's own copy is not told, and refuses"):
            for host in ['x-events', 'x-admin']:
                for more in [{}, {told: '0'}, {told: '1'}]:
                    for cookie in [None, stands]:
                        self.assertEqual(ask(cookie=cookie, host=host, more=more), refused,
                                         (host, more, cookie is not None))

        # A 200 TO THE FORM WITH THE FIELD MEANS THAT THIS BROWSER HAS A
        # VISITOR'S COOKIE THAT STANDS once the answer is taken: one stood
        # and nothing was set, or the one that was set stands. The sign-in
        # page goes on only on a 200, and leans on that.
        #
        # So a form with the field and a max age of 0 is refused, whether or
        # not a cookie stands: it asks for nothing. Without the field such a
        # form takes the cookie away, as before.
        #
        # Fails if a form that asks for a cookie with no life is answered
        # 200; the last lines are a guard, and fail if a max age of 0 is
        # refused of a form that did not carry the field.
        with self.subTest('with the field, a max age of 0 asks for nothing'):
            no_max_age = {k: v for k, v in asked.items() if k != 'maxAge'}
            for form in [no_max_age] + [dict(asked, maxAge=value) for value in ['0', '000', '']]:
                for cookie in [None, stands]:
                    self.assertEqual(ask(form, cookie), refused,
                                     (form.get('maxAge'), cookie is not None))
            no_field = {k: v for k, v in dict(asked, maxAge='0').items() if k != 'ifNoVisitor'}
            status, cookies, text = ask(no_field)
            self.assertEqual((status, text), (200, page))
            self.assertEqual(visitor_set(cookies), (t.token, '0'), cookies)

        # And the cookie that is set has to stand. Where none stands the
        # route asks the node, before it sets anything, whether the form's
        # token would stand as a visitor's cookie at this host: the reading
        # the gate goes by, of a request that carries that cookie and
        # nothing else. A token that names nobody is refused, 401, and
        # nothing is set: one whose signature was changed, a sign-in that
        # was given up, and a sign-in that ended when its account's
        # authority was set again. (The last two are each set first, while
        # they stand: that they ended is all that differs.)
        #
        # 401, and not the 403 that a form from another origin than the
        # sign-in page's is answered (two steps on).
        #
        # THE NODE'S SIGN FOR A TOKEN IT PASSED OVER, the header
        # `WWW-Authenticate` with `Bearer error="invalid_token"`, is the
        # node's to write and no service's. The node writes it for the
        # token a request carries AS ITS OWN SESSION, on whatever answer
        # the request gets. So it is on this refusal where the request's
        # own session cookie is the form's token: the cookie is passed
        # over by the same reading that refuses the form.
        #
        # Where a cookie stands the form's token is not asked about: the
        # browser has what the form is for, and the answer is the page.
        #
        # Fails if a token is set that is of a token's form and names
        # nobody; if the refusal has the status of the other origin's; or
        # if the form's token is judged where a cookie stands.
        head, _, signature = t.token.rpartition('.')
        resigned = head + '.' + ('B' if signature[0] == 'A' else 'A') + signature[1:]
        passed_over = 'Bearer error="invalid_token"'
        def challenged(form, more):
            '''The form with these headers beside it: (status, the challenge on the answer)'''
            with a.post('/common/accept-session', 'supervisor', data=form,
                        headers=dict(t.supervisor, **more)) as reply:
                return reply.status_code, reply.headers.get('WWW-Authenticate')
        with self.subTest("a form's token that names nobody is not set"):
            not_ours = (401, '', 'Not a session of this network')
            given_up = transact.login('alice')
            ended = transact.login('bob')
            for token in [given_up, ended]:
                status, cookies, text = ask(dict(asked, token=token))
                self.assertEqual((status, text), (200, page))
                self.assertEqual(visitor_set(cookies), (token, '600'), cookies)
            bearer = {'Authorization': 'Bearer ' + given_up}
            with a.post('/logout', 'transact', headers=bearer) as reply:
                reply.raise_for_status()
            # (every sign-in of bob's ends here, the one in `stands` too)
            a.push_action('bob', 'accounts', 'setAuthServ', {'authService': 'auth-any'})
            a.wait(new_block())
            alices = '__Secure-VISITOR=' + t.token
            for why, token in [('signed by nobody', resigned), ('given up', given_up),
                               ('authority set again', ended)]:
                form = dict(asked, token=token)
                self.assertEqual(ask(form), not_ours, why)
                self.assertEqual(challenged(form, {'Cookie': '__Host-SESSION=' + token}),
                                 (401, passed_over), why)
                self.assertEqual(ask(form, alices), (200, '', page), why)

        # The sign is not this route's, and is no part of its refusal: it
        # comes on a 200 as well. A request whose own session cookie was
        # passed over, with a form whose token stands and no visitor's
        # cookie: the cookie is set, the answer is the page, and the node
        # says of the request's own session what it says on any answer.
        # (The sign-in page takes a 200 whatever it carries.)
        #
        # A guard: it passed before. Fails if the sign is kept off this
        # route's 200, or if a request that carries it is refused.
        with self.subTest("the node's sign for the request's own session, on a 200"):
            own = '__Host-SESSION=' + resigned
            status, cookies, text = ask(cookie=own)
            self.assertEqual((status, text), (200, page))
            self.assertEqual(visitor_set(cookies), (t.token, '600'), cookies)
            self.assertEqual(challenged(asked, {'Cookie': own}), (200, passed_over))

        # A form that did not come from the sign-in page's origin is
        # refused as before, 403, whatever its token is: where the form
        # came from is asked before its token is, so the two refusals stay
        # apart and a page of another origin learns nothing of a token by
        # posting it. And the 403 carries no sign.
        #
        # THE REQUEST CARRIES NO SESSION OF ITS OWN, cookie or bearer: the
        # node puts the sign on whatever answer a request gets whose own
        # bearer was passed over, or whose own session cookie was where
        # the request names no other origin. With neither, a sign on this
        # answer could only be the route's.
        #
        # A guard: it passed before. Fails if the form's token is asked
        # about for a form from another origin, or if the route's refusal
        # of another origin carries the sign.
        with self.subTest('from another origin the form is refused as before'):
            elsewhere = {'Origin': 'https://alice.%s' % a.hostname}
            for why, token in [('a sign-in that stands', t.token), ('signed by nobody', resigned)]:
                form = dict(asked, token=token)
                status, cookies, text = ask(form, more=elsewhere)
                self.assertEqual((status, cookies), (403, ''), (why, text))
                self.assertIn("Sign-in wasn't completed", text, why)
                self.assertEqual(challenged(form, elsewhere), (403, None), why)

    # What a site's configuration row does to a file as served: single-page
    # routing, the site-wide policy, the caching switch and the proxy, alone
    # and together. Content reached through a proxy is served under the
    # configuration of the site it is stored on (gofractally/psibase#2402).
    @testutil.psinode_test
    def test_site_configuration_as_served(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites'])

        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home', 'app.js': 'foo script', 'docs/index.html': 'foo docs'})
        apps.service('bar', data={'about.html': 'bar about', 'app.js': 'bar script'})
        apps.service('baz', data={'deep.html': 'baz deep'})
        apps.service('qux')
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())

        def served(path, account, headers=NAVIGATE):
            with a.get(path, account, headers=headers) as reply:
                return (reply.status_code, reply.text, reply.headers.get('Content-Security-Policy'),
                        reply.headers.get('Cache-Control'), reply.headers.get('ETag'))

        def act(sender, method, data):
            a.push_action(sender, 'sites', method, data)
            a.wait(new_block())

        (status, text, default_policy, cache, etag) = served('/app.js', 'foo')
        self.assertEqual((status, text, cache), (200, 'foo script', 'no-cache'))
        # A site that sets no policy may be framed by itself and by the dock
        self.assertIn(";frame-ancestors 'self' home.%s;" % a.hostname, default_policy)
        self.assertNotIn('{{', default_policy)
        (_, _, _, _, bar_etag) = served('/app.js', 'bar')

        # No configuration row: a directory serves its index, a route is missing, files are cached
        self.assertEqual(served('/docs', 'foo')[:2], (200, 'foo docs'))
        self.assertEqual(served('/docs/', 'foo')[:2], (200, 'foo docs'))
        self.assertPlainNotFound(a.get('/a/route', 'foo', headers=NAVIGATE), '/a/route')
        self.assertEqual(served('/app.js', 'foo', {'If-None-Match': etag})[0], 304)

        # Single-page routing: every route is the index, a static asset is itself
        act('foo', 'enableSpa', {'enable': True})
        self.assertEqual(served('/a/route', 'foo')[:2], (200, 'foo home'))
        self.assertEqual(served('/docs', 'foo')[:2], (200, 'foo home'))
        self.assertEqual(served('/app.js', 'foo')[:2], (200, 'foo script'))
        self.assertEqual(served('/missing.js', 'foo')[0], 404)
        act('foo', 'enableSpa', {'enable': False})
        self.assertPlainNotFound(a.get('/a/route', 'foo', headers=NAVIGATE), '/a/route')

        # The site-wide policy applies to every file without one of its own
        site = "default-src 'self'; frame-ancestors 'none'"
        path = "default-src 'none'"
        act('foo', 'setCsp', {'path': '*', 'csp': site})
        act('foo', 'setCsp', {'path': '/app.js', 'csp': path})
        self.assertEqual(served('/', 'foo')[1:3], ('foo home', site))
        self.assertEqual(served('/docs/', 'foo')[1:3], ('foo docs', site))
        self.assertEqual(served('/app.js', 'foo')[1:3], ('foo script', path))
        # ... and so does it with single-page routing on
        act('foo', 'enableSpa', {'enable': True})
        self.assertEqual(served('/a/route', 'foo')[1:3], ('foo home', site))
        act('foo', 'enableSpa', {'enable': False})
        # ... and not to another site
        self.assertEqual(served('/about.html', 'bar')[1:3], ('bar about', default_policy))

        # With caching off, a held version is not recognised
        act('foo', 'enableCache', {'enable': False})
        self.assertEqual(served('/app.js', 'foo', {'If-None-Match': etag})[:2], (200, 'foo script'))
        self.assertEqual(served('/app.js?v=' + etag[1:-1], 'foo')[3], 'no-cache')
        self.assertEqual(served('/app.js', 'bar', {'If-None-Match': bar_etag})[0], 304)
        act('foo', 'enableCache', {'enable': True})
        self.assertEqual(served('/app.js', 'foo', {'If-None-Match': etag})[0], 304)

        # A proxy: the site's own files first, then the proxy's, then the proxy's proxy's
        act('qux', 'setProxy', {'proxy': 'foo'})
        act('foo', 'setProxy', {'proxy': 'bar'})
        act('bar', 'setProxy', {'proxy': 'baz'})
        self.assertEqual(served('/', 'qux')[:3], (200, 'foo home', site))
        self.assertEqual(served('/app.js', 'qux')[:3], (200, 'foo script', path))
        self.assertEqual(served('/about.html', 'qux')[:3], (200, 'bar about', default_policy))
        self.assertEqual(served('/about.html', 'foo')[:3], (200, 'bar about', default_policy))
        self.assertEqual(served('/deep.html', 'qux')[:3], (200, 'baz deep', default_policy))
        self.assertPlainNotFound(a.get('/nowhere.html', 'qux', headers=NAVIGATE), '/nowhere.html')
        self.assertPlainNotFound(a.get('/nowhere.html', 'baz'), '/nowhere.html')

        # What is found through a proxy is served as the site it is stored on serves it:
        # that site's policy and caching, and its single-page routing
        strict = "default-src 'none'; frame-ancestors 'none'"
        act('bar', 'setCsp', {'path': '*', 'csp': strict})
        act('bar', 'enableCache', {'enable': False})
        self.assertEqual(served('/about.html', 'qux')[:3], (200, 'bar about', strict))
        self.assertEqual(served('/', 'qux')[:3], (200, 'foo home', site))
        self.assertEqual(served('/app.js', 'qux', {'If-None-Match': etag})[0], 304)
        self.assertEqual(served('/about.html', 'bar')[:3], (200, 'bar about', strict))
        (_, _, _, _, about_etag) = served('/about.html', 'bar')
        self.assertEqual(served('/about.html', 'qux', {'If-None-Match': about_etag})[:2], (200, 'bar about'))
        act('bar', 'enableCache', {'enable': True})
        self.assertEqual(served('/about.html', 'qux', {'If-None-Match': about_etag})[0], 304)
        # A route no site in the chain has is missing ...
        self.assertPlainNotFound(a.get('/a/route', 'qux', headers=NAVIGATE), '/a/route')
        # ... until one of them routes as a single page: its index is served, and a
        # file it lacks is still looked for further along
        act('foo', 'enableSpa', {'enable': True})
        self.assertEqual(served('/a/route', 'qux')[:3], (200, 'foo home', site))
        self.assertEqual(served('/about.html', 'qux')[:3], (200, 'bar about', strict))
        self.assertEqual(served('/app.js', 'qux')[:3], (200, 'foo script', path))
        # qux has no files: routing as a single page, its index is missing, and the proxy's is served
        act('qux', 'enableSpa', {'enable': True})
        self.assertEqual(served('/a/route', 'qux')[:3], (200, 'foo home', site))
        self.assertEqual(served('/deep.html', 'qux')[:3], (200, 'baz deep', default_policy))

        # Without the proxy the site is on its own again
        act('qux', 'enableSpa', {'enable': False})
        act('qux', 'clearProxy', {})
        self.assertPlainNotFound(a.get('/about.html', 'qux'), '/about.html')
        self.assertDefaultPage(a.get('/', 'qux', headers=PAGE_LOAD, stream=True), self.defaultPageFile(a))

    def assertResponse(self, response, expected):
        response.raise_for_status()
        self.assertEqual(response.text, expected)

    def defaultPageFile(self, a):
        '''The shared library's default page: the compressed file the package CommonApi carries
        (the set the node booted from), which is what the file store must send, byte for byte.'''
        import os, zipfile
        # The packages are under the build directory, which is the C++ node's own
        # directory and some levels above the Rust node's: the nearest one going up.
        where = os.path.dirname(os.path.abspath(a.executable))
        while True:
            package = os.path.join(where, 'share', 'psibase', 'packages', 'CommonApi.psi')
            above = os.path.dirname(where)
            if os.path.exists(package) or above == where:
                break
            where = above
        with zipfile.ZipFile(package) as archive:
            carried = archive.read('site/common-api/common/default-pages/index.html.br')
        self.assertGreater(len(carried), 100)
        # (stream: the body as sent. Where python has a Brotli module, requests would decode it.)
        with a.get('/common/default-pages/index.html', 'common-api', headers=BROTLI, stream=True) as reply:
            reply.raise_for_status()
            self.assertEqual(reply.headers['Content-Encoding'], 'br')
            self.assertEqual(reply.raw.read(decode_content=False), carried)
        return carried

    def assertDefaultPage(self, response, page):
        self.assertEqual(response.status_code, 404)
        self.assertEqual(response.headers.get('Vary'), 'Accept, Accept-Encoding, Sec-Fetch-Dest')
        self.assertNotIn('ETag', response.headers)
        self.assertEqual(response.headers.get('Content-Encoding'), 'br')
        self.assertEqual(response.raw.read(decode_content=False), page)

    def assertPlainNotFound(self, response, path):
        self.assertEqual(response.status_code, 404)
        self.assertEqual(response.text, "The resource '%s' was not found" % path)

if __name__ == '__main__':
    testutil.main()

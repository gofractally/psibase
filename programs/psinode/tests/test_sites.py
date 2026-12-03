#!/usr/bin/python

from predicates import *
from test_psibase import TestPackage, make_package_repository
import testutil
from services import Transact
import json
import base64
import hashlib
import tempfile
import unittest

DEFAULT_PAGE_MARKER = '/common/default-pages/page.js'
NAVIGATE = {'Accept': 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8'}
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
        for (path, account) in [('/', 'baz'), ('/a/route', 'baz'), ('/page.html', 'baz'), ('/notes.txt', 'baz'), ('/', 'bar'), ('/', 'nosuchacct')]:
            self.assertDefaultPage(a.get(path, account, headers=NAVIGATE))

        # Subresources, fetch(), and CLI clients never get the default page
        for (path, account) in [('/', 'baz'), ('/a/route', 'baz'), ('/plugin.wasm', 'baz'), ('/', 'nosuchacct'), ('/x.wasm', 'nosuchacct')]:
            self.assertPlainNotFound(a.get(path, account), path)
        self.assertPlainNotFound(a.get('/style.css', 'baz', headers=STYLESHEET), '/style.css')
        self.assertPlainNotFound(a.get('/common/nope', 'baz', headers=NAVIGATE), '/common/nope')

        # The default page is served only when the client weighs text/html above text/plain
        for accept in ['TEXT/HTML', 'text/html;q=0.9, text/plain;q=0.5', 'text/plain;q=0.5, text/*;q=0.8, text/html']:
            self.assertDefaultPage(a.get('/', 'baz', headers={'Accept': accept}))
        for accept in [None, '', '*/*', 'text/*', 'text/html;q=0', 'text/html;q=0, */*', 'text/html, text/plain', 'text/plain, text/html;q=0.5', 'text/html;q=0.000, text/*;q=0.1']:
            self.assertPlainNotFound(a.get('/', 'baz', headers={'Accept': accept}), '/')

        # An account's own content takes precedence, and the default page's assets can't conflict with it
        self.assertResponse(a.get('/about.html', 'bar', headers=NAVIGATE), 'bar about')
        self.assertResponse(a.get('/style.css', 'bar'), 'bar css')
        with a.get('/common/default-pages/style.css', 'bar') as reply:
            reply.raise_for_status()
            self.assertNotEqual(reply.text, 'bar css')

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
            self.assertEqual(reply.headers['Vary'], 'Accept-Encoding')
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

        # With the gate on, such a visitor is a signed-out visitor: sent to sign in, or refused, never 500
        with a.put('/identity_gate', service='x-http', json={'required': True}) as reply:
            reply.raise_for_status()
        visit = dict(NAVIGATE)
        visit['Sec-Fetch-Mode'] = 'navigate'
        for value in garbage:
            cookie = {'Cookie': '__Host-SESSION=' + value}
            with a.get('/index.html', 'foo', headers=dict(visit, **cookie), allow_redirects=False) as reply:
                self.assertEqual(reply.status_code, 302, value[:40])
                self.assertIn('/sign-in.html', reply.headers['Location'])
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

    # What an account's apps keep on the node (gofractally/psibase#2376): rows of ciphertext under
    # names the browser made, read and written by the supervisor's page alone, with the session of
    # the app's host, and never by the app's own page
    @testutil.psinode_test
    def test_settings_store(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'Sites', 'TokenUsers'])
        apps = TestPackage('Apps', '1.0.0').depends('Sites')
        apps.service('foo', data={'index.html': 'foo home'})
        apps.service('bar', data={'index.html': 'bar home'})
        with tempfile.TemporaryDirectory() as dir:
            make_package_repository(dir, [apps])
            a.install(['Apps'], sources=[dir])
        a.wait(new_block())
        transact = Transact(a)
        # The supervisor's page attaches the token itself. This host's cookie,
        # which a browser sends for any page that asks, is not the account speaking.
        token = transact.login('alice')
        alice = {'Authorization': 'Bearer ' + token}
        bob = {'Authorization': 'Bearer ' + transact.login('bob')}
        cookie = {'Cookie': '__Host-SESSION=' + token}
        sup = {'Origin': 'https://supervisor.%s' % a.hostname}
        name = lambda n: hashlib.sha256(('name %d' % n).encode()).hexdigest()
        b64 = lambda data: base64.b64encode(data).decode()
        digest = lambda data: hashlib.sha256(data).hexdigest()

        def ask(what, body, app='foo', who=alice, origin=sup):
            return a.post('/common/store/' + what, app, json=body, headers=dict(who, **origin))
        def read(names, scope='app', **kw):
            with ask('read', {'scope': scope, 'names': names}, **kw) as reply:
                self.assertEqual(reply.status_code, 200, reply.text)
                self.assertEqual(reply.headers['Cache-Control'], 'no-store')
                return [None if row['value'] is None else base64.b64decode(row['value']) for row in reply.json()['rows']]
        def write(ops, scope='app', **kw):
            with ask('write', {'scope': scope, 'ops': ops}, **kw) as reply:
                return reply.status_code

        # Nothing there; then written, read back, and only by its own account under its own app
        self.assertEqual(read([name(1), name(2)]), [None, None])
        with ask('read', {'scope': 'app', 'names': [name(1)]}, who=cookie) as reply:
            self.assertEqual(reply.status_code, 401, reply.text)
        self.assertEqual(write([{'name': name(1), 'value': b64(b'sealed one'), 'absent': True}]), 204)
        self.assertEqual(read([name(2), name(1)]), [None, b'sealed one'])
        self.assertEqual(read([name(1)], who=bob), [None])
        self.assertEqual(read([name(1)], app='bar'), [None])
        self.assertEqual(read([name(1)], scope='host'), [None])

        # Who may ask: the supervisor's page with an account's session, nobody else
        for origin in [{}, {'Origin': 'https://foo.%s' % a.hostname}, {'Origin': 'https://bar.%s' % a.hostname},
                       {'Origin': 'http://supervisor.%s' % a.hostname}, {'Origin': 'https://evil.example'}]:
            for what, body in [('read', {'scope': 'app', 'names': [name(1)]}),
                               ('write', {'scope': 'app', 'ops': [{'name': name(1)}]}),
                               ('clear', {'scope': 'app'})]:
                with ask(what, body, origin=origin) as reply:
                    self.assertEqual(reply.status_code, 403, (origin, what))
                    self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
                    self.assertNotIn(b64(b'sealed one'), reply.text)
        with ask('read', {'scope': 'app', 'names': [name(1)]}, who={}) as reply:
            self.assertEqual(reply.status_code, 401)
        self.assertEqual(read([name(1)]), [b'sealed one'])
        # ... and it is told so in a way its page can read; no credentials, the token is attached by hand
        with ask('read', {'scope': 'app', 'names': [name(1)]}) as reply:
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], sup['Origin'])
            self.assertNotIn('Access-Control-Allow-Credentials', reply.headers)
        with a.request('OPTIONS', '/common/store/write', 'foo', headers=dict(sup, **{'Access-Control-Request-Method': 'POST', 'Access-Control-Request-Headers': 'content-type'})) as reply:
            self.assertEqual(reply.status_code // 100, 2, reply.text)
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], sup['Origin'])
            self.assertIn('authorization', reply.headers['Access-Control-Allow-Headers'])

        # A change that does not find what it expects writes nothing of its batch
        self.assertEqual(write([{'name': name(2), 'value': b64(b'two')},
                                {'name': name(1), 'value': b64(b'one again'), 'expected': digest(b'not it')}]), 409)
        self.assertEqual(write([{'name': name(2), 'value': b64(b'two')},
                                {'name': name(1), 'value': b64(b'one again'), 'absent': True}]), 409)
        self.assertEqual(read([name(1), name(2)]), [b'sealed one', None])
        self.assertEqual(write([{'name': name(2), 'value': b64(b'two'), 'absent': True},
                                {'name': name(1), 'value': b64(b'one again'), 'expected': digest(b'sealed one')}]), 204)
        self.assertEqual(read([name(1), name(2)]), [b'one again', b'two'])
        # Removed: with what was expected, or without a word
        self.assertEqual(write([{'name': name(2), 'expected': digest(b'other')}]), 409)
        self.assertEqual(write([{'name': name(2), 'expected': digest(b'two')}]), 204)
        self.assertEqual(write([{'name': name(2)}]), 204)
        self.assertEqual(read([name(1), name(2)]), [b'one again', None])

        # The supervisor's own records are the account's from every app's host; an app's are that app's
        self.assertEqual(write([{'name': name(9), 'value': b64(b'who is entered')}], scope='host'), 204)
        self.assertEqual(read([name(9)], scope='host', app='bar'), [b'who is entered'])
        self.assertEqual(read([name(9)], scope='host', who=bob), [None])
        self.assertEqual(read([name(9)]), [None])

        # Not a request: refused whole
        for body in [{'scope': 'app'}, {'scope': 'other', 'names': [name(1)]}, {'scope': 'app', 'names': []},
                     {'scope': 'app', 'names': [name(n) for n in range(17)]}, {'scope': 'app', 'names': ['ab']},
                     {'scope': 'app', 'names': [name(1).upper()]}]:
            with ask('read', body) as reply:
                self.assertEqual(reply.status_code, 400, body)
        for ops in [[{'name': 'zz'}], [{'name': name(1), 'value': 'not base64!'}],
                    [{'name': name(1), 'value': b64(b'a'), 'expected': 'short'}],
                    [{'name': name(1), 'value': b64(b'a'), 'expected': digest(b'x'), 'absent': True}],
                    [{'name': name(1), 'value': b64(b'a')}, {'name': name(1), 'value': b64(b'b')}]]:
            self.assertEqual(write(ops), 400, ops)
        with a.post('/common/store/read', 'foo', data='{}', headers=dict(alice, **sup, **{'Content-Type': 'text/plain'})) as reply:
            self.assertEqual(reply.status_code, 415)

        # Bounds: a value, and what an account keeps under one app; over either, nothing is written
        self.assertEqual(write([{'name': name(3), 'value': b64(b'x' * (100 * 1024 + 29))}]), 413)
        big = b'y' * (100 * 1024)
        for n in range(10, 20):
            self.assertEqual(write([{'name': name(n), 'value': b64(big)}]), 204, n)
        self.assertEqual(write([{'name': name(20), 'value': b64(big)}]), 413)
        self.assertEqual(read([name(20), name(19)]), [None, big])
        # Replacing a row with one of its size is not growth
        self.assertEqual(write([{'name': name(19), 'value': b64(b'z' * (100 * 1024))}]), 204)

        # Signing out of an app clears what the account kept under it, and nothing else
        with ask('clear', {'scope': 'host'}) as reply:
            self.assertEqual(reply.status_code, 400)
        with ask('clear', {'scope': 'app'}) as reply:
            self.assertEqual(reply.status_code, 204)
        self.assertEqual(read([name(1), name(19)]), [None, None])
        self.assertEqual(read([name(9)], scope='host'), [b'who is entered'])
        self.assertEqual(write([{'name': name(20), 'value': b64(big)}]), 204)

    @testutil.psinode_test
    def test_tokens_transfer_prompt(self, cluster):
        # An app's transfer is confirmed on a page of the tokens site, shown by the supervisor
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['DevDefault'])
        a.wait(new_block())
        for path in ['/plugin/web/prompt/transfer', '/plugin/web/prompt/transfer/index.html']:
            with a.get(path, 'tokens') as reply:
                reply.raise_for_status()
                self.assertIn('wallet-assets/transfer.mjs', reply.text)
                policy = reply.headers['Content-Security-Policy']
                self.assertRegex(policy, r"frame-ancestors 'self' supervisor\.[^;{]+;", path)
        for path in ['/wallet-assets/transfer.mjs', '/wallet-assets/transfer.css', '/wallet-assets/common-lib.js']:
            with a.get(path, 'tokens') as reply:
                reply.raise_for_status()

    def assertResponse(self, response, expected):
        response.raise_for_status()
        self.assertEqual(response.text, expected)

    def assertDefaultPage(self, response):
        self.assertEqual(response.status_code, 404)
        self.assertEqual(response.headers.get('Vary'), 'Accept, Accept-Encoding')
        self.assertNotIn('ETag', response.headers)
        self.assertIn(DEFAULT_PAGE_MARKER, response.text)

    def assertPlainNotFound(self, response, path):
        self.assertEqual(response.status_code, 404)
        self.assertEqual(response.text, "The resource '%s' was not found" % path)

if __name__ == '__main__':
    testutil.main()

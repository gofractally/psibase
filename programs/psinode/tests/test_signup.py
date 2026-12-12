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
import re
import threading
import time
from hashlib import sha256
from predicates import new_block
from psinode import PrivateKey

SPONSOR = 'sponsor1'
WAITING = 'Waiting for the network to confirm'
# (`img-src data:`: the pages' own empty icon; XSignup.cpp, `pagePolicy`.)
POLICY = ("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src data:; "
          "form-action 'none'; frame-ancestors 'none'; base-uri 'none'")

class StandInProvider:
    '''A sign-in provider on this machine: a token for a code, and who the token is.
    The code 'refused' gets no token and the code 'slow' no answer for a long while; any other
    code is the visitor's id.'''
    def __init__(self):
        from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
        from urllib.parse import parse_qs
        provider = self
        self.asked = []
        class Handler(BaseHTTPRequestHandler):
            def answer(self, status, body):
                data = json.dumps(body).encode()
                self.send_response(status)
                self.send_header('Content-Type', 'application/json')
                self.send_header('Content-Length', str(len(data)))
                self.end_headers()
                self.wfile.write(data)
            def do_POST(self):
                form = parse_qs(self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode())
                provider.asked.append(form)
                code = form.get('code', [''])[0]
                if code == 'slow':
                    time.sleep(40)
                if code == 'refused':
                    self.answer(400, {'error': 'invalid_grant'})
                else:
                    self.answer(200, {'access_token': 'token-' + code})
            def do_GET(self):
                token = self.headers.get('Authorization', '').removeprefix('Bearer token-')
                self.answer(200, {'id': token, 'login': 'octo-' + token})
            def log_message(self, *args):
                pass
        self.server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        self.url = 'http://127.0.0.1:%d' % self.server.server_address[1]
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
    def config(self):
        return {'name': 'standin', 'label': 'Stand-in', 'client_id': 'cid', 'client_secret': 'sec',
                'authorize_url': self.url + '/authorize', 'token_url': self.url + '/token', 'user_url': self.url + '/user',
                'scope': 'who', 'id_field': 'id', 'handle_field': 'login', 'token_auth': 'post'}
    def close(self):
        self.server.shutdown()
        self.server.server_close()

def lines_of(reply):
    '''The lines of a finalise answer'''
    assert reply.status_code == 200, '%d %s' % (reply.status_code, reply.text)
    assert reply.headers['Content-Type'] == 'application/x-ndjson', reply.headers['Content-Type']
    assert reply.text.endswith('\n'), reply.text
    return [json.loads(line) for line in reply.text.splitlines()]

# The cookie of a ticket, as the service sets it for the browser the ticket is issued to
TICKET_COOKIE = r'^__Host-SIGNUP-T-[0-9a-f]{8}=[A-Za-z0-9_-]{43}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=(3600|3599)$'

def cookies_of(reply):
    '''Every cookie a reply sets, as it sets it'''
    return reply.raw.headers.getlist('Set-Cookie')

class Browser:
    '''The cookies of tickets one browser was given: these tests send none unless they say so'''
    def __init__(self):
        self.held = {}
    def keep(self, ticket, reply):
        '''Takes the cookie the reply sets for the ticket, and returns it as it was set'''
        given = [c for c in cookies_of(reply) if c.startswith('__Host-SIGNUP-T-')]
        assert len(given) == 1, cookies_of(reply)
        assert re.match(TICKET_COOKIE, given[0]), given[0]
        assert given[0].startswith('__Host-SIGNUP-T-' + sha256(ticket.encode()).hexdigest()[:8] + '='), given[0]
        self.held[ticket] = given[0].split(';')[0]
        return given[0]
    def shows(self, ticket, headers):
        '''The headers, with the cookie held for the ticket'''
        if ticket in self.held:
            return dict(headers, Cookie=self.held[ticket])
        return dict(headers)

class Guest:
    '''A passkey guest: a key, and the session transact gives for it'''
    def __init__(self, node, browser=None):
        self.node = node
        self.browser = browser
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
            ticket = reply.json()['ticket']
            if self.browser is not None:
                self.browser.keep(ticket, reply)
            return ticket
    def accounts(self):
        with self.node.get('/status', 'x-signup', headers=self.auth) as reply:
            reply.raise_for_status()
            return reply.json()['accounts']

class TestSignup(unittest.TestCase):
    @testutil.psinode_test
    def test_finalise(self, cluster):
        a = cluster.complete(*testutil.generate_names(1))[0]
        vault = {'Origin': 'https://vault.%s' % a.hostname}
        browser = Browser()

        def finalise(body, timeout=60, headers=vault, browser=browser):
            return a.post('/finalise', 'x-signup', json=body, headers=browser.shows(body['ticket'], headers), timeout=timeout)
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
        guest = Guest(a, browser)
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
                self.assertNotIn('Access-Control-Allow-Credentials', reply.headers)
            asking = dict(headers, **{'Access-Control-Request-Method': 'POST', 'Access-Control-Request-Headers': 'content-type'})
            with a.request('OPTIONS', '/finalise', 'x-signup', headers=asking) as reply:
                self.assertEqual(reply.status_code, 403, origin)
                self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
                self.assertNotIn('Access-Control-Allow-Credentials', reply.headers)
        asking = dict(vault, **{'Access-Control-Request-Method': 'POST', 'Access-Control-Request-Headers': 'content-type'})
        with a.request('OPTIONS', '/finalise', 'x-signup', headers=asking) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], vault['Origin'])
            self.assertEqual(reply.headers['Access-Control-Allow-Methods'], 'POST')
            self.assertEqual(reply.headers['Access-Control-Allow-Headers'].lower(), 'content-type')
            # The vault's page asks with the ticket's cookie: the origin by name, and credentials
            self.assertEqual(reply.headers['Access-Control-Allow-Credentials'], 'true')
        ported = {'Host': 'x-signup.%s:8651' % a.hostname}
        with a.request('OPTIONS', '/finalise', 'x-signup', headers=dict(ported, Origin='https://vault.%s:8651' % a.hostname)) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], 'https://vault.%s:8651' % a.hostname)
        with a.request('OPTIONS', '/finalise', 'x-signup', headers=dict(ported, **vault)) as reply:
            self.assertEqual(reply.status_code, 403)
        with a.post('/finalise', 'x-signup', data='nonsense', headers=dict(vault, **{'Content-Type': 'application/json'})) as reply:
            self.assertEqual(reply.status_code, 400)
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], vault['Origin'])

        # The ticket counts only in the browser it was issued to: without its cookie, or with
        # another ticket's, nothing is created and nothing is said of it
        other = Guest(a, browser)
        other.link()
        other_ticket = other.ticket()
        for cookie in [None, browser.held[other_ticket], browser.held[ticket].split('=')[0] + '=' + browser.held[other_ticket].split('=')[1]]:
            headers = dict(vault) if cookie is None else dict(vault, Cookie=cookie)
            for asked in [body, {'ticket': ticket}]:
                with finalise(asked, headers=headers, browser=Browser()) as reply:
                    self.assertEqual([line['code'] for line in lines_of(reply)], ['other-browser'], cookie)
                    self.assertEqual(reply.headers['Access-Control-Allow-Origin'], vault['Origin'])
                    self.assertEqual(reply.headers['Access-Control-Allow-Credentials'], 'true')
                    self.assertEqual(cookies_of(reply), [])
        with a.get('/check_name?name=arrival001', 'x-signup') as reply:
            self.assertFalse(reply.json()['taken'])

        # The account is created by the node: nothing is pushed from here.
        # The request is held until the account exists, which takes a block or two.
        start = time.monotonic()
        with finalise(body) as reply:
            elapsed = time.monotonic() - start
            lines = lines_of(reply)
            print('created in %g s: %s' % (elapsed, lines))
            self.assertEqual(lines, [{'status': WAITING}, {'created': True, 'account': 'arrival001'}])
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], vault['Origin'])
            self.assertEqual(reply.headers['Cache-Control'], 'no-store')
            self.assertEqual(reply.headers['Access-Control-Allow-Credentials'], 'true')
            self.assertLess(elapsed, 15)
        self.assertEqual(guest.accounts(), ['arrival001'])
        # Asking again, with the same body, the ticket alone, or another name: the same result
        for again in [body, {'ticket': ticket}, dict(keys(), ticket=ticket, name='arrival002')]:
            with finalise(again) as reply:
                self.assertEqual(lines_of(reply), [{'created': True, 'account': 'arrival001'}])
        with a.get('/check_name?name=arrival002', 'x-signup') as reply:
            self.assertFalse(reply.json()['taken'])

        # Several requests for one ticket at once wait together and are all answered
        guest = Guest(a, browser)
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
        rivals = [Guest(a, browser), Guest(a, browser)]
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
            # The service awaits a creation for 18 seconds: the 8 its
            # transaction may live after the head block it was made on,
            # and 10 more (XSignup.cpp, finaliseAwait)
            self.assertGreater(waited, 17)
            self.assertLess(waited, 45)
            # The ticket lives on: with another name it makes its account
            loser = 1 - winners[0]
            with finalise(dict(keys(), ticket=tickets[loser], name='contested2')) as reply:
                self.assertEqual(lines_of(reply)[-1], {'created': True, 'account': 'contested2'})
        self.assertEqual(rivals[winners[0]].accounts(), ['contested1'])

        # A client that goes away while its request is held costs the node nothing it notices
        guest = Guest(a, browser)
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

    @testutil.psinode_test
    def test_own_pages(self, cluster):
        '''The whole new path: the service's pages, /begin, the provider's round trip, the name page's
        question, and the vault's finalise'''
        a = cluster.complete(*testutil.generate_names(1))[0]
        own = {'Origin': 'https://x-signup.%s' % a.hostname}
        vault = {'Origin': 'https://vault.%s' % a.hostname}
        browser = Browser()
        def pages():
            for path in ['/', '/name', '/?app=homepage&path=%2F', '/name?ticket=abc']:
                with a.get(path, 'x-signup') as reply:
                    self.assertEqual(reply.status_code, 200, path)
                    self.assertTrue(reply.headers['Content-Type'].startswith('text/html'), reply.headers['Content-Type'])
                    self.assertEqual(reply.headers['Content-Security-Policy'], POLICY)
                    self.assertEqual(reply.headers['Referrer-Policy'], 'no-referrer')
                    self.assertEqual(reply.headers['Cache-Control'], 'no-cache')
                    self.assertIn('/signup.css', reply.text)
                    self.assertIn('/name.js' if path.startswith('/name') else '/how.js', reply.text)
            for (path, kind) in [('/how.js', 'text/javascript'), ('/name.js', 'text/javascript'),
                                 ('/common.js', 'text/javascript'), ('/signup.css', 'text/css')]:
                with a.get(path, 'x-signup') as reply:
                    self.assertEqual(reply.status_code, 200, path)
                    self.assertTrue(reply.headers['Content-Type'].startswith(kind), reply.headers['Content-Type'])
                    self.assertEqual(reply.headers['Referrer-Policy'], 'no-referrer')
                    self.assertGreater(len(reply.content), 100)
        def begin(provider, app='homepage', path='/welcome?from=menu', headers=own):
            return a.post('/begin', 'x-signup', json={'provider': provider, 'app': app, 'path': path}, headers=headers)
        def info(ticket, headers=own, browser=browser):
            return a.post('/ticket/info', 'x-signup', json={'ticket': ticket}, headers=browser.shows(ticket, headers))
        def finalise(ticket, name, browser=browser):
            body = {'ticket': ticket, 'name': name,
                    'owner': {'key': PrivateKey().spki_der().hex(), 'seq': 1},
                    'active': {'key': PrivateKey().spki_der().hex(), 'seq': 2}}
            with a.post('/finalise', 'x-signup', json=body, headers=browser.shows(ticket, vault), timeout=60) as reply:
                return lines_of(reply)
        def name_page(ticket, cookie=None):
            headers = {} if cookie is None else {'Cookie': cookie}
            return a.get('/name?ticket=' + ticket, 'x-signup', headers=headers, allow_redirects=False)

        # The pages are the service's own: a node has them before it has a chain
        pages()
        with begin('dev') as reply:
            self.assertEqual(reply.status_code, 403, reply.text)
            self.assertIn('not creating accounts', reply.json()['error'])

        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        provider = StandInProvider()
        with a.put('/config', 'x-signup', json={'open': True, 'sponsor': SPONSOR, 'dev_provider': True, 'providers': [provider.config()]}) as reply:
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
        pages()
        # What the first page reads
        with a.get('/status', 'x-signup') as reply:
            status = reply.json()
            self.assertTrue(status['open'])
            self.assertIn({'name': 'standin', 'label': 'Stand-in'}, status['providers'])

        # The development provider: begun, verified at once, named, finalised by the vault's page
        with begin('dev') as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            begun = reply.json()
            self.assertIsNone(begun['url'])
            # The ticket is issued to this browser: its cookie, and no other
            self.assertEqual(cookies_of(reply), [browser.keep(begun['ticket'], reply)])
            self.assertNotIn(browser.held[begun['ticket']].split('=')[1], reply.text)
        ticket = begun['ticket']
        with info(ticket) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertEqual(reply.json(), {'state': 'verified', 'handle': 'developer', 'provider': 'Development sign-in (no identity check)',
                                            'app': 'homepage', 'path': '/welcome?from=menu', 'account': None})
        with a.get('/check_name?name=ownpage001', 'x-signup') as reply:
            self.assertTrue(reply.json()['ok'])
        self.assertEqual(finalise(ticket, 'ownpage001'), [{'status': WAITING}, {'created': True, 'account': 'ownpage001'}])
        with info(ticket) as reply:
            told = reply.json()
            self.assertEqual((told['state'], told['account'], told['app']), ('created', 'ownpage001', 'homepage'))

        # Only this host's own pages ask; and only for an app, a page of it, a way this node offers
        for headers in [{}, vault, {'Origin': 'https://supervisor.%s' % a.hostname}]:
            with begin('dev', headers=headers) as reply:
                self.assertEqual(reply.status_code, 403)
            with info(ticket, headers=headers) as reply:
                self.assertEqual(reply.status_code, 403)
        for (app, path) in [('Home', '/'), ('homepage', '//evil.example/'), ('homepage', 'welcome')]:
            with begin('dev', app, path) as reply:
                self.assertEqual(reply.status_code, 400, (app, path))
        with begin('nobody') as reply:
            self.assertEqual(reply.status_code, 404)
        with info('A' * 43) as reply:
            self.assertEqual(reply.status_code, 404)

        # A provider with pages of its own: the ticket rides the round trip
        def round_trip(code):
            with begin('standin') as reply:
                self.assertEqual(reply.status_code, 200, reply.text)
                begun = reply.json()
                # Two cookies: the round trip's, and the ticket's
                (given, issued) = cookies_of(reply)
                self.assertEqual(issued, browser.keep(begun['ticket'], reply))
            self.assertTrue(begun['url'].startswith(provider.url + '/authorize?'), begun['url'])
            self.assertNotIn(begun['ticket'], begun['url'])
            state = begun['url'].split('&state=')[1].split('&')[0]
            with info(begun['ticket']) as reply:
                self.assertEqual(reply.json()['state'], 'started')
            # The browser that began was given a cookie for this host; the way back counts only with it
            self.assertRegex(given, r'^__Host-SIGNUP-[0-9a-f]{8}=[A-Za-z0-9_-]{43}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=600$')
            cookie = given.split(';')[0]
            query = 'error=access_denied' if code is None else 'code=' + code
            asked = len(provider.asked)
            for stranger in [{}, {'Cookie': cookie.split('=')[0] + '=' + 'A' * 43}]:
                with a.get('/oauth/callback?%s&state=%s' % (query, state), 'x-signup', headers=stranger, allow_redirects=False) as reply:
                    self.assertEqual(reply.status_code, 303, reply.text)
                    self.assertEqual(reply.headers['Location'], back + 'other-browser')
            self.assertEqual(len(provider.asked), asked)
            with a.get('/oauth/callback?%s&state=%s' % (query, state), 'x-signup', headers={'Cookie': cookie}, allow_redirects=False, timeout=30) as reply:
                self.assertEqual(reply.status_code, 303, reply.text)
                self.assertEqual(reply.headers['Set-Cookie'], cookie.split('=')[0] + '=; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age=0')
                location = reply.headers['Location']
            # Used: coming again goes to the first page
            with a.get('/oauth/callback?%s&state=%s' % (query, state), 'x-signup', headers={'Cookie': cookie}, allow_redirects=False) as reply:
                self.assertEqual(reply.headers['Location'], back + 'unknown')
            return (begun['ticket'], location)
        back = '/?app=homepage&path=%2Fwelcome%3Ffrom%3Dmenu&provider_error='
        (ticket, location) = round_trip('visitor7')
        self.assertEqual(location, '/name?ticket=' + ticket)
        self.assertEqual(provider.asked[-1]['code'], ['visitor7'])
        # The ticket is in the address; what makes it count is not. A browser that is handed the
        # address (with no cookie, or with the cookie of a sign-up of its own) is sent to the
        # first page, is told nothing, and creates nothing.
        held = browser.held[ticket]
        self.assertNotIn(held.split('=')[1], location)
        with begin('dev') as reply:
            mine = reply.json()['ticket']
            browser.keep(mine, reply)
        stranger = Browser()
        for cookie in [None, browser.held[mine], held.split('=')[0] + '=' + browser.held[mine].split('=')[1]]:
            with name_page(ticket, cookie) as reply:
                self.assertEqual(reply.status_code, 303, cookie)
                self.assertEqual(reply.headers['Location'], back + 'other-browser')
                self.assertEqual(cookies_of(reply), [])
            headers = {} if cookie is None else {'Cookie': cookie}
            with info(ticket, headers=dict(own, **headers), browser=stranger) as reply:
                self.assertEqual(reply.status_code, 403, cookie)
                self.assertEqual(reply.json()['code'], 'other-browser')
                self.assertNotIn('octo-visitor7', reply.text)
                self.assertEqual(cookies_of(reply), [])
            with a.post('/finalise', 'x-signup', json={'ticket': ticket, 'name': 'handed0001',
                        'owner': {'key': PrivateKey().spki_der().hex(), 'seq': 1},
                        'active': {'key': PrivateKey().spki_der().hex(), 'seq': 2}}, headers=dict(vault, **headers)) as reply:
                self.assertEqual([line['code'] for line in lines_of(reply)], ['other-browser'], cookie)
                self.assertEqual(reply.headers['Access-Control-Allow-Origin'], vault['Origin'])
                self.assertEqual(reply.headers['Access-Control-Allow-Credentials'], 'true')
        with a.get('/check_name?name=handed0001', 'x-signup') as reply:
            self.assertFalse(reply.json()['taken'])
        # In the browser that began it is the page, and the cookie is set again as it was
        with name_page(ticket, held) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('/name.js', reply.text)
            self.assertNotIn(held.split('=')[1], reply.text)
            (again,) = cookies_of(reply)
            self.assertRegex(again, TICKET_COOKIE)
            self.assertEqual(again.split(';')[0], held)
        with info(ticket) as reply:
            self.assertEqual(reply.json(), {'state': 'verified', 'handle': 'octo-visitor7', 'provider': 'Stand-in',
                                            'app': 'homepage', 'path': '/welcome?from=menu', 'account': None})
        self.assertEqual(finalise(ticket, 'ownpage002')[-1], {'created': True, 'account': 'ownpage002'})
        # The same person again: that sign-in has an account
        (ticket, location) = round_trip('visitor7')
        self.assertEqual(location, back + 'has-account')
        with info(ticket) as reply:
            self.assertEqual(reply.json()['state'], 'started')
        self.assertEqual(finalise(ticket, 'ownpage003')[-1]['code'], 'not-verified')
        with a.get('/oauth/callback?code=abc&state=' + 'a' * 64, 'x-signup', allow_redirects=False) as reply:
            self.assertEqual(reply.status_code, 303)
            self.assertEqual(reply.headers['Location'], '/?provider_error=unknown')
        # The visitor said no; the provider said no
        self.assertEqual(round_trip(None)[1], back + 'cancelled')
        self.assertEqual(round_trip('refused')[1], back + 'timeout')
        # The provider does not answer: it is waited for 15 seconds
        begun = time.monotonic()
        self.assertEqual(round_trip('slow')[1], back + 'timeout')
        waited = time.monotonic() - begun
        print('gave up on the provider after %g s' % waited)
        self.assertGreater(waited, 10)
        self.assertLess(waited, 25)
        # The provider cannot be reached
        provider.close()
        self.assertEqual(round_trip('visitor8')[1], back + 'timeout')

if __name__ == '__main__':
    testutil.main()

#!/usr/bin/python

# x-signup's own pages and the provider's round trip on a running node
# (gofractally/psibase#2390, #2532): the service's pages, /begin, the way
# back from a provider that has pages of its own, the page that asks for the
# invite, and /invite as far as a chain that names no billing service takes
# it. The service's own test (packages/local/XSignup/test) covers the rules,
# on a chain that names none either; this covers what only a node has:
# requests to a provider outside, timers, and a request that is held open.

import testutil
import unittest
import json
import re
import threading
import time
from hashlib import sha256
from predicates import new_block
from psinode import PrivateKey

INVITER = 'signupsvc'
# (`img-src data:`: the pages' own empty icon; XSignup.cpp, `pagePolicy`.)
POLICY = ("default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src data:; "
          "form-action 'none'; frame-ancestors 'none'; base-uri 'none'")

# What an admin sets in the node's vault as the stand-in provider's client secret
PROVIDER_SECRET = 'stand-in-client-secret'

class StandInProvider:
    '''A sign-in provider on this machine: a token for a code, and who the token is.
    The code 'refused' gets no token (the token address answers 400) and the code 'slow' no answer
    for a long while; any other code is the visitor's id.'''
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
        return {'name': 'standin', 'label': 'Stand-in', 'client_id': 'cid',
                'authorize_url': self.url + '/authorize', 'token_url': self.url + '/token', 'user_url': self.url + '/user',
                'scope': 'who', 'id_field': 'id', 'handle_field': 'login', 'token_auth': 'post'}
    def close(self):
        self.server.shutdown()
        self.server.server_close()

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

def guest_session(node):
    '''A guest's session, and the guest's id: a key that has no account, signed in as a
    browser's passkey is before its person has an account (POST /guest-login at the
    transaction service, with what the sign-in page sends). The chain has to hold the
    key's verifier: the AuthSig package brings it.'''
    key = PrivateKey()
    exp = int(time.time()) + 60
    said = 'psibase guest login\n%s\n%d' % (node.hostname, exp)
    proof = key.sign_prehashed(sha256(said.encode()).digest())
    with node.post('/guest-login', 'transact', json={'key': key.spki_der().hex(), 'exp': exp, 'sig': proof.hex()}) as reply:
        reply.raise_for_status()
        return reply.json()['access_token'], reply.json()['guest']

class TestSignup(unittest.TestCase):
    @testutil.psinode_test
    def test_own_pages(self, cluster):
        """The service's pages, /begin, the provider's round trip, the page that asks for the invite, and /invite"""
        a = cluster.complete(*testutil.generate_names(1))[0]
        own = {'Origin': 'https://x-signup.%s' % a.hostname}
        vault = {'Origin': 'https://vault.%s' % a.hostname}
        browser = Browser()
        def pages():
            for path in ['/', '/ready', '/?app=homepage&path=%2F', '/ready?ticket=abc']:
                with a.get(path, 'x-signup') as reply:
                    self.assertEqual(reply.status_code, 200, path)
                    self.assertTrue(reply.headers['Content-Type'].startswith('text/html'), reply.headers['Content-Type'])
                    self.assertEqual(reply.headers['Content-Security-Policy'], POLICY)
                    self.assertEqual(reply.headers['Referrer-Policy'], 'no-referrer')
                    self.assertEqual(reply.headers['Cache-Control'], 'no-cache')
                    self.assertIn('/signup.css', reply.text)
                    self.assertIn('/ready.js' if path.startswith('/ready') else '/how.js', reply.text)
            for (path, kind) in [('/how.js', 'text/javascript'), ('/ready.js', 'text/javascript'),
                                 ('/common.js', 'text/javascript'), ('/signup.css', 'text/css')]:
                with a.get(path, 'x-signup') as reply:
                    self.assertEqual(reply.status_code, 200, path)
                    self.assertTrue(reply.headers['Content-Type'].startswith(kind), reply.headers['Content-Type'])
                    self.assertEqual(reply.headers['Referrer-Policy'], 'no-referrer')
                    self.assertGreater(len(reply.content), 100)
        def begin(provider, headers=own):
            return a.post('/begin', 'x-signup', json={'provider': provider}, headers=headers)
        def info(ticket, headers=own, browser=browser):
            return a.post('/ticket/info', 'x-signup', json={'ticket': ticket}, headers=browser.shows(ticket, headers))
        def invite(ticket, headers=own, browser=browser):
            """Asks for the ticket's invite, with the fingerprint of a new key and text of a sealed key's shape"""
            body = {'ticket': ticket, 'fingerprint': sha256(PrivateKey().spki_der()).hexdigest(), 'sealed': 'A' * 180}
            return a.post('/invite', 'x-signup', json=body, headers=browser.shows(ticket, headers), timeout=60)
        def ready_page(ticket, cookie=None):
            headers = {} if cookie is None else {'Cookie': cookie}
            return a.get('/ready?ticket=' + ticket, 'x-signup', headers=headers, allow_redirects=False)

        # A node with no chain has nothing to sign up to: a page is sent to the
        # admin page, as from every other address of such a node, and anything
        # else is told that the node is not connected to a network
        for path in ['/', '/ready', '/status']:
            with a.get(path, 'x-signup', allow_redirects=False) as reply:
                self.assertEqual(reply.status_code, 302, path)
                self.assertTrue(reply.headers['Location'].endswith('://x-admin.%s/' % a.hostname), reply.headers['Location'])
        with begin('dev') as reply:
            self.assertEqual(reply.status_code, 503, reply.text)
            self.assertIn('not connected to any psibase network', reply.text)

        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        # The pages are the service's own; and until its operator opens it, it invites nobody
        pages()
        with begin('dev') as reply:
            self.assertEqual(reply.status_code, 403, reply.text)
            self.assertIn("isn't inviting new accounts", reply.json()['error'])
        provider = StandInProvider()
        with a.put('/config', 'x-signup', json={'open': True, 'inviter': INVITER, 'dev_provider': True, 'providers': [provider.config()]}) as reply:
            reply.raise_for_status()
        # THE PROVIDER'S CLIENT SECRET IS IN THE NODE'S VAULT, under the service's
        # name for the provider, and in no configuration. Until it is set the
        # provider is not offered. (A test node's vault asks for no passkey touch;
        # on any other node this request needs an admin passkey's session and a
        # touch: packages/local/XAdmin test and ui/e2e/production-walk.mjs.)
        with a.get('/status', 'x-signup') as reply:
            self.assertNotIn({'name': 'standin', 'label': 'Stand-in'}, reply.json()['providers'])
        with a.get('/secrets', 'x-signup') as reply:
            self.assertEqual(reply.json()['secrets'], [{'name': 'standin', 'label': 'x-signup.standin', 'secret_set': False}])
        with a.post('/vault/set-secret', 'x-admin', json={'label': 'x-signup.standin', 'value': PROVIDER_SECRET}) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('x-signup.standin', reply.json()['secrets'])
            self.assertNotIn(PROVIDER_SECRET, reply.text)
        with a.get('/secrets', 'x-signup') as reply:
            self.assertEqual(reply.json()['secrets'], [{'name': 'standin', 'label': 'x-signup.standin', 'secret_set': True}])
        with a.get('/config', 'x-signup') as reply:
            self.assertNotIn(PROVIDER_SECRET, reply.text)
            self.assertNotIn('client_secret', reply.text)
        # What is left out has its default. The gift's is nothing: this chain names no billing
        # service, so there is no token a gift could be of.
        with a.get('/config', 'x-signup') as reply:
            config = reply.json()
            self.assertEqual((config['inviter'], config['gift'], config['max_per_day']), (INVITER, '0', 100))
            self.assertIsNone(config.get('fuel'))
            self.assertIsNone(config.get('max_total'))
        with a.get('/inviter', 'x-signup') as reply:
            reply.raise_for_status()
            inviter = reply.json()
            self.assertEqual((inviter['account'], inviter['ready'], inviter['made_total']), (INVITER, False, 0))
            self.assertIn('BEGIN PUBLIC KEY', inviter['key'])
        pages()
        # What made accounts here is gone. (Asked on a chain: a path that is none of the service's
        # own pages is the sign-in page's, with a session, which a node without a chain cannot read.)
        for path in ['/name', '/name.js']:
            with a.get(path, 'x-signup') as reply:
                self.assertEqual(reply.status_code, 404, path)
        # What the first page reads. This chain names no billing service: there is nothing an invite
        # could give, and the node says it is not inviting.
        with a.get('/status', 'x-signup') as reply:
            status = reply.json()
            self.assertFalse(status['open'])
            self.assertEqual(status['inviter'], INVITER)
            self.assertIn({'name': 'standin', 'label': 'Stand-in'}, status['providers'])

        # The development provider: begun, verified at once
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
            self.assertEqual(reply.json(), {'state': 'verified', 'handle': 'developer', 'provider': 'Development sign-in (no identity check)'})
        # No invite on a chain that has nothing to give: said in words, at once
        with invite(ticket) as reply:
            self.assertEqual(reply.status_code, 503, reply.text)
            self.assertEqual(reply.json()['code'], 'closed')
            self.assertIn("isn't inviting new accounts", reply.json()['error'])

        # Only this host's own pages ask; and only for a way this node offers
        for headers in [{}, vault, {'Origin': 'https://supervisor.%s' % a.hostname}, {'Origin': 'https://invite.%s' % a.hostname}]:
            with begin('dev', headers=headers) as reply:
                self.assertEqual(reply.status_code, 403)
            with info(ticket, headers=headers) as reply:
                self.assertEqual(reply.status_code, 403)
            with invite(ticket, headers=headers) as reply:
                self.assertEqual(reply.status_code, 403)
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
        back = '/?provider_error='
        (ticket, location) = round_trip('visitor7')
        self.assertEqual(location, '/ready?ticket=' + ticket)
        self.assertEqual(provider.asked[-1]['code'], ['visitor7'])
        # What the provider was shown is the secret the vault holds. (The faults:
        # no secret sent, or one from anywhere else.)
        self.assertEqual(provider.asked[-1]['client_secret'], [PROVIDER_SECRET])
        # The ticket is in the address; what makes it count is not. A browser that is handed the
        # address (with no cookie, or with the cookie of a sign-up of its own) is sent to the
        # first page, is told nothing, and is given no invite.
        held = browser.held[ticket]
        self.assertNotIn(held.split('=')[1], location)
        with begin('dev') as reply:
            mine = reply.json()['ticket']
            browser.keep(mine, reply)
        stranger = Browser()
        for cookie in [None, browser.held[mine], held.split('=')[0] + '=' + browser.held[mine].split('=')[1]]:
            with ready_page(ticket, cookie) as reply:
                self.assertEqual(reply.status_code, 303, cookie)
                self.assertEqual(reply.headers['Location'], back + 'other-browser')
                self.assertEqual(cookies_of(reply), [])
            headers = {} if cookie is None else {'Cookie': cookie}
            with info(ticket, headers=dict(own, **headers), browser=stranger) as reply:
                self.assertEqual(reply.status_code, 403, cookie)
                self.assertEqual(reply.json()['code'], 'other-browser')
                self.assertNotIn('octo-visitor7', reply.text)
                self.assertEqual(cookies_of(reply), [])
            with invite(ticket, headers=dict(own, **headers), browser=stranger) as reply:
                self.assertEqual(reply.status_code, 403, cookie)
                self.assertEqual(reply.json()['code'], 'other-browser')
                self.assertEqual(cookies_of(reply), [])
        # In the browser that began it is the page, and the cookie is set again as it was
        with ready_page(ticket, held) as reply:
            self.assertEqual(reply.status_code, 200, reply.text)
            self.assertIn('/ready.js', reply.text)
            self.assertNotIn(held.split('=')[1], reply.text)
            (again,) = cookies_of(reply)
            self.assertRegex(again, TICKET_COOKIE)
            self.assertEqual(again.split(';')[0], held)
        with info(ticket) as reply:
            self.assertEqual(reply.json(), {'state': 'verified', 'handle': 'octo-visitor7', 'provider': 'Stand-in'})
        # The same person again, while no invite of theirs was used: verified again, as themselves
        (ticket, location) = round_trip('visitor7')
        self.assertEqual(location, '/ready?ticket=' + ticket)
        with a.get('/oauth/callback?code=abc&state=' + 'a' * 64, 'x-signup', allow_redirects=False) as reply:
            self.assertEqual(reply.status_code, 303)
            self.assertEqual(reply.headers['Location'], '/?provider_error=unknown')
        # A ticket whose provider step did not complete is given no invite
        (ticket, location) = round_trip(None)
        # The visitor said no; the provider said no
        self.assertEqual(location, back + 'cancelled')
        with invite(ticket) as reply:
            self.assertEqual((reply.status_code, reply.json()['code']), (403, 'not-verified'))
        # The provider answered, and refused (its token address said 400): that is not a time-out,
        # and it is said at once
        begun = time.monotonic()
        self.assertEqual(round_trip('refused')[1], back + 'refused')
        self.assertLess(time.monotonic() - begun, 5)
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

    @testutil.psinode_test
    def test_guest_roads_from_another_hosts_page(self, cluster):
        # WHAT A PAGE OF ANOTHER HOST CAN MAKE THE GUEST'S ROADS DO: NOTHING
        # (gofractally/psibase#3386). The service acts for a guest (a passkey
        # with no account) on these roads: it records a grant to recover an
        # account (/oauth/start), spends a sign-in that was begun
        # (/oauth/finish), has the node sign, as the recovery partner, a
        # change to the account, with new keys out of the request
        # (/partner/...), and replaces the guest's account list (PUT
        # /list/...). A cookie this host holds is sent by a browser with what
        # a page of any app of the network asks of this host. Such a cookie
        # is nobody's session (the next case). This case is the other thing
        # that stands in such a page's way, the shape of what a road takes,
        # which stood alone before that rule and stands whatever is read:
        #
        #  - every one of them takes a body of Content-Type application/json
        #    and nothing else, by the whole of the header. What a page can
        #    send without asking first is a form (of either kind), text/plain,
        #    or no body;
        #  - a browser asks before it sends anything else, and that question
        #    (OPTIONS) is answered with the supervisor's origin alone;
        #  - the one road that reads (GET /status) changes nothing, and its
        #    answer names the supervisor's origin alone as its reader, and
        #    does not allow credentials.
        #
        # Fails if a road of these takes a body a page can send without
        # asking, or the question is answered for another host's page, or the
        # answer of /status can be read by one. The first two requests are
        # that the roads are there for a guest who speaks, so that the
        # refusals are not of everything.
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        with a.put('/config', 'x-signup', json={'open': True, 'inviter': INVITER, 'dev_provider': True}) as reply:
            reply.raise_for_status()
        token, guest = guest_session(a)
        sign_in_page = 'https://supervisor.%s' % a.hostname
        supervisor = {'Origin': sign_in_page}
        page = {'Origin': 'https://tokens.%s' % a.hostname}
        cookie = {'Cookie': '__Host-SESSION=' + token}
        speaking = {'Authorization': 'Bearer ' + token}
        recover = {'provider': 'dev', 'browser': '', 'resume': '', 'purpose': 'recover', 'account': 'alice'}
        acts = ['/oauth/start', '/oauth/finish', '/partner/confirm', '/partner/reject', '/partner/end-pause', '/partner/unfreeze']
        a_list = '/list/' + 'ab' * 32

        # The roads are there. Nobody is told to sign in; a guest who speaks
        # (a token in a header) is taken as far as the road's own rule: no
        # account here was invited with that sign-in.
        with a.post('/oauth/start', 'x-signup', json=recover, headers=supervisor) as reply:
            self.assertEqual((reply.status_code, reply.json()['error']), (401, 'Sign in with your passkey first.'))
        with a.post('/oauth/start', 'x-signup', json=recover, headers=dict(supervisor, **speaking)) as reply:
            self.assertEqual((reply.status_code, reply.json()['error']), (403, 'That account was not invited with this sign-in.'))
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], sign_in_page)
        with a.get('/status', 'x-signup', headers=dict(supervisor, **speaking)) as reply:
            self.assertEqual((reply.status_code, reply.json()['guest']), (200, guest))
            self.assertEqual(reply.headers['Access-Control-Allow-Origin'], sign_in_page)
            self.assertNotIn('Access-Control-Allow-Credentials', reply.headers)

        # What a page of another host can send without asking, with the
        # guest's cookie: text (whose content is the JSON the road takes), a
        # form of either kind, nothing. No road takes it.
        from_page = dict(page, **cookie)
        parts = '--x\r\nContent-Disposition: form-data; name="provider"\r\n\r\ndev\r\n--x--\r\n'
        unasked = [({'Content-Type': 'text/plain;charset=UTF-8'}, json.dumps(recover)),
                   ({'Content-Type': 'text/plain'}, json.dumps(recover)),
                   ({'Content-Type': 'application/x-www-form-urlencoded'}, 'provider=dev&purpose=recover&account=alice'),
                   ({'Content-Type': 'multipart/form-data; boundary=x'}, parts),
                   ({}, None)]
        for path in acts:
            for kind, body in unasked:
                with a.post(path, 'x-signup', data=body, headers=dict(from_page, **kind)) as reply:
                    self.assertEqual(reply.status_code, 415, (path, kind, reply.text))
                    self.assertEqual(reply.json()['error'], 'Content-Type must be application/json', (path, kind))
                    self.assertNotIn('Access-Control-Allow-Origin', reply.headers, (path, kind))
                    self.assertNotIn('Set-Cookie', reply.headers, (path, kind))
        with a.put(a_list, 'x-signup', data=json.dumps({}), headers=dict(from_page, **{'Content-Type': 'text/plain;charset=UTF-8'})) as reply:
            self.assertEqual((reply.status_code, reply.json()['error']), (415, 'Content-Type must be application/json'))
            self.assertNotIn('Access-Control-Allow-Origin', reply.headers)

        # The question a browser asks before it sends JSON, or a PUT: answered
        # for the sign-in page, and for no other host's page
        for path in acts + [a_list, '/status']:
            asks = {'Access-Control-Request-Method': 'PUT' if path == a_list else 'POST',
                    'Access-Control-Request-Headers': 'content-type'}
            with a.request('OPTIONS', path, 'x-signup', headers=dict(supervisor, **asks)) as reply:
                self.assertEqual(reply.headers.get('Access-Control-Allow-Origin'), sign_in_page, path)
            with a.request('OPTIONS', path, 'x-signup', headers=dict(from_page, **asks)) as reply:
                self.assertNotIn('Access-Control-Allow-Origin', reply.headers, path)
                self.assertNotIn('Set-Cookie', reply.headers, path)

        # The road that reads: its answer is not another host's page's to read
        with a.get('/status', 'x-signup', headers=from_page) as reply:
            self.assertEqual(reply.status_code, 200)
            self.assertNotIn('Access-Control-Allow-Origin', reply.headers)
            self.assertNotIn('Access-Control-Allow-Credentials', reply.headers)
            self.assertNotIn('Set-Cookie', reply.headers)

    @testutil.psinode_test
    def test_guest_cookie_from_another_hosts_page_is_no_guest(self, cluster):
        # A SESSION COOKIE THAT COMES WITH A REQUEST NAMING ANOTHER ORIGIN IS
        # NOBODY, A GUEST TOO (gofractally/psibase#3386). A browser adds a
        # host's cookie to what a page of any host of the network asks of it,
        # so such a cookie is not the guest speaking. The roads of this
        # service that act for a guest answer it as they answer no session at
        # all, with the body they take from the sign-in page
        # (application/json): the six POST roads and the write of the account
        # list tell it to sign in, and /status names no guest. That holds for
        # every other origin, the supervisor's too (its page sends a token in
        # a header), and for a page that has none ("null").
        #
        # The guest still counts where the guest speaks: a token in a header,
        # whatever page sends it, and a cookie on a request of this host's
        # own page or of a client that names no origin. Those come first, so
        # that what is refused after them is not everything, and so that the
        # cookie is known to be a session here.
        #
        # Fails if a road takes the guest of a cookie from another origin's
        # request: every road that does is listed, with what it answered.
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        with a.put('/config', 'x-signup', json={'open': True, 'inviter': INVITER, 'dev_provider': True}) as reply:
            reply.raise_for_status()
        token, guest = guest_session(a)
        own = {'Origin': 'https://x-signup.%s' % a.hostname}
        supervisor = {'Origin': 'https://supervisor.%s' % a.hostname}
        page = {'Origin': 'https://tokens.%s' % a.hostname}
        cookie = {'Cookie': '__Host-SESSION=' + token}
        speaking = {'Authorization': 'Bearer ' + token}
        recover = {'provider': 'dev', 'browser': '', 'resume': '', 'purpose': 'recover', 'account': 'alice'}
        roads = [('POST', '/oauth/start', recover),
                 ('POST', '/oauth/finish', {'state': 'none', 'secret': 'none'}),
                 ('POST', '/partner/confirm', {'account': 'alice'}),
                 ('POST', '/partner/reject', {'account': 'alice'}),
                 ('POST', '/partner/end-pause', {'account': 'alice'}),
                 ('POST', '/partner/unfreeze', {'account': 'alice'}),
                 ('PUT', '/list/' + 'ab' * 32, {'blob': '', 'key': '', 'version': 1, 'sig': ''})]
        def answer(road, headers):
            method, path, body = road
            with a.request(method, path, 'x-signup', json=body, headers=headers) as reply:
                return (reply.status_code, reply.text)
        def status(headers):
            '''The guest /status names, and whether it tells of a recovery grant'''
            with a.get('/status', 'x-signup', headers=headers) as reply:
                self.assertEqual(reply.status_code, 200, reply.text)
                return (reply.json().get('guest', ''), reply.json().get('recovery') is not None)

        # Where the guest speaks, the guest it is
        for headers in [cookie, dict(own, **cookie), speaking, dict(page, **speaking), dict(supervisor, **speaking)]:
            self.assertEqual(status(headers), (guest, False), headers)
        not_invited = 'That account was not invited with this sign-in.'
        for headers in [cookie, dict(own, **cookie), dict(page, **speaking)]:
            with a.post('/oauth/start', 'x-signup', json=recover, headers=headers) as reply:
                self.assertEqual((reply.status_code, reply.json()['error']), (403, not_invited), headers)

        # What each road answers no session at all: sign in first
        nobody = {}
        for road in roads:
            nobody[road[1]] = answer(road, page)
            self.assertEqual(nobody[road[1]][0], 401, road[1])
            self.assertEqual(json.loads(nobody[road[1]][1])['error'], 'Sign in with your passkey first.', road[1])
        self.assertEqual(status(page), ('', False))

        # The guest's cookie on a request that names another origin: the same
        taken = []
        for other in [page, supervisor, {'Origin': 'null'}]:
            headers = dict(other, **cookie)
            for road in roads:
                got = answer(road, headers)
                if got != nobody[road[1]]:
                    taken.append((other['Origin'], road[0], road[1], got))
            if status(headers) != ('', False):
                taken.append((other['Origin'], 'GET', '/status', status(headers)))
        self.assertEqual(taken, [])

    @testutil.psinode_test
    def test_guest_cookie_by_another_hosts_page_that_names_no_origin(self, cluster):
        # A PAGE OF ANOTHER HOST CAN HAVE A BROWSER ASK WITHOUT NAMING ITSELF
        # (gofractally/psibase#3386, second reading): a picture, a script, a
        # frame, a fetch in no-cors mode carry this host's cookie and no
        # Origin. The browser still says whose request it is, in a label no
        # page's script can set or remove (Sec-Fetch-Site): `same-site` and
        # `cross-site` are a page of another host. The guest's cookie on
        # such a request is no guest: /status, the one road of a guest that
        # a GET reaches, names none.
        #
        # What stays the guest, by the cookie alone: this host's own page
        # (`same-origin`), the address bar (`none`), a request with no label
        # (a program that is no browser), and a link or `location` from
        # another host's page (a top-level navigation by GET: the answer
        # goes to the person's own tab, and the page that linked reads
        # nothing). A token in a header is the guest whatever the label.
        #
        # Fails if /status names the guest of a cookie on a request labelled
        # as another host's page's that is no top-level navigation (every
        # such request is listed with what it was answered), or if the rule
        # reaches the requests that are to stay the guest's.
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        with a.put('/config', 'x-signup', json={'open': True, 'inviter': INVITER, 'dev_provider': True}) as reply:
            reply.raise_for_status()
        token, guest = guest_session(a)
        cookie = {'Cookie': '__Host-SESSION=' + token}
        speaking = {'Authorization': 'Bearer ' + token}
        other = 'https://tokens.%s' % a.hostname
        def labelled(site, mode=None, dest=None, referer=None):
            headers = {'Sec-Fetch-Site': site}
            if mode:
                headers['Sec-Fetch-Mode'] = mode
            if dest:
                headers['Sec-Fetch-Dest'] = dest
            if referer:
                headers['Referer'] = referer
            return headers
        def named(headers):
            '''The guest /status names'''
            with a.get('/status', 'x-signup', headers=headers) as reply:
                self.assertEqual(reply.status_code, 200, reply.text)
                return reply.json().get('guest', '')

        # The guest
        self.assertEqual(named(cookie), guest)
        self.assertEqual(named({**cookie, **labelled('same-origin', 'cors', 'empty')}), guest)
        self.assertEqual(named({**cookie, **labelled('none', 'navigate', 'document')}), guest)
        self.assertEqual(named({**cookie, **labelled('same-site', 'navigate', 'document', other + '/')}), guest)
        self.assertEqual(named({**cookie, **labelled('cross-site', 'navigate', 'document')}), guest)
        self.assertEqual(named({**speaking, **labelled('same-site', 'no-cors', 'empty', other + '/')}), guest)

        # No guest: what a page of another host has a browser ask without an
        # Origin. A picture, a fetch in no-cors mode, a script, a frame (a
        # navigation, but not of the person's tab), a page that sends no
        # Referer, and the same from another site altogether.
        unnamed = [labelled('same-site', 'no-cors', 'image', other + '/page'),
                   labelled('same-site', 'no-cors', 'empty', other + '/page'),
                   labelled('same-site', 'no-cors', 'script', other + '/page'),
                   labelled('same-site', 'navigate', 'iframe', other + '/page'),
                   labelled('same-site'),
                   labelled('cross-site', 'no-cors', 'image'),
                   labelled('cross-site')]
        taken = [(headers, who) for headers in unnamed
                 for who in [named({**cookie, **headers})] if who != '']
        self.assertEqual(taken, [])

    @testutil.psinode_test
    def test_arrival_goes_by_the_signups_own_cookie(self, cluster):
        # /arrival tells the invite's page where its visitor was going. That
        # page is on another host (invite.<network>) and asks by a GET
        # across origins with credentials: it names its Origin, and what
        # says whose sign-up it is is this service's own cookie for the
        # sign-up's ticket, not a session. So the rule that a session cookie
        # with a request naming another origin is nobody
        # (gofractally/psibase#3386) is not on this road: the road is
        # answered before any session is read.
        #
        # Held here, on a node: the invite's page is answered, with its
        # origin named as the one that may read the answer with credentials,
        # as a browser sends the request (its labels) and whatever other
        # cookie of this host goes with it (a guest's session); a page of
        # any other host is refused. That the answer carries the
        # destination for the sign-up's own cookie needs an invite, which
        # needs a chain that bills: the service's own test holds that
        # (packages/local/XSignup/test, "where the visitor was going is
        # carried from the first request to the arrival").
        #
        # Fails if the invite's page is refused or is not named as the
        # reader, with or without a session's cookie beside its request.
        a = cluster.complete(*testutil.generate_names(1))[0]
        a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
        with a.put('/config', 'x-signup', json={'open': True, 'inviter': INVITER, 'dev_provider': True}) as reply:
            reply.raise_for_status()
        token, _ = guest_session(a)
        invite_page = 'https://invite.%s' % a.hostname
        as_a_browser = {'Origin': invite_page, 'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Mode': 'cors',
                        'Sec-Fetch-Dest': 'empty', 'Referer': invite_page + '/'}
        for more in [{}, {'Cookie': '__Host-SESSION=' + token}]:
            with a.get('/arrival?invite=1', 'x-signup', headers=dict(as_a_browser, **more)) as reply:
                self.assertEqual(reply.status_code, 200, (more, reply.text))
                self.assertEqual(reply.headers.get('Access-Control-Allow-Origin'), invite_page, more)
                self.assertEqual(reply.headers.get('Access-Control-Allow-Credentials'), 'true', more)
                # (no invite 1 was made here: there is no destination to tell)
                self.assertIsNone(reply.json().get('next'), more)
        for origin in ['https://tokens.%s' % a.hostname, 'https://x-signup.%s' % a.hostname, 'null']:
            with a.get('/arrival?invite=1', 'x-signup', headers={'Origin': origin, 'Cookie': '__Host-SESSION=' + token}) as reply:
                self.assertEqual(reply.status_code, 403, origin)
                self.assertNotIn('Access-Control-Allow-Origin', reply.headers, origin)

if __name__ == '__main__':
    testutil.main()
# What an admin sets in the node's vault as the stand-in provider's client secret
PROVIDER_SECRET = 'stand-in-client-secret'


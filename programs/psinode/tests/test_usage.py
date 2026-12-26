#!/usr/bin/python

# Usage metering (gofractally/psibase#2270): what each connection identity
# used of one node, as the node reports it.
#
# Every client here reaches the node through its unix socket, which the
# node treats as a trusted local proxy: a client that sends
# X-Forwarded-For is the anonymous address it names, one that sends
# nothing is local:unix.

import testutil
import unittest
import json
import os
import time
from predicates import *
from services import AuthSig, Tokens, Transact, XAdmin, transfer_args
from psinode import PrivateKey, push_reply_trace
from psibase import Transaction, Action
import websockets
from test_websocket import websocket_url

# The token service. A boot with TestUsers gives alice and bob 1000000000 each of token 1.
SERVICE = 'tokens'
# More than either holds
TOO_MUCH = 10000000000
CLIENT = '198.51.100.7'

COUNTERS = ['requests', 'bytesIn', 'bytesOut', 'messagesIn', 'messagesOut', 'requestNs',
            'trxPushed', 'trialOk', 'trialFailed', 'trialNs', 'compileNs', 'verifyRuns',
            'verifyNs', 'callbackNs']

def counters(record):
    return {k: int(v) for (k, v) in record.items()}

def me(api):
    with api.get('/me', service='x-usage') as reply:
        reply.raise_for_status()
        return reply.json()

def report(node, **params):
    with node.get('/report', service='x-usage', params=params) as reply:
        reply.raise_for_status()
        return reply.json()

def identity(node, name):
    with node.get('/identity', service='x-usage', params={'id': name}) as reply:
        if reply.status_code == 404:
            return None
        reply.raise_for_status()
        result = reply.json()
        result['total'] = counters(result['total'])
        result['recent'] = counters(result['recent'])
        return result

def kind_total(node, kind):
    for item in report(node)['totals']:
        if item['kind'] == kind:
            return counters(item['total'])

def wait_for(f, timeout=15):
    '''Rows are written once a second'''
    for i in range(timeout * 4):
        result = f()
        if result:
            return result
        time.sleep(0.25)
    raise TimeoutError()

def unique_package_source(directory, name, wasm_path):
    '''A package source holding a copy of a test package whose service code
    is unique to this call: the module gets a custom section of random
    bytes, which changes its hash and nothing else.'''
    import hashlib, json, secrets, zipfile
    source = os.path.join(directory, 'unique-' + name + '-' + secrets.token_hex(4))
    os.makedirs(source)
    original = os.path.join(testutil.test_packages(), name + '.psi')
    target = os.path.join(source, name + '.psi')
    section_name = b'usage-test'
    payload = bytes([len(section_name)]) + section_name + secrets.token_bytes(16)
    assert len(payload) < 128
    with zipfile.ZipFile(original) as zin, zipfile.ZipFile(target, 'w', zipfile.ZIP_DEFLATED) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            if item.filename == wasm_path:
                data += bytes([0, len(payload)]) + payload
            zout.writestr(item, data)
    with open(os.path.join(testutil.test_packages(), 'index.json')) as f:
        (entry,) = [e for e in json.load(f) if e['name'] == name]
    entry = testutil.index_entry(entry, target, entry['file'])
    with open(os.path.join(source, 'index.json'), 'w') as f:
        json.dump([entry], f)
    return source

def forwarded_api(node, address=CLIENT):
    api = node.new_api()
    api.session.headers['X-Forwarded-For'] = address
    return api

class TestUsage(unittest.TestCase):
    @testutil.psinode_test
    def test_identities(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())

        # An anonymous client behind the local proxy: charged to its address
        anon = forwarded_api(a)
        self.assertEqual(me(anon)['identity'], 'ip:' + CLIENT)
        Transact(anon).push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 100, "anon"))

        # A logged-in client: charged to the account, wherever it comes from
        token = Transact(a).login('alice')
        user = forwarded_api(a, '203.0.113.50')
        user.session.headers['Authorization'] = 'Bearer ' + token
        self.assertEqual(me(user)['identity'], 'account:alice')
        Transact(user).push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 100, "user"))
        Transact(user).push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 100, "user2"))

        def pushed(api, n):
            usage = me(api)['usage']
            return usage if usage and int(usage['total']['trxPushed']) >= n and int(usage['total']['trialOk']) >= n else None

        usage = wait_for(lambda: pushed(anon, 1))
        self.assertEqual(usage['identity'], 'ip:' + CLIENT)
        total = counters(usage['total'])
        self.assertEqual(total['trxPushed'], 1)
        self.assertEqual(total['trialOk'], 1)
        self.assertEqual(total['trialFailed'], 0)
        self.assertGreater(total['trialNs'], 0)
        self.assertGreaterEqual(total['requests'], 3)
        self.assertGreater(total['bytesIn'], 300)
        self.assertGreater(total['bytesOut'], 300)
        self.assertGreater(total['requestNs'], 0)
        self.assertEqual(counters(usage['recent'])['trxPushed'], 1)
        self.assertGreater(int(usage['keepUntil']), int(usage['lastSeen']))

        usage = wait_for(lambda: pushed(user, 2))
        self.assertEqual(usage['identity'], 'account:alice')
        self.assertEqual(counters(usage['total'])['trxPushed'], 2)
        # The address a logged-in client came from is not recorded. (The
        # client above also sent requests without its token: the HTTP library
        # drops it when the root host redirects to another host.)
        direct = forwarded_api(a, '203.0.113.60')
        direct.session.headers['Authorization'] = 'Bearer ' + token
        requests_before = int(me(user)['usage']['total']['requests'])
        for i in range(3):
            with direct.get('/common/tapos/head', service='transact') as reply:
                reply.raise_for_status()
        wait_for(lambda: int(me(user)['usage']['total']['requests']) >= requests_before + 3)
        self.assertIsNone(identity(a, 'ip:203.0.113.60'))

        # A request with no session is counted twice: against the address,
        # as above, and against the host it asked, which is who pays for it
        # (gofractally/psibase#2328). A request with a session is not.
        def requests_of(name):
            row = identity(a, name)
            return int(row['total']['requests']) if row else 0
        asker = forwarded_api(a, '203.0.113.70')
        host_before = requests_of('host:explorer')
        for i in range(4):
            with asker.get('/common/tapos/head', service='explorer') as reply:
                reply.raise_for_status()
        wait_for(lambda: requests_of('ip:203.0.113.70') >= 4)
        self.assertEqual(requests_of('ip:203.0.113.70'), 4)
        self.assertEqual(requests_of('host:explorer'), host_before + 4)
        for i in range(3):
            with direct.get('/common/tapos/head', service='explorer') as reply:
                reply.raise_for_status()
        wait_for(lambda: int(me(user)['usage']['total']['requests']) >= requests_before + 6)
        self.assertEqual(requests_of('host:explorer'), host_before + 4)
        self.assertEqual(requests_of('account:explorer'), 0)

        # An account is charged for a request only when the request is
        # served as that account. A cookie on a request that names another
        # origin is nobody speaking (the service is told nobody asks), and
        # what a page of another app's host asks is refused: both are
        # counted as a request with no session is, against the address and
        # the host asked, and not against the account the cookie names.
        def settled(name):
            """The count of an identity once it has stopped changing (rows are written once a second)"""
            last = requests_of(name)
            while True:
                time.sleep(1.5)
                now = requests_of(name)
                if now == last:
                    return now
                last = now
        def page_of(label):
            return 'https://%s.%s' % (label, a.url.split('//')[1].rstrip('/'))
        def whoami(api, headers):
            with api.get('/common/whoami', service='explorer', headers=headers) as reply:
                return reply.status_code, (reply.json().get('account') if reply.status_code == 200 else None)
        alice_before = settled('account:alice')
        host_before = requests_of('host:explorer')
        by_cookie = forwarded_api(a, '203.0.113.90')
        by_cookie.session.headers['Cookie'] = '__Host-SESSION=' + token
        # Served, as nobody: the supervisor's page and another site, by the cookie alone
        self.assertEqual(whoami(by_cookie, {'Origin': page_of('supervisor')}), (200, None))
        self.assertEqual(whoami(by_cookie, {'Origin': 'https://elsewhere.example'}), (200, None))
        # Refused: a page of another app, known by its Origin alone, by the
        # browser's label and its Referer (an image: no Origin), and with
        # both; and the same with a token attached
        other = page_of(SERVICE)
        refused = [{'Origin': other},
                   {'Sec-Fetch-Site': 'same-site', 'Sec-Fetch-Dest': 'image', 'Referer': other + '/page'},
                   {'Sec-Fetch-Site': 'same-site', 'Origin': other}]
        for headers in refused:
            self.assertEqual(whoami(by_cookie, headers), (403, None), headers)
        by_token = forwarded_api(a, '203.0.113.90')
        by_token.session.headers['Authorization'] = 'Bearer ' + token
        for headers in refused:
            self.assertEqual(whoami(by_token, headers), (403, None), headers)
        asked = 2 + 2 * len(refused)
        wait_for(lambda: requests_of('ip:203.0.113.90') >= asked)
        self.assertEqual(requests_of('ip:203.0.113.90'), asked)
        self.assertEqual(requests_of('host:explorer'), host_before + asked)
        self.assertEqual(settled('account:alice'), alice_before)

        # Served as the account, and charged to it as before: the token,
        # which the supervisor attaches itself, from the supervisor's page;
        # the cookie from the host's own page, and from a client that names
        # no origin
        host_before = requests_of('host:explorer')
        by_token = forwarded_api(a, '203.0.113.91')
        by_token.session.headers['Authorization'] = 'Bearer ' + token
        by_cookie = forwarded_api(a, '203.0.113.91')
        by_cookie.session.headers['Cookie'] = '__Host-SESSION=' + token
        self.assertEqual(whoami(by_token, {'Origin': page_of('supervisor')}), (200, 'alice'))
        self.assertEqual(whoami(by_token, {'Sec-Fetch-Site': 'same-site', 'Origin': page_of('supervisor')}), (200, 'alice'))
        self.assertEqual(whoami(by_cookie, {'Origin': page_of('explorer')}), (200, 'alice'))
        self.assertEqual(whoami(by_cookie, {}), (200, 'alice'))
        wait_for(lambda: requests_of('account:alice') >= alice_before + 4)
        self.assertEqual(settled('account:alice'), alice_before + 4)
        self.assertIsNone(identity(a, 'ip:203.0.113.91'))
        self.assertEqual(requests_of('host:explorer'), host_before)

        # A browser nobody is signed in on is given an id by the node, in a
        # cookie, where it is told it is nobody; what it then asks is
        # counted against that visitor as well. An address does not tell
        # two such browsers apart; the id does.
        def new_visitor(address):
            api = forwarded_api(a, address)
            with api.get('/common/whoami', service='explorer') as reply:
                reply.raise_for_status()
                self.assertIsNone(reply.json()['account'])
                cookie = reply.headers['Set-Cookie']
            self.assertTrue(cookie.startswith('__Secure-ANON='))
            for part in ['HttpOnly', 'Secure', 'SameSite=Lax', 'Path=/', 'Domain=']:
                self.assertIn(part, cookie)
            token = cookie.split(';')[0].split('=', 1)[1]
            import base64
            vid = json.loads(base64.urlsafe_b64decode(token.split('.')[1] + '=='))['anon']
            self.assertRegex(vid, '^[0-9a-f]{32}$')
            api.session.headers['Cookie'] = '__Secure-ANON=' + token
            return api, vid, token
        one, one_id, one_token = new_visitor('203.0.113.80')
        two, two_id, _ = new_visitor('203.0.113.80')
        self.assertNotEqual(one_id, two_id)
        for i in range(3):
            with one.get('/common/tapos/head', service='explorer') as reply:
                reply.raise_for_status()
                # It has an id: it is not given another
                self.assertNotIn('Set-Cookie', reply.headers)
        with one.get('/common/whoami', service='explorer') as reply:
            self.assertNotIn('Set-Cookie', reply.headers)
        with two.get('/common/tapos/head', service='explorer') as reply:
            reply.raise_for_status()
        wait_for(lambda: requests_of('visitor:' + one_id) >= 4)
        self.assertEqual(requests_of('visitor:' + one_id), 4)
        self.assertEqual(requests_of('visitor:' + two_id), 1)
        # Both came from one address: 2 to be told who they are, and those 5
        self.assertEqual(requests_of('ip:203.0.113.80'), 7)
        # The id is not a session: it signs nobody in anywhere
        impostor = forwarded_api(a, '203.0.113.81')
        impostor.session.headers['Authorization'] = 'Bearer ' + one_token
        with impostor.get('/common/whoami', service='explorer') as reply:
            self.assertIsNone(reply.json()['account'])
        impostor = forwarded_api(a, '203.0.113.81')
        impostor.session.headers['Cookie'] = '__Host-SESSION=' + one_token
        with impostor.get('/common/whoami', service='explorer') as reply:
            self.assertIsNone(reply.json()['account'])
        # Someone signed in is given no id and counted under no visitor
        with direct.get('/common/whoami', service='explorer') as reply:
            self.assertEqual(reply.json()['account'], 'alice')
            self.assertNotIn('Set-Cookie', reply.headers)
        # An id this node did not sign counts for nothing
        forged = forwarded_api(a, '203.0.113.82')
        forged.session.headers['Cookie'] = '__Secure-ANON=' + one_token[:-4] + 'AAAA'
        with forged.get('/common/tapos/head', service='explorer') as reply:
            reply.raise_for_status()
        wait_for(lambda: requests_of('ip:203.0.113.82') >= 1)
        self.assertEqual(requests_of('visitor:' + one_id), 4)

        # A user's usage is not readable by a page of another app: /me (and
        # the operator's endpoints) allow no web origin but the supervisor's,
        # through which the usage plugin is called.
        def cors(api, path, origin, method='GET'):
            with api.request(method, path, service='x-usage', headers={'Origin': origin}) as reply:
                return reply.headers.get('Access-Control-Allow-Origin')
        root = a.url.split('//')[1].rstrip('/')
        supervisor = 'https://supervisor.' + root
        for api in [anon, user]:
            for origin in ['https://evil.' + root, 'https://tokens.' + root, 'https://' + root, 'http://supervisor.' + root, 'https://supervisor.' + root + '.evil.example', 'null']:
                for method in ['GET', 'OPTIONS']:
                    self.assertIsNone(cors(api, '/me', origin, method), (origin, method))
            self.assertEqual(cors(api, '/me', supervisor), supervisor)
            self.assertEqual(cors(api, '/me', supervisor, 'OPTIONS'), supervisor)
        with user.request('OPTIONS', '/me', service='x-usage', headers={'Origin': supervisor}) as reply:
            self.assertIn('Authorization', reply.headers['Access-Control-Allow-Headers'])
        for path in ['/report', '/identity?id=account:alice', '/quotas']:
            for origin in ['https://evil.' + root, supervisor]:
                self.assertIsNone(cors(a, path, origin), (path, origin))
            self.assertEqual(cors(a, path, 'https://x-admin.' + root), 'https://x-admin.' + root)

        # Nobody selects another identity through /me
        with anon.get('/me', service='x-usage', params={'id': 'account:alice'}) as reply:
            self.assertEqual(reply.json()['identity'], 'ip:' + CLIENT)
        # An expired or invalid token is an anonymous client
        bad = forwarded_api(a, '203.0.113.51')
        bad.session.headers['Authorization'] = 'Bearer ' + token[:-4] + 'AAAA'
        self.assertEqual(me(bad)['identity'], 'ip:203.0.113.51')

        # The operator's report is for the operator: a remote client, with
        # or without an account that is not an admin, is refused.
        for api in [anon, user]:
            for path in ['/report', '/identity?id=account:alice', '/quotas']:
                with api.get(path, service='x-usage') as reply:
                    self.assertIn(reply.status_code, [401, 403], path)
            with api.post('/quota', service='x-usage', json={'identity': 'account:alice', 'perWindow': {}}) as reply:
                self.assertIn(reply.status_code, [401, 403])

        r = report(a)
        self.assertTrue(r['settings']['enabled'])
        self.assertEqual(int(r['settings']['flushSeconds']), 1)
        kinds = {item['kind']: item for item in r['totals']}
        self.assertEqual(sorted(kinds.keys()), ['account', 'host', 'ip', 'local', 'peer', 'visitor'])
        self.assertEqual(int(kinds['account']['total']['trxPushed']), 2)
        self.assertEqual(int(kinds['ip']['total']['trxPushed']), 1)
        self.assertGreaterEqual(int(kinds['local']['records']), 1)
        names = [item['identity'] for item in r['top']]
        self.assertIn('account:alice', names)
        self.assertIn('ip:' + CLIENT, names)
        self.assertIn('local:unix', names)
        # Sorted by one counter, one kind only
        r = report(a, kind='account', order='trxPushed', limit='1')
        self.assertEqual([item['identity'] for item in r['top']], ['account:alice'])
        r = report(a, kind='ip', order='trxPushed', recent='1')
        self.assertEqual(r['top'][0]['identity'], 'ip:' + CLIENT)
        self.assertTrue(all(item['kind'] == 'ip' for item in r['top']))
        # Identity strings are validated
        for bad_id in ['alice', 'account:Alice', 'bogus:x', 'ip:1.2.3', 'account:' + 'a' * 200]:
            with a.get('/identity', service='x-usage', params={'id': bad_id}) as reply:
                self.assertEqual(reply.status_code, 400, bad_id)
        with a.get('/report', service='x-usage', params={'order': 'nothing'}) as reply:
            self.assertEqual(reply.status_code, 400)

        # Quotas are stored settings; nothing enforces them
        limits = {k: '0' for k in COUNTERS}
        limits['requests'] = '1'
        with a.post('/quota', service='x-usage', json={'identity': 'account:alice', 'perWindow': limits}) as reply:
            reply.raise_for_status()
        limits['requests'] = '5'
        with a.post('/quota', service='x-usage', json={'identity': 'ip:*', 'perWindow': limits}) as reply:
            reply.raise_for_status()
        with a.post('/quota', service='x-usage', json={'identity': 'nobody', 'perWindow': limits}) as reply:
            self.assertEqual(reply.status_code, 400)
        # A body that is not what the endpoint declares is refused by the
        # validating read and stores nothing
        bad_limits = dict(limits)
        bad_limits['requests'] = 'many'
        for body in [json.dumps({'identity': 'account:bob', 'perWindow': bad_limits}), '{"identity": 7}', 'not json', '']:
            with a.post('/quota', service='x-usage', data=body, headers={'Content-Type': 'application/json'}) as reply:
                self.assertGreaterEqual(reply.status_code, 400, body)
        with a.get('/quotas', service='x-usage') as reply:
            reply.raise_for_status()
            quotas = {q['identity']: int(q['perWindow']['requests']) for q in reply.json()}
        self.assertEqual(quotas, {'account:alice': 1, 'ip:*': 5})
        self.assertEqual(int(identity(a, 'account:alice')['quota']['requests']), 1)
        self.assertEqual(int(me(anon)['usage']['quota']['requests']), 5)
        # Far over the stored quota, and still served
        Transact(user).push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 100, "user3"))
        wait_for(lambda: pushed(user, 3))
        limits['requests'] = '0'
        with a.post('/quota', service='x-usage', json={'identity': 'ip:*', 'perWindow': limits}) as reply:
            reply.raise_for_status()
        with a.get('/quotas', service='x-usage') as reply:
            self.assertEqual([q['identity'] for q in reply.json()], ['account:alice'])

        # Totals per kind on the metrics endpoint
        with a.get('/native/admin/metrics', service='x-admin') as reply:
            reply.raise_for_status()
            metrics = dict(line.rsplit(' ', 1) for line in reply.text.splitlines() if line.startswith('psinode_usage_'))
        self.assertEqual(metrics['psinode_usage_pushed_transactions_total{kind="account"}'], '3')
        self.assertEqual(metrics['psinode_usage_pushed_transactions_total{kind="ip"}'], '1')
        self.assertGreaterEqual(int(metrics['psinode_usage_identities{kind="ip"}']), 2)

        # The counters survive a restart
        before = wait_for(lambda: identity(a, 'account:alice'))
        a.shutdown()
        a.start()
        after = identity(a, 'account:alice')
        self.assertEqual(after['total']['trxPushed'], 3)
        self.assertGreaterEqual(after['total']['requests'], before['total']['requests'])
        self.assertEqual(after['firstSeen'], before['firstSeen'])
        self.assertEqual(identity(a, 'ip:' + CLIENT)['total']['trxPushed'], 1)
        with a.get('/quotas', service='x-usage') as reply:
            self.assertEqual([q['identity'] for q in reply.json()], ['account:alice'])
        # and counting continues
        Transact(user).push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 100, "user4"))
        wait_for(lambda: pushed(user, 4))

    @testutil.psinode_test
    def test_own_usage_by_cookie(self, cluster):
        # /me answers whoever asks with that one's own figures, and who asks
        # is read by the rule of a host of the node's own services
        # (`nodeSessionUser`, beside `sessionUser` in
        # services/system/HttpServerRequest.hpp; gofractally/psibase#3386):
        # a token in a header is the account from wherever it is sent; the
        # session cookie is the account unless the request names another
        # host's origin, which is what a browser sends for a page of
        # another host, and then nobody asks: the answer is the address's,
        # as for any client that is not signed in. (Such a page cannot read
        # the answer in any case: the reply allows the supervisor's origin
        # alone. The rule is held here all the same.) A request that names
        # no origin at all is the case after this one.
        #
        # Fails if the session is taken as it comes (`getUser(request)`, not
        # passed through `nodeSessionUser` or `sessionUser`): the last two
        # answers are then alice's.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        token = Transact(a).login('alice')
        address = '203.0.113.60'
        def asks(headers):
            api = forwarded_api(a, address)
            api.session.headers.update(headers)
            return me(api)['identity']
        def page_of(label):
            return {'Origin': 'https://%s.%s' % (label, a.hostname)}
        bearer = {'Authorization': 'Bearer ' + token}
        cookie = {'Cookie': '__Host-SESSION=' + token}
        self.assertEqual(asks({}), 'ip:' + address)
        self.assertEqual(asks({**bearer, **page_of(SERVICE)}), 'account:alice')
        # No Origin, and the host's own: the request names no other host
        self.assertEqual(asks(cookie), 'account:alice')
        self.assertEqual(asks({**cookie, **page_of('x-usage')}), 'account:alice')
        # A page of another host
        self.assertEqual(asks({**cookie, **page_of(SERVICE)}), 'ip:' + address)
        # ... and a page that has no origin to name: a browser writes "null"
        # for a sandboxed frame, and for a form sent on by a redirect across
        # hosts. That is not this host's own page either.
        self.assertEqual(asks({**cookie, 'Origin': 'null'}), 'ip:' + address)

    @testutil.psinode_test
    def test_cookie_by_another_hosts_page_that_names_no_origin(self, cluster):
        # A PAGE OF ANOTHER HOST CAN HAVE A BROWSER ASK WITHOUT NAMING ITSELF
        # (gofractally/psibase#3386, second reading): a picture, a script, a
        # frame, a fetch in no-cors mode carry the host's cookie and no
        # Origin. The browser still says whose request it is, in a label no
        # page's script can set or remove (Sec-Fetch-Site): `same-site` and
        # `cross-site` are a page of another host. At a host of the node's
        # own services the cookie on such a request is nobody's
        # (`nodeSessionUser`, services/system/HttpServerRequest.hpp), and /me
        # answers with the address's figures.
        #
        # What stays the account, by the cookie alone: this host's own page
        # (`same-origin`), the address bar (`none`), a request with no label
        # (a program that is no browser), and a link or `location` from
        # another host's page (a top-level navigation by GET: the answer
        # goes to the person's own tab, and the page that linked reads
        # nothing). A token in a header is the account whatever the label.
        #
        # AN APP'S HOST IS NOT HELD TO THIS. Every entry into an app is a
        # navigation from the sign-in page's host, and the supervisor's page
        # fetches apps' files ahead in no-cors mode, both with the cookie
        # and no Origin: the last block asks both of an app's host and gets
        # alice, as before.
        #
        # Fails if /me takes the cookie on a request labelled as another
        # host's page's that is no top-level navigation (every such request
        # is listed with what it was answered); or if the rule reaches too
        # far: the labels and the navigation that are to stay the account,
        # at this host and at an app's.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        token = Transact(a).login('alice')
        address = '203.0.113.61'
        def asks(headers):
            api = forwarded_api(a, address)
            api.session.headers.update(headers)
            return me(api)['identity']
        bearer = {'Authorization': 'Bearer ' + token}
        cookie = {'Cookie': '__Host-SESSION=' + token}
        other = 'https://%s.%s' % (SERVICE, a.hostname)
        def labelled(site, mode=None, dest=None, referer=None):
            headers = {'Sec-Fetch-Site': site}
            if mode:
                headers['Sec-Fetch-Mode'] = mode
            if dest:
                headers['Sec-Fetch-Dest'] = dest
            if referer:
                headers['Referer'] = referer
            return headers
        link = labelled('same-site', 'navigate', 'document', other + '/')

        # The account
        self.assertEqual(asks(cookie), 'account:alice')
        self.assertEqual(asks({**cookie, **labelled('same-origin', 'cors', 'empty')}), 'account:alice')
        self.assertEqual(asks({**cookie, **labelled('none', 'navigate', 'document')}), 'account:alice')
        self.assertEqual(asks({**cookie, **link}), 'account:alice')
        self.assertEqual(asks({**cookie, **labelled('cross-site', 'navigate', 'document')}), 'account:alice')
        self.assertEqual(asks({**bearer, **labelled('same-site', 'no-cors', 'empty', other + '/')}), 'account:alice')

        # Nobody: what a page of another host has a browser ask without an
        # Origin. A picture, a fetch in no-cors mode, a frame (a navigation,
        # but not of the person's tab), a page that sends no Referer, and
        # the same from another site altogether.
        unnamed = [labelled('same-site', 'no-cors', 'image', other + '/page'),
                   labelled('same-site', 'no-cors', 'empty', other + '/page'),
                   labelled('same-site', 'no-cors', 'script', other + '/page'),
                   labelled('same-site', 'navigate', 'iframe', other + '/page'),
                   labelled('same-site'),
                   labelled('cross-site', 'no-cors', 'image'),
                   labelled('cross-site')]
        taken = [(headers, who) for headers in unnamed
                 for who in [asks({**cookie, **headers})] if who != 'ip:' + address]
        self.assertEqual(taken, [])

        # An app's host: the cookie with no Origin is the account, for the
        # link that enters the app and for the supervisor's page's fetch of
        # a file ahead of its use (no-cors, with the cookie)
        def whoami(headers):
            api = forwarded_api(a, address)
            api.session.headers.update(headers)
            with api.get('/common/whoami', service='explorer') as reply:
                return reply.status_code, (reply.json().get('account') if reply.status_code == 200 else None)
        supervisor = 'https://supervisor.%s' % a.hostname
        self.assertEqual(whoami({**cookie, **labelled('same-site', 'navigate', 'document', supervisor + '/')}), (200, 'alice'))
        self.assertEqual(whoami({**cookie, **labelled('same-site', 'no-cors', 'empty', supervisor + '/')}), (200, 'alice'))
        # ... and what the app's host serves at an address of its files is
        # served to that fetch as it is to a request with no label at all:
        # the same status and the same bytes, whatever this node has there
        def served(headers):
            api = forwarded_api(a, address)
            api.session.headers.update(headers)
            with api.get('/', service='explorer', allow_redirects=False) as reply:
                return reply.status_code, reply.content
        self.assertEqual(served({**cookie, **labelled('same-site', 'no-cors', 'empty', supervisor + '/')}), served(cookie))

    @testutil.psinode_test
    def test_cookie_that_is_nobody_at_a_node_services_host_is_charged_to_no_account(self, cluster):
        # WHO PAYS for what the case above asks. An account is charged for a
        # request only when the request is served as that account
        # (gofractally/psibase#2328), and x-http counts a request before any
        # service has seen it: so it reads the request's session by the rule
        # of whoever answers the host. At a host that one of the node's own
        # services answers that is the node rule (`nodeSessionUser`): a
        # cookie on a request that names no origin, and that the browser
        # labels as caused by a page of another host, is nobody's. Such a
        # request is counted as one with no session is: against the address
        # it came from, and not against the account the cookie names.
        #
        # What is charged to the account at that host, as before: the
        # cookie on a request with no label, and on a link the person
        # followed; a token in a header whatever the label. And at an APP'S
        # host nothing changes: the cookie with no Origin is the account
        # there whatever the label, served as it and charged to it.
        #
        # Fails if x-http reads the session by the app hosts' rule at every
        # host (`sessionUser`): the seven requests of the first block are
        # answered as the address and counted against alice. Fails too if
        # it asks the node rule at every host (the request to the app's
        # host is then counted against the address and that host), or
        # charges no cookie at a node service's host (alice's count does
        # not rise at the second block).
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        token = Transact(a).login('alice')
        address = '203.0.113.62'
        def asks(headers):
            api = forwarded_api(a, address)
            api.session.headers.update(headers)
            return me(api)['identity']
        def requests_of(name):
            row = identity(a, name)
            return int(row['total']['requests']) if row else 0
        def settled(name):
            """The count of an identity once it has stopped changing (rows are
            written once a second)"""
            last = requests_of(name)
            while True:
                time.sleep(1.5)
                now = requests_of(name)
                if now == last:
                    return now
                last = now
        def charged():
            # (to alice, to the address)
            return requests_of('account:alice'), requests_of('ip:' + address)
        bearer = {'Authorization': 'Bearer ' + token}
        cookie = {'Cookie': '__Host-SESSION=' + token}
        other = 'https://%s.%s' % (SERVICE, a.hostname)
        def labelled(site, mode=None, dest=None, referer=None):
            headers = {'Sec-Fetch-Site': site}
            if mode:
                headers['Sec-Fetch-Mode'] = mode
            if dest:
                headers['Sec-Fetch-Dest'] = dest
            if referer:
                headers['Referer'] = referer
            return headers
        alice_before = settled('account:alice')
        self.assertEqual(requests_of('ip:' + address), 0)

        # Nobody at x-usage's host: answered as the address, and counted
        # against the address
        unnamed = [labelled('same-site', 'no-cors', 'image', other + '/page'),
                   labelled('same-site', 'no-cors', 'empty', other + '/page'),
                   labelled('same-site', 'no-cors', 'script', other + '/page'),
                   labelled('same-site', 'navigate', 'iframe', other + '/page'),
                   labelled('same-site'),
                   labelled('cross-site', 'no-cors', 'image'),
                   labelled('cross-site')]
        for headers in unnamed:
            self.assertEqual(asks({**cookie, **headers}), 'ip:' + address, headers)
        # (counted, to one or the other: rows are written once a second)
        wait_for(lambda: sum(charged()) >= alice_before + len(unnamed))
        self.assertEqual((settled('account:alice'), requests_of('ip:' + address)),
                         (alice_before, len(unnamed)))

        # The account at x-usage's host: answered as alice, and counted
        # against alice
        link = labelled('same-site', 'navigate', 'document', other + '/')
        own = [cookie, {**cookie, **link},
               {**bearer, **labelled('same-site', 'no-cors', 'empty', other + '/')}]
        for headers in own:
            self.assertEqual(asks(headers), 'account:alice', headers)
        wait_for(lambda: sum(charged()) >= alice_before + len(unnamed) + len(own))
        self.assertEqual((settled('account:alice'), requests_of('ip:' + address)),
                         (alice_before + len(own), len(unnamed)))

        # An app's host, as before: the supervisor's page's fetch of a file
        # ahead of its use (no-cors, the cookie, no Origin) is alice's, and
        # is counted against alice and not against the host asked
        supervisor = 'https://supervisor.%s' % a.hostname
        host_before = requests_of('host:explorer')
        api = forwarded_api(a, address)
        api.session.headers.update(
            {**cookie, **labelled('same-site', 'no-cors', 'empty', supervisor + '/')})
        with api.get('/common/whoami', service='explorer') as reply:
            self.assertEqual((reply.status_code, reply.json().get('account')), (200, 'alice'))
        wait_for(lambda: sum(charged()) >= alice_before + len(unnamed) + len(own) + 1)
        self.assertEqual((settled('account:alice'), requests_of('ip:' + address)),
                         (alice_before + len(own) + 1, len(unnamed)))
        self.assertEqual(requests_of('host:explorer'), host_before)

    @testutil.psinode_test
    def test_failed_trial(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        anon = forwarded_api(a)
        from psinode import TransactionError
        with self.assertRaises(TransactionError):
            # more than alice has
            Transact(anon).push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, TOO_MUCH, "fail"), timeout=4)
        def failed():
            usage = me(anon)['usage']
            return usage if usage and int(usage['total']['trialFailed']) >= 1 else None
        total = counters(wait_for(failed)['total'])
        self.assertEqual(total['trxPushed'], 1)
        self.assertEqual(total['trialOk'], 0)

    @testutil.psinode_test
    def test_held_push(self, cluster):
        # A transaction pushed with `after=N` above the head is held and
        # tried later, by a run the node posts from a timer
        # (gofractally/psibase#2368). A timer is nobody, so what it posts
        # would be the node's; the run is posted for the account whose
        # session the push came with, and the trial, the signature check
        # and the count of pushed transactions are that account's, as an
        # ordinary push's are, and not local:node's.
        (a,) = cluster.complete(*testutil.generate_names(1))
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        key = PrivateKey()
        AuthSig(a).set_key('alice', key)
        a.wait(new_block())
        user = forwarded_api(a, '203.0.113.60')
        user.session.headers['Authorization'] = 'Bearer ' + Transact(a).login('alice', keys=[key])
        self.assertEqual(me(user)['identity'], 'account:alice')

        def credit(memo):
            return a.pack_signed_transaction(Transaction(a.get_tapos(), actions=[
                Action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 100, memo))],
                claims=[]), [key])
        def push(packed, after=None):
            query = 'wait_for=block' + ('&after=%d' % after if after is not None else '')
            with user.post('/push_transaction?' + query, service='transact',
                           headers={'Content-Type': 'application/octet-stream'}, data=packed) as reply:
                self.assertEqual(reply.status_code, 200, reply.text)
                push_reply_trace(reply)
                return reply.json()['block']['number']
        def head():
            return a.get_block_header()['blockNum']
        def total(name):
            row = identity(a, name)
            return row['total'] if row else {k: 0 for k in COUNTERS}
        def alice(n):
            usage = total('account:alice')
            return usage if usage['trxPushed'] >= n and usage['trialOk'] >= n and usage['verifyRuns'] >= n else None
        # What the node is charged that a pushed transaction costs
        charged = ['trxPushed', 'trialOk', 'trialFailed', 'trialNs', 'verifyRuns', 'verifyNs']

        # An ordinary push: tried at once, in the request's own name
        push(credit('at once'))
        one = wait_for(lambda: alice(1))
        self.assertEqual(one['trxPushed'], 1)
        self.assertEqual(one['trialOk'], 1)
        self.assertGreaterEqual(one['verifyRuns'], 1)
        # Rows are written together, once a second: what the node itself
        # was charged up to now
        time.sleep(2.5)
        node = total('local:node')

        # A held push. The head is read right after it changed, and the
        # transaction names the block two above it: the node holds it for
        # two blocks and it is in the block after those at the earliest (a
        # push that is tried at once is in the block after the head).
        packed = credit('held')
        was = head()
        while head() == was:
            time.sleep(0.01)
        was = head()
        begin = time.monotonic()
        block = push(packed, after=was + 2)
        self.assertGreaterEqual(block, was + 3)
        self.assertGreaterEqual(time.monotonic() - begin, 1.0)

        two = wait_for(lambda: alice(2))
        self.assertEqual(two['trxPushed'], 2)
        self.assertEqual(two['trialOk'], 2)
        self.assertEqual(two['trialFailed'], 0)
        self.assertEqual(two['verifyRuns'], 2 * one['verifyRuns'])
        self.assertGreater(two['trialNs'], one['trialNs'])
        self.assertGreater(two['verifyNs'], one['verifyNs'])
        # And none of it is the node's, now or a write later
        time.sleep(2.5)
        after = total('local:node')
        self.assertEqual({k: after[k] for k in charged}, {k: node[k] for k in charged})
        self.assertEqual(total('account:alice')['trxPushed'], 2)

    @testutil.psinode_test
    def test_run_origin_writer(self, cluster):
        # Which account a run is posted for is said by x-run alone. Another
        # local service, privileged like it and able to write the node's
        # session rows (the test's x-socklist), is refused by the node: its
        # request aborts with the node's words.
        (a,) = cluster.complete(*testutil.generate_names(1))
        XAdmin(a).install(os.path.join(testutil.test_packages(), "XSocketList.psi"))
        time.sleep(0.5)
        # The service is there and can read the node's session rows
        sockets = a.graphql(service='x-socklist', query='query { sockets { edges { node { fd } } } }')
        self.assertGreater(len(sockets['sockets']['edges']), 0)
        with a.get('/run-origin', service='x-socklist') as reply:
            self.assertEqual(reply.status_code, 500, reply.text)
            self.assertIn('Only x-run may say which account a run is posted for', reply.text)
            self.assertNotIn('written', reply.text)
        self.assertIsNone(identity(a, 'account:alice'))

    @testutil.psinode_test
    def test_signature_and_compile(self, cluster):
        # A signed transaction costs a signature check, and a transaction
        # that needs code this node has not compiled costs a compile. Both
        # are charged to whoever pushed the transaction.
        # The node uses the suite's shared store of compiled modules like every
        # other test node, so booting compiles nothing that was compiled
        # before. What must be new to it is only the code installed below. A
        # trial run waits a bounded time for a compile it starts (5 s by
        # default); the bound is raised here so that a slow compiler (LLVM)
        # does not turn the install into a retry.
        (a,) = cluster.complete(*testutil.generate_names(1), env={'PSIBASE_SPECULATIVE_COMPILE_MS': '120000'})
        a.boot(packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        key = PrivateKey()
        AuthSig(a).set_key('alice', key)
        a.wait(new_block())

        signer = forwarded_api(a, '198.51.100.20')
        Transact(signer).push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 100, "signed"), keys=[key])
        def verified():
            usage = me(signer)['usage']
            return usage if usage and int(usage['total']['verifyRuns']) >= 1 and int(usage['total']['trialOk']) >= 1 else None
        total = counters(wait_for(verified)['total'])
        self.assertEqual(total['trxPushed'], 1)
        self.assertGreaterEqual(total['verifyRuns'], 1)
        self.assertGreater(total['verifyNs'], 0)
        # An unsigned transaction from another client costs no signature check
        other = forwarded_api(a, '198.51.100.21')
        Transact(other).push_action('bob', SERVICE, 'transfer', transfer_args('bob', 'alice', 1, 100, "unsigned"))
        def pushed():
            usage = me(other)['usage']
            return usage if usage and int(usage['total']['trialOk']) >= 1 else None
        self.assertEqual(counters(wait_for(pushed)['total'])['verifyRuns'], 0)

        # New code: a copy of the Counter test package whose service has bytes
        # no node has seen, so that no store of compiled modules, shared or
        # the node's own, can already hold it.
        # New code: whoever pushes the transaction whose trial run has to
        # compile it pays for the compile; the others do not. The package
        # is installed by the operator's own client (local:unix) and first
        # called by an anonymous client.
        def compile_ns(api):
            return counters(me(api)['usage']['total'])['compileNs']
        before = {'signer': compile_ns(signer), 'other': compile_ns(other)}
        local_before = wait_for(lambda: identity(a, 'local:unix'))['total']['compileNs']
        a.install(sources=[unique_package_source(cluster.dir, 'Counter', 'service/counter.wasm')], packages=['Counter'])
        a.wait(new_block())
        caller = forwarded_api(a, '198.51.100.22')
        Transact(caller).push_action('bob', 'counter', 'inc', {"key":"","id":0})
        def compiled():
            local = identity(a, 'local:unix')['total']['compileNs'] - local_before
            usage = me(caller)['usage']
            called = int(usage['total']['compileNs']) if usage else 0
            return (local, called) if usage and int(usage['total']['trialOk']) >= 1 and local + called > 0 else None
        (local, called) = wait_for(compiled)
        print('compile charged: local:unix %d ns, the first caller %d ns' % (local, called))
        self.assertGreater(local + called, 0)
        self.assertEqual(compile_ns(signer), before['signer'])
        self.assertEqual(compile_ns(other), before['other'])

    @testutil.psinode_test
    async def test_websocket(self, cluster):
        (a,) = cluster.complete(*testutil.generate_names(1))
        XAdmin(a).install(os.path.join(testutil.test_packages(), "WSEcho.psi"))
        before = identity(a, 'local:unix')
        before = before['total'] if before else {k: 0 for k in COUNTERS}
        url = websocket_url(a, '/echo', service='x-echo')
        messages = ['lorem', 'ipsum', 'dolor', 'sit', 'amet']
        async with websockets.unix_connect(a.socketpath, url) as websocket:
            for message in messages:
                await websocket.send(message)
                await websocket.recv()
        size = sum(len(m) for m in messages)
        def echoed():
            row = identity(a, 'local:unix')
            return row if row and row['total']['messagesIn'] - before['messagesIn'] >= len(messages) and row['total']['messagesOut'] - before['messagesOut'] >= len(messages) else None
        total = wait_for(echoed)['total']
        self.assertEqual(total['messagesIn'] - before['messagesIn'], len(messages))
        self.assertEqual(total['messagesOut'] - before['messagesOut'], len(messages))
        self.assertGreaterEqual(total['bytesIn'] - before['bytesIn'], size)
        self.assertGreaterEqual(total['bytesOut'] - before['bytesOut'], size)

    @testutil.psinode_test
    def test_logged_in_peer(self, cluster):
        # A peer connection is recorded under the peer kind, also when the
        # peer logged in with an account: usage is tracked by peer and by
        # account, and a peer is a peer. Only the HTTP request that asked for
        # the connection, made before it was one, is the account's.
        a = cluster.make_node('a', p2p=False)
        b = cluster.make_node('b', p2p=False)
        a.boot(packages=['Minimal', 'Explorer'])
        with a.post('/users', service='x-peers', json={"account":"a","accept":True}) as reply:
            reply.raise_for_status()
        # p2p over local sockets uses the hostname psibase.localhost, and so
        # must the token (see test_connect.py)
        a.url = "http://psibase.localhost/"
        token = Transact(a).login('a')
        with b.post('/authorization', service='x-peers', json={"url": a.socketpath, "token": token}) as reply:
            reply.raise_for_status()
        b.connect(a)
        # b follows a's chain over the connection
        b.wait(new_block())
        a.wait(new_block())

        def peer_traffic():
            row = identity(a, 'peer:unix')
            return row if row and row['total']['messagesIn'] > 0 and row['total']['messagesOut'] > 0 else None
        peer = wait_for(peer_traffic)
        self.assertGreater(peer['total']['bytesOut'], 0)
        self.assertEqual(peer['total']['requests'], 0)
        # The account the peer logged in with has the upgrade request and
        # nothing of the connection's traffic
        account = wait_for(lambda: identity(a, 'account:a'))
        self.assertGreaterEqual(account['total']['requests'], 1)
        self.assertEqual(account['total']['messagesIn'], 0)
        self.assertEqual(account['total']['messagesOut'], 0)
        # and it stays that way as the connection goes on
        before = identity(a, 'peer:unix')['total']['messagesOut']
        a.wait(new_block())
        a.wait(new_block())
        wait_for(lambda: identity(a, 'peer:unix')['total']['messagesOut'] > before)
        self.assertEqual(identity(a, 'account:a')['total']['messagesOut'], 0)

    @testutil.psinode_test
    def test_forward(self, cluster):
        # A transaction pushed to one producer and forwarded to the others:
        # the node the client talked to charges the client; a node that
        # received it from a peer charges that peer connection (kind `peer`).
        prods = cluster.complete(*testutil.generate_names(3))
        a = testutil.boot_with_producers(prods, packages=['Minimal', 'Explorer', 'TestUsers'])
        a.wait(new_block())
        # alice signs: a forwarded transaction costs the receiving node a
        # signature check too, and the peer connection pays for it
        key = PrivateKey()
        AuthSig(a).set_key('alice', key)
        a.wait(new_block())
        entry = prods[2]
        entry.wait(new_block())
        time.sleep(2)
        peers_before = [kind_total(node, 'peer')['trxPushed'] for node in prods]
        verify_before = [kind_total(node, 'peer')['verifyRuns'] for node in prods]

        anon = forwarded_api(entry)
        Transact(anon).push_action('alice', SERVICE, 'transfer', transfer_args('alice', 'bob', 1, 100, "forward"), keys=[key])

        def pushed():
            usage = me(anon)['usage']
            return usage if usage and int(usage['total']['trialOk']) >= 1 else None
        self.assertEqual(wait_for(pushed)['identity'], 'ip:' + CLIENT)

        def forwarded():
            now = [kind_total(node, 'peer')['trxPushed'] for node in prods]
            return now if sum(now) > sum(peers_before) else None
        peers_after = wait_for(forwarded)
        # The entry node did not receive its own transaction from a peer
        self.assertEqual(peers_after[2], peers_before[2])
        self.assertGreaterEqual(counters(me(anon)['usage']['total'])['verifyRuns'], 1)
        def verified():
            now = [kind_total(node, 'peer') for node in prods]
            return now if sum(n['verifyRuns'] for n in now) > sum(verify_before) else None
        peer_totals = wait_for(verified)
        self.assertEqual(peer_totals[2]['verifyRuns'], verify_before[2])
        self.assertGreater(sum(n['verifyNs'] for n in peer_totals), 0)
        for node in prods[0:2]:
            # No client of these nodes pushed anything
            self.assertEqual(kind_total(node, 'ip')['trxPushed'], 0)
            self.assertEqual(kind_total(node, 'account')['trxPushed'], 0)
        # Peer traffic itself is counted on the peer connections
        self.assertGreater(kind_total(a, 'peer')['bytesIn'], 0)
        self.assertGreater(kind_total(a, 'peer')['messagesIn'], 0)

if __name__ == '__main__':
    testutil.main()

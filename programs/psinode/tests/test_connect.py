#!/usr/bin/python


from psinode import Cluster
from predicates import *
from services import Transact
import testutil
import time
import unittest
import websockets
from requests.exceptions import HTTPError
from test_ui_events import open_socket, websocket_url

class TestConnect(unittest.TestCase):
    @testutil.psinode_test
    def test_dedup(self, cluster):
        a = cluster.make_node('a')
        b = cluster.make_node('b')

        a.connect(b)
        b.connect(a)

        def one_connection(other):
            def fn(node):
                with node.get('/peers', service='x-peers') as reply:
                    reply.raise_for_status()
                    peers = reply.json()
                    print("peers: %s" % peers)
                    return len(peers) == 1 and other.socketpath in peers[0]['urls']
            return fn
        a.wait(one_connection(b))
        b.wait(one_connection(a))

    @testutil.psinode_test
    def test_auth(self, cluster):
        a = cluster.make_node('a', p2p=False)
        b = cluster.make_node('b', p2p=False)

        with self.assertRaises(HTTPError):
            b.connect(a)

        a.boot(packages=['Minimal', 'Explorer'])

        with a.post('/users', service='x-peers', json={"account":"a","accept":True}) as reply:
            reply.raise_for_status()
        # For now, p2p always uses the hostname psibase.localhost for local sockets.
        # This means the token also needs to use psibase.localhost.
        a.url = "http://psibase.localhost/"
        token = Transact(a).login('a')
        with b.post('/authorization', service='x-peers', json={"url": a.socketpath, "token": token}) as reply:
            reply.raise_for_status()

        b.connect(a)

    @testutil.psinode_test
    async def test_cookie_from_another_hosts_page_is_no_peer(self, cluster):
        # The peer socket is opened by nodes, and a node says who it is with
        # a token in a header. A browser sends x-peers' own session cookie
        # with a socket that a page of any host of the network opens, and
        # that is not the account speaking (gofractally/psibase#3386): such
        # a page opens no peer socket in the name of an account this node
        # takes as a peer.
        #
        # Fails if the opening request's session is taken as it comes
        # (`getUser(request)`, not passed through `nodeSessionUser` or
        # `sessionUser`): the socket of another host's page below then
        # opens, and the one that names "null" is then refused for its
        # origin (400) and no longer as nobody (401).
        a = cluster.make_node('a', p2p=False)
        a.boot(packages=['Minimal', 'Explorer'])
        with a.post('/users', service='x-peers', json={"account":"a","accept":True}) as reply:
            reply.raise_for_status()
        token = Transact(a).login('a')
        url = websocket_url(a, '/p2p', service='x-peers')
        bearer = {'Authorization': 'Bearer ' + token}
        cookie = {'Cookie': '__Host-SESSION=' + token}
        page = {'Origin': 'https://explorer.' + a.hostname}
        async def opens(headers):
            async with open_socket(a, url, headers):
                return True
        async def refused(headers):
            '''The status an opening request is refused with'''
            with self.assertRaises(websockets.exceptions.InvalidHandshake) as refusal:
                async with open_socket(a, url, headers):
                    pass
            # (the exception's shape depends on the version of the module)
            response = getattr(refusal.exception, 'response', None)
            return response.status_code if response is not None else refusal.exception.status_code

        # This node takes no peer it does not know
        self.assertEqual(await refused({}), 401)
        self.assertEqual(await refused(page), 401)
        # The account by its token in a header, from wherever it is sent
        self.assertTrue(await opens(bearer))
        self.assertTrue(await opens({**bearer, **page}))
        # The cookie on a request that names no page at all (a program that
        # is no browser, as this test is) is the account: `nodeSessionUser`,
        # the rule of a host of the node's own services, beside
        # `sessionUser` in services/system/HttpServerRequest.hpp
        self.assertTrue(await opens(cookie))
        # The cookie with a socket that a page of another host opens: nobody
        self.assertEqual(await refused({**cookie, **page}), 401)
        # ... and one opened by a page that has no origin to name (a
        # sandboxed frame: a browser writes "null"), which is not this
        # host's own page either
        self.assertEqual(await refused({**cookie, 'Origin': 'null'}), 401)

    @testutil.psinode_test
    def test_p2p_asked_without_a_handshake_is_told_so_first(self, cluster):
        # /p2p is a socket's address. A request there that is no socket's
        # handshake can open nothing, and is told so (426) before anything
        # is asked about who sent it: no session is read for it, and its
        # answer does not depend on one (gofractally/psibase#3386, second
        # reading).
        #
        # Fails if who sent the request is looked at first: on a node that
        # takes no peer it does not know, a plain request is then answered
        # 401 where it names nobody and 403 where it names an account that
        # is no peer. Every answer that is not the 426 is listed.
        a = cluster.make_node('a', p2p=False)
        a.boot(packages=['Minimal', 'Explorer'])
        token = Transact(a).login('a')
        page = {'Origin': 'https://explorer.' + a.hostname}
        senders = [('nobody', {}),
                   ('a token', {'Authorization': 'Bearer ' + token}),
                   ('a cookie', {'Cookie': '__Host-SESSION=' + token}),
                   ("a cookie, from another host's page", {'Cookie': '__Host-SESSION=' + token, **page})]
        told = []
        for who, headers in senders:
            with a.get('/p2p', 'x-peers', headers=headers) as reply:
                if reply.status_code != 426:
                    told.append((who, reply.status_code, reply.text[:60]))
        self.assertEqual(told, [])

if __name__ == '__main__':
    testutil.main()

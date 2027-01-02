#!/usr/bin/python

import asyncio
import unittest
from dataclasses import dataclass
from typing import Optional

import psio
from psio import u8, u32, u64
import websockets

import testutil
from psibase import AccountNumber, Action, MethodNumber, Transaction
from psinode import ChainPackContext, PrivateKey, key_claim
from services import Accounts, Transact, XAdmin
from test_ui_events import open_socket, websocket_url

NODE = 'a'
FROZEN = 'alicealice'
HELD = 'bobbobbob1'
APP = 'explorer'
OTHER_APP = 'packages'

ACCEPTED = 0
REFUSED_AS_FROZEN = 6
LINK_OPENED = 101

@dataclass
class IntroSend:
    id: u32
    to: AccountNumber
    app: AccountNumber
    kind: u8
    data: bytes
    instance: Optional[u64] = None

@dataclass
class IntroRequest:
    present: Optional[list[AccountNumber]] = None
    send: Optional[IntroSend] = None

@dataclass
class IntroHello:
    account: AccountNumber
    instance: u64

@dataclass
class IntroResult:
    id: u32
    status: u8

@dataclass
class IntroDelivery:
    sender: AccountNumber
    app: AccountNumber
    kind: u8
    data: bytes
    instance: u64

@dataclass
class IntroMessage:
    hello: Optional[IntroHello] = None
    result: Optional[IntroResult] = None
    delivery: Optional[IntroDelivery] = None

def bearer(token):
    return {'Authorization': 'Bearer ' + token}

def node_and_the_key_that_owns_the_first_account(cluster):
    a = cluster.make_node(NODE, p2p=False)
    a.boot(packages=['Minimal', 'Explorer', 'AuthSig'])
    owner = PrivateKey()
    for account in (FROZEN, HELD):
        Accounts(a).new_account(account)
    claim = key_claim(a.checkers(), owner.spki_der())
    a.push_action(FROZEN, 'accounts', 'claimOwner',
                  {'owner': {'verifier': claim.verifier, 'rawData': claim.rawData}}, keys=[owner])
    return a, owner

def answer_to_a_send_as(node, account):
    sent_as_it = Action(account, 'accounts', 'setAuthServ', {'authService': 'auth-any'})
    packed = node.pack_signed_transaction(Transaction(node.get_tapos(), actions=[sent_as_it], claims=[]))
    with node.post('/push_transaction?wait_for=block', service='transact',
                   headers={'Content-Type': 'application/octet-stream'}, data=packed) as reply:
        return reply.text

def owner_freezes_one_and_the_chain_holds_the_other(test, node, owner):
    freeze = ChainPackContext(node).pack_action_data('accounts', MethodNumber.parse('ownerFreeze'), {})
    node.push_action(FROZEN, 'transact', 'asOwner',
                     {'action': {'sender': FROZEN, 'service': 'accounts', 'method': 'ownerFreeze',
                                 'rawData': freeze}}, keys=[owner])
    node.push_action('accounts', 'accounts', 'freeze', {'accounts': [HELD], 'memo': None})
    test.assertIn(FROZEN + ' is frozen by its owner', answer_to_a_send_as(node, FROZEN))
    test.assertIn(HELD + ' is held', answer_to_a_send_as(node, HELD))

def account_of(node, signed_in):
    with node.get('/common/whoami', service='transact', headers=signed_in) as reply:
        reply.raise_for_status()
        return reply.json()['account']

class IntroSocket:
    def __init__(self, websocket):
        self.websocket = websocket
        self.sent = 0
    async def next(self):
        return psio.from_pssz(IntroMessage, await asyncio.wait_for(self.websocket.recv(), 10))
    async def account(self):
        return str((await self.next()).hello.account)
    async def present(self, *apps):
        await self.websocket.send(psio.to_pssz(IntroRequest(present=[AccountNumber.parse(app) for app in apps])))
        return (await self.next()).result.status
    async def send(self, to, data, app=APP):
        self.sent += 1
        message = IntroSend(self.sent, AccountNumber.parse(to), AccountNumber.parse(app), 0, data)
        await self.websocket.send(psio.to_pssz(IntroRequest(send=message)))
        result = (await self.next()).result
        assert result.id == self.sent, result
        return result.status
    async def delivered(self):
        delivery = (await self.next()).delivery
        return (str(delivery.sender), str(delivery.app), delivery.data)

def intro_socket(node, token):
    with node.post('/ticket', service='x-intro', headers=bearer(token)) as reply:
        reply.raise_for_status()
        ticket = reply.json()['ticket']
    return open_socket(node, websocket_url(node, '/socket', service='x-intro') + '?ticket=' + ticket, {})

class TestFrozenSignIn(unittest.TestCase):
    @testutil.psinode_test
    async def test_a_frozen_account_receives_and_does_not_send(self, cluster):
        a, owner = node_and_the_key_that_owns_the_first_account(cluster)
        a.install_local(['XIntro'])
        transact = Transact(a)
        async with intro_socket(a, transact.login(FROZEN)) as opened_before, \
                   intro_socket(a, transact.login(HELD)) as others:
            frozen, held = IntroSocket(opened_before), IntroSocket(others)
            self.assertEqual(await frozen.account(), FROZEN)
            self.assertEqual(await held.account(), HELD)
            self.assertEqual(await frozen.present(APP), ACCEPTED)
            self.assertEqual(await held.present(APP, OTHER_APP), ACCEPTED)
            self.assertEqual(await frozen.send(HELD, b'before'), ACCEPTED)
            self.assertEqual(await held.delivered(), (FROZEN, APP, b'before'))

            owner_freezes_one_and_the_chain_holds_the_other(self, a, owner)

            self.assertEqual(await frozen.send(HELD, b'after'), REFUSED_AS_FROZEN)
            self.assertEqual(await held.send(FROZEN, b'to the frozen'), ACCEPTED)
            self.assertEqual(await frozen.delivered(), (HELD, APP, b'to the frozen'))
            self.assertEqual(await frozen.present(APP, OTHER_APP), ACCEPTED)
            self.assertEqual(await held.send(FROZEN, b'by its new label', OTHER_APP), ACCEPTED)
            self.assertEqual(await frozen.delivered(), (HELD, OTHER_APP, b'by its new label'))

            async with intro_socket(a, transact.login(FROZEN)) as opened_after:
                again = IntroSocket(opened_after)
                self.assertEqual(await again.account(), FROZEN)
                self.assertEqual(await again.present(APP), ACCEPTED)
                self.assertEqual(await again.send(HELD, b'after'), REFUSED_AS_FROZEN)
                self.assertEqual(await held.send(FROZEN, b'to both'), ACCEPTED)
                self.assertEqual(await frozen.delivered(), (HELD, APP, b'to both'))
                self.assertEqual(await again.delivered(), (HELD, APP, b'to both'))

    @testutil.psinode_test
    async def test_the_peer_list_lets_in_no_frozen_account(self, cluster):
        a, owner = node_and_the_key_that_owns_the_first_account(cluster)
        for account in (FROZEN, HELD):
            with a.post('/users', service='x-peers', json={'account': account, 'accept': True}) as reply:
                reply.raise_for_status()
        url = websocket_url(a, '/p2p', service='x-peers')
        async def link(headers):
            try:
                async with open_socket(a, url, headers):
                    return LINK_OPENED
            except websockets.exceptions.InvalidHandshake as refused:
                response = getattr(refused, 'response', None)
                return response.status_code if response is not None else refused.status_code
        transact = Transact(a)
        before = {account: bearer(transact.login(account)) for account in (FROZEN, HELD)}
        self.assertEqual(await link(before[FROZEN]), LINK_OPENED)
        self.assertEqual(await link(before[HELD]), LINK_OPENED)
        self.assertEqual(await link(bearer(transact.login(NODE))), 403)
        self.assertEqual(await link({}), 401)

        owner_freezes_one_and_the_chain_holds_the_other(self, a, owner)

        after = {account: bearer(transact.login(account)) for account in (FROZEN, HELD)}
        for signed_in in (before[FROZEN], after[FROZEN]):
            self.assertEqual(await link(signed_in), 403)
            self.assertEqual(account_of(a, signed_in), FROZEN)
        for signed_in in (before[HELD], after[HELD]):
            self.assertEqual(await link(signed_in), LINK_OPENED)

        config = XAdmin(a).get_config()
        config['p2p'] = True
        XAdmin(a).set_config(config)
        self.assertEqual(await link(before[FROZEN]), LINK_OPENED)

if __name__ == '__main__':
    testutil.main()

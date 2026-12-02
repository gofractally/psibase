#!/usr/bin/env python3
"""The exchange's client plugin and terminal view against a real node.

Boots a chain of its own, installs the Exchange package beside the
runtime's, seeds a market with the `psibase` tool (two tokens2 tokens
nobody can recall or change, a relay, resting orders on both sides, a few
trades, a stop), and checks, through `clpsi call` and the headless terminal:

  X1  the reads: markets, a market opened with both sides of its book at one
      block, the book's pages and running totals, executions, bars, a
      token; every list a connection, forward or backward only as it says
  X2  the events ARRIVE: an open session is told of another account's trade
      (the service's public marketChanged) and of its own order (its own
      positionChanged and fundsMoved), and what the plugin holds is changed
      by them with no read asked for
  X3  the signed-in user's own lists (orders, stops, lending, liquidity),
      and that nobody else is answered them
  X5  a request with no session: refused by the node (401: the host is not
      public); on a host THE TEST made public, the public fields answer and
      an account's own lists do not
  X4  the terminal view: the markets, a market's book with its executions,
      the chart of characters, the user's positions; keys and pointing
  X6  every command, through `clpsi call exchange <method>`: for each family
      (spot, limit/cancel/settle, stops, margin, lending, liquidity,
      liquidate/process/renew, create_market, settle_all) one that succeeds
      and one the service refuses in its own words
  X7  funds: a deposit and a withdrawal, each ONE transaction made of the
      wallet's plugin's transfer (deposit_into / withdraw_from) and shown to
      the user because it crosses apps; the trading balance before and
      after; the user's wallet balance asked of the wallet's plugin, which
      the user allows for one account and refuses for another

Usage:
  exchange_test.py [--keep] [--from x5|x4|x6|x7]   (--from: on the chain a run with --keep left)

Environment (defaults in brackets):
  CLPSI          the clpsi binary   [~/psibase-exchange-clp-target/rust/release/clpsi]
  CLPSI_NODE     psinode, rust/release/psibase, share/psibase/packages   [~/psibase-clpsi-node-own]
  EXCHANGE_PSI   the Exchange package (built with cargo-psibase)
                 [~/psibase-exchange-clp-target/wasm32-wasip1/release/packages/Exchange.psi]
  EXCHANGE_DEV   a directory with the exchange's client-plugin.wasm and cli.view.wasm   [/tmp/exch-dev/exchange]
  CLPSI_PORT     [8753]      CLPSI_CHAIN  [/tmp/exch-chain]

The helpers (a user with a vault of its own, `clpsi call`, the headless
terminal, the chain's boot) are wallet_test.py's, imported: this file adds
the exchange's phases and edits nothing there. It is not wired into ctest.
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
import zipfile

HOME = os.path.expanduser('~')
os.environ.setdefault('CLPSI', HOME + '/psibase-exchange-clp-target/rust/release/clpsi')
os.environ.setdefault('CLPSI_NODE', HOME + '/psibase-clpsi-node-own')
os.environ.setdefault('CLPSI_PORT', '8753')
os.environ.setdefault('CLPSI_CHAIN', '/tmp/exch-chain')
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wallet_test as wt  # noqa: E402
from wallet_test import check, psibase, push  # noqa: E402

PSI = os.environ.get('EXCHANGE_PSI', HOME + '/psibase-exchange-clp-target/wasm32-wasip1/release/packages/Exchange.psi')
DEV = os.environ.get('EXCHANGE_DEV', '/tmp/exch-dev/exchange')
SOURCE = wt.CHAIN + '-packages'

# The market the test makes: base 8 decimals ("BTC"), quote 4 ("USD").
# A lot is 0.0001 base; one tick is 0.0001 quote a lot, which is 1 quote a
# whole base. The relay starts at 2 base and 130,000 quote: 65,000.
LOT, TICK = 10_000, 1
BASE_RESERVE, QUOTE_RESERVE = 200_000_000, 1_300_000_000


class Trader(wt.User):
    """A user whose clpsi also loads the exchange's modules from disk."""

    def __init__(self, name):
        super().__init__(name)
        self.dev = self.dev + ['--dev', 'exchange=' + DEV]

    def key_file(self):
        """The account's private key as a file the `psibase` tool signs with."""
        path = self.home + '/%s.pem' % self.name
        if not os.path.exists(path):
            open(path, 'w').write(self.clpsi('key', 'export', self.name, '--pem'))
            os.chmod(path, 0o600)
        return path

    def act(self, actions):
        """Actions of this account, signed with its key by the `psibase` tool."""
        psibase('push', '-s', self.key_file(), '-', stdin=json.dumps(actions))

    def headless(self, keys, size='110x34', **kw):
        return super().headless(keys, size=size, app='exchange', **kw)


def package_source():
    """A package repository of one: the Exchange package and its index."""
    if os.path.exists(SOURCE):
        os.makedirs('/tmp/trash', exist_ok=True)
        shutil.move(SOURCE, '/tmp/trash/exch-packages-%d' % int(time.time()))
    os.makedirs(SOURCE)
    shutil.copy(PSI, SOURCE + '/Exchange.psi')
    meta = json.loads(zipfile.ZipFile(PSI).read('meta.json'))
    meta['file'] = 'Exchange.psi'
    meta['sha256'] = hashlib.sha256(open(PSI, 'rb').read()).hexdigest()
    json.dump([meta], open(SOURCE + '/index.json', 'w'))


def show(title, screen):
    print('  -- %s --' % title)
    for line in screen.rstrip().split('\n'):
        print('  | ' + line)


def q(units):
    """An amount as the token service's actions take it."""
    return {'value': units}


def graphql(user, service, query, raw=False):
    """A query sent to a service as `user` (their token), outside clpsi."""
    token = json.load(open(user.home + '/session.json'))['token']
    reply = subprocess.run(['curl', '-sS', '--unix-socket', wt.CHAIN + '/socket', 'http://%s.psibase.localhost/graphql' % service,
                            '-H', 'Content-Type: application/graphql', '-H', 'Authorization: Bearer ' + token, '-d', query],
                           capture_output=True, text=True).stdout
    return reply if raw else json.loads(reply)['data']


def exchange(sender, method, data):
    return {'sender': sender, 'service': 'exchange', 'method': method, 'data': data}


def tokens(sender, method, data):
    return {'sender': sender, 'service': 'tokens2', 'method': method, 'data': data}


def own(account):
    """An account's own balance, as an address of the token ledger."""
    return {'trustee': account, 'beneficiary': account, 'kind': 0, 'tag': ''}


def trading(account):
    """What the exchange holds for an account: `exchange.<account>.16`."""
    return {'trustee': 'exchange', 'beneficiary': account, 'kind': 16, 'tag': ''}


def transfer(sender, token, source, to, units, memo='test'):
    return tokens(sender, 'transfer', {'token_id': token, 'from': source, 'to': to, 'amount': q(units), 'memo': memo,
                                       'data': '', 'requireAck': False})


def seed():
    """Two tokens, a market, resting orders, trades and a stop, made by
    accounts anybody may act as (`maker`, `taker`): the test's fixtures."""
    package_source()
    psibase('install', '--package-source', wt.NODE + '/share/psibase/packages', '--package-source', SOURCE, '-y', 'Exchange')
    for name in ('maker', 'taker'):
        psibase('create', '-i', name)
        push([{'sender': 'prod', 'service': 'genesis', 'method': 'welcome', 'data': {'account': name}}])
    # Which numbers the two new tokens get: the next two after the last.
    alice = wt.USERS[0]
    last = 0
    for token in range(1, 40):
        if alice.call('exchange', 'token', {'id': token}) is None:
            break
        last = token
    base, quote = last + 1, last + 2
    push([tokens('maker', 'create', {'precision': 8, 'max_issued': q(10 ** 15)}),
          tokens('maker', 'create', {'precision': 4, 'max_issued': q(10 ** 15)})])
    push([tokens('maker', 'mint', {'token_id': base, 'amount': q(10 ** 12), 'memo': 'test'}),
          tokens('maker', 'mint', {'token_id': quote, 'amount': q(10 ** 13), 'memo': 'test'})])
    check(alice.call('exchange', 'token', {'id': base}) == {'id': base, 'symbol': '#%d' % base, 'precision': 8},
          'a token is read by its number: its precision, and its number where it has no symbol')
    # Tokens nobody can recall or change (so that the market takes margin):
    # unrecallable, and the NFT that carries each token's control burned.
    owned = graphql(alice, 'tokens2', 'query{b:token(tokenId:%d){nft} q:token(tokenId:%d){nft}}' % (base, quote))
    push([tokens('maker', 'setTokenConf', {'token_id': token, 'index': 0, 'enabled': True}) for token in (base, quote)])
    push([{'sender': 'maker', 'service': 'nft', 'method': 'burn', 'data': {'nftId': owned[side]['nft']}} for side in 'bq'])
    # Before the exchange offers a token nobody can deposit it: the token
    # service refuses, in its own words. Anybody may have it offered.
    refused = subprocess.run([wt.PSIBASE, 'push', '-', *wt.API], input=json.dumps([transfer('maker', base, own('maker'), trading('maker'), 1)]),
                             capture_output=True, text=True)
    check(refused.returncode != 0 and 'the trustee does not offer one' in refused.stderr,
          'a deposit of a token the exchange has not offered is refused by the token service')
    push([exchange('maker', 'offer', {'token': base}), exchange('maker', 'offer', {'token': quote})])
    # The taker and alice accept the two tokens and are paid by the maker;
    # then everybody deposits: one transfer into what the exchange holds
    # for them.
    for name, send in (('taker', push), ('alice', alice.act)):
        send([tokens(name, 'setState', {'token_id': base, 'state': 1}), tokens(name, 'setState', {'token_id': quote, 'state': 1})])
        push([transfer('maker', base, own('maker'), own(name), 10 ** 10), transfer('maker', quote, own('maker'), own(name), 10 ** 11)])
    for name, send in (('maker', push), ('taker', push), ('alice', alice.act)):
        send([transfer(name, base, own(name), trading(name), 5 * 10 ** 9, 'deposit'),
              transfer(name, quote, own(name), trading(name), 5 * 10 ** 10, 'deposit')])
    push([exchange('maker', 'create', {'base': base, 'quote': quote, 'base_amount': BASE_RESERVE, 'quote_amount': QUOTE_RESERVE,
                                       'base_lot': LOT, 'quote_tick': TICK})])
    return base, quote


def market_id(alice):
    page = alice.call('exchange', 'markets', {'page': {'first': 10}})
    check(len(page['edges']) == 1 and not page['pageInfo']['hasNextPage'] and page['block'] > 0,
          'markets is a connection: one market, no more, read at block %d' % page['block'])
    return int(page['edges'][0]['node']['id'])


def x1_reads(alice, base, quote):
    print('X1  the reads')
    market = market_id(alice)
    # Resting orders on both sides, away from the relay's 65,000.
    bids = [64_900, 64_800, 64_700, 64_600]
    asks = [65_100, 65_200, 65_300]
    push([exchange('maker', 'limit', {'market': market, 'bid': True, 'price': p, 'amount': p * TICK * 20}) for p in bids])
    push([exchange('maker', 'limit', {'market': market, 'bid': False, 'price': p, 'amount': LOT * 30}) for p in asks])
    opened = alice.call('exchange', 'open', {'market': market})
    check(opened['pair'] == '#%d/#%d' % (base, quote) and opened['price'] == '65,000' and opened['min_size'] == '0.0001'
          and opened['price_step'] == '1' and opened['mode'] == 'Margin enabled' and not opened['funding_paused'],
          'a market opened: its pair, the relay\'s price 65,000, its lot and step, margin enabled (%s)' % opened['pair'])
    check(opened['spread'] == '200' and opened['spread_percent'] == '0.3076%',
          'the spread is the best ask less the best bid: 200, 0.3076%')
    check(opened['base_liquidity'] == '2' and opened['quote_liquidity'] == '130,000' and opened['block'] > 0,
          'the relay\'s reserves as text, as of block %d' % opened['block'])
    # `clpsi call` is a new plugin each time: the book is of the market a
    # session opened, so the book is read in a session.
    session = alice.session('exchange')
    try:
        session.call('open', {'market': market})
        side = session.call('book', {'market': market, 'bid': True, 'page': {'first': 3}})
        prices = [e['node']['price'] for e in side['edges']]
        check(prices == ['64,900', '64,800', '64,700'] and side['pageInfo']['hasNextPage'],
              'the bids from the best price, three of four, with more: %s' % prices)
        check([e['node']['size_text'] for e in side['edges']] == ['0.002'] * 3
              and [e['node']['total_base_text'] for e in side['edges']] == ['0.002', '0.004', '0.006'],
              'each level its size in whole lots and the running total')
        rest = session.call('book', {'market': market, 'bid': True, 'page': {'first': 3, 'after': side['pageInfo']['endCursor']}})
        check([e['node']['price'] for e in rest['edges']] == ['64,600'] and not rest['pageInfo']['hasNextPage']
              and rest['edges'][0]['node']['total_base_text'] == '0.008',
              'the page after a cursor: the fourth level, its total running on, no more')
        offers = session.call('book', {'market': market, 'bid': False, 'page': {'first': 10}})
        check([e['node']['price'] for e in offers['edges']] == ['65,100', '65,200', '65,300']
              and offers['edges'][0]['node']['size_text'] == '0.003',
              'the asks from the best price')
        check('from its start' in (session.fails('book', {'market': market, 'bid': True, 'page': {'last': 3}}) or ''),
              'a book is read from its best price only: `last` is refused in words')
        summary = session.call('summary')
        check(summary['market'] == market and summary['block'] >= side['block'] and summary['user'] == 'alice',
              'the summary: which market is held and as of which block')
        first = session.call('open', {'market': market})['block']
    finally:
        session.close()
    # Trades by the taker: sells and buys, through the relay and the book.
    # (Small ones: the relay's price stays between the best bid and ask.)
    for sell, amount in ((True, 50_000), (False, 300_000), (True, 20_000), (False, 400_000)):
        push([exchange('taker', 'trade', {'market': market, 'sell_base': sell, 'amount': amount, 'min_output': 1, 'max_events': 64})])
        time.sleep(1.2)
    tape = alice.call('exchange', 'trades', {'market': market, 'page': {'first': 3}})
    check(len(tape['edges']) == 3 and tape['pageInfo']['hasNextPage'] and tape['block'] > first,
          'executions, the newest first: three of four, more, read at block %d' % tape['block'])
    newest = tape['edges'][0]['node']
    check(newest['sell'] is False and newest['kind'] == 'trade' and len(newest['time']) == 8 and newest['price'].startswith('65,'),
          'an execution says its side, what it averaged and when: %s' % json.dumps(newest))
    older = alice.call('exchange', 'trades', {'market': market, 'page': {'first': 3, 'after': tape['pageInfo']['endCursor']}})
    check(len(older['edges']) == 1 and not older['pageInfo']['hasNextPage'] and older['edges'][0]['node']['sell'] is True,
          'the page after: the first trade, a sale, and no more')
    ids = [e['node']['id'] for e in tape['edges'] + older['edges']]
    check(ids == sorted(ids, reverse=True) and len(set(ids)) == 4, 'four executions, none twice, in the order of the chain')
    bars = alice.call('exchange', 'candles', {'market': market, 'interval': 5, 'page': {'last': 30}})
    nodes = [e['node'] for e in bars['edges']]
    check(len(nodes) >= 2 and [n['time'] for n in nodes] == sorted(n['time'] for n in nodes) and all(n['time'] % 5 == 0 for n in nodes),
          'bars of five seconds in the order of time: %d of them' % len(nodes))
    check(sum(n['trades'] for n in nodes) == 4 and not nodes[-1]['complete'] and all(n['complete'] for n in nodes[:-1]),
          'the four trades are in the bars; the last bar is the one still open')
    check(all(int(n['low']) <= int(n['open']) <= int(n['high']) and int(n['low']) <= int(n['close']) <= int(n['high']) for n in nodes)
          and nodes[-1]['close_text'].startswith('65,') and nodes[-1]['label'].count(':') == 2,
          'a bar\'s prices hold together; its close as a price (%s) and its time as a label (%s)' % (nodes[-1]['close_text'], nodes[-1]['label']))
    one = alice.call('exchange', 'candles', {'market': market, 'interval': 5, 'page': {'last': 1}})
    check(len(one['edges']) == 1 and one['pageInfo']['hasPreviousPage'] and one['edges'][0]['node']['time'] == nodes[-1]['time'],
          '`last: 1` is the latest bar, with older ones before it')
    before = alice.call('exchange', 'candles', {'market': market, 'interval': 5, 'page': {'last': 30, 'before': one['pageInfo']['startCursor']}})
    check([e['node']['time'] for e in before['edges']] == [n['time'] for n in nodes[:-1]],
          'the bars before a cursor: the completed ones')
    minute = alice.call('exchange', 'candles', {'market': market, 'interval': 60, 'page': {'last': 5}})
    check(sum(e['node']['trades'] for e in minute['edges']) == 4, 'the same trades in bars of a minute')
    refused = alice.clpsi('call', 'exchange', 'candles', json.dumps({'market': market, 'interval': 7, 'page': {'last': 5}}), ok=False)
    check(refused.returncode != 0 and '5, 15, 60, 3600 or 86400' in refused.stderr, 'a bar length the service does not keep is refused in words')
    refused = alice.clpsi('call', 'exchange', 'open', json.dumps({'market': 999}), ok=False)
    check(refused.returncode != 0 and 'there is no market 999' in refused.stderr, 'a market that does not exist: said')
    return market


def x2_events(alice, market, quote):
    print('X2  the events arrive')
    session = alice.session('exchange')
    try:
        before = session.call('open', {'market': market})
        for _ in range(40):
            if session.call('summary')['live']:
                break
            time.sleep(0.25)
        check(session.call('summary')['live'] is True, 'an opened market is followed: the node answered the subscription')
        funds = session.call('funds', {'tokens': [quote]})
        check(len(funds) == 1 and funds[0]['held'] == 5 * 10 ** 10 and funds[0]['held_text'].startswith('5,000,000'),
              'alice\'s trading balance: what she deposited (%s)' % funds[0]['held_text'])
        session.drain()
        # ANOTHER account trades. Nothing is asked of the node by this
        # session: the service's public marketChanged changes what is held.
        push([exchange('taker', 'trade', {'market': market, 'sell_base': False, 'amount': 500_000, 'min_output': 1, 'max_events': 64})])
        changed = session.wait('market_changed', 20)
        check(int(changed.get('market', 0)) == market, 'a public event arrived: the views are told the market changed')
        held = session.call('market', {'id': market})
        check(held['block'] > before['block'] and held['y'] != before['y'] and held['price'] != before['price'],
              'what the plugin holds IS the relay as the other account\'s trade left it, with no read asked for: %s at block %d (was %s at %d)'
              % (held['price'], held['block'], before['price'], before['block']))
        executed = session.wait('executed', 20)
        check(int(executed.get('market', 0)) == market, 'and that something executed (the executions and bars are asked for again)')
        # Her OWN action: the owner's events (positionChanged, fundsMoved)
        # reach her session, and the level she posted is in the book held.
        session.drain()
        session.call('limit', {'market': market, 'bid': True, 'price': 63_000, 'amount': 63_000 * TICK * 2})
        # (The plugin tells its views in this order: book, positions, funds.)
        session.wait('book_changed', 20)
        session.wait('positions_changed', 20)
        moved = session.wait('funds_changed', 20)
        check(int(moved.get('token', 0)) == quote, 'her own events arrived: her position changed, and her funds in the quote token')
        after = session.call('funds', {'tokens': [quote]})
        check(after[0]['held'] == 5 * 10 ** 10 - 63_000 * TICK * 2, 'her trading balance is less what the order committed')
        bids = session.call('book', {'market': market, 'bid': True, 'page': {'first': 10}})
        check('63,000' in [e['node']['price'] for e in bids['edges']], 'the level she posted is in the book the plugin holds, put there by the event')
        session.drain()
        session.call('cancel', {'market': market, 'bid': True, 'price': 63_000})
        session.wait('book_changed', 20)
        session.wait('positions_changed', 20)
        bids = session.call('book', {'market': market, 'bid': True, 'page': {'first': 10}})
        check('63,000' not in [e['node']['price'] for e in bids['edges']], 'cancelled: the level left the book that is held')
        check(session.call('funds', {'tokens': [quote]})[0]['held'] == 5 * 10 ** 10, 'and her funds are back in her trading balance')
    finally:
        session.close()


def x3_own(alice, bob, market, base, quote):
    print('X3  the signed-in user\'s own')
    alice.act([exchange('alice', 'limit', {'market': market, 'bid': True, 'price': 64_000, 'amount': 64_000 * TICK * 5}),
               exchange('alice', 'limit', {'market': market, 'bid': False, 'price': 66_000, 'amount': LOT * 7}),
               exchange('alice', 'stop', {'market': market, 'sell_base': True, 'trigger': 60_000, 'amount': LOT * 3}),
               exchange('alice', 'addliq', {'market': market, 'shares': 1000})])
    # A user's own lists are for the app's own view: a session is one.
    session = alice.session('exchange')
    try:
        orders = session.call('orders', {'market': 0, 'page': {'first': 10}})
        rows = [(e['node']['bid'], e['node']['price'], e['node']['remaining'], e['node']['status']) for e in orders['edges']]
        check(rows == [(False, '66,000', '0.0007 #%d' % base, 'open'), (True, '64,000', '0.0005 #%d' % base, 'open')] and orders['block'] > 0,
              'alice\'s two orders, each with what is still offered: %s' % rows)
        one = session.call('orders', {'market': market, 'page': {'first': 1}})
        check(len(one['edges']) == 1 and one['pageInfo']['hasNextPage'], 'a page of one, with more')
        rest = session.call('orders', {'market': market, 'page': {'first': 5, 'after': one['pageInfo']['endCursor']}})
        check(len(rest['edges']) == 1 and not rest['pageInfo']['hasNextPage'] and rest['edges'][0]['node']['bid'] is True, 'the page after its cursor')
        stops = session.call('stops', {'page': {'first': 10}})
        check(len(stops['edges']) == 1 and stops['edges'][0]['node']['status'] == 'armed' and stops['edges'][0]['node']['trigger'] == '60,000'
              and stops['edges'][0]['node']['remaining'] == '0.0003 #%d' % base and stops['edges'][0]['node']['sell'] is True,
              'her stop: armed at 60,000 with what is set aside')
        shares = session.call('liquidity', {'market': market, 'page': {'first': 10}})
        check(len(shares['edges']) == 1 and int(shares['edges'][0]['node']['shares']) == 1000 and ' + ' in shares['edges'][0]['node']['worth'],
              'her share of the relay and what it is worth: %s' % shares['edges'][0]['node']['worth'])
        check(session.call('loans', {'market': 0, 'page': {'first': 10}})['edges'] == []
              and session.call('lending', {'market': 0, 'page': {'first': 10}})['edges'] == [], 'no loans and nothing lent: empty lists')
    finally:
        session.close()
    theirs = bob.session('exchange')
    try:
        check(theirs.call('orders', {'market': 0, 'page': {'first': 10}})['edges'] == [] and theirs.call('stops', {'page': {'first': 10}})['edges'] == [],
              'bob is answered his own lists: nothing of alice\'s')
    finally:
        theirs.close()
    # The service itself refuses a request for somebody else's.
    reply = graphql(bob, 'exchange', 'query{orders(user:"alice", first:5){edges{cursor}}}', raw=True)
    check('permission denied' in reply and '"edges"' not in reply, 'the query service itself answers alice\'s orders to alice only: bob is refused')


def anonymous(query):
    """A query with no session at all: the status and the body."""
    reply = subprocess.run(['curl', '-sS', '--unix-socket', wt.CHAIN + '/socket', 'http://exchange.psibase.localhost/graphql',
                            '-H', 'Content-Type: application/graphql', '-d', query, '-w', '\n%{http_code}'],
                           capture_output=True, text=True).stdout
    body, _, status = reply.rpartition('\n')
    return int(status), body


def x5_no_session(market):
    print('X5  a request with no session')
    public = 'query{market(id:%d){id baseFunded} markets(first:2){edges{node{id baseFunded}}} book(market:%d,bid:true,first:1){edges{node{price}}} trades(market:%d,first:1){edges{node{eventId}}} candles(market:%d,interval:60,first:1){edges{node{time}}} token(id:1){id}}' % ((market,) * 4)
    status, body = anonymous(public)
    check(status == 401 and '"data"' not in body,
          'the exchange\'s host is not public: a request with no session is refused before the service runs (401)')
    # THE TEST makes the host public here, to check what the query service
    # then answers nobody. It is not the package's default: whether the
    # exchange serves visitors who are not signed in is its owner's to decide.
    # (The exchange's account pays for that action: it is given fuel first.)
    push([{'sender': 'prod', 'service': 'genesis', 'method': 'welcome', 'data': {'account': 'exchange'}}])
    push([{'sender': 'exchange', 'service': 'http', 'method': 'setPublic', 'data': {'isPublic': True}}])
    time.sleep(1.5)
    status, body = anonymous(public)
    data = json.loads(body).get('data') or {}
    check(status == 200 and data.get('market', {}).get('id') == str(market) and data['book']['edges'] and data['trades']['edges']
          and data['candles']['edges'] and data['token']['id'] == 1,
          'on a host its app made public (by this test), the public fields answer nobody: market, markets, book, trades, candles, token')
    check(data['market']['baseFunded'] is True and data['markets']['edges'][0]['node']['baseFunded'] is None,
          'a book\'s backing is answered by market(id) and is null in the list')
    for field in ('orders(user:"alice", first:1){edges{cursor}}', 'loans(user:"alice", first:1){edges{cursor}}',
                  'lenders(user:"alice", first:1){edges{cursor}}', 'liquidity(user:"alice", first:1){edges{cursor}}',
                  'stops(user:"alice", first:1){edges{cursor}}', 'order(user:"alice", market:%d, bid:true, price:64000){price}' % market,
                  'loan(user:"alice", market:%d, long:true, price:1){price}' % market, 'stop(user:"alice", generation:1){status}'):
        status, body = anonymous('query{%s}' % field)
        check('permission denied' in body and '"edges"' not in body and '"price"' not in body and '"status"' not in body,
              'nobody is answered an account\'s own: %s' % field.split('(')[0])
    push([{'sender': 'exchange', 'service': 'http', 'method': 'setPublic', 'data': {'isPublic': False}}])


def x4_view(alice, market, base, quote):
    print('X4  the terminal view')
    pair = '#%d/#%d' % (base, quote)
    screen = alice.headless('until:%s wait:300 dump' % pair)
    show('the markets', screen)
    check(' 1 Markets ' in screen and '▸ %d' % market in screen and pair in screen and 'Margin enabled' in screen,
          'the markets: the tabs, the market\'s row with its pair, price and mode')
    screen = alice.headless('until:%s Enter until:spread until:Time wait:500 dump' % pair)
    show('a market\'s book', screen)
    lines = screen.split('\n')
    at = lambda text: next(i for i, line in enumerate(lines) if text in line)  # noqa: E731
    check(at('65,100') < at('spread') < at('64,900') < at('64,800'), 'the book: the asks above the relay\'s price and the spread, the bids below')
    check('as of block' in screen and 'min 0.0001' in screen and 'Time (UTC)' in screen and screen.count(':') > 8,
          'the block it is as of, the lot, and the last executions beside the book')
    # Pointing: the row of the market opens it; a tab is its key.
    screen = alice.headless('until:%s clickon:%s until:spread clickon:3_Chart until:bars wait:800 dump' % (pair, pair))
    show('the chart', screen)
    check('█' in screen or '▒' in screen, 'bars as characters: bodies')
    check(' 1m ' in screen and '60 bars' in screen and 'vol #%d' % base in screen and 'close 6' in screen,
          'the chart\'s controls, its volume row and the last bar\'s figures')
    screen = alice.headless('until:%s Enter until:spread 3 until:bars clickon:5s wait:800 until:trades dump' % pair)
    check(screen.count('█') + screen.count('▒') >= 2 and 'this bar is still open' not in screen.split('trades')[0][-1:],
          'another bar length by pointing at it: the five-second bars')
    screen = alice.headless('until:%s Enter until:spread 4 until:Remaining wait:500 dump clickon:Stops until:Trigger wait:500 dump Esc until:▸ dump' % pair)
    show('what is alice\'s', screen)
    frames = screen.split('----')
    check('64,000' in frames[0] and '66,000' in frames[0] and 'open' in frames[0], 'what is alice\'s: her orders')
    check('Sell stop' in frames[1] and '60,000' in frames[1] and 'armed' in frames[1], 'her stop, by pointing at the kind')
    check('▸ %d' % market in frames[2], 'Esc goes back to the markets')


def refused(user, method, args, words, what, yes=False):
    """A command the service (or the token service) refuses, in its words."""
    result = user.clpsi('call', 'exchange', method, json.dumps(args), *(['--yes'] if yes else []), ok=False)
    check(result.returncode != 0 and words in result.stderr, '%s: refused in the service\'s words ("%s")' % (what, words))


def x6_commands(alice, bob, market, base, quote):
    print('X6  every command, by `clpsi call exchange <method>`')
    do = lambda method, args: alice.call_applied('exchange', method, args)  # noqa: E731
    held = lambda at=0: {f['token']['id']: f['held'] for f in alice.call('exchange', 'funds', {'tokens': [base, quote]}, at_least=at)}  # noqa: E731
    before = held()
    # Spot.
    receipt, block = do('trade', {'market': market, 'sell_base': True, 'amount': LOT * 5, 'min_output': 1, 'max_events': 64})
    after = held(block)
    check(len(receipt['id']) == 64 and receipt['block'] == block and after[base] == before[base] - LOT * 5 and after[quote] > before[quote],
          'trade: a market sale of 0.0005, applied in block %d; the base left her trading balance and the proceeds are IN it' % block)
    refused(alice, 'trade', {'market': market, 'sell_base': True, 'amount': LOT, 'min_output': 10 ** 12, 'max_events': 64}, 'minimum output', 'trade below its minimum output')
    # Limit, settle, cancel.
    do('limit', {'market': market, 'bid': False, 'price': 67_000, 'amount': LOT * 4})
    do('settle', {'market': market, 'bid': False, 'price': 67_000})
    _, block = do('cancel', {'market': market, 'bid': False, 'price': 67_000})
    # (Not the same cancel again: a transaction alike in everything is
    # refused by the chain as a duplicate before the service is asked.)
    refused(alice, 'cancel', {'market': market, 'bid': False, 'price': 67_001}, 'no order at this price', 'cancel where she has no order')
    refused(alice, 'limit', {'market': market, 'bid': False, 'price': 67_000, 'amount': 1}, 'order smaller than execution lot', 'limit below one lot')
    check(held(block)[base] == after[base], 'limit, settle, cancel: the order\'s base went out and came back')
    # Stops.
    _, block = do('stop', {'market': market, 'sell_base': True, 'trigger': 59_000, 'amount': LOT * 2})
    # (Another process than the one that sent it: read at its block.)
    stops = alice.call('exchange', 'stops', {'page': {'first': 10}}, at_least=block)
    mine = [e['node'] for e in stops['edges'] if e['node']['trigger'] == '59,000']
    check(len(mine) == 1 and mine[0]['status'] == 'armed', 'stop: armed at 59,000')
    refused(alice, 'claim_stop', {'generation': mine[0]['generation']}, 'stop has not triggered', 'claim of a stop that has not triggered')
    do('cancel_stop', {'generation': mine[0]['generation']})
    refused(alice, 'cancel_stop', {'generation': mine[0]['generation'] + 10 ** 6}, 'no own stop position', 'cancel of a stop that is not hers')
    # Lending and margin.
    do('lend', {'market': market, 'base': False, 'amount': 10 ** 9})
    refused(alice, 'unlend', {'market': market, 'base': False, 'shares': 10 ** 12}, 'lender shares', 'unlend of more shares than hers')
    receipt, block = do('borrow', {'market': market, 'long': True, 'price': 50_000, 'units': 3})
    loans = alice.call('exchange', 'loans', {'market': market, 'page': {'first': 10}}, at_least=block)
    lent = alice.call('exchange', 'lending', {'market': market, 'page': {'first': 10}}, at_least=block)
    check(len(loans['edges']) == 1 and loans['edges'][0]['node']['units'] == 3 and loans['edges'][0]['node']['active'] and len(lent['edges']) == 1,
          'lend and borrow: her lending position, and 3 units borrowed against base (%s owed)' % loans['edges'][0]['node']['owed'])
    refused(alice, 'borrow', {'market': market, 'long': True, 'price': 99_000, 'units': 1}, 'loan trigger must be beyond current price', 'borrow at a price already reached')
    refused(alice, 'renew', {'market': market}, 'close credit before renewal', 'renew while credit is open')
    do('claim', {'market': market, 'long': True, 'price': 50_000})
    do('repay', {'market': market, 'long': True, 'price': 50_000, 'units': 3})
    refused(alice, 'repay', {'market': market, 'long': True, 'price': 50_000, 'units': 1}, 'no loan', 'repay of a loan that is repaid')
    do('unlend', {'market': market, 'base': False, 'shares': 10 ** 9})
    # Liquidate, process, renew.
    do('liquidate', {'market': market, 'max_events': 4})
    refused(alice, 'liquidate', {'market': market, 'max_events': 1000}, 'event budget', 'liquidate beyond its event budget')
    do('process', {'market': market})
    do('renew', {'market': market})
    refused(alice, 'process', {'market': 999}, 'unknown market', 'process of a market that does not exist')
    # Liquidity.
    do('add_liquidity', {'market': market, 'shares': 500})
    do('remove_liquidity', {'market': market, 'shares': 500})
    refused(alice, 'remove_liquidity', {'market': market, 'shares': 10 ** 12}, 'keep positive relay supply', 'remove more relay shares than hers')
    # A market of her own.
    _, block = do('create_market', {'base': base, 'quote': quote, 'base_amount': 10 ** 6, 'quote_amount': 65 * 10 ** 7, 'base_lot': 100, 'quote_tick': 1})
    listed = alice.call('exchange', 'markets', {'page': {'first': 10}}, at_least=block)
    check(len(listed['edges']) == 2, 'create_market: a second market, funded from her trading balances')
    refused(alice, 'create_market', {'base': base, 'quote': base, 'base_amount': 10 ** 6, 'quote_amount': 10 ** 6, 'base_lot': 100, 'quote_tick': 1},
            'market parameters', 'a market of a token against itself')
    # settle_all: her resting bid at 64,000 is filled by the taker; what it
    # earned is claimed by one bounded call, and the next finds nothing.
    push([exchange('taker', 'trade', {'market': market, 'sell_base': True, 'amount': 3 * 10 ** 6, 'min_output': 1, 'max_events': 64})])
    time.sleep(1.5)
    before = held()
    done, block = do('settle_all', {'cursor': ''})
    check(done['claimed'] >= 1 and done['looked_at'] >= done['claimed'] and done['next'] == '' and done['receipt']['block'] == block,
          'settle_all: looked at %d of her rows and claimed %d in one transaction' % (done['looked_at'], done['claimed']))
    check(held(block)[base] > before[base], 'what her filled bid earned is in her trading balance')
    again = alice.call('exchange', 'settle_all', {'cursor': ''}, at_least=block)
    check(again['claimed'] == 0 and again['receipt'] is None, 'asked again: nothing to claim, and no transaction is sent')
    # A command is the signed-in user's: bob has nothing to cancel of hers.
    refused(bob, 'cancel', {'market': market, 'bid': True, 'price': 64_000}, 'no order at this price', 'bob cancelling alice\'s order')


def x7_funds(alice, bob, base, quote):
    print('X7  deposit, withdraw, and the wallet\'s balance')
    held = lambda at=0: alice.call('exchange', 'funds', {'tokens': [base]}, at_least=at)[0]['held']  # noqa: E731
    before = held()
    # A deposit crosses apps (the wallet's plugin adds the transfer): the
    # user is shown the transaction. Without their yes it is not sent.
    asked = alice.clpsi('call', 'exchange', 'deposit', json.dumps({'token': base, 'amount': 12_345, 'memo': 'to trade'}), ok=False)
    check(asked.returncode != 0 and held() == before, 'a deposit is not sent without the user\'s approval: %s' % asked.stderr.strip()[-70:])
    receipt, block = alice.call_applied('exchange', 'deposit', {'token': base, 'amount': 12_345, 'memo': 'to trade'}, yes=True)
    check(held(block) == before + 12_345 and receipt['block'] == block,
          'deposit: ONE transaction (the wallet\'s deposit_into), applied in block %d; her trading balance is 12,345 units more' % block)
    receipt, block = alice.call_applied('exchange', 'withdraw', {'token': base, 'amount': 2_345, 'memo': 'back'}, yes=True)
    check(held(block) == before + 10_000, 'withdraw: ONE transaction (the wallet\'s withdraw_from); her trading balance is 2,345 units less')
    refused(alice, 'withdraw', {'token': base, 'amount': 10 ** 15, 'memo': ''}, 'insufficient balance', 'a withdrawal of more than is held (the token service\'s words)', yes=True)
    refused(alice, 'deposit', {'token': base, 'amount': 10 ** 15, 'memo': ''}, 'insufficient balance', 'a deposit of more than her wallet has', yes=True)
    refused(alice, 'deposit', {'token': 9999, 'amount': 5, 'memo': ''}, 'there is no token 9999', 'a deposit of a token that does not exist', yes=True)
    # The wallet balance is the wallet's to tell, with the user's word.
    for user, allow in ((alice, True), (bob, False)):
        first = user.clpsi('call', 'exchange', 'wallet_balance', json.dumps({'token': base}), ok=False)
        check(first.returncode != 0, '%s: the exchange asking for the wallet balance needs the user\'s decision first (%s)'
              % (user.name, first.stderr.strip()[-60:]))
        waiting = user.call('tokens2', 'decisions', {'page': {'first': 10}})
        ids = [e['node']['id'] for e in waiting['edges']]
        check(len(ids) >= 1, '%s: the request is on record in the wallet, to be decided there' % user.name)
        user.call('tokens2', 'decide', {'id': ids[-1], 'allow': allow})
        again = user.clpsi('call', 'exchange', 'wallet_balance', json.dumps({'token': base}), ok=False)
        if allow:
            answer = json.loads(again.stdout)
            check(again.returncode == 0 and answer['units'] > 0 and answer['text'],
                  'allowed: the exchange is told alice\'s wallet balance of the token (%s)' % answer['text'])
        else:
            check(again.returncode != 0, 'refused: the exchange is told nothing of bob\'s wallet (%s)' % again.stderr.strip()[-60:])


def main():
    resume = sys.argv[sys.argv.index('--from') + 1] if '--from' in sys.argv else ''
    for path in (wt.CLPSI, PSI, DEV + '/client-plugin.wasm', DEV + '/cli.view.wasm', wt.NODE + '/psinode'):
        if not os.path.exists(path):
            sys.exit('missing: ' + path)
    state = wt.CHAIN + '-state.json'
    if not resume:
        wt.boot()
    alice, bob = Trader('alice'), Trader('bob')
    try:
        if not resume:
            alice.create()
            bob.create()
            base, quote = seed()
            market = x1_reads(alice, base, quote)
            x2_events(alice, market, quote)
            x3_own(alice, bob, market, base, quote)
            json.dump({'base': base, 'quote': quote, 'market': market}, open(state, 'w'))
        else:
            kept = json.load(open(state))
            base, quote, market = kept['base'], kept['quote'], kept['market']
        if resume not in ('x4', 'x6', 'x7'):
            x5_no_session(market)
        if resume not in ('x6', 'x7'):
            x4_view(alice, market, base, quote)
        if resume != 'x7':
            x6_commands(alice, bob, market, base, quote)
        x7_funds(alice, bob, base, quote)
        print('\n%d checks passed' % wt.checks)
    finally:
        for user in wt.USERS:
            try:
                user.clpsi('vault', 'stop', ok=False)
            except Exception:
                pass
        if '--keep' not in sys.argv:
            wt.stop()


if __name__ == '__main__':
    main()

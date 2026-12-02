#!/usr/bin/env python3
"""The exchange's client plugin and terminal view against a real node.

Boots a chain of its own, installs the Exchange package beside the
runtime's, seeds a market with the `psibase` tool (two tokens, a relay,
resting orders on both sides, a few trades, a stop), and checks, through
`clpsi call` and the headless terminal:

  X1  the reads: markets, a market opened with both sides of its book at one
      block, the book's pages and running totals, executions, bars, a
      token; every list a connection, forward or backward only as it says
  X2  the stamp rule from outside: a read is of a block, a read after a
      trade made elsewhere is of a later block and shows the trade (asked
      for again, because the service streams no event: nothing is live)
  X3  the signed-in user's own lists (orders, stops, lending, liquidity),
      and that nobody else is answered them
  X5  a request with no session: refused by the node (the host is not
      public); on a host THE TEST made public, the public fields answer and
      an account's own lists do not
  X4  the terminal view: the markets, a market's book with its executions,
      the chart of characters, the user's positions; keys and pointing

Usage:
  exchange_test.py [--keep] [--from x5|x4]   (--from: on the chain a run with --keep left)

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
    return {'sender': sender, 'service': 'tokens', 'method': method, 'data': data}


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
    push([tokens('maker', 'create', {'precision': 8, 'max_issued_supply': q(10 ** 15)}),
          tokens('maker', 'create', {'precision': 4, 'max_issued_supply': q(10 ** 15)})])
    # A new token's ownership is an NFT offered to its creator, who takes it.
    owned = graphql(alice, 'tokens', 'query{b:token(tokenId:"%d"){nftId} q:token(tokenId:"%d"){nftId}}' % (base, quote))
    push([{'sender': 'maker', 'service': 'nft', 'method': 'debit', 'data': {'nftId': owned[side]['nftId'], 'memo': 'test'}} for side in 'bq'])
    push([tokens('maker', 'mint', {'token_id': base, 'amount': q(10 ** 12), 'memo': 'test'}),
          tokens('maker', 'mint', {'token_id': quote, 'amount': q(10 ** 13), 'memo': 'test'})])
    check(alice.call('exchange', 'token', {'id': base}) == {'id': base, 'symbol': '#%d' % base, 'precision': 8},
          'a token is read by its number: its precision, and its number where it has no symbol')
    # Everybody's deposit is a credit to the exchange; the taker and alice
    # are given theirs by the maker first.
    for name in ('taker', 'alice'):
        push([tokens('maker', 'credit', {'token_id': base, 'debitor': name, 'amount': q(10 ** 10), 'memo': 'test'}),
              tokens('maker', 'credit', {'token_id': quote, 'debitor': name, 'amount': q(10 ** 11), 'memo': 'test'})])
    push([tokens('taker', 'debit', {'token_id': base, 'creditor': 'maker', 'amount': q(10 ** 10), 'memo': 'test'}),
          tokens('taker', 'debit', {'token_id': quote, 'creditor': 'maker', 'amount': q(10 ** 11), 'memo': 'test'})])
    alice.act([tokens('alice', 'debit', {'token_id': base, 'creditor': 'maker', 'amount': q(10 ** 10), 'memo': 'test'}),
               tokens('alice', 'debit', {'token_id': quote, 'creditor': 'maker', 'amount': q(10 ** 11), 'memo': 'test'})])
    for name, send in (('maker', push), ('taker', push), ('alice', alice.act)):
        send([tokens(name, 'credit', {'token_id': base, 'debitor': 'exchange', 'amount': q(5 * 10 ** 9), 'memo': 'deposit'}),
              tokens(name, 'credit', {'token_id': quote, 'debitor': 'exchange', 'amount': q(5 * 10 ** 10), 'memo': 'deposit'})])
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
          and opened['price_step'] == '1' and opened['mode'] == 'Spot only' and not opened['funding_paused'],
          'a market opened: its pair, the relay\'s price 65,000, its lot and step, spot only (%s)' % opened['pair'])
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
        check(summary['market'] == market and summary['block'] == side['block'] and summary['live'] is False and summary['user'] == 'alice',
              'the summary: which market is held, as of which block, and that nothing is live')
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


def x2_stamps(alice, market):
    print('X2  a read is of a block, and a later read is of a later block')
    session = alice.session('exchange')
    try:
        before = session.call('open', {'market': market})
        # A trade made elsewhere moves the relay. No event tells the
        # plugin (the service streams none): what it holds stays.
        push([exchange('taker', 'trade', {'market': market, 'sell_base': False, 'amount': 500_000, 'min_output': 1, 'max_events': 64})])
        time.sleep(2.5)
        held = session.call('market', {'id': market})
        check(held['block'] == before['block'] and held['price'] == before['price'],
              'what the plugin holds is what it read, as of that block: nothing polls, nothing is live')
        session.drain()
        after = session.call('refresh')
        check(after['block'] > before['block'] and after['y'] != before['y'] and after['price'] != before['price'],
              'asked again: a later block (%d > %d) and the relay as the trade left it (%s)' % (after['block'], before['block'], after['price']))
        changed = session.wait('market_changed')
        check(int(changed.get('market', 0)) == market, 'the views are told what the plugin holds changed')
        again = session.call('market', {'id': market})
        check(again['block'] == after['block'] and again['price'] == after['price'], 'and it is what is held from then on')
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
    check(' 1 Markets ' in screen and '▸ %d' % market in screen and pair in screen and 'Spot only' in screen,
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
            x2_stamps(alice, market)
            x3_own(alice, bob, market, base, quote)
            json.dump({'base': base, 'quote': quote, 'market': market}, open(state, 'w'))
        else:
            kept = json.load(open(state))
            base, quote, market = kept['base'], kept['quote'], kept['market']
        if resume != 'x4':
            x5_no_session(market)
        x4_view(alice, market, base, quote)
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

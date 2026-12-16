#!/usr/bin/env python3
"""The exchange's client plugin and terminal view against a real node.

Boots a chain of its own, installs the Exchange package beside the
runtime's, seeds a market with the `psibase` tool (two tokens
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
  X7  funds: a deposit and a withdrawal, each ASKED of the wallet's plugin
      (request_payment): refused `needs-user` with the wallet's request
      until the user approved it in the wallet, then ONE transaction of the
      wallet's transfer; a decline sends nothing; the trading balance before and
      after; the user's wallet balance asked of the wallet's plugin, which
      the user allows for one account and refuses for another

  X8  the terminal view's TICKETS, by keys and by pointing (the headless
      view): a market sale with its estimate and minimum received; a limit
      typed, and one from a level of the book pointed at; settle and cancel
      on a row of Orders; a stop whose trigger is validated, cancelled from
      its row; lend, a margin loan the service refuses in its words and one
      it takes, repaid from its row; add and remove liquidity; a new
      market; a deposit and a withdrawal (asked of the user by the client);
      and that the book and her own orders move on the screen with no key
      pressed while another account trades
  X9  a fall of the price: her stop triggers and her loan is liquidated;
      process, claim and "collect everything" from the view

Usage:
  exchange_test.py [--keep] [--from x5|x4|x6|x7|x8|live|x9]   (--from: on the chain a run with --keep left)

Environment (defaults in brackets):
  CLPSI          the clpsi binary   [~/psibase-exchange-clp-target/rust/release/clpsi]
  CLPSI_NODE     psinode, rust/release/psibase, share/psibase/packages   [~/psibase-clpsi-node-own]
  EXCHANGE_PSI   the Exchange package (built with cargo-psibase)
                 [~/psibase-exchange-clp-target/wasm32-wasip1/release/packages/Exchange.psi]
  EXCHANGE_DEV   a directory with the exchange's client/client-plugin.wasm and cli/cli.wasm   [$TMPDIR/exch-dev/exchange]
  CLPSI_PORT     [8753]      CLPSI_CHAIN  [$TMPDIR/exch-chain]

The helpers (a user with a vault of its own, `clpsi call`, the headless
terminal, the chain's boot) are wallet_test.py's, imported: this file adds
the exchange's phases and edits nothing there. It is not wired into ctest.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import zipfile

HOME = os.path.expanduser('~')
os.environ.setdefault('CLPSI', HOME + '/psibase-exchange-clp-target/rust/release/clpsi')
os.environ.setdefault('CLPSI_NODE', HOME + '/psibase-clpsi-node-own')
os.environ.setdefault('CLPSI_PORT', '8753')
os.environ.setdefault('CLPSI_CHAIN', tempfile.gettempdir() + '/exch-chain')
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wallet_test as wt  # noqa: E402
from wallet_test import check, psibase, push  # noqa: E402

PSI = os.environ.get('EXCHANGE_PSI', HOME + '/psibase-exchange-clp-target/wasm32-wasip1/release/packages/Exchange.psi')
DEV = os.environ.get('EXCHANGE_DEV', tempfile.gettempdir() + '/exch-dev/exchange')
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
            open(path, 'w').write(self.export(self.name, '--pem'))
            os.chmod(path, 0o600)
        return path

    def act(self, actions):
        """Actions of this account, signed with its key by the `psibase` tool."""
        psibase('push', '-s', self.key_file(), '-', stdin=json.dumps(actions))

    def headless(self, keys, size='110x34', **kw):
        return super().headless(keys, size=size, app='exchange', **kw)


_NAMES = {}


def tn(token):
    """HOW A TOKEN IS CALLED: the wallet's plugin's own label of it, asked of
    the wallet (never a name written in this test), so that what the
    exchange shows is held to whatever the wallet's rule is on this chain.
    A wallet whose record has no issuer's name yet says `#<number>`."""
    if token not in _NAMES:
        info = wt.USERS[0].call('tokens', 'token', {'id': token})
        # (The wallet's `TokenInfo::label`: the registered symbol, else the issuer's name of the token.)
        _NAMES[token] = info['symbol'].upper() if info['symbol'] else (info.get('issuer_name') or '#%d' % token)
    return _NAMES[token]


def package_source():
    """A package repository of one: the Exchange package and its index."""
    if os.path.exists(SOURCE):
        os.makedirs(wt.TRASH, exist_ok=True)
        shutil.move(SOURCE, wt.TRASH + '/exch-packages-%d' % int(time.time()))
    os.makedirs(SOURCE)
    shutil.copy(PSI, SOURCE + '/Exchange.psi')
    meta = json.loads(zipfile.ZipFile(PSI).read('meta.json'))
    meta['file'] = 'Exchange.psi'
    meta['sha256'] = hashlib.sha256(open(PSI, 'rb').read()).hexdigest()
    # (What names the file: its IPFS handle, by the command line itself.)
    meta['ipfs'] = subprocess.run([wt.PSIBASE, 'files', 'id', PSI], check=True, stdout=subprocess.PIPE, encoding='utf-8').stdout.split()[0]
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
    reply = subprocess.run(['curl', '-sS', '--unix-socket', wt.CHAIN + '/socket', 'http://%s.%s/graphql' % (service, wt.HOSTNAME),
                            '-H', 'Content-Type: application/graphql', '-H', 'Authorization: Bearer ' + token, '-d', query],
                           capture_output=True, text=True).stdout
    return reply if raw else json.loads(reply)['data']


def exchange(sender, method, data):
    return {'sender': sender, 'service': 'exchange', 'method': method, 'data': data}


def tokens(sender, method, data):
    return {'sender': sender, 'service': 'tokens', 'method': method, 'data': data}


def own(account):
    """An account's own balance, as an address of the token ledger."""
    return {'trustee': account, 'beneficiary': account, 'kind': 0, 'tag': ''}


def trading(account):
    """What the exchange holds for an account: `{exchange, account, 16}`."""
    return {'trustee': 'exchange', 'beneficiary': account, 'kind': 16, 'tag': ''}


def transfer(sender, token, source, to, units, memo='test'):
    return tokens(sender, 'transfer', {'token_id': token, 'from': source, 'to': to, 'amount': q(units), 'memo': memo,
                                       'data': '', 'flags': 0, 'terms': 0})


def seed():
    """Two tokens, a market, resting orders, trades and a stop, made by
    accounts anybody may act as (`maker`, `taker`): the test's fixtures."""
    package_source()
    psibase('install', '--package-source', wt.NODE + '/share/psibase/packages', '--package-source', SOURCE, '-y', 'Exchange')
    for name in ('maker', 'taker'):
        psibase('create', '-i', name)
        wt.welcome(name)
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
    read = alice.call('exchange', 'token', {'id': base})
    check((read['id'], read['symbol'], read['precision'], read['issuer'], read['firm'], read['refused']) == (base, '%s' % tn(base), 8, 'maker', False, ''),
          'a token is read by its number: its precision, its number where it has no symbol, its issuer, and that it is not firm yet')
    # FIRM tokens (so that the market takes margin): the issuer gives up
    # taking from any address (0), freezing (1) and cancelling (2), each for
    # good; a token made by `create` may proxy nothing.
    push([tokens('maker', 'setTokenConf', {'token_id': token, 'index': right, 'enabled': True}) for token in (base, quote) for right in (0, 1, 2)])
    check(alice.call('exchange', 'token', {'id': base})['firm'], 'the token is firm now')
    # Before the exchange holds a token (it accepts it and offers trading
    # balances in it) nobody can deposit it: the token service refuses, in
    # its own words. Anybody may have the exchange hold it.
    refused = subprocess.run([wt.PSIBASE, 'push', '-', *wt.API], input=json.dumps([transfer('maker', base, own('maker'), trading('maker'), 1)]),
                             capture_output=True, text=True)
    check(refused.returncode != 0 and 'the trustee does not offer one' in refused.stderr,
          'a deposit of a token the exchange has not offered is refused by the token service')
    push([exchange('maker', 'offer', {'token': base}), exchange('maker', 'offer', {'token': quote})])
    # The taker and alice accept the two tokens and are paid by the maker;
    # then everybody deposits: one transfer into what the exchange holds
    # for them.
    for name, send in (('taker', push), ('alice', alice.act)):
        # (Accepting a token is agreeing to its issuer's terms: it is what
        # lets an account hold it. Then deposits are let land.)
        send([tokens(name, 'accept', {'token_id': base}), tokens(name, 'accept', {'token_id': quote})])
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
    check(opened['pair'] == '%s/%s' % (tn(base), tn(quote)) and opened['price'] == '65,000' and opened['min_size'] == '0.0001'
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
        check(rows == [(False, '66,000', '0.0007 %s' % tn(base), 'open'), (True, '64,000', '0.0005 %s' % tn(base), 'open')] and orders['block'] > 0,
              'alice\'s two orders, each with what is still offered: %s' % rows)
        one = session.call('orders', {'market': market, 'page': {'first': 1}})
        check(len(one['edges']) == 1 and one['pageInfo']['hasNextPage'], 'a page of one, with more')
        rest = session.call('orders', {'market': market, 'page': {'first': 5, 'after': one['pageInfo']['endCursor']}})
        check(len(rest['edges']) == 1 and not rest['pageInfo']['hasNextPage'] and rest['edges'][0]['node']['bid'] is True, 'the page after its cursor')
        stops = session.call('stops', {'page': {'first': 10}})
        check(len(stops['edges']) == 1 and stops['edges'][0]['node']['status'] == 'armed' and stops['edges'][0]['node']['trigger'] == '60,000'
              and stops['edges'][0]['node']['remaining'] == '0.0003 %s' % tn(base) and stops['edges'][0]['node']['sell'] is True,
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
    reply = subprocess.run(['curl', '-sS', '--unix-socket', wt.CHAIN + '/socket', 'http://exchange.%s/graphql' % wt.HOSTNAME,
                            '-H', 'Content-Type: application/graphql', '-d', query, '-w', '\n%{http_code}'],
                           capture_output=True, text=True).stdout
    body, _, status = reply.rpartition('\n')
    return int(status), body


def is_public(app):
    """What the chain says the app chose: `http.isPublic(app)`, read from the trace of a pushed call."""
    out = psibase('push', '-', '--trace', 'json', stdin=json.dumps([{'sender': 'prod', 'service': 'http', 'method': 'isPublic', 'data': {'app': app}}]))

    def find(trace):
        action = trace.get('action') or {}
        if action.get('service') == 'http' and action.get('method') == 'isPublic':
            return trace
        for inner in trace.get('innerTraces') or []:
            found = (inner.get('inner') or {}).get('ActionTrace') and find(inner['inner']['ActionTrace'])
            if found:
                return found
        return None
    for trace in json.loads(out[out.index('{'):])['actionTraces']:
        found = find(trace)
        if found:
            return found.get('retval')
    raise AssertionError('the trace has no http.isPublic')


def x5_no_session(market):
    print('X5  a request with no session')
    check(is_public('exchange') is False, 'the exchange has not made itself public: http.isPublic(exchange) is false on chain')
    public = 'query{market(id:%d){id baseFunded} markets(first:2){edges{node{id baseFunded}}} book(market:%d,bid:true,first:1){edges{node{price}}} trades(market:%d,first:1){edges{node{eventId}}} candles(market:%d,interval:60,first:1){edges{node{time}}} token(id:1){id}}' % ((market,) * 4)
    status, body = anonymous(public)
    check(status == 401 and '"data"' not in body,
          'the exchange\'s host is not public: a request with no session is refused before the service runs (401)')
    # THE TEST makes the host public here, to check what the query service
    # then answers nobody. It is not the package's default: whether the
    # exchange serves visitors who are not signed in is its owner's to decide.
    # (The exchange's account pays for that action: it is given fuel first.)
    wt.welcome('exchange')
    push([{'sender': 'exchange', 'service': 'http', 'method': 'setPublic', 'data': {'isPublic': True}}])
    # Whatever happens from here to the end of this phase, the test puts
    # the host back as it found it: not public.
    try:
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
    finally:
        push([{'sender': 'exchange', 'service': 'http', 'method': 'setPublic', 'data': {'isPublic': False}}])
    check(is_public('exchange') is False, 'the test put the host back: http.isPublic(exchange) is false again')


def x4_view(alice, market, base, quote):
    print('X4  the terminal view')
    pair = '%s/%s' % (tn(base), tn(quote))
    screen = alice.headless('until:%s wait:300 dump' % pair)
    show('the markets', screen)
    check(' 1 Markets ' in screen and '▸ %d' % market in screen and pair in screen and 'Margin enabled' in screen,
          'the markets: the tabs, the market\'s row with its pair, price and mode')
    screen = alice.headless('until:%s Enter until:spread until:Time wait:500 dump' % pair)
    show('a market\'s book', screen)
    lines = screen.split('\n')
    at = lambda text: next(i for i, line in enumerate(lines) if text in line)  # noqa: E731
    check(at('65,100') < at('spread') < at('64,900') < at('64,800'), 'the book: the asks above the relay\'s price and the spread, the bids below')
    check('as of block' in screen and 'Min 0.0001' in screen and 'Time (UTC)' in screen and screen.count(':') > 8,
          'the block it is as of, the lot, and the last executions beside the book')
    # Pointing: the row of the market opens it; a tab is its key.
    screen = alice.headless('until:%s clickon:%s until:spread clickon:3_Chart until:bars wait:800 dump' % (pair, pair))
    show('the chart', screen)
    check('█' in screen or '▒' in screen, 'bars as characters: bodies')
    check(' 1m ' in screen and '60 bars' in screen and 'vol %s' % tn(base) in screen and 'close 6' in screen,
          'the chart\'s controls, its volume row and the last bar\'s figures')
    screen = alice.headless('until:%s Enter until:spread 3 until:bars clickon:5s wait:800 until:trades dump' % pair)
    check(screen.count('█') + screen.count('▒') >= 2 and 'this bar is still open' not in screen.split('trades')[0][-1:],
          'another bar length by pointing at it: the five-second bars')
    screen = alice.headless('until:%s Enter until:spread 4 until:Remaining wait:500 dump clickon:Stops until:Trigger wait:500 dump Esc until:▸ dump' % pair)
    show('what is alice\'s', screen)
    frames = screen.split('----')
    check('64,000' in frames[0] and '66,000' in frames[0] and 'Open' in frames[0], 'what is alice\'s: her orders')
    check('Sell %s' % tn(base) in frames[1] and '60,000' in frames[1] and '· Armed' in frames[1], 'her stop, by pointing at the kind')
    check('▸ %d' % market in frames[2], 'Esc goes back to the markets')


NEEDS_USER = re.compile(r'needs-user: tokens ([0-9a-f]{32}): ')


def asked_of_the_wallet(user, method, args):
    """A deposit or a withdrawal as `clpsi call` makes it, where the wallet
    has to ask first: the call fails `needs-user` with the id of the
    wallet's request, and nothing is sent. The id, and what was said."""
    asked = user.clpsi('call', 'exchange', method, json.dumps(args), ok=False)
    found = NEEDS_USER.search(asked.stderr)
    return (found.group(1) if asked.returncode != 0 and found else None), asked.stderr.strip()


def decide(user, request, allow):
    """The user's decision, in the wallet (its own plugin, its own session)."""
    wallet = user.session('tokens')
    wallet.call('decide', {'id': request, 'allow': allow})
    wallet.close()


def moved(user, method, args):
    """Asked, approved in the wallet, asked again the same: the result and
    the block of the ONE transaction."""
    request, said = asked_of_the_wallet(user, method, args)
    if request is None:
        raise AssertionError('exchange %s: the wallet was to ask first: %s' % (method, said))
    decide(user, request, True)
    return user.call_applied('exchange', method, args)


def refused_after_approval(user, method, args, words, what):
    """A movement the user approved and the chain then refuses, in its words."""
    request, said = asked_of_the_wallet(user, method, args)
    if request is not None:
        decide(user, request, True)
        said = user.clpsi('call', 'exchange', method, json.dumps(args), ok=False).stderr
    check(words in said, '%s: refused in words ("%s")' % (what, words))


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


def x6_figures(alice, market, base, quote):
    """A ticket's figures as text, through `clpsi call exchange estimate|place`:
    the plugin's one reader (ticket.rs `atoms`; its cases are
    packages/user/Exchange/client-plugin/tests/amount-cases.json)."""
    print('X6b figures as people write them (.1 is 0.1, 1. is 1), by `clpsi call exchange estimate|place`')
    blank = {'kind': '', 'market': 0, 'side': False, 'price': '', 'ticks': 0, 'amount': '', 'second': '', 'owned': 0, 'token': 0, 'other': 0, 'lot': '', 'token_text': '', 'other_text': ''}
    draft = lambda kind, **fields: {'draft': dict(blank, kind=kind, **fields)}  # noqa: E731
    # A market where a price of .5 is a whole number of steps: lot 0.001 base,
    # step 0.1 quote, the relay opening at 0.4. Every figure without its zero.
    before = alice.call('exchange', 'markets', {'page': {'first': 20}})
    made = draft('create_market', token=base, other=quote, amount='.1', second='.04', lot='.001', price='.1')
    said = alice.call('exchange', 'estimate', made)
    check(said['problem'] == '' and said['amount'] == '0.1', 'create_market written ".1", ".04", lot ".001", step ".1": the estimate has no problem and reads the reserve as %s' % said['amount'])
    _, block = alice.call_applied('exchange', 'place', made)
    listed = alice.call('exchange', 'markets', {'page': {'first': 20}}, at_least=block)
    new = [e['node'] for e in listed['edges'] if e['node']['id'] not in [b['node']['id'] for b in before['edges']]]
    check(len(new) == 1 and new[0]['min_size'] == '0.001' and new[0]['price_step'] == '0.1',
          'the market is made, applied in block %d: smallest size %s, price step %s' % (block, new[0]['min_size'] if new else '?', new[0]['price_step'] if new else '?'))
    small = int(new[0]['id'])
    alice.call('exchange', 'open', {'market': small})
    # The order: sell .001 at .5; the same estimate as 0.001 at 0.5.
    short = alice.call('exchange', 'estimate', draft('limit', market=small, price='.5', amount='.001'))
    long = alice.call('exchange', 'estimate', draft('limit', market=small, price='0.5', amount='0.001'))
    spaced = alice.call('exchange', 'estimate', draft('limit', market=small, price=' 0.5 ', amount=' .001 '))
    check(short['problem'] == '' and short['amount'] == '0.001' and short == long == spaced,
          'a limit order of size ".001" at ".5": the estimate of "0.001" at "0.5", and of the same with spaces around (%s)'
          % '; '.join('%s %s' % (line['label'], line['text']) for line in short['lines']))
    _, block = alice.call_applied('exchange', 'place', draft('limit', market=small, price='.5', amount='.001'))
    orders = alice.call('exchange', 'orders', {'market': small, 'page': {'first': 10}}, at_least=block)
    rows = [(e['node']['bid'], e['node']['price'], e['node']['remaining'], e['node']['status']) for e in orders['edges']]
    check(block > 0 and rows == [(False, '0.5', '0.001 %s' % tn(base), 'open')], 'placed with those figures, applied in block %d: her order is %s' % (block, rows))
    # A point last: 1. is 1 (a thousand lots would be more than she offers
    # here; the estimate alone is asked).
    whole = alice.call('exchange', 'estimate', draft('limit', market=small, price='1.', amount='.002'))
    check(whole['problem'] == '' and whole == alice.call('exchange', 'estimate', draft('limit', market=small, price='1', amount='0.002')), 'a price of "1." is 1')
    # What is refused, in the plugin's words; nothing of it is rounded.
    for amount, words in (('.', 'Size must be a positive decimal number.'), ('', 'Size must be a positive decimal number.'),
                          ('-1', 'Size must be a positive decimal number.'), ('1e3', 'Size must be a positive decimal number.'),
                          ('1,5', 'Size has a comma that is not a thousands separator: write 1,000.5 or 1000.5.'),
                          ('.000000001', 'Size supports at most 8 decimal places.'), ('.0', 'Size is outside the allowed range.')):
        said = alice.call('exchange', 'estimate', draft('limit', market=small, price='.5', amount=amount))
        check(said['problem'] == words and said['amount'] == '', 'a size of "%s" is refused: %s' % (amount, said['problem']))
    result = alice.clpsi('call', 'exchange', 'place', json.dumps(draft('limit', market=small, price='.5', amount='.')), ok=False)
    check(result.returncode != 0 and 'Size must be a positive decimal number.' in result.stderr, 'and `place` with a size of "." sends nothing and says the same')
    said = alice.call('exchange', 'estimate', draft('limit', market=small, price='.55', amount='.001'))
    check('price step (0.1 %s)' % tn(quote) in said['problem'], 'a price of ".55" is read as 0.55 and refused for the step, not rounded: %s' % said['problem'])
    # Cancelled, and read at that block: what the order held is back in her
    # trading balance before anything after this reads it.
    _, block = alice.call_applied('exchange', 'cancel', {'market': small, 'bid': False, 'price': 5})
    left = alice.call('exchange', 'orders', {'market': small, 'page': {'first': 10}}, at_least=block)
    check(left['edges'] == [], 'the order is cancelled (block %d)' % block)


def x7_funds(alice, bob, base, quote):
    print('X7  deposit, withdraw, and the wallet\'s balance')
    held = lambda at=0: alice.call('exchange', 'funds', {'tokens': [base]}, at_least=at)[0]['held']  # noqa: E731
    before = held()
    # A deposit is the wallet's transfer, and the wallet decides: asked
    # with nothing approved, the call fails needs-user with the wallet's
    # request and nothing is sent; `--yes` to the client changes nothing
    # (the client is not who is asked).
    deposit = {'token': base, 'amount': 12_345, 'memo': 'to trade'}
    request, said = asked_of_the_wallet(alice, 'deposit', deposit)
    check(request is not None and held() == before, 'a deposit is not sent before the user approved it in the wallet: %s' % said[-70:])
    yes = alice.clpsi('call', 'exchange', 'deposit', json.dumps(deposit), '--yes', ok=False)
    check(yes.returncode != 0 and request in yes.stderr and held() == before, 'saying yes to the client approves nothing: the same request waits')
    decide(alice, request, False)
    declined = alice.clpsi('call', 'exchange', 'deposit', json.dumps(deposit), ok=False)
    check(declined.returncode != 0 and 'You declined it in your wallet. Nothing was moved.' in declined.stderr and held() == before,
          'declined in the wallet: the exchange says so and sends nothing')
    receipt, block = moved(alice, 'deposit', deposit)
    check(held(block) == before + 12_345,
          'deposit: approved in the wallet, then ONE transaction (the wallet\'s transfer, added by the wallet), applied in block %d; her trading balance is 12,345 units more' % block)
    receipt, block = moved(alice, 'withdraw', {'token': base, 'amount': 2_345, 'memo': 'back'})
    check(held(block) == before + 10_000, 'withdraw: asked of the wallet the same way (out of what the exchange holds for her, into her balance); her trading balance is 2,345 units less')
    refused_after_approval(alice, 'withdraw', {'token': base, 'amount': 10 ** 15, 'memo': ''}, 'insufficient balance', 'a withdrawal of more than is held')
    refused_after_approval(alice, 'deposit', {'token': base, 'amount': 10 ** 15, 'memo': ''}, 'insufficient balance', 'a deposit of more than her wallet has')
    refused(alice, 'deposit', {'token': 9999, 'amount': 5, 'memo': ''}, 'there is no token 9999', 'a deposit of a token that does not exist', yes=True)
    # The wallet balance is the wallet's to tell, under the read grant the
    # user gives the exchange in the wallet (Tokens/APP-READ-GRANT.md). A
    # read asks nobody: without the grant it fails `not-granted`. The
    # exchange asks with its `grant` (the wallet's `request_read`), which
    # fails `needs-user` until the user has decided in the wallet.
    for user, allow in ((alice, True), (bob, False)):
        first = user.clpsi('call', 'exchange', 'wallet_balance', json.dumps({'token': base}), ok=False)
        check(first.returncode != 0 and 'not-granted' in first.stderr,
              '%s: without the grant the exchange is told nothing of the wallet, and nobody is asked (%s)'
              % (user.name, first.stderr.strip()[-60:]))
        asked = user.clpsi('call', 'exchange', 'grant', '{}', ok=False)
        check(asked.returncode != 0 and 'needs-user' in asked.stderr,
              '%s: the exchange asking to read needs the user\'s decision first (%s)' % (user.name, asked.stderr.strip()[-60:]))
        waiting = user.call('tokens', 'decisions', {'page': {'first': 10}})
        ids = [e['node']['id'] for e in waiting['edges']]
        check(len(ids) >= 1, '%s: the request is on record in the wallet, to be decided there' % user.name)
        user.call('tokens', 'decide', {'id': ids[-1], 'allow': allow})
        access = user.call('exchange', 'grant', {})
        check(access['state'] == ('granted' if allow else 'refused'), '%s: asked again after the decision, the exchange is told "%s"' % (user.name, access['state']))
        again = user.clpsi('call', 'exchange', 'wallet_balance', json.dumps({'token': base}), ok=False)
        if allow:
            answer = json.loads(again.stdout)
            check(again.returncode == 0 and answer['units'] > 0 and answer['text'],
                  'allowed: the exchange is told alice\'s wallet balance of the token (%s)' % answer['text'])
        else:
            check(again.returncode != 0, 'refused: the exchange is told nothing of bob\'s wallet (%s)' % again.stderr.strip()[-60:])


def applied_block(screen, what):
    """The block a receipt on the screen names: `<what>: applied in block N`."""
    found = re.search(re.escape(what) + r': applied in block (\d+)', screen)
    return int(found.group(1)) if found else 0


def comma(ticks):
    """A price of this test's market as the screen writes it (one tick is 1)."""
    return '{:,}'.format(ticks)


def under(keys):
    """A key script's words with spaces as the script writes them."""
    return keys.replace(' ', '_')


def x8_tickets(alice, market, base, quote):
    """Every family of command from the HEADLESS VIEW: keys and clicks."""
    print('X8  the terminal view\'s tickets: keys and clicks')
    pair = '%s/%s' % (tn(base), tn(quote))
    book = 'until:%s Enter until:spread ' % pair
    held = lambda at=0: {f['token']['id']: f['held'] for f in alice.call('exchange', 'funds', {'tokens': [base, quote]}, at_least=at)}  # noqa: E731
    relay = int(alice.call('exchange', 'open', {'market': market})['price_ticks'])

    # ---- spot: a market sale, with its estimate before it is sent ----
    before = held()
    screen = alice.headless(book + 's until:Amount_to_sell text:0.0005 until:Minimum_receive dump Enter until:applied_in_block wait:300 dump')
    frames = screen.split('----')
    show('a market sale: the ticket, then the book with its receipt', frames[0] + frames[1])
    check('Estimated receive' in frames[0] and 'Minimum receive' in frames[0] and 'Slippage limit' in frames[0] and '[ 1.00' in frames[0]
          and 'Available in your trading balance' in frames[0] and 'nothing is done until the chain applies it' in frames[0],
          'spot ticket (key s): the estimate, the minimum received at 1% slippage and what is available, before anything is sent')
    block = applied_block(frames[1], 'Sell %s' % tn(base))
    check(block > 0 and 'Amount to sell' not in frames[1] and 'spread' in frames[1], 'sent with Enter: the receipt says "applied in block %d" and the ticket closed on the book' % block)
    after = held(block)
    check(after[base] == before[base] - 50_000 and after[quote] > before[quote], 'the sale left her trading balance and its proceeds are in it (read at that block)')
    # A market purchase, opened by pointing, half of what is available.
    screen = alice.headless(book + 'clickon:b_Buy until:Amount_to_spend clickon:50% until:Minimum_receive dump clickon:Close wait:300 dump')
    frames = screen.split('----')
    check(re.search(r'Amount to spend\s+\[ [\d.]+_? ', frames[0]) and 'You spend' in frames[0] and 'Estimated receive' in frames[0],
          'the buy ticket by pointing at it, and "50%" by pointing: the plugin resolves half of what is available and its figure is written in the field')
    check('Amount to spend' not in frames[1] and held() == after, 'closed by pointing at Close: nothing was sent')

    # ---- limit: typed; then a level of the book pointed at ----
    far = relay + 4000
    screen = alice.headless(book + 's until:Amount_to_sell t until:Limit_price text:%d Tab text:0.0004 until:Order_value dump Enter until:applied_in_block wait:500 dump' % far)
    frames = screen.split('----')
    block = applied_block(frames[1], 'Sell %s' % tn(base))
    check('Order value' in frames[0] and block > 0, 'limit ticket (s, then t for the kind): its order value shown, then applied in block %d' % block)
    check(comma(far) in frames[1], 'her offer at %s is in the book on the screen, put there by the event (nothing was read again)' % comma(far))
    screen = alice.headless(book + 'clickon:%s until:Limit_price wait:500 dump Esc' % comma(far))
    ticket = screen.split('----')[0]
    show('a level pointed at', ticket)
    check('[ %d' % far in ticket and 'Size' in ticket and 'Place an order' in ticket,
          'pointing at a level of the book opens a limit ticket with its price filled in')

    # ---- Orders: settle and cancel a row; it leaves by its event ----
    screen = alice.headless(book + '4 until:Remaining clickon:%s s until:Receive_order_proceeds:_applied dump c until:Cancel_order:_applied gone:%s dump' % (comma(far), comma(far)))
    frames = screen.split('----')
    show('her orders, a row settled and cancelled', frames[1])
    check('▸' in frames[0] and comma(far) in frames[0] and applied_block(frames[0], 'Receive order proceeds') > 0,
          'Mine: the row pointed at is chosen; s settles it (applied in block %d)' % applied_block(frames[0], 'Receive order proceeds'))
    check(applied_block(frames[1], 'Cancel order') > 0 and comma(far) not in frames[1],
          'c cancels it: applied, and the row left the list by her positionChanged event, with no reload')

    # ---- stops: the trigger is validated before anything is sent ----
    stop_at = relay - 7000
    keys = (book + 's until:Amount_to_sell t until:Limit_price t until:Trigger_price text:%d Tab text:0.0003 until:further_below dump Up ' % (relay + 1000)
            + 'Backspace ' * 6 + 'text:%d until:Amount_reserved Enter until:Place_sell_stop:_applied dump' % stop_at)
    screen = alice.headless(keys)
    frames = screen.split('----')
    check('A sell stop must trigger further below the current market price.' in frames[0] and 'Trigger price' in frames[0],
          'stop ticket: a trigger already reached is refused in words, on the ticket, before anything is sent')
    check(applied_block(frames[1], 'Place sell stop') > 0, 'a trigger below the market: placed, applied in block %d' % applied_block(frames[1], 'Place sell stop'))
    screen = alice.headless(book + '4 until:Remaining clickon:Stops until:Trigger wait:500 dump clickon:%s s wait:800 dump c until:Cancel_stop_order:_applied gone:%s dump'
                            % (comma(stop_at), comma(stop_at)))
    frames = screen.split('----')
    show('her stops', frames[0])
    check(comma(stop_at) in frames[0] and '· Armed' in frames[0] and 'applied' not in frames[1],
          'Mine, Stops: the new stop is armed; an armed stop has nothing to claim (s sends nothing)')
    check(comma(stop_at) not in frames[2], 'c cancels it: its row left by its event')

    # ---- lending and margin ----
    screen = alice.headless(book + '5 until:trading_balances wait:500 dump l until:Amount_to_lend text:1000 until:You_lend Enter until:Supply_to_lending_vault:_applied dump')
    frames = screen.split('----')
    show('her funds', frames[0])
    check('what @exchange holds for @alice' in frames[0] and '%s' % tn(base) in frames[0] and 'not in your wallet' in frames[0] and 'Lending vaults' in frames[0],
          'Funds: her two trading balances, said to be what the exchange holds (not her wallet), and the market\'s vaults')
    check(applied_block(frames[1], 'Supply to lending vault') > 0, 'lend ticket (l): 1,000 of the quote token to its vault, applied in block %d' % applied_block(frames[1], 'Supply to lending vault'))
    loan_at = relay - 3000
    keys = (book + 'x until:Liquidation_price text:99000 Tab text:0.0002 until:Amount_owed Enter until:loan_trigger_must_be_beyond_current_price dump Up '
            + 'Backspace ' * 5 + 'text:%d until:Amount_owed dump Enter until:applied_in_block dump' % loan_at)
    screen = alice.headless(keys)
    frames = screen.split('----')
    show('a margin ticket the service refused', frames[0])
    check('loan trigger must be beyond current price' in frames[0] and 'Liquidation price' in frames[0],
          'margin ticket (x): what the SERVICE refuses is said in its own words, and the ticket stays open')
    check('Collateral locked' in frames[1] and 'You receive' in frames[1] and 'Amount owed' in frames[1] and applied_block(frames[2], 'Borrow %s' % tn(quote)) > 0,
          'a loan liquidated at %s: collateral, advance and debt shown first, then applied in block %d' % (comma(loan_at), applied_block(frames[2], 'Borrow %s' % tn(quote))))
    # A second loan to repay from its row (the first is kept for the cascade).
    repaid = relay - 9000
    alice.headless(book + 'x until:Liquidation_price text:%d Tab text:0.0002 until:Amount_owed Enter until:applied_in_block' % repaid)
    screen = alice.headless(book + '4 until:Remaining clickon:Loans until:Liquidated_at wait:500 dump clickon:%s p until:Amount_to_repay until:You_repay dump Enter '
                            'until:Repay_and_release_collateral:_applied gone:%s dump' % (comma(repaid), comma(repaid)))
    frames = screen.split('----')
    show('her loans', frames[0])
    check(comma(loan_at) in frames[0] and comma(repaid) in frames[0] and 'Long' in frames[0], 'Mine, Loans: both loans, each with what is owed and pledged')
    check('You repay' in frames[1] and 'Collateral released' in frames[1] and comma(repaid) not in frames[2] and comma(loan_at) in frames[2],
          'p on a loan\'s row: a repay ticket about that loan; repaid whole, its row left by its event and the other stayed')

    # ---- liquidity ----
    screen = alice.headless(book + '5 until:trading_balances a until:Amount_to_add text:0.002 until:Required_quote dump Enter until:Add_liquidity:_applied')
    check('Required base' in screen and 'Required quote' in screen and applied_block(screen, 'Add liquidity') > 0, 'liquidity ticket (a): both required amounts shown, then applied')
    screen = alice.headless(book + '4 until:Remaining clickon:Liquidity until:Market_making wait:500 u until:Portion_to_remove Backspace Backspace Backspace text:50 until:Plus dump '
                            'Enter until:Remove_liquidity:_applied dump')
    frames = screen.split('----')
    check('You receive' in frames[0] and '[ 50' in frames[0] and applied_block(frames[1], 'Remove liquidity') > 0,
          'Mine, Liquidity: u removes a portion (half, typed): both amounts shown, then applied')

    # ---- a new market ----
    listed = len(alice.call('exchange', 'markets', {'page': {'first': 20}})['edges'])
    keys = ('until:%s n until:Base_token_number text:%d Tab text:%d Tab text:0.01 Tab text:650 Tab Tab text:1 until:Opening_price dump Enter until:Create_market:_applied dump'
            % (pair, base, quote))
    screen = alice.headless(keys)
    frames = screen.split('----')
    show('a new market', frames[0])
    block = applied_block(frames[1], 'Create market')
    check('Opening price' in frames[0] and '65,000' in frames[0] and block > 0, 'create-market ticket (n): the opening price of its reserves shown, then applied in block %d' % block)
    check(len(alice.call('exchange', 'markets', {'page': {'first': 20}}, at_least=block)['edges']) == listed + 1, 'and there is one market more')

    # ---- deposit and withdraw: asked of the wallet, which asks the user in ITS view ----
    before = held()
    screen = alice.headless(book + '5 until:trading_balances d until:Token_number text:1.5 until:You_deposit dump Enter until:asks_the_wallet_to_move_your_tokens dump')
    frames = screen.split('----')
    show('a deposit: the wallet\'s approval screen has come to the front', frames[1])
    check('Approved in' in frames[0] and 'your wallet' in frames[0] and 'asks the wallet to move your tokens' in frames[1] and '@exchange' in frames[1] and held() == before,
          'deposit ticket (d): it says the wallet approves it; sent, the WALLET\'s screen asks (naming @exchange) and nothing has moved')
    screen = alice.headless(book + '5 until:trading_balances d until:Token_number text:1.5 until:You_deposit Enter until:asks_the_wallet_to_move_your_tokens a until:Deposit:_applied wait:1500 dump')
    block = applied_block(screen, 'Deposit')
    after = held(block)
    check(block > 0 and after[quote] == before[quote] + 15_000, 'approved with one key in the wallet\'s screen: back in the exchange, ONE transaction, applied in block %d; her trading balance is 1.5 more' % block)
    check('{:,}'.format(after[quote] // 10_000) in screen.split('----')[0], 'and the Funds screen shows the new balance with no key pressed (read at that block by the plugin)')
    screen = alice.headless(book + '5 until:trading_balances w until:Token_number text:0.5 until:You_withdraw Enter until:asks_the_wallet_to_move_your_tokens a until:Withdraw:_applied')
    block = applied_block(screen, 'Withdraw')
    check(block > 0 and held(block)[quote] == after[quote] - 5_000, 'withdraw ticket (w): applied in block %d; her trading balance is 0.5 less' % block)



def x8_live(alice, market, base, quote):
    """Another account trades while she only looks: nothing is pressed."""
    print('X8  live: the screen moves while another account trades')
    pair = '%s/%s' % (tn(base), tn(quote))
    book = 'until:%s Enter until:spread ' % pair
    relay = int(alice.call('exchange', 'open', {'market': market})['price_ticks'])
    bid = relay - 100
    alice.headless(book + 'b until:Amount_to_spend t until:Limit_price text:%d Tab text:0.0005 until:Order_value Enter until:applied_in_block' % bid)

    def sale():
        time.sleep(6)
        push([exchange('taker', 'trade', {'market': market, 'sell_base': True, 'amount': 2 * 10 ** 6, 'min_output': 1, 'max_events': 64})])

    for keys, what in ((book + 'dump wait:11000 dump', 'book'), (book + '4 until:Remaining wait:500 dump wait:11000 dump', 'orders')):
        if what == 'orders':
            # (A fresh bid for the second look: the first sale filled the other.)
            relay = int(alice.call('exchange', 'open', {'market': market})['price_ticks'])
            bid = relay - 100
            alice.headless(book + 'b until:Amount_to_spend t until:Limit_price text:%d Tab text:0.0005 until:Order_value Enter until:applied_in_block' % bid)
        seller = threading.Thread(target=sale)
        seller.start()
        screen = alice.headless(keys)
        seller.join()
        frames = screen.split('----')
        if what == 'book':
            head = lambda frame: next((line for line in frame.split('\n') if ' 1 Markets ' in line), '')  # noqa: E731
            show('the book before and after somebody else\'s sale', head(frames[0]) + '\n' + head(frames[1]))
            check(head(frames[0]) != head(frames[1]) and 'as of block' in head(frames[1]),
                  'LIVE: the taker sold while she looked; the price and the block on her screen moved with no key pressed')
            check(frames[0].split('Time (UTC)')[1] != frames[1].split('Time (UTC)')[1], 'and the executions beside the book show the sale')
        else:
            row = lambda frame: next((line for line in frame.split('\n') if comma(bid) in line), '')  # noqa: E731
            show('her bid before and after', row(frames[0]) + '\n' + row(frames[1]))
            check(row(frames[0]) != row(frames[1]) and row(frames[0]) != '',
                  'LIVE: her bid was filled by somebody else; its row changed with no key pressed (folded from the level\'s event: she is sent none of her own for a fill)')


def x9_cascade(alice, market, base, quote):
    """A fall of the price that triggers her stop and liquidates her loan:
    process, claim and collect, from the view."""
    print('X9  a triggered stop, a liquidated loan, and collecting everything')
    pair = '%s/%s' % (tn(base), tn(quote))
    book = 'until:%s Enter until:spread ' % pair
    opened = alice.call('exchange', 'open', {'market': market})
    loans = alice.session('exchange')
    try:
        mine = [e['node'] for e in loans.call('loans', {'market': market, 'page': {'first': 10}})['edges']]
        stops = [e['node'] for e in loans.call('stops', {'page': {'first': 10}})['edges']]
    finally:
        loans.close()
    stops = [stop for stop in stops if stop['status'] == 'armed']
    check(len(mine) >= 1 and len(stops) >= 1, 'before: %d loan(s) of hers (the sales above may have liquidated one already) and %d armed stop(s)' % (len(mine), len(stops)))
    # The taker sells enough to take the relay well below all of them.
    target = min([int(loan['price_ticks']) for loan in mine if loan['active']] + [int(stop['trigger_ticks']) for stop in stops]) - 2500
    k = int(opened['k'])
    amount = int((k * LOT / (target * TICK)) ** 0.5) - int(opened['x']) + 3 * 10 ** 6
    push([exchange('taker', 'trade', {'market': market, 'sell_base': True, 'amount': amount, 'min_output': 1, 'max_events': 256})])
    time.sleep(1.5)
    screen = alice.headless(book + '5 until:trading_balances L until:Process_liquidations:_applied dump P until:Process_stop_orders:_applied dump')
    frames = screen.split('----')
    check(applied_block(frames[0], 'Process liquidations') > 0 and applied_block(frames[1], 'Process stop orders') > 0,
          'Funds: L processes liquidations and P processes stops, each applied in its block')
    screen = alice.headless(book + '4 until:Remaining clickon:Stops until:Trigger wait:800 dump s until:Return_stop_funds:_applied wait:1500 dump')
    frames = screen.split('----')
    show('her stops after the fall', frames[0])
    # (A stop's row; the line under the list says the chosen one again, with its kind.)
    rows = lambda frame: [line for line in frame.split('\n') if ('Sell %s' % tn(base) in line or 'Buy %s' % tn(base) in line) and 'Stop market' not in line]  # noqa: E731
    check('· Armed' not in frames[0] and ' s Return to balance' in frames[0] and len(rows(frames[0])) == len(stops), 'her stop(s) triggered: each row says what a claim pays')
    check(applied_block(frames[1], 'Return stop funds') > 0 and len(rows(frames[1])) == len(stops) - 1,
          's claims the chosen one (applied in block %d) and its row left by its event' % applied_block(frames[1], 'Return stop funds'))
    screen = alice.headless(book + '4 until:Remaining clickon:Loans until:Liquidated_at wait:800 dump')
    show('her loans after the fall', screen.split('----')[0])
    check('s Close' in screen and 'p Repay' not in screen, 'her loan was liquidated: its row offers the claim of its surplus')
    before = alice.call('exchange', 'funds', {'tokens': [base, quote]})
    screen = alice.headless(book + '4 until:Remaining e until:ollect wait:8000 dump')
    line = next((l for l in screen.split('\n') if 'Looked at' in l), '')
    print('  | ' + line.strip())
    check('claimed in' in line and 'applied in block' in line, 'e collects everything: bounded stretches, each one transaction, until the list is at its end')
    block = int(re.search(r'applied in block (\d+)', line).group(1))
    after = alice.call('exchange', 'funds', {'tokens': [base, quote]}, at_least=block)
    check(sum(f['held'] for f in after) > sum(f['held'] for f in before), 'what was collected is in her trading balances')
    screen = alice.headless(book + '4 until:Remaining clickon:Loans until:Liquidated_at wait:800 dump e until:ollect wait:3000 dump')
    frames = screen.split('----')
    check('None.' in frames[0] and 'Long' not in frames[0], 'the liquidated loan(s) were among what was collected: no row is left')
    check('nothing to claim there' in frames[1], 'collecting again finds nothing, and sends nothing')


def x10_history(alice, bob, market, base, quote):
    print('X10 the history, the escrow types, the news of the chain')
    do = lambda method, args, yes=False: alice.call_applied('exchange', method, args, yes=yes)  # noqa: E731
    page = lambda user, first=100, after=None, of=0: user.call('exchange', 'history', {'market': of, 'page': {'first': first, 'after': after}})  # noqa: E731
    rows = lambda found: [(e['node']['title'], e['node']['role'], e['node']['paid'], e['node']['received']) for e in found['edges']]  # noqa: E731
    before = page(alice)
    check(len(before['edges']) > 3 and all(e['node']['pair'] and e['node']['when'] and e['node']['block'] > 0 for e in before['edges']),
          'alice has a history of what the earlier phases did (%d rows on the first page), each with its market, time and block' % len(before['edges']))
    ids = [int(e['cursor']) for e in before['edges']]
    check(ids == sorted(ids, reverse=True) and len(set(ids)) == len(ids), 'newest first, no row twice')
    # A trade, an order placed and taken back.
    _, block = do('trade', {'market': market, 'sell_base': True, 'amount': LOT * 2, 'min_output': 1, 'max_events': 64})
    do('limit', {'market': market, 'bid': False, 'price': 69_000, 'amount': LOT * 3})
    _, block = do('cancel', {'market': market, 'bid': False, 'price': 69_000})
    found = alice.call('exchange', 'history', {'market': 0, 'page': {'first': 3}}, at_least=block)
    got = rows(found)
    check([r[0] for r in got] == ['Limit sell cancelled', 'Limit sell placed', 'Sold'] and got[2][1] == 'taker' and got[2][2] == '0.0002 %s' % tn(base)
          and got[2][3].endswith('%s' % tn(quote)) and got[1][2] == '0.0003 %s' % tn(base) and got[0][3] == '0.0003 %s' % tn(base),
          'after a trade, a limit order and its cancel: the three on top, with what was paid and received: %s' % got)
    trade = found['edges'][2]['node']
    check(trade['trade'] is True and trade['price'] and trade['market'] == market and found['pageInfo']['hasNextPage'],
          'the trade says its average price (%s) and its market; older rows follow' % trade['price'])
    older = page(alice, 2, found['pageInfo']['endCursor'])
    check(len(older['edges']) == 2 and int(older['edges'][0]['cursor']) < int(found['pageInfo']['endCursor']), 'the page after the cursor is of older rows')
    check(rows(page(alice, 3, None, market)) == got and page(alice, 3, None, 9999)['edges'] == [], 'one market\'s history; none of a market she never used')
    # A deposit and a withdrawal are her own transfers in the token ledger:
    # the exchange is not told of them, and they are in the WALLET's history.
    top = page(alice, 1)['edges'][0]['cursor']
    moved(alice, 'deposit', {'token': base, 'amount': 1_111, 'memo': 'history'})
    _, block = moved(alice, 'withdraw', {'token': base, 'amount': 1_111, 'memo': 'history'})
    check(alice.call('exchange', 'history', {'market': 0, 'page': {'first': 1}}, at_least=block)['edges'][0]['cursor'] == top,
          'a deposit and a withdrawal add no row here: they are the wallet\'s record (the exchange is not told of them)')
    wallet = alice.call('tokens', 'history', {'token': base, 'page': {'first': 4}}, at_least=block)
    check(len(wallet['edges']) >= 2, 'and the wallet\'s history of the token has them (%d rows read)' % len(wallet['edges']))
    # Nobody else's.
    theirs = rows(page(bob))
    check(all(r not in theirs for r in got[:2]) or theirs == [], 'bob is answered his own history: %d rows, alice\'s order rows not among them' % len(theirs))
    reply = graphql(bob, 'exchange', 'query{history(user:"alice", first:5){edges{cursor}}}', raw=True)
    check('permission denied' in reply and '"edges"' not in reply, 'the query service answers alice\'s history to alice only: bob is refused')
    check('"edges"' not in anonymous('query{history(user:"alice", first:5){edges{cursor}}}')[1], 'and nobody with no session')
    # The escrow types, for any caller.
    kinds = bob.call('exchange', 'account_kinds', {})
    check([(k['kind'], k['name'], k['users']) for k in kinds] == [(16, 'Trading balance', True), (17, "A book's funds", False)], 'the exchange names its two escrow types: %s' % [(k['kind'], k['name']) for k in kinds])
    # The terminal: Funds, h.
    pair = '%s/%s' % (tn(base), tn(quote))
    screen = alice.headless('until:%s Enter until:spread 5 until:trading wait:300 h until:newest until:Head_block wait:300 dump' % pair)
    show('the history screen', screen)
    check('what @alice did at @exchange' in screen and 'Limit sell cancelled' in screen and 'Sold (taker)' in screen, 'the terminal\'s history screen (Funds, h): her rows, the names with their mark')
    check('Head block' in screen and 'data at block' in screen, 'the terminal\'s footer says the head block it heard of and the block its data is as of')
    session = alice.session('exchange')
    try:
        session.call('open', {'market': market})
        time.sleep(3)
        news = session.call('liveness', {})
        check(news['state'] == 'fresh' and news['head'] > 0 and news['block'] > 0 and news['head'] - news['block'] <= 3 and news['quiet_ms'] < 5000,
              'the news of the chain, from the subscription\'s block notices: fresh, head %d, data at %d, heard %d ms ago' % (news['head'], news['block'], news['quiet_ms']))
        time.sleep(2)
        later = session.call('liveness', {})
        check(later['head'] > news['head'], 'the head it heard of advances by itself (%d -> %d) with no request for it' % (news['head'], later['head']))
    finally:
        session.close()


def main():
    resume = sys.argv[sys.argv.index('--from') + 1] if '--from' in sys.argv else ''
    for path in (wt.CLPSI, PSI, DEV + '/client/client-plugin.wasm', DEV + '/cli/cli.wasm', os.environ.get('PSINODE_BIN') or wt.NODE + '/psinode'):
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
        if resume not in ('x4', 'x6', 'x7', 'x8', 'live', 'x9', 'x10'):
            x5_no_session(market)
        if resume not in ('x6', 'x7', 'x8', 'live', 'x9', 'x10'):
            x4_view(alice, market, base, quote)
        if resume not in ('x7', 'x8', 'live', 'x9', 'x10'):
            x6_commands(alice, bob, market, base, quote)
            x6_figures(alice, market, base, quote)
        if resume not in ('x8', 'live', 'x9', 'x10'):
            x7_funds(alice, bob, base, quote)
        if resume not in ('live', 'x9', 'x10'):
            x8_tickets(alice, market, base, quote)
        if resume not in ('x9', 'x10'):
            x8_live(alice, market, base, quote)
        if resume != 'x10':
            x9_cascade(alice, market, base, quote)
        x10_history(alice, bob, market, base, quote)
        # THE LAST STEP: whatever phases ran, the exchange's host is as
        # the package leaves it. (X5 alone ever changes it, and restores it.)
        check(is_public('exchange') is False, 'at the end of the test http.isPublic(exchange) is false')
        print('\n%d checks passed' % wt.checks)
    finally:
        wt.stop_vaults()
        if '--keep' not in sys.argv:
            wt.stop()


if __name__ == '__main__':
    main()

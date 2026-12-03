#!/usr/bin/env python3
"""Seeds the Exchange demo's chain, ONCE: three accounts with keys of their own (issuer, maker, taker), the tokens
BTC and USD (nobody can recall or change them), the BTC/USD market at the real price of this moment, the lending
vaults, and the bots' trading balances. Writes ~/exchange-demo/chain-state.json and the bots' configurations.

These are test tokens of a local chain: not Bitcoin, not dollars, redeemable for nothing.
"""
import json
import os
import subprocess
import sys
import time

D = os.path.expanduser('~/exchange-demo')
sys.path.insert(0, D + '/maker')
from maker import real_price  # noqa: E402

PSIBASE = D + '/runtime/rust/release/psibase'
SOCK = D + '/chain/socket'
API = ['-a', 'http://psibase.localhost/', '--proxy', 'unix:' + SOCK]
KEYS = D + '/keys'
STATE = D + '/chain-state.json'

BTC_PRECISION, USD_PRECISION = 8, 5
LOT = 100_000            # 0.001 BTC
TICK = 1                 # 0.00001 USD for a lot = 0.01 USD for a whole BTC
BTC, USD = 10 ** BTC_PRECISION, 10 ** USD_PRECISION
RELAY_BTC = 10


def run(*args, stdin=None, check=True):
    out = subprocess.run([PSIBASE, *args, *API], input=stdin, capture_output=True, text=True, timeout=120)
    if check and out.returncode:
        raise RuntimeError('psibase %s: %s' % (' '.join(args[:3]), out.stderr.strip()[-600:]))
    return out


def push(actions, key=None):
    """One transaction; returns its trace. Then a block is waited for."""
    sign = ['-s', key] if key else []
    out = run('push', *sign, '--trace', 'json', '--console=false', '-', stdin=json.dumps(actions))
    time.sleep(1.5)
    try:
        return json.loads(out.stdout)
    except ValueError:
        return {}


def returned(trace, method):
    found = []

    def walk(x):
        if isinstance(x, dict):
            a = x.get('action')
            if isinstance(a, dict) and a.get('method') == method and x.get('retval') is not None:
                found.append(x['retval'])
            for v in x.values():
                walk(v)
        elif isinstance(x, list):
            for v in x:
                walk(v)
    walk(trace)
    if not found:
        raise RuntimeError('no result of %s in the trace' % method)
    return found[0]


def act(sender, service, method, data):
    return {'sender': sender, 'service': service, 'method': method, 'data': data}


def q(units):
    # (An integer above 2^53 is written as text: the node's JSON refuses it bare.)
    units = int(units)
    return {'value': units if units < 2 ** 53 else str(units)}


def own(a):
    return {'trustee': a, 'beneficiary': a, 'kind': 0, 'tag': ''}


def trading(a):
    return {'trustee': 'exchange', 'beneficiary': a, 'kind': 16, 'tag': ''}


def fuel(a):
    return {'trustee': 'vserver', 'beneficiary': a, 'kind': 2, 'tag': ''}


def transfer(sender, token, source, to, units, memo):
    return act(sender, 'tokens2', 'transfer', {'token_id': token, 'from': source, 'to': to, 'amount': q(units), 'memo': memo,
                                               'data': '', 'requireAck': False})


def key_of(name):
    path = '%s/%s.key' % (KEYS, name)
    if not os.path.exists(path):
        subprocess.run([PSIBASE, 'key', 'generate', '-o', path], check=True, capture_output=True)
    return path


def account(name, psi, psi_fuel):
    """An account with a key of its own, funded as a sign-up is, plus PSI for fuel."""
    key = key_of(name)
    run('create', '-k', key, name)
    time.sleep(1.5)
    push([act('prod', 'genesis', 'welcome', {'account': name})])
    push([transfer('prod', PSI, own('prod'), fuel(name), psi_fuel, 'fuel for the demo'),
          transfer('prod', PSI, own('prod'), own(name), psi, 'for the demo')])
    return key


def issue(symbol, precision, supply, issuer, key):
    token = int(returned(push([act(issuer, 'tokens2', 'create', {'precision': precision, 'max_issued': q(supply)})], key), 'create'))
    admin = returned(push([act(issuer, 'tokens2', 'getToken', {'token_id': token})], key), 'getToken')['nft']
    push([act(issuer, 'tokens2', 'mint', {'token_id': token, 'amount': q(supply), 'memo': 'the whole supply of the demo'})], key)
    push([act('symbol', 'symbol', 'admin_create', {'symbol': symbol, 'recipient': issuer})])
    symbol_nft = returned(push([act(issuer, 'symbol', 'getSymbol', {'symbol': symbol})], key), 'getSymbol')['ownerNft']
    push([act(issuer, 'nft', 'debit', {'nftId': symbol_nft, 'memo': 'the symbol is taken'}),
          act(issuer, 'nft', 'credit', {'nft_id': symbol_nft, 'debitor': 'symbol', 'memo': 'the symbol goes on the token'}),
          act(issuer, 'symbol', 'assign', {'token_id': token, 'symbol': symbol}),
          # Unrecallable (a flag that cannot be cleared), and the NFT that carries the token's control burned:
          # nobody, the issuer included, can recall, mint or change it from here on.
          act(issuer, 'tokens2', 'setTokenConf', {'token_id': token, 'index': 0, 'enabled': True}),
          act(issuer, 'nft', 'burn', {'nftId': admin}),
          act(issuer, 'exchange', 'offer', {'token': token})], key)
    print('token #%d is %s: %d decimals, unrecallable, its control burned' % (token, symbol.upper(), precision), flush=True)
    return token


def main():
    global PSI
    if os.path.exists(STATE):
        raise SystemExit('already seeded (%s): not issuing twice' % STATE)
    os.makedirs(KEYS, mode=0o700, exist_ok=True)
    PSI = int(open(D + '/chain/psi-token').read())
    resume = os.environ.get('RESUME_BTC')        # a run that stopped after BTC was issued: its token number
    keys = {name: key_of(name) for name in ('issuer', 'maker', 'taker')}
    if not resume:
        # The symbol service hands a symbol out as its own account: it needs fuel for that.
        push([transfer('prod', PSI, own('prod'), fuel('symbol'), 500000, 'fuel')])
        for name, psi, psi_fuel in (('issuer', 1000_0000, 1000_0000), ('maker', 1000_0000, 20000_0000), ('taker', 1000_0000, 10000_0000)):
            account(name, psi, psi_fuel)
            print('account %s (key %s)' % (name, keys[name]), flush=True)
    btc = int(resume) if resume else issue('btc', BTC_PRECISION, 21_000_000 * BTC, 'issuer', keys['issuer'])
    usd = issue('usd', USD_PRECISION, 100_000_000_000 * USD, 'issuer', keys['issuer'])
    # The bots accept the two tokens, are paid by the issuer, and deposit.
    for name, w_btc, w_usd, t_btc, t_usd in (('maker', 1000, 60_000_000, 30, 2_000_000), ('taker', 20, 1_200_000, 10, 600_000)):
        push([act(name, 'tokens2', 'setState', {'token_id': t, 'state': 1}) for t in (btc, usd)], keys[name])
        push([transfer('issuer', btc, own('issuer'), own(name), w_btc * BTC, 'demo funds'),
              transfer('issuer', usd, own('issuer'), own(name), w_usd * USD, 'demo funds')], keys['issuer'])
        push([transfer(name, btc, own(name), trading(name), t_btc * BTC, 'Exchange deposit'),
              transfer(name, usd, own(name), trading(name), t_usd * USD, 'Exchange deposit')], keys[name])
    # The market: the issuer funds the relay at the real price of this moment, and the lending vaults.
    price, source = real_price(['coinbase', 'kraken', 'bitstamp'])
    relay_usd = round(RELAY_BTC * price, 2)
    push([transfer('issuer', btc, own('issuer'), trading('issuer'), (RELAY_BTC + 3) * BTC, 'Exchange deposit'),
          transfer('issuer', usd, own('issuer'), trading('issuer'), int((relay_usd + 200_000) * USD), 'Exchange deposit')], keys['issuer'])
    market = int(returned(push([act('issuer', 'exchange', 'create', {
        'base': btc, 'quote': usd, 'base_amount': RELAY_BTC * BTC, 'quote_amount': int(relay_usd * USD),
        'base_lot': LOT, 'quote_tick': TICK})], keys['issuer']), 'create'))
    push([act('issuer', 'exchange', 'lend', {'market': market, 'base': True, 'amount': 3 * BTC}),
          act('issuer', 'exchange', 'lend', {'market': market, 'base': False, 'amount': 200_000 * USD})], keys['issuer'])
    state = {'port': 8767, 'psi': PSI, 'btc': btc, 'usd': usd, 'market': market, 'base_lot': LOT, 'quote_tick': TICK,
             'btc_precision': BTC_PRECISION, 'usd_precision': USD_PRECISION,
             'seeded_at_price': price, 'price_source': source, 'relay_btc': RELAY_BTC, 'relay_usd': relay_usd,
             'note': 'local test tokens: not Bitcoin, not dollars'}
    json.dump(state, open(STATE, 'w'), indent=2)
    common = {'market': market, 'socket': SOCK, 'psibase': PSIBASE}
    if not os.path.exists(D + '/maker/config.json'):
        json.dump(dict(common, account='maker', key=keys['maker'], interval=4.0, levels=5, half_spread_bps=2.0, grid_usd=0, step_bps=2.5,
                       sizes_btc=[0.05, 0.10, 0.15, 0.25, 0.40], recenter_bps=1.0, peg_bps=0.5, refill_below=0.6,
                       sources=['coinbase', 'kraken', 'bitstamp']), open(D + '/maker/config.json', 'w'), indent=2)
    if not os.path.exists(D + '/maker/taker.json'):
        json.dump(dict(common, account='taker', key=keys['taker'], taker_wait=[6, 20], taker_lots=[1, 12]),
                  open(D + '/maker/taker.json', 'w'), indent=2)
    print(json.dumps(state), flush=True)


if __name__ == '__main__':
    main()

#!/usr/bin/env python3
"""Seed a FRESH local development chain with firm BTC/USD tokens of `tokens2`.

PORTED to tokens2's one-transfer model (5 December 2026: `accept`, `transfer`
with `flags` and `terms`, an issuer that is an account for good, the three
rights given up with `setTokenConf`) and NOT RUN: the demo chain of
docs/exchange/RUNNING.md does not boot `tokens2` yet (demo/prepare_packages.py
makes a legacy overlay). The model is rust/clpsi/tests/exchange_test.py `seed`.

These are demo assets, not externally backed BTC or dollars. Their issuer
(`liquidity`) gives up taking, freezing and cancelling after issuance, so
that their markets take margin. All transactions are real.
"""
import json
from pathlib import Path
import subprocess
from bridge import ROOT, CLI, API, push, action, quantity


def call(sender, service, method, args):
    result = push([action(sender, service, method, args)])
    return result["actionTraces"][0].get("retval")


def create_account(name):
    result = subprocess.run([CLI, "create", "-a", API, "-i", "-S", "accounts", name],
                            capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise RuntimeError(result.stderr)


def own(account):
    """An account's own balance, as an address of the token ledger."""
    return {"trustee": account, "beneficiary": account, "kind": 0, "tag": ""}


def trading(account):
    """What the exchange holds for an account: `{exchange, account, 16}`."""
    return {"trustee": "exchange", "beneficiary": account, "kind": 16, "tag": ""}


def transfer(sender, token, source, to, amount, memo):
    return action(sender, "tokens2", "transfer", {"token_id": token, "from": source, "to": to,
                  "amount": quantity(amount), "memo": memo, "data": "", "flags": 0, "terms": 0})


def issue(symbol, precision, supply):
    """A FIRM tokens2 token (so that its markets take margin): its symbol
    assigned, then its issuer's rights to take from any address (0), to
    freeze (1) and to cancel (2) given up, each for good."""
    token = int(call("liquidity", "tokens2", "create", {
        "precision": precision, "max_issued": quantity(supply)}))
    call("liquidity", "tokens2", "mint", {
        "token_id": token, "amount": quantity(supply), "memo": "Local demo issuance"})
    call("symbol", "symbol", "admin_create", {"symbol": symbol, "recipient": "liquidity"})
    symbol_nft = call("liquidity", "symbol", "getSymbol", {"symbol": symbol})["ownerNft"]
    push([
        # The symbol's NFT is offered to the symbol service, which takes it
        # while the symbol is on the token.
        action("liquidity", "nft", "credit", {"nft_id": symbol_nft, "debitor": "symbol", "memo": "Put the symbol on the token"}),
        action("liquidity", "symbol", "assign", {"token_id": token, "symbol": symbol}),
        *[action("liquidity", "tokens2", "setTokenConf", {"token_id": token, "index": right, "enabled": True}) for right in (0, 1, 2)],
        # The exchange takes deposits of a token once it holds it (it
        # accepts the token and offers trading balances in it).
        action("liquidity", "exchange", "offer", {"token": token}),
    ])
    print(f"Issued firm {symbol.upper()}, tokens2 token #{token}", flush=True)
    return token


def main():
    marker = ROOT / "demo/seed.json"
    if marker.exists():
        raise RuntimeError("Demo is already seeded; refusing duplicate issuance")
    for wallet in ("alice", "bob", "carol", "liquidity"):
        create_account(wallet)
    btc = issue("btc", 8, 10_000 * 10**8)
    usd = issue("usd", 4, 1_000_000_000 * 10**4)
    for user in ("alice", "bob", "carol"):
        # Each accepts the two tokens (their issuer's terms), lets deposits
        # land, and is paid by the issuer.
        push([action(user, "tokens2", "accept", {"token_id": token}) for token in (btc, usd)])
        push([action(user, "tokens2", "setState", {"token_id": token, "state": 1}) for token in (btc, usd)])
        push([transfer("liquidity", token, own("liquidity"), own(user), amount, "Local demo wallet funding")
              for token, amount in ((btc, 10 * 10**8), (usd, 1_000_000 * 10**4))])
    # A deposit is the user's own transfer into what the exchange holds for
    # them (their trading balance); every exchange action spends from it,
    # and what the exchange pays lands in it.
    for user in ("alice", "bob", "carol", "liquidity"):
        push([transfer(user, token, own(user), trading(user), amount, "Exchange deposit")
              for token, amount in ((btc, (200 if user == "liquidity" else 2) * 10**8),
                                    (usd, (20_000_000 if user == "liquidity" else 200_000) * 10**4))])
    market = int(call("liquidity", "exchange", "create", {
        "base": btc, "quote": usd, "base_amount": 100 * 10**8,
        "quote_amount": 10_000_000 * 10**4, "base_lot": 10_000, "quote_tick": 1}))
    call("liquidity", "exchange", "lend", {"market": market, "base": True, "amount": 50 * 10**8})
    call("liquidity", "exchange", "lend", {"market": market, "base": False, "amount": 5_000_000 * 10**4})
    for user, bid, price, amount in (
        ("alice", True, 99_000, 50_000 * 10**4),
        ("carol", True, 99_000, 25_000 * 10**4),
        ("bob", False, 101_000, 50_000_000),
        ("carol", False, 102_000, 25_000_000),
    ):
        call(user, "exchange", "limit", {"market": market, "bid": bid, "price": price, "amount": amount})
    # A live overcollateralized position, below its shared price trigger.
    call("alice", "exchange", "borrow", {"market": market, "long": True, "price": 80_000, "units": 100})
    metadata = {"base": btc, "quote": usd, "market": market, "price_usd": 100_000,
                "assets": "Local demonstration tokens; no external BTC/USD redemption"}
    marker.write_text(json.dumps(metadata, indent=2) + "\n")
    print(json.dumps(metadata), flush=True)


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""A tiny taker for the Exchange demo: small random market orders against the
maker, so that the tape and the candles move. Python 3, standard library only.

Every `taker_wait` (a range of seconds) it buys or sells a random whole number
of lots at the market, as its own account. It leans against its own inventory
(the more BTC it holds of its starting 50/50, the likelier it sells), so it
does not run out. A refusal or an error is logged and it carries on.

  taker.py [config.json]          (default: taker.json beside this file)
"""
import json
import os
import random
import signal
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from maker import Chain, exchange, log  # noqa: E402

DEFAULTS = {"account": "taker", "market": 1, "taker_wait": [6, 20], "taker_lots": [1, 12]}


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "taker.json")
    cfg = dict(DEFAULTS)
    cfg.update(json.load(open(path)))
    chain, me, market = Chain(cfg), cfg["account"], int(cfg["market"])
    stopping = []
    signal.signal(signal.SIGTERM, lambda *_: stopping.append(1))
    signal.signal(signal.SIGINT, lambda *_: stopping.append(1))
    log("taker starts: account %s, market %d" % (me, market))
    while not stopping:
        try:
            m = chain.graphql("exchange", 'query{market(id:%d){base quote baseLot quoteTick x y baseToken{precision} quoteToken{precision}}}'
                              % market)["market"]
            cfg["base"], cfg["quote"] = int(m["base"]), int(m["quote"])
            lot, tick = int(m["baseLot"]), int(m["quoteTick"])
            bp, qp = int(m["baseToken"]["precision"]), int(m["quoteToken"]["precision"])
            price = int(m["y"]) * lot // (int(m["x"]) * tick)        # the relay's, in ticks
            d = chain.graphql("exchange", 'query{funds(user:"%s",tokenIds:[%d,%d]){token held}}' % (me, cfg["base"], cfg["quote"]))
            held = {int(f["token"]): int(f["held"]) for f in d["funds"]}
            if len(held) == 2:
                btc_value = held[cfg["base"]] // lot * price * tick
                share = btc_value / max(1, btc_value + held[cfg["quote"]])
                sell = random.random() < share
                lots = random.randint(*cfg["taker_lots"])
                # A buy is paid in quote: a little over the price, the rest comes back.
                amount = lots * lot if sell else lots * price * tick * 1002 // 1000
                refused = chain.push([exchange(me, "trade", {"market": market, "sell_base": sell, "amount": amount,
                                                              "min_output": 1, "max_events": 64})])
                log("%s %.4f BTC near %.2f%s" % ("sell" if sell else "buy ", lots * lot / 10 ** bp,
                                                 price * (tick / 10 ** qp) / (lot / 10 ** bp),
                                                 "  REFUSED: " + refused[-200:] if refused else ""))
        except Exception as e:
            log("failed: %s: %s" % (type(e).__name__, str(e)[:300]))
        end = time.time() + random.uniform(*cfg["taker_wait"])
        while not stopping and time.time() < end:
            time.sleep(0.25)
    log("taker stopped")


if __name__ == "__main__":
    main()

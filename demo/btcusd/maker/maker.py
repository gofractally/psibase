#!/usr/bin/env python3
"""A market maker for the Exchange demo's BTC/USD market, pegged to the real price.

Python 3, standard library only. Every `interval` seconds it

  1. reads the real BTC/USD price from a public ticker that needs no key
     (the first source that answers of `sources`: nothing is sent but the
     request itself, with a generic User-Agent);
  2. reads the market's relay and its own resting orders from the exchange's
     query service (GraphQL, with its own login token);
  3. keeps a ladder of `levels` bids and `levels` asks on a fixed price grid
     around the real price: only the levels that fell off the ladder are
     cancelled and only the missing ones placed, a level that was mostly
     filled is cancelled and placed again at full size, proceeds are collected;
  4. moves the relay's reserves to the real price with one trade of exactly
     the size that takes it there (the relay is a constant-product pool that
     a taker meets before the book: left alone it would stay where the last
     taker left it, and the first level of the ladder on its wrong side would
     trade against it);
  5. sends all of it as ONE transaction (its actions run in order: cancels,
     the relay trade, then the new levels), so nothing depends on an earlier
     transaction of the same tick, and waits a block before reading again.

A refused transaction or a network error is logged and the next tick starts
from what the chain says: nothing is remembered between ticks but the
ladder's centre (`anchor`) and the grid.

  maker.py [config.json]          (default: config.json beside this file)

See README.txt for the parameters. Units: a price is in TICKS (one tick is
`quote_tick` of the quote's smallest unit for `base_lot` of the base's), a
size in LOTS.
"""
import http.client
import json
import math
import os
import random
import signal
import socket
import subprocess
import sys
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
DEFAULTS = {
    "account": "maker",
    "market": 1,
    "interval": 4.0,             # seconds between ticks
    "levels": 5,                 # resting prices a side (the market's cap is 128 prices for everybody)
    "half_spread_bps": 2.0,      # best bid/ask are at least this far from the real price (1 bps = 0.01%)
    "grid_usd": 0,               # distance between levels in USD; 0 = chosen once from the price (about step_bps)
    "step_bps": 2.5,
    "sizes_btc": [0.05, 0.10, 0.15, 0.25, 0.40],   # size of level 1..n (the last repeats)
    "recenter_bps": 1.0,         # the ladder is centred again when the real price left its centre by this much
    "peg_bps": 0.5,              # the relay is moved when its price is this far from the real price
    "refill_below": 0.6,         # a level filled below this part of its size is placed again
    "sources": ["coinbase", "kraken", "bitstamp"],
    "min_btc": 5.0, "min_usd": 300000.0,       # trading balance below this: deposit from the maker's wallet balance
    "deposit_btc": 10.0, "deposit_usd": 600000.0,
    "heartbeat": 30,             # seconds between status lines when nothing was done
}
SOURCES = {
    "coinbase": ("https://api.exchange.coinbase.com/products/BTC-USD/ticker",
                 lambda j: (float(j["bid"]) + float(j["ask"])) / 2),
    "kraken": ("https://api.kraken.com/0/public/Ticker?pair=XBTUSD",
               lambda j: (float(j["result"]["XXBTZUSD"]["b"][0]) + float(j["result"]["XXBTZUSD"]["a"][0])) / 2),
    "bitstamp": ("https://www.bitstamp.net/api/v2/ticker/btcusd/",
                 lambda j: (float(j["bid"]) + float(j["ask"])) / 2),
}


def log(*words):
    print(time.strftime("%Y-%m-%d %H:%M:%S"), *words, flush=True)


class Unix(http.client.HTTPConnection):
    """HTTP over the node's unix socket."""

    def __init__(self, path, timeout=10):
        super().__init__("localhost", timeout=timeout)
        self.path = path

    def connect(self):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(self.timeout)
        self.sock.connect(self.path)


class Chain:
    """The node, through its unix socket: GraphQL reads and pushed transactions."""

    def __init__(self, cfg):
        self.cfg = cfg
        self.socket = cfg["socket"]
        self.psibase = cfg["psibase"]
        self.key = cfg["key"]
        self.account = cfg["account"]
        self.token = None

    def login(self):
        out = subprocess.run([self.psibase, "login", self.account, "-s", self.key, "-a", "http://psibase.localhost/",
                              "--proxy", "unix:" + self.socket], capture_output=True, text=True, timeout=30)
        if out.returncode:
            raise RuntimeError("login refused: " + out.stderr.strip()[-300:])
        self.token = out.stdout.strip().split()[-1]

    def graphql(self, service, query, own=True):
        for attempt in (0, 1):
            if own and not self.token:
                self.login()
            c = Unix(self.socket)
            headers = {"Host": service + ".psibase.localhost", "Content-Type": "application/graphql"}
            if own:
                headers["Authorization"] = "Bearer " + self.token
            try:
                c.request("POST", "/graphql", body=query.encode(), headers=headers)
                r = c.getresponse()
                body = r.read().decode()
            finally:
                c.close()
            if r.status == 401 and attempt == 0:
                self.token = None
                continue
            if r.status != 200:
                raise RuntimeError("query refused (%d): %s" % (r.status, body[:300]))
            answer = json.loads(body)
            if answer.get("errors"):
                text = json.dumps(answer["errors"])[:300]
                if "permission denied" in text and attempt == 0:
                    self.token = None
                    continue
                raise RuntimeError("query error: " + text)
            return answer["data"]

    def push(self, actions):
        """One transaction. Returns None when applied, else the node's words."""
        out = subprocess.run([self.psibase, "push", "-s", self.key, "-a", "http://psibase.localhost/", "--proxy",
                              "unix:" + self.socket, "--console=false", "-"], input=json.dumps(actions),
                             capture_output=True, text=True, timeout=60)
        if out.returncode == 0:
            return None
        lines = [l for l in out.stderr.strip().splitlines() if l.strip()]
        return (" | ".join(lines[-4:]) or "refused")[:500]


def real_price(names):
    """The real BTC/USD price: the first source that answers."""
    for name in names:
        url, read = SOURCES[name]
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0", "Accept": "application/json"})
            with urllib.request.urlopen(req, timeout=6) as r:
                price = read(json.loads(r.read()))
            if price > 0 and math.isfinite(price):
                return price, name
        except Exception as e:  # the next source
            last = "%s: %s" % (name, e)
    raise RuntimeError("no price source answered (%s)" % last)


def exchange(sender, method, data):
    return {"sender": sender, "service": "exchange", "method": method, "data": data}


def nice_grid(usd):
    """1, 2 or 5 times a power of ten, the nearest below."""
    power = 10 ** math.floor(math.log10(usd))
    return max(m * power for m in (1, 2, 5) if m * power <= usd)


class Maker:
    def __init__(self, cfg):
        self.cfg = cfg
        self.chain = Chain(cfg)
        self.me = cfg["account"]
        self.market = int(cfg["market"])
        self.anchor = None       # the ladder's centre, in ticks
        self.grid = None         # ticks between levels
        self.last_line = 0
        self.stopping = False
        self.ticks_done = 0

    def read(self):
        q = ('query{market(id:%d){base quote baseLot quoteTick x y k baseToken{precision} quoteToken{precision}}'
             ' orders(user:"%s",market:%d,first:100){edges{node{bid price remaining proceeds active status}}}}'
             % (self.market, self.me, self.market))
        d = self.chain.graphql("exchange", q)
        m = d["market"]
        if m is None:
            raise RuntimeError("there is no market %d" % self.market)
        self.lot, self.tick = int(m["baseLot"]), int(m["quoteTick"])
        self.base, self.quote = int(m["base"]), int(m["quote"])
        self.bp, self.qp = int(m["baseToken"]["precision"]), int(m["quoteToken"]["precision"])
        # One tick in USD per whole BTC.
        self.tick_usd = (self.tick / 10 ** self.qp) / (self.lot / 10 ** self.bp)
        x, y, k = int(m["x"]), int(m["y"]), int(m["k"])
        orders = {(e["node"]["bid"], int(e["node"]["price"])): e["node"] for e in d["orders"]["edges"]}
        return x, y, k, orders

    def lots(self, level):
        sizes = self.cfg["sizes_btc"]
        btc = sizes[min(level, len(sizes) - 1)]
        return max(1, round(btc * 10 ** self.bp / self.lot))

    def tick_once(self):
        cfg = self.cfg
        price, source = real_price(cfg["sources"])
        x, y, k, orders = self.read()
        mid = round(price / self.tick_usd)
        if self.grid is None:
            usd = cfg["grid_usd"] or nice_grid(price * cfg["step_bps"] / 10000)
            self.grid = max(1, round(usd / self.tick_usd))
        half = max(1, round(mid * cfg["half_spread_bps"] / 10000))
        recenter = round(mid * cfg["recenter_bps"] / 10000)
        if self.anchor is None or abs(mid - self.anchor) > recenter:
            self.anchor = mid
        g = self.grid
        best_bid = (self.anchor - half) // g * g
        best_ask = -((-(self.anchor + half)) // g) * g
        if best_bid <= 0:
            raise RuntimeError("the price is below the grid")
        want = {}
        for i in range(int(cfg["levels"])):
            if best_bid - i * g > 0:
                want[(True, best_bid - i * g)] = i
            want[(False, best_ask + i * g)] = i
        actions, notes, place = [], [], []
        for key, node in sorted(orders.items()):
            bid, p = key
            if key not in want:
                actions.append(exchange(self.me, "cancel", {"market": self.market, "bid": bid, "price": p}))
                notes.append("cancel %s %s" % ("bid" if bid else "ask", self.usd(p)))
                continue
            n = self.lots(want[key])
            full = n * p * self.tick if bid else n * self.lot
            if int(node["remaining"]) < cfg["refill_below"] * full:
                actions.append(exchange(self.me, "cancel", {"market": self.market, "bid": bid, "price": p}))
                place.append(key)
                notes.append("refill %s %s" % ("bid" if bid else "ask", self.usd(p)))
            elif int(node["proceeds"]) > 0:
                actions.append(exchange(self.me, "settle", {"market": self.market, "bid": bid, "price": p}))
                notes.append("collect %s %s" % ("bid" if bid else "ask", self.usd(p)))
        place += [key for key in want if key not in orders]
        # The relay's price in ticks, and the trade that takes it to the real
        # price (kept strictly inside the ladder's best bid and ask).
        relay = (y * self.lot) / (x * self.tick)
        target = min(max(mid, best_bid + 1), best_ask - 1)
        outside = relay <= best_bid or relay >= best_ask
        if outside or abs(relay - target) > max(1.0, mid * cfg["peg_bps"] / 10000):
            want_x = math.isqrt(k * self.lot // (target * self.tick))
            if want_x > x:
                amount, sell = want_x - x, True
            else:
                amount, sell = math.isqrt(k * target * self.tick // self.lot) - y, False
            if amount > 0:
                actions.append(exchange(self.me, "trade", {"market": self.market, "sell_base": sell, "amount": amount,
                                                           "min_output": 0, "max_events": 64}))
                notes.append("relay %s -> %s (%s %s)" % (self.usd(relay), self.usd(target), "sell" if sell else "buy",
                                                         self.units(amount, sell)))
        for bid, p in sorted(place):
            n = self.lots(want[(bid, p)])
            amount = n * p * self.tick if bid else n * self.lot
            actions.append(exchange(self.me, "limit", {"market": self.market, "bid": bid, "price": p, "amount": amount}))
            notes.append("%s %s x %s" % ("bid" if bid else "ask", self.usd(p), n * self.lot / 10 ** self.bp))
        status = "real %.2f (%s) relay %s ladder %s / %s" % (price, source, self.usd(relay), self.usd(best_bid), self.usd(best_ask))
        if actions:
            refused = self.chain.push(actions)
            if refused:
                log("REFUSED (%d actions): %s" % (len(actions), refused))
                self.one_by_one(actions)
            else:
                log(status, "|", "; ".join(notes))
            self.last_line = time.time()
            time.sleep(1.5)      # a block, before anything is read again
        elif time.time() - self.last_line >= cfg["heartbeat"]:
            log(status, "| %d orders resting, nothing to do" % len(orders))
            self.last_line = time.time()
        self.ticks_done += 1
        if self.ticks_done % 15 == 1:
            self.top_up()

    def one_by_one(self, actions):
        """After a refused transaction: each action in its own, a block
        apart, so that one the service refuses does not hold the others."""
        for a in actions:
            time.sleep(1.2)
            refused = self.chain.push([a])
            if refused:
                log("  refused alone: %s %s: %s" % (a["method"], json.dumps(a["data"]), refused[-200:]))

    def top_up(self):
        """Deposits from the maker's own balance when its trading balance runs low."""
        d = self.chain.graphql("exchange", 'query{funds(user:"%s",tokenIds:[%d,%d]){token held}}' % (self.me, self.base, self.quote))
        held = {int(f["token"]): int(f["held"]) for f in d["funds"]}
        for token, prec, low, more, name in ((self.base, self.bp, self.cfg["min_btc"], self.cfg["deposit_btc"], "BTC"),
                                             (self.quote, self.qp, self.cfg["min_usd"], self.cfg["deposit_usd"], "USD")):
            if held.get(token, 0) < low * 10 ** prec:
                refused = self.chain.push([{"sender": self.me, "service": "tokens2", "method": "transfer", "data": {
                    "token_id": token, "from": {"trustee": self.me, "beneficiary": self.me, "kind": 0, "tag": ""},
                    "to": {"trustee": "exchange", "beneficiary": self.me, "kind": 16, "tag": ""},
                    "amount": {"value": int(more * 10 ** prec)}, "memo": "maker deposit", "data": "", "requireAck": False}}])
                log("trading balance of %s is low (%s): deposit of %s %s" % (name, held.get(token, 0) / 10 ** prec, more,
                                                                             "REFUSED: " + refused if refused else "made"))
                time.sleep(1.5)

    def usd(self, ticks):
        return "%.2f" % (ticks * self.tick_usd)

    def units(self, amount, base):
        return "%.8f BTC" % (amount / 10 ** self.bp) if base else "%.2f USD" % (amount / 10 ** self.qp)

    def cancel_all(self):
        try:
            _, _, _, orders = self.read()
            actions = [exchange(self.me, "cancel", {"market": self.market, "bid": bid, "price": p}) for bid, p in sorted(orders)]
            if actions:
                refused = self.chain.push(actions)
                log("stopping: %d orders cancelled" % len(actions) if not refused else "stopping: cancel refused: " + refused)
        except Exception as e:
            log("stopping: could not cancel:", e)

    def run(self):
        log("maker starts: account %s, market %d, every %ss, %d levels a side" % (self.me, self.market, self.cfg["interval"], self.cfg["levels"]))
        if self.cfg["recenter_bps"] >= self.cfg["half_spread_bps"]:
            log("NOTE: recenter_bps should be below half_spread_bps, or the ladder can trail across the real price")
        failures = 0
        while not self.stopping:
            started = time.time()
            try:
                self.tick_once()
                failures = 0
            except Exception as e:
                failures += 1
                log("tick failed (%d in a row): %s: %s" % (failures, type(e).__name__, str(e)[:300]))
            # After repeated failures it waits longer, up to a minute.
            wait = self.cfg["interval"] * min(15, 1 + failures) - (time.time() - started)
            end = time.time() + max(0.5, wait)
            while not self.stopping and time.time() < end:
                time.sleep(0.25)
        if self.cfg.get("cancel_on_stop", True):
            self.cancel_all()
        log("maker stopped")


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "config.json")
    cfg = dict(DEFAULTS)
    cfg.update(json.load(open(path)))
    maker = Maker(cfg)

    def stop(*_):
        maker.stopping = True
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    random.seed()
    maker.run()


if __name__ == "__main__":
    main()

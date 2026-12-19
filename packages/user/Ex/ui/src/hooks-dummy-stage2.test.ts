// STAGE 2 in the dummy hooks (build2/plugin-2.schema): what the Margin views are built on. Every test goes through
// the contract (src/hooks.ts) and nothing else. A part of stage 2 is open per market; what is closed answers nothing.
import { afterEach, describe, expect, it } from "vitest";

import type { Balance, Live, OrderInput, Position, Ratio } from "./hooks";
import { BUILT, type Dummy, type DummyOptions, makeDummy } from "./hooks-dummy";
import { first, rowsOf } from "./lib/history";
import { compare, parsePrice } from "./lib/price";

let made: Dummy[] = [];
const dummy = (options: DummyOptions = {}) => {
    const d = makeDummy({ frozen: true, ...options });
    made.push(d);
    return d;
};
afterEach(() => {
    for (const d of made) d.stop();
    made = [];
});
const now = <T,>(live: Live<T>) => first(live);
const row = async (d: Dummy, token: number) => (await now(d.balances([token])))[0] as Balance;
const pos = async (d: Dummy, market = 1) => (await now(d.position(market))) as Position;
const opened = async (d: Dummy, market: number) => (await now(d.market_margin(market)))!.open;
const BTC = 3, USD = 2, ETH = 4; // prettier-ignore
const price = (text: string, side: "BUY" | "SELL") => parsePrice(text, 8, 4, side) as Ratio;
const margin = (side: "BUY" | "SELL", text: string, amount: bigint, more: Partial<OrderInput> = {}): OrderInput => ({ market: 1, mode: "MARGIN", side, amount, limit: price(text, side), kind: "STANDARD", expires: null, auto: true, ...more });

describe("the parts of stage 2 are opened per market, in the order they land", () => {
    it("a part is open only where it was opened, and never ahead of the part it needs or of what is built", async () => {
        const closed = { margin: false, borrow: false, lend: false, exit_queue: false };
        expect(await opened(dummy(), 1)).toEqual(closed);
        // borrowing needs margin and the exit queue; lending needs borrowing
        expect(await opened(dummy({ open: ["borrow", "lend"] }), 1)).toEqual(closed);
        expect(await opened(dummy({ open: ["margin", "borrow", "lend"] }), 1)).toEqual({ ...closed, margin: true });
        const d = dummy({ openIn: { 2: ["margin"] } });
        expect([await opened(d, 1), await opened(d, 2)]).toEqual([closed, { ...closed, margin: true }]);
        // asked for whole, a market has exactly the parts that are built here
        const all = await opened(dummy({ open: ["margin", "exit_queue", "borrow", "lend"] }), 1);
        expect(Object.entries(all).filter(([, on]) => on).map(([part]) => part).sort()).toEqual([...BUILT].sort());
    });
    it("opened while a view looks, the market's answer is PUSHED: nothing asks again", async () => {
        const d = dummy(), seen: boolean[] = []; // prettier-ignore
        const stop = d.market_margin(1)((m) => seen.push(m!.open.margin));
        d.set_open(1, ["margin"]);
        d.set_open(2, ["margin"]);
        d.set_open(1, []);
        expect(seen).toEqual([false, true, true, false]);
        stop();
        d.set_open(1, ["margin"]);
        expect(seen.length).toBe(4);
    });
    it("the Margin account is one market's own: another market's is closed, and only the market's two tokens go in", async () => {
        const d = dummy({ openIn: { 1: ["margin"] } });
        expect(await d.deposit(USD, 1_000n, "MARGIN", 2, false)).toMatchObject({ state: "REFUSED", refused: "margin not open" });
        expect(await d.transfer(2, USD, 1_000n, "SPOT", "MARGIN")).toMatchObject({ state: "REFUSED", refused: "margin not open" });
        expect(await d.transfer(1, ETH, 1_000n, "SPOT", "MARGIN")).toMatchObject({ state: "REFUSED", refused: "not this market's token" });
        expect(await d.deposit(ETH, 1_000n, "MARGIN", 1, false)).toMatchObject({ state: "REFUSED", refused: "not this market's token" });
        expect(await now(d.position(2))).toBeNull();
        expect((await pos(d, 1)).holding).toEqual({ base: 0n, quote: 80_000_000n });
    });
});

describe("a transfer", () => {
    it("Spot to Margin: Max is exactly what Spot holds; one unit more is refused and nothing moves; Max itself goes whole", async () => {
        const d = dummy({ open: ["margin"] }), spot = (await row(d, USD)).spot; // prettier-ignore
        expect(spot).toBe(250_000_000n);
        expect(await now(d.move_preview(1, USD, "SPOT", "MARGIN", null))).toEqual({ max: spot, ratio_after_ppm: null, line_after: null, refused: null });
        expect(await now(d.move_preview(1, USD, "SPOT", "MARGIN", spot + 1n))).toMatchObject({ max: spot, refused: "insufficient funds" });
        expect(await d.transfer(1, USD, spot + 1n, "SPOT", "MARGIN")).toMatchObject({ state: "REFUSED", refused: "insufficient funds" });
        expect([(await row(d, USD)).spot, (await pos(d)).holding.quote]).toEqual([spot, 80_000_000n]);
        expect((await d.transfer(1, USD, spot, "SPOT", "MARGIN")).state).toBe("APPLIED");
        expect(await row(d, USD)).toMatchObject({ spot: 0n, margin: 80_000_000n + spot, wallet: 820_000_000n });
        expect((await pos(d)).holding.quote).toBe(80_000_000n + spot);
        const [line] = rowsOf(await now(d.history(null, null, null, 1, null)));
        expect(line).toMatchObject({ what: "MOVE", market: 1, token: USD, amount: spot, memo: "Margin transfer" });
    });
    it("Margin to Spot and Margin to the wallet: Max is what is free there, to the unit", async () => {
        const d = dummy({ open: ["margin"] }), free = (await pos(d)).free.quote; // prettier-ignore
        expect(free).toBe(80_000_000n);
        expect((await now(d.move_preview(1, USD, "MARGIN", "SPOT", null))).max).toBe(free);
        expect(await d.transfer(1, USD, free + 1n, "MARGIN", "SPOT")).toMatchObject({ state: "REFUSED", refused: "insufficient funds" });
        expect((await d.transfer(1, USD, 30_000_000n, "MARGIN", "SPOT")).state).toBe("APPLIED");
        expect(await row(d, USD)).toMatchObject({ spot: 280_000_000n, margin: 50_000_000n });
        expect((await now(d.move_preview(1, USD, "MARGIN", "WALLET", null))).max).toBe(50_000_000n);
        expect((await d.transfer(1, USD, 50_000_000n, "MARGIN", "WALLET")).state).toBe("APPLIED");
        expect(await row(d, USD)).toMatchObject({ spot: 280_000_000n, margin: 0n, wallet: 870_000_000n });
        expect(rowsOf(await now(d.history(null, null, null, 1, null)))[0]).toMatchObject({ what: "WITHDRAW", token: USD, amount: 50_000_000n });
    });
    it("between any other two pockets, or of nothing, is refused", async () => {
        const d = dummy({ open: ["margin"] }), before = await row(d, USD); // prettier-ignore
        for (const [from, to] of [["WALLET", "SPOT"], ["SPOT", "WALLET"], ["WALLET", "MARGIN"], ["SPOT", "SPOT"]] as const) expect((await d.transfer(1, USD, 1_000n, from, to)).state).toBe("REFUSED");
        expect(await d.transfer(1, USD, 0n, "SPOT", "MARGIN")).toMatchObject({ state: "REFUSED", refused: "zero amount" });
        expect(await row(d, USD)).toEqual(before);
    });
    it("a deposit into Margin is the wallet's payment into the market's account, in one action", async () => {
        const d = dummy({ open: ["margin"] });
        expect((await d.deposit(BTC, 1_000_000n, "MARGIN", 1, false)).state).toBe("APPLIED");
        expect(await row(d, BTC)).toMatchObject({ spot: 75_000_000n, wallet: 24_000_000n, margin: 1_000_000n });
        expect((await pos(d)).holding).toEqual({ base: 1_000_000n, quote: 80_000_000n });
        expect(await d.deposit(BTC, 24_000_001n, "MARGIN", 1, false)).toMatchObject({ state: "REFUSED", refused: "insufficient funds" });
    });
    it("what somebody pays in from outside is held, and not counted until the account is refreshed", async () => {
        const d = dummy({ open: ["margin"] });
        d.outside_deposit(1, USD, 5_000_000n);
        expect(await pos(d)).toMatchObject({ holding: { base: 0n, quote: 80_000_000n }, uncounted: { base: 0n, quote: 5_000_000n } });
        expect((await d.refresh_margin(1)).state).toBe("APPLIED");
        expect(await pos(d)).toMatchObject({ holding: { base: 0n, quote: 85_000_000n }, uncounted: { base: 0n, quote: 0n } });
    });
});

describe("an order on the Margin account", () => {
    it("trades now, inside its limit as the WORST price; what does not trade is returned and nothing waits", async () => {
        const d = dummy({ open: ["margin"] }), order = margin("BUY", "64010", 30_000_000n), spot = await row(d, USD); // prettier-ignore
        const q = await now(d.margin_quote(order, null));
        // a part trades, under the limit; the rest is returned
        expect(q.refused).toBeNull();
        expect(q.base).toBeGreaterThan(0n);
        expect(q.base + q.returned).toBe(30_000_000n);
        expect(compare(q.avg!, order.limit)).toBeLessThanOrEqual(0);
        expect((await d.place_limit(order)).state).toBe("APPLIED");
        // the Margin account paid and received; Spot did not; no order rests
        expect((await pos(d)).holding).toEqual({ base: q.base, quote: 80_000_000n - q.quote - q.fee });
        expect((await row(d, USD)).spot).toBe(spot.spot);
        expect((await now(d.orders(null))).length).toBe(4);
        expect(rowsOf(await now(d.history(null, null, null, 1, null)))[0]).toMatchObject({ what: "FILL", side: "BUY", base: q.base, quote: q.quote });
    });
    it("a limit far over the market buys at the market's prices, not at the limit; one on the wrong side of the market trades nothing", async () => {
        const d = dummy({ open: ["margin"] }), far = margin("BUY", "70000", 1_000_000n); // prettier-ignore
        const q = await now(d.margin_quote(far, null));
        expect([q.base, q.returned, q.refused]).toEqual([1_000_000n, 0n, null]);
        // (the market is at about 64,000: the average is the market's, well inside the worst price)
        expect(compare(q.avg!, price("64200", "BUY"))).toBeLessThan(0);
        expect(await now(d.margin_quote(margin("BUY", "63000", 1_000_000n), null))).toMatchObject({ base: 0n, returned: 1_000_000n, refused: "nothing done" });
        expect(await d.place_limit(margin("BUY", "63000", 1_000_000n))).toMatchObject({ state: "REFUSED", refused: "nothing done" });
        // a sell's worst price is the least it takes
        await d.deposit(BTC, 5_000_000n, "MARGIN", 1, false);
        expect(await now(d.margin_quote(margin("SELL", "65000", 1_000_000n), null))).toMatchObject({ base: 0n, refused: "nothing done" });
        const sell = await now(d.margin_quote(margin("SELL", "63000", 1_000_000n), null));
        expect(sell.refused).toBeNull();
        expect(compare(sell.avg!, price("63000", "SELL"))).toBeGreaterThan(0);
    });
    it("cannot wait, and cannot spend what the account does not hold: refused in the service's words, and nothing moves", async () => {
        const d = dummy({ open: ["margin"] }), before = await pos(d); // prettier-ignore
        expect(await d.place_limit(margin("BUY", "70000", 1_000_000n, { kind: "POST_ONLY" }))).toMatchObject({ state: "REFUSED", refused: "margin cannot rest" });
        expect(await d.place_limit(margin("BUY", "70000", 1_000_000n, { expires: d.now() + 3600 }))).toMatchObject({ state: "REFUSED", refused: "margin cannot rest" });
        // 8,000 USD are there: 0.2 BTC cost more
        expect(await now(d.margin_quote(margin("BUY", "70000", 20_000_000n), null))).toMatchObject({ borrow: 0n, refused: "borrowing not open" });
        expect(await d.place_limit(margin("BUY", "70000", 20_000_000n))).toMatchObject({ state: "REFUSED", refused: "borrowing not open" });
        expect(await d.take(1, "BUY", 20_000_000n, price("70000", "BUY"), 0n, "MARGIN")).toMatchObject({ state: "REFUSED", refused: "borrowing not open" });
        // all or nothing, at a worst price that cannot fill it whole
        expect(await d.take(1, "BUY", 30_000_000n, price("64010", "BUY"), 30_000_000n, "MARGIN")).toMatchObject({ state: "REFUSED", refused: "filled too little" });
        expect(await pos(d)).toEqual(before);
    });
    it("a market order on the Margin account is the same take: paid from Margin, to the unit", async () => {
        const d = dummy({ open: ["margin"] }), worst = price("64400", "BUY"); // prettier-ignore
        const q = await now(d.margin_quote(margin("BUY", "64400", 5_000_000n), 0n));
        expect((await d.take(1, "BUY", 5_000_000n, worst, 0n, "MARGIN")).state).toBe("APPLIED");
        expect((await pos(d)).holding).toEqual({ base: 5_000_000n, quote: 80_000_000n - q.quote - q.fee });
        expect((await row(d, BTC)).margin).toBe(5_000_000n);
    });
});

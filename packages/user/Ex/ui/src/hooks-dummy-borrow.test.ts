// STAGE 2c + 2d in the dummy hooks: borrowing against the pool on the Margin account (build2/actions-2.md 9m, 12, 15,
// M2 to M4, in outline). Every test goes through the contract (src/hooks.ts). BTC/USD: the pool holds 42 BTC and
// 2,688,000 USD (64,000 a BTC), its fee is 0.1%; the line's factor is 1.055 + 0.001 + 0.001 = 1.057.
import { afterEach, describe, expect, it } from "vitest";

import type { Balance, Live, OrderInput, Position, Ratio } from "./hooks";
import { type Dummy, type DummyOptions, makeDummy } from "./hooks-dummy";
import { first, rowsOf } from "./lib/history";
import { parsePrice } from "./lib/price";

let made: Dummy[] = [];
const ALL = ["margin", "exit_queue", "borrow"] as const;
const dummy = (options: DummyOptions = {}) => {
    const d = makeDummy({ frozen: true, open: [...ALL], ...options });
    made.push(d);
    return d;
};
afterEach(() => {
    for (const d of made) d.stop();
    made = [];
});
const now = <T,>(live: Live<T>) => first(live);
const row = async (d: Dummy, token: number) => (await now(d.balances([token])))[0] as Balance;
const pos = async (d: Dummy) => (await now(d.position(1))) as Position;
const debt = async (d: Dummy) => (await now(d.market_margin(1)))!.debt;
const BTC = 3, USD = 2; // prettier-ignore
const price = (text: string, side: "BUY" | "SELL") => parsePrice(text, 8, 4, side) as Ratio;
const margin = (side: "BUY" | "SELL", text: string, amount: bigint): OrderInput => ({ market: 1, mode: "MARGIN", side, amount, limit: price(text, side), kind: "STANDARD", expires: null, auto: true });
/** A price in USD a BTC from atoms of each. */
const usd = (r: Ratio) => (Number(r.quote) / Number(r.base)) * 1e4;

describe("stage 2c: borrowing on the Margin account", () => {
    it("closed: nothing can be owed and nothing of borrowing answers", async () => {
        const d = dummy({ open: ["margin", "exit_queue"] });
        expect(await now(d.margin_quote(margin("BUY", "64400", 20_000_000n), null))).toMatchObject({ borrow: 0n, refused: "borrowing not open" });
        expect(await d.pay_back(1, null, price("60000", "SELL"))).toMatchObject({ state: "REFUSED", refused: "nothing owed" });
        expect(await d.cover(1, 1)).toMatchObject({ state: "REFUSED", refused: "not open" });
        expect(await now(d.rate_history(1, USD, 3600, 10, null))).toEqual([]);
        expect((await debt(d)).map((x) => [x.borrowed, x.rate_ppm, x.climbing])).toEqual([[0n, 0, false], [0n, 0, false]]); // prettier-ignore
        expect(await now(d.positions)).toEqual([]);
    });
    it("a buy the account cannot pay BORROWS the shortfall, to the unit: it holds what it bought and owes the rest, and the figures say so", async () => {
        const d = dummy(), lent = (await debt(d))[1].borrowed; // prettier-ignore
        const q = await now(d.margin_quote(margin("BUY", "64400", 20_000_000n), null));
        // 0.2 BTC cost about 12,830 USD with the fee; 8,000 are there
        expect(q).toMatchObject({ base: 20_000_000n, borrow: q.quote + q.fee - 80_000_000n, repay: 0n, refused: null });
        expect(Number(q.borrow) / 1e4).toBeGreaterThan(4_800);
        expect(Number(q.borrow) / 1e4).toBeLessThan(4_900);
        expect((await d.place_limit(margin("BUY", "64400", 20_000_000n))).state).toBe("APPLIED");
        const p = await pos(d);
        expect(p).toMatchObject({ side: "LONG", holding: { base: 20_000_000n, quote: 0n }, borrowed: { base: 0n, quote: q.borrow }, limit_ppm: 800_000, at_risk: false });
        // borrowed over collateral: about 4,830 over 12,830; the preview said the same
        expect(p.ratio_ppm).toBeGreaterThan(370_000);
        expect(p.ratio_ppm).toBeLessThan(385_000);
        expect(q.ratio_after_ppm).toBe(p.ratio_ppm);
        // the line: 0.2 BTC are worth 1.057 times what is owed at about 25,600 USD a BTC
        expect(usd(p.line!)).toBeGreaterThan(25_300);
        expect(usd(p.line!)).toBeLessThan(25_900);
        expect(usd(q.line_after!)).toBeCloseTo(usd(p.line!), 6);
        expect([(await row(d, USD)).borrowed, (await row(d, USD)).margin, (await row(d, BTC)).margin]).toEqual([q.borrow, 0n, 20_000_000n]);
        // and the pool's own figure counts it with everybody else's
        expect((await debt(d))[1].borrowed).toBe(lent + q.borrow);
        expect(await now(d.positions)).toEqual([p]);
    });
    it("what the account receives pays back first: a sale's proceeds, and a transfer in, lower what is owed and are not held", async () => {
        const d = dummy();
        await d.place_limit(margin("BUY", "64400", 20_000_000n));
        const owed = (await pos(d)).borrowed.quote;
        const q = await now(d.margin_quote(margin("SELL", "63000", 5_000_000n), null));
        expect(q).toMatchObject({ borrow: 0n, repay: q.quote, refused: null });
        await d.place_limit(margin("SELL", "63000", 5_000_000n));
        expect(await pos(d)).toMatchObject({ holding: { base: 15_000_000n - q.fee, quote: 0n }, borrowed: { base: 0n, quote: owed - q.quote } });
        await d.transfer(1, USD, 10_000_000n, "SPOT", "MARGIN");
        expect(await pos(d)).toMatchObject({ holding: { quote: 0n }, borrowed: { quote: owed - q.quote - 10_000_000n } });
    });
    it("the creation test: an order that would owe more than four fifths of its collateral is refused, and nothing moves", async () => {
        const d = dummy(), before = await pos(d); // prettier-ignore
        const q = await now(d.margin_quote(margin("BUY", "70000", 70_000_000n), null));
        expect(q.refused).toBe("over the margin limit");
        expect(q.ratio_after_ppm).toBeGreaterThan(800_000);
        expect(await d.place_limit(margin("BUY", "70000", 70_000_000n))).toMatchObject({ state: "REFUSED", refused: "over the margin limit" });
        expect(await pos(d)).toEqual(before);
        const ok = await now(d.margin_quote(margin("BUY", "70000", 50_000_000n), null));
        expect(ok.refused).toBeNull();
        expect(ok.ratio_after_ppm).toBeLessThan(800_000);
    });
    it("too little to borrow, and more than the pool may lend, are refused in the service's words", async () => {
        const d = dummy();
        // 0.126 BTC cost about 8,080 USD: 80 USD short, under a ten-thousandth of the pool's 2,688,000
        expect(await now(d.margin_quote(margin("BUY", "64400", 12_600_000n), null))).toMatchObject({ refused: "debt too small" });
        // others borrow up to just under half the pool's USD: the next 4,800 are over the limit
        const lent = (await debt(d))[1];
        expect(lent.limit).toBe(13_440_000_000n);
        d.others_borrow(1, USD, lent.limit - lent.borrowed - 10_000_000n);
        expect(await now(d.margin_quote(margin("BUY", "64400", 20_000_000n), null))).toMatchObject({ refused: "over the debt limit" });
        expect(await d.place_limit(margin("BUY", "64400", 20_000_000n))).toMatchObject({ state: "REFUSED", refused: "over the debt limit" });
    });
    it("the sample position: long 0.5 BTC owing 20,833 USD at 64,000, every figure of the card", async () => {
        const p = await pos(dummy({ show: "position" }));
        expect(p).toMatchObject({ side: "LONG", holding: { base: 50_000_000n, quote: 0n }, borrowed: { base: 0n, quote: 208_330_000n }, collateral_value: 320_000_000n, borrowed_value: 208_330_000n });
        // 20,833 / 32,000; times 1.057 of the way to the line; the line at 20,833 * 1.057 / 0.5
        expect([p.ratio_ppm, p.limit_ppm, p.to_limit_ppm, p.at_risk]).toEqual([651_031, 800_000, 688_140, false]);
        expect(usd(p.line!)).toBeCloseTo(44_040.962, 2);
        const [btc, usdDebt] = await debt(dummy({ show: "position" }));
        expect(p.rate_ppm).toBe(usdDebt.rate_ppm);
        expect(p.rate_ppm).toBeGreaterThan(0);
        expect(btc.rate_ppm).not.toBe(usdDebt.rate_ppm);
        const risk = await pos(dummy({ show: "risk" }));
        expect([risk.ratio_ppm, risk.to_limit_ppm, risk.at_risk]).toEqual([912_500, 964_512, true]);
    });
    it("Margin to Spot with something owed: Max is what keeps the account inside its line, to the unit; one unit more is over the margin limit; the preview says the ratio after", async () => {
        const d = dummy({ show: "position" });
        // 20,833 USD * 1.057 / 64,000 = 0.34407002 BTC must stay (rounded up)
        const free = 50_000_000n - 34_407_002n;
        expect((await pos(d)).free).toEqual({ base: free, quote: 0n });
        expect(await now(d.move_preview(1, BTC, "MARGIN", "SPOT", null))).toMatchObject({ max: free, refused: null });
        expect(await now(d.move_preview(1, BTC, "MARGIN", "SPOT", free + 1n))).toMatchObject({ max: free, refused: "over the margin limit" });
        expect(await d.transfer(1, BTC, free + 1n, "MARGIN", "SPOT")).toMatchObject({ state: "REFUSED", refused: "over the margin limit" });
        expect(await d.transfer(1, BTC, free + 1n, "MARGIN", "WALLET")).toMatchObject({ state: "REFUSED", refused: "over the margin limit" });
        const pv = await now(d.move_preview(1, BTC, "MARGIN", "SPOT", free));
        // at the line borrowed is 1 / 1.057 of the collateral, and the line is the price
        expect(pv.refused).toBeNull();
        expect(pv.ratio_after_ppm).toBeGreaterThan(946_000);
        expect(pv.ratio_after_ppm).toBeLessThanOrEqual(946_074);
        expect(usd(pv.line_after!)).toBeCloseTo(64_000, 0);
        expect((await d.transfer(1, BTC, free, "MARGIN", "SPOT")).state).toBe("APPLIED");
        expect(await pos(d)).toMatchObject({ holding: { base: 34_407_002n }, free: { base: 0n }, at_risk: true });
        // a transfer in says the ratio it leaves too
        expect((await now(d.move_preview(1, BTC, "SPOT", "MARGIN", 10_000_000n))).ratio_after_ppm).toBeLessThan(740_000);
    });
    it("Pay back sells collateral for what is owed, inside the worst price: all of it leaves nothing owed; a part lowers it by what the sale raised; with nothing owed it is refused", async () => {
        const d = dummy({ show: "position" }), worst = price("60000", "SELL"); // prettier-ignore
        expect(await now(d.pay_back_quote(1, null, price("70000", "SELL")))).toMatchObject({ repay: 0n, refused: "nothing done" });
        const part = await now(d.pay_back_quote(1, 100_000_000n, worst));
        // 10,000 USD: about 0.1565 BTC sold, the fee in BTC on top
        expect(part).toMatchObject({ repay: part.quote, refused: null });
        expect(part.quote).toBeGreaterThanOrEqual(100_000_000n);
        expect(part.quote).toBeLessThan(100_070_000n);
        expect(Number(part.base) / 1e8).toBeGreaterThan(0.156);
        expect(Number(part.base) / 1e8).toBeLessThan(0.158);
        expect((await d.pay_back(1, 100_000_000n, worst)).state).toBe("APPLIED");
        const p = await pos(d);
        expect(p).toMatchObject({ holding: { base: 50_000_000n - part.base - part.fee, quote: 0n }, borrowed: { base: 0n, quote: 208_330_000n - part.quote } });
        expect(part.ratio_after_ppm).toBe(p.ratio_ppm);
        expect(p.ratio_ppm).toBeLessThan(651_031);
        // all of it; and more than is owed is all of it
        const all = await now(d.pay_back_quote(1, null, worst));
        expect(await now(d.pay_back_quote(1, 999_999_999_999n, worst))).toEqual(all);
        expect(all.repay).toBe(p.borrowed.quote);
        expect([all.ratio_after_ppm, all.line_after]).toEqual([null, null]);
        expect((await d.pay_back(1, null, worst)).state).toBe("APPLIED");
        expect(await pos(d)).toMatchObject({ side: "NONE", borrowed: { base: 0n, quote: 0n }, holding: { base: p.holding.base - all.base - all.fee, quote: all.quote - all.repay }, ratio_ppm: null, line: null });
        expect(await d.pay_back(1, null, worst)).toMatchObject({ state: "REFUSED", refused: "nothing owed" });
        const lines = rowsOf(await now(d.history(1, ["REPAY"], null, 10, null))).map((e) => [e.what, e.amount, e.base]);
        expect(lines).toEqual([["REPAY", all.repay, all.base], ["REPAY", part.quote, part.base]]); // prettier-ignore
    });
    it("interest: what is owed grows at the rate, at a clock step and not between", async () => {
        const d = dummy({ show: "position" }), p = await pos(d); // prettier-ignore
        d.advance(3_600);
        expect((await pos(d)).borrowed.quote).toBe(208_330_000n);
        d.elapse(82_800);
        // a day at the rate, of a year
        const grew = Number((await pos(d)).borrowed.quote - 208_330_000n), due = (208_330_000 * p.rate_ppm!) / 1e6 / 365; // prettier-ignore
        expect(grew).toBeGreaterThan(due * 0.98);
        expect(grew).toBeLessThan(due * 1.02 + 200);
    });
    it("a position past its line is covered at the next clock step: nothing is owed after, collateral paid for it with the penalty, one line of the history", async () => {
        const d = dummy({ show: "position" }), free = (await pos(d)).free.base; // prettier-ignore
        await d.transfer(1, BTC, free, "MARGIN", "SPOT");
        const held = (await pos(d)).holding.base;
        // the price falls a little (the person's own sale from Spot): the account is outside its line
        expect((await d.take(1, "SELL", 10_000_000n, price("60000", "SELL"), 0n)).state).toBe("APPLIED");
        const p = await pos(d), paid = held - p.holding.base, pool = (await now(d.market(1)))!.pool; // prettier-ignore
        expect(p).toMatchObject({ side: "NONE", borrowed: { base: 0n, quote: 0n } });
        // 20,833 USD at the pool's price after that sale (a little under 64,000), rounded up; the fee and the penalty, 0.2%, on top, rounded up
        const plain = (208_330_000n * pool.base + pool.quote - 1n) / pool.quote;
        expect(paid).toBe((plain * 1_002_000n + 999_999n) / 1_000_000n);
        expect(Number(paid) / 1e8).toBeGreaterThan(0.326);
        expect(Number(paid) / 1e8).toBeLessThan(0.328);
        const line = rowsOf(await now(d.history(1, ["COVER"], null, 10, null)))[0];
        expect(line).toMatchObject({ what: "COVER", side: "SELL", token: USD, amount: 208_330_000n, base: paid, quote: 208_330_000n, avg: { quote: 208_330_000n, base: paid } });
    });
    it("the pool's borrowing: what is borrowed against the pool, the rate, and whether it climbs; the rate's history is there", async () => {
        const d = dummy(), [, q] = await debt(d); // prettier-ignore
        expect(q.pool).toBe(26_880_000_000n);
        expect(q.utilisation_ppm).toBe(Number((q.borrowed * 1_000_000n) / q.pool));
        expect(q.utilisation_ppm).toBeGreaterThan(60_000);
        expect(q.utilisation_ppm).toBeLessThan(160_000);
        expect(q.rate_ppm).toBeGreaterThanOrEqual(5_000);
        expect(q.rate_ppm).toBeLessThanOrEqual(5_000_000);
        expect(q.climbing).toBe(q.utilisation_ppm > q.target_ppm);
        d.others_borrow(1, USD, 5_000_000_000n);
        expect((await debt(d))[1]).toMatchObject({ borrowed: q.borrowed + 5_000_000_000n, climbing: true });
        const history = await now(d.rate_history(1, USD, 3600, 10, null));
        expect(history.length).toBe(10);
        expect(history[0].rate_ppm).toBe(q.rate_ppm);
    });
});

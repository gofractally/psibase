// STAGE 2e in the dummy hooks: lend orders, the earning threshold, free or by notice, a lend order moved, lenders'
// interest (build2/actions-2.md 6L, 7L, 16, 17, L2; STAGES-2.md D3, D10, D23, D24; in outline). Every test goes through
// the contract (src/hooks.ts). BTC/USD: the pool holds 42 BTC and 2,688,000 USD; the sample person has two lend orders
// there, both buys: 9101 at 63,828.125 (3,191.4063 USD) and 9102 at 62,812.5 (4,899.375 USD).
import { afterEach, describe, expect, it } from "vitest";

import type { LendOrder, Live, OrderInput, PlanInput, Ratio } from "./hooks";
import { type Dummy, type DummyOptions, makeDummy } from "./hooks-dummy";
import { first, rowsOf } from "./lib/history";
import { compare, gridRatio, parsePrice, samePrice } from "./lib/price";

let made: Dummy[] = [];
const ALL = ["margin", "exit_queue", "borrow", "lend"] as const;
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
const USD = 2, BTC = 3, ETH = 4; // prettier-ignore
const price = (text: string, side: "BUY" | "SELL") => parsePrice(text, 8, 4, side) as Ratio;
const lend = (market: number, side: "BUY" | "SELL", text: string, amount: bigint): OrderInput => ({ market, mode: "SPOT", side, amount, limit: price(text, side), kind: "LEND", expires: null, auto: true });
const lending = async (d: Dummy, market: number | null = 1) => await now(d.lending(market));
const one = async (d: Dummy, id: bigint) => (await lending(d, null)).find((o) => o.id === id) as LendOrder;
const debt = async (d: Dummy, market = 1) => (await now(d.market_margin(market)))!.debt;
const spot = async (d: Dummy, token: number) => (await now(d.balances([token])))[0].spot;
/** Two prices are the same fraction. */
const same = (a: Ratio | null, b: Ratio) => !!a && compare(a, b) === 0;
const LEAVE: PlanInput = { kind: "LEAVE", limit: null, amount: null, auto: true };

describe("stage 2e: lending", () => {
    it("closed: a Lend order is stage 1's refusal, the sample's orders are ordinary ones, and nothing of lending answers", async () => {
        const d = dummy({ open: ["margin", "exit_queue", "borrow"] });
        expect(await d.place_limit(lend(1, "BUY", "63000", 5_000_000n))).toMatchObject({ state: "REFUSED", refused: "bad kind" });
        expect((await now(d.orders(null))).map((o) => o.kind)).toEqual(["STANDARD", "STANDARD", "STANDARD", "STANDARD"]);
        expect(await lending(d, null)).toEqual([]);
        expect(await now(d.depth(1, 100_000))).toEqual({ bids: [], asks: [], threshold_bid: null, threshold_ask: null, mine: [] });
        expect(await now(d.lend_preview(1, "BUY", price("63000", "BUY"), 5_000_000n, null))).toMatchObject({ earning: false, refused: "lending not open" });
        expect(await d.give_notice(9101n, LEAVE)).toMatchObject({ state: "REFUSED", refused: "not lendable" });
        expect((await debt(d)).map((x) => [x.earning_threshold, x.earning_to])).toEqual([[null, null], [null, null]]); // prettier-ignore
        // lending closed again while the person has lend orders: they are ordinary orders, and one is cancelled at once
        const e = dummy();
        e.set_open(1, ["margin", "exit_queue", "borrow"]);
        expect(await lending(e, null)).toEqual([]);
        expect((await e.cancel(9101n)).state).toBe("APPLIED");
        // (and the account is no lender: it may borrow)
        const q = await now(d.margin_quote({ market: 1, mode: "MARGIN", side: "BUY", amount: 20_000_000n, limit: price("64400", "BUY"), kind: "STANDARD", expires: null, auto: true }, null));
        expect(q.refused).toBeNull();
    });
    it("the earning threshold is the price at which the lendable orders and the pool's curve, from the market outward, equal what is borrowed: to the fraction, in a market with one lend order, then two", async () => {
        const d = dummy();
        // a new ETH/USD market at 3,000 with an empty book: 2 ETH and 6,000 USD
        expect((await d.create_market(ETH, USD, 200_000_000n, 60_000_000n, 3000)).state).toBe("APPLIED");
        d.set_open(5, [...ALL]);
        const X = 200_000_000n, Y = 60_000_000n; // prettier-ignore
        /** Where the pool alone has given `r` of its USD along its curve. */
        const alone = (r: bigint): Ratio => ({ quote: (Y - r) * (Y - r), base: X * Y });
        // (others owe the new pool something already; here they borrow up to a fifth of its USD)
        const seeded = (await debt(d, 5))[1].borrowed, B = Y / 5n; // prettier-ignore
        expect(seeded).toBeLessThan(B);
        d.others_borrow(5, USD, B - seeded);
        expect((await debt(d, 5))[1].borrowed).toBe(B);
        // no lend order: the pool is the lender of last resort, and the threshold is where it alone has lent that much
        expect(same((await debt(d, 5))[1].earning_threshold, alone(B))).toBe(true);
        expect((await debt(d, 5))[1].earning_to).toBeNull();
        // a lend order of about 300 USD at 2,940: it stands for part of what is borrowed, the pool for the rest
        expect((await d.place_limit(lend(5, "BUY", "2940", 10_204_000n))).state).toBe("APPLIED");
        const a = (await lending(d, 5))[0], L = a.remaining; // prettier-ignore
        expect(L).toBeGreaterThan(2_900_000n);
        expect(L).toBeLessThan(B);
        expect(same((await debt(d, 5))[1].earning_threshold, alone(B - L))).toBe(true);
        expect(a).toMatchObject({ kind: "LEND", lendable: true, earning: true, free: false });
        expect((await debt(d, 5))[1].earning_to).toEqual(a.price);
        // a second, beyond the threshold (the pool reaches the rest, 15% of its USD, at about 2,167): it does not earn, and the threshold stays
        expect((await d.place_limit(lend(5, "BUY", "2000", 5_000_000n))).state).toBe("APPLIED");
        const b = (await lending(d, 5)).find((o) => o.id !== a.id)!, L2 = b.remaining; // prettier-ignore
        expect(b).toMatchObject({ earning: false, free: true });
        expect(same((await debt(d, 5))[1].earning_threshold, alone(B - L))).toBe(true);
        expect((await debt(d, 5))[1].earning_to).toEqual(a.price);
        // others borrow up to 24% of the pool's USD: the pool alone would pass the second order's price, with that order it does not: the threshold is that order's price
        d.others_borrow(5, USD, (Y * 24n) / 100n - B);
        expect(same((await debt(d, 5))[1].earning_threshold, gridRatio(b.price))).toBe(true);
        expect((await lending(d, 5)).map((o) => [o.earning, o.free])).toEqual([[true, false], [true, false]]); // prettier-ignore
        expect((await debt(d, 5))[1].earning_to).toEqual(b.price);
        expect(L2).toBeGreaterThan(0n);
        // the sellers' side lends BTC: its threshold is its own
        expect((await debt(d, 5))[0].earning_threshold).not.toBeNull();
        expect(compare((await debt(d, 5))[0].earning_threshold!, { quote: Y, base: X })).toBeGreaterThan(0);
    });
    it("the sample: the order near the market earns and is not free, the far one does not earn and is free; when more is borrowed the threshold moves out and the far one earns", async () => {
        const d = dummy();
        expect((await lending(d)).map((o) => [o.id, o.side, o.remaining, o.earning, o.free, o.notice_ends, o.plan_auto])).toEqual([
            [9101n, "BUY", 31_914_063n, true, false, null, "NONE"],
            [9102n, "BUY", 48_993_750n, false, true, null, "NONE"],
        ]);
        const t0 = (await debt(d))[1].earning_threshold!;
        // (63,203.125: between the two)
        expect((Number(t0.quote) / Number(t0.base)) * 1e4).toBeCloseTo(63_203.125, 3);
        d.others_borrow(1, USD, 3_000_000_000n);
        const t1 = (await debt(d))[1].earning_threshold!;
        expect(compare(t1, t0)).toBeLessThan(0);
        expect((await lending(d)).map((o) => o.earning)).toEqual([true, true]);
        // the depth chart's picture has the same thresholds, and the person's lend orders inside its span
        const near = await now(d.depth(1, 5_000)), wide = await now(d.depth(1, 100_000)); // prettier-ignore
        expect([same(wide.threshold_bid, t1), same(wide.threshold_ask, (await debt(d))[0].earning_threshold!)]).toEqual([true, true]);
        expect([near.mine.length, wide.mine.length]).toEqual([1, 2]);
        expect(wide.mine).toEqual((await lending(d)).map((o) => o.price));
        for (const side of [wide.bids, wide.asks]) {
            expect(side.length).toBeGreaterThan(10);
            expect(side.length).toBeLessThanOrEqual(200);
            // from the market outward nothing falls, and what is lendable is a part of the orders
            for (let i = 1; i < side.length; i++) expect([side[i].pool >= side[i - 1].pool, side[i].orders >= side[i - 1].orders, side[i].lendable >= side[i - 1].lendable, side[i].lendable <= side[i].orders]).toEqual([true, true, true, true]);
            expect(side[side.length - 1].lendable).toBeGreaterThan(0n);
            expect(side[side.length - 1].lendable).toBeLessThan(side[side.length - 1].orders);
        }
    });
    it("rule 6L: a Lend order only waits, all of it lendable; too little, crossing, and a borrower's, are refused in the service's words; a lender does not borrow", async () => {
        const d = dummy(), usd = await spot(d, USD); // prettier-ignore
        // under a thousandth of the pool's 2,688,000 USD
        expect(await now(d.quote(lend(1, "BUY", "63000", 4_000_000n), null))).toMatchObject({ refused: "lend too small" });
        expect(await now(d.quote(lend(1, "BUY", "64500", 5_000_000n), null))).toMatchObject({ refused: "would cross" });
        expect(await now(d.lend_preview(1, "BUY", price("64500", "BUY"), 5_000_000n, null))).toMatchObject({ refused: "would cross" });
        expect(await now(d.lend_preview(1, "BUY", price("63000", "BUY"), 4_000_000n, null))).toMatchObject({ refused: "lend too small" });
        const q = await now(d.quote(lend(1, "BUY", "63900", 5_000_000n), null));
        expect(q).toMatchObject({ base: 0n, rests: 5_000_000n, refused: null });
        expect(await now(d.lend_preview(1, "BUY", price("63900", "BUY"), 5_000_000n, null))).toMatchObject({ earning: true, free: true, notice_ends: null, refused: null });
        expect(await now(d.lend_preview(1, "BUY", price("62000", "BUY"), 5_000_000n, null))).toMatchObject({ earning: false, refused: null });
        expect((await d.place_limit(lend(1, "BUY", "63900", 5_000_000n))).state).toBe("APPLIED");
        const placed = (await lending(d)).find((o) => o.id !== 9101n && o.id !== 9102n)!;
        expect(placed).toMatchObject({ kind: "LEND", side: "BUY", lendable: true, earning: true, free: false });
        expect(await spot(d, USD)).toBe(usd - placed.remaining);
        // a lender does not borrow in that market
        const buy: OrderInput = { market: 1, mode: "MARGIN", side: "BUY", amount: 20_000_000n, limit: price("64400", "BUY"), kind: "STANDARD", expires: null, auto: true };
        expect(await now(d.margin_quote(buy, null))).toMatchObject({ refused: "lender cannot borrow" });
        expect(await d.place_limit(buy)).toMatchObject({ state: "REFUSED", refused: "lender cannot borrow" });
        // and a borrower does not lend (the sample position owes USD there; its orders are ordinary ones)
        const b = dummy({ show: "position" });
        expect(await lending(b)).toEqual([]);
        expect(await now(b.quote(lend(1, "BUY", "63900", 5_000_000n), null))).toMatchObject({ refused: "borrower cannot lend" });
        expect(await now(b.lend_preview(1, "BUY", price("63900", "BUY"), 5_000_000n, null))).toMatchObject({ refused: "borrower cannot lend" });
    });
    it("free or by notice: an order that earns cannot be cancelled, it gives notice; at the notice's end a plan to leave sends the cancel and the funds are the person's again; a free order needs none", async () => {
        const d = dummy(), usd = await spot(d, USD); // prettier-ignore
        expect(await d.cancel(9101n)).toMatchObject({ state: "REFUSED", refused: "notice needed" });
        expect(await d.give_notice(9102n, LEAVE)).toMatchObject({ state: "REFUSED", refused: "not needed" });
        expect(await d.give_notice(9107n, LEAVE)).toMatchObject({ state: "REFUSED", refused: "not lendable" });
        expect((await d.give_notice(9101n, LEAVE)).state).toBe("APPLIED");
        const ends = d.now() + 86_400;
        expect(await one(d, 9101n)).toMatchObject({ notice_ends: ends, plan: "LEAVE", plan_auto: "ARMED", earning: true, free: false });
        expect(await d.give_notice(9101n, LEAVE)).toMatchObject({ state: "REFUSED", refused: "notice given" });
        // a second before its end nothing is sent
        d.advance(86_399);
        expect(await d.tick()).toBe(false);
        expect(await d.cancel(9101n)).toMatchObject({ state: "REFUSED", refused: "notice needed" });
        d.advance(1);
        expect(await d.tick()).toBe(true);
        expect((await lending(d)).map((o) => o.id)).toEqual([9102n]);
        expect(await spot(d, USD)).toBe(usd + 31_914_063n);
        expect(rowsOf(await now(d.history(1, ["CANCEL"], null, 5, null)))[0]).toMatchObject({ what: "CANCEL", order: 9101n, amount: 31_914_063n });
        // a time set on an order that is lent: at that time it is not cancelled, the person is asked
        const f = dummy();
        expect((await f.set_expiry(9101n, f.now() + 10, true)).state).toBe("APPLIED");
        f.advance(11);
        await f.tick();
        expect((await now(f.orders(1))).find((o) => o.id === 9101n)).toMatchObject({ open: true, auto: "DUE" });
        // the free one is cancelled at once; and Cancel all leaves an order that is lent where it is
        const e = dummy();
        expect((await e.cancel(9102n)).state).toBe("APPLIED");
        expect((await e.cancel_all(1)).state).toBe("APPLIED");
        expect((await now(e.orders(1))).map((o) => o.id)).toEqual([9101n]);
    });
    it("a notice whose plan the person did not permit: at its end nothing is sent, the order is due and free, and the person's cancel takes it back; the plan can be changed while it runs", async () => {
        // a plan to leave, not permitted: the order stays, due, and the person's own cancel takes it back
        const e = dummy(), usd = await spot(e, USD); // prettier-ignore
        await e.give_notice(9101n, { ...LEAVE, auto: false });
        e.advance(86_400);
        expect(await e.tick()).toBe(true);
        expect(await one(e, 9101n)).toMatchObject({ open: true, plan: "LEAVE", plan_auto: "DUE", free: true });
        expect(await spot(e, USD)).toBe(usd);
        expect((await e.cancel(9101n)).state).toBe("APPLIED");
        expect(await spot(e, USD)).toBe(usd + 31_914_063n);
        const d = dummy();
        await d.give_notice(9101n, { ...LEAVE, auto: false });
        expect(await one(d, 9101n)).toMatchObject({ plan: "LEAVE", plan_auto: "ASK" });
        // (a plan to move is never sent without a press, whatever was permitted)
        expect((await d.set_notice_plan(9101n, { kind: "MOVE", limit: price("63000", "BUY"), amount: 5_000_000n, auto: true })).state).toBe("APPLIED");
        expect(await one(d, 9101n)).toMatchObject({ plan: "MOVE", plan_limit: price("63000", "BUY"), plan_amount: 5_000_000n, plan_auto: "ASK" });
        expect(await d.set_notice_plan(9102n, LEAVE)).toMatchObject({ state: "REFUSED", refused: "no notice" });
        d.advance(86_400);
        expect(await d.tick()).toBe(true);
        expect(await one(d, 9101n)).toMatchObject({ plan_auto: "DUE", earning: false, free: true });
        // (asked once: the next wake-up finds nothing new)
        expect(await d.tick()).toBe(false);
        expect((await d.move_lending_order(9101n, price("63000", "BUY"), 5_000_000n)).state).toBe("APPLIED");
        const moved = (await lending(d)).find((o) => o.id !== 9102n)!;
        // (0.05 BTC at 62,968.75, the grid price under 63,000)
        expect(moved).toMatchObject({ remaining: 31_484_375n, notice_ends: null, plan: null, plan_auto: "NONE" });
    });
    it("rule 17: toward the market a lend order moves at once, even while it earns; away from it or smaller it needs notice; the preview says which and when", async () => {
        const d = dummy(), usd = await spot(d, USD); // prettier-ignore
        /** What the buyers' side of the book has at a price. */
        const level = async (p: LendOrder["price"]) => (await now(d.book(1))).find((l) => l.side === "BUY" && samePrice(l.price, p))?.remaining ?? 0n;
        const from = (await one(d, 9101n)).price, there = await level(from); // prettier-ignore
        const to = (await now(d.parse_price(1, "BUY", "63910")))!.rests_at, was = await level(to); // prettier-ignore
        // 9101 rests at 63,828.125 with 3,191.4063 USD: 0.05 BTC there
        const away = await now(d.lend_preview(1, "BUY", price("63500", "BUY"), 5_000_000n, 9101n));
        expect(away).toMatchObject({ earning: true, free: false, notice_ends: d.now() + 86_400, refused: null });
        expect(await d.move_lending_order(9101n, price("63500", "BUY"), 5_000_000n)).toMatchObject({ state: "REFUSED", refused: "notice needed" });
        // the same price, smaller
        expect(await now(d.lend_preview(1, "BUY", price("63828.125", "BUY"), 4_500_000n, 9101n))).toMatchObject({ free: false });
        // toward the market, not smaller: free
        const toward = await now(d.lend_preview(1, "BUY", price("63910", "BUY"), 6_000_000n, 9101n));
        expect(toward).toMatchObject({ earning: true, free: true, notice_ends: null, refused: null });
        expect((await d.move_lending_order(9101n, price("63910", "BUY"), 6_000_000n)).state).toBe("APPLIED");
        const rows = await lending(d), moved = rows.find((o) => o.id !== 9102n)!; // prettier-ignore
        expect(rows.length).toBe(2);
        expect(moved.id).not.toBe(9101n);
        expect(moved).toMatchObject({ kind: "LEND", side: "BUY", earning: true, free: false, notice_ends: null });
        expect((Number(gridRatio(moved.price).quote) / Number(gridRatio(moved.price).base)) * 1e4).toBeCloseTo(63_828.125 + 78.125, 3);
        // what the bigger order offers beyond the old one came from Spot, to the unit
        expect(await spot(d, USD)).toBe(usd + 31_914_063n - moved.remaining);
        expect(rowsOf(await now(d.history(1, ["PLACE"], null, 5, null)))[0]).toMatchObject({ what: "PLACE", order: moved.id, amount: moved.remaining, price: moved.price });
        // and the book has it at its new price, and no more at the old one
        expect([moved.price, await level(from), await level(to)]).toEqual([to, there - 31_914_063n, was + moved.remaining]);
        // the free one moves anywhere; a move that would trade is refused; an order that is not there, or not a lend order
        expect(await now(d.lend_preview(1, "BUY", price("62000", "BUY"), 7_000_000n, 9102n))).toMatchObject({ earning: false, free: true, refused: null });
        expect(await now(d.lend_preview(1, "BUY", price("64500", "BUY"), 7_000_000n, 9102n))).toMatchObject({ refused: "would cross" });
        expect(await d.move_lending_order(9102n, price("64500", "BUY"), 7_000_000n)).toMatchObject({ state: "REFUSED", refused: "would cross" });
        expect(await d.move_lending_order(1n, price("62000", "BUY"), 7_000_000n)).toMatchObject({ state: "REFUSED", refused: "no order" });
        expect(await d.move_lending_order(9107n, price("65000", "SELL"), 7_000_000n)).toMatchObject({ state: "REFUSED", refused: "not lendable" });
    });
    it("interest: an order that earns is paid its part of what borrowers are charged, at clock steps; one that does not earn is paid nothing; Collect pays it to Spot in the token the order offers", async () => {
        const d = dummy(), rate = (await debt(d))[1].rate_ppm, usd = await spot(d, USD); // prettier-ignore
        d.elapse(86_400);
        const [a, b] = await lending(d);
        // three quarters of a day's interest on its 3,191.4063 USD (the pool keeps a quarter)
        const due = (31_914_063 * rate * 0.75) / 1e6 / 365;
        expect(due).toBeGreaterThan(100);
        expect(Number(a.interest)).toBeGreaterThan(due * 0.99);
        expect(Number(a.interest)).toBeLessThan(due * 1.01);
        expect([b.interest, a.interest_paid]).toEqual([0n, 0n]);
        expect((await now(d.balances([USD, BTC]))).map((x) => x.interest)).toEqual([a.interest, 0n]);
        expect((await d.claim(9101n)).state).toBe("APPLIED");
        expect(await one(d, 9101n)).toMatchObject({ interest: 0n, interest_paid: a.interest });
        expect(await spot(d, USD)).toBe(usd + a.interest);
        expect(rowsOf(await now(d.history(1, ["INTEREST"], null, 5, null)))[0]).toMatchObject({ what: "INTEREST", order: 9101n, token: USD, amount: a.interest, incoming: true });
        expect(await d.claim(9101n)).toMatchObject({ state: "REFUSED", refused: "nothing done" });
    });
});

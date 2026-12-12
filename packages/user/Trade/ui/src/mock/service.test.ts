import { describe, expect, it } from "vitest";

import { MockService, type ServiceEvent } from "./service";

const setup = () => {
    const s = new MockService();
    const events: ServiceEvent[] = [];
    s.onBlock((_, list) => events.push(...list));
    for (const who of ["alice", "bob", "carol"]) {
        s.fund(who, 1, 10n ** 13n);
        s.fund(who, 2, 10n ** 15n);
        s.deposit(who, 1, 10n ** 13n);
        s.deposit(who, 2, 10n ** 15n);
    }
    return { s, events };
};

describe("the mock service gives the text's pinned numbers", () => {
    it("a pool leg bounded by (801, -3)", () => {
        const { s } = setup();
        s.create("alice", 1, 2, 1_000_000_000n, 100_000_000_000n);
        // An ask at 100.125 bounds the pool leg; the buy is larger than the leg.
        s.place("bob", 1, 1, 801, -3, 300_000n);
        const before = s.balance("carol", 2);
        const got = s.take("carol", 1, 0, 624_414n, null, false);
        expect(got.base).toBe(624_414n);
        expect(got.quote).toBe(62_480_414n);
        expect(got.fee).toBe(62_481n);
        const m = s.public.market(1)!;
        expect([m.poolBase, m.poolQuote, m.feeQuote, m.feeBase]).toEqual(["999375586", "100062480414", "62481", "0"]);
        expect(before - s.balance("carol", 2)).toBe(62_480_414n + 62_481n);
        // One atom more does not come from the pool: it comes from the level.
        const more = s.take("carol", 1, 0, 200_000n, null, false);
        expect(more.quote).toBe(20_025_000n);
        expect(more.fee).toBe(20_025n);
        const level = s.public.levels(1, 1, 10).edges[0].node;
        expect(level.remaining).toBe("100000");
        expect(level.acc).toBe("1231320166920112570368");
        // An order of 50,000 joining afterwards gets 150,000 shares (A1: it can join straight after the fill).
        const id = s.place("alice", 1, 1, 801, -3, 50_000n);
        const mine = s.me("alice", "alice").orders(1, 10).edges.find((e) => e.node.id === id)!.node;
        expect(mine.shares).toBe("150000");
        const first = s.me("bob", "bob").orders(1, 10).edges[0].node;
        expect(first.claimable).toBe("20025000");
        expect(first.remaining).toBe("100000");
    });

    it("a sell into a bid level at (799, -3)", () => {
        const { s } = setup();
        s.create("alice", 1, 2, 1_000_000_000n, 100_000_000_000n);
        // Move the pool down to the price first; then a bid rests there, and 5,000 go to the level.
        const first = s.take("carol", 1, 1, 10n ** 9n, { m: 799, x: -3 }, false);
        expect(first.base > 0n).toBe(true);
        s.place("bob", 1, 0, 799, -3, 1_000_000n);
        const quoteBefore = s.balance("carol", 2);
        const got = s.take("carol", 1, 1, 5_000n, { m: 799, x: -3 }, false);
        expect(s.balance("carol", 2) - quoteBefore).toBe(499_375n);
        expect(got.quote).toBe(499_375n);
    });

    it("refusals in the text's words, and nothing changes", () => {
        const { s, events } = setup();
        s.create("alice", 1, 2, 1_000_000_000n, 100_000_000_000n);
        const count = events.length;
        expect(() => s.place("bob", 1, 0, 801, -3, 1_000_000n)).toThrow("would cross");
        expect(() => s.place("bob", 1, 0, 100, 0, 1_000_000n)).toThrow("bad price");
        expect(() => s.place("bob", 1, 0, 799, -3, 5n)).toThrow("order too small");
        expect(() => s.place("bob", 9, 0, 799, -3, 5n)).toThrow("no market");
        expect(() => s.cancel("bob", 77)).toThrow("no order");
        expect(() => s.take("bob", 1, 0, 0n, null, false)).toThrow("zero amount");
        expect(() => s.leave("bob", 1, 5n)).toThrow("insufficient shares");
        const id = s.place("bob", 1, 0, 799, -3, 1_000_000n);
        expect(() => s.cancel("carol", id)).toThrow("no order"); // (Amendment 15, P5: `not owner` is withdrawn)
        // (Amendment 15, P5: a claim succeeds whether or not anything was paid; a build from before refuses it.)
        s.collects = false;
        expect(() => s.claim("bob", id)).toThrow("nothing done");
        s.collects = true;
        expect(() => s.me("bob", "alice")).toThrow();
        expect(events.length).toBe(count + 4);
    });

    it("join, leave, cancel and claim move what the text says", () => {
        const { s } = setup();
        s.create("alice", 1, 2, 1_000_000_000n, 100_000_000_000n);
        s.join("bob", 1, 500_000_000n);
        expect(s.public.market(1)!.shares).toBe("1500000000");
        s.leave("bob", 1, 500_000_000n);
        expect(s.balance("bob", 1)).toBe(10n ** 13n);
        const id = s.place("bob", 1, 1, 801, -3, 300_000n);
        s.take("carol", 1, 0, 624_414n + 200_000n, null, false);
        s.claim("bob", id);
        expect(s.me("bob", "bob").orders(1, 10).edges[0].node.claimable).toBe("0");
        s.cancel("bob", id);
        expect(s.me("bob", "bob").orders(1, 10).edges.length).toBe(0);
        expect(s.balance("bob", 1)).toBe(10n ** 13n - 200_000n);
        expect(s.balance("bob", 2)).toBe(10n ** 15n + 20_025_000n);
    });
});

describe("the mock's candles (Amendment 11, C1)", () => {
    const traded = () => {
        const { s } = setup();
        let now = 1_000_000_030;
        s.clock = () => now;
        s.create("alice", 1, 2, 1_000_000_000n, 100_000_000_000n);
        s.take("carol", 1, 0, 100_000n, null, false);
        now += 20; // the same minute
        s.take("carol", 1, 0, 200_000n, null, false);
        now += 30; // exactly on the next minute's boundary: the new candle
        s.take("carol", 1, 1, 50_000n, null, false);
        now += 7200; // two hours with no trade: no candle
        s.take("carol", 1, 0, 10_000n, null, false);
        return { s };
    };
    it("one candle for each interval that had a trade, newest first, the pairs of the trades that set them", () => {
        const { s } = traded();
        const rows = s.candles(1, 60, 100).edges.map((e) => e.node);
        expect(rows.map((c) => [c.start, c.trades])).toEqual([[1_000_007_280, 1], [1_000_000_080, 1], [1_000_000_020, 2]]);
        const first = rows[2];
        const [a, b] = s.log;
        expect([first.openQuote, first.openBase, first.closeQuote, first.closeBase]).toEqual([`${a.quote}`, `${a.base}`, `${b.quote}`, `${b.base}`]);
        // A buy moves the pool's price up: the second buy is the high, the first the low.
        expect([first.highQuote, first.lowQuote]).toEqual([`${b.quote}`, `${a.quote}`]);
        expect(first.volumeBase).toBe("300000");
        expect(first.volumeQuote).toBe(`${a.quote + b.quote}`);
    });
    it("a day is a UTC day; an hour holds its minutes", () => {
        const { s } = traded();
        expect(s.candles(1, 3600, 100).edges.map((e) => [e.node.start, e.node.trades])).toEqual([[1_000_004_400, 1], [999_997_200, 3]]);
        expect(s.candles(1, 86400, 100).edges.map((e) => [e.node.start % 86400, e.node.trades])).toEqual([[0, 4]]);
    });
    it("another interval is the error `bad interval`; a market that does not exist is an empty page", () => {
        const { s } = traded();
        expect(() => s.candles(1, 61, 100)).toThrow("bad interval");
        expect(s.candles(9, 60, 100).edges).toEqual([]);
    });
    it("is paged by first and after, older candles after the cursor", () => {
        const { s } = traded();
        const one = s.candles(1, 60, 2);
        expect(one.edges.map((e) => e.node.start)).toEqual([1_000_007_280, 1_000_000_080]);
        expect(one.pageInfo.hasNextPage).toBe(true);
        const two = s.candles(1, 60, 2, one.pageInfo.endCursor);
        expect(two.edges.map((e) => e.node.start)).toEqual([1_000_000_020]);
        expect(two.pageInfo.hasNextPage).toBe(false);
    });
    it("an index a block behind answers without the newest block's trade, and says how many it lacks", () => {
        const { s } = traded();
        s.indexLag = 1;
        expect(s.candles(1, 60, 100).edges.map((e) => e.node.start)).toEqual([1_000_000_080, 1_000_000_020]);
        expect(s.notIndexed(1)).toBe(1);
    });
});

describe("notes 2 and 3 to Amendment 15", () => {
    /** Alice with an ask in page 0 that carol fills whole (its level ends), and a second ask that stays open. */
    const filledAsk = () => {
        const { s, events } = setup();
        s.create("bob", 1, 2, 1_000_000_000n, 100_000_000_000n);
        const filled = s.place("alice", 1, 1, 801, -3, 300_000n);
        const open = s.place("alice", 1, 1, 805, -3, 50_000_000n);
        s.take("carol", 1, 0, 1_000_000n, { m: 801, x: -3 }, false);
        events.length = 0;
        return { s, events, filled, open };
    };

    it("(67) a cancel of an order the action's own settling removed succeeds, and its entry carries what the action paid for it", () => {
        const { s, events, filled } = filledAsk();
        const before = s.balance("alice", 2);
        // The cancel's own minimum settles her page first, which removes the filled order: the cancel is no error.
        expect(() => s.cancel("alice", filled)).not.toThrow();
        const paid = s.balance("alice", 2) - before;
        expect(paid).toBeGreaterThan(0n);
        const entry = events.find((e) => e.name === "activity")!;
        expect(entry).toMatchObject({ name: "activity", kind: 6, order: filled, market: 1, quote: paid, base: 0n });
        // One `orderChanged` for it (the settling's), not a second of the cancel's.
        expect(events.filter((e) => e.name === "orderChanged" && e.order === filled).length).toBe(1);
        // An order that never was is `no order` as before.
        expect(() => s.cancel("alice", 9999)).toThrow("no order");
    });

    it("(67) a cancel of an order the settling PAID and kept names the proceeds too", () => {
        const { s, events, open } = filledAsk();
        // A part of the open ask is taken (the pool first, up to its price): it has proceeds and stays open.
        s.take("carol", 1, 0, 50_000_000n, { m: 804, x: -3 }, false);
        s.take("carol", 1, 0, 5_000_000n, { m: 805, x: -3 }, false);
        expect(s.orders.has(open)).toBe(true);
        events.length = 0;
        const before = [s.balance("alice", 1), s.balance("alice", 2)];
        s.cancel("alice", open);
        const entry = events.find((e) => e.name === "activity" && e.order === open)!;
        // Whichever step of the action paid them (its settling first, or the cancel itself), the entry has both amounts.
        expect(entry).toMatchObject({ kind: 6, base: s.balance("alice", 1) - before[0] });
        expect((entry as { quote: bigint }).quote).toBeGreaterThan(0n);
    });

    it("(66) a take whose rest is not placed succeeds: the take is done, the order is 0", () => {
        const { s, events } = setup();
        s.create("bob", 1, 2, 1_000_000_000n, 100_000_000_000n);
        events.length = 0;
        // A buy the limit stops after the pool's leg (the pinned 624,414), with 50 atoms left: too little to be an order.
        const got = s.take("alice", 1, 0, 624_414n + 50n, { m: 801, x: -3 }, true);
        expect(got).toMatchObject({ base: 624_414n, order: 0 });
        expect(events.find((e) => e.name === "activity")).toMatchObject({ kind: 8, base: 624_414n, order: 0 });
        expect([...s.orders.values()].some((o) => o.owner === "alice")).toBe(false);
    });

    it("(68) the orders of the pages settled come in the order the pages were settled, from the turn on: not lowest first", () => {
        // Alice fills pages 0 and 1 (32 orders each) and has two orders in page 2. One order of each page is at the
        // three lowest prices: the 1st placed (page 0), the 41st (page 1), the 66th (page 2). Carol buys through the
        // three; then a withdrawal of all she has stored and all three earned settles all three pages, beginning
        // at her turn. `before`: actions of hers before that, each of which moves the turn on by a page.
        const settledAfter = (before: number) => {
            const { s, events } = setup();
            s.create("bob", 1, 2, 1_000_000_000n, 100_000_000_000n);
            const low = new Map([[0, 801], [40, 802], [65, 803]]);
            const ids: number[] = [];
            for (let i = 0; i < 66; i++) ids.push(s.place("alice", 1, 1, low.get(i) ?? 810 + i, -3, 20_000n));
            expect([0, 40, 65].map((i) => s.orders.get(ids[i])!.page)).toEqual([0, 1, 2]);
            s.fund("alice", 1, 5n);
            for (let i = 0; i < before; i++) s.deposit("alice", 1, 1n);
            s.take("carol", 1, 0, 100_000_000n, { m: 803, x: -3 }, false);
            events.length = 0;
            const earned = 2_002_500n + 2_005_000n + 2_007_500n;
            s.withdraw("alice", 2, s.balance("alice", 2) + earned);
            expect(s.balance("alice", 2)).toBe(0n);
            // One `balanceChanged` for the token, with the final balance.
            expect(events.filter((e) => e.name === "balanceChanged").map((e) => (e as { amount: bigint }).amount)).toEqual([0n]);
            return events.filter((e) => e.name === "orderChanged").map((e) => ids.indexOf((e as { order: number }).order));
        };
        const orders = [0, 1, 2].map(settledAfter).map((order) => order.join(","));
        // Each is the three pages in turn from where the turn stood; one action more before moves the start on by one.
        expect(new Set(orders)).toEqual(new Set(["0,40,65", "40,65,0", "65,0,40"]));
        const at = orders.indexOf("0,40,65");
        expect(orders[(at + 1) % 3]).toBe("40,65,0");
        expect(orders[(at + 2) % 3]).toBe("65,0,40");
    });
});

describe("Amendment 16 in the mock", () => {
    const two = () => {
        const { s } = setup();
        for (const who of ["alice", "bob"]) {
            s.fund(who, 3, 10n ** 12n);
            s.deposit(who, 3, 10n ** 12n);
        }
        s.create("bob", 1, 2, 1_000_000_000n, 100_000_000_000n);
        s.create("bob", 3, 2, 1_000_000_000n, 100_000_000_000n);
        const a = s.place("alice", 1, 1, 801, -3, 20_000n);
        const b = s.place("alice", 2, 0, 799, -3, 2_000_000n);
        return { s, a, b };
    };
    it("R1: orders of market 0 are the account's of every market, by page then id; a market's own as before", () => {
        const { s, a, b } = two();
        const me = s.me("alice", "alice");
        expect(me.orders(0, 100).edges.map((e) => [e.node.id, e.node.market])).toEqual([[a, 1], [b, 2]]);
        expect(me.orders(2, 100).edges.map((e) => e.node.id)).toEqual([b]);
        s.sixteen = false;
        expect(s.me("alice", "alice").orders(0, 100).edges).toEqual([]);
    });
    it("R2 and R3: an entry's block; the history over every market, newest first", () => {
        const { s } = two();
        const me = s.me("alice", "alice");
        const all = me.activity(20).edges.map((e) => e.node!);
        expect(all.map((e) => [e.market, e.kind]).slice(0, 2)).toEqual([[2, 5], [1, 5]]);
        expect(all.every((e) => e.block > 0)).toBe(true);
        expect(all[0].block).toBeGreaterThan(all[1].block);
        expect(me.history(2, 20).edges.map((e) => e.node!.block)).toEqual([all[0].block]);
        s.sixteen = false;
        expect(() => s.me("alice", "alice").activity(20)).toThrow("activity");
        expect(s.me("alice", "alice").history(2, 20).edges[0].node!.block).toBe(0);
    });
    it("R4: a market's best bid and ask, null for an empty side", () => {
        const { s } = two();
        const rows = s.public.marketsWithBest(50).edges.map((e) => [e.node.id, e.node.bestBid, e.node.bestAsk]);
        expect(rows).toEqual([[1, null, { m: 801, x: -3 }], [2, { m: 799, x: -3 }, null]]);
        s.sixteen = false;
        expect(() => s.public.marketsWithBest(50)).toThrow("bestBid");
    });
});

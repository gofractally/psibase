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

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
        expect(() => s.cancel("carol", id)).toThrow("not owner");
        expect(() => s.claim("bob", id)).toThrow("nothing done");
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

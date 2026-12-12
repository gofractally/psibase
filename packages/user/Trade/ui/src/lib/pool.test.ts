// The pool's arithmetic, exact at the largest amounts a token has (u64) and with shares and products past 2^64
// (BigInt throughout: an amount is never a floating-point number), against the mock of the service; and each
// refusal in a person's words.
import { describe, expect, it } from "vitest";

import { MockService } from "../mock/service";
import { SMALLEST_POOL, createProblem, fromWallet, joinBy, joinCost, joinWithin, leaveBy, leaveGets, leaveProblem, marketsOfPair, mostLeave, poolOf, shareWords } from "./pool";
import { refusalWords } from "./words";

const U64 = 18446744073709551615n;
const names = { base: "GOLD", quote: "PSI" };
const smallest = { base: "1", quote: "100" };

const service = (x0: bigint, y0: bigint) => {
    const s = new MockService();
    for (const who of ["alice", "bob"]) {
        for (const token of [1, 2]) {
            s.fund(who, token, U64 / 4n);
            s.deposit(who, token, U64 / 4n);
        }
    }
    s.create("bob", 1, 2, x0, y0);
    const pool = () => {
        const m = s.public.market(1)!;
        return poolOf({ pool_base: m.poolBase, pool_quote: m.poolQuote, shares: m.shares, fee_base: m.feeBase, fee_quote: m.feeQuote });
    };
    return { s, pool };
};

describe("adding to a pool", () => {
    for (const [x0, y0] of [[1_000_000_000n, 100_000_000_000n], [1_000_003n, 77_777_777_777_777n], [U64 / 16n, 1_000_001n], [3_000_000_000_000_000_000n, 2_999_999_999_999_999_999n]] as const) {
        it(`what it takes is what the service takes (pool ${x0} / ${y0})`, () => {
            const { s, pool } = service(x0, y0);
            // (Trades leave fees with the pool: they belong to the shares.)
            s.take("alice", 1, 0, x0 / 1000n + 1n, null, false);
            s.take("alice", 1, 1, x0 / 2000n + 1n, null, false);
            for (const amount of [1n, 999n, x0 / 7n, x0 / 3n]) {
                const p = pool();
                const by = joinBy(p, "base", amount);
                expect(by.base <= amount).toBe(true);
                // One share more would take more of it than typed.
                expect(joinCost(p, by.shares + 1n).base > amount).toBe(true);
                if (by.shares === 0n) continue;
                const before = [s.balance("alice", 1), s.balance("alice", 2)];
                s.join("alice", 1, by.shares);
                expect([before[0] - s.balance("alice", 1), before[1] - s.balance("alice", 2)]).toEqual([by.base, by.quote]);
            }
            const p = pool();
            const byQuote = joinBy(p, "quote", y0 / 5n);
            expect(byQuote.quote <= y0 / 5n && joinCost(p, byQuote.shares + 1n).quote > y0 / 5n).toBe(true);
        });
    }
    it("as much as both holdings allow: the scarcer token decides", () => {
        const { pool } = service(1_000_000_000n, 100_000_000_000n);
        const p = pool();
        const all = joinWithin(p, { base: 5_000_000n, quote: 100_000_000n });
        expect(all).toEqual({ shares: 1_000_000n, base: 1_000_000n, quote: 100_000_000n });
        expect(joinWithin(p, { base: 0n, quote: 100_000_000n }).shares).toBe(0n);
    });
    it("at the largest amounts nothing is rounded: products past 2^64 stay exact", () => {
        const p = { x: U64 - 5n, y: U64 - 11n, t: U64 - 5n, fx: 7n, fy: 13n };
        const by = joinBy(p, "base", U64);
        expect(joinCost(p, by.shares).base <= U64 && joinCost(p, by.shares + 1n).base > U64).toBe(true);
        expect(joinCost(p, 1n)).toEqual({ base: 2n, quote: 2n });
        expect(leaveGets(p, p.t)).toEqual({ base: p.x + p.fx, quote: p.y + p.fy });
        expect(leaveGets(p, 1n)).toEqual({ base: 1n, quote: 0n });
    });
});

describe("taking out of a pool", () => {
    it("what it gives is what the service gives; the fees earned come with it", () => {
        const { s, pool } = service(1_000_000_000n, 100_000_000_000n);
        s.join("alice", 1, 250_000_000n);
        s.take("bob", 1, 0, 3_000_000n, null, false);
        const mine = 250_000_000n;
        for (const amount of [1n, 12_345n, 100_000_000n]) {
            const p = pool();
            const held = BigInt(s.me("alice", "alice").poolShares(10).edges[0].node.shares);
            const by = leaveBy(p, held, "base", amount);
            expect(by.base <= amount && !by.over).toBe(true);
            if (by.shares < held) expect(leaveGets(p, by.shares + 1n).base > amount).toBe(true);
            if (by.shares === 0n) continue;
            const before = [s.balance("alice", 1), s.balance("alice", 2)];
            s.leave("alice", 1, by.shares);
            expect([s.balance("alice", 1) - before[0], s.balance("alice", 2) - before[1]]).toEqual([by.base, by.quote]);
        }
        expect(mine).toBeGreaterThan(0n);
        // More than the whole share is worth: said, and the whole share is what there is.
        const p = pool();
        const held = BigInt(s.me("alice", "alice").poolShares(10).edges[0].node.shares);
        const over = leaveBy(p, held, "quote", U64);
        expect([over.over, over.shares]).toEqual([true, held]);
        expect(leaveProblem(p, held, over.shares, over.over, names, smallest)).toBe("That is more than your share.");
    });
    it("the pool keeps its smallest size: the service's refusal, and the page's words before it", () => {
        const { s, pool } = service(SMALLEST_POOL + 500n, 5_000_000n);
        const p = pool();
        const mine = p.t;
        const most = mostLeave(p, mine);
        expect(most).toBeLessThan(mine);
        expect(() => s.leave("bob", 1, most + 1n)).toThrow("pool too small");
        expect(leaveProblem(p, mine, most + 1n, false, names, smallest)).toMatch(/^The pool must keep at least 1 GOLD and 100 PSI: the most you can take out now is (less than )?0\.\d+% of your share\.$/);
        expect(leaveProblem(p, mine, most, false, names, smallest)).toBe("");
        s.leave("bob", 1, most);
        expect(mostLeave(pool(), mine - most)).toBe(0n);
        expect(leaveProblem(pool(), mine - most, 1n, false, names, smallest)).toMatch(/the most you can take out now is nothing\.$/);
        expect(leaveProblem(p, 0n, 1n, false, names, smallest)).toBe("You have no share of this pool.");
    });
});

describe("a new market", () => {
    it("each amount at least the smallest pool; two different tokens; no more than is held", () => {
        const ok = { here: 0n, wallet: 10n ** 12n };
        expect(createProblem(3, 1, SMALLEST_POOL, SMALLEST_POOL, names, smallest)).toBe("");
        expect(createProblem(3, 1, SMALLEST_POOL - 1n, SMALLEST_POOL, names, smallest)).toBe("A pool needs at least 1 GOLD and 100 PSI. Put in more GOLD.");
        expect(createProblem(3, 1, SMALLEST_POOL, 5n, names, smallest)).toBe("A pool needs at least 1 GOLD and 100 PSI. Put in more PSI.");
        expect(createProblem(3, 1, 0n, 0n, names, smallest)).toBe("A pool needs at least 1 GOLD and 100 PSI. Put in more GOLD and more PSI.");
        expect(createProblem(3, 3, SMALLEST_POOL, SMALLEST_POOL, names, smallest)).toBe("A market needs two different tokens.");
        expect(createProblem(3, 1, U64 + 1n, SMALLEST_POOL, names, smallest)).toBe("That amount is too large.");
        expect(createProblem(3, 1, 2n * 10n ** 12n, SMALLEST_POOL, names, smallest, { base: ok, quote: ok })).toMatch(/^You do not hold that much GOLD/);
        // Here and the wallet together cover it: no problem. The wallet's balance not known: the wallet decides.
        expect(createProblem(3, 1, 2n * 10n ** 12n, SMALLEST_POOL, names, smallest, { base: { here: 10n ** 12n, wallet: 10n ** 12n }, quote: ok })).toBe("");
        expect(createProblem(3, 1, 2n * 10n ** 12n, SMALLEST_POOL, names, smallest, { base: { here: 0n, wallet: null }, quote: ok })).toBe("");
        // The service's own refusals of the same, in words.
        const s = new MockService();
        s.fund("alice", 1, 10n ** 9n);
        s.deposit("alice", 1, 10n ** 9n);
        const said = (run: () => void) => {
            try {
                run();
            } catch (e) {
                return refusalWords(e);
            }
            return "";
        };
        expect(said(() => s.create("alice", 1, 2, 5n, 5n))).toBe("A pool needs more of both tokens than that.");
        expect(said(() => s.create("alice", 1, 1, SMALLEST_POOL, SMALLEST_POOL))).toBe("A market needs two different tokens.");
        expect(said(() => s.create("alice", 1, 2, SMALLEST_POOL, SMALLEST_POOL))).toBe("Not enough in your trading balance. Deposit first.");
        expect(said(() => s.leave("alice", 1, 5n))).toBe("There is no such market.");
    });
    it("what is moved from the wallet is what the balance here does not cover", () => {
        expect(fromWallet(1_200_000n, 0n)).toBe(1_200_000n);
        expect(fromWallet(1_200_000n, 1_000_000n)).toBe(200_000n);
        expect(fromWallet(1_200_000n, 1_200_000n)).toBe(0n);
        expect(fromWallet(U64, U64 - 1n)).toBe(1n);
    });
    it("a market of the pair that exists already, in either orientation", () => {
        const markets = [{ id: 1, base: 1, quote: 2 }, { id: 2, base: 3, quote: 2 }, { id: 3, base: 3, quote: 1 }, { id: 4, base: 1, quote: 3 }];
        expect(marketsOfPair(markets, 3, 1).map((m) => m.id)).toEqual([3, 4]);
        expect(marketsOfPair(markets, 1, 3).map((m) => m.id)).toEqual([3, 4]);
        expect(marketsOfPair(markets, 2, 9)).toEqual([]);
        expect(marketsOfPair(markets, 2, 2)).toEqual([]);
    });
});

describe("a share of a pool in words", () => {
    it("exact, never rounded up", () => {
        expect(shareWords(5n, 5n)).toBe("100%");
        expect(shareWords(1n, 3n)).toBe("33.33%");
        expect(shareWords(1n, 2n)).toBe("50%");
        expect(shareWords(123n, 1000n)).toBe("12.3%");
        expect(shareWords(U64 - 1n, U64)).toBe("99.99%");
        expect(shareWords(1n, U64)).toBe("less than 0.01%");
        expect(shareWords(0n, U64)).toBe("0%");
    });
});

// A history entry as the table shows it. The entry of a take does not say buy or sell (SPEC-PROBLEMS P21): it is
// told from the fee, which is in what was PAID (Amendment 16, R7).
import { describe, expect, it } from "vitest";

import { seeded } from "../mock/plugin";
import { lineOf, merged, takeSide } from "./history";
import type { Activity } from "./plugin";

const entry = (part: Partial<Activity>): Activity => ({ market: 1, kind: 8, token: 0, amount: "0", base: "0", quote: "0", fee: "0", order: 0, time: 0, block: 0, ...part });

describe("a take's entry: bought or sold, from the fee", () => {
    it("the mock's takes, both ways, through the pool and through levels", async () => {
        const plugin = seeded(12);
        const s = plugin.service;
        for (const [side, amount] of [[0, 50_000n], [0, 3_000_000n], [1, 70_000n], [1, 4_000_000n], [0, 40_000n], [1, 35_000n]] as const) {
            let got;
            try {
                got = s.take("carol", 1, side, amount, null, false);
            } catch {
                continue;
            }
            const a = entry({ base: `${got.base}`, quote: `${got.quote}`, fee: `${got.fee}` });
            expect(takeSide(a)).toBe(side);
            const line = lineOf(a);
            expect(line.what).toBe(side === 0 ? "Bought" : "Sold");
            // The fee is with what was paid, never with what was received.
            expect(line.paid.map((p) => [p.of, p.note ?? ""])).toEqual(side === 0 ? [["quote", ""], ["quote", "fee"]] : [["base", ""], ["base", "fee"]]);
            expect(line.received.map((p) => p.of)).toEqual([side === 0 ? "base" : "quote"]);
        }
    });
    it("amounts alike in both tokens: it cannot be told, and the line says so by naming no direction", () => {
        const a = entry({ base: "1000000", quote: "1000100", fee: "1001" });
        expect(takeSide(a)).toBe(null);
        expect(lineOf(a).what).toBe("Traded");
        expect(lineOf(a).price).toEqual({ quote: "1000100", base: "1000000" });
    });
    it("a take that only left an order", () => {
        expect(lineOf(entry({ order: 9 })).what).toBe("Order placed");
        expect(lineOf(entry({ base: "5000", quote: "500000", fee: "500", order: 9 })).what).toBe("Bought, the rest waits");
    });
});

describe("a take's side by its kind (Amendment 17, U1)", () => {
    it("kind 9 is a sell, whatever the fee would say; kind 8 is a buy where the service is known to send 9", () => {
        // (Amounts alike in both tokens: the fee decides nothing.)
        const alike = { base: "1000000", quote: "1000100", fee: "1001" };
        expect(takeSide({ ...alike, kind: 9 })).toBe(1);
        expect(lineOf(entry({ ...alike, kind: 9 }))).toMatchObject({ what: "Sold", paid: [{ of: "base" }, { of: "base", note: "fee" }], received: [{ of: "quote" }] });
        expect(takeSide({ ...alike, kind: 8 }, true)).toBe(0);
        expect(lineOf(entry({ ...alike, kind: 8 }), true)).toMatchObject({ what: "Bought", paid: [{ of: "quote" }, { of: "quote", note: "fee" }], received: [{ of: "base" }] });
        // A build that has sent no 9 may be from before the amendment: its kind 8 is read by the fee, and "Traded" where that does not tell.
        expect(lineOf(entry({ ...alike, kind: 8 })).what).toBe("Traded");
        expect(lineOf(entry({ kind: 8, base: "30000", quote: "3003000", fee: "3003" })).what).toBe("Bought");
        expect(lineOf(entry({ kind: 8, base: "30000", quote: "3003000", fee: "30" })).what).toBe("Sold");
        // A take that only left an order.
        expect(lineOf(entry({ kind: 9, order: 4 })).what).toBe("Sell order placed");
        expect(lineOf(entry({ kind: 8, order: 4 }), true).what).toBe("Buy order placed");
        expect(lineOf(entry({ kind: 8, order: 4 })).what).toBe("Order placed");
        expect(lineOf(entry({ kind: 9, base: "5000", quote: "500000", fee: "5", order: 9 })).what).toBe("Sold, the rest waits");
    });
    it("the mock with the amendment writes 8 for a buy and 9 for a sell; from before it, 8 for both", () => {
        for (const seventeen of [true, false]) {
            const s = seeded(12).service;
            s.seventeen = seventeen;
            s.take("carol", 1, 0, 50_000n, null, false);
            s.take("carol", 1, 1, 70_000n, null, false);
            const kinds = s.me("carol", "carol").history(1, 2).edges.map((e) => e.node!.kind);
            expect(kinds).toEqual(seventeen ? [9, 8] : [8, 8]);
            // Either way the page's lines are right for these (the fee decides where the kind does not).
            const lines = s.me("carol", "carol").history(1, 2).edges.map((e) => lineOf({ ...e.node!, block: 0 }, seventeen).what);
            expect(lines).toEqual(["Sold", "Bought"]);
        }
    });
});

describe("the other kinds", () => {
    it("deposit, withdrawal, orders, the pool", () => {
        expect(lineOf(entry({ kind: 0, market: 0, token: 2, amount: "70" }))).toMatchObject({ what: "Deposit", received: [{ atoms: "70", of: "token" }], paid: [] });
        expect(lineOf(entry({ kind: 1, market: 0, token: 2, amount: "70" }))).toMatchObject({ what: "Withdrawal", paid: [{ atoms: "70", of: "token" }] });
        expect(lineOf(entry({ kind: 5, quote: "300", order: 4 })).what).toBe("Buy order placed");
        expect(lineOf(entry({ kind: 5, base: "300", order: 4 })).what).toBe("Sell order placed");
        // A cancel names what the action paid for the order (note 3 to Amendment 15, point 67): shown as received.
        expect(lineOf(entry({ kind: 6, base: "40", quote: "9000", order: 4 }))).toMatchObject({ what: "Order cancelled", received: [{ atoms: "40", of: "base" }, { atoms: "9000", of: "quote" }] });
        // An order the exchange had settled a moment before, from a build that writes zeros: cancelled all the same, nothing to list.
        expect(lineOf(entry({ kind: 6, order: 4 }))).toMatchObject({ what: "Order cancelled", received: [], paid: [] });
        expect(lineOf(entry({ kind: 7, quote: "9000", order: 4 })).what).not.toMatch(/claim|collect/i);
        expect(lineOf(entry({ kind: 3, base: "1", quote: "2" }))).toMatchObject({ what: "Joined the pool", paid: [{ of: "base" }, { of: "quote" }] });
        expect(lineOf(entry({ kind: 4, base: "1", quote: "2" }))).toMatchObject({ what: "Left the pool", received: [{ of: "base" }, { of: "quote" }] });
    });
    it("lists of several markets are one list, newest first", () => {
        const a = (time: number, market: number) => entry({ time, market });
        expect(merged([[a(50, 1), a(10, 1)], [a(40, 2)], [a(60, 0), a(5, 0)]]).map((e) => e.time)).toEqual([60, 50, 40, 10, 5]);
    });
});

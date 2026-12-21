// THE EXAMPLE'S FIGURES ARE THE EXCHANGE'S OWN: each figure of lib/example.ts (which every drawing and worked example
// of the docs takes its figures from) is held here to a test file of the exchange (packages/user/Ex/vectors), the
// files its model and its service are run against. Nothing here reads the page's source.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { AFTER_SALES, BEFORE_SALES, DEAR, FALL, LEAST, LEVEL, LONG, POOL, SALES, TESTED, YEAR, costAt, cover, feeOn, interest, partOf, price, ratePath, standing, usd } from "./example";

type Transfer = { token: number; from: string; to: string; amount: string; memo: string };
type Event = { name: string; fields: (string | number)[] };
type Step = { time: number; sender: string; action: string; args: Record<string, unknown>; expect: { result: Record<string, string> | null; transfers: Transfer[]; events: Event[] } };
type Vector = { steps: Step[]; final: { rows: { address: string; token: number; amount: string }[] } };
const vector = (name: string): Vector => JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../../vectors", name + ".vec.json"), "utf8"));

const events = (s: Step, name: string) => s.expect.events.filter((e) => e.name === name).map((e) => e.fields);
/** The pool after a step, as its event says it. */
const poolAfter = (s: Step) => { const [f] = events(s, "poolChanged"); return { base: BigInt(f[1]), quote: BigInt(f[2]) }; }; // prettier-ignore
/** What is owed of USD in the whole market after a step (the event counts it in 2^32 parts of the smallest unit), and the rate, in percent a year. */
const owedAfter = (s: Step): number => Number(BigInt(events(s, "debtChanged").find((f) => f[1] === 2)![2])) / 2 ** 32;
const rateAfter = (s: Step): number => (Number(BigInt(events(s, "debtChanged").find((f) => f[1] === 2)![4])) * YEAR * 100) / 2 ** 64;
const two = (v: number) => Math.round(v * 100) / 100;

describe("the example's figures, against the exchange's own test files", () => {
    const long = vector("stage2/play-long"), dear = vector("stage2/play-interest"), book = vector("claim-partial"); // prettier-ignore

    it("the market is the plays' market: a pool of 1,000 BTC and 54,000,000 USD at a fee of 0.1%", () => {
        const made = long.steps[0];
        expect(made.action).toBe("createMarket");
        expect([made.args.baseAmount, made.args.quoteAmount, made.args.feePpm]).toEqual([String(POOL.base), String(POOL.quote), 1000]);
        expect(price(POOL)).toBe(54_000);
    });

    it("a purchase from the pool: 0.1 BTC costs what the long play's own purchase cost, the fee on top, and leaves the pool as it left it", () => {
        const buy = long.steps[3], r = buy.expect.result!; // prettier-ignore
        expect([buy.action, buy.args.amount]).toEqual(["take", String(LONG.out)]);
        expect(String(LONG.pays)).toBe(r.quote);
        expect(String(LONG.fee)).toBe(r.fee);
        expect(poolAfter(buy)).toEqual(LONG.after);
        // what left her account for it is the price and the fee together
        expect(buy.expect.transfers.find((t) => t.memo === "Payment for a trade")!.amount).toBe(String(LONG.total));
    });

    it("the loan: 4,000 USD of it borrowed, the rest her own, which is what she moved to margin before", () => {
        expect(String(LONG.loan)).toBe(long.steps[3].expect.result!.borrowed);
        expect([long.steps[2].action, long.steps[2].args.amount]).toEqual(["toMargin", String(LONG.own)]);
        expect(LONG.own + LONG.loan).toBe(LONG.total);
    });

    it("the least of her own that opens the same purchase is the fast play's, and what is borrowed then", () => {
        const fast = vector("stage2/play-fast");
        expect([fast.steps[3].action, fast.steps[3].args.amount, fast.steps[3].expect.result!.quote]).toEqual(["take", String(LONG.out), String(LONG.pays)]);
        expect([fast.steps[2].action, fast.steps[2].args.amount]).toEqual(["toMargin", String(LEAST.own)]);
        expect(fast.steps[3].expect.result!.borrowed).toBe(String(LEAST.loan));
        expect(LEAST.own + LEAST.loan).toBe(LONG.total);
    });

    it("the settings are the plays' own: what a loan must leave, and the rate's", () => {
        const set = (events(long.steps[0], "paramsChanged")[0] as unknown[])[1] as Record<string, number>;
        const r = TESTED.rate;
        expect(set.openMarginPpm).toBe(TESTED.open * 1e6);
        expect([set.rateInitialPpm, set.rateFloorPpm, set.rateCeilingPpm, set.ratePeriod, set.rateMaxStepPpm, set.rateTargetPpm, set.rateGainPpm]).toEqual([r.start, r.floor, r.ceiling, r.period, r.most, r.target, r.gain]);
    });

    it("orders at one price: what a taker pays them, the fee beside it, and each order's part by its size", () => {
        // (`claim-partial`: orders of 13 and 14 rest at 801/8; a buyer takes 10 of them)
        const take = book.steps[4], paid = take.expect.transfers.filter((t) => t.memo === "Payment for a trade"); // prettier-ignore
        const at = { quote: 801n, base: 8n };
        expect(String(costAt(10n, at))).toBe(paid[0].amount);
        expect(String(feeOn(costAt(10n, at)))).toBe(paid[1].amount);
        // the payment waits in the market's own row (kind 22), the fee is the pool's (kind 18)
        expect([paid[0].to, paid[1].to]).toEqual(["ex.ex.22.1", "ex.ex.18.1"]);
        const claim = book.steps[5].expect.transfers[0];
        expect([claim.memo, claim.amount]).toEqual(["Proceeds of an order", String(partOf(costAt(10n, at), 13n, 27n))]);
        // the docs' two orders are shared out by the same rule
        expect(LEVEL.pays).toBe(costAt(LEVEL.taken, LEVEL.at));
        expect([LEVEL.toBea, LEVEL.toDan]).toEqual([partOf(LEVEL.pays, LEVEL.bea, LEVEL.bea + LEVEL.dan), partOf(LEVEL.pays, LEVEL.dan, LEVEL.bea + LEVEL.dan)]);
        expect(Number(LEVEL.at.quote) / Number(LEVEL.at.base) / 1e4 * 1e8).toBe(LEVEL.price); // prettier-ignore
    });

    it("the fall: the pool's price after each hour is the play's", () => {
        expect(FALL).toEqual(long.steps.slice(3).map((s) => two(price(poolAfter(s)))));
    });

    it("the forced sales: the hour, the average that brought each, what left her account and what it paid back", () => {
        const sales = long.steps.flatMap((s, i) => {
            const cover = s.expect.transfers.find((t) => t.memo === "Forced cover");
            return cover ? [{ hour: (s.time - 300) / 3600, average: two(price(poolAfter(long.steps[i - 1]))), sold: BigInt(cover.amount), repaid: BigInt(events(s, "coverMade")[0][4]) }] : [];
        });
        expect(SALES).toEqual(sales);
        // each left her account (its margin row, kind 17) for the pool
        expect(long.steps.flatMap((s) => s.expect.transfers.filter((t) => t.memo === "Forced cover").map((t) => `${t.from} ${t.to}`))).toEqual(SALES.map(() => "ex.taker.17.1 ex.ex.18.1"));
    });

    it("before the first sale and after the sixth: what she owes and holds", () => {
        const first = long.steps.findIndex((s) => s.expect.transfers.some((t) => t.memo === "Forced cover"));
        expect(Number(BEFORE_SALES.owes)).toBe(Math.round(owedAfter(long.steps[first - 1])));
        expect(Number(AFTER_SALES.owes)).toBe(Math.round(owedAfter(long.steps.at(-1)!)));
        expect(String(AFTER_SALES.holds)).toBe(long.final.rows.find((r) => r.address === "ex.taker.17.1" && r.token === 1)!.amount);
        expect(AFTER_SALES.price).toBe(FALL.at(-1));
        // the page's own running figures end where the play ends, to the cent
        expect(standing(SALES.length).holds).toBe(AFTER_SALES.holds);
        expect(Math.abs(usd(standing(SALES.length).owes) - usd(AFTER_SALES.owes))).toBeLessThan(0.1);
    });

    it("what she held beside what she owed: 1.35 times it at the pool's price as she bought, and under 1.06 times it at the average that brought the first sale, not the hour before", () => {
        expect(two(cover(LONG.out, price(POOL), LONG.loan))).toBe(1.35);
        expect(cover(LONG.out, SALES[0].average, BEFORE_SALES.owes)).toBeLessThan(1.06);
        expect(cover(LONG.out, FALL[25], BEFORE_SALES.owes)).toBeGreaterThan(1.06);
    });

    it("interest: what is owed times the rate times the part of a year, as the plays charge it", () => {
        // 4,000 USD for the first hour at 5% a year
        const hour = (owedAfter(long.steps[4]) - owedAfter(long.steps[3])) / 1e4;
        expect(Math.abs(interest(usd(LONG.loan), TESTED.rate.start, 3600) - hour)).toBeLessThan(0.00005);
        // everything owed in the market for a day at 500% a year
        const open = dear.steps.findIndex((s) => s.sender === "taker" && s.action === "take");
        const day = (owedAfter(dear.steps[open + 1]) - owedAfter(dear.steps[open])) / 1e4;
        expect(Math.abs(interest(owedAfter(dear.steps[open]) / 1e4, TESTED.rate.ceiling, 86_400) - day)).toBeLessThan(0.01);
    });

    it("the rate: a step an hour, up to the ceiling while far more than the target is lent, down while almost nothing is", () => {
        const days = dear.steps.filter((s) => s.action === "poke" && s.time > 300).slice(0, 4);
        const up = ratePath(DEAR.lentPpm, 96);
        expect(days.map((s) => (s.time - 300) / 3600)).toEqual([24, 48, 72, 96]);
        expect(days.map((s) => rateAfter(s).toFixed(3))).toEqual([24, 48, 72, 96].map((h) => (up[h] / 1e4).toFixed(3)));
        expect(up[96]).toBe(TESTED.rate.ceiling);
        const down = ratePath(0, 26);
        expect((down[26] / 1e4).toFixed(4)).toBe(rateAfter(long.steps[29]).toFixed(4));
        expect(rateAfter(long.steps[3]).toFixed(4)).toBe((TESTED.rate.start / 1e4).toFixed(4));
    });

    it("interest alone: how much was lent, what she needed of her own on day 4, and her first forced sale", () => {
        const open = dear.steps.findIndex((s) => s.sender === "taker" && s.action === "take");
        expect(Number(DEAR.owedAll)).toBe(Math.round(owedAfter(dear.steps.findLast((s) => s.sender === "lender" && s.action === "take")!)));
        expect(Math.abs(Number(DEAR.owedAll) / Number(POOL.quote) - DEAR.lentPpm / 1e6)).toBeLessThan(0.001);
        expect([dear.steps[open - 1].action, dear.steps[open - 1].args.amount]).toEqual(["toMargin", String(DEAR.own)]);
        expect(dear.steps[open].expect.result!.borrowed).toBe(String(DEAR.loan));
        const first = dear.steps.find((s) => s.expect.transfers.some((t) => t.memo === "Forced cover"))!;
        expect(first.time - dear.steps[open].time).toBe(DEAR.firstSale.after);
        expect(first.expect.transfers.find((t) => t.memo === "Forced cover")!.amount).toBe(String(DEAR.firstSale.sold));
        expect(String(events(first, "coverMade")[0][4])).toBe(String(DEAR.firstSale.repaid));
    });
});

// THE EXAMPLE'S FIGURES ARE THE EXCHANGE'S OWN: each figure of lib/example.ts (which every drawing and worked example
// of the docs takes its figures from) is held here to a test file of the exchange (packages/user/Ex/vectors), the
// files its model and its service are run against. Nothing here reads the page's source.
import fs from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

import { AFTER_SALES, type At, BEFORE_SALES, BOOK, BTC, DEAR, FALL, FEE_MOST_PPM, FEE_PPM, LEAST, LEVEL, LONG, POOL, PAID, type Part, SALES, SHARES, SHORT, type Shared, TESTED, TURN, USD, YEAR, at, btc, buyInTurn, costAt, cover, enterWithUsd, feeOn, interest, leastResting, leave, movedBy, nextBit, partOf, poolAt, price, priceOf, ratePath, restsBack, sharesAt, standing, usd } from "./example";
import { enter, fee as feeOf } from "./pool";
import { minimumBase, restsAt } from "./price";
import { take } from "./take";

type Transfer = { token: number; from: string; to: string; amount: string; memo: string };
type Event = { name: string; fields: (string | number)[] };
type Step = { time: number; sender: string; action: string; args: Record<string, unknown>; expect: { result: Record<string, string> | null; refused?: string | null; transfers: Transfer[]; events?: Event[] } };
type Vector = { steps: Step[]; final: { rows: { address: string; token: number; amount: string }[] } };
const vector = (name: string): Vector => JSON.parse(fs.readFileSync(path.resolve(__dirname, "../../../vectors", name + ".vec.json"), "utf8"));

const events = (s: Step, name: string) => (s.expect.events ?? []).filter((e) => e.name === name).map((e) => e.fields);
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

    // ------------------------------------------------ the pool and the book in turn
    type OrderArg = { side: number; amount: string; limit: { quote: string; base: string } };
    const rests = (s: Step): At => { const r = (s.expect.result as unknown as { restsAt: { m: number; x: number } }).restsAt; return { quote: BigInt(r.m), base: 1n << BigInt(-r.x) }; }; // prettier-ignore
    const typedAt = (s: Step): At => { const l = (s.args.order as OrderArg).limit; return { quote: BigInt(l.quote), base: BigInt(l.base) }; }; // prettier-ignore
    const sum = (parts: Part[], of: (p: Part) => bigint) => parts.reduce((all, p) => all + of(p), 0n);

    it("an order filled in turn: the example's rule gives the three-price play's purchase, part by part, as its transfers say it, and leaves the pool as it left it", () => {
        // (`take-level-three`: 1,001 for sale at 801/8, 2,003 at 802/8, 3,001 at 803/8; a buy with 803/8 as its worst price fills 1,875,747)
        const play = vector("take-level-three"), made = play.steps[0], buy = play.steps.find((s) => s.action === "take")!, r = buy.expect.result!; // prettier-ignore
        const asks = play.steps.filter((s) => s.action === "placeLimit").map((s) => ({ at: typedAt(s), base: BigInt((s.args.order as OrderArg).amount) }));
        const parts = buyInTurn({ base: BigInt(made.args.baseAmount as string), quote: BigInt(made.args.quoteAmount as string) }, asks, BigInt(r.base));
        expect(parts.map((p) => p.by)).toEqual(["pool", "orders", "pool", "orders", "pool", "orders"]);
        expect([sum(parts, (p) => p.base), sum(parts, (p) => p.quote), sum(parts, (p) => p.fee)].map(String)).toEqual([r.base, r.quote, r.fee]);
        expect(parts[parts.length - 1].after).toEqual(poolAfter(buy));
        const sent = (memo: string, side: "from" | "to", account: string) => buy.expect.transfers.filter((t) => t.memo === memo && t[side].startsWith(account)).map((t) => t.amount);
        const moved = movedBy(parts);
        // what was bought arrives once from each price's orders (kind 19) and once from the pool (kind 18)
        expect(sent("Order filled", "from", "ex.ex.19.")).toEqual(parts.filter((p) => p.by === "orders").map((p) => String(p.base)));
        expect(sent("Order filled", "from", "ex.ex.19.").reduce((all, a) => all + BigInt(a), 0n)).toBe(moved.fromOrders);
        expect(sent("Order filled", "from", "ex.ex.18.")).toEqual([String(moved.fromPool)]);
        // what is paid leaves once for the resting orders (the market's account, kind 22) and once for the pool, every fee with it
        expect(sent("Payment for a trade", "to", "ex.ex.22.")).toEqual([String(moved.toOrders)]);
        expect(sent("Payment for a trade", "to", "ex.ex.18.")).toEqual([String(moved.toPool)]);
    });

    it("the docs' order of 1 BTC: the pool, the two resting orders of the page before, the pool again; the page's own order library fills it the same", () => {
        const [first, orders, last] = TURN.parts;
        expect(TURN.parts.map((p) => p.by)).toEqual(["pool", "orders", "pool"]);
        expect([TURN.want, TURN.rests.at, TURN.rests.base]).toEqual([BTC, LEVEL.at, LEVEL.bea + LEVEL.dan]);
        expect(orders.base).toBe(TURN.rests.base);
        expect([orders.quote, orders.fee]).toEqual([costAt(TURN.rests.base, LEVEL.at), feeOn(costAt(TURN.rests.base, LEVEL.at))]);
        expect([TURN.pays, TURN.fee, TURN.total]).toEqual([sum(TURN.parts, (p) => p.quote), sum(TURN.parts, (p) => p.fee), sum(TURN.parts, (p) => p.quote + p.fee)]);
        const filled = take({ ...POOL, k: POOL.base * POOL.quote }, [{ side: "SELL", price: restsAt(LEVEL.at, "SELL")!, remaining: TURN.rests.base }], "BUY", TURN.want, null, 32, Number(FEE_PPM));
        expect([filled.left, filled.base, filled.quote, filled.fee, filled.pool_base, filled.pool]).toEqual([0n, TURN.want, TURN.pays, TURN.fee, first.base + last.base, TURN.after]);
        // the pool sells up to the orders' price and not past it: its price as the turn passes is theirs, to the cent
        expect([two(price(first.after)), price(first.after) <= LEVEL.price]).toEqual([LEVEL.price, true]);
        // from the pool alone the same purchase is the plain rule's, and dearer by the difference
        const alone = take({ ...POOL, k: POOL.base * POOL.quote }, [], "BUY", TURN.want, null, 32, Number(FEE_PPM));
        expect([TURN.alone.pays, TURN.alone.fee]).toEqual([alone.quote, alone.fee]);
        expect(TURN.dearer).toBe(alone.quote + alone.fee - TURN.total);
        expect(TURN.dearer > 0n).toBe(true);
        // what it moved is the same rule's, and is all of it: the BTC bought, the price and the fee
        expect(TURN.moved).toEqual(movedBy(TURN.parts));
        expect([TURN.moved.fromPool + TURN.moved.fromOrders, TURN.moved.toPool + TURN.moved.toOrders]).toEqual([TURN.want, TURN.total]);
    });

    it("while that order fills: who sells the next bit and at what price, at the start, as each turn passes, and at the end", () => {
        const [first, orders] = TURN.parts, mid = first.base + orders.base / 2n; // prettier-ignore
        expect(nextBit(0n)).toEqual({ by: "pool", price: price(POOL) });
        expect(nextBit(first.base - 1n).by).toBe("pool");
        expect(nextBit(first.base)).toEqual({ by: "orders", price: LEVEL.price });
        expect(nextBit(mid)).toEqual({ by: "orders", price: LEVEL.price });
        expect(nextBit(first.base + orders.base)).toEqual({ by: "pool", price: price(first.after) });
        expect(nextBit(TURN.want)).toEqual({ by: "pool", price: price(TURN.after) });
        // half-way through the pool's first part its price is what a purchase of that much alone leaves
        expect(nextBit(first.base / 2n).price).toBe(price(take({ ...POOL, k: POOL.base * POOL.quote }, [], "BUY", first.base / 2n, null, 32, Number(FEE_PPM)).pool));
    });

    it("the book's prices: an order rests back from the price typed as the play's orders do, and the example's four prices are the page's own", () => {
        // (`back-between`: a buy typed at 100.1 rests at 800/8, a sell at 801/8; prices typed on the book rest there)
        const play = vector("back-between").steps.filter((s) => s.action === "placeLimit");
        expect(play.length).toBe(6);
        for (const s of play) expect(restsBack(typedAt(s), (s.args.order as OrderArg).side === 0 ? "buy" : "sell")).toEqual(rests(s));
        const same = (a: At, side: "BUY" | "SELL") => { const p = restsAt(a, side)!; return p.x >= 0 ? { quote: BigInt(p.m) << BigInt(p.x), base: 1n } : { quote: BigInt(p.m), base: 1n << BigInt(-p.x) }; }; // prettier-ignore
        expect([BOOK.under, BOOK.over, BOOK.buy.rests, BOOK.sell.rests]).toEqual([same(at(price(POOL)), "BUY"), same(at(price(POOL)), "SELL"), same(at(BOOK.buy.typed), "BUY"), same(at(BOOK.sell.typed), "SELL")]);
        // the first price over the pool's is where the two orders of the docs rest; the four are neighbours, one step apart
        expect(BOOK.over).toEqual(LEVEL.at);
        expect([BOOK.buy.rests, BOOK.under, BOOK.over, BOOK.sell.rests].map(priceOf)).toEqual([-2, -1, 0, 1].map((n) => LEVEL.price + n * BOOK.step));
        expect(BOOK.step).toBe(78.125);
        // never past what was typed
        expect([priceOf(BOOK.buy.rests) <= BOOK.buy.typed, priceOf(BOOK.sell.rests) >= BOOK.sell.typed]).toEqual([true, true]);
        // a sell typed just over the last price before the prices double rests at the first price after it (127.98 at 128, 1,023.5 at 1,024)
        for (const typed of [{ quote: 8_191n, base: 64n }, { quote: 2_047n, base: 2n }]) expect(restsBack(typed, "sell")).toEqual(same(typed, "SELL"));
        expect([restsBack({ quote: 8_191n, base: 64n }, "sell"), restsBack({ quote: 2_047n, base: 2n }, "sell")]).toEqual([{ quote: 512n, base: 4n }, { quote: 1_024n, base: 1n }]);
    });

    it("the smallest order that may rest: one under it is refused in the play and it rests, and the example's is the page's own and worth one step", () => {
        // (`rest-under-minimum`: tokens of 4 places; at 801/8 an order of 12 is refused, one of 13 rests)
        const play = vector("rest-under-minimum").steps.filter((s) => s.action === "placeLimit").slice(-2);
        const least = leastResting(typedAt(play[1]), 10_000n);
        expect(play.map((s) => [(s.args.order as OrderArg).amount, s.expect.refused ?? null])).toEqual([[String(least - 1n), "order too small"], [String(least), null]]);
        expect(BOOK.least).toBe(minimumBase(restsAt(LEVEL.at, "SELL")!, 8));
        // (a price written with more than ten digits counts by its ten: 1,024 is 512 doubled)
        expect(leastResting({ quote: 1_024n, base: 1n }, 10_000n)).toBe(minimumBase({ m: 512, x: 1 }, 4));
        expect(BOOK.leastWorth).toBe(costAt(BOOK.least, LEVEL.at));
        expect(Math.abs(usd(BOOK.leastWorth) - BOOK.step)).toBeLessThan(0.001);
    });

    // ------------------------------------------------------------- pool shares
    type Two = { base: string; quote: string };
    /** The pool after a step with its shares and the fees beside its reserves, as its event says it. */
    const sharedAfter = (s: Step): Shared => { const [f] = events(s, "poolChanged"); return { base: BigInt(f[1]), quote: BigInt(f[2]), shares: BigInt(f[3]), feeBase: BigInt(f[4]), feeQuote: BigInt(f[5]) }; }; // prettier-ignore

    it("entering with one token: the example's rule gives the play's entry with the second token alone, what was paid in and what came back, and the pool it left", () => {
        // (`enter-quote-only`: a pool of 1,000,000,000 and 2,000,000,000; somebody brings 200,000,000 of the second token and none of the first)
        const play = vector("enter-quote-only"), entered = play.steps[1], r = entered.expect.result as unknown as { shares: string; sold: Two; bought: Two; fee: string; paidIn: Two; returned: Two }; // prettier-ignore
        expect([entered.action, entered.args.base]).toEqual(["enterPool", "0"]);
        const e = enterWithUsd(sharedAfter(play.steps[0]), BigInt(entered.args.quote as string));
        expect([e.shares, e.converted, e.bought, e.fee].map(String)).toEqual([r.shares, r.sold.quote, r.bought.base, r.fee]);
        expect([e.paidIn.base, e.paidIn.quote, e.back.base, e.back.quote].map(String)).toEqual([r.paidIn.base, r.paidIn.quote, r.returned.base, r.returned.quote]);
        expect(e.after).toEqual(sharedAfter(entered));
        // what leaves the spot account is what was brought less what comes back, in one transfer; the shares are made for the one who enters
        expect(entered.expect.transfers.map((t) => [t.memo, t.amount])).toEqual([["Pool entry", String(e.brings - e.back.quote)], ["Pool entry", r.shares]]);
    });

    it("the docs' entry with 108,000 USD: the page's own pool library says the same, and all that was brought is accounted for", () => {
        const e = SHARES.entry, made = SHARES.made; // prettier-ignore
        const lib = enter({ base: made.base, quote: made.quote, fee_base: 0n, fee_quote: 0n, shares: made.shares }, 0n, e.brings, Number(FEE_PPM), made.base * made.quote);
        expect([e.shares, e.converted, e.bought, e.fee, e.paidIn, e.back]).toEqual([lib.entry.shares, lib.entry.sold.quote, lib.entry.bought.base, lib.entry.fee, lib.entry.paid_in, lib.entry.returned]);
        expect(e.after).toEqual({ base: lib.after.base, quote: lib.after.quote, feeBase: lib.after.fee_base, feeQuote: lib.after.fee_quote, shares: lib.after.shares });
        expect(e.brings).toBe(108_000n * USD);
        expect(e.converted + e.fee + e.paidIn.quote + e.back.quote).toBe(e.brings);
        expect(e.paidIn.base + e.back.base).toBe(e.bought);
        expect(e.fee).toBe(feeOn(e.converted));
        // and so for entries of every size, also into pools with fees beside their reserves (the docs' pool after that entry; the play's pool after its trades and an entry): the two agree to the unit
        const all = (r: ReturnType<typeof enterWithUsd>) => [r.shares, r.converted, r.bought, r.fee, r.paidIn.base, r.paidIn.quote, r.back.base, r.back.quote, r.after.base, r.after.quote, r.after.feeBase, r.after.feeQuote, r.after.shares];
        for (const pool of [made, e.after, sharedAfter(vector("exit-with-pot").steps[3])]) {
            for (let i = 1; i <= 40; i++) {
                const brings = (pool.quote * BigInt(i * i * i)) / 104_729n + BigInt(i), theirs = enter({ base: pool.base, quote: pool.quote, fee_base: pool.feeBase, fee_quote: pool.feeQuote, shares: pool.shares }, 0n, brings, Number(FEE_PPM), pool.base * pool.quote); // prettier-ignore
                expect([String(brings), ...all(enterWithUsd(pool, brings))]).toEqual([String(brings), theirs.entry.shares, theirs.entry.sold.quote, theirs.entry.bought.base, theirs.entry.fee, theirs.entry.paid_in.base, theirs.entry.paid_in.quote, theirs.entry.returned.base, theirs.entry.returned.quote, theirs.after.base, theirs.after.quote, theirs.after.fee_base, theirs.after.fee_quote, theirs.after.shares]);
            }
        }
    });

    it("leaving: the example's rule pays what each of the play's exits paid, the part of the reserves and of the fees together, and leaves the pool as they left it", () => {
        // (`exit-with-pot`: trades have put fees beside the reserves; then exits of 1,000, of 1,000,000,000, of 4,000,000 and of 998,992 shares)
        const play = vector("exit-with-pot").steps, changed = (s: Step) => (s.expect.events ?? []).some((v) => v.name === "poolChanged"); // prettier-ignore
        const exits = play.flatMap((s, i) => (s.action === "exitPool" && changed(s) ? [i] : []));
        expect(exits.length).toBe(4);
        for (const i of exits) {
            const out = leave(sharedAfter(play.slice(0, i).findLast(changed)!), BigInt(play[i].args.shares as string));
            expect(play[i].expect.transfers.filter((t) => t.from === "ex.ex.18.1").map((t) => t.amount)).toEqual([String(out.base), String(out.quote)]);
            expect(out.after).toEqual(sharedAfter(play[i]));
        }
        // (the second of them is paid a part of the fees as well: more than its part of the reserve alone)
        const second = leave(sharedAfter(play.slice(0, exits[1]).findLast(changed)!), BigInt(play[exits[1]].args.shares as string));
        expect([second.fees.base > 0n, second.fees.quote > 0n]).toEqual([true, true]);
    });

    it("the docs' 100 shares: a tenth of the pool as it was made, whose first shares are as many as its BTC; after the docs' order a tenth of what it left and of its fee, which lies beside the USD", () => {
        // (`create-first-shares`: the first shares are the first token's amount; `take-level-three`: a purchase's fee lies beside the second reserve)
        const first = vector("create-first-shares").steps[0], bought = vector("take-level-three").steps.find((s) => s.action === "take")!; // prettier-ignore
        expect([first.action, String(sharedAfter(first).shares)]).toEqual(["createMarket", first.args.baseAmount]);
        expect([String(sharedAfter(bought).feeBase), String(sharedAfter(bought).feeQuote)]).toEqual(["0", bought.expect.result!.fee]);
        expect(SHARES.made).toEqual({ ...POOL, shares: POOL.base, feeBase: 0n, feeQuote: 0n });
        expect(SHARES.traded).toEqual({ ...TURN.after, shares: POOL.base, feeBase: 0n, feeQuote: TURN.fee });
        expect([SHARES.mine * 10n, SHARES.one.base, SHARES.one.quote]).toEqual([SHARES.made.shares, BTC, 54_000n * USD]);
        expect([SHARES.before.base, SHARES.before.quote, SHARES.before.fees.quote]).toEqual([POOL.base / 10n, POOL.quote / 10n, 0n]);
        expect([SHARES.after.base, SHARES.after.quote, SHARES.after.fees.quote]).toEqual([TURN.after.base / 10n, TURN.after.quote / 10n + TURN.fee / 10n, TURN.fee / 10n]);
    });

    it("the pool at a price: its own rule gives the reserves the long play's pool had at each of its prices; the docs' shares against holding follow from it, the same shortfall at twice and at half the price", () => {
        for (const s of long.steps.slice(3)) {
            const had = poolAfter(s), says = poolAt(POOL, price(had)); // prettier-ignore
            expect([Math.abs(Number(says.base - had.base)) / Number(had.base) < 1e-6, Math.abs(Number(says.quote - had.quote)) / Number(had.quote) < 1e-6]).toEqual([true, true]);
        }
        // at the price they were entered at the shares are what they were, and worth what holding is
        expect(sharesAt(price(POOL))).toEqual({ base: SHARES.before.base, quote: SHARES.before.quote, worth: 10_800_000, held: 10_800_000, less: 0 });
        const twice = sharesAt(2 * price(POOL)), half = sharesAt(price(POOL) / 2); // prettier-ignore
        // (a pool that keeps the product of its reserves is worth twice the root of the price's change over one more than it)
        expect([Math.abs(twice.less - (1 - (2 * Math.SQRT2) / 3)) < 1e-9, Math.abs(half.less - twice.less) < 1e-9]).toEqual([true, true]);
        expect((twice.less * 100).toFixed(2)).toBe("5.72");
        // the shares hold more of the token that fell
        expect([twice.base < SHARES.before.base, twice.quote > SHARES.before.quote, half.base > SHARES.before.base, half.quote < SHARES.before.quote]).toEqual([true, true, true, true]);
        expect([Math.abs(twice.worth - (btc(twice.base) * 2 * price(POOL) + usd(twice.quote))) < 1e-6, twice.held]).toEqual([true, 100 * 2 * price(POOL) + 5_400_000]);
    });

    // -------------------------------------------------------------------- fees
    it("a sale to the pool: 0.1 BTC brings what the short play's own sale brought, with the fee on top of what is sold, in BTC and in the one payment, and leaves the pool as it left it", () => {
        // (`play-short`: the plays' market; its borrower sells 0.1 BTC to the pool as it was made)
        const sale = vector("stage2/play-short").steps[3], r = sale.expect.result!; // prettier-ignore
        expect([sale.action, sale.args.side, sale.args.amount]).toEqual(["take", 1, String(SHORT.sold)]);
        expect([String(SHORT.gets), String(SHORT.fee)]).toEqual([r.quote, r.fee]);
        expect(sale.expect.transfers.filter((t) => t.memo === "Payment for a trade").map((t) => [t.token, t.amount])).toEqual([[1, String(SHORT.total)]]);
        expect(sale.expect.transfers.filter((t) => t.memo === "Order filled").map((t) => [t.token, t.amount])).toEqual([[2, String(SHORT.gets)]]);
        // the fee lies beside the first token's reserve: a sale pays it in what it sells
        expect(sharedAfter(sale)).toEqual({ ...SHORT.after, shares: POOL.base, feeBase: SHORT.fee, feeQuote: 0n });
        expect(SHORT.total).toBe(SHORT.sold + SHORT.fee);
    });

    it("the fee is the market's part of all that is handed over, the fee included, and the least that is that: of the docs' purchase, of its sale, of each part of its order of 1 BTC; the page's own library charges the same", () => {
        const charged: [bigint, bigint][] = [[LONG.fee, LONG.pays], [SHORT.fee, SHORT.sold], ...TURN.parts.map((p): [bigint, bigint] => [p.fee, p.quote])];
        expect(charged.length).toBe(5);
        for (const [fee, traded] of charged) {
            // at least the market's part of the whole; one unit less would be under it
            expect([String(traded), fee * 1_000_000n >= (traded + fee) * FEE_PPM, (fee - 1n) * 1_000_000n < (traded + fee - 1n) * FEE_PPM]).toEqual([String(traded), true, true]);
            expect(fee).toBe(feeOf(traded, Number(FEE_PPM)));
        }
    });

    it("where the docs' order's payment went: the pool's reserve grew by the price of what the pool sold, the resting orders are paid their price for all they sold, and the fee of every part is the rest of what was paid", () => {
        expect(PAID.toReserve).toBe(TURN.after.quote - POOL.quote);
        expect(PAID.toOrders).toBe(costAt(TURN.rests.base, TURN.rests.at));
        expect([PAID.fromPool, PAID.fromOrders]).toEqual([POOL.base - TURN.after.base, TURN.rests.base]);
        expect(PAID.fee).toBe(TURN.parts.reduce((all, p) => all + p.fee, 0n));
        expect([PAID.all, PAID.toReserve + PAID.toOrders + PAID.fee]).toEqual([TURN.total, TURN.total]);
    });

    it("the most a market's fee can be is what the exchange's own file makes a market at and refuses one unit above; a market with no fee is made too", () => {
        // (`create-refusals`: a fee of 100,001 millionths is `bad fee`; markets are made at 100,000 and at 0)
        const made = vector("create-refusals").steps.filter((s) => s.action === "createMarket");
        const fees = (refused: boolean) => made.filter((s) => (s.expect.refused === "bad fee") === refused && (refused || !s.expect.refused)).map((s) => BigInt(s.args.feePpm as number));
        expect(fees(true)).toEqual([FEE_MOST_PPM + 1n]);
        expect([fees(false).includes(FEE_MOST_PPM), fees(false).includes(0n), fees(false).every((f) => f <= FEE_MOST_PPM)]).toEqual([true, true, true]);
    });
});

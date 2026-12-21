// The page's prepared queries against WHAT THE PLUGIN SAYS: the request
// bytes the page's queries make are the very bytes the plugin's own tests
// make for the same files, and the answers read here are bytes the plugin
// wrote in those tests. Nothing is text on the way.
import { describe, expect, it } from "vitest";

import { btcQuoteQuery } from "./generated/btcQuote.pql";
import { daysQuery } from "./generated/days.pql";
import { dueQuery } from "./generated/due.pql";
import { type MineData, mineQuery } from "./generated/mine.pql";
import { poolsQuery } from "./generated/pools.pql";
import { type PublicData, publicQuery } from "./generated/public.pql";
import { quoteQuery } from "./generated/quote.pql";
import { maturingQuery } from "./generated/maturing.pql";
import { supplyQuery } from "./generated/supply.pql";
import { type Answer, UPDATED, watch } from "./live";
import { fixture, hex, stub } from "./testing";

describe("the page's prepared queries and the plugin's own bytes", () => {
    // THE FAULT THIS CATCHES: a query file that is no longer what the plugin's tests prepared, or a build step
    // that prepared it against another schema.
    it("makes the request bytes the plugin's tests make for the same query", () => {
        expect(hex(publicQuery.request({ now: 12350 }))).toBe(hex(fixture("public.request")));
        expect(hex(publicQuery.request({ now: 13001n }))).toBe(hex(fixture("public.later.request")));
        expect(hex(dueQuery.request({ now: 12350 }))).toBe(hex(fixture("due.request")));
        expect(hex(mineQuery.request({}))).toBe(hex(fixture("mine.request")));
        expect(hex(daysQuery.request({ from: 94, to: 123 }))).toBe(hex(fixture("days.request")));
        expect(hex(poolsQuery.request({ from: 0, to: 2 }))).toBe(hex(fixture("pools.request")));
        expect(hex(quoteQuery.request({ now: 12350, term: 1, amount: 250000n }))).toBe(hex(fixture("quote.request")));
        expect(hex(quoteQuery.request({ now: 12350, term: 1, amount: 7500001n }))).toBe(hex(fixture("quote.much.request")));
        expect(hex(quoteQuery.request({ now: 12350, term: 12, amount: 333333 }))).toBe(hex(fixture("quote.odd.request")));
        expect(hex(quoteQuery.request({ now: 13001, term: 1, amount: 250000n }))).toBe(hex(fixture("quote.later.request")));
        expect(hex(btcQuoteQuery.request({ now: 12350, amount: 400000n }))).toBe(hex(fixture("btcQuote.request")));
        expect(hex(supplyQuery.request({}))).toBe(hex(fixture("supply.request")));
        expect(hex(maturingQuery.request({ now: 12350 }))).toBe(hex(fixture("maturing.request")));
        expect(hex(maturingQuery.request({ now: 13001n }))).toBe(hex(fixture("maturing.later.request")));
    });

    // THE FAULTS THIS CATCHES: a 64-bit amount read through a double; an answer read as another record than the
    // plugin packed.
    it("reads the plugin's answers as typed values", () => {
        const read = publicQuery.read(fixture("public.answer"));
        if (read.kind !== "data" || read.data === null) throw new Error(`not data: ${read.kind}`);
        const { config, totals, open, lines } = read.data;
        expect(config && [config.token, config.btc, config.precision, config.btcPrecision, config.period, config.day, config.forSale, config.btcRate, Array.from(config.terms)]).toEqual([1, 4, 4, 8, 1000, 100, 10000000n, 7000000n, [1, 3, 6, 12, 24, 60, 120]]);
        expect([totals.reserves, totals.owed, totals.minted]).toEqual([9000000n, 49000000n, 50000n]);
        expect(open && [open.closing, open.closesAt, open.day, open.pools.length, open.today?.endsAt]).toEqual([3, 13000n, 123, 7, 12400n]);
        // (A moon is 1,000 seconds on the played calendar: a quarter of a psi for a psi a moon later is more a year than the plugin says.)
        expect(open?.pools[0]).toEqual({ term: 1, paid: 2500000n, bonds: 10000000n, carried: 0n, price: 2500n, priceTiny: false, yearly: 100000000n, yearlyAtLeast: true, maturesAt: 14000n });
        expect(open?.pools.map((pool) => pool.yearly)).toEqual([100000000n, null, null, 100000000n, null, 540n, 0n]);
        expect(lines.map((line) => [line.id, line.beneficiary, line.rate])).toEqual([
            [0, "producers", 700000n],
            [1, "carol", 0n],
        ]);
        const quote = quoteQuery.read(fixture("quote.answer"));
        expect(quote.kind === "data" && quote.data?.quote).toEqual({ closing: 3, room: 7500000n, fits: true, price: 2750n, priceTiny: false, yearly: 100000000n, yearlyAtLeast: true, bonds: 909090n });
        const much = quoteQuery.read(fixture("quote.much.answer"));
        expect(much.kind === "data" && much.data?.quote).toEqual({ closing: 3, room: 7500000n, fits: false, price: 0n, priceTiny: false, yearly: null, yearlyAtLeast: false, bonds: 0n });
        const sats = btcQuoteQuery.read(fixture("btcQuote.answer"));
        expect(sats.kind === "data" && sats.data?.quoteBtc).toEqual({ day: 123, price: 577n, priceTiny: false, psi: 6930693n });
        // (A PRICE UNDER THE SMALLEST UNIT, and a yield that is at least the most said: the plugin's word, read as it is packed.)
        const small = quoteQuery.read(fixture("quote.small.answer"));
        expect(small.kind === "data" && small.data?.quote).toEqual({ closing: 3, room: 2599900000n, fits: true, price: 0n, priceTiny: true, yearly: 100000000n, yearlyAtLeast: true, bonds: 866666666n });
        const smallSats = btcQuoteQuery.read(fixture("btcQuote.small.answer"));
        expect(smallSats.kind === "data" && smallSats.data?.quoteBtc).toEqual({ day: 123, price: 0n, priceTiny: true, psi: 280000000n });
        const supply = supplyQuery.read(fixture("supply.answer"));
        expect(supply.kind === "data" && supply.data?.supply).toEqual({ issued: 10000000000n, retired: 130000000n, existing: 9870000000n, reserves: 9000000n, liquid: 9861000000n, bonds: 49000000n, whole: 10040000000n });
        const falling = maturingQuery.read(fixture("maturing.answer"));
        const maturing = falling.kind === "data" ? falling.data?.maturing : undefined;
        expect(maturing && [maturing.from, maturing.matured, maturing.coming, maturing.closings.length]).toEqual([3, 9000000n, 40000000n, 4]);
        expect(maturing?.closings[3]).toEqual({ maturity: 123, maturesAt: 133000n, name: "b7001021256", bonds: 10000000n });
        // (Nobody is signed in: the field is null, and why is the answer's first error.)
        const nobody = supplyQuery.read(fixture("supply.nobody.answer"));
        expect(nobody.kind === "data" && [nobody.data?.supply, nobody.errors[0]?.message]).toEqual([null, "not-signed-in"]);
        const due = dueQuery.read(fixture("due.answer"));
        expect(due.kind === "data" && due.data?.lines).toEqual([
            { id: 0, due: 2470000n },
            { id: 1, due: 0n },
        ]);
    });
});

describe("a watched query", () => {
    const seen = <T>() => {
        const answers: Answer<T>[] = [];
        return { answers, tell: (answer: Answer<T>) => void answers.push(answer) };
    };

    it("hands on every answer, with its marks", () => {
        const played = stub();
        const { answers, tell } = seen<PublicData>();
        watch(played.plugin, publicQuery, { now: 12350 }, tell);
        expect(played.opened.length).toBe(1);
        played.say("public");
        played.say("public", "public.paid", { pending: true, followed: false });
        expect(answers.map((a) => [a.data?.open?.pools[0].paid, a.pending, a.followed, a.error])).toEqual([
            [2500000n, false, true, undefined],
            [2750000n, true, false, undefined],
        ]);
        // Nothing was asked a second time.
        expect(played.opened.length).toBe(1);
    });

    // THE FAULTS THIS CATCHES: an ended query or an unreadable answer leaving the page with the old figures and
    // no word; an answer of an older page read as if it fitted.
    it("says why there is no answer", () => {
        const played = stub();
        const { answers, tell } = seen<PublicData>();
        watch(played.plugin, publicQuery, { now: 12350 }, tell);
        const answer = fixture("public.answer");
        played.of("public").onItem({ block: 1, pending: false, followed: true, answer: answer.subarray(0, answer.length - 3) });
        expect(answers[0].data).toBeUndefined();
        expect(answers[0].error).toBeTruthy();
        // Another query's answer is not this one's.
        played.of("public").onItem({ block: 1, pending: false, followed: true, answer: fixture("mine.answer") });
        expect(answers[1].data).toBeUndefined();
        expect(answers[1].error === UPDATED || !!answers[1].error).toBe(true);
        played.of("public").onEnd?.("too many are open");
        expect(answers[2]).toEqual({ data: undefined, error: "too many are open", pending: false, followed: false });
    });

    // THE FAULTS THIS CATCHES: the plugin's refusal of a query shown as a page that waits for ever; an answer
    // made for other definitions than the page was built against shown with no word to load the page again.
    it("says the plugin's refusal, and that the page is older than the plugin", () => {
        const played = stub();
        const { answers, tell } = seen<PublicData>();
        let reads: ReturnType<typeof publicQuery.read> = { kind: "refused", reason: "psi answers its own page only" };
        // (The page's own query, reading as told: no plugin's test writes such an answer.)
        const query: typeof publicQuery = Object.assign(Object.create(publicQuery), { read: () => reads });
        watch(played.plugin, query, { now: 12350 }, tell);
        const item = { block: 1, pending: true, followed: true, answer: fixture("public.answer") };
        played.of("public").onItem(item);
        expect(answers[0]).toEqual({ data: undefined, error: "psi answers its own page only", pending: false, followed: false });
        reads = { kind: "otherDefinitions" };
        played.of("public").onItem(item);
        expect(answers[1]).toEqual({ data: undefined, error: UPDATED, pending: false, followed: false });
    });

    // THE FAULT THIS CATCHES: what one account read shown to the next, or a query left open for nobody.
    it("is asked anew when its session is over, and not after it is stopped", () => {
        const played = stub();
        const { answers, tell } = seen<MineData>();
        const stop = watch(played.plugin, mineQuery, {}, tell);
        played.say("mine");
        expect(answers[0].data?.me?.account).toBe("alice");
        played.endSession();
        expect(answers[1].data).toBeUndefined();
        expect(played.opened.map((o) => o.stopped)).toEqual([true, false]);
        stop();
        expect(played.opened.map((o) => o.stopped)).toEqual([true, true]);
        played.endSession();
        expect(played.opened.length).toBe(2);
    });
});

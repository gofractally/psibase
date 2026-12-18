// STAGE 2f in the dummy hooks: leaving a pool through its exit queue (build2/actions-2.md rule 18, in outline).
// Every test goes through the contract (src/hooks.ts). The pool of BTC/USD has 42 shares, 42 BTC and 2,688,000 USD
// and no fees kept, so a share is 1 BTC and 64,000 USD; the person holds 12 shares.
import { afterEach, describe, expect, it } from "vitest";

import type { Balance, Exit, Live } from "./hooks";
import { type Dummy, type DummyOptions, NOW, makeDummy } from "./hooks-dummy";
import { first } from "./lib/history";

let made: Dummy[] = [];
const dummy = (options: DummyOptions = {}) => {
    const d = makeDummy({ frozen: true, ...options });
    made.push(d);
    return d;
};
afterEach(() => {
    for (const d of made) d.stop();
    made = [];
});
const now = <T,>(live: Live<T>) => first(live);
const row = async (d: Dummy, token: number) => (await now(d.balances([token])))[0] as Balance;
const exit = async (d: Dummy) => (await now(d.exit(1))) as Exit;
const totals = async (d: Dummy) => { const m = (await now(d.market_margin(1)))!; return [m.leaving, m.leaving_per_day]; }; // prettier-ignore
const BTC = 3, USD = 2, SHARES = 5; // prettier-ignore
const S = 100_000_000n; // one share
const NONE = { base: 0n, quote: 0n };
/** The queue of BTC/USD is opened after the start: nobody else waits in it. */
const alone = () => {
    const d = dummy();
    d.set_open(1, ["exit_queue"]);
    return d;
};
/** Shares the queue pays in `seconds`: 5% of all `shares` a day. */
const slice = (shares: bigint, seconds: bigint) => (50_000n * shares * seconds) / (86_400n * 1_000_000n);

describe("stage 2f: the exit queue", () => {
    it("closed: leaving the pool is stage 1's, at once; nothing of the queue answers, and its actions are refused", async () => {
        const d = dummy({ open: ["margin"] }), btc = (await row(d, BTC)).spot; // prettier-ignore
        expect([await now(d.exit(1)), await now(d.exits), (await totals(d))[0]]).toEqual([null, [], 0n]);
        expect(await d.claim_exit(1)).toMatchObject({ state: "REFUSED", refused: "not open" });
        expect(await d.cancel_exit(1)).toMatchObject({ state: "REFUSED", refused: "not open" });
        expect((await d.exit_pool(1, 3n * S, 0n, 0n)).state).toBe("APPLIED");
        expect([(await row(d, BTC)).spot - btc, (await row(d, SHARES)).spot, await now(d.exit(1))]).toEqual([3n * S, 9n * S, null]);
    });
    it("open: the shares leave Spot and WAIT; nothing is paid at once, and what is asked 'at least' is not read", async () => {
        const d = alone(), btc = (await row(d, BTC)).spot, usd = (await row(d, USD)).spot; // prettier-ignore
        // (at least a fortune of each: stage 1 would refuse `too little`)
        expect((await d.exit_pool(1, 3n * S, 10n ** 18n, 10n ** 18n)).state).toBe("APPLIED");
        expect([(await row(d, SHARES)).spot, (await row(d, BTC)).spot, (await row(d, USD)).spot]).toEqual([9n * S, btc, usd]);
        // 3 of 42 shares at 2.1 shares a day: 123,428.6 s
        expect(await exit(d)).toEqual({ market: 1, asked: 3n * S, waiting: 3n * S, paid: NONE, claimable: NONE, done_by: NOW + 123_429 });
        expect(await now(d.exits)).toEqual([await exit(d)]);
        expect(await totals(d)).toEqual([3n * S, (42n * S * 5n) / 100n]);
        // asked again: the same request, grown
        await d.exit_pool(1, S, 0n, 0n);
        expect(await exit(d)).toMatchObject({ asked: 4n * S, waiting: 4n * S });
        expect(await d.exit_pool(1, 9n * S, 0n, 0n)).toMatchObject({ state: "REFUSED", refused: "insufficient shares" });
    });
    it("a slice pays 5% of all shares a day for the time gone, to the unit; a quiet gap is paid ten minutes of, and no more", async () => {
        const d = alone();
        await d.exit_pool(1, 3n * S, 0n, 0n);
        d.elapse(300);
        const n = slice(42n * S, 300n);
        expect(n).toBe(729_166n);
        // a share is 1 BTC and 64,000 USD: paid for exactly what left, and it waits to be claimed
        expect(await exit(d)).toMatchObject({ asked: 3n * S, waiting: 3n * S - n, paid: NONE, claimable: { base: n, quote: (26_880_000_000n * n) / (42n * S) } });
        expect((await row(d, BTC)).exit_claimable).toBe(n);
        expect((await totals(d))[0]).toBe(3n * S - n);
        // a day in which nobody acted, then one action: ten minutes' worth, not a day's
        const before = (await exit(d)).waiting;
        d.advance(86_400);
        expect((await exit(d)).waiting).toBe(before);
        d.elapse(1);
        const paid = before - (await exit(d)).waiting;
        expect(paid).toBeGreaterThan(slice(42n * S, 600n) - 1_000n);
        expect(paid).toBeLessThanOrEqual(slice(42n * S, 600n));
    });
    it("the queue is paid pro rata: with twice as many shares of others waiting, a third of a slice is the person's", async () => {
        const d = alone();
        await d.exit_pool(1, 3n * S, 0n, 0n);
        d.others_exit(1, 6n * S);
        expect((await totals(d))[0]).toBe(9n * S);
        // and the whole queue takes three times as long
        expect((await exit(d)).done_by).toBe(NOW + 370_286);
        d.elapse(600);
        const n = slice(42n * S, 600n);
        expect(await exit(d)).toMatchObject({ waiting: 3n * S - n / 3n, claimable: { base: n / 3n } });
        expect((await totals(d))[0]).toBe(9n * S - n);
    });
    it("Claim pays what waits to be claimed to Spot, to the unit, with its own clock step first; with nothing to claim it is refused and nothing moves", async () => {
        const d = alone();
        await d.exit_pool(1, 3n * S, 0n, 0n);
        expect(await d.claim_exit(1)).toMatchObject({ state: "REFUSED", refused: "nothing to claim" });
        d.elapse(600);
        const x = await exit(d), btc = (await row(d, BTC)).spot, usd = (await row(d, USD)).spot; // prettier-ignore
        expect(x.claimable.base).toBeGreaterThan(0n);
        expect((await d.claim_exit(1)).state).toBe("APPLIED");
        expect([(await row(d, BTC)).spot - btc, (await row(d, USD)).spot - usd, (await row(d, BTC)).exit_claimable]).toEqual([x.claimable.base, x.claimable.quote, 0n]);
        // the request stays while shares wait: paid is what reached Spot
        expect(await exit(d)).toEqual({ ...x, paid: x.claimable, claimable: NONE });
        expect(await d.claim_exit(1)).toMatchObject({ state: "REFUSED", refused: "nothing to claim" });
        expect([(await row(d, BTC)).spot - btc, await exit(d)]).toEqual([x.claimable.base, { ...x, paid: x.claimable, claimable: NONE }]);
        // ten quiet minutes, and the claim itself is the action that pays them
        d.advance(600);
        expect((await exit(d)).claimable).toEqual(NONE);
        expect((await d.claim_exit(1)).state).toBe("APPLIED");
        expect((await exit(d)).paid.base).toBeGreaterThan(x.claimable.base);
    });
    it("Cancel: the shares still waiting come back to Spot, what was paid is the person's, and the request is gone", async () => {
        const d = alone();
        await d.exit_pool(1, 3n * S, 0n, 0n);
        d.elapse(600);
        const x = await exit(d), btc = (await row(d, BTC)).spot; // prettier-ignore
        expect((await d.cancel_exit(1)).state).toBe("APPLIED");
        expect([(await row(d, SHARES)).spot, (await row(d, BTC)).spot - btc, await now(d.exit(1)), (await totals(d))[0]]).toEqual([9n * S + x.waiting, x.claimable.base, null, 0n]);
        expect(await d.cancel_exit(1)).toMatchObject({ state: "REFUSED", refused: "no exit" });
        expect(await d.claim_exit(1)).toMatchObject({ state: "REFUSED", refused: "no exit" });
    });
    it("a request is paid out whole in time: shares wait until then, and after the last claim it is gone", async () => {
        const d = alone();
        await d.exit_pool(1, 3n * S, 0n, 0n);
        const by = (await exit(d)).done_by!;
        // (the estimate is of the rate as it stood: the pool shrinks as shares leave, so the end is a little later)
        d.elapse(by - NOW - 600);
        expect((await exit(d)).waiting).toBeGreaterThan(0n);
        expect((await exit(d)).done_by).toBeGreaterThan(by);
        d.elapse(86_400);
        const x = await exit(d);
        expect([x.waiting, x.done_by]).toEqual([0n, null]);
        // 3 shares were 3 BTC: all of it, less what the slices rounded down
        expect(3n * S - x.claimable.base).toBeGreaterThanOrEqual(0n);
        expect(3n * S - x.claimable.base).toBeLessThan(500n);
        expect((await d.cancel_exit(1)).state).toBe("APPLIED");
        expect(await now(d.exit(1))).toBeNull();
    });
    it("a queue that is closed again answers nothing, whatever it holds", async () => {
        const d = alone();
        await d.exit_pool(1, 3n * S, 0n, 0n);
        d.elapse(600);
        expect((await row(d, BTC)).exit_claimable).toBeGreaterThan(0n);
        d.set_open(1, []);
        expect([await now(d.exit(1)), await now(d.exits), (await row(d, BTC)).exit_claimable, (await totals(d))[0]]).toEqual([null, [], 0n, 0n]);
    });
    it("PUSHED: a slice that somebody else's action brings answers the open queries again; nothing asks", async () => {
        const d = alone(), waiting: (bigint | null)[] = [], leaving: bigint[] = []; // prettier-ignore
        const stops = [d.exit(1)((x) => waiting.push(x?.waiting ?? null)), d.market_margin(1)((m) => leaving.push(m!.leaving))];
        await d.exit_pool(1, 3n * S, 0n, 0n);
        d.elapse(600);
        const n = slice(42n * S, 600n);
        expect([...new Set(waiting)]).toEqual([null, 3n * S, 3n * S - n]);
        expect([...new Set(leaving)]).toEqual([0n, 3n * S, 3n * S - n]);
        for (const stop of stops) stop();
        const seen = waiting.length;
        d.elapse(600);
        expect(waiting.length).toBe(seen);
    });
    it("where the queue is open from the start others wait in it already; and nobody's request shows to somebody not signed in", async () => {
        const d = dummy({ open: ["exit_queue"] });
        expect(await totals(d)).toEqual([(42n * S) / 100n, (42n * S * 5n) / 100n]);
        expect(await now(d.exit(1))).toBeNull();
        const out = dummy({ open: ["exit_queue"], show: "signedout" });
        expect([await now(out.exit(1)), await now(out.exits)]).toEqual([null, []]);
        expect(await out.exit_pool(1, S, 0n, 0n)).toMatchObject({ state: "REFUSED", refused: "not signed in" });
    });
});

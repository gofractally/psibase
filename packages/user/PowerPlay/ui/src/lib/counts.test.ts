import { describe, expect, it } from "vitest";

import { Counter, type Counts, type Keeper, NOTHING, type Said } from "./counts";

/** A plugin that keeps counts as PoWer Play's does, answered when the test says; 64-bit figures come back as digits. */
function plugin(kept: Counts = { ...NOTHING }) {
    const calls: { add?: Omit<Counts, "muted">; muted?: boolean; answer: () => void; refuse: () => void }[] = [];
    const said = (): Said => ({ proofs: kept.proofs, shares: String(kept.shares), points: String(kept.points), rate: kept.rate, muted: kept.muted });
    const keeper: Keeper = {
        count: (add) =>
            new Promise((resolve, reject) => {
                calls.push({
                    add,
                    answer: () => {
                        kept.proofs += add.proofs;
                        kept.shares += add.shares;
                        kept.points += add.points;
                        if (add.rate) kept.rate = add.rate;
                        resolve(said());
                    },
                    refuse: () => reject(new Error("not kept")),
                });
            }),
        mute: (muted) =>
            new Promise((resolve, reject) => {
                calls.push({
                    muted,
                    answer: () => {
                        kept.muted = muted;
                        resolve(said());
                    },
                    refuse: () => reject(new Error("not kept")),
                });
            }),
    };
    return { kept, calls, keeper };
}
const none = { proofs: 0, shares: 0, points: 0, rate: 0 };
/** Lets what was set going run: a call reaches the plugin, or its answer the counter. */
const settle = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

describe("what the page counts for the person to see", () => {
    it("goes on from what the plugin keeps when the page is loaded again", async () => {
        const host = plugin({ proofs: 5, shares: 124_916, points: 3_507_820, rate: 1_900, muted: false });
        const told: Counts[] = [];
        const counter = new Counter(host.keeper, (now) => told.push(now));
        // Nothing is known before the plugin has answered.
        expect(counter.read()).toEqual(NOTHING);
        await settle();
        expect(host.calls[0].add).toEqual(none);
        await settle();
        host.calls[0].answer();
        await settle();
        expect(told).toEqual([{ proofs: 5, shares: 124_916, points: 3_507_820, rate: 1_900, muted: false }]);
        expect(counter.now()).toEqual(told[0]);
    });

    it("shows an addition at once, and the plugin's answer does not take it back or count it twice", async () => {
        const host = plugin({ proofs: 5, shares: 100, points: 1_000, rate: 1_900, muted: false });
        const told: Counts[] = [];
        const counter = new Counter(host.keeper, (now) => told.push(now));
        counter.read();
        // A spin pays points before the plugin has said what it keeps: they show at once.
        expect(counter.add({ points: 250, rate: 2_000 })).toEqual({ proofs: 0, shares: 0, points: 250, rate: 2_000, muted: false });
        await settle();
        host.calls[0].answer();
        await settle();
        // The first answer has what was kept; what was added since is on top of it.
        expect(counter.now()).toEqual({ proofs: 5, shares: 100, points: 1_250, rate: 2_000, muted: false });
        // Proofs are taken by the chain while the points' call is still out.
        expect(counter.add({ proofs: 2, shares: 30 })).toEqual({ proofs: 7, shares: 130, points: 1_250, rate: 2_000, muted: false });
        expect(host.calls).toHaveLength(2);
        await settle();
        host.calls[1].answer();
        await settle();
        expect(counter.now()).toEqual({ proofs: 7, shares: 130, points: 1_250, rate: 2_000, muted: false });
        await settle();
        host.calls[2].answer();
        await settle();
        expect(counter.now()).toEqual({ proofs: 7, shares: 130, points: 1_250, rate: 2_000, muted: false });
        expect(host.kept).toEqual({ proofs: 7, shares: 130, points: 1_250, rate: 2_000, muted: false });
        expect(told.at(-1)).toEqual(counter.now());
    });

    it("sends one call at a time, in the order things were counted", async () => {
        const host = plugin();
        const counter = new Counter(host.keeper, () => undefined);
        counter.add({ points: 1 });
        counter.add({ points: 2 });
        await settle();
        expect(host.calls.map((call) => call.add?.points)).toEqual([1]);
        await settle();
        host.calls[0].answer();
        await settle();
        expect(host.calls.map((call) => call.add?.points)).toEqual([1, 2]);
    });

    it("counts on while the page is open where nothing keeps them", async () => {
        // Nobody is signed in: no plugin is asked.
        const local = new Counter(null, () => undefined);
        local.add({ points: 40 });
        expect(local.add({ points: 2, rate: 1_500 })).toEqual({ proofs: 0, shares: 0, points: 42, rate: 1_500, muted: false });
        // The plugin refuses: what was added stays counted, and a later call goes out all the same.
        const host = plugin({ proofs: 1, shares: 10, points: 100, rate: 0, muted: false });
        const counter = new Counter(host.keeper, () => undefined);
        counter.add({ points: 7 });
        await settle();
        host.calls[0].refuse();
        await settle();
        expect(counter.now().points).toBe(7);
        counter.add({ points: 3 });
        await settle();
        host.calls[1].answer();
        await settle();
        expect(counter.now()).toEqual({ proofs: 1, shares: 10, points: 110, rate: 0, muted: false });
    });

    it("keeps whether the machine is silent the same way: the choice holds at once, and a page loaded again has it", async () => {
        const host = plugin({ ...NOTHING, points: 9 });
        const told: Counts[] = [];
        const counter = new Counter(host.keeper, (now) => told.push(now));
        counter.read();
        // Chosen before the plugin has answered anything: silent at once.
        expect(counter.mute(true).muted).toBe(true);
        await settle();
        host.calls[0].answer();
        await settle();
        // The first answer says what was kept BEFORE the choice (sound on): the choice still stands.
        expect(counter.now()).toEqual({ ...NOTHING, points: 9, muted: true });
        await settle();
        expect(host.calls[1].muted).toBe(true);
        await settle();
        host.calls[1].answer();
        await settle();
        expect([counter.now().muted, host.kept.muted]).toEqual([true, true]);
        // Counting leaves the choice as it is.
        counter.add({ points: 1 });
        await settle();
        host.calls[2].answer();
        await settle();
        expect(counter.now()).toEqual({ ...NOTHING, points: 10, muted: true });
        // THE PAGE IS LOADED AGAIN: a new counter reads what the plugin kept.
        const again = new Counter(host.keeper, () => undefined);
        expect(again.read().muted).toBe(false);
        await settle();
        host.calls[3].answer();
        await settle();
        expect(again.now().muted).toBe(true);
        // Chosen twice quickly: the last choice is the one that stands, whatever order the answers say.
        again.mute(false);
        again.mute(true);
        await settle();
        host.calls[4].answer();
        await settle();
        expect(again.now().muted).toBe(true);
        await settle();
        host.calls[5].answer();
        await settle();
        expect([again.now().muted, host.kept.muted]).toEqual([true, true]);
        // With nobody signed in it holds while the page is open.
        const local = new Counter(null, () => undefined);
        expect(local.mute(true).muted).toBe(true);
        expect(local.add({ points: 1 }).muted).toBe(true);
    });

    it("counts whole units and nothing below zero", () => {
        const counter = new Counter(null, () => undefined);
        expect(counter.add({ proofs: -3, shares: Number.NaN, points: 2.6, rate: 1_949.4 })).toEqual({ proofs: 0, shares: 0, points: 3, rate: 1_949, muted: false });
    });
});

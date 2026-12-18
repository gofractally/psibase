import { describe, expect, it } from "vitest";

import { type Earned, claimedWords, earnedFromWire, earnedShown, followEarned } from "./earned";
import type { Events, Methods, MiningPlugin, WireEarned } from "./plugin";

const wire = (amount: number | string, more: Partial<WireEarned> = {}): WireEarned => ({ known: true, amount, token: 7, precision: 4, token_label: "psi", claiming: false, ...more });
const earned = (amount: number | string, more: Partial<WireEarned> = {}): Earned => earnedFromWire(wire(amount, more));

/** The plugin at its API: `earned` answers when the test says; events are the test's to send. */
const fake = () => {
    const calls: string[] = [];
    const handlers = new Set<(args: Events["earned_changed"]) => void>();
    let answer: (w: WireEarned) => void = () => undefined;
    const plugin = {
        call: (method: keyof Methods) => {
            calls.push(method);
            return new Promise((resolve) => (answer = resolve as (w: WireEarned) => void));
        },
        on: (_event: "earned_changed", handler: (args: Events["earned_changed"]) => void) => {
            handlers.add(handler);
            return () => handlers.delete(handler);
        },
    } as unknown as MiningPlugin;
    return { plugin, calls, answers: (w: WireEarned) => answer(w), says: (w: WireEarned) => handlers.forEach((h) => h({ earned: w })), listening: () => handlers.size };
};
const settled = () => new Promise((r) => setTimeout(r, 0));

describe("what the page shows of what was earned", () => {
    // THE FAULT: a Claim that can be pressed with nothing to claim, before anything is known, or twice.
    it("shows one amount and one Claim button, which cannot be pressed at zero", () => {
        expect(earnedShown(earned(0))).toEqual({ amount: "0 psi", button: "Claim", canClaim: false });
        expect(earnedShown(earned(12_500))).toEqual({ amount: "1.25 psi", button: "Claim", canClaim: true });
        expect(earnedShown(earned("3000000"))).toEqual({ amount: "300 psi", button: "Claim", canClaim: true });
    });

    it("offers no claim before the plugin holds an amount, or while a claim is on its way", () => {
        expect(earnedShown(null)).toEqual({ amount: "—", button: "Claim", canClaim: false });
        expect(earnedShown(earned(12_500, { known: false }))).toEqual({ amount: "—", button: "Claim", canClaim: false });
        expect(earnedShown(earned(12_500, { claiming: true }))).toEqual({ amount: "1.25 psi", button: "Claiming…", canClaim: false });
    });

    it("says where a claimed amount went, in the token's own name", () => {
        expect(claimedWords(earned(0), 12_500n)).toBe("Claimed 1.25 psi: sent to your Wallet in one transfer. If your Wallet does not take psi in by itself, it waits there for you to accept.");
        // No token is known (nothing is paid yet): the amount alone, and no name is made up.
        expect(claimedWords(earned(0, { token_label: "" }), 5n)).toBe("Claimed 0.0005: sent to your Wallet in one transfer. If your Wallet does not take the token in by itself, it waits there for you to accept.");
        expect(earnedShown(earned(0, { token: 0, token_label: "" })).amount).toBe("0");
    });
});

describe("the page follows what the plugin holds", () => {
    // THE FAULT: a page that asks again at each change (or on a timer), or that adds up amounts itself.
    it("asks once, then each event replaces what is shown, with nothing asked again", async () => {
        const f = fake();
        const shown: Earned[] = [];
        followEarned(f.plugin, (e) => shown.push(e));
        f.answers(wire(0));
        await settled();
        f.says(wire(2500));
        f.says(wire(5000));
        f.says(wire(5000, { claiming: true }));
        f.says(wire(0));
        expect(shown.map((e) => [e.amount, e.claiming])).toEqual([
            [0n, false],
            [2500n, false],
            [5000n, false],
            [5000n, true],
            [0n, false],
        ]);
        expect(f.calls).toEqual(["earned"]);
    });

    // THE FAULT: the first asking's answer, arriving late, put over what an event said since.
    it("never puts the first answer over what an event said meanwhile", async () => {
        const f = fake();
        const shown: Earned[] = [];
        followEarned(f.plugin, (e) => shown.push(e));
        f.says(wire(7500));
        f.answers(wire(2500));
        await settled();
        expect(shown.map((e) => e.amount)).toEqual([7500n]);
    });

    it("stops listening when the page lets go", async () => {
        const f = fake();
        const shown: Earned[] = [];
        const stop = followEarned(f.plugin, (e) => shown.push(e));
        expect(f.listening()).toBe(1);
        stop();
        f.answers(wire(2500));
        await settled();
        expect([f.listening(), shown.length]).toEqual([0, 0]);
    });
});

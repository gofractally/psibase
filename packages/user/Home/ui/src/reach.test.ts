import { describe, expect, it } from "vitest";
import { LONGEST_WAIT_MS, SAY_AFTER_MS, type Timer, askUntilAnswered, nextWait, unreachedWords } from "./reach";

/** A clock the test moves by hand. */
const hand = () => {
    let now = 0;
    const due: { at: number; fn: () => void; off?: boolean }[] = [];
    const timer: Timer = {
        set: (fn, ms) => {
            const entry = { at: now + ms, fn };
            due.push(entry);
            return entry;
        },
        clear: (handle) => void ((handle as { off?: boolean }).off = true),
    };
    /** Moves the clock on, running what falls due, and lets promises settle after each. */
    const pass = async (ms: number) => {
        const end = now + ms;
        for (;;) {
            await Promise.resolve();
            await Promise.resolve();
            const next = due.filter((e) => !e.off && e.at <= end).sort((a, b) => a.at - b.at)[0];
            if (!next) break;
            now = next.at;
            next.off = true;
            next.fn();
        }
        now = end;
        await Promise.resolve();
        await Promise.resolve();
    };
    return { timer, pass };
};

describe("the network does not say who is signed in", () => {
    it("waits longer each time before asking again, and never longer than the longest", () => {
        expect([0, 1, 2, 3].map(nextWait)).toEqual([2000, 4000, 8000, 16000]);
        expect(nextWait(4)).toBe(LONGEST_WAIT_MS);
        expect(nextWait(40)).toBe(LONGEST_WAIT_MS);
    });
    it("says one line that names the network", () => {
        expect(unreachedWords("Fractally")).toBe("Can't reach Fractally. Trying again…");
    });
    it("an answer in time: given once, as the first, and nothing is said", async () => {
        const { timer, pass } = hand();
        const seen: unknown[] = [];
        askUntilAnswered({ first: Promise.resolve<string | null | undefined>(null), again: () => Promise.reject(new Error("not asked again")) }, { answer: (a, retried) => seen.push(["answer", a, retried]), late: (is) => seen.push(["late", is]) }, timer);
        await pass(60000);
        expect(seen).toEqual([["answer", null, false]]);
    });
    it("no answer: NOTHING is concluded (no answer is given, of a visitor or anybody), the line is said after a few seconds, the node is asked again and again, and when it answers the line goes and the answer is given once", async () => {
        const { timer, pass } = hand();
        const seen: unknown[] = [];
        let asked = 0;
        let up = false;
        const again = () => {
            asked++;
            return Promise.resolve(up ? "alice" : undefined);
        };
        askUntilAnswered<string | null>({ first: Promise.resolve(undefined), again }, { answer: (a, retried) => seen.push(["answer", a, retried]), late: (is) => seen.push(["late", is]) }, timer);
        await pass(SAY_AFTER_MS - 1);
        expect(seen).toEqual([]);
        expect(asked).toBe(1); // (after 2 s)
        await pass(1);
        expect(seen).toEqual([["late", true]]);
        await pass(2000 + 4000 + 8000 - SAY_AFTER_MS);
        expect(asked).toBe(3);
        expect(seen).toEqual([["late", true]]);
        up = true;
        await pass(16000);
        expect(asked).toBe(4);
        expect(seen).toEqual([["late", true], ["late", false], ["answer", "alice", true]]);
        await pass(600000);
        expect(asked).toBe(4);
        expect(seen.length).toBe(3);
    });
    it("an asking that fails outright is no answer either", async () => {
        const { timer, pass } = hand();
        const seen: unknown[] = [];
        let asked = 0;
        askUntilAnswered<string | null>({ first: Promise.reject(new Error("down")), again: () => (++asked < 2 ? Promise.reject(new Error("down")) : Promise.resolve(null)) }, { answer: (a) => seen.push(a), late: () => undefined }, timer);
        await pass(2000 + 4000);
        expect(asked).toBe(2);
        expect(seen).toEqual([null]);
    });
});

// @vitest-environment node
// A CHANGE OF THE LOG'S TWO SETTINGS THROUGH AN APP WITH LEAVE (signed-keep.ts): when it is taken at once, when the
// person is asked first and with what, what each end of a question comes to, and the questions that are up in one
// frame. (What the settings remove: signed-space.test.ts. The dock's two answers: signed-reader.test.ts. Through the
// real frame: frame-signed-keep.test.ts.)
import { describe, expect, it } from "vitest";

import {
    type DockSignedKeep,
    type DockSignedKeepOver,
    KEEP_AGAIN_MS,
    KEEP_OVER,
    KEEP_REFUSED,
    KEEP_UP_MS,
    type KeepEnd,
    keepAsks,
    keepSigned,
    lowers,
    overCeiling,
    removesMore,
} from "./signed-keep";
import { NO_LEAVE } from "./signed-reader";
import { DAY_MS, type SignedKeep, type SignedRemoves, type SignedRow, TAB_CEILING, TAB_QUOTA, memorySigned, rowOf, weightOf } from "./signed-rows";
import { packSignedTransaction, packTransaction } from "./transaction";

const CHAIN = "c0ffee";
const NOW = 100 * DAY_MS;
const days = (n: number) => NOW - n * DAY_MS;
const row = (at: number, n = 40): SignedRow => {
    const data = Uint8Array.from({ length: n }, (_, i) => (i + at) & 0xff);
    const tx = packTransaction([{ sender: "alice", service: "tokens", method: "credit", data }], { expiration: 1_800_000_000n, refBlockSuffix: 0xdeadbeef, flags: 0, refBlockIndex: 7 }, []);
    const bytes = packSignedTransaction(tx, [Uint8Array.of(4, 5, 6)]);
    return rowOf(`aa${String(at).padStart(12, "0")}`, { v: 1, at, to: "", size: bytes.length, path: "plugin", person: "alice" }, bytes);
};
const MIB = 1024 * 1024;

/**
 * A store with leave for "activity", rows sent `sent` days ago, and a change asked through `keepSigned` with a
 * scripted answer to each question. `kept`: what is said of the storage ("unsaid": nobody said).
 */
const made = async (sent: number[] = [40, 20, 5], kept: boolean | "unsaid" = false) => {
    const store = memorySigned();
    await store.setReader(CHAIN, "alice", "activity", true);
    // (Each of its own second, so that no two are one transaction.)
    for (const [i, n] of sent.entries()) await store.put(CHAIN, row(days(n) + i + 1));
    const asked: { was: SignedKeep; asked: SignedKeep; removes: SignedRemoves; listed: number }[] = [];
    let folded = 0;
    const change = (keep: SignedKeep, ends: (KeepEnd | (() => Promise<KeepEnd>))[] = [], app = "activity") =>
        keepSigned({ account: "alice", app }, keep, {
            chain: async () => CHAIN,
            store: async () => store,
            fold: async () => void ++folded,
            kept: async () => (kept === "unsaid" ? undefined : kept),
            now: () => NOW,
            ask: async (was, wanted, removes) => {
                // (What is there while the question is up: nothing has been removed yet.)
                asked.push({ was, asked: wanted, removes, listed: (await store.list(CHAIN, "alice")).length });
                const end = ends.shift();
                if (end === undefined) throw new Error("asked more often than the case expects");
                return typeof end === "function" ? end() : end;
            },
        });
    const listed = async () => (await store.list(CHAIN, "alice")).map((r) => Math.round((NOW - r.at) / DAY_MS));
    return { store, change, asked, listed, folded: () => folded };
};

describe("which changes lower a limit", () => {
    it("a lower number of either; 0, no limit, is the highest: to it is never a lowering, from it to any number is", () => {
        const table: [SignedKeep, SignedKeep, boolean][] = [
            [{ keepDays: 30, quota: 100 }, { keepDays: 30, quota: 100 }, false],
            [{ keepDays: 30, quota: 100 }, { keepDays: 31, quota: 101 }, false],
            [{ keepDays: 30, quota: 100 }, { keepDays: 29, quota: 100 }, true],
            [{ keepDays: 30, quota: 100 }, { keepDays: 30, quota: 99 }, true],
            [{ keepDays: 30, quota: 100 }, { keepDays: 0, quota: 0 }, false],
            [{ keepDays: 0, quota: 0 }, { keepDays: 0, quota: 0 }, false],
            [{ keepDays: 0, quota: 100 }, { keepDays: 3650, quota: 100 }, true],
            [{ keepDays: 30, quota: 0 }, { keepDays: 30, quota: TAB_CEILING }, true],
            // (One raised and the other lowered: lowered.)
            [{ keepDays: 30, quota: 100 }, { keepDays: 0, quota: 99 }, true],
            [{ keepDays: 30, quota: 100 }, { keepDays: 7, quota: 0 }, true],
        ];
        for (const [was, asked, lowered] of table) expect(lowers(was, asked), JSON.stringify([was, asked])).toBe(lowered);
    });
    it("more would go than was shown: more rows pruned, or more rows gone; the bytes alone do not say", () => {
        const shown = { toPruned: 2, toRemembered: 3, bytes: 500 };
        expect(removesMore(shown, shown)).toBe(false);
        expect(removesMore({ toPruned: 1, toRemembered: 3, bytes: 900 }, shown)).toBe(false);
        expect(removesMore({ toPruned: 3, toRemembered: 3, bytes: 500 }, shown)).toBe(true);
        expect(removesMore({ toPruned: 2, toRemembered: 4, bytes: 500 }, shown)).toBe(true);
        expect(removesMore({ toPruned: 0, toRemembered: 4, bytes: 1 }, shown)).toBe(true);
    });
    it("a space is above the most that may be set: more than it, or no limit; where there is no such bound, nothing is", () => {
        expect(overCeiling(TAB_CEILING, TAB_CEILING)).toBe(false);
        expect(overCeiling(TAB_CEILING + 1, TAB_CEILING)).toBe(true);
        expect(overCeiling(0, TAB_CEILING)).toBe(true);
        expect(overCeiling(0, 0)).toBe(false);
        expect(overCeiling(Number.MAX_SAFE_INTEGER, 0)).toBe(false);
        expect(TAB_CEILING).toBe(1024 * MIB);
    });
});

describe("a change of the settings", () => {
    it("WITHOUT LEAVE changes nothing and learns nothing, in a reading's own words: an app that never asked, and one the person said no to; nothing is folded for it and nobody is asked", async () => {
        const { store, change, asked, folded } = await made();
        await store.setReader(CHAIN, "alice", "wallet", false);
        for (const app of ["forum", "wallet"]) expect(await change({ keepDays: 1, quota: MIB }, [], app), app).toEqual({ ok: false, code: "no-leave", message: NO_LEAVE });
        expect([asked.length, folded()]).toEqual([0, 0]);
        expect("keep" in (await store.space(CHAIN, "alice"))).toBe(false);
    });
    it("THAT LOWERS NEITHER LIMIT is taken at once: nobody is asked, and nothing is removed at that moment, not even a row the settings before it would remove at the next fold", async () => {
        const { store, change, asked, listed, folded } = await made([100, 40, 5]);
        await store.setKeep(CHAIN, "alice", { keepDays: 30, quota: 64 * MIB });
        // (The row of 100 days ago is past the 30 that hold and past the 90 asked for, and no fold has removed it yet.
        // The person raised a limit and was asked nothing: this is not the moment it goes.)
        const said = await change({ keepDays: 90, quota: 256 * MIB });
        expect(said).toMatchObject({ ok: true, space: { keepDays: 90, quota: 256 * MIB, whole: 3, remembered: 0 } });
        expect(asked).toEqual([]);
        expect(await listed()).toEqual([5, 40, 100]);
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 90, quota: 256 * MIB });
        // (What was noted is folded first, as for a reading: the figures are of now.)
        expect(folded()).toBe(1);
        // The same again, and to no limit of age: neither is a lowering.
        expect((await change({ keepDays: 90, quota: 256 * MIB })).ok).toBe(true);
        expect(await change({ keepDays: 0, quota: 256 * MIB })).toMatchObject({ ok: true, space: { keepDays: 0 } });
        expect(asked).toEqual([]);
    });
    it("THAT LOWERS A LIMIT IS PUT TO THE PERSON EVEN WHERE IT REMOVES NOTHING TODAY: seven days set now removes tomorrow what is six days old", async () => {
        const { store, change, asked, listed } = await made([6, 2]);
        await store.setKeep(CHAIN, "alice", { keepDays: 30, quota: 64 * MIB });
        const said = await change({ keepDays: 7, quota: 64 * MIB }, ["yes"]);
        expect(asked).toEqual([{ was: { keepDays: 30, quota: 64 * MIB }, asked: { keepDays: 7, quota: 64 * MIB }, removes: { toPruned: 0, toRemembered: 0, bytes: 0 }, listed: 2 }]);
        expect(said).toMatchObject({ ok: true, space: { keepDays: 7, quota: 64 * MIB, whole: 2 } });
        expect(await listed()).toEqual([2, 6]);
        expect((await store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 7, quota: 64 * MIB });
    });
    it("THAT REMOVES SOMETHING: the person is shown what goes today and nothing goes while they are asked; at their yes the settings are written and applied, and the answer is the space as it then is", async () => {
        const { store, change, asked, listed } = await made([40, 20, 5]);
        await store.setKeep(CHAIN, "alice", { keepDays: 0, quota: 64 * MIB });
        const before = await store.space(CHAIN, "alice");
        const oldest = (await store.list(CHAIN, "alice")).at(-1)!;
        const said = await change({ keepDays: 30, quota: 64 * MIB }, ["yes"]);
        expect(asked).toEqual([{ was: { keepDays: 0, quota: 64 * MIB }, asked: { keepDays: 30, quota: 64 * MIB }, removes: { toPruned: 0, toRemembered: 1, bytes: weightOf(oldest) }, listed: 3 }]);
        expect(await listed()).toEqual([5, 20]);
        expect(said).toEqual({ ok: true, space: { ...before, keep: undefined, bytes: before.bytes - weightOf(oldest), rowBytes: before.rowBytes - weightOf(oldest), whole: 2, remembered: 1, oldest: (await store.space(CHAIN, "alice")).oldest, keepDays: 30, quota: 64 * MIB, ceiling: TAB_CEILING, kept: false } });
    });
    it("ANYTHING BUT A YES changes nothing and removes nothing, and says why in a sentence: a no, a question nobody answered, a no within the last minute, a question already open, a page nobody can be asked on", async () => {
        for (const end of ["no", "over", "quiet", "busy", "nobody"] as const) {
            const { store, change, asked, listed } = await made([40, 20, 5]);
            await store.setKeep(CHAIN, "alice", { keepDays: 0, quota: 64 * MIB });
            expect(await change({ keepDays: 30, quota: MIB }, [end]), end).toEqual({ ok: false, code: "refused", message: KEEP_REFUSED[end] });
            expect(asked, end).toHaveLength(1);
            expect(await listed(), end).toEqual([5, 20, 40]);
            expect((await store.space(CHAIN, "alice")).keep, end).toEqual({ keepDays: 0, quota: 64 * MIB });
        }
        expect(new Set(Object.values(KEEP_REFUSED)).size).toBe(5);
    });
    it("AT THE YES THE FIGURES ARE WORKED OUT AGAIN: where more would go than the person was shown they are asked again with the new figures; where no more would go it is applied", async () => {
        const { store, change, asked, listed } = await made([40, 20, 5]);
        await store.setKeep(CHAIN, "alice", { keepDays: 0, quota: 64 * MIB });
        // While the first question is up another row older than thirty days is written (a page folded what it had noted).
        const said = await change({ keepDays: 30, quota: 64 * MIB }, [
            async () => {
                await store.put(CHAIN, row(days(35) + 9));
                return "yes";
            },
            async () => {
                // (And while the second is up, a new one that the change does not remove: no third question.)
                await store.put(CHAIN, row(days(1) + 9));
                return "yes";
            },
        ]);
        expect(asked.map((a) => [a.removes.toRemembered, a.listed])).toEqual([
            [1, 3],
            [2, 4],
        ]);
        expect(said.ok).toBe(true);
        expect(await listed()).toEqual([1, 5, 20]);
        // A no to the second question: the first yes was to other figures, and nothing is removed.
        const again = await made([40, 20, 5]);
        await again.store.setKeep(CHAIN, "alice", { keepDays: 0, quota: 64 * MIB });
        const refused = await again.change({ keepDays: 30, quota: 64 * MIB }, [
            async () => {
                await again.store.put(CHAIN, row(days(35) + 9));
                return "yes";
            },
            "no",
        ]);
        expect(refused).toEqual({ ok: false, code: "refused", message: KEEP_REFUSED.no });
        expect(await again.listed()).toEqual([5, 20, 35, 40]);
        expect((await again.store.space(CHAIN, "alice")).keep).toEqual({ keepDays: 0, quota: 64 * MIB });
    });
    it("WHERE THE PERSON SET NOTHING, what holds is what is lowered from: in a browser tab the tab's space, so less than it is asked and more is not; where everything is kept no limit holds, so any limit is asked", async () => {
        const tab = await made([5], false);
        expect((await tab.change({ keepDays: 0, quota: TAB_QUOTA * 2 })).ok).toBe(true);
        expect(tab.asked).toEqual([]);
        const less = await made([5], "unsaid");
        expect((await less.change({ keepDays: 0, quota: TAB_QUOTA - 1 }, ["yes"])).ok).toBe(true);
        expect(less.asked.map((a) => a.was)).toEqual([{ keepDays: 0, quota: TAB_QUOTA }]);
        const kept = await made([5], true);
        expect(await kept.change({ keepDays: 0, quota: 0 })).toMatchObject({ ok: true, space: { quota: 0, ceiling: 0, kept: true } });
        expect(kept.asked).toEqual([]);
        // (On a store where nothing was set yet: what is lowered from is what holds there, not what a change wrote.)
        const limited = await made([5], true);
        expect((await limited.change({ keepDays: 0, quota: 4 * TAB_CEILING }, ["yes"])).ok).toBe(true);
        expect(limited.asked.map((a) => a.was)).toEqual([{ keepDays: 0, quota: 0 }]);
    });
    it("MORE SPACE THAN MAY BE SET HERE is refused before anybody is asked: in a tab, above the most, and no limit; where everything is kept there is no such bound", async () => {
        for (const kept of [false, "unsaid"] as const) {
            const { store, change, asked } = await made([5], kept);
            for (const quota of [TAB_CEILING + 1, 0]) expect(await change({ keepDays: 0, quota }), `${kept} ${quota}`).toEqual({ ok: false, code: "refused", message: KEEP_OVER });
            expect(asked).toEqual([]);
            expect("keep" in (await store.space(CHAIN, "alice"))).toBe(false);
            expect((await change({ keepDays: 0, quota: TAB_CEILING })).ok).toBe(true);
        }
    });
    it("a store that cannot be read is `unavailable`; a fold that fails, and nobody saying whether the storage is kept, stop nothing", async () => {
        const store = memorySigned();
        await store.setReader(CHAIN, "alice", "activity", true);
        const deps = { chain: async () => CHAIN, store: async () => store, fold: () => Promise.reject(new Error("no")), kept: () => Promise.reject(new Error("no")), now: () => NOW, ask: async (): Promise<KeepEnd> => "yes" };
        expect(await keepSigned({ account: "alice", app: "activity" }, { keepDays: 0, quota: TAB_QUOTA }, deps)).toMatchObject({ ok: true, space: { quota: TAB_QUOTA, ceiling: TAB_CEILING } });
        const failing = await keepSigned(
            { account: "alice", app: "activity" },
            { keepDays: 0, quota: TAB_QUOTA },
            {
                ...deps,
                store: async () => {
                    throw new Error("blocked");
                },
            },
        );
        expect(failing).toMatchObject({ ok: false, code: "unavailable" });
    });
});

describe("the questions that are up in one frame", () => {
    const WAS = { keepDays: 0, quota: 64 * MIB };
    const ASKED = { keepDays: 30, quota: 64 * MIB };
    const REMOVES = { toPruned: 1, toRemembered: 2, bytes: 900 };
    const frame = () => {
        let now = 1_000_000;
        const timers: { run(): void; at: number; off: boolean }[] = [];
        const asks = keepAsks({
            session: 77,
            now: () => now,
            later: (run, ms) => {
                const timer = { run, at: now + ms, off: false };
                timers.push(timer);
                return () => void (timer.off = true);
            },
        });
        const pass = (ms: number) => {
            now += ms;
            for (const timer of timers) {
                if (timer.off || timer.at > now) continue;
                timer.off = true;
                timer.run();
            }
        };
        const page = (key: string) => {
            const told: (DockSignedKeep | DockSignedKeepOver)[] = [];
            return { key, told, send: (payload: DockSignedKeep | DockSignedKeepOver) => void told.push(payload) };
        };
        /** How a promise ended, so far. */
        const watch = (promise: Promise<KeepEnd>) => {
            const said: { end?: KeepEnd } = {};
            void promise.then((end) => void (said.end = end));
            return said;
        };
        const turn = () => new Promise((r) => setTimeout(r, 0));
        /** How many of its timers are still to run. */
        const live = () => timers.filter((timer) => !timer.off).length;
        return { asks, pass, page, watch, turn, live };
    };

    it("Home is told, on the page's channel: which app, for which account, the settings that hold, those asked for and what they remove today; and the request is told it waits", async () => {
        const { asks, page, watch, turn } = frame();
        const p = page("https://home activity:1");
        let waits = 0;
        const a = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES, () => void ++waits));
        await turn();
        expect(p.told).toEqual([{ kind: "dock-signed-keep", session: 77, ask: 1, app: "activity", account: "alice", was: WAS, asked: ASKED, removes: REMOVES }]);
        expect([waits, a.end]).toEqual([1, undefined]);
        expect(asks.up()).toEqual([{ ask: 1, key: p.key, account: "alice", app: "activity" }]);
    });
    it("HOME'S ANSWER ends it, yes or no, where it names the question that is up on that channel for who is signed in; any other is no answer", async () => {
        const { asks, page, watch, turn, live } = frame();
        const p = page("https://home activity:1");
        const a = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        expect(live()).toBe(1);
        expect(asks.answer("https://home wallet:1", 1, "alice", true)).toBe(false);
        expect(asks.answer(p.key, 2, "alice", true)).toBe(false);
        expect(asks.answer(p.key, 1, "bob", true)).toBe(false);
        await turn();
        expect(a.end).toBeUndefined();
        expect(asks.answer(p.key, 1, "alice", true)).toBe(true);
        await turn();
        expect(a.end).toBe("yes");
        // (Home answered: it is not told again that the question is over. And the answer is taken once.)
        expect(p.told).toHaveLength(1);
        expect(asks.answer(p.key, 1, "alice", true)).toBe(false);
        expect(asks.up()).toEqual([]);
        // (And its five minutes are no longer counted.)
        expect(live()).toBe(0);
        // The next one is numbered on.
        const b = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        expect(asks.answer(p.key, 2, "alice", false)).toBe(true);
        await turn();
        expect(b.end).toBe("no");
    });
    it("ONE AT A TIME for an account and app: a second while one is up is not put, and neither is told Home; another app's, and another account's, is its own", async () => {
        const { asks, page, watch, turn } = frame();
        const p = page("https://home activity:1");
        let waits = 0;
        const a = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        const b = watch(asks.ask(page("https://home activity:2"), "alice", "activity", WAS, { keepDays: 1, quota: 1 }, REMOVES, () => void ++waits));
        await turn();
        expect([a.end, b.end, waits]).toEqual([undefined, "busy", 0]);
        expect(p.told).toHaveLength(1);
        const other = page("https://home wallet:1");
        watch(asks.ask(other, "alice", "wallet", WAS, ASKED, REMOVES));
        watch(asks.ask(page("https://home activity:3"), "bob", "activity", WAS, ASKED, REMOVES));
        expect(asks.up().map((q) => [q.ask, q.account, q.app])).toEqual([
            [1, "alice", "activity"],
            [2, "alice", "wallet"],
            [3, "bob", "activity"],
        ]);
    });
    it("AFTER A NO, FOR A MINUTE, that app's change for that account is not put: to the millisecond; a yes, and a question nobody answered, hold nothing back", async () => {
        const { asks, page, pass, watch, turn } = frame();
        const p = page("https://home activity:1");
        watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        asks.answer(p.key, 1, "alice", false);
        let waits = 0;
        const soon = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES, () => void ++waits));
        pass(KEEP_AGAIN_MS - 1);
        const still = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        // (Another app, and another account, are not held back by it.)
        const wallet = watch(asks.ask(page("https://home wallet:1"), "alice", "wallet", WAS, ASKED, REMOVES));
        await turn();
        expect([soon.end, still.end, wallet.end, waits]).toEqual(["quiet", "quiet", undefined, 0]);
        expect(p.told).toHaveLength(1);
        pass(1);
        const then = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        await turn();
        expect(then.end).toBeUndefined();
        expect(p.told).toHaveLength(2);
        // A yes: the next change is put at once.
        asks.answer(p.key, 3, "alice", true);
        const next = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        await turn();
        expect(next.end).toBeUndefined();
        // Nobody answers it: over, and the one after is put at once too.
        pass(KEEP_UP_MS);
        await turn();
        expect(next.end).toBe("over");
        const last = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        await turn();
        expect(last.end).toBeUndefined();
    });
    it("UP FIVE MINUTES WITH NO ANSWER it is over, and Home is told so; an answer after that is to no question", async () => {
        const { asks, page, pass, watch, turn } = frame();
        const p = page("https://home activity:1");
        const a = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        pass(KEEP_UP_MS - 1);
        await turn();
        expect(a.end).toBeUndefined();
        pass(1);
        await turn();
        expect(a.end).toBe("over");
        expect(p.told[1]).toEqual({ kind: "dock-signed-keep-over", session: 77, ask: 1 });
        expect(asks.answer(p.key, 1, "alice", true)).toBe(false);
        expect(KEEP_UP_MS).toBe(5 * 60_000);
        expect(KEEP_AGAIN_MS).toBe(60_000);
    });
    it("ITS PAGE'S CHANNEL CLOSES: it is over and Home, which closed it, is not told; another page's question stays up; and its timer is off", async () => {
        const { asks, page, pass, watch, turn } = frame();
        const p = page("https://home activity:1");
        const q = page("https://home wallet:1");
        const a = watch(asks.ask(p, "alice", "activity", WAS, ASKED, REMOVES));
        const b = watch(asks.ask(q, "alice", "wallet", WAS, ASKED, REMOVES));
        asks.closed(p.key);
        await turn();
        expect([a.end, b.end]).toEqual(["over", undefined]);
        expect(asks.up().map((one) => [one.key, one.app])).toEqual([[q.key, "wallet"]]);
        expect(p.told).toHaveLength(1);
        // (Five minutes on: the closed one's timer tells Home nothing; the other's does.)
        pass(KEEP_UP_MS);
        await turn();
        expect(p.told).toHaveLength(1);
        expect(q.told).toHaveLength(2);
    });
    it("a page Home's window is gone from: the question is over at once, and none is left up", async () => {
        const { asks, watch, turn } = frame();
        const gone = {
            key: "https://home activity:1",
            send: () => {
                throw new Error("no window");
            },
        };
        let waits = 0;
        const a = watch(asks.ask(gone, "alice", "activity", WAS, ASKED, REMOVES, () => void ++waits));
        await turn();
        expect([a.end, waits, asks.up()]).toEqual(["over", 0, []]);
    });
});

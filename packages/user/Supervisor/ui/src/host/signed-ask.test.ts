// @vitest-environment node
// WHEN THE PERSON IS ASKED WHETHER AN APP MAY READ WHAT THEY SENT, AND WHAT ENDS THE QUESTION (signed-ask.ts).
import { describe, expect, it } from "vitest";

import { ASK_AGAIN_MS, ASK_UP_MS, type AskEnd, type DockSignedAsk, type DockSignedOver, asksPerson, signedAsks } from "./signed-ask";
import { type Reader, memorySigned } from "./signed-rows";

const CHAIN = "c0ffee";

describe("whether a reading that found no leave is put to the person", () => {
    const line = (allowed: boolean, at: number): Reader => ({ app: "activity", allowed, at });
    it("an app that never asked: yes, once, with no press", () => {
        expect(asksPerson(undefined, false, 1000)).toBe(true);
        expect(asksPerson(undefined, true, 1000)).toBe(true);
    });
    it("an app the person said no to: never of the supervisor's own accord, however long ago", () => {
        expect(asksPerson(line(false, 0), false, ASK_AGAIN_MS * 1000)).toBe(false);
    });
    it("after a no, a request that follows the person's press is put again, and no sooner than a minute after the no", () => {
        expect(asksPerson(line(false, 5000), true, 5000 + ASK_AGAIN_MS - 1)).toBe(false);
        expect(asksPerson(line(false, 5000), true, 5000 + ASK_AGAIN_MS)).toBe(true);
    });
    it("an app that has leave is not asked for", () => {
        expect(asksPerson(line(true, 0), true, ASK_AGAIN_MS * 2)).toBe(false);
    });
});

describe("a question that is up", () => {
    const made = () => {
        let now = 1000;
        const timers: { run(): void; at: number; off: boolean }[] = [];
        const asks = signedAsks({
            session: 77,
            now: () => now,
            later: (run, ms) => {
                const timer = { run, at: now + ms, off: false };
                timers.push(timer);
                return () => void (timer.off = true);
            },
        });
        const sent: Record<string, (DockSignedAsk | DockSignedOver)[]> = {};
        const page = (key: string) => ({ key, send: (payload: DockSignedAsk | DockSignedOver) => void (sent[key] ??= []).push(payload) });
        const pass = (ms: number) => {
            now += ms;
            for (const timer of timers) {
                if (timer.off || timer.at > now) continue;
                timer.off = true;
                timer.run();
            }
        };
        const ended = (promise: Promise<AskEnd>) => {
            const said: { end?: AskEnd } = {};
            void promise.then((end) => void (said.end = end));
            return said;
        };
        const settle = async () => {
            for (let i = 0; i < 6; ++i) await Promise.resolve();
        };
        return { asks, sent, page, pass, ended, settle, at: () => now, set: (to: number) => void (now = to) };
    };

    it("is told to the dock on the page's channel, with this frame's number and the question's own; the request waits", async () => {
        const { asks, sent, page, ended, settle } = made();
        let waits = 0;
        const first = ended(asks.ask(page("home activity:1:main"), "alice", "activity", () => void ++waits));
        await settle();
        expect(sent["home activity:1:main"]).toEqual([{ kind: "dock-signed-ask", session: 77, ask: 1, app: "activity" }]);
        expect(waits).toBe(1);
        expect(first.end).toBeUndefined();
        expect(asks.up()).toEqual([{ ask: 1, key: "home activity:1:main", account: "alice", app: "activity" }]);
    });
    it("ONE QUESTION FOR AN APP: a second request joins it, on whichever page; another app, and another account, has its own", async () => {
        const { asks, sent, page, ended, settle } = made();
        const a = ended(asks.ask(page("p1"), "alice", "activity"));
        const b = ended(asks.ask(page("p2"), "alice", "activity"));
        const c = ended(asks.ask(page("p3"), "alice", "wallet"));
        const d = ended(asks.ask(page("p4"), "bob", "activity"));
        await settle();
        expect(sent.p1).toEqual([{ kind: "dock-signed-ask", session: 77, ask: 1, app: "activity" }]);
        expect(sent.p2).toBeUndefined();
        expect(sent.p3).toEqual([{ kind: "dock-signed-ask", session: 77, ask: 2, app: "wallet" }]);
        expect(sent.p4).toEqual([{ kind: "dock-signed-ask", session: 77, ask: 3, app: "activity" }]);
        expect([a.end, b.end, c.end, d.end]).toEqual([undefined, undefined, undefined, undefined]);
    });
    it("ENDS WHEN THE LINE IS WRITTEN: leave given is `allowed`, a no is `refused`; the dock is told it is over, and everyone who waited is answered", async () => {
        const { asks, sent, page, ended, settle } = made();
        const store = memorySigned();
        const lineOf = (account: string, app: string) => store.reader(CHAIN, account, app);
        const a = ended(asks.ask(page("p1"), "alice", "activity"));
        const b = ended(asks.ask(page("p2"), "alice", "activity"));
        const w = ended(asks.ask(page("p3"), "alice", "wallet"));
        // A change of another app's line ends nothing.
        await store.setReader(CHAIN, "alice", "teams", true);
        await asks.changed(lineOf);
        await settle();
        expect([a.end, b.end, w.end]).toEqual([undefined, undefined, undefined]);
        await store.setReader(CHAIN, "alice", "activity", true);
        await asks.changed(lineOf);
        await settle();
        expect([a.end, b.end, w.end]).toEqual(["allowed", "allowed", undefined]);
        expect(sent.p1?.[1]).toEqual({ kind: "dock-signed-over", session: 77, ask: 1 });
        // "Not now": a line that says no, written after the question was put.
        await store.setReader(CHAIN, "alice", "wallet", false);
        await asks.changed(lineOf);
        await settle();
        expect(w.end).toBe("refused");
        expect(sent.p3?.[1]).toEqual({ kind: "dock-signed-over", session: 77, ask: 2 });
        expect(asks.up()).toEqual([]);
    });
    it("a line that said no BEFORE the question was put does not end it (the person is being asked again)", async () => {
        const { asks, page, ended, settle, set } = made();
        const store = memorySigned();
        await store.setReader(CHAIN, "alice", "activity", false);
        set(Date.now() + ASK_AGAIN_MS);
        const a = ended(asks.ask(page("p1"), "alice", "activity"));
        await asks.changed((account, app) => store.reader(CHAIN, account, app));
        await settle();
        expect(a.end).toBeUndefined();
        // A line that cannot be read ends nothing either.
        await asks.changed(async () => {
            throw new Error("blocked");
        });
        await settle();
        expect(a.end).toBeUndefined();
    });
    it("ENDS AFTER FIVE MINUTES WITH NO ANSWER: over, the dock is told, and no line is written", async () => {
        const { asks, sent, page, ended, settle, pass } = made();
        const a = ended(asks.ask(page("p1"), "alice", "activity"));
        pass(ASK_UP_MS - 1);
        await settle();
        expect(a.end).toBeUndefined();
        pass(1);
        await settle();
        expect(a.end).toBe("over");
        expect(sent.p1).toEqual([
            { kind: "dock-signed-ask", session: 77, ask: 1, app: "activity" },
            { kind: "dock-signed-over", session: 77, ask: 1 },
        ]);
        // The next request is a question of its own.
        ended(asks.ask(page("p1"), "alice", "activity"));
        expect(sent.p1?.[2]).toEqual({ kind: "dock-signed-ask", session: 77, ask: 2, app: "activity" });
    });
    it("ENDS WHEN ITS PAGE'S CHANNEL CLOSES: over, and the dock, which closed it, is not told; another page's question stays", async () => {
        const { asks, sent, page, ended, settle } = made();
        const a = ended(asks.ask(page("p1"), "alice", "activity"));
        const w = ended(asks.ask(page("p2"), "alice", "wallet"));
        asks.closed("p1");
        await settle();
        expect([a.end, w.end]).toEqual(["over", undefined]);
        expect(sent.p1).toEqual([{ kind: "dock-signed-ask", session: 77, ask: 1, app: "activity" }]);
        asks.stop();
        await settle();
        expect(w.end).toBe("over");
        expect(sent.p2?.[1]).toEqual({ kind: "dock-signed-over", session: 77, ask: 2 });
    });
    it("a dock that cannot be told is not waited on", async () => {
        const { asks, ended, settle } = made();
        const a = ended(
            asks.ask(
                {
                    key: "p1",
                    send: () => {
                        throw new Error("the window is gone");
                    },
                },
                "alice",
                "activity",
            ),
        );
        await settle();
        expect(a.end).toBe("over");
        expect(asks.up()).toEqual([]);
    });
});

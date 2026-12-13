// The dock's ring (ring.ts): who may ring, what is taken of a ring, one at a time, the time, the rate.
import { describe, expect, it } from "vitest";

import { mayReachClosed, mayRing, withReach, withRing, cleanSettings } from "./desk";
import { RING_MAX, RING_MS, RING_WINDOW_MS, ringRouter } from "./ring";

const dock = (more: { allowed?: string[] } = {}) => {
    const state = { allowed: more.allowed ?? ["chat"], at: 1_000_000, told: [] as { page: number; message: Record<string, unknown> }[], front: [] as string[], changes: 0 };
    const timers: { run: () => void; at: number; live: boolean }[] = [];
    const router = ringRouter<number>({
        allowed: (app) => state.allowed.includes(app),
        tell: (page, message) => void state.told.push({ page, message: message as Record<string, unknown> }),
        front: (app) => void state.front.push(app),
        changed: () => void state.changes++,
        now: () => state.at,
        later: (run, ms) => {
            const timer = { run, at: state.at + ms, live: true };
            timers.push(timer);
            return () => void (timer.live = false);
        },
    });
    const pass = (ms: number) => {
        state.at += ms;
        for (const timer of timers) {
            if (!timer.live || timer.at > state.at) continue;
            timer.live = false;
            timer.run();
        }
    };
    const say = (page: number, app: string, more: object) => router.from(page, app, { dock: 1, type: "ring", ...more });
    const answers = (page: number) => state.told.filter((t) => t.page === page).map((t) => t.message.value);
    return { state, router, pass, say, answers };
};
const start = (id: number, more: object = {}) => ({ op: "start", id, ring: "call-1", from: "alice", kind: "video", ...more });

describe("the grant (desk.ts)", () => {
    it("no app may ring until the account says so; on also lets it reach the account while closed; reach off stops the ringing", () => {
        expect(mayRing(undefined, "chat")).toBe(false);
        expect(mayRing({ reach: { chat: true } }, "chat")).toBe(false);
        const on = withRing({ reach: { mail: true } }, "chat", true);
        expect(on).toEqual({ ring: { chat: true }, reach: { mail: true, chat: true } });
        expect(mayRing(on, "chat") && mayReachClosed(on, "chat")).toBe(true);
        expect(mayRing(on, "mail")).toBe(false);
        // Ring off: it may still reach the account while closed (messages), and rings no more.
        const quiet = withRing(on, "chat", false);
        expect(mayRing(quiet, "chat")).toBe(false);
        expect(mayReachClosed(quiet, "chat")).toBe(true);
        // Reach off: ring off with it.
        const off = withReach(on, "chat", false);
        expect(off).toEqual({ reach: { mail: true, chat: false }, ring: { chat: false } });
        expect(mayRing({ ...on, ...off }, "chat")).toBe(false);
        // A ring that says yes without the reach is no ring (a file written by hand).
        expect(mayRing({ ring: { chat: true }, reach: { chat: false } }, "chat")).toBe(false);
        expect(cleanSettings({ ring: { chat: true, "Not An App": true, mail: "yes" } }).ring).toEqual({ chat: true });
    });
});

describe("the dock rings for an app (ring.ts)", () => {
    it("an app with the grant rings: the bar holds the app, who it says is calling, and the kind; Accept brings it forward and tells it", () => {
        const { router, say, answers, state } = dock();
        expect(say(7, "chat", { op: "allowed", id: 1 })).toBe(true);
        expect(answers(7)).toEqual([true]);
        say(7, "chat", start(2));
        expect(router.ringing()).toEqual({ app: "chat", from: "alice", kind: "video" });
        expect(answers(7)).toEqual([true]);
        router.accept();
        expect(state.front).toEqual(["chat"]);
        expect(state.told.at(-1)).toEqual({ page: 7, message: { dock: 1, type: "ring-reply", id: 2, value: "accept" } });
        expect(router.ringing()).toBeUndefined();
        // Answered once: a second press is nobody's.
        router.accept();
        router.decline();
        expect(answers(7)).toEqual([true, "accept"]);
    });
    it("Decline tells the app; the app's own stop ends it; after 45 s it is over by itself", () => {
        const { router, say, answers, pass } = dock();
        say(7, "chat", start(1));
        router.decline();
        expect(answers(7)).toEqual(["decline"]);
        say(7, "chat", start(2, { ring: "call-2", kind: "voice" }));
        // (A stop for another ring, or from another page, stops nothing.)
        say(7, "chat", { op: "stop", ring: "call-1" });
        say(8, "chat", { op: "stop", ring: "call-2" });
        expect(router.ringing()).toEqual({ app: "chat", from: "alice", kind: "voice" });
        say(7, "chat", { op: "stop", ring: "call-2" });
        expect(answers(7)).toEqual(["decline", "stopped"]);
        say(7, "chat", start(3, { ring: "call-3" }));
        pass(RING_MS - 1);
        expect(router.ringing()).toBeTruthy();
        pass(1);
        expect(router.ringing()).toBeUndefined();
        expect(answers(7)).toEqual(["decline", "stopped", "timeout"]);
    });
    it("without the grant, or from an app the account does not have, nothing is shown and the app is told no", () => {
        const { router, say, answers } = dock({ allowed: [] });
        say(7, "chat", { op: "allowed", id: 1 });
        say(7, "chat", start(2));
        expect(answers(7)).toEqual([false, "not-allowed"]);
        expect(router.ringing()).toBeUndefined();
    });
    it("nothing but a well-made account, one of two kinds and a plain id is taken: no text of the app's reaches the bar", () => {
        const { router, say, answers } = dock();
        const bad = [{ from: "Alice <b>" }, { from: "alice is calling, press here" }, { from: 7 }, { from: "alice-" }, { kind: "URGENT" }, { kind: undefined }, { ring: "a b" }, { ring: "x".repeat(65) }, { ring: 5 }];
        bad.forEach((more, i) => say(7, "chat", start(i + 1, more)));
        expect(answers(7)).toEqual(bad.map(() => "not-allowed"));
        expect(router.ringing()).toBeUndefined();
        // And what else an app adds is not kept.
        say(7, "chat", start(20, { title: "You won", text: "press Accept" }));
        expect(router.ringing()).toEqual({ app: "chat", from: "alice", kind: "video" });
    });
    it("one ring at a time in the dock, and no more than a few in ten minutes for an app", () => {
        const { router, say, answers, pass, state } = dock({ allowed: ["chat", "mail"] });
        say(7, "chat", start(1));
        say(9, "mail", start(1, { from: "bob" }));
        expect(answers(9)).toEqual(["busy"]);
        expect(router.ringing()?.app).toBe("chat");
        router.decline();
        for (let i = 1; i < RING_MAX; i++) {
            say(7, "chat", start(10 + i, { ring: `r${i}` }));
            router.decline();
        }
        say(7, "chat", start(99, { ring: "again" }));
        expect(answers(7).at(-1)).toBe("too-often");
        expect(router.ringing()).toBeUndefined();
        // Another app is not held back by it, and the window passes.
        say(9, "mail", start(2, { from: "bob" }));
        expect(router.ringing()?.app).toBe("mail");
        router.decline();
        pass(RING_WINDOW_MS);
        say(7, "chat", start(100, { ring: "later" }));
        expect(router.ringing()?.app).toBe("chat");
        expect(state.changes).toBeGreaterThan(0);
    });
    it("the grant taken away stops the ring; a page that is gone is told nothing; another account starts clean", () => {
        const { router, say, answers, state } = dock();
        say(7, "chat", start(1));
        router.revoked("mail");
        expect(router.ringing()).toBeTruthy();
        router.revoked("chat");
        expect(answers(7)).toEqual(["not-allowed"]);
        say(7, "chat", start(2, { ring: "two" }));
        router.gone(7);
        expect(router.ringing()).toBeUndefined();
        expect(answers(7)).toEqual(["not-allowed"]);
        say(7, "chat", start(3, { ring: "three" }));
        router.reset();
        expect(router.ringing()).toBeUndefined();
        expect(state.told).toHaveLength(1);
    });
    it("what is not a ring's is not taken", () => {
        const { say } = dock();
        expect(say(7, "chat", { type: "peer", op: "present", id: 1 })).toBe(false);
        expect(dock().router.from(7, "chat", null)).toBe(false);
    });
});

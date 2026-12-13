// The dock's ring (ring.ts): who may ring, what is taken of a ring, one at a time, the time, the rate.
import { describe, expect, it } from "vitest";

import { frameAllow, withdrawnOf, withdrawnSaid, grantsOf, keepRemoved, keptRemoved, mayReachClosed, mayRing, mayUseMedia, removedNow, withReach, withRing, cleanSettings } from "./desk";
import { RING_MAX, RING_MAX_FROM, RING_MS, RING_OFF_SAID, RING_WINDOW_MS, pressHold, ringRouter, ringSaid, ringTitle } from "./ring";

const dock = (more: { allowed?: string[] } = {}) => {
    const state = { allowed: more.allowed ?? ["chat"], shown: [] as number[], at: 1_000_000, told: [] as { page: number; message: Record<string, unknown> }[], front: [] as string[], changes: 0 };
    const timers: { run: () => void; at: number; live: boolean }[] = [];
    const router = ringRouter<number>({
        allowed: (app) => state.allowed.includes(app),
        shown: (page) => state.shown.includes(page),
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

describe("an app taken out of the dock (desk.ts grantsOf)", () => {
    it("its grants are dropped with the person's next change, and the others stay as they are", () => {
        const has = (app: string) => app === "chat";
        expect(grantsOf({ ring: { chat: true, gone: true }, reach: { chat: true, gone: true }, media: { gone: true } }, has)).toEqual({ ring: { chat: true }, reach: { chat: true }, media: {} });
        // (Nothing to drop: nothing is said, so nothing more is written.)
        expect(grantsOf({ ring: { chat: true }, reach: { chat: false } }, has)).toEqual({});
        expect(grantsOf(undefined, has)).toEqual({});
        // The press that follows writes both: what was dropped, and what was pressed.
        const got = { ring: { gone: true }, reach: { gone: true, chat: false } };
        const drop = grantsOf(got, has);
        const written = { ...drop, ...withRing({ ...got, ...drop }, "chat", true) };
        expect(written).toEqual({ ring: { chat: true }, reach: { chat: true } });
        expect(mayRing(written, "gone")).toBe(false);
    });
});

describe("a grant holds only for an app in the dock now, where it is USED (desk.ts)", () => {
    type Grants = { ring?: Record<string, boolean>; reach?: Record<string, boolean>; media?: Record<string, boolean> };
    const file: Grants = { ring: { chat: true, gone: true }, reach: { chat: true, gone: true }, media: { chat: true, gone: true } };
    /** The settings as a use reads them: main.ts `grants()`. */
    const read = (settings: Grants, has: (app: string) => boolean): Grants => ({ ...settings, ...grantsOf(settings, has) });
    it("an app taken out of the dock has nothing, whatever the file still says: not the ring, not reach, not the camera and microphone of a frame opened by address", () => {
        const now = read(file, (app) => app === "chat");
        expect([mayRing(now, "gone"), mayReachClosed(now, "gone"), mayUseMedia(now, "gone")]).toEqual([false, false, false]);
        expect(frameAllow(now, "gone")).toBe("clipboard-write");
        // An app that is in the dock keeps what it was given.
        expect([mayRing(now, "chat"), mayReachClosed(now, "chat"), mayUseMedia(now, "chat")]).toEqual([true, true, true]);
        expect(frameAllow(now, "chat")).toBe("clipboard-write; camera; microphone");
    });
    it("PUT BACK, an app starts with no grants: the device remembers it was taken out until its entries are gone from the settings", () => {
        // The store says the dock without it: remembered.
        let removed = removedNow([], file, (app) => app === "chat");
        expect(removed).toEqual(["gone"]);
        // Put back: in the dock again, and still remembered (its entries are still in the file).
        const back = () => true;
        removed = removedNow(removed, file, back);
        expect(removed).toEqual(["gone"]);
        const has = (app: string) => back() && !removed.includes(app);
        const now = read(file, has);
        expect([mayRing(now, "gone"), mayReachClosed(now, "gone"), mayUseMedia(now, "gone")]).toEqual([false, false, false]);
        // The person's next change in Settings drops its entries (here they turn the ring on for it: their word, now).
        const drop = grantsOf(file, has);
        const written = { ...file, ...drop, ...withRing({ ...file, ...drop }, "gone", true) };
        expect(written.media).toEqual({ chat: true });
        // (main.ts forgets what it remembered with that write: the entries it stood for are gone.)
        removed = removedNow([], written, back);
        expect(removed).toEqual([]);
        expect(mayRing(read(written, (app) => back() && !removed.includes(app)), "gone")).toBe(true);
        expect(mayUseMedia(read(written, () => true), "gone")).toBe(false);
    });
    it("taking an app out of the dock withdraws what it has, named as it is; an app that has nothing is said nothing of, and nothing is written for it", () => {
        expect(withdrawnOf(file, "gone")).toEqual(["ringing you", "reaching you while it is closed", "the camera and microphone"]);
        expect(withdrawnOf({ ring: { gone: false }, reach: { gone: true } }, "gone")).toEqual(["reaching you while it is closed"]);
        expect(withdrawnOf({ ring: { gone: false }, reach: { gone: false }, media: {} }, "gone")).toEqual([]);
        expect(withdrawnOf(undefined, "gone")).toEqual([]);
        expect(withdrawnSaid(["ringing you", "the camera and microphone"])).toBe(" also withdrew what you allowed it: ringing you, the camera and microphone.");
        // What is written then: the settings without its entries, the others' as they were.
        const has = (app: string) => app === "chat";
        expect({ ...file, ...grantsOf(file, has) }).toEqual({ ring: { chat: true }, reach: { chat: true }, media: { chat: true } });
    });
    it("nothing is remembered before the store has said the dock, and an app with no entry is never remembered", () => {
        expect(removedNow([], file)).toEqual([]);
        expect(removedNow(["gone", "never"], file)).toEqual(["gone"]);
        expect(removedNow([], { ring: {}, reach: {} }, () => false)).toEqual([]);
        // Entries dropped by a write (here or on another device): forgotten.
        expect(removedNow(["gone"], { ring: { chat: true } }, () => true)).toEqual([]);
    });
    it("what is remembered is kept on the device by account, and read back clean", () => {
        let text = keepRemoved(null, "alice", ["gone"]);
        text = keepRemoved(text, "bob", ["mail"]);
        expect(keptRemoved(text, "alice")).toEqual(["gone"]);
        expect(keptRemoved(keepRemoved(text, "alice", []), "alice")).toEqual([]);
        expect(keptRemoved(keepRemoved(text, "alice", []), "bob")).toEqual(["mail"]);
        expect(keptRemoved("not json", "alice")).toEqual([]);
        expect(keptRemoved(JSON.stringify({ alice: ["ok", 7, "Not An App!"] }), "alice")).toEqual(["ok"]);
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
            say(7, "chat", start(10 + i, { ring: `r${i}`, from: `caller${i}` }));
            expect(router.ringing()?.from).toBe(`caller${i}`);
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
    it("one caller cannot use up what the app is given: a few rings for one account in ten minutes, and the others still ring", () => {
        const { router, say, answers, pass } = dock();
        for (let i = 0; i < RING_MAX_FROM; i++) {
            say(7, "chat", start(i, { ring: `m${i}`, from: "mallory" }));
            expect(router.ringing()?.from).toBe("mallory");
            router.decline();
        }
        say(7, "chat", start(50, { ring: "m-again", from: "mallory" }));
        expect(answers(7).at(-1)).toBe("too-often");
        expect(router.ringing()).toBeUndefined();
        // (A ring that was refused does not count against anybody.)
        for (let i = 0; i < RING_MAX - RING_MAX_FROM; i++) {
            say(7, "chat", start(60 + i, { ring: `o${i}`, from: i % 2 ? "bob" : "carol" }));
            expect(router.ringing()).toBeTruthy();
            router.decline();
        }
        // The app's own limit still holds for everybody together.
        say(7, "chat", start(70, { ring: "dave", from: "dave" }));
        expect(answers(7).at(-1)).toBe("too-often");
        pass(RING_WINDOW_MS);
        say(7, "chat", start(71, { ring: "m-later", from: "mallory" }));
        expect(router.ringing()?.from).toBe("mallory");
    });
    it("a page that is shown rings for itself: the dock puts no bar over it", () => {
        const { router, say, answers, state } = dock();
        state.shown = [7];
        say(7, "chat", start(1));
        expect(answers(7)).toEqual(["not-allowed"]);
        expect(router.ringing()).toBeUndefined();
        state.shown = [];
        say(7, "chat", start(2, { ring: "two" }));
        expect(router.ringing()?.app).toBe("chat");
    });
    it("an approval page rings for nothing, whatever app it is of, and cannot stop another page's ring", () => {
        const { router, say, answers } = dock();
        expect(router.from(8, "chat", { dock: 1, type: "ring", op: "allowed", id: 1 }, true)).toBe(true);
        expect(router.from(8, "chat", { dock: 1, type: "ring", ...start(2) }, true)).toBe(true);
        expect(answers(8)).toEqual([false, "not-allowed"]);
        expect(router.ringing()).toBeUndefined();
        say(7, "chat", start(3));
        router.from(8, "chat", { dock: 1, type: "ring", op: "stop", ring: "call-1" }, true);
        expect(router.ringing()?.app).toBe("chat");
    });
    it("the tab's title and the bar name the app first: that somebody is calling is the app's word", () => {
        expect(ringTitle({ app: "chat", from: "alice" })).toBe("@chat: @alice is calling");
        expect(ringSaid("voice")).toBe(" is calling.");
        // (Accept from the dock never turns the camera on: the bar says so for a call with video.)
        expect(ringSaid("video")).toContain("with video. Accept answers without your camera");
        // "Stop ... ringing" leaves the app reaching the account while closed, and says so.
        expect(RING_OFF_SAID).toContain("may no longer ring you");
        expect(RING_OFF_SAID).toContain("may still reach you while it is closed");
        expect(RING_OFF_SAID).toContain("“May ring you” and “May reach you when closed”");
    });
    it("no press is taken for a moment after what an app timed came up", () => {
        let at = 5_000;
        const hold = pressHold(1200, () => at);
        expect(hold.holds()).toBe(false);
        hold.start();
        expect(hold.holds()).toBe(true);
        at += 1199;
        expect(hold.holds()).toBe(true);
        at += 1;
        expect(hold.holds()).toBe(false);
        hold.start();
        hold.end();
        expect(hold.holds()).toBe(false);
    });
    it("what is not a ring's is not taken", () => {
        const { say } = dock();
        expect(say(7, "chat", { type: "peer", op: "present", id: 1 })).toBe(false);
        expect(dock().router.from(7, "chat", null)).toBe(false);
    });
});

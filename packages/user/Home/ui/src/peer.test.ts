// The dock as the router and the witness of the app (./peer.ts), without a browser and without a node: the pages
// are numbers, the node is a few lines that do what x-intro does (what (A, app) sent goes to the connections of
// (B, app)), and the clock is the test's.
import { describe, expect, it } from "vitest";

import type { Delivery, Link } from "./intro-link";
import { KIND, MAX_BLOB, type Status } from "./intro-wire";
import { ANSWER_MS, ASK_MS, HOLD_MAX, HOLD_MS, REQUESTS_PER_SENDER, REQUEST_WINDOW_MS, peerRouter } from "./peer";

const bytes = (text: string) => new TextEncoder().encode(text);
const text = (data: unknown) => new TextDecoder().decode(data as Uint8Array);
const settle = async () => {
    for (let i = 0; i < 12; ++i) await Promise.resolve();
};

/** A clock and its timers, the test's own. */
const clock = () => {
    let now = 1_000_000;
    let timers: { at: number; run(): void }[] = [];
    return {
        now: () => now,
        later: (run: () => void, ms: number) => {
            const timer = { at: now + ms, run };
            timers.push(timer);
            return () => void (timers = timers.filter((t) => t !== timer));
        },
        pass: (ms: number) => {
            now += ms;
            const due = timers.filter((t) => t.at <= now);
            timers = timers.filter((t) => t.at > now);
            for (const t of due) t.run();
        },
    };
};

/** What x-intro does, in a few lines: connections that are present for labels, and blobs passed between them. */
const node = () => {
    const sockets: { account: string; labels: string[]; delivery(d: Delivery): void }[] = [];
    const sent: { from: string; to: string; app: string; kind: number; data: Uint8Array }[] = [];
    return {
        sent,
        sockets,
        link: (account: string, delivery: (d: Delivery) => void): Link => {
            const mine = { account, labels: [] as string[], delivery };
            sockets.push(mine);
            return {
                cost: { sent: 0, received: 0, messagesOut: 0, messagesIn: 0, opened: 1 },
                labels: (apps) => void (mine.labels = apps),
                send: async (to, app, kind, data): Promise<Status> => {
                    if (!mine.labels.includes(app)) return "not-present";
                    sent.push({ from: account, to, app, kind, data });
                    for (const other of sockets) if (other !== mine && other.account === to && other.labels.includes(app)) other.delivery({ type: "delivery", from: account, app, kind, data });
                    return "accepted";
                },
                close: () => void sockets.splice(sockets.indexOf(mine), 1),
            };
        },
    };
};

/** One account's dock: its router, what its pages were told, what it woke. */
const dockOf = (account: string, net: ReturnType<typeof node>, time: ReturnType<typeof clock>, more: { contacts?: string[]; reach?: string[]; apps?: string[]; providers?: Record<string, string> } = {}) => {
    // (What a page is told is read as the test names it: a message of any shape.)
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const told: { page: number; message: any }[] = [];
    const woke: string[] = [];
    const state = { who: account as string | null, contacts: more.contacts ?? [], reach: more.reach ?? [], apps: more.apps ?? ["chat", "mailapp", "otherapp"], changes: 0, foreign: [] as (string | undefined)[] };
    let n = 0;
    const router = peerRouter({
        who: () => state.who,
        tell: (page, message) => told.push({ page, message }),
        serves: (app) => state.apps.includes(app),
        reachClosed: () => state.reach.filter((app) => state.apps.includes(app)),
        isContact: async (other) => state.contacts.includes(other),
        providerOf: async (other) => more.providers?.[other],
        link: (provider, delivery) => {
            state.foreign.push(provider);
            if (provider !== undefined) return { cost: { sent: 0, received: 0, messagesOut: 0, messagesIn: 0, opened: 0 }, labels: () => undefined, send: () => Promise.reject(new Error("no ticket for the node's introducer")), close: () => undefined };
            return net.link(account, delivery);
        },
        wake: (app) => woke.push(app),
        changed: () => void state.changes++,
        now: time.now,
        later: time.later,
        random: (size) => new Uint8Array(size).fill(++n),
    });
    const say = (page: number, app: string, message: object) => router.from(page, app, { dock: 1, type: "peer", ...message });
    const replies = (page: number) => told.filter((t) => t.page === page && t.message.type === "peer-reply").map((t) => t.message);
    const got = (page: number) => told.filter((t) => t.page === page && t.message.type === "peer-message").map((t) => ({ from: t.message.from, text: text(t.message.data) }));
    return { router, told, woke, state, say, replies, got };
};

const pair = (more: { alice?: Parameters<typeof dockOf>[3]; bob?: Parameters<typeof dockOf>[3] } = {}) => {
    const time = clock();
    const net = node();
    const alice = dockOf("alice", net, time, { contacts: ["bob"], ...more.alice });
    const bob = dockOf("bob", net, time, { contacts: ["alice"], ...more.bob });
    return { time, net, alice, bob };
};

describe("which app a page speaks for", () => {
    it("is the frame the dock made, never anything the page said: a page of X cannot send as Y", async () => {
        const { net, alice, bob } = pair();
        bob.say(1, "chat", { op: "present", id: 1 });
        bob.say(2, "otherapp", { op: "present", id: 1 });
        alice.say(1, "mailapp", { op: "present", id: 1 });
        alice.say(2, "chat", { op: "present", id: 1 });
        // A page of `mailapp` names every app it can think of, every way it can.
        alice.say(1, "mailapp", { op: "send", id: 2, account: "bob", data: bytes("forged"), app: "chat", view: "chat", service: "chat", from: "chat", label: "chat", to: "bob@chat" });
        await settle();
        expect(net.sent.map((s) => s.app)).toEqual(["mailapp"]);
        expect(bob.got(1)).toEqual([]);
        expect(bob.got(2)).toEqual([]);
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 2, ok: true });
        // And an account named with an app in it is not an account.
        alice.say(1, "mailapp", { op: "send", id: 3, account: "bob@chat", data: bytes("x") });
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 3, ok: false, code: "bad-arguments" });
    });

    it("hands a blob for app Y to Y's pages that are present, and to no other page", async () => {
        const { alice, bob } = pair();
        bob.say(1, "chat", { op: "present", id: 1 });
        bob.say(2, "otherapp", { op: "present", id: 1 });
        bob.say(3, "chat", { op: "hello-not-present", id: 1 });
        alice.say(7, "chat", { op: "present", id: 1 });
        alice.say(7, "chat", { op: "send", id: 2, account: "bob", data: bytes("offer") });
        await settle();
        expect(bob.got(1)).toEqual([{ from: "alice", text: "offer" }]);
        expect(bob.got(2)).toEqual([]);
        expect(bob.got(3)).toEqual([]);
        // And the answer comes back to alice's chat page, named by the node.
        bob.say(1, "chat", { op: "send", id: 2, account: "alice", data: bytes("answer") });
        await settle();
        expect(alice.got(7)).toEqual([{ from: "bob", text: "answer" }]);
    });

    it("says nothing to a page of an app the dock does not serve, and takes nothing from one", async () => {
        const { net, alice } = pair();
        expect(alice.say(1, "strayapp", { op: "present", id: 1 })).toBe(true);
        alice.say(1, "strayapp", { op: "send", id: 2, account: "bob", data: bytes("x") });
        await settle();
        expect(alice.told).toEqual([]);
        expect(net.sockets).toEqual([]);
    });

    it("leaves every other message of a page alone", () => {
        const { alice } = pair();
        expect(alice.router.from(1, "chat", { dock: 1, type: "route", path: "/" })).toBe(false);
        expect(alice.router.from(1, "chat", { type: "peer", op: "present", id: 1 })).toBe(false);
        expect(alice.router.from(1, "chat", null)).toBe(false);
    });

    it("a page must say it is present before it sends; a page that left is sent nothing more", async () => {
        const { alice, bob } = pair();
        alice.say(1, "chat", { op: "send", id: 1, account: "bob", data: bytes("x") });
        expect(alice.replies(1)).toEqual([{ dock: 1, type: "peer-reply", id: 1, ok: false, code: "unavailable", message: "this page has not said it is present" }]);
        bob.say(1, "chat", { op: "present", id: 1 });
        bob.say(4, "chat", { op: "present", id: 1 });
        bob.router.gone(4);
        alice.say(1, "chat", { op: "present", id: 2 });
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: bytes("x") });
        await settle();
        expect(bob.got(1)).toHaveLength(1);
        expect(bob.got(4)).toEqual([]);
        bob.say(1, "chat", { op: "absent" });
        alice.say(1, "chat", { op: "send", id: 4, account: "bob", data: bytes("y") });
        await settle();
        expect(bob.got(1)).toHaveLength(1);
    });

    it("refuses what is not bytes and what is too large, and is present at the node only for apps with a page or the setting", async () => {
        const { net, alice } = pair({ alice: { reach: ["chat"] } });
        alice.router.sync();
        expect(net.sockets[0].labels).toEqual(["chat"]);
        alice.say(1, "mailapp", { op: "present", id: 1 });
        expect(net.sockets[0].labels).toEqual(["chat", "mailapp"]);
        alice.say(1, "mailapp", { op: "send", id: 2, account: "bob", data: "text" });
        alice.say(1, "mailapp", { op: "send", id: 3, account: "bob", data: new Uint8Array(MAX_BLOB + 1) });
        expect(alice.replies(1).slice(1).map((r) => r.code)).toEqual(["bad-arguments", "too-large"]);
        alice.router.gone(1);
        expect(net.sockets[0].labels).toEqual(["chat"]);
        expect(alice.router.seen()).toEqual(["mailapp"]);
    });
});

describe("who may reach the account", () => {
    it("a contact's blob is handed on; a stranger's is a request: three an hour, then dropped, and the stranger is told the same", async () => {
        const { time, alice, bob } = pair({ bob: { contacts: [] } });
        bob.say(1, "chat", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "present", id: 1 });
        for (let id = 2; id < 2 + REQUESTS_PER_SENDER + 2; ++id) alice.say(1, "chat", { op: "send", id, account: "bob", data: bytes(`r${id}`) });
        await settle();
        expect(bob.got(1).map((g) => g.text)).toEqual(["r2", "r3", "r4"]);
        expect(alice.replies(1).every((r) => r.ok === true)).toBe(true);
        time.pass(REQUEST_WINDOW_MS + 1);
        alice.say(1, "chat", { op: "send", id: 20, account: "bob", data: bytes("next hour") });
        await settle();
        expect(bob.got(1).at(-1)?.text).toBe("next hour");
        // Once the stranger is a contact, nothing is counted.
        bob.state.contacts = ["alice"];
        bob.router.contactsChanged();
        for (let id = 30; id < 40; ++id) alice.say(1, "chat", { op: "send", id, account: "bob", data: bytes("c") });
        await settle();
        expect(bob.got(1).filter((g) => g.text === "c")).toHaveLength(10);
    });

    it("an answer to what this account's app just sent is not a request", async () => {
        const { time, alice, bob } = pair({ alice: { contacts: [] } });
        alice.say(1, "chat", { op: "present", id: 1 });
        bob.say(1, "chat", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("offer") });
        await settle();
        for (let id = 2; id < 12; ++id) bob.say(1, "chat", { op: "send", id, account: "alice", data: bytes("answer") });
        await settle();
        expect(alice.got(1)).toHaveLength(10);
        // Long after, bob is a stranger again: three, and no more.
        time.pass(ANSWER_MS + 1);
        for (let id = 20; id < 30; ++id) bob.say(1, "chat", { op: "send", id, account: "alice", data: bytes("later") });
        await settle();
        expect(alice.got(1).filter((g) => g.text === "later")).toHaveLength(REQUESTS_PER_SENDER);
    });

    it("presence is said only to a contact, only for an app that is reachable, and says nothing of another app", async () => {
        const { time, alice, bob } = pair({ bob: { contacts: ["alice"] } });
        alice.say(1, "chat", { op: "present", id: 1 });
        alice.say(2, "otherapp", { op: "present", id: 1 });
        bob.say(1, "chat", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "is-present", id: 2, account: "bob" });
        await settle();
        expect(alice.replies(1).at(-1)).toEqual({ dock: 1, type: "peer-reply", id: 2, ok: true, value: true });
        // Bob has no page of `otherapp`: the same question from alice's `otherapp` page gets no yes.
        alice.say(2, "otherapp", { op: "is-present", id: 2, account: "bob" });
        await settle();
        expect(alice.replies(2)).toHaveLength(1);
        time.pass(ASK_MS);
        expect(alice.replies(2).at(-1)).toEqual({ dock: 1, type: "peer-reply", id: 2, ok: true, value: false });
        // Bob drops alice from his contacts: she is told what she would be told if he were away.
        bob.state.contacts = [];
        bob.router.contactsChanged();
        alice.say(1, "chat", { op: "is-present", id: 3, account: "bob" });
        await settle();
        time.pass(ASK_MS);
        expect(alice.replies(1).at(-1)).toEqual({ dock: 1, type: "peer-reply", id: 3, ok: true, value: false });
        // And nobody at all: the same.
        alice.say(1, "chat", { op: "is-present", id: 4, account: "carol" });
        await settle();
        time.pass(ASK_MS);
        expect(alice.replies(1).at(-1)).toEqual({ dock: 1, type: "peer-reply", id: 4, ok: true, value: false });
    });

    it("a yes that was not asked for, or that carries another question's number, is nobody's answer", async () => {
        const { net, time, alice, bob } = pair();
        alice.say(1, "chat", { op: "present", id: 1 });
        bob.say(1, "chat", { op: "present", id: 1 });
        bob.state.contacts = [];
        alice.say(1, "chat", { op: "is-present", id: 2, account: "bob" });
        await settle();
        // Carol, and bob himself with a made-up number, say "yes" to alice's chat label.
        const alices = net.sockets.find((s) => s.account === "alice")!;
        alices.delivery({ type: "delivery", from: "carol", app: "chat", kind: KIND.here, data: new Uint8Array(8).fill(1) });
        alices.delivery({ type: "delivery", from: "bob", app: "chat", kind: KIND.here, data: new Uint8Array(8).fill(99) });
        alices.delivery({ type: "delivery", from: "bob", app: "otherapp", kind: KIND.here, data: new Uint8Array(8).fill(1) });
        expect(alice.replies(1)).toHaveLength(1);
        time.pass(ASK_MS);
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 2, value: false });
    });
});

describe("an app that is not open", () => {
    it("with the setting: the blob is held, the dock says who and which app, the page is woken, and gets it when it says present", async () => {
        const { alice, bob } = pair({ bob: { reach: ["chat"] } });
        bob.router.sync();
        alice.say(1, "chat", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("ring") });
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: bytes("ring again") });
        await settle();
        expect(bob.router.held()).toEqual([{ app: "chat", from: "alice", count: 2 }]);
        expect(bob.woke).toEqual(["chat", "chat"]);
        expect(bob.told).toEqual([]);
        // The page the dock loaded says it is present: what was held is its, in order, and the dock's bar is clear.
        bob.say(5, "chat", { op: "present", id: 1 });
        expect(bob.got(5).map((g) => g.text)).toEqual(["ring", "ring again"]);
        expect(bob.router.held()).toEqual([]);
        expect(bob.told[0].message).toMatchObject({ type: "peer-reply", id: 1, ok: true });
    });

    it("is handed to no other app's page, and is let go after a minute or when the person says so", async () => {
        const { time, alice, bob } = pair({ bob: { reach: ["chat"] } });
        bob.router.sync();
        bob.say(2, "otherapp", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("ring") });
        await settle();
        expect(bob.got(2)).toEqual([]);
        expect(bob.router.held()).toHaveLength(1);
        time.pass(HOLD_MS);
        expect(bob.router.held()).toEqual([]);
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: bytes("ring") });
        await settle();
        bob.router.dismiss("chat");
        expect(bob.router.held()).toEqual([]);
        bob.say(5, "chat", { op: "present", id: 1 });
        expect(bob.got(5)).toEqual([]);
    });

    it("without the setting the dock is not present for the app, and a blob that came anyway is dropped", async () => {
        const { net, alice, bob } = pair({ bob: { reach: [] } });
        bob.router.sync();
        expect(net.sockets.filter((s) => s.account === "bob")).toEqual([]);
        bob.say(2, "otherapp", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("ring") });
        await settle();
        net.sockets.find((s) => s.account === "bob")!.delivery({ type: "delivery", from: "alice", app: "chat", kind: KIND.blob, data: bytes("anyway") });
        await settle();
        expect(bob.router.held()).toEqual([]);
        expect(bob.woke).toEqual([]);
        expect(bob.got(2)).toEqual([]);
    });

    it("holds no more than a few", async () => {
        const { alice, bob } = pair({ bob: { reach: ["chat"], contacts: ["alice"] } });
        bob.router.sync();
        alice.say(1, "chat", { op: "present", id: 1 });
        for (let id = 2; id < 2 + HOLD_MAX + 4; ++id) alice.say(1, "chat", { op: "send", id, account: "bob", data: bytes("x") });
        await settle();
        expect(bob.router.held()).toEqual([{ app: "chat", from: "alice", count: HOLD_MAX }]);
    });
});

describe("accounts and providers", () => {
    it("when the account changes every connection is closed and nothing held is kept", async () => {
        const { net, alice, bob } = pair({ bob: { reach: ["chat"] } });
        bob.router.sync();
        alice.say(1, "chat", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("ring") });
        await settle();
        expect(bob.router.held()).toHaveLength(1);
        bob.router.reset();
        expect(bob.router.held()).toEqual([]);
        expect(net.sockets.filter((s) => s.account === "bob")).toEqual([]);
        bob.state.who = null;
        bob.say(1, "chat", { op: "present", id: 1 });
        expect(bob.replies(1).at(-1)).toMatchObject({ ok: false, code: "signed-out" });
    });

    it("an account whose profile names another node is asked for THERE, and where that cannot be reached the page is told so", async () => {
        const { net, alice } = pair({ alice: { providers: { dave: "https://other.example" } } });
        alice.say(1, "chat", { op: "present", id: 1 });
        alice.say(1, "chat", { op: "send", id: 2, account: "dave", data: bytes("x") });
        await settle();
        expect(alice.state.foreign).toEqual([undefined, "https://other.example"]);
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 2, ok: false, code: "unreachable" });
        // Nothing for dave went to this node.
        expect(net.sent).toEqual([]);
    });
});

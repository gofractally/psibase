// The dock as the router and the witness of the app (./peer.ts), without a browser and without a node: the pages
// are numbers, the node is a few lines that do what x-intro does (what (A, app) sent goes to the connections of
// (B, app)), and the clock is the test's.
import { describe, expect, it } from "vitest";

import { hooksLive } from "./hooks-live";
import type { Delivery, Link } from "./intro-link";
import { KIND, MAX_BLOB, type Status } from "./intro-wire";
import { CALL_MS } from "./peer-calls";
import { type Published, type SchemaCheck, schemaCheck } from "./peer-schema";
import { MessageEnvelope, MessageSchema, schemaCodec } from "./peer-schema-codec";
import type { Live } from "./hooks";
import { ANSWER_MS, ASK_MS, HOLD_MAX, HOLD_MS, REQUESTS_PER_SENDER, REQUEST_WINDOW_MS, WATCHED_ACCOUNTS, peerRouter } from "./peer";
import { type HostRelay, hostRelayOf } from "./host-relay";
import { Ice, iceOf } from "./host-relay-codec";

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

/** The addresses the played host's relay has, and what its record comes to for an account that asked at `at`: good for an hour. */
const ICE_MS = 3_600_000;
const RELAY = ["stun:turn.host.example:3478", "turn:turn.host.example:3478?transport=udp"];
const relayed = (account: string, at: number) => ({ stun: [RELAY[0]], turn: [{ urls: [RELAY[1]], username: `${(at + ICE_MS) / 1000}:${account}.home`, credential: "cGFzc3dvcmQ=", expires: (at + ICE_MS) / 1000 }] });

/** What x-intro does, in a few lines: connections that are present for labels, and blobs passed between them. */
const node = () => {
    const sockets: { account: string; instance: string; labels: string[]; delivery(d: Delivery): void }[] = [];
    const sent: { from: string; to: string; app: string; kind: number; data: Uint8Array; instance?: string }[] = [];
    let made = 0;
    return {
        sent,
        sockets,
        link: (account: string, delivery: (d: Delivery) => void, opened?: (instance: string) => void): Link => {
            // (As the node does: an instance id for each connection, new each time.)
            const mine = { account, instance: (++made).toString(16).padStart(16, "0"), labels: [] as string[], delivery };
            sockets.push(mine);
            opened?.(mine.instance);
            return {
                cost: { sent: 0, received: 0, messagesOut: 0, messagesIn: 0, opened: 1 },
                labels: (apps) => void (mine.labels = apps),
                send: async (to, app, kind, data, instance): Promise<Status> => {
                    if (!mine.labels.includes(app)) return "not-present";
                    const targets = sockets.filter((other) => other !== mine && other.account === to && other.labels.includes(app) && (instance === undefined || other.instance === instance));
                    if (instance !== undefined && targets.length === 0) return "no-instance";
                    sent.push({ from: account, to, app, kind, data, instance });
                    for (const other of targets) other.delivery({ type: "delivery", from: account, app, kind, data, instance: mine.instance });
                    return "accepted";
                },
                close: () => void sockets.splice(sockets.indexOf(mine), 1),
            };
        },
    };
};

/** One account's dock: its router, what its pages were told, what it woke. */
const dockOf = (account: string, net: ReturnType<typeof node>, time: ReturnType<typeof clock>, more: { contacts?: string[]; reach?: string[]; apps?: string[]; providers?: Record<string, string>; schema?: SchemaCheck; relay?: HostRelay } = {}) => {
    // (What a page is told is read as the test names it: a message of any shape.)
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    const told: { page: number; message: any }[] = [];
    const woke: string[] = [];
    const state = { who: account as string | null, contacts: more.contacts ?? [], reach: more.reach ?? [], apps: more.apps ?? ["chat", "mailapp", "otherapp"], changes: 0, foreign: [] as (string | undefined)[] };
    let n = 0;
    // THE ACCOUNT'S CONTACTS, AS THE DOCK ASKS THEM: the live hooks, with the Contacts plugin's call `contact(account)`
    // answered from the test's list as that plugin answers it (the contact, or none; it names no user);
    // `contactsChanged()` is that plugin telling its event `contacts_changed`, as it does when the list changes.
    const contactsHeard: (() => void)[] = [];
    /** The accounts the Contacts plugin was asked about, in order; `plugin.wait`: its answers come only once the test lets them; `plugin.down`: it cannot be asked. */
    const plugin = { asked: [] as string[], wait: undefined as Promise<void> | undefined, down: false };
    const hooks = hooksLive(() => Promise.reject(new Error("no live query of the dock's is fetched here")));
    hooks.connect({
        // (Nothing the person does in the dock's own UI is done here.)
        intent: () => Promise.reject(new Error("nothing is pressed here")),
        ask: (app, method, args) => {
            if (app !== "contacts" || method !== "contact") return Promise.reject(new Error(`nothing but a contact is asked here: ${app} ${method}`));
            const of = (args as { account: string }).account;
            plugin.asked.push(of);
            const answer = () => (state.contacts.includes(of) ? { account: of, nickname: "", note: "", addedAt: 0, displayName: "", bio: "", picture: "", pictureBlock: 0 } : null);
            return plugin.down ? Promise.reject(new Error("no answer")) : plugin.wait ? plugin.wait.then(answer) : Promise.resolve(answer());
        },
        on: (app, event, handler) => void (app === "contacts" && event === "contacts_changed" && contactsHeard.push(() => handler(undefined, undefined))),
        listen: () => undefined,
        live: () => {
            throw new Error("no live query is opened here");
        },
        // (Nothing of background transactions, or of who may read the record of what was sent, is asked here: the door's part for them answers nothing.)
        backgroundHeard: () => () => undefined,
        backgroundAnswer: () => Promise.resolve({ ok: true }),
        backgroundList: () => () => undefined,
        backgroundSet: () => Promise.resolve({ ok: true }),
        signedHeard: () => () => undefined,
        signedAnswer: () => Promise.resolve({ ok: true }),
        signedList: () => () => undefined,
        signedSet: () => Promise.resolve({ ok: true }),
        signedMissed: () => Promise.resolve({ ok: true, missed: [], more: false }),
        signedTold: () => Promise.resolve({ ok: true }),
    });
    hooks.began(account);
    const contactsChanged = () => contactsHeard.forEach((tell) => tell());
    /** Whether an account is a contact, as watched: which accounts' watches were opened and stopped, in order. */
    const contactsWatched = { opened: [] as string[], stopped: [] as string[] };
    /** Where each account is reached, as watched: which accounts' watches were opened and stopped, in order, and the hand that says an account's provider anew. */
    const provided = { opened: [] as string[], stopped: [] as string[], open: new Map<string, (now: Live<string | null>) => void>() };
    const provider = (other: string, named: string | null) => provided.open.get(other)?.({ pending: false, followed: true, data: named });
    // THE ACCOUNT'S OWN HOST AND ITS RELAY, PLAYED (the host itself, with its refusals: ./host-relay.test.ts): it gives whoever
    // is signed in a credential in the wire's record. `ice.asked`: for whom it was asked, each time; `ice.wait`: its
    // answer comes only once the test lets it.
    const ice = { asked: [] as (string | null)[], wait: undefined as Promise<void> | undefined };
    const relay = hostRelayOf({
        hosts: async () => ["myhost"],
        ask: async () => {
            const asker = state.who;
            ice.asked.push(asker);
            const expires_ms = time.now() + ICE_MS;
            await ice.wait;
            return { status: 200, state: "", body: Ice.encodeChecked({ urls: RELAY, username: `${expires_ms / 1000}:${asker}.home`, credential: "cGFzc3dvcmQ=", expires_ms: BigInt(expires_ms), refresh_ms: 600_000n }) };
        },
        read: async (body) => iceOf(body),
        own: () => ({ stun: [], turn: [] }),
        now: time.now,
        later: time.later,
    });
    const router = peerRouter({
        who: () => state.who,
        tell: (page, message) => told.push({ page, message }),
        serves: (app) => state.apps.includes(app),
        reachClosed: () => state.reach.filter((app) => state.apps.includes(app)),
        isContact: (other) => (onItem) => {
            contactsWatched.opened.push(other);
            const stop = hooks.isContact(other)(onItem);
            return () => {
                contactsWatched.stopped.push(other);
                stop();
            };
        },
        providerOf: (other) => (onItem) => {
            provided.opened.push(other);
            provided.open.set(other, onItem);
            // (As a watch is: once it is stopped it hands nothing, not even the answer that was on its way.)
            let stopped = false;
            const failure = { pending: false, followed: false, error: { reason: "no answer", retry: () => undefined } };
            // ("refused": it cannot even be opened, and says so inside the call that opens it.)
            if (more.providers?.[other] === "refused") onItem(failure);
            else void Promise.resolve().then(() => stopped || onItem(more.providers?.[other] === "unread" ? failure : { pending: false, followed: true, data: more.providers?.[other] ?? null }));
            return () => {
                stopped = true;
                provided.stopped.push(other);
                if (provided.open.get(other) === onItem) provided.open.delete(other);
            };
        },
        // (The routing is what these tests are of: every blob passes. The check itself: ./peer-schema.test.ts, and
        // the two together at the end of this file.)
        schema: more.schema ?? { check: async () => ({ ok: true }), reset: () => undefined },
        relay: more.relay ?? relay,
        link: (provider, delivery, opened) => {
            state.foreign.push(provider);
            if (provider !== undefined) return { cost: { sent: 0, received: 0, messagesOut: 0, messagesIn: 0, opened: 0 }, labels: () => undefined, send: () => Promise.reject(new Error("no ticket for the node's introducer")), close: () => undefined };
            return net.link(account, delivery, opened);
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
    return { router, told, woke, state, say, replies, got, contactsChanged, plugin, contactsWatched, provided, provider, ice };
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
        bob.contactsChanged();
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
        bob.contactsChanged();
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
        alices.delivery({ type: "delivery", from: "carol", app: "chat", kind: KIND.here, data: new Uint8Array(8).fill(1), instance: "00000000000000ee" });
        alices.delivery({ type: "delivery", from: "bob", app: "chat", kind: KIND.here, data: new Uint8Array(8).fill(99), instance: "00000000000000ee" });
        alices.delivery({ type: "delivery", from: "bob", app: "otherapp", kind: KIND.here, data: new Uint8Array(8).fill(1), instance: "00000000000000ee" });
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
        net.sockets.find((s) => s.account === "bob")!.delivery({ type: "delivery", from: "alice", app: "chat", kind: KIND.blob, data: bytes("anyway"), instance: "00000000000000ee" });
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

// THE SERVERS A CONNECTION MAY TRY: the gate is the router's (this file); what the host is asked, when, and what
// its refusals come to: ./host-relay.test.ts.
describe("the servers a connection may try", () => {
    const answer = (id: number, value: unknown) => ({ dock: 1, type: "peer-reply", id, ok: true, value });
    /** (The way to the host and back is longer than a blob's.) */
    const hostAnswered = async () => {
        for (let i = 0; i < 60; ++i) await Promise.resolve();
    };

    it("are handed to the page that asked and to no other, whichever of the dock's apps it is and present or not; the node is told nothing of it", async () => {
        const { net, time, alice } = pair();
        alice.say(1, "chat", { op: "ice-servers", id: 5 });
        await hostAnswered();
        expect(alice.told).toEqual([{ page: 1, message: answer(5, relayed("alice", time.now())) }]);
        // (Another app's page is handed the same: the credential is the account's, and its host is not asked again.)
        alice.say(2, "mailapp", { op: "ice-servers", id: 1 });
        await hostAnswered();
        expect(alice.told.slice(1)).toEqual([{ page: 2, message: answer(1, relayed("alice", time.now())) }]);
        expect(alice.ice.asked).toEqual(["alice"]);
        expect(net.sockets).toEqual([]);
        expect(alice.router.seen()).toEqual([]);
    });

    it("a page of an app the dock does not serve is told nothing, and so is a question without a number: the account's host is asked for neither", async () => {
        const { alice } = pair();
        expect(alice.say(1, "strayapp", { op: "ice-servers", id: 1 })).toBe(true);
        expect(alice.say(2, "chat", { op: "ice-servers" })).toBe(true);
        expect(alice.say(2, "chat", { op: "ice-servers", id: "1" })).toBe(true);
        await hostAnswered();
        expect(alice.told).toEqual([]);
        expect(alice.ice.asked).toEqual([]);
    });

    it("with nobody signed in the page is told `signed-out`, and no host is asked", async () => {
        const { alice } = pair();
        alice.router.reset();
        alice.state.who = null;
        alice.say(1, "chat", { op: "ice-servers", id: 1 });
        await hostAnswered();
        expect(alice.replies(1)).toEqual([{ dock: 1, type: "peer-reply", id: 1, ok: false, code: "signed-out", message: "nobody is signed in" }]);
        expect(alice.ice.asked).toEqual([]);
    });

    it("the account changes while its host is being asked: the page that waited is handed nothing, and the next account's servers are its own", async () => {
        const { time, alice } = pair();
        let open: () => void = () => undefined;
        alice.ice.wait = new Promise<void>((go) => (open = go));
        alice.say(1, "chat", { op: "ice-servers", id: 1 });
        await hostAnswered();
        // Alice signs out and Bob signs in, in this dock, before her host has answered.
        alice.router.reset();
        alice.state.who = "bob";
        alice.ice.wait = undefined;
        open();
        await hostAnswered();
        expect(alice.replies(1)).toEqual([{ dock: 1, type: "peer-reply", id: 1, ok: false, code: "unavailable", message: "the account changed" }]);
        alice.say(1, "chat", { op: "ice-servers", id: 2 });
        await hostAnswered();
        expect(alice.replies(1).at(-1)).toEqual(answer(2, relayed("bob", time.now())));
        expect(alice.ice.asked).toEqual(["alice", "bob"]);
    });

    it("signing out lets go of the credential: the same account, signed in again, has its host asked again", async () => {
        const { alice } = pair();
        alice.say(1, "chat", { op: "ice-servers", id: 1 });
        await hostAnswered();
        alice.say(1, "chat", { op: "ice-servers", id: 2 });
        await hostAnswered();
        expect(alice.ice.asked).toEqual(["alice"]);
        alice.router.reset();
        alice.say(1, "chat", { op: "ice-servers", id: 3 });
        await hostAnswered();
        expect(alice.ice.asked).toEqual(["alice", "alice"]);
    });

    it("servers that could not be worked out are a refusal the page is told, not a question left unanswered", async () => {
        const failing: HostRelay[] = [
            { servers: () => Promise.reject(new Error("no")), reset: () => undefined },
            {
                servers: () => {
                    throw new Error("no");
                },
                reset: () => undefined,
            },
        ];
        for (const relay of failing) {
            const time = clock();
            const alice = dockOf("alice", node(), time, { relay });
            alice.say(1, "chat", { op: "ice-servers", id: 1 });
            await hostAnswered();
            expect(alice.replies(1)).toEqual([{ dock: 1, type: "peer-reply", id: 1, ok: false, code: "unavailable", message: "the servers could not be read" }]);
        }
    });
});

// WHAT THE DOCK KEEPS OF AN ACCOUNT (whether it is a contact, where it is reached): watched while it is used.
describe("what is remembered of an account: its being a contact, and its provider", () => {
    /** Alice asks whether bob is here for chat (bob answers only a contact): what alice's page was told, once the wait is over. */
    const isHere = async (alice: ReturnType<typeof dockOf>, time: ReturnType<typeof clock>, id: number) => {
        alice.say(1, "chat", { op: "is-present", id, account: "bob" });
        await settle();
        time.pass(ASK_MS);
        return alice.replies(1).find((reply) => reply.id === id)?.value;
    };
    const both = (more: Parameters<typeof pair>[0] = {}) => {
        const made = pair(more);
        made.alice.say(1, "chat", { op: "present", id: 1 });
        made.bob.say(1, "chat", { op: "present", id: 1 });
        return made;
    };
    it("a contact's being one is ASKED ONCE for all that comes from them, however long after: NO CLOCK has it asked for anew. THE PLUGIN SAYS ITS LIST CHANGED: what was remembered is let go, and it is asked anew when somebody next needs it", async () => {
        const { time, alice, bob } = both();
        expect([await isHere(alice, time, 2), await isHere(alice, time, 3)]).toEqual([true, true]);
        time.pass(10 * 60_000);
        expect(await isHere(alice, time, 4)).toBe(true);
        expect([bob.plugin.asked, bob.contactsWatched.opened, bob.contactsWatched.stopped]).toEqual([["alice"], ["alice"], []]);
        // (Gone from the list: the plugin says its list changed. Nobody needs the answer yet: let go, and not asked.)
        bob.state.contacts = [];
        bob.contactsChanged();
        await settle();
        expect([bob.plugin.asked, bob.contactsWatched.stopped]).toEqual([["alice"], ["alice"]]);
        expect(await isHere(alice, time, 5)).toBe(false);
        // (And back in it.)
        bob.state.contacts = ["alice"];
        bob.contactsChanged();
        await settle();
        // (The change is heard by the watch there is now, as it was by the first: one question more, and no other.)
        expect([await isHere(alice, time, 6), bob.plugin.asked, bob.contactsWatched.opened, bob.contactsWatched.stopped]).toEqual([true, ["alice", "alice", "alice"], ["alice", "alice", "alice"], ["alice", "alice"]]);
    });
    it("THE CONTACTS CHANGED: what was remembered is let go AT ONCE (not when the new answer comes): whoever was a contact is not answered from memory while the plugin is slow to say", async () => {
        const { time, alice, bob } = both();
        expect(await isHere(alice, time, 2)).toBe(true);
        // The plugin is slow to answer from here on (whoever asks it, and whenever): alice, who was a contact, is not
        // answered from memory between the change and the plugin's next word.
        let answer = () => undefined as void;
        bob.plugin.wait = new Promise<void>((go) => (answer = go));
        bob.state.contacts = [];
        bob.contactsChanged();
        alice.say(1, "chat", { op: "is-present", id: 3, account: "bob" });
        await settle();
        const meanwhile = alice.replies(1).find((reply) => reply.id === 3);
        answer();
        await settle();
        time.pass(ASK_MS);
        expect([meanwhile, alice.replies(1).find((reply) => reply.id === 3)?.value, bob.plugin.asked]).toEqual([undefined, false, ["alice", "alice"]]);
    });
    it("the contacts change WHILE THE FIRST QUESTION IS ON ITS WAY: it is asked again, and whoever waits is answered by what the plugin says after the change", async () => {
        const { time, alice, bob } = both({ bob: { contacts: [] } });
        let answer = () => undefined as void;
        bob.plugin.wait = new Promise<void>((go) => (answer = go));
        alice.say(1, "chat", { op: "is-present", id: 2, account: "bob" });
        await settle();
        expect(bob.plugin.asked).toEqual(["alice"]);
        bob.state.contacts = ["alice"];
        bob.contactsChanged();
        answer();
        await settle();
        expect(alice.replies(1).find((reply) => reply.id === 2)?.value).toBe(true);
        expect(bob.plugin.asked).toEqual(["alice", "alice"]);
        time.pass(ASK_MS);
    });
    it("a Contacts plugin that cannot be asked: nobody is taken for a contact, and what they send is a stranger's (handed on up to the limit, not kept waiting)", async () => {
        const { time, alice, bob } = both();
        bob.plugin.down = true;
        expect(await isHere(alice, time, 2)).toBe(false);
        for (let id = 10; id < 10 + REQUESTS_PER_SENDER + 1; ++id) alice.say(1, "chat", { op: "send", id, account: "bob", data: bytes(`r${id}`) });
        await settle();
        expect(bob.got(1).map((got) => got.text)).toEqual(["r10", "r11", "r12"]);
        // (A failure is not kept, as for where an account is reached: the next thing that needs it asks anew.)
        expect(bob.plugin.asked.length).toBeGreaterThan(1);
        expect(new Set(bob.plugin.asked)).toEqual(new Set(["alice"]));
    });
    it("WHERE AN ACCOUNT IS REACHED IS WATCHED ONCE for all that is sent to it, however long after: NO CLOCK has it asked for anew", async () => {
        const { time, alice } = both();
        for (let id = 2; id < 5; ++id) alice.say(1, "chat", { op: "send", id, account: "bob", data: bytes("x") });
        await settle();
        time.pass(7 * 24 * 3_600_000);
        alice.say(1, "chat", { op: "send", id: 5, account: "bob", data: bytes("x") });
        await settle();
        expect([alice.provided.opened, alice.provided.stopped]).toEqual([["bob"], []]);
    });
    it("WHAT THE WATCH SAYS LATER TAKES THE PLACE of what it said: the next thing sent goes where the account is reached now", async () => {
        const { alice } = both();
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("here") });
        await settle();
        expect(alice.state.foreign).toEqual([undefined]);
        alice.provider("bob", "https://other.example");
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: bytes("there") });
        await settle();
        expect(alice.state.foreign).toEqual([undefined, "https://other.example"]);
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 3, ok: false, code: "unreachable" });
        expect(alice.provided.opened).toEqual(["bob"]);
    });
    it("a provider that could not be read is none (the account is asked for at this node), AND THE FAILURE IS NOT KEPT: its watch is let go, and the next thing sent asks anew", async () => {
        const providers: Record<string, string> = { bob: "unread" };
        const { alice, bob } = both({ alice: { contacts: ["bob"], providers } });
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("x") });
        await settle();
        expect([alice.state.foreign, bob.got(1).map((got) => got.text)]).toEqual([[undefined], ["x"]]);
        expect([alice.provided.opened, alice.provided.stopped]).toEqual([["bob"], ["bob"]]);
        providers.bob = "https://other.example";
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: bytes("y") });
        await settle();
        expect([alice.provided.opened, alice.state.foreign]).toEqual([["bob", "bob"], [undefined, "https://other.example"]]);
        // (And one that cannot even be opened, which says so inside the call that opens it: none, and let go once.)
        providers.carol = "refused";
        alice.say(1, "chat", { op: "send", id: 4, account: "carol", data: bytes("z") });
        await settle();
        // (Sent on at this node, over the connection there is; and the app's page is answered.)
        expect([alice.provided.stopped, alice.state.foreign, alice.replies(1).some((reply) => reply.id === 4)]).toEqual([["bob", "carol"], [undefined, "https://other.example"], true]);
    });
    it("where it was read and FAILS LATER (the plugin ended its answer): not kept either", async () => {
        const { alice } = both();
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("x") });
        await settle();
        alice.provided.open.get("bob")?.({ pending: false, followed: false, error: { reason: "it ended", retry: () => undefined } });
        expect(alice.provided.stopped).toEqual(["bob"]);
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: bytes("y") });
        await settle();
        expect(alice.provided.opened).toEqual(["bob", "bob"]);
    });
    it("no more accounts are watched at once than the dock keeps: the one unused longest is let go, and watched anew when it is needed again", async () => {
        const { alice } = both();
        const send = async (to: string, id: number) => {
            alice.say(1, "chat", { op: "send", id, account: to, data: bytes("x") });
            await settle();
        };
        for (let n = 0; n < WATCHED_ACCOUNTS; ++n) await send(`peer${n}`, 10 + n);
        expect(alice.provided.stopped).toEqual([]);
        // (Used again: `peer0` is no longer the one unused longest.)
        await send("peer0", 100);
        await send("more1", 101);
        expect(alice.provided.stopped).toEqual(["peer1"]);
        await send("peer1", 102);
        expect([alice.provided.stopped, alice.provided.opened.slice(-2)]).toEqual([["peer1", "peer2"], ["more1", "peer1"]]);
    });
    it("an account let go while its first answer was still waited for: whoever waits is answered 'none', not left waiting", async () => {
        const { alice } = both();
        // (More accounts than are kept, all asked for before any is answered: the first is let go unanswered.)
        for (let n = 0; n <= WATCHED_ACCOUNTS; ++n) alice.say(1, "chat", { op: "send", id: 10 + n, account: `peer${n}`, data: bytes("x") });
        await settle();
        expect(alice.provided.stopped).toEqual(["peer0"]);
        // (Each of the sends was answered, the first among them.)
        expect(alice.replies(1).map((reply) => reply.id as number).filter((id) => id >= 10).sort((a, b) => a - b)).toEqual(Array.from({ length: WATCHED_ACCOUNTS + 1 }, (_, n) => 10 + n));
    });
    it("when the account changes nothing of the one before is watched any longer", async () => {
        const { time, alice, bob } = both();
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: bytes("x") });
        alice.say(1, "chat", { op: "send", id: 3, account: "carol", data: bytes("x") });
        expect(await isHere(alice, time, 4)).toBe(true);
        alice.router.reset();
        bob.router.reset();
        expect(alice.provided.stopped.sort()).toEqual(["bob", "carol"]);
        // What bob's dock remembered of alice is not used for whoever is here next: asked anew, though no 30 s have
        // passed and the plugin said nothing of a change.
        alice.say(1, "chat", { op: "present", id: 5 });
        bob.say(1, "chat", { op: "present", id: 5 });
        bob.state.contacts = [];
        expect(await isHere(alice, time, 6)).toBe(false);
        expect(bob.plugin.asked).toEqual(["alice", "alice"]);
    });
});

// ---------------------------------------------------------------------
// THE ENVELOPE AND THE APP'S PUBLISHED SCHEMA (./peer-schema.ts), with the router: what is refused on the way out
// is said to the page with a typed code; what is refused on the way in is dropped.

const envelope = (app: string, type: string, more: { version?: number; sealed?: boolean; body?: string; id?: bigint } = {}) =>
    MessageEnvelope.encodeChecked({ app, type, version: more.version ?? 1, sealed: more.sealed ?? false, body: bytes(more.body ?? ""), id: more.id ?? null });
const published = (app: string, version = 1): Published => ({
    app,
    version,
    messages: [
        { name: "note", sealed: true, inside: "" },
        { name: "text", sealed: false, inside: "note" },
        { name: "knock", sealed: false, inside: "" },
        { name: "welcome", sealed: false, inside: "" },
    ],
    calls: [{ name: "knock", request: "knock", reply: "welcome" }],
});
const packed = (schema: Published) => MessageSchema.encodeChecked({ ...schema, messages: schema.messages.map((m) => ({ ...m, schema: new Uint8Array() })) });
/** A dock's check over what the apps publish: `chat` does, `mailapp` does not. */
const checking = (time: ReturnType<typeof clock>, apps: Record<string, Published> = { chat: published("chat") }) => {
    const fetched: string[] = [];
    const check = schemaCheck({
        fetch: async (app) => {
            fetched.push(app);
            return apps[app] ? packed(apps[app]) : null;
        },
        codec: async () => schemaCodec,
        now: time.now,
        warn: () => undefined,
    });
    return { check, fetched, apps };
};
const strictPair = () => {
    const time = clock();
    const net = node();
    const a = checking(time);
    const b = checking(time);
    const alice = dockOf("alice", net, time, { contacts: ["bob"], schema: a.check });
    const bob = dockOf("bob", net, time, { contacts: ["alice"], schema: b.check });
    alice.say(1, "chat", { op: "present", id: 1 });
    bob.say(1, "chat", { op: "present", id: 1 });
    const raw = (dock: typeof alice, page: number) => dock.told.filter((t) => t.page === page && t.message.type === "peer-message").map((t) => t.message.data as Uint8Array);
    return { time, net, alice, bob, a, b, raw };
};
const long = async () => {
    for (let i = 0; i < 60; ++i) await Promise.resolve();
};

describe("the envelope, by the app's published schema", () => {
    it("passes a declared type, sealed where declared, and never touches the body", async () => {
        const { net, alice, bob, raw, a } = strictPair();
        const sent = envelope("chat", "note", { sealed: true, body: "\u0000not for the dockÿ" });
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: sent });
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: envelope("chat", "knock") });
        await long();
        expect(alice.replies(1).slice(-2)).toMatchObject([{ id: 2, ok: true }, { id: 3, ok: true }]);
        expect(raw(bob, 1)[0]).toEqual(sent);
        expect(net.sent[0].data).toEqual(sent);
        // Fetched once for the app, whatever was sent.
        expect(a.fetched).toEqual(["chat"]);
    });

    it("refuses with a typed code: not an envelope, another app's label, an unknown type, sealed sent clear, clear claiming sealed, an inner type", async () => {
        const { net, alice, bob } = strictPair();
        const tries: [Uint8Array, string][] = [
            [bytes("raw bytes"), "bad-envelope"],
            [envelope("mailapp", "note", { sealed: true }), "bad-envelope"],
            [envelope("chat", "poke"), "unknown-type"],
            [envelope("chat", "note", { sealed: false }), "unknown-type"],
            [envelope("chat", "knock", { sealed: true }), "unknown-type"],
            [envelope("chat", "text"), "unknown-type"],
            [envelope("chat", "note", { sealed: true, id: 5n }), "bad-envelope"],
            [envelope("chat", "knock", { version: 0 }), "bad-envelope"],
        ];
        let id = 2;
        for (const [data, code] of tries) {
            alice.say(1, "chat", { op: "send", id, account: "bob", data });
            await long();
            expect(alice.replies(1).at(-1)).toMatchObject({ id, ok: false, code });
            id++;
        }
        expect(net.sent).toEqual([]);
        expect(bob.got(1)).toEqual([]);
    });

    it("an app that publishes no schema sends nothing: no-schema", async () => {
        const { net, alice } = strictPair();
        alice.say(2, "mailapp", { op: "present", id: 1 });
        alice.say(2, "mailapp", { op: "send", id: 2, account: "bob", data: envelope("mailapp", "note") });
        await long();
        expect(alice.replies(2).at(-1)).toMatchObject({ id: 2, ok: false, code: "no-schema" });
        expect(net.sent).toEqual([]);
    });

    it("the receiving dock makes the same check: what fails is dropped, held for nobody, and counts as nobody's request", async () => {
        const time = clock();
        const net = node();
        const b = checking(time);
        // Alice's dock checks nothing (a dock that is not this one): everything reaches the node.
        const alice = dockOf("alice", net, time, { contacts: ["bob"] });
        const bob = dockOf("bob", net, time, { contacts: [], reach: ["chat"], schema: b.check });
        bob.router.sync();
        alice.say(1, "chat", { op: "present", id: 1 });
        let id = 2;
        for (const data of [bytes("raw"), envelope("mailapp", "note", { sealed: true }), envelope("chat", "poke"), envelope("chat", "note"), envelope("chat", "knock", { sealed: true }), envelope("chat", "knock", { version: 2 })]) alice.say(1, "chat", { op: "send", id: id++, account: "bob", data });
        await long();
        expect(net.sent).toHaveLength(6);
        expect(bob.router.held()).toEqual([]);
        expect(bob.woke).toEqual([]);
        // None of them was a request: the three an hour are all still there.
        for (let n = 0; n < REQUESTS_PER_SENDER; ++n) alice.say(1, "chat", { op: "send", id: id++, account: "bob", data: envelope("chat", "knock") });
        await long();
        expect(bob.router.held()).toEqual([{ app: "chat", from: "alice", count: REQUESTS_PER_SENDER }]);
    });

    it("a higher version than the one held: the schema is fetched again (not more than once a minute), and refused if still not published", async () => {
        const { time, alice, a, net } = strictPair();
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: envelope("chat", "poke", { version: 2 }) });
        await long();
        // (Just fetched: not again so soon.)
        expect(a.fetched).toEqual(["chat"]);
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 2, ok: false, code: "unknown-type" });
        time.pass(60_000);
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: envelope("chat", "poke", { version: 2 }) });
        await long();
        expect(a.fetched).toEqual(["chat", "chat"]);
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 3, ok: false, code: "unknown-type" });
        // The app publishes version 2, with the new type: the next one that names it is fetched for, and passes.
        a.apps.chat = { ...published("chat", 2), messages: [...published("chat").messages, { name: "poke", sealed: false, inside: "" }] };
        time.pass(60_000);
        alice.say(1, "chat", { op: "send", id: 4, account: "bob", data: envelope("chat", "poke", { version: 2 }) });
        await long();
        expect(a.fetched).toEqual(["chat", "chat", "chat"]);
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 4, ok: true });
        expect(net.sent).toHaveLength(1);
        // And an older version of a type that is still there passes.
        alice.say(1, "chat", { op: "send", id: 5, account: "bob", data: envelope("chat", "knock", { version: 1 }) });
        await long();
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 5, ok: true });
    });
});

describe("instances and calls", () => {
    /** Alice in one dock; bob in two (two browser profiles of the one account): each connection its own instance. */
    const three = () => {
        const time = clock();
        const net = node();
        const alice = dockOf("alice", net, time, { contacts: ["bob"], schema: checking(time).check });
        const phone = dockOf("bob", net, time, { contacts: ["alice"], schema: checking(time).check });
        const laptop = dockOf("bob", net, time, { contacts: ["alice"], schema: checking(time).check });
        for (const dock of [alice, phone, laptop]) dock.say(1, "chat", { op: "present", id: 1 });
        const messages = (dock: typeof alice) => dock.told.filter((t) => t.message.type === "peer-message").map((t) => t.message);
        const callReplies = (dock: typeof alice) => dock.told.filter((t) => t.message.type === "peer-call-reply").map((t) => t.message);
        const instanceOf = (dock: typeof alice) => dock.told.find((t) => t.message.type === "peer-instance")?.message.instance as string;
        return { time, net, alice, phone, laptop, messages, callReplies, instanceOf };
    };

    it("each connection has an instance id, the node's word: the page is told its own and cannot claim one", async () => {
        const { alice, phone, laptop, messages, instanceOf } = three();
        await long();
        const ids = [alice, phone, laptop].map(instanceOf);
        expect(new Set(ids).size).toBe(3);
        for (const id of ids) expect(id).toMatch(/^[0-9a-f]{16}$/);
        // A page that says an instance of its own, every way it can: what bob is told is the node's.
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: envelope("chat", "knock"), from: "ffffffffffffffff", fromInstance: "ffffffffffffffff", sender: "ffffffffffffffff" });
        await long();
        expect(messages(phone)).toMatchObject([{ from: "alice", instance: ids[0] }]);
        expect(messages(laptop)).toMatchObject([{ from: "alice", instance: ids[0] }]);
    });

    it("a broadcast reaches both instances of the account; both replies are delivered, each labelled; a follow-up reaches only the one addressed", async () => {
        const { alice, phone, laptop, messages, callReplies, instanceOf } = three();
        await long();
        alice.say(1, "chat", { op: "call", id: 2, account: "bob", data: envelope("chat", "knock", { id: 7n }) });
        await long();
        expect(messages(phone)).toHaveLength(1);
        expect(messages(laptop)).toHaveLength(1);
        const asker = messages(phone)[0].instance as string;
        expect(asker).toBe(instanceOf(alice));
        phone.say(1, "chat", { op: "send", id: 2, account: "alice", instance: asker, data: envelope("chat", "welcome", { id: 7n, body: "phone" }) });
        laptop.say(1, "chat", { op: "send", id: 2, account: "alice", instance: asker, data: envelope("chat", "welcome", { id: 7n, body: "laptop" }) });
        await long();
        // BOTH, each with the replier's full address: the dock picked neither.
        expect(callReplies(alice)).toMatchObject([
            { id: 2, from: "bob", instance: instanceOf(phone) },
            { id: 2, from: "bob", instance: instanceOf(laptop) },
        ]);
        // (They went to the call, not to the page's messages; the call is not answered until it is over.)
        expect(messages(alice)).toEqual([]);
        expect(alice.replies(1).filter((r) => r.id === 2)).toEqual([]);
        // The same instance answering again is refused by its own dock: its request is answered.
        phone.say(1, "chat", { op: "send", id: 3, account: "alice", instance: asker, data: envelope("chat", "welcome", { id: 7n }) });
        await long();
        expect(phone.replies(1).at(-1)).toMatchObject({ id: 3, ok: false, code: "unsolicited-reply" });
        // The app closes the call: it is told how many came.
        alice.say(1, "chat", { op: "call-close", id: 3, account: "bob", call: 2 });
        expect(alice.replies(1).find((r) => r.id === 2)).toMatchObject({ ok: true, value: 2 });
        // A FOLLOW-UP TO ONE INSTANCE (stop ringing the others; set up media with the one that answered).
        alice.say(1, "chat", { op: "send", id: 4, account: "bob", instance: instanceOf(laptop), data: envelope("chat", "note", { sealed: true, body: "only you" }) });
        await long();
        expect(messages(laptop)).toHaveLength(2);
        expect(messages(phone)).toHaveLength(1);
        // An instance that is not there: a typed error. One that is no id at all: bad-arguments.
        alice.say(1, "chat", { op: "send", id: 5, account: "bob", instance: "00000000000000aa", data: envelope("chat", "knock") });
        await long();
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 5, ok: false, code: "no-instance" });
        alice.say(1, "chat", { op: "send", id: 6, account: "bob", instance: "laptop", data: envelope("chat", "knock") });
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 6, ok: false, code: "bad-arguments" });
    });

    it("a reply from an instance that was never sent the request is refused", async () => {
        const { net, alice, phone, laptop, messages, instanceOf } = three();
        await long();
        // The request names ONE instance of bob.
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", instance: instanceOf(phone), data: envelope("chat", "knock", { id: 7n }) });
        await long();
        expect(messages(laptop)).toEqual([]);
        // The laptop answers it all the same: its own dock refuses (nobody asked IT)...
        laptop.say(1, "chat", { op: "send", id: 2, account: "alice", instance: instanceOf(alice), data: envelope("chat", "welcome", { id: 7n }) });
        await long();
        expect(laptop.replies(1).at(-1)).toMatchObject({ id: 2, ok: false, code: "unsolicited-reply" });
        // ...and from a dock that checks nothing, alice's dock drops it: only the phone's reply is handed on.
        const rogue = dockOf("bob", net, alice.state.who ? clock() : clock(), { contacts: ["alice"] });
        rogue.say(1, "chat", { op: "present", id: 1 });
        rogue.say(1, "chat", { op: "send", id: 2, account: "alice", data: envelope("chat", "welcome", { id: 7n, body: "rogue" }) });
        await long();
        expect(messages(alice)).toEqual([]);
        phone.say(1, "chat", { op: "send", id: 2, account: "alice", instance: instanceOf(alice), data: envelope("chat", "welcome", { id: 7n }) });
        await long();
        expect(messages(alice)).toMatchObject([{ from: "bob", instance: instanceOf(phone) }]);
        // A reply with no instance named is not a reply to anybody.
        alice.say(1, "chat", { op: "send", id: 3, account: "bob", data: envelope("chat", "welcome", { id: 1n }) });
        await long();
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 3, ok: false, code: "unsolicited-reply" });
    });

    it("an unsolicited reply is refused: sent, with a typed error; arriving, dropped", async () => {
        const { net, alice, phone, messages, instanceOf } = three();
        await long();
        // Nobody asked bob anything.
        phone.say(1, "chat", { op: "send", id: 2, account: "alice", instance: instanceOf(alice), data: envelope("chat", "welcome", { id: 7n }) });
        await long();
        expect(phone.replies(1).at(-1)).toMatchObject({ id: 2, ok: false, code: "unsolicited-reply" });
        expect(net.sent).toEqual([]);
        // Alice asks with id 7; bob answers another id: refused.
        alice.say(1, "chat", { op: "send", id: 2, account: "bob", data: envelope("chat", "knock", { id: 7n }) });
        await long();
        phone.say(1, "chat", { op: "send", id: 3, account: "alice", instance: instanceOf(alice), data: envelope("chat", "welcome", { id: 8n }) });
        await long();
        expect(phone.replies(1).at(-1)).toMatchObject({ id: 3, ok: false, code: "unsolicited-reply" });
        // From a dock that checks nothing, a reply nobody waits for arrives and is dropped.
        const rogue = dockOf("carol", net, clock(), {});
        rogue.say(1, "chat", { op: "present", id: 1 });
        rogue.say(1, "chat", { op: "send", id: 2, account: "alice", data: envelope("chat", "welcome", { id: 7n }) });
        await long();
        expect(messages(alice)).toEqual([]);
    });

    it("a call times out: it is over with what came, and a reply that comes after is dropped", async () => {
        const { time, alice, phone, messages, callReplies, instanceOf } = three();
        await long();
        alice.say(1, "chat", { op: "call", id: 2, account: "bob", data: envelope("chat", "knock", { id: 9n }) });
        await long();
        time.pass(CALL_MS - 1);
        expect(alice.replies(1).filter((r) => r.id === 2)).toEqual([]);
        time.pass(1);
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 2, ok: true, value: 0 });
        // Bob's dock no longer lets the answer out either.
        phone.say(1, "chat", { op: "send", id: 2, account: "alice", instance: instanceOf(alice), data: envelope("chat", "welcome", { id: 9n }) });
        await long();
        expect(phone.replies(1).at(-1)).toMatchObject({ id: 2, ok: false, code: "unsolicited-reply" });
        expect(messages(alice)).toEqual([]);
        expect(callReplies(alice)).toEqual([]);
    });

    it("`call` takes only a call's request, and one id waits once", async () => {
        const { alice } = three();
        alice.say(1, "chat", { op: "call", id: 2, account: "bob", data: envelope("chat", "knock") });
        alice.say(1, "chat", { op: "call", id: 3, account: "bob", data: envelope("chat", "note", { sealed: true }) });
        await long();
        expect(alice.replies(1).slice(-2)).toMatchObject([{ id: 2, ok: false, code: "bad-arguments" }, { id: 3, ok: false, code: "bad-arguments" }]);
        alice.say(1, "chat", { op: "call", id: 4, account: "bob", data: envelope("chat", "knock", { id: 1n }) });
        alice.say(1, "chat", { op: "call", id: 5, account: "bob", data: envelope("chat", "knock", { id: 1n }) });
        await long();
        expect(alice.replies(1).at(-1)).toMatchObject({ id: 5, ok: false, code: "rate" });
    });
});

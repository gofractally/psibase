// @vitest-environment node
// WHAT THIS HOST DOES WITH THE CHANNEL OF A FRAME THAT SHOWS ONE STORED ACTION (host.ts `Channel.ticket`,
// `Channel.session`; `attach`, `call`, `live`, `shows`).
//
// THE HOST ITS TICKET WAS SAID ON. Tickets are numbered from 1 in every host, so a ticket's number is one host's. The
// channel says the number of the host its ticket was said on, and only that host attaches it; a call and a live query
// are entered under a ticket only for a channel that is attached. On any other host it is told that its session
// ended, and what it asks is answered so: no plugin is started for it and the broker is asked nothing.
//
// IT IS NO PAGE OF ITS APP. The dock puts such a frame up at another app's asking: the host keeps its channel apart
// from the pages. It is sent its state and the answers to what it asks, and nothing a page of the app is sent; with
// only such a channel attached the app has no page here; and nothing on it is a person's moment.
// (What it has as a page has, beside this: the socket's word and a renewed sign-in, host-renewed.test.ts; a floor,
// host-floor.test.ts. Whose file is asked for again at a page's connect: host-plugin-updated.test.ts. Which channel
// the dock is told on of a background transaction: host-background.test.ts.)
//
// The host is the real one. The broker is a stand-in that says by which of its entries it was asked and refuses
// nothing (what the real one enters under a ticket is held through the module itself, live-wasm.test.ts). An app's
// plugin is "started" when a case says so.
import { describe, expect, it } from "vitest";

import type { HostCall, Outcome, Outside } from "./broker";
import { type Channel, ClientHost, type HostDeps, type Payload, REQUEST_WAITING } from "./host";
import { memorySubscribed } from "./subscribed";
import { channelOf } from "../test/named";

/** This host's number. */
const SESSION = 31;
const ENDED = { kind: "state", state: { status: "stale", reason: "the session ended", user: "", service: "shop", session: 0 } };
const none = (more: Partial<Outcome> = {}): Outcome => ({ error: null, request: 0, hostCalls: [], outside: [], log: [], nextDeadline: 0, ...more });
/** The account names of one result are being looked up: the case says what comes of it. */
type Names = { there: (json: string) => void; failed: (why: Error) => void };

/** `names`: the host shows account names in a result, and each result's are looked up until the case says (none: a result goes on as it came). */
const made = (names?: Names[]) => {
    /** What the broker was asked, in turn: by which entry, for which app, and under which ticket. */
    const asked: { how: string; app: string; ticket?: bigint }[] = [];
    /** What the host answered a plugin's host call with. */
    const answers: { id: number; method: string; json: string }[] = [];
    /** The host's own questions to the node (the network's name), in turn: the service asked. Each is answered the name "net" as of block 5. */
    const stamped: string[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: SESSION,
        subscribed: memorySubscribed(),
        loadPlugin: async () => undefined,
        broker: async () => {
            throw new Error("no broker is started here");
        },
        query: async () => {
            throw new Error("the node is asked nothing here");
        },
        stamped: async (service: string) => (stamped.push(service), { body: new TextEncoder().encode('{"data":{"networkName":"net"}}'), block: 5 }),
        ...(names ? { pql: { displayAccounts: () => new Promise<string>((there, failed) => void names.push({ there, failed })) } } : {}),
        now: () => 1_800_000_000_000,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as {
        broker: unknown;
        plugins: Map<string, Promise<boolean>>;
        channels: Set<Channel>;
        shows: Set<Channel>;
        held: Map<number, { app: string; pass: () => void }>;
        hostCall(call: HostCall): void;
        process(outcome: Outcome): void;
        answer(id: number, method: string, json: string): void;
    };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    let last = 40;
    const taken = (how: string, app: string, ticket?: bigint) => (asked.push({ how, app, ...(ticket === undefined ? {} : { ticket }) }), none({ request: ++last }));
    inner.broker = {
        call: (app: string) => taken("call", app),
        callShown: (app: string) => taken("callShown", app),
        callTicket: (app: string, _method: string, _json: string, _beside: unknown, ticket: bigint) => taken("callTicket", app, ticket),
        live: (app: string) => taken("live", app),
        liveTicket: (app: string, _query: Uint8Array, ticket: bigint) => taken("liveTicket", app, ticket),
        cancel: () => none(),
        placeGone: () => none(),
        listen: () => undefined,
    };
    /** `app`'s plugin is started: at once, or when the answer is called. */
    const plugin = (app: string, started: Promise<boolean> = Promise.resolve(true)) => void inner.plugins.set(app, started);
    /** A channel as a frame makes it, and what the host sent on it. */
    const channel = (as: Partial<Channel>) => {
        const sent: Payload[] = [];
        return { channel: channelOf({ app: "shop", ...as, send: (payload) => void sent.push(payload) }), sent };
    };
    /** The channel of a frame that shows the stored action of ticket 7, as the dock names it, with the session it says. */
    const shows = (session: number | undefined, app = "shop") => channel({ app, shell: "home", ticket: 7n, ...(session === undefined ? {} : { session }) });
    /** Until what the host does once `app`'s plugin is there has been done. */
    const served = async (app: string) => {
        await inner.plugins.get(app);
        await Promise.resolve();
    };
    /** Whether `channel` is among the host's pages, and whether it is among its channels that show. */
    const kept = (channel: Channel) => ({ page: inner.channels.has(channel), shows: inner.shows.has(channel) });
    /** `app`'s plugin says something to its pages, as the broker hands it over: an event (no request), or what it answers the request `to` with. */
    const says = (app: string, method: string, to: number | null = null, more: Partial<Outside> = {}) =>
        inner.process(none({ outside: [{ to: `${app}/view`, from: app, inReplyTo: to, method, json: '"said"', ...more }] }));
    let call = 100;
    /** `app`'s plugin asks the host for its view of a request, in a chain that a page of `origin` began (`notification`: as the broker hands out one that is not the app's own page's). */
    const present = (app: string, origin: string, notification = false) => {
        const id = notification ? 0 : ++call;
        const args = { app, route: "request", request: "0123456789abcdef", asker: origin, origin };
        inner.hostCall({ id, from: app, app, origin, root: 6, own: origin === app, notification, method: "present", json: JSON.stringify(args) });
        return id;
    };
    /** A subscription of `app`'s is held: the app's next moment passes it on, and `passed` says that it did. */
    const passed: string[] = [];
    const holds = (app: string) => void inner.held.set(900 + inner.held.size, { app, pass: () => void passed.push(app) });
    return { host, inner, asked, answers, stamped, plugin, channel, shows, served, kept, says, present, holds, passed };
};
const QUERY = new Uint8Array([1, 2]);
/** What `sent` holds of the network's name, once the host has answered the ask `id` (its own turns are awaited; nothing is timed). */
const named = async (sent: Payload[], id: number) => {
    for (let i = 0; i < 20 && !sent.some((p) => p.kind === "network-name" && p.id === id); ++i) await Promise.resolve();
    return sent.filter((p) => p.kind === "network-name");
};
const statuses = (sent: Payload[]) => sent.flatMap((p) => (p.kind === "state" ? [[p.state.status, p.state.session]] : []));
/** The kinds a channel was sent, in turn (an event with its name). */
const kinds = (sent: Payload[]) => sent.map((p) => (p.kind === "event" ? `event ${p.name}` : p.kind));

describe("a channel that shows one stored action, at the host whose number it says", () => {
    it("is attached, apart from the pages: it is told the host's state, its call and its live query are entered under its ticket, and it is answered the network's name", async () => {
        const h = made();
        h.plugin("shop");
        const frame = h.shows(SESSION);
        h.host.attach(frame.channel);
        await h.served("shop");
        h.host.call(frame.channel, 1, "show_stored", "{}");
        h.host.live(frame.channel, 2, QUERY);
        h.host.networkName(frame.channel, 3);
        await h.served("shop");
        expect([h.kept(frame.channel), statuses(frame.sent), h.asked, await named(frame.sent, 3)]).toEqual([
            { page: false, shows: true },
            [
                ["starting", SESSION],
                ["live", SESSION],
            ],
            [
                { how: "callTicket", app: "shop", ticket: 7n },
                { how: "liveTicket", app: "shop", ticket: 7n },
            ],
            [{ kind: "network-name", id: 3, ok: true, name: "net", block: 5 }],
        ]);
    });

    it("a call made while its app's plugin starts, on a channel that goes before the plugin is there, enters nothing and is answered that the session ended", async () => {
        const h = made();
        let started!: (there: boolean) => void;
        h.plugin("shop", new Promise((resolve) => (started = resolve)));
        const frame = h.shows(SESSION);
        h.host.attach(frame.channel);
        h.host.call(frame.channel, 5, "show_stored", "{}");
        h.host.detach(frame.channel);
        started(true);
        await h.served("shop");
        expect([h.asked, frame.sent.filter((p) => p.kind === "reply")]).toEqual([[], [{ kind: "reply", id: 5, ok: false, source: "host", code: "session-ended", message: "the session ended" }]]);
    });
});

describe("a channel that shows one stored action, at a host of another number", () => {
    for (const [said, session] of [
        ["another host's number", SESSION + 1],
        ["no number", undefined],
    ] as const)
        it(`says ${said}: it is NOT ATTACHED and is told once that its session ended, with nothing of this host; its call, its live query and its asking for the network's name are answered so, no plugin is started for it, and neither the broker nor the node is asked anything for it; a page of the same app the dock carries is served`, async () => {
            const h = made();
            const frame = h.shows(session);
            h.host.attach(frame.channel);
            expect([h.kept(frame.channel), frame.sent]).toEqual([{ page: false, shows: false }, [ENDED]]);
            h.host.call(frame.channel, 3, "show_stored", "{}");
            // (Looked at before anything is awaited: a plugin that was asked for is in the host's list at once.)
            expect(h.inner.plugins.has("shop")).toBe(false);
            h.host.live(frame.channel, 4, QUERY);
            h.host.networkName(frame.channel, 5);
            // (What the node was asked for the channel that shows: looked at before the page asks.)
            const forShows = [...h.stamped];
            // (The same host, the same app: a page's call is entered and its asking for the name is answered, so that nothing was asked is said of the channel that shows.)
            h.plugin("shop");
            const page = h.channel({ shell: "home", page: true });
            h.host.attach(page.channel);
            h.host.call(page.channel, 6, "m", "{}");
            h.host.networkName(page.channel, 7);
            await h.served("shop");
            const pages = await named(page.sent, 7);
            expect([frame.sent.slice(1), h.asked, forShows, pages]).toEqual([
                [
                    { kind: "reply", id: 3, ok: false, source: "host", code: "session-ended", message: "the session ended" },
                    { kind: "live-end", id: 4, message: "the session ended" },
                    { kind: "network-name", id: 5, ok: false, message: "the session ended" },
                ],
                [{ how: "callShown", app: "shop" }],
                [],
                [{ kind: "network-name", id: 7, ok: true, name: "net", block: 5 }],
            ]);
        });
});

describe("a channel that shows one stored action is no page of its app", () => {
    it("OVER ITS WHOLE LIFE IT IS SENT its state and the answers to what it asked, and nothing else: an event of its app's plugin, the hint that a request waits and a `present` of the app's own go to the app's page the dock carries", async () => {
        const h = made();
        h.plugin("shop");
        const frame = h.shows(SESSION);
        const page = h.channel({ shell: "home", page: true });
        h.host.attach(frame.channel);
        h.host.attach(page.channel);
        await h.served("shop");
        h.says("shop", "stock_changed");
        h.present("shop", "chat", true);
        const own = h.present("shop", "shop");
        // (Its call is the broker's request 41, its live query 42: answered, answered, ended.)
        h.host.call(frame.channel, 1, "show_stored", "{}");
        h.host.live(frame.channel, 2, QUERY);
        await h.served("shop");
        h.says("shop", "ok", 41);
        h.says("shop", "next", 42, { live: { block: 1, pending: false, followed: true, answer: Uint8Array.of(1) } });
        h.says("shop", "ok", 42);
        expect([kinds(frame.sent), kinds(page.sent), h.answers]).toEqual([
            ["state", "state", "reply", "live", "live-end"],
            ["state", "state", "event stock_changed", `event ${REQUEST_WAITING}`, "present"],
            [{ id: own, method: "ok", json: "null" }],
        ]);
    });

    it("WITH NO PAGE OF ITS APP OPEN THE APP HAS NONE: a `present` of the app's own finds nobody to decide and fails in those words, and the channel that shows is sent nothing of it", async () => {
        const h = made();
        h.plugin("shop");
        const frame = h.shows(SESSION);
        h.host.attach(frame.channel);
        await h.served("shop");
        const own = h.present("shop", "shop");
        expect([h.answers, kinds(frame.sent)]).toEqual([[{ id: own, method: "error", json: JSON.stringify("host: no page of shop is open to decide this") }], ["state", "state"]]);
    });

    it("IT IS NOBODY'S MOMENT: its connect, its call, its live query and its window coming to the front pass no held subscription of its app on; the app has no channel of its own then, so the next moment of any page passes it on", async () => {
        const h = made();
        h.plugin("shop");
        h.plugin("chat");
        h.holds("shop");
        const frame = h.shows(SESSION);
        h.host.attach(frame.channel);
        expect(h.passed).toEqual([]);
        h.host.call(frame.channel, 1, "show_stored", "{}");
        expect(h.passed).toEqual([]);
        h.host.live(frame.channel, 2, QUERY);
        expect(h.passed).toEqual([]);
        h.host.pageFront(frame.channel);
        expect(h.passed).toEqual([]);
        h.host.attach(h.channel({ app: "chat", shell: "home", page: true }).channel);
        expect(h.passed).toEqual(["shop"]);
    });

    it("AN ANSWER TO ITS CALL THAT WAITS FOR ACCOUNT NAMES is sent to it when the names are there; where they cannot be verified it is told that, in the host's words", async () => {
        const names: Names[] = [];
        const h = made(names);
        h.plugin("shop");
        const frame = h.shows(SESSION);
        h.host.attach(frame.channel);
        await h.served("shop");
        h.host.call(frame.channel, 1, "show_stored", "{}");
        h.host.call(frame.channel, 2, "show_stored", "{}");
        await h.served("shop");
        h.says("shop", "ok", 41);
        h.says("shop", "ok", 42);
        names[0].there('"said, with names"');
        names[1].failed(new Error("the names could not be read"));
        await h.served("shop");
        expect(frame.sent.filter((p) => p.kind === "reply")).toEqual([
            { kind: "reply", id: 1, ok: true, json: '"said, with names"' },
            { kind: "reply", id: 2, ok: false, source: "host", code: "unavailable", message: "Could not verify the account names in this result. Check your activity before retrying." },
        ]);
    });
});

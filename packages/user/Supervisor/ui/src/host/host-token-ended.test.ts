// @vitest-environment node
// THE HOST WHOSE EVENT SOCKET THE NODE CLOSED FOR ITS TOKEN (4401: the node
// no longer takes the token the socket said). Before this the socket was made
// again on a timer with the same token, closed the same way, and the pages
// were told `stale: lost` and `starting` in turn for as long as the tab lived;
// nothing led from that close to the token being asked for again.
//
// Three parts, each stood in for by the least there is:
//   - THE HOST (host.ts) with its real event socket: the close goes to
//     `deps.refused`, once, and a page is told the sign-in is not taken;
//   - THE FRAMES' END (remote.ts `ask`): whether the frames were asked NOW,
//     which is not so inside five seconds of the last asking;
//   - BOTH TOGETHER, with a faked clock: the token is renewed (the socket is
//     made again at once), or the session ends (nothing connects after), and
//     a second refusal inside those five seconds is neither a storm nor a
//     socket left dead.
// THE NODE IS STOOD IN FOR: the code is written out as it sends it.
import { describe, expect, it } from "vitest";

import type { HostCall } from "./broker";
import { type Environment, makeDeps } from "./deps";
import { type Channel, ClientHost, type HostDeps, type Payload, toHex } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost } from "./remote";
import { memorySubscribed } from "./subscribed";
import { channelOf } from "../test/named";

/** What the node closes a socket with whose token it no longer takes. */
const ENDED = { code: 4401, reason: "invalid_token" };
const NOT_SIGNED_IN = "not-signed-in: the network no longer takes this sign-in";

const turns = () => new Promise((r) => setTimeout(r, 10));

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, contract (it says 4), _initialize. */
const smallest = (): Uint8Array => {
    const text = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (name: string, kind: number, index: number) => [...text(name), kind, index];
    const exports = [exported("memory", 2, 0), exported("alloc", 0, 1), exported("deliver", 0, 2), exported("schema", 0, 3), exported("contract", 0, 0), exported("_initialize", 0, 4)];
    return Uint8Array.from([
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        ...section(1, [4, 0x60, 0, 1, 0x7f, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 0, 0x60, 0, 0]),
        ...section(3, [5, 0, 1, 2, 1, 3]),
        ...section(5, [1, 0, 1]),
        ...section(7, [exports.length, ...exports.flat()]),
        ...section(10, [5, ...[4, 0, 0x41, 4, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b], ...[4, 0, 0x41, 0, 0x0b], ...[2, 0, 0x0b]]),
    ]);
};

type Fake = { sent: any[]; closed: boolean; onopen: any; onmessage: any; onclose: any; onerror: any; binaryType: string; send(d: unknown): void; close(): void };

/** The faked clock, and what is scheduled by it: the host's timers and the frames' end's alike. */
const faked = () => {
    const clock = { now: 1_000_000 };
    const timers: { at: number; ms: number; run: () => void }[] = [];
    const setTimeout = (run: () => void, ms: number) => timers.push({ at: clock.now + ms, ms, run });
    /** THE CLOCK RUNS `ms` ON: every timer due by then runs, in the order of its time, those set meanwhile too. */
    const pass = (ms: number) => {
        const until = clock.now + ms;
        for (;;) {
            const next = timers.filter((t) => t.at <= until).sort((a, b) => a.at - b.at)[0];
            if (!next) break;
            timers.splice(timers.indexOf(next), 1);
            clock.now = next.at;
            next.run();
        }
        clock.now = until;
    };
    return { clock, timers, setTimeout, pass };
};

/**
 * A real host with its real event socket, at a node that is stood in for: every connection it makes is kept.
 * `services`: the token as it is now, and what is told when the node refuses it (`refused`; none: the host has
 * nobody to tell).
 */
const hostWith = (time: ReturnType<typeof faked>, services: { token(): string | undefined; refused?: () => boolean | void }) => {
    const connections: Fake[] = [];
    /** What the plugins' calls of the host were answered. */
    const answers: string[] = [];
    const host = new ClientHost({
        user: "alice",
        chain: "c0ffee",
        session: 1,
        token: services.token,
        ...(services.refused ? { refused: services.refused } : {}),
        subscribed: memorySubscribed([]),
        loadPlugin: async () => new WebAssembly.Module(smallest() as BufferSource),
        // (The host's one request when a socket that was not live speaks again: the chain's id and head.)
        headStamp: async () => 0,
        socket: {
            codec: { pack: (request: unknown) => request, unpack: () => ({ type: "subscribed" }), blockEvent: () => undefined },
            accountNumber: () => 1n,
            connect: () => {
                const socket: Fake = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [], closed: false, send: (d) => void socket.sent.push(d), close: () => void (socket.closed = true) };
                connections.push(socket);
                return socket;
            },
        },
        now: () => time.clock.now,
        setTimeout: time.setTimeout,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    // (No broker in this test: a plugin that started is listed, and what it is answered is written down.)
    const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };
    const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.start = async () => void (inner.broker = { listen: () => undefined, addPlugin: () => nothing });
    inner.answer = (id, method, json) => void answers.push(`${id} ${method} ${json}`);
    /** The plugin of `app` follows its service on the socket. */
    const subscribe = (app: string, id = 1) =>
        inner.hostCall({
            id,
            from: app,
            app,
            origin: app,
            root: 7,
            notification: false,
            method: "subscribe",
            json: JSON.stringify({ request: { content_type: "application/graphql", body: toHex(new TextEncoder().encode("{ q }")) } }),
        } as unknown as HostCall);
    /** A connection that is open and that the node said is subscribed. */
    const live = (socket: Fake) => {
        socket.onopen({});
        socket.onmessage({ data: new ArrayBuffer(1) });
    };
    return { host, connections, answers, subscribe, live };
};

const page = (app: string) => {
    const said: Payload[] = [];
    const channel: Channel = channelOf({ app, send: (payload) => void said.push(payload) });
    const states = () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : []));
    return { channel, states, said };
};

describe("a host whose event socket the node closed for its token (4401)", () => {
    /** A host with one page whose plugin follows its service, live. `answer`: what `deps.refused` says; "none": the host is given no `refused`. */
    const following = async (answer: boolean | "none") => {
        const time = faked();
        let token = "first";
        const told = { refused: 0 };
        const says = answer === "none" ? undefined : answer;
        const h = hostWith(time, {
            token: () => token,
            ...(says === undefined ? {} : { refused: () => ((told.refused += 1), says) }),
        });
        const wallet = page("tokens");
        h.host.attach(wallet.channel);
        await turns();
        h.subscribe("tokens");
        h.live(h.connections[0]);
        expect(wallet.states().at(-1)).toBe("live");
        return { ...h, time, told, wallet, setToken: (t: string) => (token = t) };
    };

    it("has the token asked for again, ONCE (`deps.refused`), and connects nothing by itself: a minute on by the faked clock there is the one connection", async () => {
        const h = await following(true);
        h.connections[0].onclose(ENDED);
        expect(h.told.refused).toBe(1);
        h.time.pass(60_000);
        expect(h.connections.length).toBe(1);
        expect(h.told.refused).toBe(1);
    });

    it("the page is told that the SIGN-IN is not taken, never that something was `lost`; and the plugin's subscription fails in the same words", async () => {
        const h = await following(true);
        const before = h.wallet.states().length;
        h.connections[0].onclose(ENDED);
        expect(h.wallet.states().slice(before)).toEqual([`stale: ${NOT_SIGNED_IN}`]);
        expect(h.wallet.states().some((s) => /lost|dropped/.test(s))).toBe(false);
        expect(h.answers).toEqual([`1 error ${JSON.stringify(NOT_SIGNED_IN)}`]);
    });

    it("the token RENEWED (`renewed`): the socket is made again at once and says the new token; the page is `starting`, then `live`", async () => {
        const h = await following(true);
        h.connections[0].onclose(ENDED);
        const before = h.wallet.states().length;
        h.setToken("second");
        h.host.renewed();
        expect(h.connections.length).toBe(2);
        expect(h.time.timers.filter((t) => t.ms >= 500)).toEqual([]);
        h.connections[1].onopen({});
        expect(h.connections[1].sent[0].token).toBe("second");
        h.connections[1].onmessage({ data: new ArrayBuffer(1) });
        expect(h.wallet.states().slice(before)).toEqual(["starting", "live"]);
    });

    it("WHERE `deps.refused` SAYS THE FRAMES WERE NOT ASKED (they were, a moment ago), the socket is made again after its pause: 1 s; and so it is for a host that is given nobody to tell", async () => {
        for (const answer of [false, "none"] as const) {
            const h = await following(answer);
            h.connections[0].onclose(ENDED);
            expect(h.told.refused, String(answer)).toBe(answer === "none" ? 0 : 1);
            h.time.pass(999);
            expect(h.connections.length, String(answer)).toBe(1);
            h.time.pass(1);
            expect(h.connections.length, String(answer)).toBe(2);
        }
    });
});

// ------------------------------------------------------------ the frames' end

/** Two ends that deliver to each other in order, a turn later (as ports do). */
const pair = () => {
    let toHost: ((m: ToHost) => void) | undefined;
    let toFrame: ((m: FromHost) => void) | undefined;
    const host: Port<ToHost, FromHost> = {
        post: (m) => void Promise.resolve().then(() => toFrame?.(m)),
        onMessage: (h) => (toHost = h),
    };
    const frame: Port<FromHost, ToHost> = {
        post: (m) => void Promise.resolve().then(() => toHost?.(m)),
        onMessage: (h) => (toFrame = h),
    };
    return { host, frame };
};

const hello = (token: string | undefined): Extract<ToHost, { t: "hello" }> => ({
    t: "hello",
    user: "alice",
    token,
    chain: "c",
    siblingTemplate: "https://x-app-placeholder.example/",
    lock: "lock-a",
});

type Services = Parameters<Parameters<typeof serveHost>[0]>[1];

/**
 * One tab's frame on the frames' end as it is (remote.ts `serveHost`, `remoteHost`), with a faked clock. `first`: the
 * token the frame says hello with (none: it is asked for it, and reads it from its key store). `store`: what the
 * frame's key store answers when the token is asked for (`renew`). `make`: the host that is served.
 */
const served = (first: string | undefined, store: () => string | undefined, make: (services: Services, time: ReturnType<typeof faked>) => ClientHost | Promise<ClientHost>) => {
    const time = faked();
    const asked = { renew: 0 };
    let services!: Services;
    const connect = serveHost(
        async (_hello, given) => {
            services = given;
            return make(given, time);
        },
        () => undefined,
        { now: () => time.clock.now, setTimeout: (run, ms) => void time.setTimeout(run, ms) },
    );
    const ports = pair();
    connect(ports.host);
    const frame = remoteHost(
        ports.frame,
        hello(first),
        async () => ({}),
        async () => ((asked.renew += 1), store()),
        () => undefined,
    );
    return { time, asked, frame, services: () => services };
};

describe("what the frames' end answers when it is told the node refused the token (`refused`)", () => {
    /** A host that only counts what it is told. */
    const counting = () => {
        const told = { renewed: 0, ended: 0 };
        const host = { attach: () => undefined, detach: () => undefined, renewed: () => void (told.renewed += 1), end: () => void (told.ended += 1), notBelow: () => undefined } as unknown as ClientHost;
        return { host, told };
    };

    it("TRUE when the frames were asked now; FALSE inside five seconds of the last asking, when nobody is asked; true again after", async () => {
        const fake = counting();
        const s = served("old", () => "new", () => fake.host);
        s.frame.attach(page("tokens").channel);
        await turns();
        expect(s.services().refused()).toBe(true);
        await turns();
        expect(s.asked.renew).toBe(1);
        expect(fake.told.renewed).toBe(1);
        // A moment later, and at the last millisecond of the five seconds: not asked, and it says so.
        expect(s.services().refused()).toBe(false);
        s.time.pass(4999);
        expect(s.services().refused()).toBe(false);
        await turns();
        expect(s.asked.renew).toBe(1);
        s.time.pass(1);
        expect(s.services().refused()).toBe(true);
        await turns();
        expect(s.asked.renew).toBe(2);
    });
});

describe("a host and the frames' end together, when the node closes the event socket for the token (4401)", () => {
    /**
     * One tab with a page of the wallet whose plugin follows its service, live; the host's connections to the node.
     * THE HOST IS GIVEN ITS TOKEN AND WHO TO TELL AS THE WORKER AND THE FRAME GIVE THEM (worker.ts, frame.ts): made by
     * deps.ts (`makeDeps`) from the frames' end's services, not handed over here. `first`: the token the frame says
     * hello with; null: none, it reads "old" from its key store when the frames' end asks.
     */
    const tab = async (store: () => string | undefined, first: string | null = "old") => {
        let made!: ReturnType<typeof hostWith>;
        const s = served(first ?? undefined, store, async (services, time) => {
            const given = await makeDeps({
                user: "alice",
                token: services.token,
                chain: "c0ffee",
                session: 1,
                sibling: (app: string, path: string) => `https://${app}.example${path}`,
                submit: services.submit,
                refused: services.refused,
                outside: services.outside,
                log: () => undefined,
            } as Environment);
            const told = given.refused;
            return (made = hostWith(time, { token: () => given.token(), ...(told ? { refused: () => told() } : {}) })).host;
        });
        const wallet = page("tokens");
        s.frame.attach(wallet.channel);
        await turns();
        made.subscribe("tokens");
        made.live(made.connections[0]);
        await turns();
        expect(made.connections[0].sent[0].token).toBe("old");
        expect(wallet.states().at(-1)).toBe("live");
        return { ...s, wallet, connections: made.connections, live: made.live };
    };

    it("THE KEY STORE HAS ANOTHER TOKEN: the frames are asked once, the socket is made again AT ONCE with that token, and the page was never told `lost`", async () => {
        const t = await tab(() => "new");
        t.connections[0].onclose(ENDED);
        await turns();
        expect(t.asked.renew).toBe(1);
        // No pause: nothing ran on the clock.
        expect(t.connections.length).toBe(2);
        t.live(t.connections[1]);
        await turns();
        expect(t.connections[1].sent[0].token).toBe("new");
        expect(t.wallet.states().at(-1)).toBe("live");
        expect(t.wallet.states().some((s) => /lost|dropped/.test(s))).toBe(false);
        // The frames' wait for a token is over without ending anything, and nothing connects as time passes.
        t.time.pass(60_000);
        await turns();
        expect(t.connections.length).toBe(2);
        expect(t.wallet.states().at(-1)).toBe("live");
    });

    it("THE KEY STORE HAS ONLY THE REFUSED TOKEN: no connection is made with it again; three seconds on the session is over and the page is told to sign in again; a minute on, still the one connection", async () => {
        const t = await tab(() => "old");
        t.connections[0].onclose(ENDED);
        await turns();
        expect(t.asked.renew).toBe(1);
        expect(t.wallet.states().at(-1)).toBe(`stale: ${NOT_SIGNED_IN}`);
        t.time.pass(2999);
        await turns();
        expect(t.connections.length).toBe(1);
        t.time.pass(1);
        await turns();
        expect(t.wallet.states().at(-1)).toMatch(/^stale: signed-out: .*sign in again$/);
        t.time.pass(60_000);
        await turns();
        expect(t.connections.length).toBe(1);
        expect(t.asked.renew).toBe(1);
    });

    it("THE TOKEN THE KEY STORE GAVE IS REFUSED TOO, inside the five seconds in which the frames are not asked again: the socket falls back to its growing pause (1 s, 2 s, 4 s), the frames are asked again when they may be, and the session ends: five connections in all, none after", async () => {
        const t = await tab(() => "new");
        /** The node refuses whatever token the newest connection says. */
        const refuse = async () => {
            const newest = t.connections.at(-1)!;
            newest.onopen({});
            newest.onclose(ENDED);
            await turns();
        };
        // 0 s: the first close; the frames are asked, state "new", and the socket is made again with it at once.
        t.connections[0].onclose(ENDED);
        await turns();
        expect(t.connections.length).toBe(2);
        await refuse();
        expect(t.connections.at(-1)!.sent[0].token).toBe("new");
        // (Not asked again so soon, and nothing but the socket's own pause brings the next connection.)
        expect(t.asked.renew).toBe(1);
        expect(t.connections.length).toBe(2);
        t.time.pass(1000);
        expect(t.connections.length).toBe(3);
        await refuse();
        t.time.pass(2000);
        expect(t.connections.length).toBe(4);
        await refuse();
        expect(t.asked.renew).toBe(1);
        // 7 s: five seconds have passed since the frames were asked: they are asked again, and no timer is set.
        t.time.pass(4000);
        expect(t.connections.length).toBe(5);
        await refuse();
        expect(t.asked.renew).toBe(2);
        // 10 s: the key store had nothing else: the session is over.
        t.time.pass(3000);
        await turns();
        expect(t.wallet.states().at(-1)).toMatch(/^stale: signed-out: .*sign in again$/);
        t.time.pass(60_000);
        await turns();
        expect(t.connections.length).toBe(5);
        expect(t.asked.renew).toBe(2);
    });

    it("WHILE AN EARLIER WAIT FOR A TOKEN IS UNDER WAY (the frame said hello with none and read it from its key store; that wait ends nothing for a token that came since), the frames' end does not say the token is being asked for: the socket falls back to its pause, and the session ends all the same: four connections, none after", async () => {
        const t = await tab(() => "old", null);
        const refuse = async () => {
            const newest = t.connections.at(-1)!;
            newest.onopen({});
            newest.onclose(ENDED);
            await turns();
        };
        // (Asked once already: at the hello.)
        expect(t.asked.renew).toBe(1);
        // 0 s: the node refuses the token. The frames are asked, and have no other; the wait under way is the hello's.
        t.connections[0].onclose(ENDED);
        await turns();
        expect(t.asked.renew).toBe(2);
        expect(t.connections.length).toBe(1);
        t.time.pass(1000);
        expect(t.connections.length).toBe(2);
        await refuse();
        // 3 s: the hello's wait is over, and ended nothing: the token came after it began.
        t.time.pass(2000);
        await turns();
        expect(t.connections.length).toBe(3);
        expect(t.wallet.states().some((s) => /signed-out/.test(s))).toBe(false);
        await refuse();
        // 7 s: the frames may be asked again, now with a wait of that asking's own: nothing is scheduled.
        t.time.pass(4000);
        expect(t.connections.length).toBe(4);
        await refuse();
        expect(t.asked.renew).toBe(3);
        // 10 s: the session is over.
        t.time.pass(3000);
        await turns();
        expect(t.wallet.states().at(-1)).toMatch(/^stale: signed-out: .*sign in again$/);
        t.time.pass(60_000);
        await turns();
        expect(t.connections.length).toBe(4);
        expect(t.asked.renew).toBe(3);
    });
});

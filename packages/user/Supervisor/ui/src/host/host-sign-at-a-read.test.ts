// @vitest-environment node
// ONLY THE NODE'S SIGN IS THE SIGN-IN'S, AT A QUERY OVER HTTP (deps.ts `send`, with host.ts and remote.ts behind it).
//
// The node passes over a token that is no session, serves the request as one that came without it, and says so on
// whatever answer that request gets: one challenge of `WWW-Authenticate`, `Bearer error="invalid_token"`
// (host/passed-over.ts). A chain service cannot send that header; and it can answer any status, 401 and 403 too, in
// words of its own. Before this the host read the STATUS: a 401 or a 403 at a query was "the network no longer takes
// this sign-in", the frames were asked for the token again, and where their key store had no other, three seconds on
// the session was over on every page of every app. So an app's service that refused one read of its own plugin with
// a 403 signed the person out everywhere, under a token the node took.
//
//   - WITHOUT THE SIGN, to a request that carried a token: the service's own word about that query, whatever the
//     status. The query fails in the service's words; nobody is asked for a token, no session ends, and the next
//     query goes out under the same token.
//   - WITH THE SIGN, whatever the status (a 200 too): the token is not taken. The query fails as not signed in, and
//     what came with the answer is not handed on: it was made for nobody. The frames are asked for the token.
//   - A REQUEST THAT CARRIED NO TOKEN can get no sign. The node's 401 there says "sign in", as before; a 403 is the
//     service's word there too.
//
// AN APP'S FILE IS READ BY THE SAME RULE (deps.ts `loadPlugin`): an answer at the file's path that carries the sign is
// no answer about the file, whatever its status. It is not started as the plugin (a 200), and it is not kept as "the
// app has no client plugin" (a 404): the road is the sign-in's, as for a query. That is held in the second part, at
// the host, which is where an answer about the file is kept.
//
// Two parts, each with the least that stands in: deps.ts alone; then a real host, deps.ts and the frames' end
// (remote.ts) together, with a faked clock. THE NODE IS WRITTEN INTO THE TEST: each answer is the status, the body
// and the `WWW-Authenticate` a page is handed. Every query here goes to a host of the network (`sibling`). An outside
// host's answer reaches the host as a status, a content type and a body, with no header at all (host.ts `outside`):
// nothing of it can be read for the sign.
import { afterEach, describe, expect, it, vi } from "vitest";

import type { HostCall } from "./broker";
import { type Environment, makeDeps } from "./deps";
import { type Channel, ClientHost, type HostDeps, type Payload, toHex } from "./host";
import { type FromHost, type Port, type ToHost, remoteHost, serveHost } from "./remote";
import { memorySubscribed } from "./subscribed";
import { channelOf } from "../test/named";

/** The sign as the node writes it (packages/local/XHttp/src/XHttp.cpp `passedOverValue`). */
const SIGN = 'Bearer error="invalid_token"';
const GRAPHQL = "application/graphql";
const NOT_SIGNED_IN = "not-signed-in: the network no longer takes this sign-in";

const text = (s: string) => new TextEncoder().encode(s);
const turns = () => new Promise((r) => setTimeout(r, 10));

/** One answer of the node, as a page of another origin is handed it: the status, the body, and the `WWW-Authenticate` (none: the answer has no such header). */
type Said = { status: number; body: string; challenges?: string };

/** A service's own refusals, in its own words: no sign comes with them. */
const SERVICE_403: Said = { status: 403, body: "not yours" };
const SERVICE_401: Said = { status: 401, body: "members only" };
/** The node's answers to a request whose token it passed over: refused where nobody else pays, answered as nobody's at a door that answers everybody, and whatever else the request came to. */
const SIGNED_401: Said = { status: 401, body: '{"error":"sign-in required"}', challenges: SIGN };
const SIGNED_403: Said = { status: 403, body: "not yours", challenges: SIGN };
const SIGNED_200: Said = { status: 200, body: "made for nobody", challenges: SIGN };
const SIGNED_404: Said = { status: 404, body: "The resource '/graphql' was not found", challenges: SIGN };
const SIGNED_BESIDE: Said = { status: 200, body: "made for nobody", challenges: `Basic realm="up", ${SIGN}` };
/** The node's refusal of a request that came with no token at all. */
const SIGN_IN_REQUIRED: Said = { status: 401, body: '{"error":"sign-in required"}' };
const ANSWERED: Said = { status: 200, body: "the answer" };

/**
 * THE NODE: each query is answered with the next of `script` (the last one again when they run out). What it was
 * sent is kept: the `Authorization` each query came under (undefined: none).
 */
const node = (...script: Said[]) => {
    const under: (string | undefined)[] = [];
    let next = 0;
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init?: { headers?: Record<string, string> }) => {
            // (Whether the service takes compiled queries, asked once of each: it publishes no schema, so the text goes to `/graphql`.)
            if (url.endsWith("/pql-schema")) return new Response("", { status: 404 });
            under.push(init?.headers?.Authorization);
            const said = script[Math.min(next++, script.length - 1)];
            return new Response(said.body, { status: said.status, headers: { "Content-Type": "text/plain", ...(said.challenges === undefined ? {} : { "WWW-Authenticate": said.challenges }) } });
        }),
    );
    return { under };
};

const sibling = (app: string, path: string) => `https://${app}.example${path}`;

// ------------------------------------------------------------ deps.ts alone

describe("a query's answer, as deps.ts reads it (`send`)", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** deps.ts as a host is given it, under `token` (null: none), and how often it said that the sign-in was refused. */
    const given = async (token: string | null) => {
        const refused = vi.fn();
        const deps = await makeDeps({
            user: "alice",
            token: () => token ?? undefined,
            chain: "c0ffee",
            session: 1,
            sibling,
            submit: async () => ({ block: 0, floor: 0 }),
            refused,
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
        } as unknown as Environment);
        return { deps, told: () => refused.mock.calls.length };
    };
    type Road = "read" | "query" | "stamped";
    /**
     * One question the node answers `said`, on a road of deps.ts (a plugin's `read`; the host's own `query`; the
     * network's name, `stamped`), under `token` (null: none): the `Authorization` the node saw it come under, what it
     * came to ("answered: <the body>", or the words it failed with), and how often the sign-in was said to be refused.
     */
    const asked = async (said: Said, road: Road = "read", token: string | null = "a-token") => {
        const { under } = node(said);
        const { deps, told } = await given(token);
        const body = text("{ balances }");
        const asking: Promise<Uint8Array | { body: Uint8Array }> = road === "read" ? deps.read("tokens", GRAPHQL, body) : road === "query" ? deps.query("tokens", GRAPHQL, body) : deps.stamped("tokens", GRAPHQL, body);
        const came = await asking.then(
            (answer) => `answered: ${new TextDecoder().decode(answer instanceof Uint8Array ? answer : answer.body)}`,
            (e: Error) => e.message,
        );
        return { under, came, told: told() };
    };
    /** The request came under the token, and under no other. */
    const UNDER_THE_TOKEN = ["Bearer a-token"];
    /** The request came with no `Authorization` at all. */
    const UNDER_NONE = [undefined];

    it.each([
        ["a. A 403 WITH NO SIGN", SERVICE_403, "refused: the node refused the query (403): not yours"],
        ["b. A 401 WITH NO SIGN", SERVICE_401, "refused: the node refused the query (401): members only"],
    ])("%s, to a plugin's read under a token: the service's own word. The read fails in the service's words, and nobody is told that the sign-in was refused", async (_what, said, words) => {
        expect(await asked(said)).toEqual({ under: UNDER_THE_TOKEN, came: words, told: 0 });
    });

    it.each([
        ["c. A 401 WITH THE SIGN (the node refused the request: nobody else pays)", SIGNED_401],
        ["d. A 403 WITH THE SIGN", SIGNED_403],
        ["e. A 200 WITH THE SIGN (a door that answers everybody: what came with it was made for nobody, and is not handed on)", SIGNED_200],
        ["A 404 WITH THE SIGN (the service has no such door)", SIGNED_404],
        ["THE SIGN AS ONE MEMBER BESIDE ANOTHER CHALLENGE, on a 200", SIGNED_BESIDE],
    ])("%s, to a plugin's read: the token is not taken. The read fails as not signed in, and the sign-in is said to be refused, once", async (_what, said) => {
        expect(await asked(said)).toEqual({ under: UNDER_THE_TOKEN, came: NOT_SIGNED_IN, told: 1 });
    });

    it("A REQUEST THAT CARRIED NO TOKEN, refused 401 by the node (it can carry no sign): not signed in, as before, and it is said", async () => {
        expect(await asked(SIGN_IN_REQUIRED, "read", null)).toEqual({ under: UNDER_NONE, came: NOT_SIGNED_IN, told: 1 });
    });

    it("A REQUEST THAT CARRIED NO TOKEN, refused 403: the service's own word there too, and nothing is said", async () => {
        expect(await asked(SERVICE_403, "read", null)).toEqual({ under: UNDER_NONE, came: "refused: the node refused the query (403): not yours", told: 0 });
    });

    it("THE HOST'S OWN QUESTION (`query`) answered with the sign: not signed in, and it is said, as for a plugin's read", async () => {
        expect(await asked(SIGNED_200, "query")).toEqual({ under: UNDER_THE_TOKEN, came: NOT_SIGNED_IN, told: 1 });
    });

    it("THE NETWORK'S NAME (`stamped`) answered with the sign: that question fails as not signed in, and NOBODY IS TOLD (it never puts the sign-in in doubt)", async () => {
        expect(await asked(SIGNED_200, "stamped")).toEqual({ under: UNDER_THE_TOKEN, came: NOT_SIGNED_IN, told: 0 });
    });
});

// ------------------------------------- the host, deps.ts and the frames' end

/** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, contract (it says 4), _initialize. */
const smallest = (): Uint8Array => {
    const name = (s: string) => [s.length, ...new TextEncoder().encode(s)];
    const section = (id: number, body: number[]) => [id, body.length, ...body];
    const exported = (what: string, kind: number, index: number) => [...name(what), kind, index];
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
    const timers: { at: number; run: () => void }[] = [];
    const setTimeout = (run: () => void, ms: number) => timers.push({ at: clock.now + ms, run });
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
    return { clock, setTimeout, pass };
};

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

const request = { content_type: GRAPHQL, body: toHex(text("{ balances }")) };
/** What a plugin's call is answered when the node answered `ANSWERED` (`query`: the bytes; `read`: the bytes and the block, which this node does not say). */
const answeredAs = (method: string) => `ok ${JSON.stringify(method === "query" ? toHex(text(ANSWERED.body)) : { body: toHex(text(ANSWERED.body)), block: null })}`;

/**
 * ONE TAB: a page of the wallet whose plugin follows its service, live, on a real host. THE HOST IS GIVEN ITS TOKEN,
 * ITS READS AND WHO TO TELL AS THE WORKER AND THE FRAME GIVE THEM (worker.ts, frame.ts): made by deps.ts (`makeDeps`)
 * from the frames' end's services (remote.ts `serveHost`), not handed over here. The frame said hello with the token
 * "old"; `store`: what its key store answers when the frames' end asks for the token again (`renew`).
 *
 * `file`: where the wallet's client plugin comes from. "made here": a smallest one, with no request, and the plugin
 * then follows its service, so the page is live. "asked of the node": by deps.ts's own `loadPlugin`, of the app's site
 * as the test plays it (`site`); the page is as those answers leave it, and nothing follows anything.
 */
const tab = async (store: () => string | undefined, file: "made here" | "asked of the node" = "made here") => {
    const time = faked();
    const asked = { renew: 0 };
    const connections: Fake[] = [];
    /** What the plugins' calls of the host were answered, as "<the call> <ok | error> <the value>". */
    const answers: string[] = [];
    let host!: { hostCall(call: HostCall): void };
    const connect = serveHost(
        async (_hello, services) => {
            const given = await makeDeps({
                user: "alice",
                token: services.token,
                chain: "c0ffee",
                session: 1,
                sibling,
                submit: services.submit,
                refused: services.refused,
                outside: services.outside,
                log: () => undefined,
            } as Environment);
            const told = given.refused;
            const made = new ClientHost({
                user: "alice",
                chain: "c0ffee",
                session: 1,
                token: () => given.token(),
                ...(told ? { refused: () => told() } : {}),
                read: given.read,
                subscribed: memorySubscribed([]),
                loadPlugin: file === "asked of the node" ? given.loadPlugin : async () => new WebAssembly.Module(smallest() as BufferSource),
                // (The host's one request when a socket that was not live speaks again: the chain's id and head.)
                headStamp: async () => 0,
                socket: {
                    codec: { pack: (packed: unknown) => packed, unpack: () => ({ type: "subscribed" }), blockEvent: () => undefined },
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
            const inner = made as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
            inner.start = async () => void (inner.broker = { listen: () => undefined, addPlugin: () => nothing, setFuelApp: () => undefined });
            inner.answer = (id, method, json) => void answers.push(`${id} ${method} ${json}`);
            host = inner;
            return made;
        },
        () => undefined,
        { now: () => time.clock.now, setTimeout: (run, ms) => void time.setTimeout(run, ms) },
    );
    const ports = pair();
    connect(ports.host);
    const frame = remoteHost(
        ports.frame,
        { t: "hello", user: "alice", token: "old", chain: "c", siblingTemplate: "https://x-app-placeholder.example/", lock: "lock-a" },
        async () => ({}),
        async () => ((asked.renew += 1), store()),
        () => undefined,
    );
    const said: Payload[] = [];
    const wallet: Channel = channelOf({ app: "tokens", send: (payload) => void said.push(payload) });
    const states = () => said.flatMap((p) => (p.kind === "state" ? [`${p.state.status}${p.state.reason ? `: ${p.state.reason}` : ""}`] : []));
    frame.attach(wallet);
    await turns();
    const call = (method: string, id: number) =>
        host.hostCall({ id, from: "tokens", app: "tokens", origin: "tokens", root: 7, notification: false, method, json: JSON.stringify({ request }) } as unknown as HostCall);
    let live = 0;
    if (file === "made here") {
        // The plugin follows its service, and the node says the socket is subscribed: the page is live.
        call("subscribe", 1);
        connections[0].onopen({});
        connections[0].onmessage({ data: new ArrayBuffer(1) });
        await turns();
        live = states().length;
    }
    return {
        time,
        asked,
        /** The plugin asks its service (`query` or `read`), as the host's call `id`. */
        ask: async (method: string, id: number) => {
            call(method, id);
            await turns();
        },
        /** What the host's call `id` was answered. */
        answered: (id: number) => answers.filter((one) => one.startsWith(`${id} `)).map((one) => one.slice(`${id} `.length)),
        /** What the page was told of its state since it was live. */
        since: () => states().slice(live),
    };
};

/** How long the frames' end waits for another token before it ends the session (remote.ts `TOKEN_WAIT_MS`). */
const TOKEN_WAIT_MS = 3000;

describe("a plugin's query that its SERVICE refuses, under a token the node takes", () => {
    afterEach(() => vi.unstubAllGlobals());

    const refusals: [string, string, Said, string][] = [
        ["a. A 403 with no sign", "query", SERVICE_403, "refused: the node refused the query (403): not yours"],
        ["a. A 403 with no sign", "read", SERVICE_403, "refused: the node refused the query (403): not yours"],
        ["b. A 401 with no sign", "query", SERVICE_401, "refused: the node refused the query (401): members only"],
        ["b. A 401 with no sign", "read", SERVICE_401, "refused: the node refused the query (401): members only"],
    ];

    it.each(refusals)("%s at the plugin's `%s`: THE CALL FAILS IN THE SERVICE'S WORDS", async (_what, method, said, words) => {
        node(said);
        const t = await tab(() => "old");
        await t.ask(method, 101);
        expect(t.answered(101)).toEqual([`error ${JSON.stringify(words)}`]);
    });

    it.each(refusals)("%s at the plugin's `%s`: NOTHING OF THE SIGN-IN'S FOLLOWS. No frame is asked for the token; three seconds on, and a minute on, no page is told anything; and the next query goes out under the same token and is answered", async (_what, method, said) => {
        const sent = node(said, ANSWERED);
        const t = await tab(() => "old");
        await t.ask(method, 101);
        t.time.pass(TOKEN_WAIT_MS);
        await turns();
        t.time.pass(60_000);
        await turns();
        await t.ask(method, 102);
        expect({ renew: t.asked.renew, told: t.since(), under: sent.under, next: t.answered(102) }).toEqual({
            renew: 0,
            told: [],
            under: ["Bearer old", "Bearer old"],
            next: [answeredAs(method)],
        });
    });
});

describe("a plugin's query whose answer carries the node's sign: the token is not taken, and the road is the sign-in's, whole", () => {
    afterEach(() => vi.unstubAllGlobals());

    it.each([
        ["c. A 401 with the sign", SIGNED_401],
        ["d. A 403 with the sign", SIGNED_403],
        ["e. A 200 with the sign (what came with it is not handed on)", SIGNED_200],
    ])("%s: the call fails as not signed in and the frames are asked for the token, once; THEIR KEY STORE HAS NO OTHER, so three seconds on, and not before, the session is over and the page is told to sign in again", async (_what, said) => {
        node(said);
        const t = await tab(() => "old");
        await t.ask("read", 101);
        const renew = t.asked.renew;
        t.time.pass(TOKEN_WAIT_MS - 1);
        await turns();
        const before = t.since();
        t.time.pass(1);
        await turns();
        expect({ answered: t.answered(101), renew, before, after: t.since().at(-1) }).toEqual({
            answered: [`error ${JSON.stringify(NOT_SIGNED_IN)}`],
            renew: 1,
            before: [],
            after: expect.stringMatching(/^stale: signed-out: .*sign in again$/),
        });
    });

    it("e. A 200 with the sign, and THE KEY STORE HAS ANOTHER TOKEN: it is taken, nobody is signed out, and the next query goes out under it and is answered", async () => {
        const sent = node(SIGNED_200, ANSWERED);
        const t = await tab(() => "new");
        await t.ask("read", 101);
        t.time.pass(TOKEN_WAIT_MS);
        await turns();
        await t.ask("read", 102);
        expect({ renew: t.asked.renew, under: sent.under, next: t.answered(102), signedOut: t.since().filter((state) => /signed-out/.test(state)) }).toEqual({
            renew: 1,
            under: ["Bearer old", "Bearer new"],
            next: [answeredAs("read")],
            signedOut: [],
        });
    });
});

// ------------------------------------------------- an app's file, at the host

/** One answer at an app's client plugin's file: the status, the `WWW-Authenticate` (none: no such header), and whether what it holds is a client plugin. */
type Filed = { status: number; challenges?: string; plugin?: true };
/** The site's stored file, and its "there is none": the same for everyone, and never with the sign. */
const THE_FILE: Filed = { status: 200, plugin: true };
const NO_FILE: Filed = { status: 404 };
/** What comes with the sign at a file's path: the answer of a server that is told who asks, and was told "nobody". */
const SIGNED_FILE: Filed = { status: 200, plugin: true, challenges: SIGN };
const SIGNED_NO_FILE: Filed = { status: 404, challenges: SIGN };

/**
 * THE APP'S SITE: each asking for its client plugin's file is answered with the next of `script` (the last one again
 * when they run out). The `Authorization` each asking came under is kept.
 */
const site = (...script: Filed[]) => {
    const under: (string | undefined)[] = [];
    let next = 0;
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init?: { headers?: Record<string, string> }) => {
            if (!url.endsWith("/client/client-plugin.wasm")) return new Response("", { status: 404 });
            under.push(init?.headers?.Authorization);
            const said = script[Math.min(next++, script.length - 1)];
            return new Response(said.plugin ? (smallest() as BodyInit) : "", {
                status: said.status,
                headers: { "Content-Type": said.plugin ? "application/wasm" : "text/plain", ...(said.challenges === undefined ? {} : { "WWW-Authenticate": said.challenges }) },
            });
        }),
    );
    return { under };
};

/** How long a test waits for what it names to have happened. */
const SOON = { timeout: 3000, interval: 10 };

describe("an app's client plugin file whose answer carries the node's sign (deps.ts `loadPlugin`): no answer about the file, and the host keeps none", () => {
    afterEach(() => vi.unstubAllGlobals());

    it.each([
        ["A 404 WITH THE SIGN IS NOT KEPT AS `has no client plugin`", SIGNED_NO_FILE],
        ["A 200 WITH THE SIGN IS NOT STARTED AS THE PLUGIN", SIGNED_FILE],
    ])("%s: the frames are asked for the token, once; THEIR KEY STORE HAS ANOTHER, and the page is served again under it: the file is asked for again, and the plugin that answer brings runs", async (_what, said) => {
        const sent = site(said, THE_FILE);
        const t = await tab(() => "new", "asked of the node");
        await vi.waitFor(() => expect(t.since().at(-1)).toBe("live"), SOON);
        expect({ under: sent.under, renew: t.asked.renew, told: t.since() }).toEqual({ under: ["Bearer old", "Bearer new"], renew: 1, told: ["starting", "starting", "live"] });
    });

    it.each([
        ["A 404 WITH THE SIGN", SIGNED_NO_FILE],
        ["A 200 WITH THE SIGN", SIGNED_FILE],
    ])("%s, and THEIR KEY STORE HAS NO OTHER TOKEN: the file is asked for once and the frames once, and three seconds on the session is over and the page is told to sign in again", async (_what, said) => {
        const sent = site(said);
        const t = await tab(() => "old", "asked of the node");
        await vi.waitFor(() => expect(t.asked.renew).toBe(1), SOON);
        const before = t.since();
        t.time.pass(TOKEN_WAIT_MS);
        await vi.waitFor(() => expect(t.since().at(-1)).toMatch(/^stale: signed-out: .*sign in again$/), SOON);
        expect({ under: sent.under, renew: t.asked.renew, before }).toEqual({ under: ["Bearer old"], renew: 1, before: ["starting"] });
    });

    it("A 404 WITH NO SIGN is the node's word that the app has none: the host keeps it (the page is told so), and nobody is asked for a token", async () => {
        const sent = site(NO_FILE, THE_FILE);
        const t = await tab(() => "new", "asked of the node");
        await vi.waitFor(() => expect(t.since().at(-1)).toBe("stale: tokens has no client plugin"), SOON);
        expect({ under: sent.under, renew: t.asked.renew }).toEqual({ under: ["Bearer old"], renew: 0 });
    });

    it("A 200 WITH NO SIGN is the file: the plugin runs, and nobody is asked for a token", async () => {
        const sent = site(THE_FILE);
        const t = await tab(() => "new", "asked of the node");
        await vi.waitFor(() => expect(t.since().at(-1)).toBe("live"), SOON);
        expect({ under: sent.under, renew: t.asked.renew, told: t.since() }).toEqual({ under: ["Bearer old"], renew: 0, told: ["starting", "live"] });
    });
});

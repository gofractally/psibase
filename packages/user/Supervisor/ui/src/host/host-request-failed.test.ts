// @vitest-environment node
// A REQUEST THAT FAILED AS A REQUEST, ON A READ'S ROAD, IS TOLD WITH THE KIND `host` (deps.ts `send`).
//
// A failure reaches a client plugin as "<kind>: <sentence>". A text that begins with no kind is read there as THE
// ANSWERING MODULE'S OWN WORD (rust/psibase_client_plugin/src/lib.rs `failure_parts`): a plugin may show it to a
// person as its service's, or act on it as a refusal. A request that failed as a request is the host's to name:
// the kind `host` (the host could not do what was asked of it: no key, no network).
//
//   - IN THE CLASS: the two awaits of `send` that are the request itself. The node was not reached (the browser's
//     `fetch` threw: no network, the node gone, an answer this origin may not read); or a 200's body broke off
//     while it came. The sentence of what was thrown stands after the kind AS IT IS: every browser has its own,
//     and none is read here.
//   - NOT IN THE CLASS: an answer of the node, whatever its status. A refusal is `refused`, with its status and
//     the node's words (with no words where they did not arrive: the status was read); an answer with the node's
//     sign is `not-signed-in`.
//
// Which of the two a failure is, is decided by where the request ended, never by a word of the sentence.
//
// AND `refused` IS NOT PUT OVER A REQUEST'S OWN FAILURE. Two places put words of their own over a failed read of a
// service's ANSWER, which is read with a lookup of account names at Accounts: a read (pql.ts `graphql`: "the
// service's answer cannot be read") and a subscription's update (host.ts `next`: "the account names for this
// subscription could not be loaded"). Where the lookup's request failed as a request, each hands that failure on
// as it is. They know it by A MARK ON THE FAILURE that the door sets (failure.ts `failedAsRequest`), never by
// its words.
//
// Five parts: deps.ts alone, on its three roads (a plugin's `read`; the host's own `query`; the network's name,
// `stamped`); a real host over the same deps.ts, for each call of a plugin that reads the node through that door;
// the mark at the door; then its two readers, a read and a subscription of a service that takes compiled queries
// (the service of pql.test.ts's fixture). THE NODE IS WRITTEN INTO THE TEST: what `fetch` does with each request.
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountNumber, accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { HostCall } from "./broker";
import { type Environment, makeDeps } from "./deps";
import { failedAsRequest } from "./failure";
import { ClientHost, type HostDeps, fromHex, toHex } from "./host";
import fixture from "./pql-fixture.json";
import { memorySubscribed } from "./subscribed";

const GRAPHQL = "application/graphql";
/** The sign as the node writes it on an answer to a request whose token it passed over (host/passed-over.ts). */
const SIGN = 'Bearer error="invalid_token"';
const NOT_SIGNED_IN = "not-signed-in: the network no longer takes this sign-in";

/** The sentence a browser throws where a request could not be made (this one is Chromium's). */
const NOT_MADE = "Failed to fetch";
/** The sentence a browser throws where a body is read whose connection was lost. */
const BROKE_OFF = "network error";

const text = (s: string) => new TextEncoder().encode(s);

/**
 * What the node does with a query: it is NOT REACHED (the browser's `fetch` throws, for every address); or it
 * answers `status` and `body` (`challenges`: its `WWW-Authenticate`; none: the answer has no such header).
 * `breaksOff`: the status and the headers arrive, and the connection is lost once half of the body came.
 */
type Said = "not reached" | { status: number; body: string; challenges?: string; breaksOff?: true };

/** A body of which the first half arrives; the read after it fails as a lost connection does. */
const halfThenLost = (body: string) => {
    let sent = false;
    return new ReadableStream<Uint8Array>({
        pull(controller) {
            if (sent) return controller.error(new TypeError(BROKE_OFF));
            sent = true;
            controller.enqueue(text(body.slice(0, Math.ceil(body.length / 2))));
        },
    });
};

/** THE NODE: every query is done with as `said` says. */
const node = (said: Said) => {
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string) => {
            if (said === "not reached") throw new TypeError(NOT_MADE);
            // (Whether the service takes compiled queries, asked once of each: it publishes no schema, so the text goes to `/graphql`.)
            if (url.endsWith("/pql-schema")) return new Response("", { status: 404 });
            return new Response(said.breaksOff ? halfThenLost(said.body) : said.body, {
                status: said.status,
                headers: { "Content-Type": "text/plain", ...(said.challenges === undefined ? {} : { "WWW-Authenticate": said.challenges }) },
            });
        }),
    );
};

/** deps.ts as a host is given it, under a token, and how often it said that the sign-in was refused. */
const given = async () => {
    const refused = vi.fn();
    const deps = await makeDeps({
        user: "alice",
        token: () => "a-token",
        chain: "c0ffee",
        session: 1,
        sibling: (app: string, path: string) => `https://${app}.example${path}`,
        submit: async () => ({ id: "", block: 0, floor: 0 }),
        refused,
        outside: () => Promise.reject(new Error("no outside request in this test")),
        log: () => undefined,
    } as unknown as Environment);
    return { deps, told: () => refused.mock.calls.length };
};

// ------------------------------------------------------------ deps.ts alone

describe("a query whose request failed as a request, as deps.ts tells it (`send`)", () => {
    afterEach(() => vi.unstubAllGlobals());

    type Road = "read" | "query" | "stamped";
    const ROADS: Road[] = ["read", "query", "stamped"];
    /** One question on a road of deps.ts, to a node that does `said` with it: the words it failed with ("answered" if it did not), and how often the sign-in was said to be refused. */
    const asked = async (said: Said, road: Road) => {
        node(said);
        const { deps, told } = await given();
        const body = text("{ balances }");
        const asking: Promise<unknown> = road === "read" ? deps.read("tokens", GRAPHQL, body) : road === "query" ? deps.query("tokens", GRAPHQL, body) : deps.stamped("tokens", GRAPHQL, body);
        const came = await asking.then(
            () => "answered",
            (e: Error) => e.message,
        );
        return { came, told: told() };
    };

    // FAULT CAUGHT: what `fetch` threw is thrown on as it came, and a plugin reads the browser's sentence as its own
    // service's word. Or the failure is told as the sign-in's (somebody is told it was refused).
    it.each(ROADS)("THE NODE WAS NOT REACHED (the browser's `fetch` threw), at `%s`: the kind `host`, the browser's sentence after it as it is, and nobody is told that the sign-in was refused", async (road) => {
        expect(await asked("not reached", road)).toEqual({ came: `host: ${NOT_MADE}`, told: 0 });
    });

    // FAULT CAUGHT: only `fetch` is in the class, and a body that broke off is thrown on as the browser said it.
    it.each(ROADS)("A 200 WHOSE BODY BROKE OFF while it came, at `%s`: the kind `host`, the browser's sentence after it as it is", async (road) => {
        expect(await asked({ status: 200, body: "the answer", breaksOff: true }, road)).toEqual({ came: `host: ${BROKE_OFF}`, told: 0 });
    });

    // FAULT CAUGHT: every failure of `send` is given the kind `host`, and a plugin can no longer tell a refusal of
    // its service, or a sign-in the node no longer takes, from a network that is away. Or (the third) a refusal whose
    // words did not arrive is thrown on as the browser's sentence, with no kind at all.
    it.each<[string, Said, string, number]>([
        ["A 503", { status: 503, body: "busy" }, "refused: the node refused the query (503): busy", 0],
        ["A 404", { status: 404, body: "The resource '/graphql' was not found" }, "refused: the node refused the query (404): The resource '/graphql' was not found", 0],
        ["A 503 WHOSE WORDS DID NOT ARRIVE (its body broke off; its status was read)", { status: 503, body: "busy", breaksOff: true }, "refused: the node refused the query (503): ", 0],
        ["AN ANSWER WITH THE NODE'S SIGN", { status: 401, body: '{"error":"sign-in required"}', challenges: SIGN }, NOT_SIGNED_IN, 1],
    ])("%s is AN ANSWER OF THE NODE, and no failure of the request: it is told as it is, to the letter", async (_what, said, words, told) => {
        expect(await asked(said, "read")).toEqual({ came: words, told });
    });
});

// ------------------------------------------------- the host over deps.ts

describe("a plugin's calls that read the node through that door (host.ts over deps.ts), when the node is not reached", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** A host whose reads are deps.ts's own, over a node that is not reached. */
    const host = async () => {
        node("not reached");
        const { deps } = await given();
        const replies: { id: number; method: string; json: string }[] = [];
        const made = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            read: deps.read,
            query: deps.query,
            pql: deps.pql,
            // (The key directory is read before the vault is asked for anything.)
            appKeys: async () => {
                throw new Error("the vault is not asked in this test");
            },
            subscribed: memorySubscribed(),
            now: () => 0,
            setTimeout: (run: () => void) => queueMicrotask(run),
            clearTimeout: () => undefined,
            log: () => undefined,
        } as unknown as HostDeps);
        const inner = made as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
        inner.answer = (id, method, json) => void replies.push({ id, method, json });
        /** `app`'s plugin asks the host, as the broker hands the call on; its answer. */
        return async (app: string, method: string, args: unknown) => {
            inner.hostCall({ id: 1, from: app, app, origin: app, root: 0, own: false, notification: false, confirm: false, method, json: JSON.stringify(args) } as HostCall);
            for (let i = 0; i < 50 && replies.length === 0; ++i) await new Promise((r) => setTimeout(r, 0));
            const reply = replies[0];
            return reply && { method: reply.method, value: JSON.parse(reply.json) as unknown };
        };
    };

    const request = { content_type: GRAPHQL, body: toHex(text("{ balances }")) };
    /** An account whose name is stored on the chain (its number says nothing of its spelling): naming it is a read of the node. */
    const LONG = "a-very-long-account-name";
    /** [the plugin's app, its call of the host, the call's arguments]. The key directory's plugin's ask reads the other account's published key first. */
    const CALLS: [string, string, object][] = [
        ["tokens", "query", { request }],
        ["tokens", "read", { request }],
        ["tokens", "read_at", { request, at_least: 5 }],
        ["tokens", "account_names", { numbers: [String(accountNumberFromString(LONG))] }],
        ["tokens", "account_of", { spelling: LONG }],
        ["key-roots", "key_ask", { to: "bob", app: "chat" }],
    ];

    // FAULT CAUGHT, each by the name of its call: the call's read fails in the browser's bare sentence, which the
    // plugin reads as a word of its own service; or the host puts words of its own over it.
    it.each(CALLS)("%s's plugin's `%s` fails with the kind `host` and the browser's sentence after it as it is", async (app, method, args) => {
        const call = await host();
        expect(await call(app, method, args)).toEqual({ method: "error", value: `host: ${NOT_MADE}` });
    });
});

// ------------------------------------------------- the mark at the door

describe("WHICH failure is a request's own is said by a mark on it, set at the door (failure.ts `failedAsRequest`)", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** A plugin's read at a node that does `said` with it: whether it failed, and whether its failure carries the mark. */
    const read = async (said: Said) => {
        node(said);
        const { deps } = await given();
        const error = await deps.read("tokens", GRAPHQL, text("{ balances }")).then(
            () => undefined,
            (e: unknown) => e,
        );
        return { failed: error instanceof Error, marked: failedAsRequest(error) };
    };

    // FAULT CAUGHT: the door sets no mark, and whoever comes after it can tell a request's own failure only by its words.
    it.each<[string, Said]>([
        ["THE NODE WAS NOT REACHED", "not reached"],
        ["A 200 WHOSE BODY BROKE OFF", { status: 200, body: "the answer", breaksOff: true }],
    ])("%s: the failure carries the mark", async (_what, said) => {
        expect(await read(said)).toEqual({ failed: true, marked: true });
    });

    // FAULT CAUGHT: an answer of the node carries the mark too, and a refusal of a service is handed on where the
    // host's own words belong over it.
    it.each<[string, Said]>([
        ["A 503", { status: 503, body: "busy" }],
        ["A 404", { status: 404, body: "The resource '/graphql' was not found" }],
        ["AN ANSWER WITH THE NODE'S SIGN", { status: 401, body: '{"error":"sign-in required"}', challenges: SIGN }],
    ])("%s is an answer of the node: its failure carries no mark", async (_what, said) => {
        expect(await read(said)).toEqual({ failed: true, marked: false });
    });
});

// ------------------------- an answer that is read with a lookup of names

/** The fixture's query whose answer names an account (pql.test.ts), and an account whose number does not spell its name: the answer's reader asks Accounts what it is called. */
const OWNER = fixture.cases.find((c) => c.text.includes("owner(account:"))!;
const STORED = "abcdefghijklmnopqrstuvwx";
/** The service's answer to that query, naming that account. */
const naming = () => {
    const answer = fromHex(OWNER.answer);
    new DataView(answer.buffer).setBigUint64(answer.length - 8, accountNumber(STORED), true);
    return answer;
};
/** Accounts' answer that has a name for no account. */
const NO_NAMES: Said = { status: 200, body: '{"data":{"accountNames":[]}}' };

/**
 * THE NODE, FOR A SERVICE THAT TAKES COMPILED QUERIES (`forum`): it publishes the fixture's schema and answers a
 * compiled query with `answer`. ACCOUNTS, asked what an account is called, does `names` with the question. Nothing
 * else is there.
 */
const forum = (answer: Uint8Array, names: Said) => {
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string) => {
            if (url === "https://forum.example/pql-schema") return new Response(fromHex(fixture.root), { status: 200 });
            if (url === "https://forum.example/pql") return new Response(answer as BodyInit, { status: 200 });
            if (url !== "https://accounts.example/graphql") return new Response("The resource was not found", { status: 404 });
            if (names === "not reached") throw new TypeError(NOT_MADE);
            return new Response(names.body, { status: names.status });
        }),
    );
};

describe("a read whose answer is read with a lookup of names (pql.ts `graphql`): `refused` is not put over a request's own failure", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** `forum`'s plugin's read of the query, answered by the service with `answer`: the words it failed with ("answered" if it did not). */
    const read = async (answer: Uint8Array, names: Said) => {
        forum(answer, names);
        const { deps } = await given();
        return deps.read("forum", GRAPHQL, text(OWNER.text)).then(
            () => "answered",
            (e: Error) => e.message,
        );
    };

    // FAULT CAUGHT: the reader puts its own words over every failure, and a network that is away while the names are
    // looked up is told as a refusal that names the service ("refused: forum: the service's answer cannot be read: ...").
    it("THE LOOKUP'S REQUEST FAILED AS A REQUEST (Accounts was not reached): the read fails with that failure as it is", async () => {
        expect(await read(naming(), "not reached")).toBe(`host: ${NOT_MADE}`);
    });

    // FAULT CAUGHT: the reader hands every failure on as it is, and what is wrong with an answer is told in bare
    // words that name no kind and no service.
    it.each<[string, Uint8Array, Said, string]>([
        ["ACCOUNTS ANSWERED, WITH A NAME FOR NO ACCOUNT", naming(), NO_NAMES, "refused: forum: the service's answer cannot be read: Incomplete account name lookup"],
        ["THE SERVICE'S ANSWER IS BYTES THE READER REFUSES (and Accounts is not asked)", naming().slice(0, 4), "not reached", "refused: forum: the service's answer cannot be read: the answer is not a pql response"],
    ])("%s: the read is refused in the reader's own words, to the letter", async (_what, answer, names, words) => {
        expect(await read(answer, names)).toBe(words);
    });
});

describe("a subscription whose answer is read with a lookup of names (host.ts `next`): `refused` is not put over a request's own failure", () => {
    afterEach(() => vi.unstubAllGlobals());

    /**
     * A host over deps.ts's own compiler, with an event socket that keeps what it is sent and is told what arrives
     * (as pql.test.ts makes one). `forum`'s plugin subscribes to the query; the service's answer arrives, naming the
     * account; Accounts does `names` with the lookup. What the plugin's call is answered.
     */
    const subscribed = async (names: Said) => {
        forum(naming(), names);
        const { deps } = await given();
        const replies: { id: number; method: string; json: string }[] = [];
        const sockets: { onopen: ((e: unknown) => void) | null; onmessage: ((e: unknown) => void) | null }[] = [];
        const arriving: unknown[] = [];
        const made = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            token: () => "a-token",
            subscribed: memorySubscribed(),
            pql: deps.pql,
            read: deps.read,
            socket: {
                codec: { pack: (request: unknown) => request, unpack: () => arriving.shift(), blockEvent: () => undefined },
                accountNumber: () => 1n,
                connect: () => {
                    const socket = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, send: () => undefined, close: () => undefined };
                    sockets.push(socket);
                    return socket;
                },
            },
            now: () => 0,
            setTimeout: (run: () => void) => queueMicrotask(run),
            clearTimeout: () => undefined,
            log: () => undefined,
        } as unknown as HostDeps);
        const inner = made as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
        inner.answer = (id, method, json) => void replies.push({ id, method, json });
        const request = { content_type: GRAPHQL, body: toHex(text(OWNER.text)) };
        inner.hostCall({ id: 1, from: "forum", app: "forum", origin: "forum", root: 0, own: false, notification: false, confirm: false, method: "subscribe", json: JSON.stringify({ request }) } as HostCall);
        for (let i = 0; i < 50 && sockets.length === 0 && replies.length === 0; ++i) await new Promise((r) => setTimeout(r, 0));
        sockets[0]?.onopen?.({});
        // (The service's answer to the subscription, as the socket hands it on: the host's first subscription is number 1.)
        arriving.push({ type: "result", sub: 1, block: 44, status: 200, body: naming() });
        sockets[0]?.onmessage?.({ data: new ArrayBuffer(0) });
        for (let i = 0; i < 50 && replies.length === 0; ++i) await new Promise((r) => setTimeout(r, 0));
        const reply = replies[0];
        return reply && { method: reply.method, value: JSON.parse(reply.json) as unknown };
    };

    // FAULT CAUGHT: the host puts its own words over every failure of the lookup, and a network that is away is told
    // to the plugin as a refusal ("refused: the account names for this subscription could not be loaded").
    it("THE LOOKUP'S REQUEST FAILED AS A REQUEST (Accounts was not reached): the subscription fails with that failure as it is", async () => {
        expect(await subscribed("not reached")).toEqual({ method: "error", value: `host: ${NOT_MADE}` });
    });

    // FAULT CAUGHT: the host hands every failure of the lookup on as it is, and the plugin is told the resolver's
    // bare words, with no kind.
    it("ACCOUNTS ANSWERED, WITH A NAME FOR NO ACCOUNT: the subscription is refused in the host's own words, to the letter", async () => {
        expect(await subscribed(NO_NAMES)).toEqual({ method: "error", value: "refused: the account names for this subscription could not be loaded" });
    });
});

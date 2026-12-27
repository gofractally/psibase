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
// Two parts: deps.ts alone, on its three roads (a plugin's `read`; the host's own `query`; the network's name,
// `stamped`); then a real host over the same deps.ts, for each call of a plugin that reads the node through that
// door. THE NODE IS WRITTEN INTO THE TEST: what `fetch` does with each request.
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { HostCall } from "./broker";
import { type Environment, makeDeps } from "./deps";
import { ClientHost, type HostDeps, toHex } from "./host";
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

// @vitest-environment node
// GraphQL text is compiled in the host (pql.ts): a plugin sends text and
// reads a GraphQL answer, and for a service that publishes a pql schema the
// wire carries the compiled query to `/pql`. The service here is the one of
// rust/psicl/src/pql.rs's tests: pql-fixture.json holds its schemas, and for
// each text the request THAT host sends and the answer it reads, so this
// host is held to the same bytes and the same JSON.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import type { HostCall } from "./broker";
import { BLOCK_EVENT_BIT, KIND_UI, eventOf } from "./codec";
import { type Environment, makeDeps } from "./deps";
import { PQL } from "./door";
import { type Channel, ClientHost, type HostDeps, type Stamped, fromHex, toHex } from "./host";
import * as psio from "../../../../../../external/psio/js/src/index";
import { GRAPHQL, OWN_NAMES, type PqlDeps, createPql, leafTypes, schemaHoldOff } from "./pql";
import fixture from "./pql-fixture.json";
import { memorySubscribed } from "./subscribed";
import { channelOf } from "../test/named";

type Case = (typeof fixture.cases)[number];
const bytes = (text: string) => new TextEncoder().encode(text);
const text = (body: Uint8Array) => new TextDecoder().decode(body);
const schemas = { root: fromHex(fixture.root), upgraded: fromHex(fixture.upgraded) };
const ID = "ab".repeat(32);

/**
 * The fixture's service: it publishes `publishes` (undefined: no schema; "unasked": the node refuses the
 * question) and answers a compiled query as `answers` does, for the user it is asked as.
 */
const service = (publishes: keyof typeof schemas | undefined | "unasked" | "a page", answers: Case["answeredBy"] = "root", user: string | null = null) => {
    const sent: string[] = [];
    // (`textDoor` false: the node has no `/graphql` for this service, and says "not found" as deps.ts tells it.)
    // (`throws`: the schema's fetch rejects, as a fetch does whose answer this origin may not read. `now`: the host's clock.)
    const state = { publishes, user, textDoor: true, throws: false, now: 1_000_000 };
    const deps: PqlDeps = {
        now: () => state.now,
        schema: async (app) => {
            sent.push(`GET ${app}/pql-schema`);
            if (state.throws) throw new TypeError("Failed to fetch");
            if (state.publishes === "unasked") return "unasked";
            if (state.publishes === "a page") return bytes("<!doctype html>");
            return state.publishes && schemas[state.publishes];
        },
        post: async (app, contentType, body, _tellRefused, atLeast): Promise<Stamped> => {
            if (contentType === GRAPHQL) {
                sent.push(`POST ${app}/graphql ${text(body)}`);
                if (app === "accounts") return { body: bytes('{"data":{"accountNames":["abcdefghijklmnopqrstuvwx"]}}'), block: 44 };
                if (!state.textDoor) throw new Error("refused: the node refused the query (404): The resource '/graphql' was not found");
                return { body: bytes('{"data":{"old":1}}'), block: 9, id: ID };
            }
            expect(contentType).toBe(PQL);
            const found = fixture.cases.find((c) => c.request === toHex(body) && c.answeredBy === answers && c.user === state.user);
            sent.push(`POST ${app}/pql ${found ? found.text : `?? ${toHex(body)}`}${atLeast ? ` at ${atLeast}` : ""}`);
            if (!found) throw new Error("this host sent a request the terminal's host does not send for any text of the fixture");
            return { body: fromHex(found.answer), block: 61, id: ID };
        },
    };
    return { pql: createPql(deps), sent, state };
};
const ask = async (pql: ReturnType<typeof createPql>, query: string, atLeast?: number) => {
    const answer = await pql.post("forum", GRAPHQL, bytes(query), true, atLeast);
    return { json: text(answer.body), block: answer.block };
};
const jsonOf = (query: string, user: string | null = null, answeredBy = "root") => fixture.cases.find((c) => c.text === query && c.user === user && c.answeredBy === answeredBy && c.json !== null)!.json as string;

describe("an account's name and its number", () => {
    it("are each other's inverse, as the chain writes them", () => {
        for (const name of ["a", "alice", "forum", "auth-sig", "x-http", "r-forum", "zzzzzzzzzz", "a1", "abc-def-gh"]) expect(accountName(accountNumber(name))).toBe(name);
        expect(accountName(0n)).toBe("");
        expect(accountName(accountNumber("http") + 1n)).toBe("http+1");
    });
});

describe("GraphQL text for a service that publishes a pql schema", () => {
    it("is compiled here and answered through `/pql`: the request and the answer are the terminal host's, the schema is fetched once", async () => {
        const { pql, sent } = service("root");
        const first = "{ thing(id: 7) { id big } mine }";
        // The data, 64-bit integers as numbers, and the refusal (nobody is signed in) as a field error beside it.
        const answer = await ask(pql, first, 60);
        expect(answer).toEqual({ json: jsonOf(first), block: 61 });
        expect(JSON.parse(answer.json).errors[0]).toMatchObject({ message: "sign in to read this", path: ["mine"] });
        expect(answer.json).toContain('"big":18446744073709551615');
        // One of the chain's own types as an argument and in the answer: an account by its name.
        expect((await ask(pql, '{ owner(account: "alice") }')).json).toBe('{"data":{"owner":"alice"}}');
        expect(sent).toEqual(["GET forum/pql-schema", `POST forum/pql ${first} at 60`, 'POST forum/pql { owner(account: "alice") }']);
    });
    it("resolves tagged AccountNumber results in Accounts with the answer's block before returning JSON", async () => {
        const owner = fixture.cases.find((c) => c.text.includes("owner(account:"))!;
        const name = "abcdefghijklmnopqrstuvwx";
        const wire = (id: bigint) => {
            const data = new Uint8Array(8);
            new DataView(data.buffer).setBigUint64(0, id, true);
            return toHex(data);
        };
        const sub = accountNumber(name) + 255n;
        const replace = (hex: string) => hex.replace(wire(accountNumber("alice")), wire(sub));
        const calls: string[] = [];
        const pql = createPql({
            schema: async () => schemas.root,
            post: async (app, contentType, body, _, block) => {
                if (app === "accounts") {
                    expect(contentType).toBe(GRAPHQL);
                    expect(block).toBe(61);
                    calls.push(text(body));
                    return { body: bytes(JSON.stringify({ data: { accountNames: [name] } })), block: 62 };
                }
                expect(toHex(body)).toBe(replace(owner.request));
                return { body: fromHex(replace(owner.answer)), block: 61 };
            },
        });
        const read = () => ask(pql, owner.text.replace("alice", name + "+255"));
        expect((await read()).json).toBe(JSON.stringify({ data: { owner: name + "+255" } }));
        await read();
        expect(calls).toEqual(['{ accountNames(accountNames:["#ozfpdizuzqoya"]) }']);
        // A subscription of the app's plugin is read with the app's part too: what its read brought, and nothing asked.
        const subscribed = await pql.compile("forum", owner.text.replace("alice", name + "+255"));
        expect(text(await subscribed!.read(fromHex(replace(owner.answer)), 61)!)).toBe(JSON.stringify({ data: { owner: name + "+255" } }));
        expect(calls).toHaveLength(1);
        // WHO IS ANSWERED decides whose names are used, not which service was asked: the host's own question
        // of the same service, with the same account in its answer, has Accounts asked for the host's own part.
        const own = async () => text((await pql.post("forum", GRAPHQL, bytes(owner.text.replace("alice", name + "+255")), true, undefined, OWN_NAMES)).body);
        expect(await own()).toBe(JSON.stringify({ data: { owner: name + "+255" } }));
        expect(calls).toHaveLength(2);
        await own();
        await read();
        expect(calls).toHaveLength(2);
        // The app's plugin's `account_names` is answered from the app's own part, and another app's is not.
        expect(await pql.accountNames("forum", [accountNumber(name)], 61)).toEqual([name]);
        expect(calls).toHaveLength(2);
        expect(await pql.accountNames("tokens", [accountNumber(name) + 3n], 61)).toEqual([name + "+3"]);
        expect(calls).toHaveLength(3);
        pql.resetNames();
        await read();
        expect(calls).toHaveLength(4);
    });
    it("restores account fields a plugin formatted again without touching memos, nested JSON in text or numbers", async () => {
        const { pql, sent } = service("root");
        const id = "#ozfpdizuzqoya";
        const name = "abcdefghijklmnopqrstuvwx";
        const memo = JSON.stringify({ issuer: id });
        // (`field`: the member the row's first account stands under. `issuer` and `trustee` are both among tokens' own.)
        const answer = (issuer: string, field = "issuer") => JSON.stringify({ memo, name: id, rows: [{ [field]: issuer, trustee: issuer + "+7", memo: id }] })
            .replace('"rows":', '"big":18446744073709551615,"rows":');
        expect(pql.displayAccounts("other", answer(id))).toBe(answer(id));
        expect(sent).toEqual([]);
        const first = pql.displayAccounts("tokens", answer(id));
        const next = pql.displayAccounts("tokens", "{}");
        expect(next).toBeInstanceOf(Promise);
        expect(pql.displayAccounts("other", "{}")).toBe("{}");
        expect(await first).toBe(answer(name));
        expect(await next).toBe("{}");
        expect(sent).toHaveLength(1);
        // ANOTHER APP's pages are not answered from what tokens' asking brought: Accounts is asked again, for it.
        // (The other app is `profiles`. Of its own view's members `account` is an account; `trustee` is not one of its
        // own, so there it stays the number the plugin wrote.)
        const own = (account: string) => answer(account, "account");
        const shown = own(name).replace(name + "+7", id + "+7");
        const profiles = pql.displayAccounts("profiles", own(id));
        // FAULT (one store of names for every app): answered at once from what tokens' asking brought; red here.
        expect(profiles).toBeInstanceOf(Promise);
        // FAULT (a member that is not the app's own shown as a name, `trustee` for `profiles`): red here.
        expect(await profiles).toBe(shown);
        expect(sent).toHaveLength(2);
        // Each again: from its own part, at once.
        // FAULT (an app's names not kept from one answer to its next): Accounts is asked again and the answer waits; red here.
        expect(pql.displayAccounts("profiles", own(id))).toBe(shown);
        expect(pql.displayAccounts("tokens", answer(id))).toBe(answer(name));
        expect(sent).toHaveLength(2);
    });
    it("a signed-in query is the same text; who asks is the session's, which goes with the request", async () => {
        const { pql } = service("root", "root", "alice");
        expect((await ask(pql, "{ mine }")).json).toBe('{"data":{"mine":"alice"}}');
    });
    // A service on its way from text to pql answers both doors, and its pql schema may lack fields its own
    // `/graphql` has (the installed Tokens of 2026-12-10: `history`). The host does not refuse those itself.
    it("a text the published schema does not have is sent as text to `/graphql`, where the service's own door (or the node's) answers it", async () => {
        const { pql, sent } = service("root");
        expect(await ask(pql, "{ nothing }", 60)).toEqual({ json: '{"data":{"old":1}}', block: 9 });
        // (The schema is not asked for again for each such text. And a text it has still goes to `/pql`.)
        expect((await ask(pql, '{ owner(account: "alice") }')).json).toBe('{"data":{"owner":"alice"}}');
        expect(await ask(pql, "{ nothing }")).toEqual({ json: '{"data":{"old":1}}', block: 9 });
        expect(sent).toEqual(["GET forum/pql-schema", "POST forum/graphql { nothing }", 'POST forum/pql { owner(account: "alice") }', "POST forum/graphql { nothing }"]);
    });
    it("where the node has no `/graphql` for the service at all, it is answered here in the compiler's words; any other failure of the text door is told as it is", async () => {
        const { pql, sent, state } = service("root");
        state.textDoor = false;
        const answer = JSON.parse((await ask(pql, "{ nothing }")).json);
        expect(answer.errors[0].message).toMatch(/^the query does not meet the service's schema: .*nothing/);
        expect(answer.data).toBeUndefined();
        expect(sent).toEqual(["GET forum/pql-schema", "POST forum/graphql { nothing }"]);
        const signedOut = createPql({
            schema: async () => schemas.root,
            post: async () => {
                throw new Error("not-signed-in: the network no longer takes this sign-in");
            },
        });
        await expect(ask(signedOut, "{ nothing }")).rejects.toThrow(/^not-signed-in: /);
    });
    it("a question about the schema is answered from it, and nothing is sent", async () => {
        const { pql, sent } = service("root");
        expect(JSON.parse((await ask(pql, "{ __schema { queryType { name } } }")).json).data.__schema.queryType.name).toBeTypeOf("string");
        expect(sent).toEqual(["GET forum/pql-schema"]);
    });
    it("queries of one service that start together ask for its schema once", async () => {
        const { pql, sent } = service("root");
        await Promise.all([ask(pql, "{ thing(id: 7) { id big } mine }"), ask(pql, '{ owner(account: "alice") }')]);
        expect(sent.filter((s) => s.startsWith("GET")).length).toBe(1);
    });
});

describe("a service that publishes no pql schema", () => {
    it("is asked for one once, and is sent the text at `/graphql` as it always was", async () => {
        for (const none of [undefined, "a page"] as const) {
            const { pql, sent } = service(none);
            for (let i = 0; i < 3; ++i) expect(await ask(pql, "{ old }")).toEqual({ json: '{"data":{"old":1}}', block: 9 });
            expect(sent).toEqual(["GET forum/pql-schema", "POST forum/graphql { old }", "POST forum/graphql { old }", "POST forum/graphql { old }"]);
        }
    });
    it("a node that refuses the question (a guest, who may ask `/graphql` only) decides nothing: text now, and asked again later", async () => {
        const { pql, sent, state } = service("unasked");
        expect((await ask(pql, "{ old }")).json).toBe('{"data":{"old":1}}');
        state.publishes = "root";
        // Not at once: a fetch that decided nothing is not repeated before a wait (below).
        expect((await ask(pql, "{ old }")).json).toBe('{"data":{"old":1}}');
        state.now += 1000;
        expect((await ask(pql, '{ owner(account: "alice") }')).json).toBe('{"data":{"owner":"alice"}}');
        expect(sent).toEqual(["GET forum/pql-schema", "POST forum/graphql { old }", "POST forum/graphql { old }", "GET forum/pql-schema", 'POST forum/pql { owner(account: "alice") }']);
    });
    // Seen 2026-12-10: `vserver`'s "not found" for `/pql-schema` has no Access-Control-Allow-Origin, so the
    // fetch THROWS in the supervisor's origin. The rejection failed the resource plugin's subscription,
    // nothing was remembered, the plugin subscribed again at once: about 600 fetches a second, for hours.
    it("a schema's fetch that THROWS decides nothing and fails nothing: the text goes to `/graphql`, and the schema is asked for again only after a wait that doubles, to a minute", async () => {
        const { pql, sent, state } = service(undefined);
        state.throws = true;
        const gets = () => sent.filter((s) => s.startsWith("GET")).length;
        // However often it is asked, reads and subscriptions alike: one fetch, and every text is answered.
        for (let i = 0; i < 200; ++i) expect((await ask(pql, "{ old }")).json).toBe('{"data":{"old":1}}');
        for (let i = 0; i < 200; ++i) expect(await pql.compile("forum", "{ old }")).toBeUndefined();
        expect(gets()).toBe(1);
        expect(sent.filter((s) => s.startsWith("POST forum/graphql")).length).toBe(200);
        // After 1 s once more, then 2 s, 4 s ... never sooner, and at most once a minute for ever.
        const waits = [1000, 2000, 4000, 8000, 16000, 32000, 60000, 60000, 60000];
        expect(waits.map((_, i) => schemaHoldOff(i + 1))).toEqual(waits);
        for (const [n, wait] of waits.entries()) {
            state.now += wait - 1;
            for (let i = 0; i < 50; ++i) await ask(pql, "{ old }");
            expect(gets()).toBe(n + 1);
            state.now += 1;
            for (let i = 0; i < 50; ++i) await ask(pql, "{ old }");
            expect(gets()).toBe(n + 2);
        }
        // Over an hour of a plugin asking without pause: about one fetch a minute.
        const before = gets();
        for (let second = 0; second < 3600; ++second) {
            state.now += 1000;
            await ask(pql, "{ old }");
        }
        expect(gets() - before).toBeLessThanOrEqual(60);
        // The day it answers ("not found": it takes text) is the last time it is asked.
        state.throws = false;
        state.now += 60_000;
        await ask(pql, "{ old }");
        const settled = gets();
        state.now += 10 * 3600_000;
        for (let i = 0; i < 50; ++i) await ask(pql, "{ old }");
        expect(gets()).toBe(settled);
    });
    it("a fetch that throws while a schema is held changes nothing: the schema held is used", async () => {
        const { pql, sent, state } = service("root");
        expect((await ask(pql, '{ owner(account: "alice") }')).json).toBe('{"data":{"owner":"alice"}}');
        state.throws = true;
        // (A text the schema does not have asks whether it is still the one: that fetch throws.)
        for (let i = 0; i < 20; ++i) expect((await ask(pql, "{ nothing }")).json).toBe('{"data":{"old":1}}');
        expect((await ask(pql, '{ owner(account: "alice") }')).json).toBe('{"data":{"owner":"alice"}}');
        expect(sent.filter((s) => s.startsWith("GET")).length).toBe(2);
    });
    it("anything that is not GraphQL text is carried as it is", async () => {
        const { pql, sent } = service("root");
        const compiled = fromHex(fixture.cases[2].request);
        expect(toHex((await pql.post("forum", PQL, compiled, true)).body)).toBe(fixture.cases[2].answer);
        expect(sent).toEqual(['POST forum/pql { owner(account: "alice") }']);
    });
});

describe("a service that was upgraded", () => {
    const query = "{ thing(id: 7) { id } }";
    it("says the query was compiled for other field definitions: the schema is fetched again and the query compiled and sent again, once", async () => {
        const { pql, sent, state } = service("root", "upgraded");
        // (Held from before the upgrade: a text only the old schema is needed for.)
        await ask(pql, "{ __schema { queryType { name } } }");
        state.publishes = "upgraded";
        expect((await ask(pql, query)).json).toBe(jsonOf(query, null, "upgraded"));
        expect(sent).toEqual(["GET forum/pql-schema", `POST forum/pql ${query}`, "GET forum/pql-schema", `POST forum/pql ${query}`]);
        // The new schema is the one held: nothing more is fetched.
        await ask(pql, "{ thing(id: 7, more: 1) { id } }");
        expect(sent.filter((s) => s.startsWith("GET")).length).toBe(2);
    });
    it("a text that only the new schema has is tried against the schema the service publishes now, once", async () => {
        const { pql, sent, state } = service("root", "upgraded");
        await ask(pql, "{ __schema { queryType { name } } }");
        state.publishes = "upgraded";
        expect((await ask(pql, "{ thing(id: 7, more: 1) { id } }")).json).toBe('{"data":{"thing":{"id":8}}}');
        expect(sent).toEqual(["GET forum/pql-schema", "GET forum/pql-schema", "POST forum/pql { thing(id: 7, more: 1) { id } }"]);
    });
    it("one that publishes one schema and answers by another is not asked a third time", async () => {
        const { pql, sent } = service("root", "upgraded");
        await ask(pql, "{ __schema { queryType { name } } }");
        const answer = JSON.parse((await ask(pql, query)).json);
        expect(answer.errors[0].message).toMatch(/other field definitions/);
        expect(sent).toEqual(["GET forum/pql-schema", `POST forum/pql ${query}`, "GET forum/pql-schema"]);
        // Nor is its schema fetched again for each further query: it was the one held (the wait of `ask`).
        for (let i = 0; i < 100; ++i) await ask(pql, query);
        expect(sent.filter((s) => s.startsWith("GET")).length).toBe(2);
    });
});

describe("over HTTP (deps.ts)", () => {
    afterEach(() => vi.unstubAllGlobals());
    it("a plugin's text reaches a pql service as a compiled query, as the user and with the floor; a text service as text", async () => {
        const sent: { url: string; method: string; headers: Record<string, string> }[] = [];
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init?: { method?: string; headers?: Record<string, string>; body?: Uint8Array }) => {
                sent.push({ url, method: init?.method ?? "GET", headers: init?.headers ?? {} });
                const reply = (status: number, body: Uint8Array) => ({
                    ok: status === 200,
                    status,
                    headers: { get: (name: string) => ({ "Psibase-Block": "50", "Psibase-Block-Id": ID })[name] ?? null },
                    arrayBuffer: async () => body.buffer.slice(body.byteOffset, body.byteOffset + body.byteLength),
                    text: async () => "The resource was not found",
                });
                if (url === "https://forum.example/pql-schema") return reply(200, schemas.root);
                if (url === "https://forum.example/pql") {
                    const signedIn = init?.headers?.Authorization === "Bearer alices-token";
                    const found = fixture.cases.find((c) => c.request === toHex(init!.body!) && c.answeredBy === "root" && c.user === (signedIn ? "alice" : null));
                    return found ? reply(200, fromHex(found.answer)) : reply(500, new Uint8Array());
                }
                if (url.endsWith("/graphql")) return reply(200, bytes('{"data":{"old":1}}'));
                return reply(404, new Uint8Array());
            }),
        );
        const deps = await makeDeps({
            user: "alice",
            token: () => "alices-token",
            chain: "c0ffee",
            session: 1,
            sibling: (app, path) => `https://${app}.example${path}`,
            submit: async () => ({ block: 0, floor: 0 }),
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
        } as Environment);
        expect(await deps.read("forum", GRAPHQL, bytes("{ mine }"), 49)).toEqual({ body: bytes('{"data":{"mine":"alice"}}'), block: 50, id: ID });
        expect(text(await deps.query("tokens", GRAPHQL, bytes("{ old }")))).toBe('{"data":{"old":1}}');
        expect(sent).toEqual([
            { url: "https://forum.example/pql-schema", method: "GET", headers: { Authorization: "Bearer alices-token" } },
            { url: "https://forum.example/pql", method: "POST", headers: { "Content-Type": "application/x-pql", Authorization: "Bearer alices-token", "Psibase-At-Least-Block": "49" } },
            { url: "https://tokens.example/pql-schema", method: "GET", headers: { Authorization: "Bearer alices-token" } },
            { url: "https://tokens.example/graphql", method: "POST", headers: { "Content-Type": "application/graphql", Authorization: "Bearer alices-token" } },
        ]);
    });
});

describe("whose account names an answer is read with, over HTTP (deps.ts)", () => {
    afterEach(() => vi.unstubAllGlobals());
    it("a plugin's read uses its app's part; the host's own questions (`query`, `stamped`) use the host's own, which no app shares", async () => {
        const owner = fixture.cases.find((c) => c.text.includes("owner(account:"))!;
        const [first, second] = ["abcdefghijklmnopqrstuvwx", "another-long-name-12345"];
        const wire = (id: bigint) => {
            const data = new Uint8Array(8);
            new DataView(data.buffer).setBigUint64(0, id, true);
            return toHex(data);
        };
        /** The service's answer names this account, whatever is asked. */
        let owned = first;
        const accounts: string[] = [];
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init?: { body?: Uint8Array }) => {
                const reply = (status: number, body: Uint8Array) => ({
                    ok: status === 200,
                    status,
                    headers: { get: () => null },
                    arrayBuffer: async () => body.buffer.slice(body.byteOffset, body.byteOffset + body.byteLength),
                    text: async () => "The resource was not found",
                });
                if (url === "https://forum.example/pql-schema") return reply(200, schemas.root);
                if (url === "https://forum.example/pql") return reply(200, fromHex(owner.answer.replace(wire(accountNumber("alice")), wire(accountNumber(owned)))));
                if (url === "https://accounts.example/graphql") {
                    accounts.push(text(init!.body!));
                    return reply(200, bytes(JSON.stringify({ data: { accountNames: [owned] } })));
                }
                return reply(404, new Uint8Array());
            }),
        );
        const deps = await makeDeps({
            user: "alice",
            token: () => "alices-token",
            chain: "c0ffee",
            session: 1,
            sibling: (app, path) => `https://${app}.example${path}`,
            submit: async () => ({ block: 0, floor: 0 }),
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
        } as Environment);
        const query = bytes(owner.text);
        const named = (name: string) => JSON.stringify({ data: { owner: name } });
        // forum's plugin reads its service: the account in the answer is read from Accounts, once, for forum.
        expect(text((await deps.read("forum", GRAPHQL, query)).body)).toBe(named(first));
        expect(text((await deps.read("forum", GRAPHQL, query)).body)).toBe(named(first));
        expect(accounts).toEqual(['{ accountNames(accountNames:["#ozfpdizuzqoya"]) }']);
        // The host's own question of the same service: not answered from forum's part, so Accounts is asked for the host.
        expect(text(await deps.query("forum", GRAPHQL, query))).toBe(named(first));
        expect(accounts).toHaveLength(2);
        // Its other way of asking shares that part: nothing is asked.
        expect(text((await deps.stamped("forum", GRAPHQL, query)).body)).toBe(named(first));
        expect(accounts).toHaveLength(2);
        // Another account, first met by the host's own stamped question: asked for the host,
        owned = second;
        expect(text((await deps.stamped("forum", GRAPHQL, query)).body)).toBe(named(second));
        expect(accounts).toHaveLength(3);
        expect(text(await deps.query("forum", GRAPHQL, query))).toBe(named(second));
        expect(accounts).toHaveLength(3);
        // and forum's plugin, which the host's asking told nothing, has Accounts asked for itself.
        expect(text((await deps.read("forum", GRAPHQL, query)).body)).toBe(named(second));
        expect(accounts).toHaveLength(4);
        // forum's plugin asking the accounts' names is answered from forum's part.
        expect(await deps.pql!.accountNames!("forum", [accountNumber(first), accountNumber(second)])).toEqual([first, second]);
        expect(accounts).toHaveLength(4);
    });
});

/** The time of block 0 in the tests below that tell the host of a head. */
const HEAD_TIME = 1766102400;
/** The block's own event as the node packs it (psibase/UiEvent.hpp `UiEventBody`), of the service the test's host numbers 1. */
const blockEventBody = (block: number) =>
    psio.record("UiEventBody", { service: psio.u64, type: psio.u64, data: psio.field(psio.bytes, { max: 2048 }) }).encodeChecked({ service: 1n, type: (BigInt(KIND_UI) << 56n) | BLOCK_EVENT_BIT, data: new Uint8Array([0xb1, block]) }) as Uint8Array;

describe("a plugin's subscription in GraphQL text (host.ts)", () => {
    /** A host over the fixture's service, whose event socket keeps what it is sent and is told what arrives. */
    const made = (publishes: "root" | undefined, answers: Case["answeredBy"] = "root") => {
        const { pql, sent } = service(publishes, answers, "alice");
        const replies: { id: number; method: string; json: string }[] = [];
        const sockets: { onopen: ((e: unknown) => void) | null; onmessage: ((e: unknown) => void) | null; sent: any[] }[] = [];
        const arriving: unknown[] = [];
        const host = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            token: () => "the-token",
            subscribed: memorySubscribed(),
            pql,
            read: async () => {
                throw new Error("nothing is read in this test");
            },
            socket: {
                // (An event of the transaction service with the block event's bit, whose data is [0xb1, n], stands
                // for the block's own event of block n, whose time is HEAD_TIME + n.)
                codec: {
                    pack: (request: unknown) => request,
                    unpack: () => arriving.shift(),
                    blockEvent: (body: Uint8Array) => {
                        const data = eventOf(body)?.data;
                        return data && data[0] === 0xb1 ? { block: data[1], time: HEAD_TIME + data[1] } : undefined;
                    },
                },
                accountNumber: () => 1n,
                connect: () => {
                    const socket = { binaryType: "", onopen: null, onmessage: null, onclose: null, onerror: null, sent: [] as any[], send: (data: unknown) => void socket.sent.push(data), close: () => undefined };
                    sockets.push(socket);
                    return socket;
                },
            },
            now: () => 0,
            setTimeout: (run: () => void) => queueMicrotask(run),
            clearTimeout: () => undefined,
            log: () => undefined,
        } as unknown as HostDeps);
        const inner = host as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
        inner.answer = (id, method, json) => void replies.push({ id, method, json });
        const subscribe = async (query: string) => {
            inner.hostCall({ id: 101, from: "forum", app: "forum", origin: "forum", root: 7, notification: false, method: "subscribe", json: JSON.stringify({ request: { content_type: GRAPHQL, body: toHex(bytes(query)) } }) } as unknown as HostCall);
            for (let i = 0; i < 50 && sockets.length === 0 && replies.length === 0; ++i) await new Promise((r) => setTimeout(r, 2));
            sockets[0]?.onopen!({});
            return sockets[0]?.sent.filter((m) => m.query).map((m) => m.query);
        };
        const arrives = (message: unknown) => {
            arriving.push(message);
            sockets[0].onmessage!({ data: new ArrayBuffer(0) });
        };
        return { subscribe, arrives, replies, sent, sockets };
    };
    const query = "{ mine }";
    const mine = fixture.cases.find((c) => c.text === query)!;

    it("for a pql service: the socket is asked for `/pql` with the compiled query, and the answer reaches the plugin as a GraphQL answer", async () => {
        const h = made("root");
        expect(await h.subscribe(query)).toEqual([{ sub: 1, service: 1n, target: "/pql", body: fromHex(mine.request), contentType: "application/x-pql" }]);
        h.arrives({ type: "result", sub: 1, block: 44, status: 200, body: fromHex(mine.answer) });
        // (An answer says its block and not when that was: with no head known, it has no time.)
        expect(h.replies.map((r) => [r.method, JSON.parse(r.json)])).toEqual([["next", { block: 44, answer: toHex(bytes('{"data":{"mine":"alice"}}')), events: [], time: null }]]);
        // Events after it are the service's own bytes, as ever, with their block's time as the node said it.
        h.arrives({ type: "events", sub: 1, block: 45, time: 1766102445, bodies: [new Uint8Array([1, 2])] });
        expect(JSON.parse(h.replies[1].json)).toEqual({ block: 45, answer: null, events: ["0102"], time: 1766102445 });
    });
    it("an update says its block's time where the host knows it: of the head from the block's own event, and none for a block it was told nothing else of", async () => {
        const h = made(undefined);
        await h.subscribe(query);
        const head = (block: number) => h.arrives({ type: "events", sub: 0, block, time: HEAD_TIME + block, bodies: [blockEventBody(block)] });
        // The head is block 44 when block 44's answer comes: the answer's update has the head's time.
        head(44);
        h.arrives({ type: "result", sub: 1, block: 44, status: 200, body: bytes("{}") });
        expect(JSON.parse(h.replies[0].json)).toEqual({ block: 44, answer: toHex(bytes("{}")), events: [], time: HEAD_TIME + 44 });
        // The block moves on with nothing for this subscription: the notice has the new block's time.
        head(45);
        expect(JSON.parse(h.replies[1].json)).toEqual({ block: 45, answer: null, events: [], time: HEAD_TIME + 45 });
        // An answer again, of a block that is not the head (the node answered at 46 before the host heard of
        // it): the host does not know when that was, and gives no time, not the head's.
        h.arrives({ type: "result", sub: 1, block: 46, status: 200, body: bytes("{}") });
        expect(JSON.parse(h.replies[2].json)).toEqual({ block: 46, answer: toHex(bytes("{}")), events: [], time: null });
    });
    it("keeps events behind an answer waiting for a tagged account name", async () => {
        const owner = fixture.cases.find((c) => c.text.includes("owner(account:"))!;
        const h = made("root");
        await h.subscribe(owner.text);
        const answer = fromHex(owner.answer);
        new DataView(answer.buffer).setBigUint64(answer.length - 8, accountNumber("abcdefghijklmnopqrstuvwx"), true);
        h.arrives({ type: "result", sub: 1, block: 44, status: 200, body: answer });
        h.arrives({ type: "events", sub: 1, block: 45, time: 1766102445, bodies: [new Uint8Array([1, 2])] });
        expect(h.replies).toHaveLength(0);
        await vi.waitFor(() => expect(h.replies).toHaveLength(2));
        expect(h.replies.map((r) => JSON.parse(r.json))).toEqual([
            { block: 44, answer: toHex(bytes('{"data":{"owner":"abcdefghijklmnopqrstuvwx"}}')), events: [], time: null },
            { block: 45, answer: null, events: ["0102"], time: 1766102445 },
        ]);
    });
    it("for a text service: the text, to `/graphql`, as it always was", async () => {
        const h = made(undefined);
        expect(await h.subscribe(query)).toEqual([{ sub: 1, service: 1n, target: "/graphql", body: query }]);
        h.arrives({ type: "result", sub: 1, block: 44, status: 200, body: bytes('{"data":{"old":1}}') });
        expect(JSON.parse(h.replies[0].json).answer).toBe(toHex(bytes('{"data":{"old":1}}')));
    });
    it("a service that answers it has other field definitions ends the subscription as refused, and its schema is asked for again", async () => {
        const h = made("root");
        await h.subscribe(query);
        h.arrives({ type: "result", sub: 1, block: 44, status: 200, body: new Uint8Array([2]) });
        expect(h.replies.map((r) => [r.method, JSON.parse(r.json)])).toEqual([["error", "refused: the service has other field definitions than the query was compiled for: subscribe again"]]);
        expect(h.sent).toEqual(["GET forum/pql-schema"]);
        await h.subscribe(query);
        expect(h.sent).toEqual(["GET forum/pql-schema", "GET forum/pql-schema"]);
    });
    it("a text the published schema does not have is subscribed to as text at `/graphql` (the service's own door may have it); a text it has still goes to `/pql`", async () => {
        const h = made("root");
        expect(await h.subscribe("{ nothing }")).toEqual([{ sub: 1, service: 1n, target: "/graphql", body: "{ nothing }" }]);
        expect(h.replies).toEqual([]);
        expect(h.sent).toEqual(["GET forum/pql-schema"]);
    });
    it("a schema held from before is asked for again, once, before a text it does not have goes as text", async () => {
        const { pql, sent, state } = service("root");
        await ask(pql, "{ __schema { queryType { name } } }");
        // Upgraded since: the text compiles against what the service publishes now.
        state.publishes = "upgraded";
        expect(await pql.compile("forum", "{ thing(id: 7, more: 1) { id } }")).toBeDefined();
        // Not in that one either: text, and the schema is not asked for a third time for the next.
        expect(await pql.compile("forum", "{ nothing }")).toBeUndefined();
        expect(await pql.compile("forum", "{ nothing }")).toBeUndefined();
        expect(sent).toEqual(["GET forum/pql-schema", "GET forum/pql-schema", "GET forum/pql-schema"]);
    });
});

// A FAILING SUBSCRIPTION OR READ IS NOT REPEATED BY THE HOST AS FAST AS A PLUGIN ASKS (host.ts). A plugin
// that keeps a subscription up subscribes again the moment one fails (vserver's `keep_statement`), and one
// that failed before it reached the socket was failed at once: a loop with a request in it. A READ that keeps
// failing is delayed. A SUBSCRIPTION is not asked for again because time passed: the app's next one is held for
// a person's moment (a page of the app calls, here), not sooner than the wait (host-let-go.test.ts has the rest).
describe("an app whose subscriptions or reads keep failing (host.ts)", () => {
    /** A smallest client plugin (wasm-module.test.ts): memory, alloc, deliver, schema, contract (it says 4), _initialize. */
    const smallest = (): Uint8Array => {
        const name = (s: string) => [s.length, ...new TextEncoder().encode(s)];
        const section = (id: number, body: number[]) => [id, body.length, ...body];
        const exported = (of: string, kind: number, index: number) => [...name(of), kind, index];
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
    const made = (deps: Partial<HostDeps>) => {
        const replies: { id: number; method: string; json: string }[] = [];
        const timers: { run: () => void; after: number }[] = [];
        const clock = { now: 0 };
        const host = new ClientHost({
            user: "alice",
            chain: "c0ffee",
            session: 1,
            token: () => "the-token",
            subscribed: memorySubscribed(),
            loadPlugin: async () => new WebAssembly.Module(smallest() as BufferSource),
            read: async () => {
                throw new Error("nothing is read in this test");
            },
            socket: { codec: { pack: (r: unknown) => r, unpack: () => undefined, blockEvent: () => undefined }, accountNumber: () => 1n, connect: () => ({ send: () => undefined, close: () => undefined }) },
            now: () => clock.now,
            setTimeout: (run: () => void, after: number) => void timers.push({ run, after }),
            clearTimeout: () => undefined,
            log: () => undefined,
            ...deps,
        } as unknown as HostDeps);
        const inner = host as unknown as { start(): Promise<void>; broker: unknown; hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
        // (No broker in this test: a plugin that started is listed and says nothing; a page's call is taken and not answered.)
        const nothing = { log: [], outside: [], hostCalls: [], nextDeadline: 0 };
        let requests = 0;
        inner.start = async () => void (inner.broker = { listen: () => undefined, addPlugin: () => nothing, call: () => ({ ...nothing, error: null, request: ++requests }) });
        /** A PLUGIN THAT KEEPS ITS SUBSCRIPTION UP subscribes again the moment one fails: `left` times more (bounded, so that a loop shows as a count). */
        const keepsUp = { left: 0 };
        inner.answer = (id, method, json) => {
            replies.push({ id, method, json });
            if (method !== "error" || keepsUp.left <= 0) return;
            keepsUp.left -= 1;
            call("subscribe");
        };
        let next = 100;
        const call = (method: string) => {
            const id = ++next;
            inner.hostCall({ id, from: "vserver", app: "vserver", origin: "vserver", root: 7, notification: false, method, json: JSON.stringify({ request: { content_type: GRAPHQL, body: toHex(bytes("{ old }")) } }) } as unknown as HostCall);
            return id;
        };
        const settle = async () => {
            for (let i = 0; i < 20; ++i) await new Promise((r) => setTimeout(r, 0));
        };
        /** A page of the app, connected, its plugin started. */
        const page = async (): Promise<Channel> => {
            const channel: Channel = channelOf({ app: "vserver", page: true, send: () => undefined });
            host.attach(channel);
            await new Promise((r) => setTimeout(r, 10));
            return channel;
        };
        let calls = 0;
        /** The page calls its plugin: a person's moment for the app (host.ts `moment`). */
        const press = (channel: Channel) => host.call(channel, ++calls, "anything", "{}");
        /** The timers the host set for waiting (not its own short housekeeping), run in order, the clock moved to each. */
        const runWaits = (atLeast: number) => {
            const due = timers.filter((t) => t.after >= atLeast);
            for (const t of due) {
                timers.splice(timers.indexOf(t), 1);
                clock.now += t.after;
                t.run();
            }
            return due.map((t) => t.after);
        };
        return { host, call, replies, timers, settle, runWaits, clock, keepsUp, page, press };
    };
    /** A service whose query cannot be made ready: how often that was tried. */
    const unready = () => {
        const tried = { compiles: 0 };
        const pql: HostDeps["pql"] = {
            compile: async () => {
                ++tried.compiles;
                throw new Error("refused: it cannot be made ready");
            },
            forget: () => undefined,
            resetNames: () => undefined,
            displayAccounts: (_app, json) => json,
        };
        return { tried, pql };
    };

    it("a subscription that fails before it reaches the socket: the plugin asks again at once and THE LOOP DOES NOT TURN (a thousand turns allowed: it is asked for once, and its next call is not answered); no timer is set; it is asked for once more when a page of the app calls after the wait, which doubles to a minute", async () => {
        const { tried, pql } = unready();
        const h = made({ pql });
        const open = await h.page();
        h.keepsUp.left = 1000;
        h.call("subscribe");
        await h.settle();
        expect(tried.compiles).toBe(1);
        expect(h.replies.length).toBe(1);
        expect(h.timers).toEqual([]);
        // From here the loop turns with the person: once at each call, and not before the wait since the last failure is over.
        for (const [round, wait] of [2000, 4000, 8000, 16_000, 32_000, 60_000, 60_000].entries()) {
            h.clock.now += wait - 1;
            h.press(open);
            await h.settle();
            expect(tried.compiles).toBe(1 + round);
            h.clock.now += 1;
            h.press(open);
            await h.settle();
            expect(tried.compiles).toBe(2 + round);
        }
    });

    it("nothing is asked for it while nothing happens, however far the clock is moved and with every timer there is run", async () => {
        const { tried, pql } = unready();
        const h = made({ pql });
        h.keepsUp.left = 1000;
        h.call("subscribe");
        await h.settle();
        h.clock.now += 24 * 60 * 60_000;
        h.runWaits(0);
        await h.settle();
        expect(tried.compiles).toBe(1);
    });

    it("one that is held when the host ENDS is never asked for", async () => {
        const { tried, pql } = unready();
        const h = made({ pql });
        const open = await h.page();
        h.keepsUp.left = 1;
        h.call("subscribe");
        await h.settle();
        h.host.end();
        h.clock.now += 2000;
        h.press(open);
        await h.settle();
        expect(tried.compiles).toBe(1);
    });

    it("reads that keep failing: after two in a row the next waits half a second, doubling to ten; one that is answered ends it", async () => {
        let reads = 0;
        let fails = true;
        const h = made({
            read: async () => {
                ++reads;
                if (fails) throw new Error("refused: the node refused the query (500)");
                return { body: bytes('{"data":{"old":1}}'), block: 0, id: "" };
            },
        });
        // Two failures are told at once.
        h.call("read");
        await h.settle();
        h.call("read");
        await h.settle();
        expect([reads, h.replies.filter((r) => r.method === "error").length]).toEqual([2, 2]);
        // From the third on, a read waits before it is sent; the plugin's call stays open meanwhile.
        const waits: number[] = [];
        for (let round = 0; round < 8; ++round) {
            h.call("read");
            await h.settle();
            expect(reads).toBe(2 + round);
            waits.push(...h.runWaits(500));
            await h.settle();
            expect(reads).toBe(3 + round);
        }
        expect(waits).toEqual([500, 1000, 2000, 4000, 8000, 10_000, 10_000, 10_000]);
        // Answered: the next is sent at once again.
        fails = false;
        h.call("read");
        await h.settle();
        h.runWaits(500);
        await h.settle();
        const answered = reads;
        h.call("read");
        await h.settle();
        expect(reads).toBe(answered + 1);
        expect(h.replies.at(-1)!.method).toBe("ok");
    });
});

// THE FAULT (2026-12-17): the Wallet could not read a token that has an icon ("bad icon"), and a token's
// name came as `{"value":...}`: this host's table knew only AccountNumber and MethodNumber, so a type
// under another id was written as the record beneath it, which is not what the page's typed reader reads.
//
// The record, its bytes and its text are the ones of the Rust test of `psibase::schema_handlers()`
// (rust/psibase/tests/service_schema.rs, `a_token_name_and_a_content_id_are_their_texts_through_a_schema`)
// and of the C++ test of `psibase_types()` (libraries/psibase/common/tests/leaf_types.cpp): one value,
// three readers. NAMED is the schema Rust derives for `Named { issuer: AccountNumber, name: TokenName,
// icon: ContentId }`, as `psio::to_ijson` writes it.
describe("the chain's leaf types, by the schema: the same text as the node writes", () => {
    const NAMED =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Named","type":{"value":{"Object":{"members":[{"name":"issuer","type":{"value":{"Type":{"type":"AccountNumber"}}},"attributes":[]},{"name":"name","type":{"value":{"Type":{"type":"TokenName"}}},"attributes":[]},{"name":"icon","type":{"value":{"Type":{"type":"ContentId"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"AccountNumber","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"value","type":{"value":{"Type":{"type":"@2"}}},"attributes":[]}],"attributes":[{"name":"definitionWillNotChange","value":""}]}}},"id":"AccountNumber"}}},"attributes":[]},{"name":"@2","type":{"value":{"Int":{"bits":64,"isSigned":false}}},"attributes":[]},{"name":"TokenName","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"value","type":{"value":{"Type":{"type":"@2"}}},"attributes":[]}],"attributes":[{"name":"definitionWillNotChange","value":""}]}}},"id":"TokenName"}}},"attributes":[]},{"name":"ContentId","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"bytes","type":{"value":{"Type":{"type":"@5"}}},"attributes":[]}],"attributes":[{"name":"definitionWillNotChange","value":""}]}}},"id":"ContentId"}}},"attributes":[]},{"name":"@5","type":{"value":{"Custom":{"type":{"value":{"Array":{"type":{"value":{"Type":{"type":"@6"}}},"len":36}}},"id":"hex"}}},"attributes":[]},{"name":"@6","type":{"value":{"Int":{"bits":8,"isSigned":false}}},"attributes":[]}],"ir_version":1}';
    const HANDLE = "01551220000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    const PSSZ = `34000000004ca1ba48ab0ac83d2e133000${HANDLE}`;
    const ICON = "bafkreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4";
    const TEXT = `{"issuer":"mybank","name":"usd-savings","icon":"${ICON}"}`;
    const named = psio.PsszSchema.fromJson(NAMED, "ijson", { handlers: leafTypes, requireHandlers: true }).type("Named");

    it("a token's name is its text and a content id is its text, both ways", () => {
        expect(named.psszToJson(fromHex(PSSZ))).toBe(TEXT);
        expect(toHex(named.jsonToPssz(TEXT))).toBe(PSSZ);
        // (The name's number is not the account's number of the same text.)
        expect(psio.nameToNumber("usd-savings")).toBe(13531888208054955n);
        expect(psio.nameToNumber("psi")).not.toBe(accountNumber("psi"));
    });
    it("text that is no token's name is no value", () => {
        for (const bad of ["USD", "1usd", "usd--savings", "abcdefghijklmnopqrs", ""])
            expect(() => named.jsonToPssz(TEXT.replace("usd-savings", bad)), bad).toThrow();
        // The record under the id is not the value either.
        expect(() => named.jsonToPssz(TEXT.replace('"usd-savings"', '{"value":"13531888208054955"}'))).toThrow();
    });
    // A NUMBER THAT IS NO NAME'S CODE is written as its number, `#<decimal>`, and never as the text it would
    // decode to, which is another name's: 1099522116011 decodes to "usd" and is not the code of "usd"
    // (10488235). The same number and text as the Rust and C++ tests named above. `#<decimal>` is not read.
    it("a number that is no name's code is written as #<its decimal digits>, which is no value when read", () => {
        const STRAY = "ab09a00000010000";
        const NAME = "ab0ac83d2e133000";
        expect(psio.numberToName(1099522116011n)).toBe("usd");
        expect(psio.nameToNumber("usd")).toBe(10488235n);
        expect(named.psszToJson(fromHex(PSSZ.replace(NAME, STRAY)))).toBe(TEXT.replace("usd-savings", "#1099522116011"));
        // (0 is no name: it is its number too.)
        expect(named.psszToJson(fromHex(PSSZ.replace(NAME, "00".repeat(8))))).toBe(TEXT.replace("usd-savings", "#0"));
        for (const bad of ["#1099522116011", "#0", "#10488235", "1099522116011"])
            expect(() => named.jsonToPssz(TEXT.replace("usd-savings", bad)), bad).toThrow();
    });
    it("text that is no content id is no value", () => {
        // (The last: another codec than raw and dag-pb, written as a content id is.)
        for (const bad of [HANDLE, "bafk", ICON.toUpperCase(), "", "bafyreiaaaebagbafaydqqcikbmga2dqpcaireeyuculbogazdinryhi6d4", `${ICON.slice(0, -1)}5`])
            expect(() => named.jsonToPssz(TEXT.replace(ICON, bad)), bad).toThrow();
    });
    it("bytes that are no content id are written in hex, as the node writes them", () => {
        const other = `02${HANDLE.slice(2)}`;
        expect(named.psszToJson(fromHex(PSSZ.replace(HANDLE, other)))).toBe(TEXT.replace(ICON, other));
    });
});

// THE FAULT (2026-12-17): a token's volume above 2^53 came through the node's text door as a JSON number
// and lost its digits, and an amount or a tag came as a bare number where the typed reader of a page reads
// a string: no table knew the ids `Amount`, `Volume` and `Tag`, so each was written as the integer under it.
//
// The record, its bytes and its text are the ones of the Rust test of `psibase::schema_handlers()`
// (rust/psibase/tests/service_schema.rs, `an_amount_a_volume_and_a_tag_are_their_digits_in_a_string_
// through_a_schema`) and of the C++ test of `psibase_types()` (libraries/psibase/common/tests/
// leaf_types.cpp). SUMS is the schema Rust derives for `Sums { amount: Amount, volume: Volume, tag: Tag }`,
// as `psio::to_ijson` writes it.
describe("the token ledger's numbers, by the schema: their digits in a string, as the node writes them", () => {
    const SUMS =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Sums","type":{"value":{"Object":{"members":[{"name":"amount","type":{"value":{"Type":{"type":"Amount"}}},"attributes":[]},{"name":"volume","type":{"value":{"Type":{"type":"Volume"}}},"attributes":[]},{"name":"tag","type":{"value":{"Type":{"type":"Tag"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Amount","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":64,"isSigned":false}}},"id":"Amount"}}},"attributes":[]},{"name":"Volume","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":128,"isSigned":false}}},"id":"Volume"}}},"attributes":[]},{"name":"Tag","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":64,"isSigned":false}}},"id":"Tag"}}},"attributes":[]}],"ir_version":1}';
    const AMOUNT = "18446744073709551615";
    const VOLUME = "340282366920938463463374607431768211455";
    const PSSZ = `20${"ff".repeat(8)}${"ff".repeat(16)}${"00".repeat(8)}`;
    const TEXT = `{"amount":"${AMOUNT}","volume":"${VOLUME}","tag":"0"}`;
    const SMALL = "20393000000000000001000000000020000000000000000000" + "0700000000000000";
    const SMALL_TEXT = '{"amount":"12345","volume":"9007199254740993","tag":"7"}';
    const schema = psio.PsszSchema.fromJson(SUMS, "ijson", { handlers: leafTypes, requireHandlers: true });
    const sums = schema.type("Sums");

    it("each is its decimal digits in a string, both ways, in both JSON formats", () => {
        for (const format of ["ijson", "json"] as const) {
            expect(sums.psszToJson(fromHex(PSSZ), format), format).toBe(TEXT);
            expect(toHex(sums.jsonToPssz(TEXT, format)), format).toBe(PSSZ);
            // 2^53 + 1, the first number a float does not hold, keeps its last digit.
            expect(sums.psszToJson(fromHex(SMALL), format), format).toBe(SMALL_TEXT);
            expect(toHex(sums.jsonToPssz(SMALL_TEXT, format)), format).toBe(SMALL);
        }
    });
    it("what is not the digits of a number written once is no value", () => {
        // An empty text, a leading zero, a sign, a space, a fraction, an exponent, hex, digits of another
        // script, a letter: the list of the Rust test.
        const notDigits = ["", "00", "01", "+1", "-1", "-0", " 1", "1 ", "1.0", "1e3", "0x10", "\\u0661", "1a"];
        const members: [string, (bad: string) => string, string[]][] = [
            // 2^64, and a number of 21 digits.
            [`"${AMOUNT}"`, (bad) => `"${bad}"`, ["18446744073709551616", "100000000000000000000"]],
            // 2^128, and a number of 40 digits.
            [`"${VOLUME}"`, (bad) => `"${bad}"`, ["340282366920938463463374607431768211456", "1000000000000000000000000000000000000000"]],
            ['"tag":"0"', (bad) => `"tag":"${bad}"`, ["18446744073709551616", "100000000000000000000"]],
        ];
        for (const [member, quoted, more] of members) {
            for (const bad of [...notDigits, ...more]) {
                const text = TEXT.replace(member, quoted(bad));
                expect(text).not.toBe(TEXT);
                for (const format of ["ijson", "json"] as const) expect(() => sums.jsonToPssz(text, format), `${format}: ${text}`).toThrow();
            }
            // A bare number is not the value either.
            const bare = TEXT.replace(member, quoted("5").replace('"5"', "5"));
            for (const format of ["ijson", "json"] as const) expect(() => sums.jsonToPssz(bare, format), `${format}: ${bare}`).toThrow();
        }
    });
});

// A transfer's number (`Seq`): the same value, bytes and text as the Rust test
// `a_seq_is_its_digits_in_a_string_through_a_schema` (rust/psibase/tests/service_schema.rs, which holds
// NUMBERED as the schema Rust derives for `Numbered { seq: Seq }`) and the C++ test "Seq: its digits in a
// string through psibase_types()". The value is above 2^63: a reader that took the 8 bytes for a signed
// number, or for a float, would write another number.
describe("a transfer's number, by the schema: its digits in a string", () => {
    const NUMBERED =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Numbered","type":{"value":{"Object":{"members":[{"name":"seq","type":{"value":{"Type":{"type":"Seq"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Seq","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":64,"isSigned":false}}},"id":"Seq"}}},"attributes":[]}],"ir_version":1}';
    const PSSZ = "0807000000000000f0";
    const TEXT = '{"seq":"17293822569102704647"}';
    const numbered = psio.PsszSchema.fromJson(NUMBERED, "ijson", { handlers: leafTypes, requireHandlers: true }).type("Numbered");

    it("it is its decimal digits in a string, both ways, in both JSON formats", () => {
        for (const format of ["ijson", "json"] as const) {
            expect(numbered.psszToJson(fromHex(PSSZ), format), format).toBe(TEXT);
            expect(toHex(numbered.jsonToPssz(TEXT, format)), format).toBe(PSSZ);
        }
    });
    it("a bare number, a leading zero, a sign and 2^64 are no Seq", () => {
        for (const bad of ['{"seq":7}', '{"seq":"07"}', '{"seq":""}', '{"seq":"-1"}', '{"seq":"18446744073709551616"}']) {
            for (const format of ["ijson", "json"] as const) expect(() => numbered.jsonToPssz(bad, format), `${format}: ${bad}`).toThrow();
        }
    });
});

// A hash of 32 bytes (`Checksum256`). THE VALUES AND THE TEXTS ARE THE SHARED FILE'S
// (doc/consensus/vectors/checksum256-text.json; read, not copied), which the Rust test of
// `psibase::schema_handlers()` (rust/psibase/tests/psio_leaf_types.rs,
// `a_checksum256_is_the_text_the_vectors_say`) and the C++ test of `psibase_types()`
// (libraries/psibase/common/tests/checksum256_text_vectors.cpp) read too: one file, three readers.
// HASHED is the schema Rust derives for `Hashed { id: Checksum256 }`, as `psio::to_ijson` writes it.
describe("a hash of 32 bytes, by the schema: its 64 hex digits, as the shared vectors say", () => {
    const HASHED =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Hashed","type":{"value":{"Object":{"members":[{"name":"id","type":{"value":{"Type":{"type":"Checksum256"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Checksum256","type":{"value":{"Custom":{"type":{"value":{"Custom":{"type":{"value":{"Array":{"type":{"value":{"Type":{"type":"@2"}}},"len":32}}},"id":"hex"}}},"id":"Checksum256"}}},"attributes":[]},{"name":"@2","type":{"value":{"Int":{"bits":8,"isSigned":false}}},"attributes":[]}],"ir_version":1}';
    const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/checksum256-text.json"), "utf8")) as {
        values: { name: string; bytes: number[]; text: string; reads: string[] }[];
        refused: { name: string; text: string }[];
    };
    const hashed = psio.PsszSchema.fromJson(HASHED, "ijson", { handlers: leafTypes, requireHandlers: true }).type("Hashed");
    const packed = (bytes: number[]) => `20${toHex(Uint8Array.from(bytes))}`;
    const json = (text: string) => JSON.stringify({ id: text });
    const formats = ["ijson", "json"] as const;

    it("the file has its values and its texts that are no value", () => {
        expect(file.values.length).toBeGreaterThanOrEqual(9);
        expect(file.refused.length).toBeGreaterThanOrEqual(22);
        for (const { name, bytes } of file.values) expect(bytes.length, name).toBe(32);
        expect(file.values.some(({ reads }) => reads.length > 0)).toBe(true);
    });
    it("is written as the file's text and read from it, and from the same digits in either case, in both JSON formats", () => {
        for (const { name, bytes, text, reads } of file.values) {
            for (const format of formats) {
                expect(hashed.psszToJson(fromHex(packed(bytes)), format), `${format}: ${name}`).toBe(json(text));
                for (const one of [text, ...reads]) expect(toHex(hashed.jsonToPssz(json(one), format)), `${format}: ${name}: ${one}`).toBe(packed(bytes));
            }
        }
    });
    it("every text of the file that is no value is refused", () => {
        for (const { name, text } of file.refused) {
            for (const format of formats) expect(() => hashed.jsonToPssz(json(text), format), `${format}: ${name}`).toThrow();
        }
    });
    it("the list of its 32 numbers is no hash", () => {
        const list = JSON.stringify({ id: file.values[0].bytes });
        for (const format of formats) expect(() => hashed.jsonToPssz(list, format), format).toThrow();
    });
});

// AN AMOUNT WITH ITS DECIMAL PLACES (`Decimal`): its decimal number, "12.5000", never the record under the id.
//
// THE FAULT this keeps out: no table knew the id `Decimal`, so a reader that has only a schema and bytes
// (this host and the terminal's for a compiled answer, the node's text door for every page and script)
// wrote `{"quantity":{"value":125000},"precision":4}` where the typed reader has `"12.5000"`.
//
// The record, its bytes and its text are the ones of the Rust test of `psibase::schema_handlers()`
// (rust/psibase/tests/service_schema.rs, `a_decimal_is_its_decimal_number_through_a_schema`, which holds
// PRICED as the schema Rust derives for `Priced { nothing, small, price, most }`) and the values of the C++
// test "A Decimal through psibase_types() is the text the type writes" (libraries/psibase/common/tests/
// rust_twins.cpp). The text is Rust's: `Display` writes it and `FromStr` reads it.
describe("an amount with its decimal places, by the schema: its decimal number", () => {
    const PRICED =
        '{"package":{"name":"","version":"","attributes":[]},"interfaces":[],"worlds":[],"uses":[],"types":[{"name":"Priced","type":{"value":{"Object":{"members":[{"name":"nothing","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"small","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"price","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]},{"name":"most","type":{"value":{"Type":{"type":"Decimal"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"Decimal","type":{"value":{"Custom":{"type":{"value":{"Object":{"members":[{"name":"quantity","type":{"value":{"Type":{"type":"Quantity"}}},"attributes":[]},{"name":"precision","type":{"value":{"Type":{"type":"Precision"}}},"attributes":[]}],"attributes":[]}}},"id":"Decimal"}}},"attributes":[]},{"name":"Quantity","type":{"value":{"Object":{"members":[{"name":"value","type":{"value":{"Type":{"type":"@3"}}},"attributes":[]}],"attributes":[]}}},"attributes":[]},{"name":"@3","type":{"value":{"Int":{"bits":64,"isSigned":false}}},"attributes":[]},{"name":"Precision","type":{"value":{"Custom":{"type":{"value":{"Int":{"bits":8,"isSigned":false}}},"id":"Precision"}}},"attributes":[]}],"ir_version":1}';
    // One decimal on the wire: its header, where its quantity is, its places, the quantity's header and
    // its number, low byte first.
    const decimal = (quantity: bigint, places: number) => {
        const number = new Uint8Array(8);
        new DataView(number.buffer).setBigUint64(0, quantity, true);
        return `0202${places.toString(16).padStart(2, "0")}08${toHex(number)}`;
    };
    const MOST = (1n << 64n) - 1n;
    const HEAD = "0404101c28";
    const PRICE = decimal(125000n, 4);
    const PSSZ = HEAD + decimal(0n, 0) + decimal(5n, 4) + PRICE + decimal(MOST, 8);
    const TEXT = '{"nothing":"0","small":"0.0005","price":"12.5000","most":"184467440737.09551615"}';
    // (`requireHandlers` is not asked here as it is above: the places are a custom type of their own,
    // `Precision`, under `Decimal`, and no table has it. That the table has `Decimal` is what the first
    // test shows: without it the record is written.)
    const priced = psio.PsszSchema.fromJson(PRICED, "ijson", { handlers: leafTypes }).type("Priced");
    const withPrice = (hex: string) => PSSZ.replace(PRICE, hex);
    const spelled = (text: string) => TEXT.replace('"12.5000"', text);

    it("the bytes are the ones Rust packs", () => {
        expect(PSSZ).toBe("0404101c280202000800000000000000000202040805000000000000000202040848e801000000000002020808ffffffffffffffff");
    });
    it("it is its decimal number in a string, both ways, in both JSON formats", () => {
        for (const format of ["ijson", "json"] as const) {
            expect(priced.psszToJson(fromHex(PSSZ), format), format).toBe(TEXT);
            expect(toHex(priced.jsonToPssz(TEXT, format)), format).toBe(PSSZ);
        }
        // Without this table it is the record: what every reader had.
        const record = psio.PsszSchema.fromJson(PRICED, "ijson").type("Priced").psszToJson(fromHex(PSSZ));
        expect(record).toContain('"precision":4}');
        expect(record).not.toContain("12.5000");
    });
    // Each line is one way to write the number wrong: the zeros after the point that the quantity does not
    // have (padding one short writes ".0005"; one long, "00.0005"), the point counted from the left (which
    // writes "1250.00"), a point with no places, the last digit of 2^64 - 1.
    it("has exactly its places after the point, and no point at none", () => {
        const written = (quantity: bigint, places: number) => JSON.parse(priced.psszToJson(fromHex(withPrice(decimal(quantity, places))))).price;
        const values: [bigint, number, string][] = [
            [0n, 0, "0"],
            [0n, 4, "0.0000"],
            [5n, 4, "0.0005"],
            [125000n, 4, "12.5000"],
            [15n, 1, "1.5"],
            [7n, 0, "7"],
            [99999999n, 8, "0.99999999"],
            [100000000n, 8, "1.00000000"],
            [MOST, 0, "18446744073709551615"],
            [MOST, 8, "184467440737.09551615"],
        ];
        for (const [quantity, places, text] of values) {
            expect(written(quantity, places), text).toBe(text);
            expect(toHex(priced.jsonToPssz(spelled(`"${text}"`))), text).toBe(withPrice(decimal(quantity, places)));
        }
    });
    // The digits after the point ARE the places: "12.5" and "12.5000" are two values. A reader that took
    // the places from anywhere else (the type, the value it replaces) would read the second line as 125000
    // at 4.
    it("is read in every spelling Rust reads, the digits after the point being its places", () => {
        const spellings: [string, bigint, number][] = [
            ["12.5000", 125000n, 4],
            ["12.5", 125n, 1],
            [".5", 5n, 1],
            ["5.", 5n, 0],
            ["007", 7n, 0],
            ["01.50", 150n, 2],
            ["0.00000001", 1n, 8],
        ];
        for (const [text, quantity, places] of spellings) {
            for (const format of ["ijson", "json"] as const)
                expect(toHex(priced.jsonToPssz(spelled(`"${text}"`), format)), `${format}: ${text}`).toBe(withPrice(decimal(quantity, places)));
        }
    });
    it("what is no decimal number is no value", () => {
        // An empty text, a point alone, two points, a sign, a space, an exponent, hex, a letter, digits of
        // another script, a ninth place, and one more than a quantity holds (at no places and at eight):
        // the list of the Rust test.
        const notDecimal = ["", ".", "1.2.3", "+1", "-1", " 1", "1 ", "1e3", "0x10", "1a", "\\u0661", "0.123456789", "18446744073709551616", "184467440737.09551616"];
        for (const bad of notDecimal) {
            const text = spelled(`"${bad}"`);
            expect(text).not.toBe(TEXT);
            for (const format of ["ijson", "json"] as const) expect(() => priced.jsonToPssz(text, format), `${format}: ${text}`).toThrow();
        }
        // The record under the id, and a bare number, are not the value either.
        for (const bad of ['{"quantity":{"value":125000},"precision":4}', "125000"])
            for (const format of ["ijson", "json"] as const) expect(() => priced.jsonToPssz(spelled(bad), format), `${format}: ${bad}`).toThrow();
    });
    // A ninth place in TEXT is refused by the handler itself, before ten is raised to the number of places
    // (a text with very many digits after the point costs nothing), and so in the words every text that
    // is no value gets, which the node's text door says too. Without that refusal the table's `check`
    // would refuse nine places in the invariant's words after the work, and three hundred in others still.
    // The invariant's words are for BYTES (the next test).
    it("a ninth place in text is refused as text, whatever the number of places", () => {
        const NOT_A_VALUE = "json: text is not a value of the custom type";
        for (const bad of ["0.123456789", `0.${"0".repeat(300)}`, `1.${"5".repeat(100_000)}`, "-1"])
            for (const format of ["ijson", "json"] as const)
                expect(() => priced.jsonToPssz(spelled(`"${bad}"`), format), `${format}: ${bad.slice(0, 24)}`).toThrow(NOT_A_VALUE);
    });
    // One more than a quantity holds, at no places and at eight, is refused by the handler itself and so
    // in the same words: Rust and C++ say them for it too. Left to the packing of the quantity it was
    // refused in others ("custom handler produced a value that is not the inner type").
    it("more than a quantity holds is refused as text", () => {
        const NOT_A_VALUE = "json: text is not a value of the custom type";
        for (const bad of ["18446744073709551616", "184467440737.09551616", "1844674407370955161.6", `9${"0".repeat(40)}`])
            for (const format of ["ijson", "json"] as const) expect(() => priced.jsonToPssz(spelled(`"${bad}"`), format), `${format}: ${bad}`).toThrow(NOT_A_VALUE);
        // The most a quantity holds is read, at no places and at eight.
        for (const [text, places] of [["18446744073709551615", 0], ["184467440737.09551615", 8]] as const)
            expect(toHex(priced.jsonToPssz(spelled(`"${text}"`))), text).toBe(withPrice(decimal(MOST, places)));
    });
    it("more places than 8 are no decimal: the bytes are refused in the words of the type's own invariant", () => {
        expect(JSON.parse(priced.psszToJson(fromHex(withPrice(decimal(15n, 8))))).price).toBe("0.00000015");
        for (const format of ["ijson", "json"] as const)
            expect(() => priced.psszToJson(fromHex(withPrice(decimal(15n, 9))), format), format).toThrow("Value 9 outside allowed Precision range: 0 to 8");
        expect(() => priced.psszToJson(fromHex(withPrice(decimal(15n, 255))))).toThrow("Value 255 outside allowed Precision range: 0 to 8");
    });
});

// The same through a compiled query: the terminal's host (rust/psicl/src/pql.rs, `a_decimal_is_written_
// and_read_as_its_decimal_number`) wrote the request for each text and the JSON it reads from the answer;
// this host sends the same bytes (an amount as an argument, in every spelling) and writes the same JSON.
describe("an amount with its decimal places, in a compiled query and its answer", () => {
    // (The two texts of that test, letter for letter: the fixture's cases are found by them.)
    const PRICES =
        "{ a: price(quantity: 0, places: 0) b: price(quantity: 0, places: 4) c: price(quantity: 5, places: 4) d: price(quantity: 125000, places: 4) e: price(quantity: 18446744073709551615, places: 0) f: price(quantity: 18446744073709551615, places: 8) }";
    const WORTHS = '{ a: worth(of: "12.5000") b: worth(of: "12.5") c: worth(of: "7") d: worth(of: ".5") e: worth(of: "5.") f: worth(of: "007") }';

    it("is its decimal number in the answer, as the terminal's host writes it", async () => {
        const { pql } = service("root");
        const answer = (await ask(pql, PRICES)).json;
        expect(answer).toBe(jsonOf(PRICES));
        expect(JSON.parse(answer).data).toEqual({ a: "0", b: "0.0000", c: "0.0005", d: "12.5000", e: "18446744073709551615", f: "184467440737.09551615" });
    });
    it("is read from the same text as an argument: the request is the terminal host's", async () => {
        const { pql, sent } = service("root");
        const answer = (await ask(pql, WORTHS)).json;
        expect(sent).toEqual(["GET forum/pql-schema", `POST forum/pql ${WORTHS}`]);
        expect(answer).toBe(jsonOf(WORTHS));
        expect(JSON.parse(answer).data).toEqual({ a: "12.5000", b: "12.5", c: "7", d: "0.5", e: "5", f: "7" });
    });
    // (Text this host cannot compile goes to the node's text door, which is not there for this service:
    // the answer is the compiler's own words. No compiled request is sent for it.)
    it("text that is no decimal number does not compile", async () => {
        const { pql, sent, state } = service("root");
        state.textDoor = false;
        const texts = ["0.123456789", "-1", "18446744073709551616", ""].map((bad) => `{ worth(of: "${bad}") }`);
        for (const query of texts) {
            const refused = JSON.parse((await ask(pql, query)).json);
            expect(refused.errors[0].message, query).toMatch(/^the query does not meet the service's schema: /);
            expect(refused.data, query).toBeUndefined();
        }
        expect(sent).toEqual(["GET forum/pql-schema", ...texts.map((query) => `POST forum/graphql ${query}`)]);
    });
});

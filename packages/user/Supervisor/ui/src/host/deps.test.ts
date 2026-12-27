// @vitest-environment node
// What the host is given (deps.ts): how an app's `/client/client-plugin.wasm` and
// its `/cli/cli.wasm` are asked for, and what each answer of the node means.
//
// AN ANSWER THAT CARRIES THE NODE'S SIGN IS NO ANSWER ABOUT THE FILE, WHATEVER ITS STATUS (host/not-taken.ts): it is
// not the file (2xx) and it is not "the app has none" (404). A site's stored file never carries the sign; an answer
// at a file's path that does came from a server that is told who asks, and it was told "nobody". The token is asked
// for again and the asking fails, as a query's does (`send`).
import { afterEach, describe, expect, it, vi } from "vitest";

import { type Environment, makeDeps } from "./deps";

/** The node's sign that the request's token was passed over (packages/local/XHttp/src/XHttp.cpp `passedOverValue`), in the answer's `WWW-Authenticate`. */
const SIGN = 'Bearer error="invalid_token"';
const NOT_SIGNED_IN = "not-signed-in: the network no longer takes this sign-in";
/** What a file's answer holds, where it is read. */
const FILE = Uint8Array.of(0, 0x61, 0x73, 0x6d, 1, 0, 0, 0);

/** What an asking for the file failed with, in words, and how often the token was asked for again. */
const failed = async (asking: Promise<unknown>, refused: ReturnType<typeof vi.fn>) => ({
    words: await asking.then(
        () => "it did not fail",
        (e: Error) => e.message,
    ),
    asked: refused.mock.calls.length,
});

/** A node that answers `status`, with `challenges` as its `WWW-Authenticate` (null: no such header), to a host under `token` (null: none). */
const made = async (status: number, challenges: string | null = null, token: string | null = "a-token") => {
    const asked: { url: string; authorization: string | undefined }[] = [];
    const refused = vi.fn();
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init?: { headers?: Record<string, string> }) => {
            asked.push({ url, authorization: init?.headers?.Authorization });
            return { ok: status >= 200 && status < 300, status, headers: new Headers(challenges === null ? {} : { "WWW-Authenticate": challenges }), text: async () => "", arrayBuffer: async () => FILE.slice().buffer };
        }),
    );
    const deps = await makeDeps({
        user: "alice",
        token: () => token ?? undefined,
        chain: "c0ffee",
        session: 1,
        sibling: (app, path) => `https://${app}.example${path}`,
        submit: async () => ({ id: "", block: 0, floor: 0 }),
        refused,
        outside: () => Promise.reject(new Error("no outside request in this test")),
        log: () => undefined,
    } as Environment);
    return { deps, asked, refused };
};

describe("an app's client plugin is asked for (`loadPlugin`)", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("with the user's token, at the app's own host; what is there is handed on", async () => {
        const { deps, asked, refused } = await made(200);
        const answer = await deps.loadPlugin("shop");
        expect((answer as unknown as { status: number }).status).toBe(200);
        expect(asked).toEqual([{ url: "https://shop.example/client/client-plugin.wasm", authorization: "Bearer a-token" }]);
        expect(refused).not.toHaveBeenCalled();
    });
    it("ONLY `404` says the app has none", async () => {
        const { deps, asked, refused } = await made(404);
        expect(await deps.loadPlugin("shop")).toBeUndefined();
        expect(asked.map((one) => one.url)).toEqual(["https://shop.example/client/client-plugin.wasm"]);
        expect(refused).not.toHaveBeenCalled();
    });
    it("an answer the browser could not read (the fetch throws) fails the load: that is not `no plugin`", async () => {
        vi.stubGlobal("fetch", vi.fn(async () => { throw new TypeError("Failed to fetch"); }));
        const deps = await makeDeps({
            user: "alice",
            token: () => "a-token",
            chain: "c0ffee",
            session: 1,
            sibling: (app: string, path: string) => `https://${app}.example${path}`,
            submit: async () => ({ id: "", block: 0, floor: 0 }),
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
        } as Environment);
        await expect(deps.loadPlugin("todo")).rejects.toThrow();
    });
    // ONLY THE NODE'S SIGN SAYS THAT THE TOKEN IS NOT TAKEN (host/passed-over.ts), whatever the answer's status. A 401
    // or a 403 without it, to a request that carried a token, is the answerer's own word about the file: before, it
    // had the token asked for again, and where the key store had no other the session ended on every page.
    it.each([401, 403])("THE NODE'S SIGN ON A %i (the token is not taken) is a refusal, not `no plugin`: the load fails as not signed in (the next page that asks tries again) and the token is asked for again", async (status) => {
        const { deps, refused } = await made(status, SIGN);
        expect(await failed(deps.loadPlugin("shop"), refused)).toEqual({ words: NOT_SIGNED_IN, asked: 1 });
    });
    it.each([
        [200, "it is NOT THE FILE"],
        [404, "it is NOT `the app has none`"],
    ])("THE NODE'S SIGN ON A %i says nothing about the file, %s: the load fails as not signed in, and the token is asked for again, once", async (status) => {
        const { deps, refused } = await made(status, SIGN);
        expect(await failed(deps.loadPlugin("shop"), refused)).toEqual({ words: NOT_SIGNED_IN, asked: 1 });
    });
    it("UNDER NO TOKEN (such a request can get no sign) a 200 is the file and a 404 is `the app has none`, and nobody is asked", async () => {
        const there = await made(200, null, null);
        expect(((await there.deps.loadPlugin("shop")) as unknown as { status: number }).status).toBe(200);
        const none = await made(404, null, null);
        expect(await none.deps.loadPlugin("shop")).toBeUndefined();
        expect([there.asked[0].authorization, none.asked[0].authorization, there.refused.mock.calls.length, none.refused.mock.calls.length]).toEqual([undefined, undefined, 0, 0]);
    });
    it.each([401, 403])("A %i WITH NO SIGN, under a token, is the answerer's own word: the load fails and says the status, and the token is NOT asked for again", async (status) => {
        const { deps, refused } = await made(status);
        expect(await failed(deps.loadPlugin("shop"), refused)).toEqual({ words: `refused: the node did not give shop's client plugin (${status})`, asked: 0 });
    });
    it("UNDER NO TOKEN the node's 401 says `sign in`, as before (such a request can get no sign): the load fails as not signed in, and the token is asked for", async () => {
        const { deps, refused } = await made(401, null, null);
        expect(await failed(deps.loadPlugin("shop"), refused)).toEqual({ words: NOT_SIGNED_IN, asked: 1 });
    });
    it("UNDER NO TOKEN a 403 is the answerer's own word too: the load fails and says the status, and nothing is asked", async () => {
        const { deps, refused } = await made(403, null, null);
        expect(await failed(deps.loadPlugin("shop"), refused)).toEqual({ words: "refused: the node did not give shop's client plugin (403)", asked: 0 });
    });
    it("any other answer fails the load and says the status: what could not be asked is not `there is none`", async () => {
        for (const status of [429, 500, 502, 503]) {
            const { deps, refused } = await made(status);
            await expect(deps.loadPlugin("shop")).rejects.toThrow(new RegExp(`^refused: the node did not give shop's client plugin \\(${status}\\)`));
            expect(refused).not.toHaveBeenCalled();
        }
    });
});

describe("an app's client plugin is asked for AGAIN (`pluginAgain`, gofractally/psibase#2705)", () => {
    afterEach(() => vi.unstubAllGlobals());

    /** A node that answers `status`, with these headers; what it was asked is kept. */
    const node = async (status: number, headers: Record<string, string> = {}, token: string | null = "a-token") => {
        const asked: { url: string; headers: Record<string, string> }[] = [];
        const refused = vi.fn();
        const cancelled = vi.fn(async () => undefined);
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init?: { headers?: Record<string, string> }) => {
                asked.push({ url, headers: { ...init?.headers } });
                return { ok: status >= 200 && status < 300, status, headers: new Headers(headers), body: { cancel: cancelled }, text: async () => "" };
            }),
        );
        const deps = await makeDeps({
            user: "alice",
            token: () => token ?? undefined,
            chain: "c0ffee",
            session: 1,
            sibling: (app, path) => `https://${app}.example${path}`,
            submit: async () => ({ id: "", block: 0, floor: 0 }),
            refused,
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
        } as Environment);
        return { deps, asked, refused, cancelled };
    };

    it("conditionally: the same file, with the user's token, `If-None-Match` the content id and the block to wait for; `304` is `the same`, and says no block (the node stamps none)", async () => {
        const { deps, asked, refused } = await node(304);
        expect(await deps.pluginAgain("shop", '"abc"', 12)).toEqual({ file: "same", block: 0 });
        expect(asked).toEqual([
            { url: "https://shop.example/client/client-plugin.wasm", headers: { Authorization: "Bearer a-token", "If-None-Match": '"abc"', "Psibase-At-Least-Block": "12" } },
        ]);
        expect(refused).not.toHaveBeenCalled();
    });
    it("no block to wait for (the host could not hear): no such header; nobody signed in: no token", async () => {
        const { deps, asked } = await node(304, {}, null);
        await deps.pluginAgain("shop", '"abc"', 0);
        expect(asked[0].headers).toEqual({ "If-None-Match": '"abc"' });
    });
    it("another file: it is handed on, with the block the node says the answer is of", async () => {
        const { deps, cancelled } = await node(200, { ETag: '"def"', "Psibase-Block": "14" });
        const answer = await deps.pluginAgain("shop", '"abc"', 12);
        expect(answer.block).toBe(14);
        expect((answer.file as unknown as { status: number }).status).toBe(200);
        expect(cancelled).not.toHaveBeenCalled();
    });
    it("the whole file again with the SAME content id (a server that ignores the condition): `the same`, and the file is not read", async () => {
        const { deps, cancelled } = await node(200, { ETag: '"abc"', "Psibase-Block": "14" });
        expect(await deps.pluginAgain("shop", '"abc"', 12)).toEqual({ file: "same", block: 14 });
        expect(cancelled).toHaveBeenCalledTimes(1);
    });
    it("for an app the node said has none: asked plainly (no condition), and what is there now is handed on", async () => {
        const { deps, asked, cancelled } = await node(200, { ETag: '"abc"', "Psibase-Block": "14" });
        const answer = await deps.pluginAgain("shop", undefined, 12);
        expect(asked[0].headers).toEqual({ Authorization: "Bearer a-token", "Psibase-At-Least-Block": "12" });
        expect((answer.file as unknown as { status: number }).status).toBe(200);
        expect(cancelled).not.toHaveBeenCalled();
    });
    it("ONLY `404` says the app has none now, with the block", async () => {
        const { deps, refused } = await node(404, { "Psibase-Block": "14" });
        expect(await deps.pluginAgain("shop", '"abc"', 12)).toEqual({ file: "none", block: 14 });
        expect(refused).not.toHaveBeenCalled();
    });
    it.each([401, 403])("THE NODE'S SIGN ON A %i (the token is not taken) says NOTHING about the file: the asking fails as not signed in, and the token is asked for again", async (status) => {
        const { deps, refused } = await node(status, { "WWW-Authenticate": SIGN });
        expect(await failed(deps.pluginAgain("shop", '"abc"', 12), refused)).toEqual({ words: NOT_SIGNED_IN, asked: 1 });
    });
    it.each([
        [200, "it is NOT ANOTHER FILE", '"abc"'],
        [404, "it is NOT `none now` for an app whose plugin runs", '"abc"'],
        [404, "it is NOT `none still` for an app the node said has none", undefined],
    ])("THE NODE'S SIGN ON A %i says NOTHING about the file, %s: the asking fails as not signed in, and the token is asked for again, once", async (status, _what, tag) => {
        const { deps, refused } = await node(status, { "WWW-Authenticate": SIGN, "Psibase-Block": "14" });
        expect(await failed(deps.pluginAgain("shop", tag, 12), refused)).toEqual({ words: NOT_SIGNED_IN, asked: 1 });
    });
    it("A 304 IS `the same`, whatever else the answer carries: the node puts its sign on no 304, and nobody is asked", async () => {
        const { deps, refused } = await node(304, { "WWW-Authenticate": SIGN });
        expect(await deps.pluginAgain("shop", '"abc"', 12)).toEqual({ file: "same", block: 0 });
        expect(refused).not.toHaveBeenCalled();
    });
    it.each([401, 403])("A %i WITH NO SIGN, under a token, says nothing about the file either: the asking fails with the status, and the token is NOT asked for again", async (status) => {
        const { deps, refused } = await node(status);
        expect(await failed(deps.pluginAgain("shop", '"abc"', 12), refused)).toEqual({ words: `refused: the node did not give shop's client plugin (${status})`, asked: 0 });
    });
    it("UNDER NO TOKEN the node's 401 says `sign in`, as before: the asking fails as not signed in, and the token is asked for", async () => {
        const { deps, refused } = await node(401, {}, null);
        expect(await failed(deps.pluginAgain("shop", '"abc"', 12), refused)).toEqual({ words: NOT_SIGNED_IN, asked: 1 });
    });
    it("any other answer says NOTHING about the file: the asking fails with the status", async () => {
        for (const status of [429, 500, 503]) {
            const { deps, refused } = await node(status);
            await expect(deps.pluginAgain("shop", '"abc"', 12)).rejects.toThrow(new RegExp(`^refused: the node did not give shop's client plugin \\(${status}\\)`));
            expect(refused).not.toHaveBeenCalled();
        }
    });
});

describe("an app's terminal view is asked for (`loadView`)", () => {
    afterEach(() => vi.unstubAllGlobals());

    it("with the user's token, at the app's own host; what is there is handed on, as its bytes", async () => {
        const { deps, asked, refused } = await made(200);
        expect(await deps.loadView!("shop")).toEqual(FILE);
        expect(asked).toEqual([{ url: "https://shop.example/cli/cli.wasm", authorization: "Bearer a-token" }]);
        expect(refused).not.toHaveBeenCalled();
    });
    it("ONLY `404` says the app has none", async () => {
        const { deps, refused } = await made(404);
        expect(await deps.loadView!("shop")).toBeUndefined();
        expect(refused).not.toHaveBeenCalled();
    });
    it.each([
        [200, "it is NOT THE FILE"],
        [404, "it is NOT `the app has none`"],
        [401, "the token is not taken"],
        [403, "the token is not taken"],
    ])("THE NODE'S SIGN ON A %i says nothing about the file, %s: the asking fails as not signed in, and the token is asked for again, once", async (status) => {
        const { deps, refused } = await made(status, SIGN);
        expect(await failed(deps.loadView!("shop"), refused)).toEqual({ words: NOT_SIGNED_IN, asked: 1 });
    });
    it.each([401, 403])("A %i WITH NO SIGN, under a token, is the answerer's own word: the asking fails and says the status, and the token is NOT asked for again", async (status) => {
        const { deps, refused } = await made(status);
        expect(await failed(deps.loadView!("shop"), refused)).toEqual({ words: `refused: the node did not give shop's terminal view (${status})`, asked: 0 });
    });
    it("UNDER NO TOKEN the node's 401 says `sign in` (such a request can get no sign): the asking fails as not signed in, and the token is asked for", async () => {
        const { deps, refused } = await made(401, null, null);
        expect(await failed(deps.loadView!("shop"), refused)).toEqual({ words: NOT_SIGNED_IN, asked: 1 });
    });
    it("UNDER NO TOKEN a 403 is the answerer's own word too: the asking fails and says the status, and nothing is asked", async () => {
        const { deps, refused } = await made(403, null, null);
        expect(await failed(deps.loadView!("shop"), refused)).toEqual({ words: "refused: the node did not give shop's terminal view (403)", asked: 0 });
    });
    it("any other answer fails the asking and says the status: what could not be asked is not `there is none`", async () => {
        for (const status of [429, 500, 503]) {
            const { deps, refused } = await made(status);
            expect(await failed(deps.loadView!("shop"), refused)).toEqual({ words: `refused: the node did not give shop's terminal view (${status})`, asked: 0 });
        }
    });
});

describe("a query says the block it wants to be answered at or after (gofractally/psibase#2425)", () => {
    afterEach(() => vi.unstubAllGlobals());

    const node = async (reply: Record<string, string>, token: string | undefined = "a-token") => {
        const sent: { url: string; headers: Record<string, string> }[] = [];
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init?: { headers?: Record<string, string> }) => {
                // (Not the question whether the service takes compiled queries, asked once of each: its
                // answer here is no schema, so the text goes to `/graphql`. pql.test.ts.)
                if (!url.endsWith("/pql-schema")) sent.push({ url, headers: init?.headers ?? {} });
                return {
                    ok: true,
                    status: 200,
                    headers: { get: (name: string) => reply[name] ?? null },
                    arrayBuffer: async () => new Uint8Array([1, 2]).buffer,
                    text: async () => "c0ffee",
                };
            }),
        );
        const deps = await makeDeps({
            user: "alice",
            token: () => token,
            chain: "c0ffee",
            session: 1,
            sibling: (app, path) => `https://${app}.example${path}`,
            submit: async () => ({ id: "", block: 0, floor: 0 }),
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
        } as Environment);
        return { deps, sent };
    };
    const body = new Uint8Array([0]);

    it("`Psibase-At-Least-Block: N`, decimal, on a plugin's read, a plain query and the host's own question, beside the token", async () => {
        const { deps, sent } = await node({ "Psibase-Block": "50" });
        await deps.read("tokens", "application/graphql", body, 50);
        await deps.query("tokens", "application/graphql", body, 51);
        await deps.stamped("branding", "application/graphql", body, 52);
        expect(sent.map((s) => [s.url, s.headers["Psibase-At-Least-Block"], s.headers.Authorization])).toEqual([
            ["https://tokens.example/graphql", "50", "Bearer a-token"],
            ["https://tokens.example/graphql", "51", "Bearer a-token"],
            ["https://branding.example/graphql", "52", "Bearer a-token"],
        ]);
    });
    it("no floor, no header: a request with none is byte for byte what it was", async () => {
        const { deps, sent } = await node({ "Psibase-Block": "50" });
        await deps.read("tokens", "application/graphql", body);
        await deps.read("tokens", "application/graphql", body, 0);
        await deps.read("tokens", "application/graphql", body, NaN);
        await deps.read("tokens", "application/graphql", body, 2 ** 32);
        for (const s of sent) expect(Object.keys(s.headers).sort()).toEqual(["Authorization", "Content-Type"]);
    });
    it("an answer the node parked says for how long (`Psibase-Waited`); one it did not park says nothing, and neither does an unreadable value", async () => {
        const parked = await node({ "Psibase-Block": "50", "Psibase-Waited": "412" });
        expect(await parked.deps.read("tokens", "application/graphql", body, 50)).toMatchObject({ block: 50, waited: 412 });
        const atOnce = await node({ "Psibase-Block": "50" });
        expect("waited" in (await atOnce.deps.read("tokens", "application/graphql", body, 50))).toBe(false);
        const odd = await node({ "Psibase-Block": "50", "Psibase-Waited": "soon" });
        expect("waited" in (await odd.deps.read("tokens", "application/graphql", body, 50))).toBe(false);
    });
    it("the head's stamp is asked with no floor (it is asked to learn where the node is) and says the chain's id", async () => {
        const { deps, sent } = await node({ "Psibase-Block": "77" });
        let chain = "";
        expect(await deps.headStamp((id) => (chain = id))).toBe(77);
        expect(chain).toBe("c0ffee");
        expect(sent[0].headers["Psibase-At-Least-Block"]).toBeUndefined();
    });
});

describe("room for a Wasm memory (room.ts; gofractally/psibase#3153)", () => {
    const env = (makeRoom?: () => Promise<void>) =>
        ({
            user: "alice",
            token: () => "a-token",
            chain: "c0ffee",
            session: 1,
            sibling: (app: string, path: string) => `https://${app}.example${path}`,
            submit: async () => ({ id: "", block: 0, floor: 0 }),
            outside: () => Promise.reject(new Error("no outside request in this test")),
            log: () => undefined,
            ...(makeRoom ? { makeRoom } : {}),
        }) as Environment;

    it("a host that is given somebody to ask (a host in a worker: its pages) asks THEM, each time", async () => {
        let asked = 0;
        const deps = await makeDeps(env(async () => void asked++));
        await deps.makeRoom!();
        await deps.makeRoom!();
        expect(asked).toBe(2);
    });
    it("a host that is given nobody (a host in the page itself) has nobody to ask: nothing is made up in its place", async () => {
        expect((await makeDeps(env())).makeRoom).toBeUndefined();
    });
});

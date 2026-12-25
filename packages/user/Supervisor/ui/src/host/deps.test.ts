// @vitest-environment node
// What the host is given (deps.ts): how an app's `/client/client-plugin.wasm` is
// asked for, and what each answer of the node means.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type Environment, makeDeps } from "./deps";

const made = async (status: number, token: string | undefined = "a-token") => {
    const asked: { url: string; authorization: string | undefined }[] = [];
    const refused = vi.fn();
    vi.stubGlobal(
        "fetch",
        vi.fn(async (url: string, init?: { headers?: Record<string, string> }) => {
            asked.push({ url, authorization: init?.headers?.Authorization });
            return { ok: status >= 200 && status < 300, status, text: async () => "" };
        }),
    );
    const deps = await makeDeps({
        user: "alice",
        token: () => token,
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
    it("a token the node no longer takes is a refusal, not `no plugin`: the load fails (the next page that asks tries again) and the token is asked for again", async () => {
        for (const status of [401, 403]) {
            const { deps, refused } = await made(status);
            await expect(deps.loadPlugin("shop")).rejects.toThrow(/^not-signed-in: /);
            expect(refused).toHaveBeenCalledTimes(1);
        }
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
    it("a token the node no longer takes, and any other answer, say NOTHING about the file: the asking fails (and the token is asked for again)", async () => {
        for (const status of [401, 403]) {
            const { deps, refused } = await node(status);
            await expect(deps.pluginAgain("shop", '"abc"', 12)).rejects.toThrow(/^not-signed-in: /);
            expect(refused).toHaveBeenCalledTimes(1);
        }
        for (const status of [429, 500, 503]) {
            const { deps, refused } = await node(status);
            await expect(deps.pluginAgain("shop", '"abc"', 12)).rejects.toThrow(new RegExp(`^refused: the node did not give shop's client plugin \\(${status}\\)`));
            expect(refused).not.toHaveBeenCalled();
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

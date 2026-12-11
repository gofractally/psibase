// @vitest-environment node
// What the host is given (deps.ts): how an app's `/client-plugin.wasm` is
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
        // Both addresses are asked at once: where a package's site has it, and its place in an app folder.
        expect(asked).toEqual([
            { url: "https://shop.example/client-plugin.wasm", authorization: "Bearer a-token" },
            { url: "https://shop.example/client/client-plugin.wasm", authorization: "Bearer a-token" },
        ]);
        expect(refused).not.toHaveBeenCalled();
    });
    it("ONLY `404` says the app has none: at its address in a package's site, and then at its place in an app folder", async () => {
        const { deps, asked, refused } = await made(404);
        expect(await deps.loadPlugin("shop")).toBeUndefined();
        expect(asked.map((one) => one.url)).toEqual(["https://shop.example/client-plugin.wasm", "https://shop.example/client/client-plugin.wasm"]);
        expect(refused).not.toHaveBeenCalled();
    });
    it("a first address the browser could not read (a cross-origin answer without the header: fetch THROWS) does not stop the second: an app folder's plugin is loaded", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string) => {
                if (url.endsWith("/client/client-plugin.wasm") || url.endsWith("/cli/cli.wasm")) {
                    return { ok: true, status: 200, text: async () => "", arrayBuffer: async () => new Uint8Array([0, 97, 115, 109]).buffer };
                }
                throw new TypeError("Failed to fetch");
            }),
        );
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
        expect(((await deps.loadPlugin("todo")) as unknown as { status: number }).status).toBe(200);
        expect((await deps.loadView?.("todo")) === undefined).toBe(false);
    });
    it("where both addresses could not be read, the load fails: that is not `no plugin`", async () => {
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
    it("an app folder's plugin is found at `/client/client-plugin.wasm`, asked with the same token", async () => {
        const asked: { url: string; authorization: string | undefined }[] = [];
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init?: { headers?: Record<string, string> }) => {
                asked.push({ url, authorization: init?.headers?.Authorization });
                const status = url.endsWith("/client/client-plugin.wasm") ? 200 : 404;
                return { ok: status === 200, status, text: async () => "" };
            }),
        );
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
        const answer = await deps.loadPlugin("todo");
        expect((answer as unknown as { status: number }).status).toBe(200);
        expect(asked).toEqual([
            { url: "https://todo.example/client-plugin.wasm", authorization: "Bearer a-token" },
            { url: "https://todo.example/client/client-plugin.wasm", authorization: "Bearer a-token" },
        ]);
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

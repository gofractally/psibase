import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
    currentVersions,
    fileKey,
    keepFile,
    keepsAny,
    keptFile,
    versionOf,
} from "./file-cache";

// The part of the Cache API the module uses, over a map.
class FakeCache {
    entries = new Map<string, Uint8Array>();
    private href = (r: RequestInfo | URL) =>
        new URL(typeof r === "string" ? r : r instanceof URL ? r.href : r.url, location.href)
            .href;
    async keys(r: RequestInfo | URL, o?: { ignoreSearch?: boolean }) {
        const want = this.href(r).split("?")[0];
        return [...this.entries.keys()]
            .filter((k) => !o?.ignoreSearch || k.split("?")[0] === want)
            .map((url) => ({ url }) as Request);
    }
    async match(r: RequestInfo | URL) {
        const hit = this.entries.get(this.href(r));
        return hit && new Response(hit as unknown as BodyInit);
    }
    async put(r: RequestInfo | URL, res: Response) {
        this.entries.set(this.href(r), new Uint8Array(await res.arrayBuffer()));
    }
    async delete(r: RequestInfo | URL) {
        return this.entries.delete(this.href(r));
    }
}

const URL_A = "https://tokens.example.test/plugin.wasm";
const V1 = "00112233aabbccdd";
const V2 = "ffeeddcc00112233";
let cache: FakeCache;

beforeEach(() => {
    cache = new FakeCache();
    vi.stubGlobal("caches", { open: async () => cache, delete: async () => true });
});
afterEach(() => vi.unstubAllGlobals());

describe("the version an answer names", () => {
    it("is the node's sixteen hex digits, quoted or not", () => {
        expect(versionOf(V1)).toBe(V1);
        expect(versionOf(`"${V1}"`)).toBe(V1);
        expect(versionOf(`W/"${V1}"`)).toBe(V1);
    });
    it("is nothing for any other header", () => {
        expect(versionOf(null)).toBeUndefined();
        expect(versionOf("")).toBeUndefined();
        expect(versionOf("abc")).toBeUndefined();
        expect(versionOf(V1 + "00")).toBeUndefined();
    });
});

describe("kept files", () => {
    it("come back only under the version they were kept with", async () => {
        await keepFile(URL_A, V1, new Uint8Array([1, 2, 3]));
        expect(await keepsAny(URL_A)).toBe(true);
        expect(await keptFile(URL_A, V1)).toEqual(new Uint8Array([1, 2, 3]));
        expect(await keptFile(URL_A, V2)).toBeUndefined();
    });
    it("are not kept when the answer named no version", async () => {
        await keepFile(URL_A, null, new Uint8Array([1]));
        expect(await keepsAny(URL_A)).toBe(false);
    });
    it("keep one version of a file", async () => {
        await keepFile(URL_A, V1, new Uint8Array([1]));
        await keepFile(URL_A, V2, new Uint8Array([2]));
        expect(cache.entries.size).toBe(1);
        expect(await keptFile(URL_A, V1)).toBeUndefined();
        expect(await keptFile(URL_A, V2)).toEqual(new Uint8Array([2]));
    });
    it("are simply absent without a Cache API", async () => {
        vi.stubGlobal("caches", {
            open: async () => {
                throw new Error("no");
            },
        });
        await keepFile(URL_A, V1, new Uint8Array([1]));
        expect(await keepsAny(URL_A)).toBe(false);
        expect(await keptFile(URL_A, V1)).toBeUndefined();
    });
});

describe("asking sites for the current versions", () => {
    const files = [
        { service: "tokens", path: "/plugin.wasm" },
        { service: "accounts", path: "/plugin.wasm" },
        { service: 'bad"name', path: "/plugin.wasm" },
    ];
    const answer = (body: unknown, ok = true) =>
        vi.stubGlobal(
            "fetch",
            vi.fn(async () => new Response(JSON.stringify(body), { status: ok ? 200 : 500 })),
        );

    it("is one request when sites knows every file, and leaves out names that are not plain", async () => {
        answer({ hashes: [V1 + "0".repeat(48), V2 + "0".repeat(48)] });
        const versions = await currentVersions(files);
        const calls = (fetch as unknown as ReturnType<typeof vi.fn>).mock.calls;
        expect(calls.length).toBe(1);
        const sent = String((calls[0]![1] as RequestInit).body);
        expect(String(calls[0]![0])).toContain("/plugin-hashes");
        expect(JSON.parse(sent).files).toEqual([
            { site: "tokens", path: "/plugin.wasm" },
            { site: "accounts", path: "/plugin.wasm" },
        ]);
        expect(sent).not.toContain("bad");
        expect(versions?.get(fileKey(files[0]!))).toBe(V1);
        expect(versions?.get(fileKey(files[1]!))).toBe(V2);
    });
    it("asks Files, once, for the files sites does not know: a site kept in Files names a file by its content id", async () => {
        const ID = "bafkreigkmbztslxhdw6ruljvnq6kuiz7r6bivyl7r6f2qvyo4nerxyjivm";
        const calls: { url: string; body: string }[] = [];
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string, init: RequestInit) => {
                calls.push({ url: String(url), body: String(init.body) });
                return String(url).includes("/plugin-hashes")
                    ? new Response(JSON.stringify({ hashes: [null, V1 + "0".repeat(48)] }))
                    : new Response(JSON.stringify({ ids: [ID] }));
            }),
        );
        const versions = await currentVersions(files);
        expect(calls.length).toBe(2);
        expect(calls[1]!.url).toContain("ipfs");
        expect(calls[1]!.url).toContain("/plugin-ids");
        expect(JSON.parse(calls[1]!.body).files).toEqual([{ site: "tokens", path: "/plugin.wasm" }]);
        expect(versions?.get(fileKey(files[0]!))).toBe(ID);
        expect(versions?.get(fileKey(files[1]!))).toBe(V1);
        // The id is a version a file is kept under, as the node's ETag names it.
        expect(versionOf(`"${ID}"`)).toBe(ID);
        await keepFile(URL_A, `"${ID}"`, new Uint8Array([7]));
        expect(await keptFile(URL_A, ID)).toEqual(new Uint8Array([7]));
    });
    it("goes on with what sites said when Files has no answer", async () => {
        vi.stubGlobal(
            "fetch",
            vi.fn(async (url: string) =>
                String(url).includes("/plugin-hashes")
                    ? new Response(JSON.stringify({ hashes: [null, V1 + "0".repeat(48)] }))
                    : new Response("no such service", { status: 404 }),
            ),
        );
        const versions = await currentVersions(files);
        expect(versions?.has(fileKey(files[0]!))).toBe(false);
        expect(versions?.get(fileKey(files[1]!))).toBe(V1);
    });
    it("is nothing when the question fails", async () => {
        answer({ error: "sign-in required" }, false);
        expect(await currentVersions(files)).toBeUndefined();
    });
    it("asks nothing for no files", async () => {
        answer({});
        expect((await currentVersions([]))?.size).toBe(0);
        expect((fetch as unknown as ReturnType<typeof vi.fn>).mock.calls.length).toBe(0);
    });
});

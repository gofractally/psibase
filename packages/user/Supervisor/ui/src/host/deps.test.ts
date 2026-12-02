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
        expect(asked).toEqual([{ url: "https://shop.example/client-plugin.wasm", authorization: "Bearer a-token" }]);
        expect(refused).not.toHaveBeenCalled();
    });
    it("ONLY `404` says the app has none", async () => {
        const { deps, refused } = await made(404);
        expect(await deps.loadPlugin("shop")).toBeUndefined();
        expect(refused).not.toHaveBeenCalled();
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

import { beforeEach, describe, expect, it, vi } from "vitest";

import { answer } from "../answer";
import { openBytes } from "../session";
import { credential, decide, type HttpCredentialOp, type Policy, type RecordRow } from "./access";
import type { stored, Shelf } from "./store";

vi.mock("../store", () => ({ seesOwnPage: async () => true }));
const fake = "test-only-synthetic-credential";
const ticket = "a".repeat(32);
const name = "service";
const policy: Policy = {
    label: "Example",
    origin: "https://example.org",
    auth: "bearer",
    delegated: true,
    routes: [{ method: "POST", path: "/v1/chat" }],
};
const setup = { action: "setup", name, ticket, policy } as const;
const status = { action: "status", name } as const;
const key = async () => new Uint8Array(32).fill(3);
const rows = new Map<string, RecordRow>();
const shelf: Shelf = {
    byName: async (id) => rows.get(id),
    byTicket: async (ticket) => [...rows.values()].find((row) => row.ticket === ticket),
    put: async (row) => {
        rows.set(row.id, structuredClone(row));
    },
    remove: async (id) => {
        rows.delete(id);
    },
};
const storage: typeof stored = async (run) => run(shelf);
const op = (request: HttpCredentialOp["request"], caller = "ai", account = "alice", app = "ai"): HttpCredentialOp => ({
    op: "ks/http-credential",
    account,
    app,
    caller,
    request,
});
const send = (...args: Parameters<typeof op>) => credential(op(...args), key, storage);
const show = async (ticket: string) => {
    const result = await decide({ action: "show", ticket }, key, storage);
    if (!result?.nonce) throw Error("No request");
    return result.nonce;
};
const approve = async (nonce: string, secret = fake, maxCalls?: number, expires?: number) =>
    decide({ action: "approve", ticket, nonce, secret, maxCalls, expires }, key, storage);
const ready = async (params = setup.policy) => {
    await send({ ...setup, policy: params });
    await approve(await show(ticket));
    const { version } = await send(status);
    if (!version) throw Error("No grant");
    return { action: "use", name, version } as const;
};

beforeEach(() => {
    rows.clear();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify("ab".repeat(32))));
});

describe("Vault HTTP credentials", () => {
    it("refuses app access to the host-only operation and to private decisions", async () => {
        await expect(answer("ai", "alice", op(setup))).rejects.toThrow("not a request an app can make");
        await expect(answer("host", "host", { op: "ks/own", account: "alice", app: "ai", request: op(setup) })).rejects.toThrow();
        await expect(send({ ...setup, action: "approve" } as never)).rejects.toThrow();
        expect(rows.size).toBe(0);
    });
    it("returns no secret for setup, request review or status, even to the owner", async () => {
        expect(await send(setup)).toEqual({ state: "pending", name });
        expect(await send(status)).toEqual({ state: "missing", name });
        expect(await send({ ...status, ticket })).toEqual({ state: "pending", name });
        const nonce = await show(ticket);
        expect(await approve(ticket)).toBeUndefined();
        expect(await approve(nonce)).toEqual({ done: true });
        expect(await approve(nonce)).toBeUndefined();
        const result = await send({ ...status, ticket });
        expect(result).toMatchObject({ state: "ready", name, policy });
        expect(result).not.toHaveProperty("secret");
        expect(JSON.stringify([...rows.values()])).not.toContain(fake);
        const sealed = [...rows.values()][0].sealed!;
        expect(new TextDecoder().decode(sealed)).not.toContain(fake);
        await expect(openBytes(await key(), "alice", "ai", name, sealed)).rejects.toThrow();
        expect(await send({ ...status, ticket: "b".repeat(32) })).toEqual({ state: "missing", name });
        await expect(send({ action: "use", name, version: ticket })).rejects.toThrow(/changed/);
    });
    it("requires the right owner, account, delegation, and a live version", async () => {
        const use = await ready({ ...policy, delegated: false });
        expect(await send(use)).toMatchObject({ state: "ready", secret: fake });
        expect(await send(use, "pside")).toEqual({ state: "missing", name });
        expect(await send(use, "ai", "bob")).toEqual({ state: "missing", name });
        expect(await send(use, "pside", "alice", "pside")).toEqual({ state: "missing", name });
        await expect(send(setup, "pside")).rejects.toThrow();
        await expect(send({ ...status, ticket }, "pside")).rejects.toThrow();
        await expect(send({ action: "forget", name }, "pside")).rejects.toThrow();
        await expect(
            credential(
                op(use),
                async () => {
                    throw Error("locked");
                },
                storage,
            ),
        ).rejects.toThrow("locked");
        await send({ action: "forget", name });
        expect(await send(use)).toEqual({ state: "missing", name });
    });
    it("enforces a shared remaining budget before releasing a secret, across callers", async () => {
        await send(setup);
        await approve(await show(ticket), fake, 2);
        const { version } = await send(status, "pside");
        const use = { action: "use", name, version: version! } as const;
        expect(await send(use, "pside")).toMatchObject({ state: "ready", secret: fake, remaining: 1 });
        expect(await send(use, "cryptopoly")).toMatchObject({ state: "ready", secret: fake, remaining: 0 });
        expect(await send(use)).toMatchObject({ state: "exhausted", remaining: 0 });
        expect(await send(use)).not.toHaveProperty("secret");
    });
    it("only narrows limits, honors expiry, and refuses stale requests", async () => {
        const now = Date.now();
        const clock = vi.spyOn(Date, "now").mockReturnValue(now);
        try {
            await send({ ...setup, policy: { ...policy, maxCalls: 2, expires: now + 1000 } });
            const nonce = await show(ticket);
            await expect(approve(nonce, fake, 3, now + 1000)).rejects.toThrow(/reduce/);
            await expect(approve(nonce, fake, 2)).rejects.toThrow(/reduce/);
            await approve(nonce, fake, 1, now + 500);
            const { version } = await send(status);
            clock.mockReturnValue(now + 501);
            const result = await send({ action: "use", name, version: version! });
            expect(result.state).toBe("expired");
            expect(result).not.toHaveProperty("secret");
            const second = "b".repeat(32);
            await send({ ...setup, ticket: second });
            clock.mockReturnValue(now + 301000);
            expect(await send({ ...status, ticket: second })).toEqual({ state: "expired", name });
            await expect(show(second)).rejects.toThrow("No request");
        } finally {
            clock.mockRestore();
        }
    });
    it("preserves an existing connection on decline and invalidates it only on approval", async () => {
        const use = await ready();
        await expect(send(setup)).rejects.toThrow(/registered/);
        const second = "b".repeat(32);
        await send({ ...setup, ticket: second });
        expect(await decide({ action: "decline", ticket: second, nonce: await show(second) }, key, storage)).toEqual({ done: true });
        expect(await send({ ...status, ticket: second })).toEqual({ state: "declined", name });
        expect(await send(use)).toMatchObject({ secret: fake });
        await send(setup);
        await approve(await show(ticket), "replacement");
        await expect(send(use)).rejects.toThrow(/changed/);
    });
    it("authenticates storage and isolates each credential from other slots", async () => {
        const use = await ready();
        const row = [...rows.values()][0];
        rows.set(row.id.replace(/:service$/, ":other"), row);
        await expect(send({ ...use, name: "other" })).rejects.toThrow(/unavailable/);
        row.sealed![0] ^= 1;
        await expect(send(use)).rejects.toThrow(/unavailable/);
    });
    it("rejects invalid authority, routes, and credential text", async () => {
        for (const patch of [
            { origin: "http://example.org" },
            { origin: "https://example.org/path" },
            { origin: "https://user@example.org" },
            { routes: [] },
            { routes: [{ method: "GET", path: "/a/../b" }] },
            { maxCalls: -1 },
        ]) {
            await expect(send({ ...setup, policy: { ...policy, ...patch } as Policy })).rejects.toThrow();
        }
        await send(setup);
        const nonce = await show(ticket);
        await expect(approve(nonce, "")).rejects.toThrow();
        await expect(approve(nonce, "private\r\nother")).rejects.toThrow();
        await expect(approve(nonce, "abc ".repeat(2000))).rejects.toThrow();
    });
    it("enforces the transport token format without selecting the provider", async () => {
        const token = { prefix: "example_", label: "Example access token" };
        for (const bad of [{ prefix: "" }, { prefix: ".*" }, { label: "fake\nlabel" }, { prefix: "x".repeat(33) }]) {
            await expect(send({ ...setup, policy: { ...policy, token: { ...token, ...bad } } })).rejects.toThrow();
        }
        await expect(send({ ...setup, policy: { ...policy, token, auth: "none" } })).rejects.toThrow();
        await send({ ...setup, policy: { ...policy, token } });
        const nonce = await show(ticket);
        for (const secret of [fake, "example_", "example_invalid!", "example_" + "a".repeat(257)])
            await expect(approve(nonce, secret)).rejects.toThrow(/Example access token/);
        expect(await approve(nonce, "example_TestOnly_123")).toEqual({ done: true });
        expect((await send(status)).policy?.token).toEqual(token);
    });
    it("accepts a keyless localhost service with explicit approval", async () => {
        await send({ ...setup, policy: { ...policy, origin: "http://localhost:11765", auth: "none" } });
        const nonce = await show(ticket);
        await expect(approve(nonce)).rejects.toThrow();
        await approve(nonce, "");
        expect((await send(status)).state).toBe("ready");
    });
});

describe("Vault discovery upgrade", () => {
    const next = "b".repeat(32);
    const get = { method: "GET", path: "/v1/models" } as const;
    const expanded: Policy = { ...policy, routes: [...policy.routes, get] };
    const upgrade = { ...setup, ticket: next, policy: expanded, reuse: true };
    const extend = (nonce: string) => decide({ action: "extend", ticket: next, nonce }, key, storage);
    it("needs a private decision and keeps the current key, expiry and remaining quota", async () => {
        const expires = Date.now() + 60000;
        await send(setup);
        await approve(await show(ticket), fake, 3, expires);
        const before = await send(status);
        const oldUse = { action: "use", name, version: before.version! } as const;
        await send(oldUse);
        expect(await send(upgrade)).toMatchObject({ state: "pending" });
        const review = await decide({ action: "show", ticket: next }, key, storage);
        expect(review).toMatchObject({ reuse: true, policy: { routes: expanded.routes, expires }, remaining: 2 });
        expect(JSON.stringify(review)).not.toContain(fake);
        expect((await send(status)).policy?.routes).toEqual(policy.routes);
        expect(await extend(ticket)).toBeUndefined();
        const nonce = await show(next);
        await expect(decide({ action: "approve", ticket: next, nonce, secret: "other" }, key, storage)).rejects.toThrow();
        expect(await send(oldUse)).toMatchObject({ remaining: 1 });
        expect(await extend(nonce)).toEqual({ done: true });
        expect(await extend(nonce)).toBeUndefined();
        const updated = await send({ ...status, ticket: next });
        expect(updated.version).not.toBe(before.version);
        expect(updated).toMatchObject({ state: "ready", remaining: 1, policy: { ...expanded, expires, maxCalls: 3 } });
        expect(updated).not.toHaveProperty("secret");
        await expect(send(oldUse)).rejects.toThrow(/changed/);
        expect(await send({ ...oldUse, version: updated.version! })).toMatchObject({ secret: fake, remaining: 0 });
        expect((await send(status)).state).toBe("exhausted");
    });
    it("rejects reuse beyond the single model list, account, app, slot and policy", async () => {
        await expect(send(upgrade)).rejects.toThrow();
        const use = await ready();
        await expect(send(upgrade, "game")).rejects.toThrow();
        await expect(send(upgrade, "ai", "bob")).rejects.toThrow();
        await expect(send({ ...upgrade, name: "other" })).rejects.toThrow();
        for (const patch of [
            { origin: "https://other.example.org" },
            { auth: "x-api-key" },
            { delegated: false },
            { maxCalls: 50 },
            { expires: Date.now() + 10000 },
            { routes: [get] },
            { routes: [...policy.routes, { ...get, prefix: true }] },
            { routes: [...policy.routes, { ...get, path: "/v1/anything" }] },
            { routes: [...policy.routes, { ...get, method: "POST" }] },
            { routes: [{ ...policy.routes[0], path: "/v1/other" }, get] },
        ]) {
            await expect(send({ ...upgrade, policy: { ...expanded, ...patch } as Policy })).rejects.toThrow();
        }
        expect((await send(status)).version).toBe(use.version);
    });
    it("keeps the previous policy if declined and cannot reactivate spent grants", async () => {
        await send(setup);
        await approve(await show(ticket), fake, 1);
        const before = await send(status);
        await send(upgrade);
        await decide({ action: "decline", ticket: next, nonce: await show(next) }, key, storage);
        expect(await send({ ...status, ticket: next })).toMatchObject({ state: "declined" });
        expect(await send(status)).toEqual(before);
        await send({ ...upgrade, ticket });
        const nonce = await show(ticket);
        await send({ action: "use", name, version: before.version! });
        await expect(decide({ action: "extend", ticket, nonce }, key, storage)).rejects.toThrow();
        expect((await send(status)).state).toBe("exhausted");
    });
    it("allows the Gemini path and a keyless local server with matching approvals", async () => {
        for (const [origin, auth, path] of [
            ["https://generativelanguage.googleapis.com", "bearer", "/v1beta/openai/models"],
            ["http://127.0.0.1:31415", "none", "/v1/models"],
        ] as const) {
            rows.clear();
            const existing = { ...policy, origin, auth };
            await send({ ...setup, policy: existing });
            await approve(await show(ticket), auth === "none" ? "" : fake);
            await send({ ...upgrade, policy: { ...existing, routes: [...existing.routes, { ...get, path }] } });
            expect(await extend(await show(next))).toEqual({ done: true });
            expect((await send(status)).policy?.routes.at(-1)).toEqual({ ...get, path });
        }
    });
});

describe("Adding an owner read to a saved token", () => {
    const next = "b".repeat(32);
    const token = { prefix: "test_", label: "Test token" };
    const get = { method: "GET", path: "/profile" } as const;
    const original: Policy = { ...policy, token, routes: [...policy.routes, { method: "GET", path: "/items", prefix: true }] };
    const proposal: Policy = { ...original, routes: [...original.routes, get] };
    const ask = { ...setup, ticket: next, policy: proposal, reuse: true };
    const saved = "test_SyntheticOnly";
    const extend = (nonce: string) => decide({ action: "extend", ticket: next, nonce }, key, storage);

    it.each([false, true])("preserves version, limits, entry and delegated scope, including pre-format tokens (%s)", async (legacy) => {
        const expires = Date.now() + 60000;
        const initial = legacy ? { ...original, token: undefined } : original;
        await send({ ...setup, policy: initial });
        await approve(await show(ticket), saved, 3, expires);
        const old = await send(status);
        expect(await send(ask)).toMatchObject({ state: "pending" });
        const review = await decide({ action: "show", ticket: next }, key, storage);
        expect(review).toMatchObject({ addedRead: true, reuse: true, remaining: 3, policy: { origin: initial.origin, routes: proposal.routes } });
        expect(JSON.stringify(review)).not.toContain(saved);
        expect(await send(status)).toEqual(old);
        const use = { action: "use", name, version: old.version! } as const;
        await send(use);
        expect(await extend(await show(next))).toEqual({ done: true });
        const updated = await send(status);
        expect(updated).toEqual({ ...old, remaining: 2, policy: { ...old.policy, routes: proposal.routes } });
        expect(await send(use)).toMatchObject({ remaining: 1, secret: saved });
        await expect(send({ ...ask, ticket, policy: { ...proposal, routes: [...proposal.routes, { ...get, path: "/another" }] } })).rejects.toThrow();
    });

    it("rejects wildcard or extra reads and any change to existing authority", async () => {
        await send({ ...setup, policy: original });
        await approve(await show(ticket), saved);
        const initial = await send(status);
        for (const patch of [
            { delegated: false }, { auth: "x-api-key" }, { origin: "https://other.example" }, { expires: Date.now() + 1000 },
            { maxCalls: 1 }, { token: { ...token, prefix: "t" } }, { token: { ...token, label: "Another" } },
            { routes: [...original.routes, get, { ...get, path: "/extra" }] },
            { routes: [{ ...original.routes[0], prefix: true }, ...original.routes.slice(1), get] },
            ...[{ prefix: true }, { method: "POST" }, { path: "/profile/*" }, { path: "/:dynamic" }, { path: "/items/one" }]
                .map((change) => ({ routes: [...original.routes, { ...get, ...change }] })),
        ]) await expect(send({ ...ask, policy: { ...proposal, ...patch } as Policy })).rejects.toThrow();
        await send(ask);
        await decide({ action: "decline", ticket: next, nonce: await show(next) }, key, storage);
        expect(await send(status)).toEqual(initial);
    });
});

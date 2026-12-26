// The trusted broker stamps the identity. The plugin supplies only a named
// request, never an account, a destination URL or an Authorization header.
import { describe, expect, it, vi } from "vitest";

import { makeCredentialDoor } from "./http-frame";
import { credentialFetch } from "./http-network";
import { checkedInput, checkedPolicy, type HttpPolicy } from "./http-policy";

const owner = { chain: "chain", user: "alice", app: "ai", via: "ai" };
const delegated = { ...owner, app: "pside" };
const name = "provider";
const version = "a".repeat(32);
const ticket = "b".repeat(32);
const secret = "synthetic-test-only";
const policy: HttpPolicy = {
    label: "Example",
    origin: "https://example.org",
    auth: "bearer",
    delegated: true,
    routes: [
        { method: "POST", path: "/v1/messages" },
        { method: "GET", path: "/repos/me/demo", prefix: true },
    ],
};
const setup = { action: "setup", ticket, policy };
const request = { action: "request", version, job: "job", method: "POST", path: "/v1/messages", body: "{}" };
const cancel = { action: "cancel", job: request.job };
const ready = { state: "ready", name, version, policy, secret };
const signal = new AbortController().signal;
const result = { status: 200, headers: {}, body: "ok" };

function harness() {
    const vault = vi.fn(async (_: object): Promise<{ ok: boolean; value?: unknown; code?: string; message?: string }> => ({ ok: true, value: ready }));
    const show = vi.fn(async () => {});
    const send = vi.fn(async (_policy: HttpPolicy, _input: unknown, _key: string, _signal: AbortSignal) => result);
    const door = makeCredentialDoor({ vault, show, send });
    const run = (args: object, who = owner, abort = signal) => door(JSON.stringify({ name, ...args }), who, abort);
    return { run, vault, show, send };
}

describe("Supervisor HTTP credential broker", () => {
    it("forwards a request to reuse a saved key only from the owner", async () => {
        const { run, vault } = harness();
        const reuse = { ...setup, reuse: true };
        await expect(run(reuse, delegated)).rejects.toThrow();
        await expect(run({ ...setup, reuse: "yes" })).rejects.toThrow();
        expect(vault).not.toHaveBeenCalled();
        await run({ ...reuse, secret, extension: "ignore" });
        expect(vault).toHaveBeenCalledWith(expect.objectContaining({ request: { name, ...reuse } }));
    });
    it("derives owner and account from broker context, strips untrusted fields and never returns Vault secrets", async () => {
        const { run, vault, show } = harness();
        vault.mockResolvedValueOnce({ ok: true, value: { name, state: "pending", secret } });
        const reply = await run({ ...setup, app: "forged", account: "other", caller: "other", secret, policy: { ...policy, secret } });
        expect(JSON.parse(reply)).toEqual({ state: "pending", ready: false, pending: true });
        expect(vault).toHaveBeenCalledWith({
            op: "ks/http-credential",
            app: owner.via,
            caller: owner.app,
            account: owner.user,
            request: { name, ...setup },
        });
        expect(show).toHaveBeenCalledWith(owner, ticket);
        expect(JSON.parse(await run({ action: "status", ticket }))).toEqual({ state: "ready", ready: true, pending: false, policy, version });
        expect(await run({ action: "forget" })).toBe("{}");
    });

    it("blocks direct Vault commands, delegated administration, malformed handles, and unsigned users", async () => {
        const { run, vault, show, send } = harness();
        for (const action of [setup, { action: "status", ticket }, { action: "forget" }]) {
            await expect(run(action, delegated)).rejects.toThrow();
        }
        for (const action of [
            { action: "use", version },
            { ...setup, ticket: "bad" },
            { ...request, version: "bad" },
            { ...request, name: "../provider" },
            { ...request, job: "not valid" },
        ])
            await expect(run(action)).rejects.toThrow();
        for (const field of ["user", "chain", "via", "app"]) await expect(run(request, { ...owner, [field]: "" })).rejects.toThrow();
        expect(vault).not.toHaveBeenCalled();
        expect(show).not.toHaveBeenCalled();
        expect(send).not.toHaveBeenCalled();
    });

    it("permits a delegated plugin, binds the version twice, and returns just the network reply", async () => {
        const { run, vault, send } = harness();
        expect(JSON.parse(await run({ ...request, origin: "https://unexpected.org", secret: "forged" }, delegated))).toEqual(result);
        const scope = { op: "ks/http-credential", app: "ai", caller: "pside", account: "alice" };
        expect(vault).toHaveBeenNthCalledWith(1, { ...scope, request: { name, action: "status" } });
        expect(vault).toHaveBeenNthCalledWith(2, { ...scope, request: { name, action: "use", version } });
        expect(send).toHaveBeenCalledWith(
            policy,
            {
                method: request.method,
                path: request.path,
                body: request.body,
                headers: { "content-type": "application/json" },
            },
            secret,
            expect.anything(),
        );
    });

    it("rejects out-of-policy calls before charging and fails closed on revoked or replaced credentials", async () => {
        const { run, vault, send } = harness();
        for (const patch of [
            { name: "other" },
            { version: ticket },
            { policy: { ...policy, delegated: false } },
            { state: "expired" },
            { state: "exhausted" },
            { state: "pending" },
            { state: "declined" },
            { state: "missing" },
        ]) {
            vault.mockResolvedValueOnce({ ok: true, value: { ...ready, ...patch } });
            await expect(run(request, delegated)).rejects.toThrow();
        }
        await expect(run({ ...request, path: "/unauthorized" })).rejects.toThrow();
        await expect(run({ ...request, headers: { Authorization: "Bearer wrong" } })).rejects.toThrow();
        expect(vault.mock.calls.every(([op]) => (op as { request: { action: string } }).request.action === "status")).toBe(true);
        for (const patch of [
            { state: "exhausted" },
            { policy: { ...policy, origin: "https://unexpected.org" } },
            { version: ticket },
            { secret: undefined },
        ]) {
            vault.mockResolvedValueOnce({ ok: true, value: ready }).mockResolvedValueOnce({ ok: true, value: { ...ready, ...patch } });
            await expect(run(request)).rejects.toThrow();
        }
        expect(send).not.toHaveBeenCalled();
    });

    it("keeps private failure details out of caller errors", async () => {
        const { run, vault, send } = harness();
        vault.mockResolvedValueOnce({ ok: false, code: "locked", message: secret });
        await expect(run(request)).rejects.toThrow("Unlock Vault");
        vault.mockResolvedValueOnce({ ok: false, message: secret });
        await expect(run(request)).rejects.not.toThrow(secret);
        send.mockRejectedValueOnce(Error(secret));
        await expect(run(request)).rejects.not.toThrow(secret);
    });

    it("scopes cancellation to a caller and job, and forget cancels every caller in that scope", async () => {
        const { run, send } = harness();
        send.mockImplementation(
            async (_p, _i, _k, signal) =>
                new Promise((_, reject) => {
                    signal.addEventListener("abort", () => reject(Error("stopped")), { once: true });
                }),
        );
        const other = { ...delegated, app: "cryptopoly" };
        const a = expect(run(request, delegated)).rejects.toThrow(/cancelled/);
        const b = expect(run(request, other)).rejects.toThrow(/cancelled/);
        await vi.waitFor(() => expect(send).toHaveBeenCalledTimes(2));
        await expect(run(request, other)).rejects.toThrow();
        for (const wrong of [{ user: "bob" }, { chain: "other" }, { app: "unrelated" }, { via: "other" }]) await run(cancel, { ...delegated, ...wrong });
        expect(send.mock.calls.some(([, , , signal]) => signal.aborted)).toBe(false);
        await run(cancel, delegated);
        await a;
        expect(send.mock.calls[1][3].aborted).toBe(false);
        await run(cancel, owner);
        await b;
        const c = expect(run(request, delegated)).rejects.toThrow(/cancelled/);
        await vi.waitFor(() => expect(send).toHaveBeenCalledTimes(3));
        await run({ action: "forget" });
        await c;
        send.mockResolvedValueOnce(result);
        expect(JSON.parse(await run(request, delegated))).toEqual(result);
    });

    it("honors caller shutdown before asking Vault", async () => {
        const { run, vault } = harness();
        await expect(run(request, delegated, AbortSignal.abort())).rejects.toThrow();
        expect(vault).not.toHaveBeenCalled();
    });
});

describe("HTTP destination and path validation", () => {
    it("requires a bare HTTPS origin except for keyless loopback endpoints", () => {
        for (const origin of [
            "http://example.org",
            "https://example.org/",
            "https://example.org/path",
            "https://u:p@example.org",
            "https://example.org?query",
            "https://example.org#fragment",
            "file:///etc",
            "http://localhost:1234",
            "https://127.0.0.2",
        ]) {
            expect(() => checkedPolicy({ ...policy, origin })).toThrow();
        }
        for (const origin of ["http://localhost:1234", "http://127.0.0.1:8080"]) {
            expect(checkedPolicy({ ...policy, auth: "none", origin }).origin).toBe(origin);
        }
        for (const patch of [{ routes: [] }, { maxCalls: 0 }, { maxCalls: 1_000_001 }, { expires: 1.5 }, { auth: "cookie" }]) {
            expect(() => checkedPolicy({ ...policy, ...patch })).toThrow();
        }
    });
    it("rejects ASCII controls in approval labels and decoded paths", () => {
        for (const code of [...Array(32).keys(), 127]) {
            const control = String.fromCharCode(code);
            expect(() => checkedPolicy({ ...policy, label: "a" + control + "b" })).toThrow();
            const path = "/repos/me/demo/a" + encodeURIComponent(control) + "b";
            expect(() => checkedInput(policy, { method: "GET", path })).toThrow();
        }
    });
    it("matches exact methods and path segments, rejects traversal, and supports GitHub branch names", () => {
        const base = "/repos/me/demo";
        const get = (path: string) => checkedInput(policy, { method: "GET", path });
        const allowed = base + "/git/ref/heads%2Ffeature%2Fbranch?per_page=100";
        expect(get(allowed).path).toBe(allowed);
        for (const path of [
            base + "2",
            "//example.org",
            "https://example.org",
            "/v1/messages",
            base + "#x",
            ...["../other", "./other", "%2e%2e/other", "%2e%2e%2fother", "%252e%252e/other", "x%5cy", "x\\y", "/other", "a;b", "%zz"].map(
                (s) => base + "/" + s,
            ),
        ]) {
            expect(() => get(path)).toThrow();
        }
        expect(() => checkedInput(policy, { ...request, path: request.path + "/more" })).toThrow();
        expect(() => checkedInput(policy, { method: "GET", path: base, body: "sent" })).toThrow();
    });
    it("rejects unapproved headers, ambiguous duplicates, and line breaks", () => {
        for (const headers of [
            { Authorization: "Bearer test" },
            { "x-api-key": "test" },
            { Cookie: "x" },
            { Host: "other" },
            { "Content-Type": "text/html" },
            { Accept: "ok", accept: "bad" },
            { Accept: "x\r\nother" },
        ]) {
            expect(() => checkedInput(policy, { ...request, headers })).toThrow();
        }
    });
});

describe("HTTP credential transport", () => {
    it("opts into direct browser access only for an explicit Claude Messages grant", async () => {
        const claude = { ...policy, origin: "https://api.anthropic.com", auth: "x-api-key" };
        const optIn = "anthropic-dangerous-direct-browser-access";
        const send = vi.fn(async (_url: RequestInfo | URL, _init?: RequestInit) => new Response("ok"));
        await credentialFetch(claude, { ...request, headers: { "Anthropic-Version": "untrusted" } }, secret, signal, send);
        const headers = new Headers(send.mock.calls[0][1]?.headers);
        expect(headers.get(optIn)).toBe("true");
        expect(headers.get("anthropic-version")).toBe("2023-06-01");
        expect(headers.get("x-api-key")).toBe(secret);
        expect(headers.has("Authorization")).toBe(false);

        send.mockClear();
        for (const header of [optIn, optIn.toUpperCase()]) {
            await expect(credentialFetch(claude, { ...request, headers: { [header]: "true" } }, secret, signal, send)).rejects.toThrow();
        }
        expect(send).not.toHaveBeenCalled();
        for (const [patch, input] of [
            [{ origin: "https://api.anthropic.com.example.org" }, request],
            [{ origin: "https://api.anthropic.com:8443" }, request],
            [{ auth: "bearer" }, request],
            [{ routes: [{ method: "POST", path: "/v1", prefix: true }] }, request],
            [{ routes: [{ method: "GET", path: request.path }] }, { method: "GET", path: request.path }],
            [{ routes: [{ method: "POST", path: "/v1/other" }] }, { ...request, path: "/v1/other" }],
            [{}, { ...request, path: request.path + "?beta=true" }],
        ] as const) {
            await credentialFetch({ ...claude, ...patch }, input, secret, signal, send);
            const attached = new Headers(send.mock.calls.at(-1)?.[1]?.headers);
            expect(attached.has(optIn)).toBe(false);
            expect(attached.has("anthropic-version")).toBe(false);
        }
    });
    it("allows Claude browser headers only on the explicitly approved models path, including pagination", async () => {
        const route = { method: "GET", path: "/v1/models" };
        const bound = { ...policy, origin: "https://api.anthropic.com", auth: "x-api-key", routes: [route] };
        const send = vi.fn(async (_url: RequestInfo | URL, _init?: RequestInit) => new Response("ok"));
        for (const path of [route.path, route.path + "?after_id=claude-example&limit=100"]) {
            await credentialFetch(bound, { method: "GET", path }, secret, signal, send);
            const [url, init] = send.mock.calls.at(-1)!;
            expect(String(url)).toBe(bound.origin + path);
            expect(init?.method).toBe("GET");
            expect(init?.body).toBeUndefined();
            const headers = new Headers(init?.headers);
            expect(headers.get("anthropic-dangerous-direct-browser-access")).toBe("true");
            expect(headers.get("anthropic-version")).toBe("2023-06-01");
            expect(headers.get("x-api-key")).toBe(secret);
        }
        for (const patch of [
            { origin: "https://api.anthropic.com.example.org" },
            { auth: "bearer" },
            { routes: [{ ...route, path: "/v1", prefix: true }] },
            { routes: [{ ...route, prefix: true }] },
        ]) {
            await credentialFetch({ ...bound, ...patch }, route, secret, signal, send);
            expect(new Headers(send.mock.calls.at(-1)?.[1]?.headers).has("anthropic-dangerous-direct-browser-access")).toBe(false);
        }
    });
    it("uses bearer authorization for Gemini and Grok without Claude-specific headers", async () => {
        for (const [origin, path] of [
            ["https://generativelanguage.googleapis.com", "/v1beta/openai/chat/completions"],
            ["https://api.x.ai", "/v1/chat/completions"],
        ]) {
            const send = vi.fn(async (_url: RequestInfo | URL, _init?: RequestInit) => new Response("ok"));
            const grant = { ...policy, origin, routes: [{ method: "POST", path }] };
            await credentialFetch(grant, { ...request, path }, secret, signal, send);
            const headers = new Headers(send.mock.calls[0][1]?.headers);
            expect(headers.get("authorization")).toBe("Bearer " + secret);
            expect(headers.has("x-api-key")).toBe(false);
            expect(headers.has("anthropic-version")).toBe(false);
            expect(headers.has("anthropic-dangerous-direct-browser-access")).toBe(false);
        }
    });
    it("injects only the approved credential and strips private headers and cookies", async () => {
        for (const auth of ["bearer", "x-api-key", "none"] as const) {
            const send = vi.fn(
                async (_url: RequestInfo | URL, _init?: RequestInit) =>
                    new Response("ok", {
                        headers: { Authorization: secret, "set-cookie": secret, "x-private": secret, "retry-after": "2" },
                    }),
            );
            const response = await credentialFetch({ ...policy, auth }, request, auth === "none" ? "" : secret, signal, send);
            const [url, init] = send.mock.calls[0];
            expect(String(url)).toBe(policy.origin + request.path);
            expect(init).toMatchObject({
                mode: "cors",
                credentials: "omit",
                redirect: "error",
                cache: "no-store",
                referrerPolicy: "no-referrer",
            });
            const headers = new Headers(init!.headers);
            expect(headers.get("Authorization")).toBe(auth === "bearer" ? "Bearer " + secret : null);
            expect(headers.get("x-api-key")).toBe(auth === "x-api-key" ? secret : null);
            expect(response.headers["retry-after"]).toBe("2");
            expect(JSON.stringify(response)).not.toContain(secret);
        }
    });
    it("rejects reflected credentials including response headers and split chunks", async () => {
        const parts = new ReadableStream({
            start(controller) {
                for (const piece of [secret.slice(0, 7), secret.slice(7)]) controller.enqueue(new TextEncoder().encode(piece));
                controller.close();
            },
        });
        for (const response of [new Response(secret), new Response(parts), new Response("ok", { headers: { link: secret } })]) {
            await expect(credentialFetch(policy, request, secret, signal, async () => response)).rejects.toThrow(/reflected/i);
        }
    });
    it("checks the policy again before sending and refuses binary responses", async () => {
        const send = vi.fn(async () => new Response(new Uint8Array([0xff])));
        await expect(credentialFetch(policy, { ...request, path: "/invalid" }, secret, signal, send)).rejects.toThrow();
        await expect(credentialFetch(policy, request, "with spaces", signal, send)).rejects.toThrow();
        await expect(credentialFetch({ ...policy, auth: "none" }, request, secret, signal, send)).rejects.toThrow();
        expect(send).not.toHaveBeenCalled();
        await expect(credentialFetch(policy, request, secret, signal, send)).rejects.toThrow(/unreadable/);
    });
});

describe("Apple Intelligence", () => {
    it("uses the stamped AI service and never a credential or fetch", async () => {
        const never = vi.fn(async (): Promise<never> => { throw Error("unexpected"); });
        const device = vi.fn(async () => "{}");
        const door = makeCredentialDoor({ vault: never, show: never, send: never, device });
        const status = { action: "status" };
        const infer = { action: "infer", input: { model: "apple-on-device", messages: [] } };
        const signal = new AbortController().signal;
        const send = (request: object, who = delegated) => door(JSON.stringify({ action: "onDevice", request }), who, signal);
        await send(status, owner);
        await send(infer);
        expect(device.mock.calls).toEqual([[status, signal], [infer, signal]]);
        await expect(send(status)).rejects.toThrow();
        await expect(send(infer, owner)).rejects.toThrow();
        await expect(send(infer, { ...delegated, via: "malicious" })).rejects.toThrow();
        await expect(send({ ...infer, input: { ...infer.input, tools: [] } })).rejects.toThrow();
        await expect(send({ ...infer, input: { ...infer.input, model: "other" } })).rejects.toThrow();
        expect(device).toHaveBeenCalledTimes(2);
        expect(never).not.toHaveBeenCalled();
    });
});

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { desktopApple, desktopLocal, desktopSupervisor } from "./desktop-ai";
import { makeCredentialDoor } from "./http-frame";
import { HTTP_LIMIT, type HttpPolicy } from "./http-policy";

const site = "https://supervisor.pside.test";
const origin = "http://127.0.0.1:1234";
const postMessage = vi.fn<(message: object) => Promise<unknown>>();
const setURL = (url: string) => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(url);
const ai = { chain: "chain", user: "alice", app: "ai", via: "ai" };
const user = { ...ai, app: "pside" };
const signal = new AbortController().signal;
const input = { model: "apple-on-device", messages: [{ role: "user", content: "Hello" }] };
const body = JSON.stringify({ ...input, model: "example" });
const chat = { method: "POST", path: "/v1/chat/completions", body };
const models = { method: "GET", path: "/v1/models" };
const policy: HttpPolicy = {
    label: "Local model requests", origin, delegated: true, auth: "none",
    routes: [
        models, { method: "POST", path: chat.path }, { method: "GET", path: "/api/v1/models" },
        { method: "GET", path: "/api/ps" }, { method: "POST", path: "/api/show" },
    ],
};
const version = "b".repeat(32);
const slot = "ai-loopback";
const ready = { name: slot, state: "ready", version, policy, secret: "" };
const response = { status: 200, headers: { "content-type": "application/json" }, body: "{}" };

beforeEach(() => {
    setURL(site + "/host.html");
    vi.stubGlobal("parent", { location: new URL(site + "/host.html") });
    vi.stubGlobal("webkit", { messageHandlers: { psibaseAI: { postMessage } } });
});
afterEach(() => {
    postMessage.mockReset();
    vi.unstubAllGlobals();
    vi.useRealTimers();
    vi.restoreAllMocks();
    setURL("http://localhost/");
});

function harness() {
    const send = vi.fn(async () => response);
    const vault = vi.fn(async () => ({ ok: true, value: ready }));
    const door = makeCredentialDoor({ vault, send, show: vi.fn() });
    const call = (data: object, who = user) => door(JSON.stringify({ action: "request", name: slot, version, ...data }), who, signal);
    const device = (request: object, who = user) => call({ action: "onDevice", request }, who);
    return { send, vault, call, device };
}

describe("desktop AI through Supervisor", () => {
    it("keeps ordinary HTTPS connections on browser transports without the shell opt-in and reply handler", async () => {
        const { call, send } = harness();
        setURL("https://supervisor.example.org:9657/host.html");
        for (const flag of [undefined, false, 1, "true"]) {
            vi.stubGlobal("__psibaseHostedAI", flag);
            expect(desktopSupervisor()).toBe(false);
            await call(models, ai);
            expect(send.mock.lastCall).toHaveLength(4);
        }
        vi.stubGlobal("__psibaseHostedAI", true);
        for (const host of ["http://supervisor.example.org", "https://ai.example.org",
            "https://supervisor-alt.example.org", "https://supervisor", "https://supervisor.example.org."]) {
            setURL(host + "/host.html");
            expect(desktopSupervisor()).toBe(false);
        }
        setURL("https://supervisor.example.org:9657/host.html");
        vi.stubGlobal("webkit", { messageHandlers: { psibaseAI: {} } });
        expect(desktopSupervisor()).toBe(false);
        await call(models, ai);
        expect(send.mock.lastCall).toHaveLength(4);
        expect(postMessage).not.toHaveBeenCalled();
    });

    it.each(["https://supervisor.example.org", "https://supervisor.dev.localhost:9657"])(
        "supports opted-in %s without relaxing the frame, account, route or approval requirements", async (host) => {
            vi.stubGlobal("__psibaseHostedAI", true);
            vi.stubGlobal("parent", { location: new URL(host + "/host.html") });
            setURL(host + "/host.html?host=frame");
            const { call, device, send, vault } = harness();
            postMessage.mockResolvedValueOnce({ available: true });
            expect(JSON.parse(await device({ action: "status" }, ai))).toEqual({ available: true });
            await expect(device({ action: "status" }, user)).rejects.toThrow();
            await expect(call(models, user)).rejects.toThrow();
            expect(send).not.toHaveBeenCalled();
            await call(models, ai);
            expect(vault).toHaveBeenLastCalledWith(expect.objectContaining({ request: { action: "use", name: slot, version } }));
            expect(send).toHaveBeenCalledWith(policy, { ...models, headers: {} }, "", expect.anything(), "discovery");
            setURL(host + "/outside.html");
            postMessage.mockResolvedValueOnce(response);
            await expect(desktopLocal(policy, models, "", "discovery", signal)).resolves.toEqual(response);
            await expect(desktopApple({ action: "status" }, signal)).rejects.toThrow();
            vi.stubGlobal("parent", { location: new URL(site + "/host.html") });
            await expect(desktopLocal(policy, models, "", "discovery", signal)).rejects.toThrow();
            expect(postMessage).toHaveBeenCalledTimes(2);
        },
    );

    it("allows Apple status only through AI and inference only for a delegated caller", async () => {
        const { send, vault, device } = harness();
        const status = { action: "status" };
        const infer = { action: "infer", input };
        await expect(device(status)).rejects.toThrow();
        await expect(device(infer, ai)).rejects.toThrow();
        await expect(device(infer, { ...user, via: "other" })).rejects.toThrow();
        await expect(device({ ...infer, input: { ...input, tools: [] } })).rejects.toThrow();
        const answer = { reply: { model: input.model, choices: [] } };
        postMessage.mockResolvedValueOnce({ available: true }).mockResolvedValueOnce(answer);
        expect(JSON.parse(await device({ ...status, ignored: true }, ai))).toEqual({ available: true });
        expect(JSON.parse(await device(infer))).toEqual(answer);
        expect(postMessage.mock.calls).toEqual([[status], [infer]]);
        expect(send).not.toHaveBeenCalled();
        expect(vault).not.toHaveBeenCalled();
    });

    it("uses the broker's identity, scope, route and one consumed Vault grant per operation", async () => {
        const { call, vault, send } = harness();
        await call({ ...models, local: "inference" }, ai);
        await call({ ...chat, local: "discovery", origin: "https://unexpected.org" });
        expect(vault.mock.calls).toHaveLength(4);
        expect(vault).toHaveBeenNthCalledWith(4, expect.objectContaining({
            caller: "pside", app: "ai", account: "alice", request: { action: "use", name: slot, version },
        }));
        expect(send).toHaveBeenCalledWith(policy, { ...models, headers: {} }, "", expect.anything(), "discovery");
        expect(send).toHaveBeenCalledWith(policy, { ...chat, headers: { "content-type": "application/json" } }, "", expect.anything(), "inference");
        await call({ ...chat, via: "ai", local: "inference" }, { ...user, via: "other" });
        expect(send.mock.calls[2]).toHaveLength(4);
        setURL("https://supervisor.tix31.localhost:9657/host.html");
        await call(chat);
        expect(send.mock.calls[3]).toHaveLength(4);
    });

    it("refuses wrong scopes before charging and never forwards a key or expired grant", async () => {
        const { call, vault, send } = harness();
        await expect(call(chat, ai)).rejects.toThrow();
        await expect(call(models)).rejects.toThrow();
        await expect(call({ ...chat, path: "/v1/chat/completions?extra=1" })).rejects.toThrow();
        for (const patch of [{ auth: "bearer" as const }, { origin: "https://example.org" }, { delegated: false }]) {
            vault.mockResolvedValueOnce({ ok: true, value: { ...ready, policy: { ...policy, ...patch } } });
            await expect(call(chat)).rejects.toThrow();
        }
        expect(vault).toHaveBeenCalledTimes(6);
        for (const patch of [{ secret: "unexpected" }, { state: "exhausted" }, { version: "f".repeat(32) }]) {
            vault.mockResolvedValueOnce({ ok: true, value: ready }).mockResolvedValueOnce({ ok: true, value: { ...ready, ...patch } });
            await expect(call(chat)).rejects.toThrow();
        }
        expect(send).not.toHaveBeenCalled();
    });

    it("sends exact native messages from the network child, with no identities or GET body", async () => {
        setURL(site + "/outside.html");
        postMessage.mockResolvedValue({ ...response, headers: { ...response.headers, cookie: "private" } });
        const show = { method: "POST", path: "/api/show", body: '{"model":"example"}' };
        for (const request of [models, { ...models, path: "/api/v1/models" }, { ...models, path: "/api/ps" }, show, chat]) {
            const result = await desktopLocal(policy, request, "", request === chat ? "inference" : "discovery", signal);
            expect(postMessage.mock.lastCall).toStrictEqual([{ action: "local", origin, ...request }]);
            expect(result).toStrictEqual(response);
        }
        expect(postMessage).toHaveBeenCalledTimes(5);
    });

    it("rejects the wrong frame, port, local policy, request body and response", async () => {
        for (const url of [site + "/host.html", site + ":8443/outside.html", "https://supervisor.example.org/outside.html"]) {
            setURL(url);
            await expect(desktopLocal(policy, models, "", "discovery", signal)).rejects.toThrow();
        }
        setURL(site + "/outside.html");
        await expect(desktopApple({ action: "status" }, signal)).rejects.toThrow();
        await expect(desktopLocal(policy, chat, "secret", "inference", signal)).rejects.toThrow();
        await expect(desktopLocal({ ...policy, origin: "http://localhost:0" }, models, "", "discovery", signal)).rejects.toThrow();
        await expect(desktopLocal(policy, chat, "", "discovery", signal)).rejects.toThrow();
        await expect(desktopLocal(policy, { ...chat, body: "not JSON" }, "", "inference", signal)).rejects.toThrow();
        expect(postMessage).not.toHaveBeenCalled();
        for (const data of [{ error: "failed" }, { ...response, status: 302 }, { ...response, body: "X".repeat(HTTP_LIMIT + 1) }]) {
            postMessage.mockResolvedValueOnce(data);
            await expect(desktopLocal(policy, chat, "", "inference", signal)).rejects.toThrow();
        }
        expect(postMessage).toHaveBeenCalledTimes(3);
    });

    it("discards cancelled replies and never retries a timeout or a native failure", async () => {
        vi.useFakeTimers();
        const fallback = vi.spyOn(window, "postMessage");
        const status = { action: "status" } as const;
        postMessage.mockRejectedValueOnce(Error("sensitive diagnostics")).mockImplementation(() => new Promise(() => {}));
        await expect(desktopApple(status, signal)).rejects.toThrow("The desktop AI connection is unavailable.");
        const request = expect(desktopApple(status, signal)).rejects.toThrow();
        vi.advanceTimersByTime(6500);
        await request;
        setURL(site + "/outside.html");
        const ctrl = new AbortController();
        const waiting = desktopLocal(policy, chat, "", "inference", ctrl.signal);
        ctrl.abort();
        await expect(waiting).rejects.toThrow();
        await expect(desktopLocal(policy, chat, "", "inference", ctrl.signal)).rejects.toThrow();
        expect(postMessage).toHaveBeenCalledTimes(3);
        expect(fallback).not.toHaveBeenCalled();
    });
});

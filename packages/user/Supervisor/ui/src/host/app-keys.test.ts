// @vitest-environment node
// The user's key in an app, used by the vault for that app's plugin: what the host does with the host calls
// `app_decap` and `app_sign` (host.ts, app-keys.ts) and the way from a host in the worker to a frame's vault
// (remote.ts). The vault's own side is packages/user/Vault/ui/src/key-roots-ops.test.ts.
import { describe, expect, it } from "vitest";

import { type AppKeyRequest, type AppKeySaid, MAX_APP_ITEMS, appKeyAnswer, appKeyRequest } from "./app-keys";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps } from "./host";
import { type FromHost, type Port, type ToHost, memoryPorts, remoteHost, serveHost } from "./remote";

const turns = () => new Promise((r) => setTimeout(r, 5));
const EPH = "02" + "11".repeat(32);
const KEY = "03" + "22".repeat(32);
const DIGEST = "33".repeat(32);
const CONTEXT = Buffer.from("note/1").toString("hex");
const SECRET = "ab".repeat(32);
const SIGNATURE = "cd".repeat(64);

const made = (user: string, vault: (request: AppKeyRequest) => AppKeySaid, withDoor = true) => {
    const asked: AppKeyRequest[] = [];
    const answers: { id: number; method: string; json: string }[] = [];
    const host = new ClientHost({
        user,
        chain: "c0ffee",
        ...(withDoor ? { appKeys: async (request: AppKeyRequest) => (asked.push(request), vault(request)) } : {}),
        now: () => 0,
        setTimeout: () => undefined,
        clearTimeout: () => undefined,
        log: () => undefined,
    } as unknown as HostDeps);
    const inner = host as unknown as { hostCall(call: HostCall): void; answer(id: number, method: string, json: string): void };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    let last = 100;
    /** The plugin of `app` asks, in a chain no page started (a subscription's update): root 0. */
    const ask = async (app: string, method: string, args: object, notification = false) => {
        const id = ++last;
        inner.hostCall({ id, from: app, app, origin: app, root: 0, notification, confirm: false, method, json: JSON.stringify(args) } as unknown as HostCall);
        await turns();
        const answer = answers.find((a) => a.id === id);
        return answer && { method: answer.method, value: JSON.parse(answer.json) };
    };
    return { asked, ask };
};

const opens = (request: AppKeyRequest): AppKeySaid =>
    request.op === "ks/app-secret" ? { ok: true, value: { secret: SECRET } } : request.op === "ks/app-decap" ? { ok: true, value: { secrets: request.items.map(() => SECRET) } } : { ok: true, value: { signatures: request.items.map(() => SIGNATURE) } };

describe("the host calls `app_decap` and `app_sign`", () => {
    it("ask the vault for the app WHOSE PLUGIN ASKS, by the broker's word: an argument that names an app or an account is not read", async () => {
        const h = made("bob", opens);
        const said = await h.ask("notes", "app_decap", { expected: KEY, items: [{ eph: EPH, context: CONTEXT }], app: "chat", account: "alice" });
        expect(said).toEqual({ method: "ok", value: [SECRET] });
        expect(h.asked).toEqual([{ op: "ks/app-decap", app: "notes", expected: KEY, items: [{ eph: EPH, context: CONTEXT }] }]);
        // (No account crosses from the host: the frame that asks the vault says its own user. See below.)
        expect(Object.keys(h.asked[0]).sort()).toEqual(["app", "expected", "items", "op"]);
        const signed = await h.ask("chat", "app_sign", { expected: "", items: [{ digest: DIGEST, context: CONTEXT }] });
        expect(signed).toEqual({ method: "ok", value: [SIGNATURE] });
        expect(h.asked[1]).toEqual({ op: "ks/app-sign", app: "chat", items: [{ digest: DIGEST, context: CONTEXT }] });
    });

    it("`app_secret`: the account's own secret in the app WHOSE PLUGIN ASKS, for one context; one hex string back, and nothing else of the vault's answer", async () => {
        const h = made("bob", opens);
        expect(await h.ask("notes", "app_secret", { expected: KEY, context: CONTEXT, app: "chat", account: "alice" })).toEqual({ method: "ok", value: SECRET });
        expect(h.asked).toEqual([{ op: "ks/app-secret", app: "notes", expected: KEY, context: CONTEXT }]);
        expect(await h.ask("chat", "app_secret", { expected: "", context: Array.from(Buffer.from(CONTEXT, "hex")) })).toEqual({ method: "ok", value: SECRET });
        expect(h.asked[1]).toEqual({ op: "ks/app-secret", app: "chat", context: CONTEXT });
        for (const [args, why] of [
            [{ expected: "", context: "" }, /^host: app_secret: a context is 1 to 256 bytes/],
            [{ expected: "" }, /a context is 1 to 256 bytes/],
            [{ expected: "", context: "00".repeat(257) }, /a context is 1 to 256 bytes/],
            [{ expected: "0203", context: CONTEXT }, /the expected key is 33 bytes, or empty/],
        ] as const)
            expect((await h.ask("notes", "app_secret", args))?.value).toMatch(why);
        expect(h.asked.length).toBe(2);
        expect(await h.ask("notes", "app_secret", { expected: "", context: CONTEXT }, true)).toBeUndefined();
        expect((await made("", opens).ask("notes", "app_secret", { expected: "", context: CONTEXT }))?.value).toBe("not-signed-in: sign in first");
        const request = appKeyRequest("app_secret", "notes", { expected: "", context: CONTEXT }) as AppKeyRequest;
        expect(appKeyAnswer(request, { ok: true, value: { secret: SECRET, root: "x", secrets: [SECRET] } })).toBe(SECRET);
        for (const value of [{ secrets: [SECRET] }, { secret: SECRET.slice(2) }, { secret: 7 }, { secret: SIGNATURE }, undefined])
            expect(() => appKeyAnswer(request, { ok: true, value }), JSON.stringify(value)).toThrow(/^host: the vault's answer was not understood$/);
        expect(() => appKeyAnswer(request, { ok: false, code: "locked" })).toThrow(/^vault-locked: /);
        expect(() => appKeyAnswer(request, { ok: false, code: "not-here", detail: { partition: true } })).toThrow(/^vault-apart: /);
        expect(() => appKeyAnswer(request, { ok: false, code: "expected-public-key-mismatch" })).toThrow(/^other-passkey: /);
    });

    it("take bytes as a plugin's arguments carry them, hex (of either case: a plugin's JSON writes capitals) or numbers", async () => {
        const h = made("bob", opens);
        expect(await h.ask("notes", "app_decap", { expected: KEY.toUpperCase(), items: [{ eph: "02" + "AB".repeat(32), context: CONTEXT.toUpperCase() }] })).toEqual({ method: "ok", value: [SECRET] });
        expect(h.asked.pop()).toEqual({ op: "ks/app-decap", app: "notes", expected: KEY, items: [{ eph: "02" + "ab".repeat(32), context: CONTEXT }] });
        const numbers = (hex: string) => Array.from(Buffer.from(hex, "hex"));
        expect(await h.ask("notes", "app_decap", { expected: [], items: [{ eph: numbers(EPH), context: numbers(CONTEXT) }] })).toEqual({ method: "ok", value: [SECRET] });
        expect(h.asked[0]).toEqual({ op: "ks/app-decap", app: "notes", items: [{ eph: EPH, context: CONTEXT }] });
    });

    it("refuse, before the vault is asked, what is not a request: nobody signed in, no items, too many, a wrong size, no context", async () => {
        const nobody = made("", opens);
        expect(await nobody.ask("notes", "app_decap", { expected: "", items: [{ eph: EPH, context: CONTEXT }] })).toEqual({ method: "error", value: "not-signed-in: sign in first" });
        const h = made("bob", opens);
        const item = { eph: EPH, context: CONTEXT };
        for (const [args, why] of [
            [{ expected: "", items: [] }, /^host: app_decap: nothing to do/],
            [{ expected: "", items: Array(MAX_APP_ITEMS + 1).fill(item) }, /^host: app_decap: at most 256 items/],
            [{ expected: "", items: [{ eph: EPH.slice(2), context: CONTEXT }] }, /^host: app_decap: a box's one-time key is 33 bytes/],
            [{ expected: "", items: [{ eph: "02" + "zz".repeat(32), context: CONTEXT }] }, /one-time key is 33 bytes/],
            [{ expected: "", items: [{ eph: EPH, context: "" }] }, /a context is 1 to 256 bytes/],
            [{ expected: "", items: [{ eph: EPH }] }, /a context is 1 to 256 bytes/],
            [{ expected: "", items: [{ eph: EPH, context: "00".repeat(257) }] }, /a context is 1 to 256 bytes/],
            [{ expected: "0203", items: [item] }, /the expected key is 33 bytes, or empty/],
            [{ expected: "", items: [null] }, /one-time key/],
        ] as const)
            expect((await h.ask("notes", "app_decap", args))?.value, JSON.stringify(args).slice(0, 80)).toMatch(why);
        expect((await h.ask("notes", "app_sign", { expected: "", items: [{ digest: EPH, context: CONTEXT }] }))?.value).toMatch(/^host: app_sign: a digest is 32 bytes/);
        expect(h.asked).toEqual([]);
        // A notification has nobody to answer: nothing is asked of the vault for it.
        expect(await h.ask("notes", "app_decap", { expected: "", items: [item] }, true)).toBeUndefined();
        expect(h.asked).toEqual([]);
    });

    it("pass on ONLY secrets or signatures of the right size and count: any other answer of the vault's is a failure, and no other member is carried", async () => {
        const item = { eph: EPH, context: CONTEXT };
        const request = appKeyRequest("app_decap", "notes", { expected: "", items: [item, item] }) as AppKeyRequest;
        expect(appKeyAnswer(request, { ok: true, value: { secrets: [SECRET, SECRET], scalar: "ff".repeat(32), root: "x" } })).toEqual([SECRET, SECRET]);
        for (const value of [
            { secrets: [SECRET] },
            { secrets: [SECRET, SECRET, SECRET] },
            { secrets: [SECRET, SECRET.slice(2)] },
            { secrets: [SECRET, SECRET + "00"] },
            { secrets: [SECRET, 7] },
            { signatures: [SIGNATURE, SIGNATURE] },
            { secrets: "abcd" },
            undefined,
        ])
            expect(() => appKeyAnswer(request, { ok: true, value }), JSON.stringify(value)).toThrow(/^host: the vault's answer was not understood$/);
        // (A signature is not taken for a secret, nor a secret for a signature.)
        const sign = appKeyRequest("app_sign", "notes", { expected: "", items: [{ digest: DIGEST, context: CONTEXT }] }) as AppKeyRequest;
        expect(() => appKeyAnswer(sign, { ok: true, value: { signatures: [SECRET] } })).toThrow(/not understood/);
        expect(appKeyAnswer(sign, { ok: true, value: { signatures: [SIGNATURE] } })).toEqual([SIGNATURE]);
    });

    it("say each refusal of the vault's as a kind a plugin can branch on, in the host's words and never the vault's", async () => {
        const item = { eph: EPH, context: CONTEXT };
        const refusal = async (said: AppKeySaid) => (await made("bob", () => said).ask("notes", "app_decap", { expected: "", items: [item] }))?.value as string;
        expect(await refusal({ ok: false, code: "locked", message: "THE VAULT'S OWN TEXT" })).toBe("vault-locked: your vault is locked on this device: open it with your passkey");
        expect(await refusal({ ok: false, code: "not-here", message: "x", detail: { account: "bob", partition: true } })).toMatch(/^vault-apart: this browser keeps your vault apart from this page/);
        expect(await refusal({ ok: false, code: "not-here" })).toMatch(/^vault-locked: your vault is not on this device/);
        expect(await refusal({ ok: false, code: "expected-public-key-mismatch" })).toMatch(/^other-passkey: this device's passkey is not the one/);
        expect(await refusal({ ok: false, code: "invalid-input", detail: { reason: "invalid-key" } })).toMatch(/^host: an item's one-time key is not a point of the curve/);
        expect(await refusal({ ok: false, code: "invalid-input" })).toBe("host: the vault refused the request as malformed");
        expect(await refusal({ ok: false, code: "unavailable" })).toBe("host: the vault could not be asked");
        expect(await refusal({ ok: false })).toBe("host: the vault could not be asked");
    });

    it("are not this host's where it has no vault to ask: answered as any method it does not have", async () => {
        const h = made("bob", opens, false);
        const said = await h.ask("notes", "app_decap", { expected: "", items: [{ eph: EPH, context: CONTEXT }] });
        expect(said).toEqual({ method: "error", value: "no such method: app_decap" });
    });
});

describe("from a host in the worker to a frame's vault", () => {
    it("one frame of the user is asked, and IT says whose key: its own user's; a frame without a vault, and no frame at all, are answers too", async () => {
        let services!: { appKeys(request: AppKeyRequest): Promise<AppKeySaid> };
        const connect = serveHost(
            async (_hello, s) => {
                services = s;
                return { attach: () => undefined, detach: () => undefined, notBelow: () => undefined, end: async () => undefined } as unknown as ClientHost;
            },
            () => undefined,
        );
        const request = appKeyRequest("app_decap", "notes", { expected: "", items: [{ eph: EPH, context: CONTEXT }] }) as AppKeyRequest;
        const asked: { account: string; request: AppKeyRequest }[] = [];
        const ports = memoryPorts();
        connect(ports.host as Port<ToHost, FromHost>);
        const host = remoteHost(
            ports.frame,
            { t: "hello", user: "bob", token: "t", chain: "c0ffee", siblingTemplate: "https://{app}.net/", lock: "" },
            async () => ({ id: "tx" }),
            async () => "t",
            () => undefined,
            undefined,
            // (What a vault's frame may say beside its answer is not carried to the host: only the four members.)
            async (account, r) => (asked.push({ account, request: r }), { ok: true, value: { secrets: [SECRET] }, extra: "dropped" } as AppKeySaid),
        );
        host.attach({ app: "notes", send: () => undefined } as Channel);
        await turns();
        expect(await services.appKeys(request)).toEqual({ ok: true, value: { secrets: [SECRET] }, code: undefined });
        expect(asked).toEqual([{ account: "bob", request }]);
    });

    it("a frame that was given no vault answers that it could not be asked", async () => {
        let services!: { appKeys(request: AppKeyRequest): Promise<AppKeySaid> };
        const connect = serveHost(
            async (_hello, s) => {
                services = s;
                return { attach: () => undefined, detach: () => undefined, notBelow: () => undefined, end: async () => undefined } as unknown as ClientHost;
            },
            () => undefined,
        );
        const ports = memoryPorts();
        connect(ports.host as Port<ToHost, FromHost>);
        const plain = remoteHost(ports.frame, { t: "hello", user: "bob", token: "t", chain: "c0ffee", siblingTemplate: "", lock: "" }, async () => ({ id: "tx" }), async () => "t", () => undefined);
        plain.attach({ app: "notes", send: () => undefined } as Channel);
        await turns();
        const request = appKeyRequest("app_sign", "notes", { expected: "", items: [{ digest: DIGEST, context: CONTEXT }] }) as AppKeyRequest;
        expect(await services.appKeys(request)).toMatchObject({ ok: false, code: "unavailable" });
    });
});

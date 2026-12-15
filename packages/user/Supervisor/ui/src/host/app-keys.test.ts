// @vitest-environment node
// The user's key in an app, used by the vault for that app's plugin: what the host does with the host calls
// `app_decap` and `app_sign` (host.ts, app-keys.ts) and the way from a host in the worker to a frame's vault
// (remote.ts). The vault's own side is packages/user/Vault/ui/src/key-roots-ops.test.ts.
import { describe, expect, it } from "vitest";

import { type AppKeyRequest as VaultKeyRequest, type AppKeySaid, MAX_APP_ITEMS, type PluginKeyRequest as AppKeyRequest, appKeyAnswer, appKeyRequest, ownKeysOf } from "./app-keys";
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
/** The plugin's `AppKey` as its JSON carries it (rust/psibase_client_plugin/src/host.rs): the key under the account's key root. */
const ROOT = { kind: 0, label: "", child: 0 };
const PUB = "02" + "44".repeat(32);
const XPUB = "03" + "55".repeat(64);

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
    request.op === "ks/app-pub" ? { ok: true, value: { key: PUB } } : request.op === "ks/app-xpub" ? { ok: true, value: { key: XPUB } } : request.op === "ks/app-decap" ? { ok: true, value: { secrets: request.items.map(() => SECRET) } } : { ok: true, value: { signatures: request.items.map(() => SIGNATURE) } };

describe("the host calls `app_decap` and `app_sign`", () => {
    it("ask the vault for the app WHOSE PLUGIN ASKS, by the broker's word: an argument that names an app or an account is not read", async () => {
        const h = made("bob", opens);
        const said = await h.ask("notes", "app_decap", { key: ROOT, expected: KEY, items: [{ eph: EPH, context: CONTEXT }], app: "chat", account: "alice" });
        expect(said).toEqual({ method: "ok", value: [SECRET] });
        expect(h.asked).toEqual([{ op: "ks/app-decap", app: "notes", expected: KEY, items: [{ eph: EPH, context: CONTEXT }] }]);
        // (No account crosses from the host: the frame that asks the vault says its own user. See below.)
        expect(Object.keys(h.asked[0]).sort()).toEqual(["app", "expected", "items", "op"]);
        const signed = await h.ask("chat", "app_sign", { expected: "", items: [{ digest: DIGEST, context: CONTEXT }] });
        expect(signed).toEqual({ method: "ok", value: [SIGNATURE] });
        expect(h.asked[1]).toEqual({ op: "ks/app-sign", app: "chat", items: [{ digest: DIGEST, context: CONTEXT }] });
    });

    it("say WHICH KEY of the app the boxes were sealed to as the plugin said it, and nothing that is not one of the kinds reaches the vault", async () => {
        const h = made("bob", opens);
        const items = [{ eph: EPH, context: CONTEXT }];
        for (const [key, told] of [
            [ROOT, undefined],
            [{ kind: 1, label: "enc", child: 0 }, { kind: "plain", label: "enc" }],
            [{ kind: 2, label: "room", child: 7 }, { kind: "child", label: "room", child: "7" }],
            // (A 64-bit number that JSON cannot carry as a number comes as its decimal text.)
            [{ kind: 2, label: "room", child: "18446744073709551615" }, { kind: "child", label: "room", child: "18446744073709551615" }],
            [{ kind: 3, label: "", child: 0 }, { kind: "first-contact" }],
        ] as const) {
            expect(await h.ask("notes", "app_decap", { key, expected: "", items })).toEqual({ method: "ok", value: [SECRET] });
            expect(h.asked.pop()).toEqual({ op: "ks/app-decap", app: "notes", ...(told ? { key: told } : {}), items });
        }
        for (const key of [
            undefined,
            { kind: 1, label: "", child: 0 },
            { kind: 1, label: "Enc", child: 0 },
            { kind: 1, label: "a".repeat(33), child: 0 },
            { kind: 1, label: "enc", child: 1 },
            { kind: 2, label: "room", child: 0 },
            { kind: 2, label: "room", child: "18446744073709551616" },
            { kind: 2, label: "room", child: -1 },
            { kind: 0, label: "enc", child: 0 },
            { kind: 3, label: "", child: 5 },
            // An extended key opens nothing itself.
            { kind: 4, label: "room", child: 0 },
            { kind: "plain", label: "enc", child: 0 },
        ])
            expect((await h.ask("notes", "app_decap", { key, expected: "", items }))?.value, JSON.stringify(key)).toMatch(/^host: app_decap: a (key|label|child) is /);
        expect(h.asked).toEqual([]);
    });

    it("answer the app's PUBLIC keys, for the app whose plugin asks: one key of exactly its size, and nothing else of the vault's answer", async () => {
        const h = made("bob", opens);
        expect(await h.ask("notes", "app_pub", { label: "enc", app: "chat" })).toEqual({ method: "ok", value: PUB });
        expect(await h.ask("notes", "app_xpub", { label: "room" })).toEqual({ method: "ok", value: XPUB });
        expect(h.asked).toEqual([
            { op: "ks/app-pub", app: "notes", label: "enc" },
            { op: "ks/app-xpub", app: "notes", label: "room" },
        ]);
        for (const label of ["", "Enc", ".enc", "a b", "a".repeat(33), 7, undefined]) expect((await h.ask("notes", "app_pub", { label }))?.value).toMatch(/^host: app_pub: a label is 1 to 32/);
        expect(h.asked.length).toBe(2);
        // The vault's answer of another size, or with a private member beside it: a failure, or only the key.
        for (const value of [{ key: XPUB }, { key: PUB.slice(2) }, { key: 7 }, {}, { secrets: [SECRET] }])
            expect((await made("bob", () => ({ ok: true, value })).ask("notes", "app_pub", { label: "enc" }))?.value).toMatch(/^host: the vault's answer was not understood$/);
        expect(await made("bob", () => ({ ok: true, value: { key: PUB, scalar: "ff".repeat(32) } })).ask("notes", "app_pub", { label: "enc" })).toEqual({ method: "ok", value: PUB });
        expect((await made("bob", () => ({ ok: false, code: "locked", message: "x" }) as AppKeySaid).ask("notes", "app_xpub", { label: "room" }))?.value).toMatch(/^vault-locked: /);
    });

    it("take bytes as a plugin's arguments carry them, hex (of either case: a plugin's JSON writes capitals) or numbers", async () => {
        const h = made("bob", opens);
        expect(await h.ask("notes", "app_decap", { key: ROOT, expected: KEY.toUpperCase(), items: [{ eph: "02" + "AB".repeat(32), context: CONTEXT.toUpperCase() }] })).toEqual({ method: "ok", value: [SECRET] });
        expect(h.asked.pop()).toEqual({ op: "ks/app-decap", app: "notes", expected: KEY, items: [{ eph: "02" + "ab".repeat(32), context: CONTEXT }] });
        const numbers = (hex: string) => Array.from(Buffer.from(hex, "hex"));
        expect(await h.ask("notes", "app_decap", { key: ROOT, expected: [], items: [{ eph: numbers(EPH), context: numbers(CONTEXT) }] })).toEqual({ method: "ok", value: [SECRET] });
        expect(h.asked[0]).toEqual({ op: "ks/app-decap", app: "notes", items: [{ eph: EPH, context: CONTEXT }] });
    });

    it("refuse, before the vault is asked, what is not a request: nobody signed in, no items, too many, a wrong size, no context", async () => {
        const nobody = made("", opens);
        expect(await nobody.ask("notes", "app_decap", { key: ROOT, expected: "", items: [{ eph: EPH, context: CONTEXT }] })).toEqual({ method: "error", value: "not-signed-in: sign in first" });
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
            expect((await h.ask("notes", "app_decap", { key: ROOT, ...args }))?.value, JSON.stringify(args).slice(0, 80)).toMatch(why);
        expect((await h.ask("notes", "app_sign", { expected: "", items: [{ digest: EPH, context: CONTEXT }] }))?.value).toMatch(/^host: app_sign: a digest is 32 bytes/);
        expect(h.asked).toEqual([]);
        // A notification has nobody to answer: nothing is asked of the vault for it.
        expect(await h.ask("notes", "app_decap", { key: ROOT, expected: "", items: [item] }, true)).toBeUndefined();
        expect(h.asked).toEqual([]);
    });

    it("pass on ONLY secrets or signatures of the right size and count: any other answer of the vault's is a failure, and no other member is carried", async () => {
        const item = { eph: EPH, context: CONTEXT };
        const request = appKeyRequest("app_decap", "notes", { key: ROOT, expected: "", items: [item, item] }) as AppKeyRequest;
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
        const refusal = async (said: AppKeySaid) => (await made("bob", () => said).ask("notes", "app_decap", { key: ROOT, expected: "", items: [item] }))?.value as string;
        expect(await refusal({ ok: false, code: "locked", message: "THE VAULT'S OWN TEXT" })).toBe("vault-locked: your vault is locked on this device: open it with your passkey");
        expect(await refusal({ ok: false, code: "not-here", message: "x", detail: { account: "bob", partition: true } })).toMatch(/^vault-apart: this browser keeps your vault apart from this page/);
        expect(await refusal({ ok: false, code: "not-here" })).toMatch(/^vault-locked: your vault is not on this device/);
        // (The dock's grant from before it carried what the keys are made from: the one thing that mends it is said.)
        expect(await refusal({ ok: false, code: "no-secret", message: "x", detail: { account: "bob", partition: true } })).toBe("vault-apart: your keys are not set up on this page yet: sign out and sign in again to finish setting them up");
        expect(await refusal({ ok: false, code: "expected-public-key-mismatch" })).toMatch(/^other-passkey: this device's passkey is not the one/);
        expect(await refusal({ ok: false, code: "invalid-input", detail: { reason: "invalid-key" } })).toMatch(/^host: an item's one-time key is not a point of the curve/);
        expect(await refusal({ ok: false, code: "invalid-input" })).toBe("host: the vault refused the request as malformed");
        expect(await refusal({ ok: false, code: "unavailable" })).toBe("host: the vault could not be asked");
        expect(await refusal({ ok: false })).toBe("host: the vault could not be asked");
    });

    it("are not this host's where it has no vault to ask: answered as any method it does not have", async () => {
        const h = made("bob", opens, false);
        const said = await h.ask("notes", "app_decap", { key: ROOT, expected: "", items: [{ eph: EPH, context: CONTEXT }] });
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
        const request = appKeyRequest("app_decap", "notes", { key: ROOT, expected: "", items: [{ eph: EPH, context: CONTEXT }] }) as AppKeyRequest;
        const asked: { account: string; request: VaultKeyRequest }[] = [];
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

describe("the user's own public keys, for the check of a publication (`ownKeysOf`)", () => {
    const FIRST = "03" + "66".repeat(64);
    /** The account's two older key roots, as the vault says them. */
    const ROOTS = { enc: "02" + "77".repeat(64), sig: "03" + "88".repeat(64) };
    const says = (change: Partial<Record<VaultKeyRequest["op"], AppKeySaid>> = {}) => {
        const asked: VaultKeyRequest[] = [];
        const ask = async (request: VaultKeyRequest): Promise<AppKeySaid> =>
            (asked.push(request),
            change[request.op] ??
                (request.op === "ks/account-keys"
                    ? { ok: true, value: { firstContact: FIRST } }
                    : request.op === "ks/app-pub"
                      ? { ok: true, value: { key: PUB } }
                      : request.op === "ks/roots"
                        ? { ok: true, value: ROOTS }
                        : { ok: true, value: { key: XPUB } }));
        return { asked, ask };
    };
    it("asks the vault three keys, for the app named and the ONE label a published key is made under, and the account's two older roots beside them; and answers what it said", async () => {
        const v = says();
        expect(await ownKeysOf(v.ask, "notes")).toEqual({ firstContact: FIRST, plain: PUB, extended: XPUB, roots: ROOTS });
        expect(v.asked).toEqual([{ op: "ks/account-keys" }, { op: "ks/app-pub", app: "notes", label: "enc" }, { op: "ks/app-xpub", app: "notes", label: "enc" }, { op: "ks/roots" }]);
    });
    it("THE ROOTS ARE NOT ONE OF THE THREE: a vault that says no roots (it makes none, it refuses, the door fails for them) still says the keys; and what is no pair of two different roots is absent", async () => {
        const keys = { firstContact: FIRST, plain: PUB, extended: XPUB };
        expect(await ownKeysOf(says({ "ks/roots": { ok: false, code: "no-portable" } }).ask, "notes")).toEqual(keys);
        expect(await ownKeysOf(says({ "ks/roots": { ok: false, code: "locked" } }).ask, "notes")).toEqual(keys);
        const failing = says();
        expect(await ownKeysOf((request) => (request.op === "ks/roots" ? Promise.reject(new Error("gone")) : failing.ask(request)), "notes")).toEqual(keys);
        for (const value of [undefined, {}, { enc: ROOTS.enc }, { enc: ROOTS.enc, sig: ROOTS.enc }, { enc: "02" + "AB".repeat(64), sig: ROOTS.sig }, { enc: "04" + "77".repeat(64), sig: ROOTS.sig }, { enc: ROOTS.enc.slice(2), sig: ROOTS.sig }, { enc: 7, sig: ROOTS.sig }])
            expect(await ownKeysOf(says({ "ks/roots": { ok: true, value } as AppKeySaid }).ask, "notes"), JSON.stringify(value)).toEqual(keys);
        // (Nothing else of the vault's answer is carried.)
        expect(await ownKeysOf(says({ "ks/roots": { ok: true, value: { ...ROOTS, secret: SECRET } } }).ask, "notes")).toEqual({ ...keys, roots: ROOTS });
    });
    it("a vault that could not say ANY of them said NO KEY, and its own code for why: locked, not here, not reached, a door that fails", async () => {
        for (const op of ["ks/account-keys", "ks/app-pub", "ks/app-xpub"] as const)
            for (const code of ["locked", "not-here", "unavailable", "expected-public-key-mismatch"]) expect(await ownKeysOf(says({ [op]: { ok: false, code } }).ask, "notes")).toEqual({ unsaid: code });
        // (The vault's CODE and nothing else of its refusal; what is no code is "not reached".)
        expect(await ownKeysOf(says({ "ks/app-pub": { ok: false, code: "Locked: open <it>", message: "secret" } as AppKeySaid }).ask, "notes")).toEqual({ unsaid: "unavailable" });
        expect(await ownKeysOf(() => Promise.reject(new Error("gone")), "notes")).toEqual({ unsaid: "unavailable" });
    });
    it("what is not a key of exactly its size is absent, and nothing else of the vault's answer is carried", async () => {
        expect(await ownKeysOf(says({ "ks/app-pub": { ok: true, value: { key: XPUB } } }).ask, "notes")).toEqual({ firstContact: FIRST, extended: XPUB, roots: ROOTS });
        expect(await ownKeysOf(says({ "ks/app-xpub": { ok: true, value: { key: PUB } } }).ask, "notes")).toEqual({ firstContact: FIRST, plain: PUB, roots: ROOTS });
        expect(await ownKeysOf(says({ "ks/account-keys": { ok: true, value: { firstContact: "zz".repeat(65), secret: SECRET } } }).ask, "notes")).toEqual({ plain: PUB, extended: XPUB, roots: ROOTS });
        expect(await ownKeysOf(says({ "ks/account-keys": { ok: true, value: { firstContact: ("03" + "ab".repeat(64)).toUpperCase() } }, "ks/app-pub": { ok: true }, "ks/app-xpub": { ok: true, value: { key: 7 } } }).ask, "notes")).toEqual({ roots: ROOTS });
    });
    it("the host's check asks through THE FRAME THAT HAS THE PAGE, for the user the host is for and nobody else", async () => {
        const through: (Channel | undefined)[] = [];
        const v = says();
        const host = new ClientHost({ user: "bob", chain: "c0ffee", appKeys: async (request: VaultKeyRequest, channel?: Channel) => (through.push(channel), v.ask(request)), now: () => 0, setTimeout: () => undefined, clearTimeout: () => undefined, log: () => undefined } as unknown as HostDeps);
        const page = { app: "notes", send: () => undefined } as Channel;
        const stores = (host as unknown as { stores(channel: Channel): { ownKeys(user: string, app: string): Promise<unknown> } }).stores(page);
        expect(await stores.ownKeys("bob", "notes")).toEqual({ firstContact: FIRST, plain: PUB, extended: XPUB, roots: ROOTS });
        expect(through).toEqual([page, page, page, page]);
        // ANOTHER ACCOUNT than the host's: nothing is said (no key, no roots) and the vault is not asked.
        expect(await stores.ownKeys("alice", "notes")).toBeUndefined();
        expect(v.asked.length).toBe(4);
        // A host with no vault to ask says nothing.
        const bare = new ClientHost({ user: "bob", chain: "c0ffee", now: () => 0, setTimeout: () => undefined, clearTimeout: () => undefined, log: () => undefined } as unknown as HostDeps);
        expect(await (bare as unknown as { stores(channel: Channel): { ownKeys(user: string, app: string): Promise<unknown> } }).stores(page).ownKeys("bob", "notes")).toBeUndefined();
    });
    it("from the worker, with a page named: the vault of THE FRAME THAT HAS THAT PAGE is asked, and if that frame has none of it, nobody", async () => {
        let services!: { appKeys(request: VaultKeyRequest, channel?: Channel): Promise<AppKeySaid> };
        const pages: Channel[] = [];
        const connect = serveHost(
            async (_hello, s) => {
                services = s;
                return { attach: (channel: Channel) => void pages.push(channel), detach: () => undefined, notBelow: () => undefined, end: async () => undefined } as unknown as ClientHost;
            },
            () => undefined,
        );
        const asked: string[] = [];
        const frame = async (name: string, app: string) => {
            const ports = memoryPorts();
            connect(ports.host as Port<ToHost, FromHost>);
            const host = remoteHost(ports.frame, { t: "hello", user: "bob", token: "t", chain: "c0ffee", siblingTemplate: "https://{app}.net/", lock: "" }, async () => ({ id: "tx" }), async () => "t", () => undefined, undefined, async (account, r) => (asked.push(`${name} ${account} ${r.op}`), { ok: true, value: { firstContact: FIRST } }));
            host.attach({ app, send: () => undefined } as Channel);
            await turns();
        };
        await frame("first", "notes");
        await frame("second", "chat");
        expect(pages.map((p) => p.app)).toEqual(["notes", "chat"]);
        expect(await services.appKeys({ op: "ks/account-keys" }, pages[1])).toMatchObject({ ok: true, value: { firstContact: FIRST } });
        expect(await services.appKeys({ op: "ks/account-keys" }, pages[0])).toMatchObject({ ok: true });
        expect(asked).toEqual(["second bob ks/account-keys", "first bob ks/account-keys"]);
        // A page no frame has (it went): not another frame's vault in its place.
        expect(await services.appKeys({ op: "ks/account-keys" }, { app: "notes", send: () => undefined } as Channel)).toEqual({ ok: false, code: "unavailable" });
        expect(asked.length).toBe(2);
    });
});

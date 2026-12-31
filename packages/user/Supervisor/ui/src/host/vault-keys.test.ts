// @vitest-environment node
// AN APP'S OWN SUB-SEED KEYS IN THE VAULT, for that app's client plugin (gofractally/psibase#2334, #2335): what the
// host does with the host calls `vault_status`, `vault_xpub`, `vault_sign`, `vault_names` and `vault_ticket`
// (host.ts, vault-keys.ts). The vault's own side is packages/user/Vault/ui/src/own-keys.test.ts.
import { describe, expect, it } from "vitest";

import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import type { HostCall } from "./broker";
import { type Channel, ClientHost, type HostDeps } from "./host";
import { MAX_VAULT_ITEMS, MAX_VAULT_PATH } from "./vault-keys";
import { channelOf } from "../test/named";

const turns = () => new Promise((r) => setTimeout(r, 5));
const H = 0x80000000;
const PATH = [(H | 84) >>> 0, (H | 1) >>> 0, H >>> 0, 0, 5];
const KEY = { seed: "bitcoin", path: PATH, tweak: "" };
/** (Hex in small letters, as a call is answered. The broker writes an argument's hex in capitals.) */
const DIGEST = "3c".repeat(32);
const TWEAK = "4d".repeat(32);
const SIGNATURE = "cd".repeat(64);
const XPUB = "0488b21e" + "5e".repeat(74);
const SUITE = "bip39-bip32-k1-v1";
const bytes = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (b) => parseInt(b, 16));

/** A stand-in for the vault's frame: it answers `ks/own` as the vault does, its bytes as bytes. */
const opens = (request: AppKeyRequest): AppKeySaid => {
    if (request.op !== "ks/own") return { ok: false, code: "invalid-input" };
    const inner = request.request;
    switch (inner.op) {
        case "status":
            return { ok: true, value: { state: "unlocked" } };
        case "extended-public":
            return { ok: true, value: { key: bytes(XPUB) } };
        case "sign":
            return { ok: true, value: { signatures: inner.items.map(() => bytes(SIGNATURE)) } };
        case "list-imported":
            return { ok: true, value: { names: ["imported/1"] } };
        default:
            return { ok: true, value: { ticket: "t1" } };
    }
};

const made = (user: string, vault: (request: AppKeyRequest) => AppKeySaid = opens, withDoor = true) => {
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
    const inner = host as unknown as {
        open: Map<number, { channel: Channel; id: number }>;
        channels: Set<Channel>;
        hostCall(call: HostCall): void;
        answer(id: number, method: string, json: string): void;
    };
    inner.answer = (id, method, json) => void answers.push({ id, method, json });
    /** A page of `app`, attached, whose own call `root` is open. */
    const page = (app: string, root: number) => {
        const channel: Channel = channelOf({ app, send: () => undefined });
        inner.channels.add(channel);
        inner.open.set(root, { channel, id: 1 });
        return channel;
    };
    let last = 100;
    /** `from` asks, in the chain that `origin`'s page began with its call `root` (0: no page's). */
    const ask = async (who: { from: string; app: string; origin: string; root: number; own: boolean }, method: string, args: object = {}) => {
        const id = ++last;
        inner.hostCall({ id, notification: false, method, json: JSON.stringify(args), ...who } as unknown as HostCall);
        await turns();
        const answer = answers.find((a) => a.id === id);
        return answer && { method: answer.method, value: JSON.parse(answer.json) };
    };
    return { asked, ask, page };
};
/** The wallet app's own plugin, in a call its own page began. */
const OWN = { from: "btc", app: "btc", origin: "btc", root: 7, own: true };
const wallet = (user = "bob", vault = opens) => {
    const h = made(user, vault);
    h.page("btc", 7);
    return h;
};

describe("the host calls `vault_xpub` and `vault_sign`", () => {
    // FAULT CAUGHT: the app or the account is read from the plugin's arguments (a plugin names another app's
    // keys), or the key is asked under another suite or seed than the plugin said.
    it("ask the vault for the app WHOSE PLUGIN ASKS, by the broker's word: an argument that names an app or an account is not read", async () => {
        const h = wallet();
        expect(await h.ask(OWN, "vault_xpub", { key: { seed: "bitcoin", path: PATH.slice(0, 3), tweak: "" }, app: "tokens", account: "alice" })).toEqual({ method: "ok", value: XPUB });
        expect(h.asked).toEqual([{ op: "ks/own", app: "btc", request: { op: "extended-public", key: { seed: "bitcoin", suite: SUITE, path: PATH.slice(0, 3) } } }]);
        const signed = await h.ask(OWN, "vault_sign", {
            items: [
                { kind: 0, key: KEY, digest: DIGEST },
                { kind: 1, key: { ...KEY, tweak: TWEAK }, digest: DIGEST },
            ],
            app: "tokens",
        });
        expect(signed).toEqual({ method: "ok", value: [SIGNATURE, SIGNATURE] });
        expect(h.asked[1]).toEqual({
            op: "ks/own",
            app: "btc",
            request: {
                op: "sign",
                items: [
                    { kind: "ecdsa", key: { seed: "bitcoin", suite: SUITE, path: PATH }, digest: bytes(DIGEST) },
                    { kind: "schnorr", key: { seed: "bitcoin", suite: SUITE, path: PATH, tweak: bytes(TWEAK) }, message: bytes(DIGEST) },
                ],
            },
        });
        // (No account crosses from the host: the frame that asks the vault says its own user.)
        expect(Object.keys(h.asked[1]).sort()).toEqual(["app", "op", "request"]);
    });

    // FAULT CAUGHT: what is signed or a tweak leaves this host as text (its hex as it came, or made small), or the
    // vault's bytes are handed to the plugin as they are (a typed array written as JSON is a list of indices).
    it("MAKE BYTES OF THE CALL'S ARGUMENTS AT ONCE, whichever way they are written (hex in capitals, in small letters, a list of numbers), and hex in small letters of the vault's bytes only where the call is answered", async () => {
        const forms = [DIGEST.toUpperCase(), DIGEST, Array.from(bytes(DIGEST))];
        for (const digest of forms) {
            const h = wallet();
            const tweak = typeof digest === "string" ? (digest === DIGEST ? TWEAK : TWEAK.toUpperCase()) : Array.from(bytes(TWEAK));
            expect(await h.ask(OWN, "vault_sign", { items: [{ kind: 1, key: { ...KEY, tweak }, digest }] })).toEqual({ method: "ok", value: [SIGNATURE] });
            const [item] = (h.asked[0] as { request: { items: { key: { tweak: unknown }; message: unknown }[] } }).request.items;
            expect([item.message instanceof Uint8Array, item.key.tweak instanceof Uint8Array]).toEqual([true, true]);
            expect(item).toEqual({ kind: "schnorr", key: { seed: "bitcoin", suite: SUITE, path: PATH, tweak: bytes(TWEAK) }, message: bytes(DIGEST) });
        }
        expect(await wallet().ask(OWN, "vault_xpub", { key: { ...KEY, path: PATH.slice(0, 3) } })).toEqual({ method: "ok", value: XPUB });
        // (A signature that is a window onto a larger buffer is answered as its own 64 bytes.)
        const larger = Uint8Array.of(0xee, 0xee, ...bytes(SIGNATURE), 0xee);
        const cut = wallet("bob", () => ({ ok: true, value: { signatures: [larger.subarray(2, 66)] } }));
        expect(await cut.ask(OWN, "vault_sign", { items: [{ kind: 0, key: KEY, digest: DIGEST }] })).toEqual({ method: "ok", value: [SIGNATURE] });
    });

    // FAULT CAUGHT: a hostile app has a signature made under ANOTHER app's keys: its page calls the wallet app's
    // plugin (the chain's origin is the hostile app), or a plugin signs of its own accord when a message arrives
    // (no page at the root), or a page that is not a plugin asks the host itself.
    it("are answered only to the app's OWN PLUGIN inside a call the app's OWN PAGE began: nothing else reaches the vault", async () => {
        const h = wallet();
        h.page("evil", 9);
        const item = { items: [{ kind: 0, key: KEY, digest: DIGEST }] };
        for (const who of [
            // evil's page called the wallet app's plugin, which asks for its own keys.
            { from: "btc", app: "btc", origin: "evil", root: 9, own: false },
            // The same, with the root said to be the wallet's own page's call: the page at that call is not evil's.
            { from: "btc", app: "btc", origin: "evil", root: 7, own: false },
            // No page began it: an event, a timer, a subscription's update.
            { from: "btc", app: "btc", origin: "btc", root: 0, own: false },
            // The wallet's own page began it, and its plugin asks while it serves another module's request, not that page's
            // (the broker's `own`).
            { from: "btc", app: "btc", origin: "btc", root: 7, own: false },
            // A call that is no longer open.
            { from: "btc", app: "btc", origin: "btc", root: 8, own: true },
            // The app's page itself, not its plugin.
            { from: "btc/view", app: "btc", origin: "btc", root: 7, own: true },
        ])
            for (const [method, args] of [
                ["vault_sign", item],
                ["vault_xpub", { key: KEY }],
                ["vault_status", {}],
                ["vault_names", {}],
                ["vault_ticket", { kind: 1, seed: "bitcoin" }],
            ] as const) {
                const said = await h.ask(who, method, args);
                expect(said?.method, `${method} from ${JSON.stringify(who)}`).toBe("error");
                expect(said?.value).toMatch(/^host: vault_[a-z]+: an app's keys are used only by its own plugin, for what its own page asked/);
            }
        // evil's own plugin, in evil's own page's call, gets EVIL's keys: the app is the broker's word.
        expect((await h.ask({ from: "evil", app: "evil", origin: "evil", root: 9, own: true }, "vault_sign", item))?.method).toBe("ok");
        expect(h.asked).toEqual([{ op: "ks/own", app: "evil", request: { op: "sign", items: [{ kind: "ecdsa", key: { seed: "bitcoin", suite: SUITE, path: PATH }, digest: bytes(DIGEST) }] } }]);
    });

    // FAULT CAUGHT: what is not a request is passed to the vault to be found out there (or signed): a digest that
    // is not 32 bytes, a path longer than the vault takes, a tweak on an ECDSA key, more items than one call takes.
    it("refuse what is not a request before the vault is asked", async () => {
        const h = wallet();
        const sign = (items: unknown) => h.ask(OWN, "vault_sign", { items });
        const refused = async (said: Promise<{ method: string; value: unknown } | undefined>, why: RegExp) => {
            const got = await said;
            expect(got?.method).toBe("error");
            expect(got?.value).toMatch(why);
        };
        await refused(sign([]), /nothing to do/);
        await refused(sign(Array.from({ length: MAX_VAULT_ITEMS + 1 }, () => ({ kind: 0, key: KEY, digest: DIGEST }))), /at most 256/);
        await refused(sign([{ kind: 0, key: KEY, digest: "33".repeat(31) }]), /32 bytes/);
        await refused(sign([{ kind: 0, key: KEY, digest: "zz".repeat(32) }]), /32 bytes/);
        await refused(sign([{ kind: 2, key: KEY, digest: DIGEST }]), /ECDSA \(0\) or Schnorr \(1\)/);
        await refused(sign([{ kind: 0, key: { ...KEY, tweak: TWEAK }, digest: DIGEST }]), /tweak/);
        await refused(sign([{ kind: 1, key: { ...KEY, tweak: "44".repeat(31) }, digest: DIGEST }]), /tweak/);
        await refused(sign([{ kind: 0, key: { ...KEY, path: Array.from({ length: MAX_VAULT_PATH + 1 }, () => 1) }, digest: DIGEST }]), /path/);
        await refused(sign([{ kind: 0, key: { ...KEY, path: [-1] }, digest: DIGEST }]), /path/);
        await refused(sign([{ kind: 0, key: { ...KEY, path: [2 ** 32] }, digest: DIGEST }]), /path/);
        await refused(sign([{ kind: 0, key: { ...KEY, seed: "" }, digest: DIGEST }]), /name/);
        await refused(sign([{ kind: 0, key: { ...KEY, seed: "x".repeat(33) }, digest: DIGEST }]), /name/);
        await refused(h.ask(OWN, "vault_xpub", { key: { ...KEY, tweak: TWEAK } }), /tweak/);
        await refused(h.ask(OWN, "vault_ticket", { kind: 3, seed: "bitcoin" }), /shown \(1\) or brought in \(2\)/);
        expect(h.asked).toEqual([]);
    });

    // FAULT CAUGHT: something of the vault's answer other than the signatures (or the key) reaches a plugin, or an
    // answer of another size is passed on as a signature.
    it("answer exactly a signature an item (64 bytes) or the extended key (78 bytes), and nothing else of what the vault said", async () => {
        const extra = wallet("bob", (request) => ({ ...opens(request), value: { ...(opens(request).value as object), secret: "ff".repeat(32) } }));
        expect(await extra.ask(OWN, "vault_sign", { items: [{ kind: 0, key: KEY, digest: DIGEST }] })).toEqual({ method: "ok", value: [SIGNATURE] });
        // (Bytes of another size or count; and TEXT, the hex of the very bytes: it is not converted.)
        for (const bad of [{ signatures: [] }, { signatures: [bytes(SIGNATURE).subarray(1)] }, { signatures: [bytes(SIGNATURE), bytes(SIGNATURE)] }, { key: bytes(XPUB).subarray(1) }, { signatures: [SIGNATURE] }, { key: XPUB }, { signatures: [bytes(SIGNATURE).buffer] }, {}]) {
            const h = wallet("bob", () => ({ ok: true, value: bad }));
            for (const [method, args] of [
                ["vault_sign", { items: [{ kind: 0, key: KEY, digest: DIGEST }] }],
                ["vault_xpub", { key: KEY }],
            ] as const)
                expect((await h.ask(OWN, method, args))?.value).toMatch(/^host: the vault's answer was not understood/);
        }
    });

    // FAULT CAUGHT: a locked vault is said as a host fault a page cannot act on (or as an empty answer): the wallet
    // never shows "Unlock your vault".
    it("say a locked vault, and one this browser keeps apart, each by its kind; nobody signed in is refused before the vault", async () => {
        const sign = { items: [{ kind: 0, key: KEY, digest: DIGEST }] };
        expect((await wallet("bob", () => ({ ok: false, code: "locked", message: "x" })).ask(OWN, "vault_sign", sign))?.value).toMatch(/^vault-locked: /);
        expect((await wallet("bob", () => ({ ok: false, code: "not-here", detail: { partition: true } })).ask(OWN, "vault_xpub", { key: KEY }))?.value).toMatch(/^vault-apart: /);
        expect((await wallet("bob", () => ({ ok: false, code: "no-secret", detail: { partition: true } })).ask(OWN, "vault_xpub", { key: KEY }))?.value).toBe("vault-apart: your keys are not set up on this page yet: sign out and sign in again to finish setting them up");
        expect((await wallet("bob", () => ({ ok: false, code: "invalid-input", message: "the vault's own words" })).ask(OWN, "vault_sign", sign))?.value).toBe("host: the vault refused the request");
        const nobody = wallet("");
        expect((await nobody.ask(OWN, "vault_sign", sign))?.value).toMatch(/^not-signed-in: /);
        expect(nobody.asked).toEqual([]);
        // A host without a vault (a terminal) has no such service.
        const none = made("bob", opens, false);
        none.page("btc", 7);
        expect((await none.ask(OWN, "vault_sign", sign))?.value).toBe("no such method: vault_sign");
    });
});

describe("the host calls `vault_status`, `vault_names` and `vault_ticket`", () => {
    // FAULT CAUGHT: a vault that is locked or absent is said as usable (the wallet shows a balance screen that
    // cannot sign), or the state of a vault that could not be asked is said as "none" (the wallet offers to make
    // one over an existing vault's account).
    it("say the vault's state as a number: none 0, locked 1, unlocked 2, could not be asked 3", async () => {
        const state = async (said: AppKeySaid) => (await wallet("bob", () => said).ask(OWN, "vault_status"))?.value;
        expect(await state({ ok: true, value: { state: "none" } })).toBe(0);
        expect(await state({ ok: true, value: { state: "locked" } })).toBe(1);
        expect(await state({ ok: true, value: { state: "unlocked" } })).toBe(2);
        expect(await state({ ok: false, code: "locked", detail: { partition: true } })).toBe(1);
        expect(await state({ ok: false, code: "unavailable" })).toBe(3);
        expect(await state({ ok: true, value: { state: "open sesame" } })).toBe(3);
    });

    // FAULT CAUGHT: the ticket is asked for another seed or the other kind than the plugin said (the vault's page
    // then shows the phrase of a wallet the person did not choose, or takes one in where one was to be shown).
    it("answer the names of the phrases brought in for the app, and a ticket for the vault's own page to show or take in a phrase", async () => {
        const h = wallet();
        expect(await h.ask(OWN, "vault_names")).toEqual({ method: "ok", value: ["imported/1"] });
        expect(await h.ask(OWN, "vault_ticket", { kind: 1, seed: "bitcoin" })).toEqual({ method: "ok", value: "t1" });
        expect(await h.ask(OWN, "vault_ticket", { kind: 2, seed: "imported/2" })).toEqual({ method: "ok", value: "t1" });
        expect(h.asked).toEqual([
            { op: "ks/own", app: "btc", request: { op: "list-imported" } },
            { op: "ks/own", app: "btc", request: { op: "export-ticket", seed: "bitcoin" } },
            { op: "ks/own", app: "btc", request: { op: "import-ticket", seed: "imported/2" } },
        ]);
    });
});

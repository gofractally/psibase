// EACH APP'S KEYS FROM ITS OWN EXTENSION, IN THE VAULT (keystore.ts `ks/account-keys`, `ks/app-pub`, `ks/app-xpub`,
// `ks/app-decap` with a key, `ks/child-public`; packages/user/KeyRoots/APP-KEYS-DESIGN.md): what
// each answers, to whom, where, and that no answer holds the master, an extension or a private key.
//
// The store is the real one over a stand-in for the browser's database (each `browser()` is another device); the
// keys are made by the real functions from a passkey's secret, as passkey/ops.ts makes them.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes, randomBytes, utf8ToBytes } from "@noble/hashes/utils";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { childPrivate, extendedPrivate, extensionOf, firstContactPrivate, masterFrom, plainPrivate, publicKeyOf } from "./app-keys";
import { fakeIndexedDBOver } from "./browser.testkit";
import { accountNumber } from "./derive";
import { type AppScope, appNumber, boxOpen, encodeXpub, publicOf, sealTo } from "./key-roots";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { openVault } from "./vault.testkit";
import { overWire } from "./wire.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const hex = bytesToHex;
const label = (text: string) => hex(utf8ToBytes(text));
const NOTE = label("note/1");

/** A device: its own database. `use()` puts it in front. */
const browser = () => {
    const rows = new Map<string, unknown>();
    // (The stand-in the vault's tests share: browser.testkit.ts.)
    const idb = fakeIndexedDBOver(rows);
    return { rows, use: () => void ((globalThis as { indexedDB?: unknown }).indexedDB = idb) };
};

const passkey = (secret: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(secret));
    const n = accountNumber(account);
    return { root, key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};

let session: typeof import("./session");
let store: typeof import("./store");
let answer: typeof import("./answer").answer;
/** The modules anew, as the vault's own page (`own`) or as a frame under another site's page in a browser that keeps storage apart. */
const load = async (own: boolean) => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(hex(CHAIN))));
    const w: Record<string, unknown> = {};
    w.top = own ? w : {};
    vi.stubGlobal("window", w);
    session = await import("./session");
    store = await import("./store");
    answer = (await import("./answer")).answer;
};
beforeEach(() => load(true));

/** The account's vault is made in the browser in use, which keeps none of it yet, with a passkey that was found to be the account's. */
const open = (k: ReturnType<typeof passkey>, account: string, legacy = false) => openVault(session, store, account, k.key, k.credentialId, { derived: legacy ? undefined : k.p, foundOwn: true });
/** (The message carries bytes and the child's number; what is written and compared here is their hex and its decimal: wire.testkit.ts.) */
const ks = <T>(request: Record<string, unknown>, as = "host", account = "host") => overWire<T>((sent) => answer(as, account, sent as never))(request);
const scope = (account: string, app: string): AppScope => ({ chainId: CHAIN, account: accountNumber(account), app: appNumber(app) });
const whose = (account: string) => ({ chainId: CHAIN, account: accountNumber(account) });
const pub = async (account: string, app: string, name = "enc") => (await ks<{ key: string }>({ op: "ks/app-pub", account, app, label: name })).key;
const xpub = async (account: string, app: string, name = "in") => (await ks<{ key: string }>({ op: "ks/app-xpub", account, app, label: name })).key;
const firstContact = async (account: string) => (await ks<{ firstContact: string }>({ op: "ks/account-keys", account })).firstContact;
const child = async (extended: string, selector: bigint) => (await ks<{ key: string }>({ op: "ks/child-public", xpub: extended, child: selector.toString() }, "host")).key;
/** What somebody else does with a PUBLIC key of `to` in `app`: a note sealed to it. Nothing of `to`'s vault is used. */
const sealTo33 = async (key: string, to: string, app: string, text: string, context = "note/1") => {
    const sealed = await sealTo(hexToBytes(key), scope(to, app), utf8ToBytes(context), utf8ToBytes(text), randomBytes(32));
    return { eph: hex(sealed.slice(0, 33)), box: sealed.slice(33) };
};
type Key = { kind: "plain"; label: string } | { kind: "child"; label: string; child: string } | { kind: "first-contact" };
const ENC: Key = { kind: "plain", label: "enc" };
const read = async (account: string, app: string, key: Key, sealed: { eph: string; box: Uint8Array }, more: Record<string, unknown> = {}) => {
    const said = await ks<{ secrets: string[] }>({ op: "ks/app-decap", account, app, key, items: [{ eph: sealed.eph, context: NOTE }], ...more });
    return new TextDecoder().decode(await boxOpen(hexToBytes(said.secrets[0]), utf8ToBytes("note/1"), sealed.box));
};

describe("what the vault says of an account's and an app's keys", () => {
    it("is the same on two devices that never saw the account, with the same passkey, and is the public half of what app-keys.ts makes from P", async () => {
        const [a, b] = [browser(), browser()];
        const k = passkey(0x2a, "bob");
        a.use();
        await open(k, "bob");
        const onA = [await firstContact("bob"), await pub("bob", "chat"), await xpub("bob", "chat")];
        b.use();
        await open(k, "bob");
        expect([await firstContact("bob"), await pub("bob", "chat"), await xpub("bob", "chat")]).toEqual(onA);
        const m = masterFrom(k.p, whose("bob"), 0);
        const e = extensionOf(m, whose("bob"), appNumber("chat"));
        expect(onA[0]).toBe(hex(encodeXpub(publicOf(firstContactPrivate(m, whose("bob"))))));
        expect(onA[1]).toBe(hex(publicKeyOf(plainPrivate(e, whose("bob"), appNumber("chat"), "enc"))));
        expect(onA[2]).toBe(hex(encodeXpub(publicOf(extendedPrivate(e, whose("bob"), appNumber("chat"), "in")))));
        expect([onA[0].length, onA[1].length, onA[2].length]).toEqual([130, 66, 130]);
    });

    it("another account, another passkey, another app and another label have other keys", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        await open(passkey(0x2a, "alice"), "alice");
        const bob = [await firstContact("bob"), await pub("bob", "chat"), await xpub("bob", "chat")];
        expect([await firstContact("alice"), await pub("alice", "chat"), await xpub("alice", "chat")].filter((key) => bob.includes(key))).toEqual([]);
        expect([await pub("bob", "mail"), await pub("bob", "chat", "enc2"), await xpub("bob", "mail"), await xpub("bob", "chat", "enc")].filter((key) => bob.includes(key))).toEqual([]);
        browser().use();
        await open(passkey(0x2b, "bob"), "bob");
        expect([await firstContact("bob"), await pub("bob", "chat"), await xpub("bob", "chat")].filter((key) => bob.includes(key))).toEqual([]);
    });

    it("a locked vault says so; a vault from before whose passkey was not used since says the passkey is needed", async () => {
        browser().use();
        const k = passkey(0x2a, "bob");
        await open(k, "bob");
        await store.lock(`${hex(CHAIN)}:bob`);
        for (const request of [{ op: "ks/account-keys", account: "bob" }, { op: "ks/app-pub", account: "bob", app: "chat", label: "enc" }, { op: "ks/app-xpub", account: "bob", app: "chat", label: "in" }])
            await expect(ks(request), request.op).rejects.toMatchObject({ code: "locked" });
        browser().use();
        await open(k, "bob", true);
        for (const request of [{ op: "ks/account-keys", account: "bob" }, { op: "ks/app-pub", account: "bob", app: "chat", label: "enc" }])
            await expect(ks(request), request.op).rejects.toMatchObject({ code: "locked", detail: { passkey: true } });
    });

    it("ONLY Supervisor's host may ask: an app's own request for any of them is refused", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        for (const request of [{ op: "ks/account-keys", account: "bob" }, { op: "ks/app-pub", account: "bob", app: "chat", label: "enc" }, { op: "ks/app-xpub", account: "bob", app: "chat", label: "in" }, { op: "ks/app-decap", account: "bob", app: "chat", key: ENC, items: [] }])
            await expect(ks(request, "chat", "bob"), request.op).rejects.toMatchObject({ code: "invalid-input" });
    });

    it("a label that is not one, an app that is not named and a key of no kind are refused before the vault is opened", async () => {
        browser().use();
        for (const bad of ["", "Enc", ".a", "a b", "a".repeat(33), 7, undefined]) {
            await expect(ks({ op: "ks/app-pub", account: "bob", app: "chat", label: bad })).rejects.toMatchObject({ code: "invalid-input" });
            await expect(ks({ op: "ks/app-xpub", account: "bob", app: "chat", label: bad })).rejects.toMatchObject({ code: "invalid-input" });
        }
        await expect(ks({ op: "ks/app-pub", account: "bob", app: "Not An App", label: "enc" })).rejects.toMatchObject({ code: "invalid-input" });
        // AN APP IS AN ACCOUNT'S NAME AND NOTHING ELSE, in every operation that takes one: so no key is ever derived for
        // a label that is not an app (the platform's own, `psibase/...`, the coordinator's among them).
        const box = { eph: hex(publicKeyOf(sha256(utf8ToBytes("e")))), context: NOTE };
        for (const app of ["psibase/coordinator", "psibase/", "psibase/key-ask/v1", "", "chat/x", "-chat", "chat-", "a--b", "Chat", "chat+1", "abcdefghijklmnopqrstuvwxy", 7, undefined]) {
            for (const request of [
                { op: "ks/app-pub", account: "bob", app, label: "enc" },
                { op: "ks/app-xpub", account: "bob", app, label: "in" },
                { op: "ks/app-decap", account: "bob", app, key: { kind: "plain", label: "enc" }, items: [box] },
                { op: "ks/app-decap", account: "bob", app, key: { kind: "first-contact" }, items: [box] },
                { op: "ks/app-decap", account: "bob", app, items: [box] },
                { op: "ks/app-sign", account: "bob", app, items: [{ digest: hex(sha256(utf8ToBytes("d"))), context: NOTE }] },
                { op: "ks/seal", account: "bob", app, name: "settings", data: "00" },
                { op: "ks/open", account: "bob", app, name: "settings", sealed: "00" },
                { op: "ks/app-public", account: "bob", app, roots: null },
            ])
                await expect(ks(request), `${request.op} ${String(app)}`).rejects.toMatchObject({ code: "invalid-input" });
        }
        const item = { eph: hex(publicKeyOf(sha256(utf8ToBytes("e")))), context: NOTE };
        for (const key of [{}, { kind: "root" }, { kind: "plain" }, { kind: "child", label: "in" }, null])
            await expect(ks({ op: "ks/app-decap", account: "bob", app: "chat", key, items: [item] }), JSON.stringify(key)).rejects.toMatchObject({ code: "invalid-input" });
        // (A child's number above 2^64 - 1, and one that is no text, are no text of a child: the door that makes the
        // message refuses them, wire.testkit.ts, and the vault is not asked.)
        for (const child of ["18446744073709551616", 5])
            await expect(ks({ op: "ks/app-decap", account: "bob", app: "chat", key: { kind: "child", label: "in", child }, items: [item] }), String(child)).rejects.toMatchObject({ name: "TextRefusal", code: "invalid-input" });
    });
});

describe("the ask (ks/key-ask, ks/key-answer, ks/key-answer-open): one account learns the key another's vault makes for an app", () => {
    const NONCE = "5a".repeat(16);
    it("alice asks, bob's vault answers with ITS OWN key in the app, and alice's vault opens it; each kind; nothing else opens", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        await open(passkey(0x2b, "alice"), "alice");
        const bobs = await firstContact("bob");
        const asked = (await ks<{ ask: string }>({ op: "ks/key-ask", account: "alice", to: "bob", firstContact: bobs, app: "chat", nonce: NONCE })).ask;
        expect(asked).toMatch(/^(5a){16}0[23][0-9a-f]{64}$/);
        const plain = (await ks<{ answer: string }>({ op: "ks/key-answer", account: "bob", app: "chat", kind: 1, ask: asked })).answer;
        expect(plain.length).toBe(2 * 66);
        expect(await ks({ op: "ks/key-answer-open", account: "alice", from: "bob", firstContact: bobs, app: "chat", answer: plain })).toEqual({ opened: true, kind: 1, key: await pub("bob", "chat", "enc") });
        const extended = (await ks<{ answer: string }>({ op: "ks/key-answer", account: "bob", app: "chat", kind: 2, ask: asked })).answer;
        expect(await ks({ op: "ks/key-answer-open", account: "alice", from: "bob", firstContact: bobs, app: "chat", answer: extended })).toEqual({ opened: true, kind: 2, key: await xpub("bob", "chat", "enc") });
        // Another app; the answer of somebody who is not bob (alice's own vault); bob's row as another account's.
        expect(await ks({ op: "ks/key-answer-open", account: "alice", from: "bob", firstContact: bobs, app: "mail", answer: plain })).toEqual({ opened: false });
        const forged = (await ks<{ answer: string }>({ op: "ks/key-answer", account: "alice", app: "chat", kind: 1, ask: asked })).answer;
        expect(await ks({ op: "ks/key-answer-open", account: "alice", from: "bob", firstContact: bobs, app: "chat", answer: forged })).toEqual({ opened: false });
        expect(await ks({ op: "ks/key-answer-open", account: "alice", from: "bob", firstContact: await firstContact("alice"), app: "chat", answer: plain })).toEqual({ opened: false });
        // NO ANSWER HOLDS A PRIVATE KEY, AN EXTENSION OR THE MASTER of either account.
        expect(asked.length).toBe(2 * 49);
        const said = [asked, plain, extended, forged].join(" ");
        for (const [name, secret] of [["bob", 0x2a], ["alice", 0x2b]] as const) {
            const p = passkey(secret, name).p;
            const m = masterFrom(p, whose(name), 0);
            const first = firstContactPrivate(m, whose(name));
            for (const app of ["chat", "key-roots"]) {
                const e = extensionOf(m, whose(name), appNumber(app));
                for (const hidden of [p, m, e, first.key, plainPrivate(e, whose(name), appNumber(app), "enc"), extendedPrivate(e, whose(name), appNumber(app), "enc").key]) expect(said).not.toContain(hex(hidden));
            }
        }
    });

    it("only Supervisor's host asks; and what is not an ask, an answer, an account, an app or a kind is refused before the vault is opened", async () => {
        browser().use();
        const first = `02${"11".repeat(32)}${"22".repeat(32)}`;
        const asked = `${NONCE}02${"11".repeat(32)}`;
        const good = [
            { op: "ks/key-ask", account: "bob", to: "alice", firstContact: first, app: "chat", nonce: NONCE },
            { op: "ks/key-answer", account: "bob", app: "chat", kind: 1, ask: asked },
            { op: "ks/key-answer-open", account: "bob", from: "alice", firstContact: first, app: "chat", answer: "00".repeat(66) },
        ];
        for (const request of good) {
            // (An app's own request: refused. Supervisor's: as far as the vault, which is locked here.)
            await expect(ks(request, "chat", "bob"), request.op).rejects.toMatchObject({ code: "invalid-input" });
            await expect(ks(request), request.op).rejects.toMatchObject({ code: "locked" });
        }
        for (const bad of [
            { ...good[0], to: "psibase/coordinator" },
            { ...good[0], to: undefined },
            { ...good[0], app: "psibase/key-ask" },
            { ...good[1], kind: 0 },
            { ...good[1], kind: 3 },
            { ...good[1], kind: "1" },
            { ...good[1], app: undefined },
            { ...good[2], from: "Not A Name" },
        ])
            await expect(ks(bad), JSON.stringify(bad)).rejects.toMatchObject({ code: "invalid-input" });
        // (An ask, an answer, a first-contact key and an ask's random bytes of another size are no text of the member's
        // size: the door that makes the message refuses them, wire.testkit.ts, and the vault is not asked.)
        for (const bad of [
            { ...good[0], nonce: "5a".repeat(15) },
            { ...good[0], firstContact: first.slice(2) },
            { ...good[1], ask: asked.slice(2) },
            { ...good[2], answer: "00".repeat(65) },
            { ...good[2], answer: "00".repeat(99) },
        ])
            await expect(ks(bad), JSON.stringify(bad)).rejects.toMatchObject({ name: "TextRefusal", code: "invalid-input" });
    });
});

describe("ks/app-decap with a key: what was sealed to one of the account's keys in an app", () => {
    it("THE APP'S OWN KEY: sealed to what `ks/app-pub` said, opened by the same app's request and no other's, under that label and no other", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const note = await sealTo33(await pub("bob", "chat"), "bob", "chat", "to bob in chat");
        expect(await read("bob", "chat", ENC, note)).toBe("to bob in chat");
        await expect(read("bob", "mail", ENC, note)).rejects.toThrow();
        await expect(read("bob", "chat", { kind: "plain", label: "enc2" }, note)).rejects.toThrow();
        await expect(read("bob", "chat", { kind: "first-contact" }, note)).rejects.toThrow();
        // (And not by the form before this one: the `enc` root's child is another key.)
        const old = await ks<{ secrets: string[] }>({ op: "ks/app-decap", account: "bob", app: "chat", items: [{ eph: note.eph, context: NOTE }] });
        await expect(boxOpen(hexToBytes(old.secrets[0]), utf8ToBytes("note/1"), note.box)).rejects.toThrow();
    });

    it("A CHILD of the app's extended key: anybody derives the child's public key from what `ks/app-xpub` said; the vault opens with that child and no other", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const extended = await xpub("bob", "chat");
        const note = await sealTo33(await child(extended, 7n), "bob", "chat", "to bob's seventh");
        expect(await read("bob", "chat", { kind: "child", label: "in", child: "7" }, note)).toBe("to bob's seventh");
        await expect(read("bob", "chat", { kind: "child", label: "in", child: "8" }, note)).rejects.toThrow();
        await expect(read("bob", "chat", { kind: "child", label: "in2", child: "7" }, note)).rejects.toThrow();
        await expect(read("bob", "mail", { kind: "child", label: "in", child: "7" }, note)).rejects.toThrow();
    });

    it("FIRST CONTACT: a sender who has only the account's published first-contact key seals to bob IN AN APP BOB NEVER OPENED; bob's vault opens it for that app's plugin and for no other app's", async () => {
        const [bobs, alices] = [browser(), browser()];
        bobs.use();
        await open(passkey(0x2a, "bob"), "bob");
        const published = await firstContact("bob");
        // On alice's device, which has nothing of bob's but the 65 published bytes.
        alices.use();
        await open(passkey(0x11, "alice"), "alice");
        const note = await sealTo33(await child(published, appNumber("chat")), "bob", "chat", "hello bob, first");
        bobs.use();
        expect(await read("bob", "chat", { kind: "first-contact" }, note)).toBe("hello bob, first");
        // THE STAMP DECIDES: mail's plugin asking for ITS first-contact key gets another child, and its secret opens nothing.
        await expect(read("bob", "mail", { kind: "first-contact" }, note)).rejects.toThrow();
        await expect(read("bob", "chat", ENC, note)).rejects.toThrow();
        // A second device of bob's, with the same passkey, opens it too.
        const second = browser();
        second.use();
        await open(passkey(0x2a, "bob"), "bob");
        expect(await read("bob", "chat", { kind: "first-contact" }, note)).toBe("hello bob, first");
    });

    it("`expected`: a device whose passkey makes another key than the one the caller read from the chain says so, and answers no secret", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const key = await pub("bob", "chat");
        const note = await sealTo33(key, "bob", "chat", "x");
        expect(await read("bob", "chat", ENC, note, { expected: key })).toBe("x");
        browser().use();
        await open(passkey(0x2b, "bob"), "bob");
        await expect(read("bob", "chat", ENC, note, { expected: key })).rejects.toMatchObject({ code: "expected-public-key-mismatch" });
        await expect(read("bob", "chat", { kind: "first-contact" }, note, { expected: key })).rejects.toMatchObject({ code: "expected-public-key-mismatch" });
    });
});

describe("what never leaves", () => {
    it("NO ANSWER holds the master, an extension, the first-contact private key or any private key of an app", async () => {
        browser().use();
        const k = passkey(0x2a, "bob");
        await open(k, "bob");
        const m = masterFrom(k.p, whose("bob"), 0);
        const chat = appNumber("chat");
        const e = extensionOf(m, whose("bob"), chat);
        const first = firstContactPrivate(m, whose("bob"));
        const extended = extendedPrivate(e, whose("bob"), chat, "in");
        const secrets = [k.p, m, e, first.key, plainPrivate(e, whose("bob"), chat, "enc"), extended.key, childPrivate(extended, 7n), childPrivate(first, chat)].map(hex);
        const note = await sealTo33(await pub("bob", "chat"), "bob", "chat", "x");
        const said = JSON.stringify([
            await ks({ op: "ks/account-keys", account: "bob" }),
            await ks({ op: "ks/app-pub", account: "bob", app: "chat", label: "enc" }),
            await ks({ op: "ks/app-xpub", account: "bob", app: "chat", label: "in" }),
            await ks({ op: "ks/app-decap", account: "bob", app: "chat", key: ENC, items: [{ eph: note.eph, context: NOTE }] }),
            await ks({ op: "ks/app-decap", account: "bob", app: "chat", key: { kind: "child", label: "in", child: "7" }, items: [{ eph: note.eph, context: NOTE }] }),
            await ks({ op: "ks/app-decap", account: "bob", app: "chat", key: { kind: "first-contact" }, items: [{ eph: note.eph, context: NOTE }] }),
        ]);
        for (const secret of secrets) expect(said).not.toContain(secret);
    });

    it("under another site's page in a browser that keeps this origin's storage apart, none of them is answered (no grant carries any of it); a child's PUBLIC key is, anywhere", async () => {
        browser().use();
        await open(passkey(0x2a, "bob"), "bob");
        const extended = await xpub("bob", "chat");
        await load(false);
        for (const request of [{ op: "ks/account-keys", account: "bob" }, { op: "ks/app-pub", account: "bob", app: "chat", label: "enc" }, { op: "ks/app-xpub", account: "bob", app: "chat", label: "in" }, { op: "ks/app-decap", account: "bob", app: "chat", key: ENC, items: [{ eph: hex(publicKeyOf(sha256(utf8ToBytes("e")))), context: NOTE }] }])
            await expect(ks(request), request.op).rejects.toMatchObject({ code: "not-here", detail: { partition: true } });
        expect((await child(extended, 7n)).length).toBe(66);
    });
});

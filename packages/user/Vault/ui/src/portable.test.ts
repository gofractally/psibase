// V COMES FROM THE PASSKEY (decided 2026-12-10; README, "V comes from the passkey"). What a vault's secret is in a
// browser that never saw the account, what becomes of a vault from before, and what the settings key is made from.
//
// The store is the real one over a stand-in for the browser's database (each `browser()` is another device); the
// keys are made by the real functions from a passkey's secret (its PRF output), as passkey/ops.ts makes them.
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { boundedBytes, fixedBytes, optional, record, u8 } from "../../../../../external/psio/js/src/types";
import { fakeIndexedDBOver } from "./browser.testkit";
import { portableWrapKey, serviceSecret, settingsKey, stateKey } from "./derive";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { accountNumber } from "./derive";
import { MAX_SEAL, SEAL_TAG, VaultEnvelope } from "./sealed-data";
import { openVault } from "./vault.testkit";
import { overWire } from "./wire.testkit";

const CHAIN = new Uint8Array(32).fill(7);

/** A device: its own database. `use()` puts it in front (what `indexedDB` is from then on). */
const browser = () => {
    const rows = new Map<string, unknown>();
    // (The stand-in the vault's tests share: browser.testkit.ts.)
    const idb = fakeIndexedDBOver(rows);
    return { rows, use: () => void ((globalThis as { indexedDB?: unknown }).indexedDB = idb) };
};

/** What a passkey unlocks for an account: the wrap key and P, as passkey/ops.ts `openVaultWith` makes them. */
const passkey = (secret: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(secret));
    const n = accountNumber(account);
    return { root, key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};

let session: typeof import("./session");
let store: typeof import("./store");
beforeEach(async () => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    session = await import("./session");
    store = await import("./store");
});

const idOf = (account: string) => `${bytesToHex(CHAIN)}:${account}`;
const vOf = async (account: string) => bytesToHex((await store.recall(idOf(account)))!);
const settingsOf = async (account: string, app: string) => {
    const v = (await store.recall(idOf(account)))!;
    const key = await session.settingsKeyOf(account, app, v);
    return key && bytesToHex(key);
};
/** The vault is made or opened by `k`, which was found to be the account's unless the row says it was not (`foundOwn: false`). */
const open = (k: ReturnType<typeof passkey>, account: string, more: { forNewAccount?: boolean; startAgain?: boolean; legacy?: boolean; foundOwn?: boolean } = {}) =>
    openVault(session, store, account, k.key, k.credentialId, { forNewAccount: more.forNewAccount, startAgain: more.startAgain, derived: more.legacy ? undefined : k.p, foundOwn: more.foundOwn ?? true });

describe("the vault secret from the passkey", () => {
    it("has this value (passkey secret = 2a x64, chain = 07 x32, account alice): 32 bytes, worked out apart from this code", () => {
        const k = passkey(0x2a, "alice");
        expect(bytesToHex(k.p)).toBe("8a87cb11c0ce42a6723a6ccf6ec76a04c3e23409bfc545b57dd155aa5620c268");
    });
    it("is another secret for another account, network and passkey; and is not the root or the wrap key", () => {
        const k = passkey(0x2a, "alice");
        const all = [k.p, k.root, k.key, passkey(0x2a, "bob").p, passkey(0x2b, "alice").p, vaultSecretOf(new Uint8Array(32).fill(8), k.root, accountNumber("alice"))].map(bytesToHex);
        expect(new Set(all).size).toBe(all.length);
    });
});

describe("a vault made by the passkey", () => {
    it("two devices that never saw the account, the same passkey: the same V, the same app secrets, the same settings key", async () => {
        const [a, b] = [browser(), browser()];
        const k = passkey(0x2a, "alice");
        a.use();
        expect(await open(k, "alice")).toBe("created");
        const onA = { v: await vOf("alice"), settings: await settingsOf("alice", "home") };
        b.use();
        expect(await store.load(idOf("alice"))).toBeUndefined();
        expect(await open(k, "alice")).toBe("created");
        expect(await vOf("alice")).toBe(onA.v);
        expect(await settingsOf("alice", "home")).toBe(onA.settings);
        expect(onA.v).toBe(bytesToHex(k.p));
        expect((await store.load(idOf("alice")))?.rooted).toBe(true);
        // (The settings key is the one the derivation always named, K(V_S, 6, service), with V = P.)
        const scope = { chainId: CHAIN, account: "alice" };
        expect(onA.settings).toBe(bytesToHex(settingsKey(serviceSecret(k.p, scope, "home"), scope, "home")));
        expect(onA.settings).toBe("c7d07173c72428d10f4780f832302ac7b96c9d748a01fb92b5eb27a37077b3f4");
    });
    it("another app and another account have other settings keys", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await open(passkey(0x2a, "bob"), "bob");
        const keys = [await settingsOf("alice", "home"), await settingsOf("alice", "forum"), await settingsOf("bob", "home")];
        expect(new Set(keys).size).toBe(3);
    });
    it("opens again with the passkey and keeps its V", async () => {
        browser().use();
        const k = passkey(0x2a, "alice");
        await open(k, "alice");
        const v = await vOf("alice");
        await store.lock(idOf("alice"));
        expect(await store.recall(idOf("alice"))).toBeUndefined();
        expect(await open(k, "alice")).toBe("unlocked");
        expect(await vOf("alice")).toBe(v);
    });
    it("a sign-up that was given up: the name asked for again with a new passkey starts the vault again, from that passkey", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice", { forNewAccount: true });
        const next = passkey(0x2b, "alice");
        expect(await open(next, "alice", { forNewAccount: true })).toBe("created");
        expect(await vOf("alice")).toBe(bytesToHex(next.p));
    });
});

describe("a vault from before (its V made at random in a browser)", () => {
    const before = async (k: ReturnType<typeof passkey>) => {
        expect(await open(k, "alice", { legacy: true })).toBe("created");
        const v = await vOf("alice");
        expect(v).not.toBe(bytesToHex(k.p));
        return v;
    };
    it("still opens to the V it had, and everything that hung off V is as it was", async () => {
        browser().use();
        const k = passkey(0x2a, "alice");
        const v = await before(k);
        await store.lock(idOf("alice"));
        expect(await open(k, "alice")).toBe("unlocked");
        expect(await vOf("alice")).toBe(v);
        const record = await store.load(idOf("alice"));
        expect(record?.rooted).toBeUndefined();
        expect(record?.wrappers.length).toBe(1);
    });
    it("makes no settings key until the passkey is used; then the one every device with the passkey makes", async () => {
        const [old, fresh] = [browser(), browser()];
        const k = passkey(0x2a, "alice");
        old.use();
        await before(k);
        // (Unlocked from before, the passkey not used since: nothing is made from a V that is not P.)
        expect(await settingsOf("alice", "home")).toBeUndefined();
        await open(k, "alice");
        const here = await settingsOf("alice", "home");
        expect(here).toBeDefined();
        fresh.use();
        await open(k, "alice");
        expect(await settingsOf("alice", "home")).toBe(here);
    });
    it("keeps P sealed under a key of its V, and nothing of P in the clear", async () => {
        const b = browser();
        b.use();
        const k = passkey(0x2a, "alice");
        const v = await before(k);
        await open(k, "alice");
        const record = (await store.load(idOf("alice")))!;
        const kept = bytesToHex(record.portable!.data);
        expect(kept).not.toContain(bytesToHex(k.p));
        const scope = { chainId: CHAIN, account: "alice" };
        const vBytes = (await store.recall(idOf("alice")))!;
        expect(bytesToHex((await store.portableOf(idOf("alice"), vBytes, portableWrapKey(vBytes, scope)))!)).toBe(bytesToHex(k.p));
        // Another key does not open it, and the key is not one the vault uses for anything else.
        await expect(store.portableOf(idOf("alice"), vBytes, stateKey(vBytes, scope))).rejects.toBeDefined();
        expect(v).toBe(bytesToHex(vBytes));
    });
});

describe("more than one passkey", () => {
    it("a second passkey, found to be the account's, where the vault is unlocked: it opens the same vault, and the first passkey's P stands", async () => {
        browser().use();
        const [first, second] = [passkey(0x2a, "alice"), passkey(0x2b, "alice")];
        await open(first, "alice");
        const was = { v: await vOf("alice"), settings: await settingsOf("alice", "home") };
        expect(await open(second, "alice", { foundOwn: true })).toBe("unlocked");
        expect((await store.load(idOf("alice")))?.wrappers.length).toBe(2);
        await store.lock(idOf("alice"));
        expect(await open(second, "alice")).toBe("unlocked");
        expect(await vOf("alice")).toBe(was.v);
        expect(await settingsOf("alice", "home")).toBe(was.settings);
    });
    it("a second passkey, where the vault is locked: refused, and the vault is left exactly as it is", async () => {
        const b = browser();
        b.use();
        await open(passkey(0x2a, "alice"), "alice");
        await store.lock(idOf("alice"));
        const before = JSON.stringify([...b.rows.keys()]);
        await expect(open(passkey(0x2b, "alice"), "alice", { foundOwn: false })).rejects.toThrow("wrong-passkey");
        expect(JSON.stringify([...b.rows.keys()])).toBe(before);
    });
    it("a second passkey on a device that never saw the account: ANOTHER V and another settings key (what the wrapper kept with the passkeys is for)", async () => {
        const [a, b] = [browser(), browser()];
        a.use();
        await open(passkey(0x2a, "alice"), "alice");
        const onA = await settingsOf("alice", "home");
        b.use();
        await open(passkey(0x2b, "alice"), "alice");
        expect(await settingsOf("alice", "home")).not.toBe(onA);
    });
});

// ALL ENCRYPTION AND DECRYPTION IS DONE IN THE VAULT AND THE RESULT PASSED BACK (2026-12-10): the frame's two
// operations, as Supervisor's `host` reaches them (answer.ts -> keystore.ts), on the vault's own storage.
describe("an app's data is sealed and opened in the vault, and no key is handed out", () => {
    const hex = (text: string) => bytesToHex(new TextEncoder().encode(text));
    const text = (h: string) => new TextDecoder().decode(Uint8Array.from(h.match(/../g) ?? [], (b) => parseInt(b, 16)));
    let answer: typeof import("./answer").answer;
    beforeEach(async () => {
        // (The vault's own page: its storage is worked on directly. place.ts.)
        const w: Record<string, unknown> = {};
        w.top = w;
        vi.stubGlobal("window", w);
        answer = (await import("./answer")).answer;
    });
    /** (The message carries the data and the sealed block as bytes; what is written and compared here is their hex: wire.testkit.ts.) */
    const ks = <T>(as: string, account: string, request: Record<string, unknown>) => overWire<T>((sent) => answer(as, account, sent as never))(request);
    const seal = async (account: string, app: string, name: string, data: string, as = "host") => (await ks<{ sealed: string }>(as, account, { op: "ks/seal", account, app, name, data: hex(data) })).sealed;
    const unseal = async (account: string, app: string, name: string, sealed: string, as = "host") => text((await ks<{ data: string }>(as, account, { op: "ks/open", account, app, name, sealed })).data);

    // A SEALED BLOCK IS ONE PACKED RECORD (sealed-data.ts). What a test makes of a block it makes as the vault does:
    // read by the record, written by the record (or by a record of another shape, for a block the vault must refuse).
    type Block = { version: number; nonce: Uint8Array; ciphertext: Uint8Array };
    const read = (sealed: string): Block => VaultEnvelope.decode(hexToBytes(sealed), { rejectUnknown: true });
    /** The block `sealed`, with some of its members made others. */
    const altered = (sealed: string, change: Partial<Block>) => bytesToHex(VaultEnvelope.encode({ ...read(sealed), ...change }));
    const flipped = (bytes: Uint8Array, at: number) => Uint8Array.from(bytes, (b, i) => (i === at ? b ^ 1 : b));
    /** The same members as a writer whose nonce is of another size packs them, and as one that has a member more. */
    const nonceOf = (length: number) => record("VaultEnvelope", { version: u8, nonce: fixedBytes(length), ciphertext: boundedBytes(MAX_SEAL + SEAL_TAG) });
    const OneMore = record("VaultEnvelope", { version: u8, nonce: fixedBytes(12), ciphertext: boundedBytes(MAX_SEAL + SEAL_TAG), more: optional(u8) });
    /** How an opening ended: "opened", or the words of the refusal. */
    const opening = (sealed: string, name = "preferences") =>
        unseal("alice", "home", name, sealed).then(
            () => "opened",
            (e: Error) => e.message,
        );
    const openings = async (blocks: Record<string, string>) => {
        const said: Record<string, string> = {};
        for (const [what, sealed] of Object.entries(blocks)) said[what] = await opening(sealed);
        return said;
    };
    const each = (blocks: Record<string, string>, words: string) => Object.fromEntries(Object.keys(blocks).map((what) => [what, words]));
    const NOT_SEALED = "That is not sealed data of this vault's.";
    const CHANGED = "That was not sealed for this app and account, or it was changed.";

    it("what is sealed opens again; it is ONE PACKED RECORD (version 1, a nonce of 12 bytes, the ciphertext with its tag of 16), says nothing of itself, and is sealed anew each time", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const plain = '{"appearance":"dark"}';
        const sealed = await seal("alice", "home", "preferences", plain);
        expect(text(sealed)).not.toContain("appearance");
        const block = read(sealed);
        expect([block.version, block.nonce.length, block.ciphertext.length]).toEqual([1, 12, plain.length + 16]);
        // (The record's bytes and no others: read and written again, it is the block.)
        expect(bytesToHex(VaultEnvelope.encodeChecked(block))).toBe(sealed);
        expect(await unseal("alice", "home", "preferences", sealed)).toBe(plain);
        const again = await seal("alice", "home", "preferences", plain);
        expect(again).not.toBe(sealed);
        expect(bytesToHex(read(again).nonce)).not.toBe(bytesToHex(block.nonce));
    });
    it("nothing at all is sealed too: the block's ciphertext is then the tag alone, and it opens to nothing", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const sealed = await seal("alice", "home", "preferences", "");
        expect(read(sealed).ciphertext.length).toBe(16);
        expect(await unseal("alice", "home", "preferences", sealed)).toBe("");
    });
    it("another device with the same passkey opens it", async () => {
        const [a, b] = [browser(), browser()];
        const k = passkey(0x2a, "alice");
        a.use();
        await open(k, "alice");
        const sealed = await seal("alice", "home", "preferences", "light");
        b.use();
        await open(k, "alice");
        expect(await unseal("alice", "home", "preferences", sealed)).toBe("light");
    });
    it("another app cannot open it, nor the same app under another name, nor another account", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await open(passkey(0x2a, "bob"), "bob");
        const sealed = await seal("alice", "home", "preferences", "light");
        await expect(unseal("alice", "forum", "preferences", sealed)).rejects.toThrow(/not sealed for this app and account/);
        await expect(unseal("alice", "home", "other", sealed)).rejects.toThrow(/not sealed for this app and account/);
        await expect(unseal("bob", "home", "preferences", sealed)).rejects.toThrow(/not sealed for this app and account/);
    });
    it("what was changed is refused: a bit of the ciphertext, a bit of the tag, a bit of the nonce, and a byte added after the block", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const sealed = await seal("alice", "home", "preferences", "light");
        const { nonce, ciphertext } = read(sealed);
        const blocks = {
            "a bit of the ciphertext": altered(sealed, { ciphertext: flipped(ciphertext, 0) }),
            "a bit of the tag": altered(sealed, { ciphertext: flipped(ciphertext, ciphertext.length - 1) }),
            "a bit of the nonce": altered(sealed, { nonce: flipped(nonce, 0) }),
            // (The record's last member runs to the block's end: a byte after the block is one more of the ciphertext.)
            "a byte added after the block": sealed + "00",
        };
        expect(await openings(blocks)).toEqual(each(blocks, CHANGED));
        // (The block as it was sealed still opens: what is refused above is the change.)
        expect(await opening(sealed)).toBe("opened");
    });
    it("what is not the record is refused as no sealed data, in words that say nothing of the block: no bytes, other bytes, a nonce and a ciphertext written as JSON text, another version, a nonce of 11 or of 13 bytes, a ciphertext shorter than its tag, a member more", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const sealed = await seal("alice", "home", "preferences", "light");
        const block = read(sealed);
        const blocks = {
            "no bytes": "",
            "other bytes": "c1".repeat(40),
            "the nonce and the ciphertext as JSON text": hex(JSON.stringify({ v: 1, alg: "A256GCM", nonce: bytesToHex(block.nonce), data: bytesToHex(block.ciphertext) })),
            "version 2": altered(sealed, { version: 2 }),
            "version 0": altered(sealed, { version: 0 }),
            "a nonce of 11 bytes": bytesToHex(nonceOf(11).encode({ ...block, nonce: block.nonce.subarray(0, 11) })),
            "a nonce of 13 bytes": bytesToHex(nonceOf(13).encode({ ...block, nonce: Uint8Array.of(...block.nonce, 0) })),
            "a ciphertext of 15 bytes": altered(sealed, { ciphertext: block.ciphertext.subarray(0, 15) }),
            "no ciphertext": altered(sealed, { ciphertext: new Uint8Array() }),
            "a member more": bytesToHex(OneMore.encode({ ...block, more: 7 })),
        };
        expect(await openings(blocks)).toEqual(each(blocks, NOT_SEALED));
        expect(await opening(sealed)).toBe("opened");
    });
    it("only Supervisor's host may ask: an app's plugin (any other service) is refused, whatever app it names", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const sealed = await seal("alice", "home", "preferences", "light");
        await expect(seal("alice", "home", "preferences", "x", "forum")).rejects.toThrow(/not a request an app can make/);
        await expect(unseal("alice", "home", "preferences", sealed, "forum")).rejects.toThrow(/not a request an app can make/);
        await expect(unseal("alice", "home", "preferences", sealed, "home")).rejects.toThrow(/not a request an app can make/);
    });
    it("a locked vault answers that it is locked, and asks nobody anything; an old vault whose passkey was not used since says so", async () => {
        browser().use();
        const k = passkey(0x2a, "alice");
        await open(k, "alice");
        const sealed = await seal("alice", "home", "preferences", "light");
        await store.lock(idOf("alice"));
        await expect(unseal("alice", "home", "preferences", sealed)).rejects.toMatchObject({ code: "locked" });
        browser().use();
        await open(k, "alice", { legacy: true });
        await expect(seal("alice", "home", "preferences", "light")).rejects.toMatchObject({ code: "locked", detail: { passkey: true } });
    });
    it("takes settings, not files: a name of the app's own, and at most 256 KiB", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        await expect(seal("alice", "home", "../x", "light")).rejects.toThrow(/not a name/);
        await expect(seal("alice", "Not An App", "preferences", "light")).rejects.toThrow();
        const big = "00".repeat(session.MAX_SEAL + 1);
        await expect(ks("host", "alice", { op: "ks/seal", account: "alice", app: "home", name: "preferences", data: big })).rejects.toThrow(/more than is sealed at once/);
    });
    it("what is refused for its size or its name is refused BEFORE THE APP'S KEY IS MADE: data of one byte more than is sealed, a block of one byte more than a block is, a name that is none; the vault's secret is not read for it and no key is made", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const whose = { account: "alice", app: "home", name: "preferences" };
        // (What makes the app's key, and what reads the vault's secret for it: keystore.ts `appKey`.)
        const [made, recalled] = [vi.spyOn(session, "settingsKeyOf"), vi.spyOn(store, "recallOwn")];
        const counted = () => ({ "keys made": made.mock.calls.length, "the secret read": recalled.mock.calls.length });
        const ending = (request: Record<string, unknown>) =>
            ks("host", "alice", request).then(
                () => "answered",
                (e: Error) => e.message,
            );
        expect({
            "data of one byte more": await ending({ op: "ks/seal", ...whose, data: "00".repeat(session.MAX_SEAL + 1) }),
            "a block of one byte more": await ending({ op: "ks/open", ...whose, sealed: "00".repeat(session.MAX_SEALED + 1) }),
            "a name that is none, to seal": await ending({ op: "ks/seal", ...whose, name: "../x", data: hex("light") }),
            "a name that is none, to open": await ending({ op: "ks/open", ...whose, name: "../x", sealed: hex("light") }),
        }).toEqual({
            "data of one byte more": "That is more than is sealed at once.",
            "a block of one byte more": "That is more than is sealed at once.",
            "a name that is none, to seal": "That is not a name for sealed data.",
            "a name that is none, to open": "That is not a name for sealed data.",
        });
        expect(counted()).toEqual({ "keys made": 0, "the secret read": 0 });
        // (The watch is on what makes the key: for what is within the most, the secret is read and the key made, once.)
        await seal("alice", "home", "preferences", "light");
        expect(counted()).toEqual({ "keys made": 1, "the secret read": 1 });
        // (The same rule where the two are called with a key in hand, by whoever calls them: session.ts.)
        const key = new Uint8Array(32).fill(9);
        const said = (call: Promise<Uint8Array>) =>
            call.then(
                () => "done",
                (e: Error) => e.message,
            );
        expect({
            "data of one byte more": await said(session.sealBytes(key, "alice", "home", "preferences", new Uint8Array(session.MAX_SEAL + 1))),
            "a block of one byte more": await said(session.openBytes(key, "alice", "home", "preferences", new Uint8Array(session.MAX_SEALED + 1))),
        }).toEqual({ "data of one byte more": "That is more than is sealed at once.", "a block of one byte more": "That is more than is sealed at once." });
    });
    it("THE MOST: 256 KiB is sealed, to a block of the most bytes a block is (the largest record: 262,181), and opens again; a block of one byte more is refused for its size", async () => {
        browser().use();
        await open(passkey(0x2a, "alice"), "alice");
        const most = "5a".repeat(session.MAX_SEAL);
        const whose = { account: "alice", app: "home", name: "preferences" };
        const { sealed } = await ks<{ sealed: string }>("host", "alice", { op: "ks/seal", ...whose, data: most });
        expect([session.MAX_SEALED, sealed.length / 2]).toEqual([262_181, 262_181]);
        expect((await ks<{ data: string }>("host", "alice", { op: "ks/open", ...whose, sealed })).data === most).toBe(true);
        expect(await opening(sealed + "00")).toBe("That is more than is sealed at once.");
    });
});

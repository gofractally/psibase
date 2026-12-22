// SIGNING OUT REMOVES THE KEPT VAULT SECRET (the owner, 2026-12-22: what a device keeps between sign-in and sign-out
// is the account's vault secret, encrypted; what makes it again is the passkey). Held here, for each way the vault is
// told that an account left this device:
//
//   - the dock's "Sign out" (`ks/left` for the dock with the account, asked of the vault's worker);
//   - "Sign out" on the sign-in page (`pk/forget-account`, asked of the vault's frame there);
//   - an account removed from this browser on the sign-in page (`ks/delete` of the account's own signing key).
//
// Everything is the vault's real code over a stand-in for the browser: its databases (one per name, as a browser
// keeps them), its cookies and the node's answers. An account is signed in the way the sign-in page has it done: a
// passkey's answer is made into what it unlocks, that is held, and the account is adopted from the hold.
import { bytesToHex, utf8ToBytes } from "@noble/hashes/utils";
import { secp256k1 } from "@noble/curves/secp256k1";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber, rootOfSeed, seedOf, vaultSecretOf } from "./passkey/account-keys";
import type { Adopted } from "./passkey/wire";

const CHAIN = new Uint8Array(32).fill(7);
const hex = bytesToHex;
const VAULTS = "psibase-vault";
const HELD = "psibase-passkey";

type Tx = { oncomplete?: () => void; onerror?: () => void; error?: unknown; objectStore: () => unknown };

/** One browser's storage for the vault's origin: its databases by name, and its cookies. `use()` puts it in front. */
const device = () => {
    const databases = new Map<string, Map<string, unknown>>();
    const rows = (name: string) => databases.get(name) ?? databases.set(name, new Map()).get(name)!;
    const idb = {
        open: (name: string) => {
            const kept = rows(name);
            const done = <T>(tx: Tx, result: T) => {
                const req = { result };
                queueMicrotask(() => tx.oncomplete?.());
                return req;
            };
            const db = {
                createObjectStore: () => undefined,
                close: () => undefined,
                transaction: () => {
                    const tx: Tx = {
                        objectStore: () => ({
                            get: (id: string) => done(tx, kept.get(id)),
                            put: (row: { id?: string }, key?: string) => (kept.set(key ?? row.id!, row), done(tx, key ?? row.id)),
                            add: (row: { id: string }) => {
                                if (!kept.has(row.id)) return kept.set(row.id, row), done(tx, row.id);
                                tx.error = new Error("a row of that id is there");
                                queueMicrotask(() => tx.onerror?.());
                                return { result: undefined };
                            },
                            delete: (id: string) => (kept.delete(id), done(tx, undefined)),
                            clear: () => (kept.clear(), done(tx, undefined)),
                            getAllKeys: () => done(tx, [...kept.keys()]),
                            openCursor: () => {
                                const keys = [...kept.keys()];
                                const req: { result: unknown; onsuccess?: () => void } = { result: null };
                                const step = () => {
                                    const key = keys.shift();
                                    if (key === undefined) {
                                        req.result = null;
                                        req.onsuccess?.();
                                        return void tx.oncomplete?.();
                                    }
                                    req.result = { value: kept.get(key), delete: () => kept.delete(key), continue: () => queueMicrotask(step) };
                                    req.onsuccess?.();
                                };
                                queueMicrotask(step);
                                return req;
                            },
                        }),
                    };
                    return tx;
                },
            };
            const req: { result: typeof db; onsuccess?: () => void } = { result: db };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
    const jar = new Map<string, string>();
    const page = {
        get cookie() {
            return [...jar].map(([name, value]) => `${name}=${value}`).join("; ");
        },
        set cookie(text: string) {
            const [name, value] = text.split(";")[0].split("=");
            jar.set(name.trim(), value);
        },
    };
    return {
        rows,
        /** The account's epoch as this browser's cookies have it; nothing: it has none. */
        epoch: (account: string) => (jar.has(`__Host-VE-${account}`) ? Number(jar.get(`__Host-VE-${account}`)) : undefined),
        use: () => {
            (globalThis as { indexedDB?: unknown }).indexedDB = idb;
            vi.stubGlobal("document", page);
        },
    };
};
type Device = ReturnType<typeof device>;

/** Every use of a passkey the vault's code makes: none is expected where nobody is to be asked. */
const passkeyUsed = vi.fn(async () => {
    throw new Error("no passkey is used in this test");
});

let ops: typeof import("./passkey/ops");
let passkey: typeof import("./passkey/passkey");
let store: typeof import("./store");
let epoch: typeof import("./enter/epoch");
let answer: typeof import("./answer").answer;
/**
 * The vault's modules anew: as its own page and the frames that share its storage (`own`), or as a frame whose storage
 * the browser keeps apart. `chain`: the network the node at this address says it is.
 */
const load = async (own: boolean, chain = CHAIN) => {
    vi.resetModules();
    vi.stubGlobal("fetch", async (url: string) => {
        if (url === "/common/chainid") return new Response(JSON.stringify(hex(chain)));
        if (url === "/common/end-session") return new Response("", { status: 200 });
        return new Response("", { status: 404 });
    });
    const w: Record<string, unknown> = {};
    w.top = own ? w : {};
    vi.stubGlobal("window", w);
    vi.stubGlobal("navigator", { credentials: { get: passkeyUsed, create: passkeyUsed } });
    ops = await import("./passkey/ops");
    passkey = await import("./passkey/passkey");
    store = await import("./store");
    epoch = await import("./enter/epoch");
    answer = (await import("./answer")).answer;
};
beforeEach(() => {
    passkeyUsed.mockClear();
    return load(true);
});
afterEach(() => vi.unstubAllGlobals());

/** Two people's passkeys: what each answers (32 bytes), and never anything else. */
const ALICE = new Uint8Array(32).fill(0x2a);
const BOB = new Uint8Array(32).fill(0x2b);

/** What a use of the passkey that answers `answered` unlocks, held as the vault holds it between pages. Its handle. */
const holdOf = async (answered: Uint8Array) =>
    (await ops.holdAndDescribe(await passkey.unlockWith({ credentialId: answered.slice(0, 16), secret: answered.slice(), secretIs: "answer" }))).handle;

/** The account is signed in on the device in front, with the passkey that answers `answered`: as the sign-in page has it done. */
const signIn = async (answered: Uint8Array, account: string) => {
    const handle = await holdOf(answered);
    const adopted = (await ops.passkeyOp({ op: "pk/adopt", handle, account, ownerSeq: "0", activeSeq: "0" })) as Adopted;
    return { handle, ...adopted };
};

/** What Supervisor's host asks of the vault's worker, with the accounts' epochs as the frame's page reads them. */
const host = (request: Record<string, unknown>) => answer("host", "host", request as never, epoch.epochs());
/** What an app's own plugin asks, by Supervisor's word of which app it is. */
const app = (name: string, account: string, request: Record<string, unknown>) => answer(name, account, request as never, epoch.epochs());

/** THE WAYS THE VAULT IS TOLD THAT AN ACCOUNT LEFT THIS DEVICE. `key`: the account's signing key as the chain has it (hex DER). */
const WAYS: [string, (account: string, key: string) => Promise<unknown>][] = [
    [
        "the dock's Sign out",
        async (account) => {
            const request = { op: "ks/left", app: "home", account };
            // (The frame's page raises the account's epoch before its worker is told: frame.ts.)
            if ((await import("./enter/dock")).leftDockAs(request)) epoch.raiseEpoch(account);
            return host(request);
        },
    ],
    ["Sign out on the sign-in page", (account) => ops.passkeyOp({ op: "pk/forget-account", account })],
    ["the account removed from this browser on the sign-in page", (_account, key) => host({ op: "ks/delete", publicKey: key })],
];

const vaultRow = (on: Device, account: string) => on.rows(VAULTS).get(`${hex(CHAIN)}:${account}`) as { cache?: unknown; proved?: number; wrappers?: unknown[]; state?: unknown } | undefined;
const idOf = (account: string) => `${hex(CHAIN)}:${account}`;

const DATA = hex(utf8ToBytes('{"theme":"dark"}'));
const CONTEXT = hex(utf8ToBytes("note/1"));
const DIGEST = "11".repeat(32);
const EPH = hex(secp256k1.getPublicKey(new Uint8Array(32).fill(9), true));
/** A key the vault keeps for an app, under a sub-seed the app names. */
const OWN = { seed: "wallet", suite: "bip39-bip32-k1-v1", path: [0x80000000] };

/**
 * WHAT NEEDS THE ACCOUNT'S VAULT SECRET OR ITS SIGNING KEY: an app's data sealed and opened, the account's keys in an
 * app, a signature as the account, what the vault signs for an app with a key kept for it. `sealed` and `key` are
 * public: what an app kept, and the account's signing key as the chain has it.
 */
const needing = (account: string, sealed: string, key: string): [string, () => Promise<unknown>][] => [
    ["an app's data, sealed", () => host({ op: "ks/seal", account, app: "notes", name: "settings", data: DATA })],
    ["an app's sealed data, opened", () => host({ op: "ks/open", account, app: "notes", name: "settings", sealed })],
    ["the account's key roots", () => host({ op: "ks/roots", account })],
    ["the account's first-contact key", () => host({ op: "ks/account-keys", account })],
    ["the account's public key in an app", () => host({ op: "ks/app-pub", account, app: "notes", label: "mail" })],
    ["a box sealed to the account in an app, opened", () => host({ op: "ks/app-decap", account, app: "notes", items: [{ eph: EPH, context: CONTEXT }] })],
    ["a signature of the account in an app", () => host({ op: "ks/app-sign", account, app: "notes", items: [{ digest: DIGEST, context: CONTEXT }] })],
    ["a transaction signed as the account", () => host({ op: "ks/sign", digest: DIGEST, publicKey: key })],
    ["the public key of a key kept for an app", () => app("notes", account, { op: "public-key", key: OWN })],
    ["a signature for an app, by a key kept for it", () => app("notes", account, { op: "sign", items: [{ kind: "ecdsa", key: OWN, digest: DIGEST }] })],
    ["a sub-seed for an app, made", () => app("notes", account, { op: "create-erasable", seed: "erasable/later" })],
];
/** What each is answered: "answered", or the refusal as the one who asked gets it (its code, its words, what it can act on). */
const answers = async (asks: [string, () => Promise<unknown>][]) => {
    const said: Record<string, unknown> = {};
    for (const [what, ask] of asks)
        said[what] = await ask().then(
            () => "answered",
            (e: { code?: unknown; message?: unknown; detail?: unknown }) => ({ code: e.code, message: e.message, detail: e.detail }),
        );
    return said;
};

describe.each(WAYS)("an account leaves this device by %s", (_way, leave) => {
    it("the vault secret kept for it is gone from what the device stores, with the mark that its passkey was just used; what only its passkey opens stays", async () => {
        const here = device();
        here.use();
        const alice = await signIn(ALICE, "alice1");
        // (As after a use of the passkey for the vault's own page: good for five minutes for what gives a secret out.)
        await store.markProved(idOf("alice1"));
        await leave("alice1", alice.active.key);
        expect(vaultRow(here, "alice1")?.cache).toBeUndefined();
        expect(vaultRow(here, "alice1")?.proved).toBeUndefined();
        expect(vaultRow(here, "alice1")?.wrappers).toHaveLength(1);
    });

    it("what needs the secret or the signing key is refused exactly as on a device the account was never signed in on, and nobody is asked for a passkey", async () => {
        // What the account's signing key is, and something an app sealed for it: both public, read where it is signed in.
        device().use();
        const { key } = (await signIn(ALICE, "alice1")).active;
        const { sealed } = (await host({ op: "ks/seal", account: "alice1", app: "notes", name: "settings", data: DATA })) as { sealed: string };

        // A device the account was never signed in on: the vault's code anew, with nothing in its memory.
        await load(true);
        device().use();
        const refused = await answers(needing("alice1", sealed, key));

        const here = device();
        here.use();
        const alice = await signIn(ALICE, "alice1");
        const asks = needing("alice1", sealed, alice.active.key);
        // (Signed in, each is answered: what is refused below is refused for the sign-out and nothing else.)
        for (const [what, ask] of asks) await ask().catch((e) => Promise.reject(new Error(`signed in, ${what} was refused: ${e}`)));
        await leave("alice1", alice.active.key);
        passkeyUsed.mockClear();
        expect(await answers(asks)).toEqual(refused);
        expect(passkeyUsed).not.toHaveBeenCalled();
    });

    it("signed in again with the same passkey answer, the vault secret is the same one: the passkey's", async () => {
        const here = device();
        here.use();
        const first = await signIn(ALICE, "alice1");
        // (The leading half of H(8, root, account): account-keys.ts.)
        const secret = hex(vaultSecretOf(CHAIN, rootOfSeed(CHAIN, seedOf(CHAIN, ALICE)), accountNumber("alice1")));
        expect(hex((await store.recall(idOf("alice1"))) ?? new Uint8Array())).toBe(secret);
        await leave("alice1", first.active.key);
        await signIn(ALICE, "alice1");
        expect(hex((await store.recall(idOf("alice1"))) ?? new Uint8Array())).toBe(secret);
    });

    it("what an app sealed does not open while the account is signed out, and opens when it is signed in again; what the vault kept that no passkey makes is still there", async () => {
        const here = device();
        here.use();
        const first = await signIn(ALICE, "alice1");
        const { sealed } = (await host({ op: "ks/seal", account: "alice1", app: "notes", name: "settings", data: DATA })) as { sealed: string };
        // (A sub-seed kept for an app, not derived: 32 random bytes in the vault's state.)
        await app("notes", "alice1", { op: "create-erasable", seed: "erasable/1" });
        const kept = await app("notes", "alice1", { op: "public-key", key: { ...OWN, seed: "erasable/1" } });

        await leave("alice1", first.active.key);
        await expect(host({ op: "ks/open", account: "alice1", app: "notes", name: "settings", sealed })).rejects.toMatchObject({ code: "locked" });

        await signIn(ALICE, "alice1");
        expect(await host({ op: "ks/open", account: "alice1", app: "notes", name: "settings", sealed })).toEqual({ data: DATA });
        expect(await app("notes", "alice1", { op: "public-key", key: { ...OWN, seed: "erasable/1" } })).toEqual(kept);
    });

    it("another account's kept secret and signing key on the same device are untouched", async () => {
        const here = device();
        here.use();
        const alice = await signIn(ALICE, "alice1");
        const bob = await signIn(BOB, "bob2");
        const { sealed } = (await host({ op: "ks/seal", account: "bob2", app: "notes", name: "settings", data: DATA })) as { sealed: string };
        await leave("alice1", alice.active.key);
        expect(await host({ op: "ks/open", account: "bob2", app: "notes", name: "settings", sealed })).toEqual({ data: DATA });
        expect(await host({ op: "ks/sign", digest: DIGEST, publicKey: bob.active.key })).toHaveProperty("signature");
    });

    it("what a passkey unlocked a moment ago is not held any more: the device stores none of it, and the account is not adopted from it again", async () => {
        const here = device();
        here.use();
        const alice = await signIn(ALICE, "alice1");
        // (Held, and good for ten minutes: until now the account could be adopted from it again with no passkey.)
        await ops.passkeyOp({ op: "pk/describe", handle: alice.handle });
        await leave("alice1", alice.active.key);
        expect(here.rows(HELD).size).toBe(0);
        await expect(ops.passkeyOp({ op: "pk/adopt", handle: alice.handle, account: "alice1", ownerSeq: "0", activeSeq: "0" })).rejects.toMatchObject({ code: "gone" });
    });
});

describe("signing out on the sign-in page (`pk/forget-account`)", () => {
    it("a vault read from a backup file that still waits for the account's passkey goes too", async () => {
        const here = device();
        here.use();
        // (No vault here for the account yet: its backup was read, and its secret waits, kept as the open one is.)
        await store.holdRestore(idOf("alice1"), new Uint8Array(32).fill(5));
        await store.holdRestore(idOf("bob2"), new Uint8Array(32).fill(6));
        await ops.passkeyOp({ op: "pk/forget-account", account: "alice1" });
        expect(here.rows(VAULTS).has(`restore:${idOf("alice1")}`)).toBe(false);
        expect(here.rows(VAULTS).has(`restore:${idOf("bob2")}`)).toBe(true);
    });

    it("the account's epoch is raised, so that every copy of its keys kept where this frame cannot reach stops standing", async () => {
        const here = device();
        here.use();
        await signIn(ALICE, "alice1");
        const before = here.epoch("alice1")!;
        await ops.passkeyOp({ op: "pk/forget-account", account: "alice1" });
        expect(here.epoch("alice1")).toBe(before + 1);
    });

    it("in storage the browser keeps apart under the sign-in page: the grant kept there for the account goes, and what a passkey unlocked is not held there any more", async () => {
        const apart = device();
        apart.use();
        await load(false);
        const handle = await holdOf(ALICE);
        const p = vaultSecretOf(CHAIN, rootOfSeed(CHAIN, seedOf(CHAIN, ALICE)), accountNumber("alice1"));
        for (const account of ["alice1", "bob2"])
            await (await import("./enter/kept")).keepGrant({
                chainId: CHAIN,
                account,
                app: "notes",
                epoch: 1,
                time: Math.floor(Date.now() / 1000),
                partitionSecret: new Uint8Array(32).fill(1),
                signingKey: { curve: "k1", secret: new Uint8Array(32).fill(3) },
                serviceSecret: Uint8Array.from(p),
                settingsKey: Uint8Array.from(p),
                imported: {},
                erasable: {},
            });
        await ops.passkeyOp({ op: "pk/describe", handle });
        await ops.passkeyOp({ op: "pk/forget-account", account: "alice1" });
        expect(apart.rows(VAULTS).has(`grant:${hex(CHAIN)}:alice1`)).toBe(false);
        expect(apart.rows(VAULTS).has(`grant:${hex(CHAIN)}:bob2`)).toBe(true);
        await expect(ops.passkeyOp({ op: "pk/describe", handle })).rejects.toMatchObject({ code: "gone" });
    });
});

describe("a key a caller handed in, deleted (`ks/delete`)", () => {
    it("is deleted alone: it is no account's sign-out, and what a passkey unlocked is still held", async () => {
        const here = device();
        here.use();
        const alice = await signIn(ALICE, "alice1");
        const { privateKeyPem, publicKeyHex } = await import("./passkey/account-keys");
        const handed = new Uint8Array(32).fill(0x44);
        await host({ op: "ks/import", privateKey: privateKeyPem(handed) });
        // (Kept: it signs.)
        await host({ op: "ks/sign", digest: DIGEST, publicKey: publicKeyHex(handed) });
        await host({ op: "ks/delete", publicKey: publicKeyHex(handed) });
        await expect(host({ op: "ks/sign", digest: DIGEST, publicKey: publicKeyHex(handed) })).rejects.toMatchObject({ code: "no-key" });
        expect(await ops.passkeyOp({ op: "pk/describe", handle: alice.handle })).toMatchObject({ handle: alice.handle });
    });
});

describe("an account's signing key kept from another network at this address, deleted (`ks/delete`)", () => {
    it("is deleted alone: nobody is signed out of this network, and what a passkey unlocked is still held", async () => {
        const here = device();
        here.use();
        // (Kept while the node at this address was another network: the same storage, and a key that signs nothing here.)
        await load(true, new Uint8Array(32).fill(8));
        const before = await signIn(ALICE, "alice1");
        await load(true);
        const handle = await holdOf(BOB);
        await host({ op: "ks/delete", publicKey: before.active.key });
        expect(await ops.passkeyOp({ op: "pk/describe", handle })).toMatchObject({ handle });
    });
});

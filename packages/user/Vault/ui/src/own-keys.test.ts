// AN APP'S OWN SUB-SEED KEYS, ASKED BY SUPERVISOR'S HOST FOR THAT APP'S CLIENT PLUGIN (answer.ts `ks/own`;
// gofractally/psibase#2334, #2335). The keys are the ones the vault has always answered that app itself
// (`public-key`, `extended-public`, `sign` under a sub-seed of the app's): this is another way to the SAME keys,
// so that a wallet's addresses do not move, and nothing else.
//
// The store is the real one over a stand-in for the browser's database; the keys are made by the real functions
// from a passkey's secret, as passkey/ops.ts makes them.
import { schnorr, secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { createBase58check } from "@scure/base";
import { HDKey } from "@scure/bip32";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { accountNumber } from "./derive";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";

const CHAIN = new Uint8Array(32).fill(7);
const H = 0x80000000;
/** A wallet's account path (m/84'/1'/0') and a receiving key under it (…/0/5). */
const ACCOUNT = [(H | 84) >>> 0, (H | 1) >>> 0, H >>> 0];
const CHILD = [...ACCOUNT, 0, 5];
const ref = (path: number[], seed = "bitcoin") => ({ seed, suite: "bip39-bip32-k1-v1", path });
const DIGEST = bytesToHex(sha256(new TextEncoder().encode("a Bitcoin input's digest")));

const browser = () => {
    const rows = new Map<string, unknown>();
    const request = <T>(tx: { oncomplete?: () => void }, result: T) => {
        const req = { result };
        queueMicrotask(() => tx.oncomplete?.());
        return req;
    };
    const db = {
        createObjectStore: () => undefined,
        close: () => undefined,
        transaction: () => {
            const tx: { oncomplete?: () => void; objectStore: () => unknown } = {
                objectStore: () => ({
                    get: (id: string) => request(tx, rows.get(id)),
                    put: (row: { id: string }) => (rows.set(row.id, row), request(tx, row.id)),
                    delete: (id: string) => (rows.delete(id), request(tx, undefined)),
                    getAllKeys: () => request(tx, [...rows.keys()]),
                }),
            };
            return tx;
        },
    };
    const idb = {
        open: () => {
            const req: { result: typeof db; onsuccess?: () => void } = { result: db };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
    return { use: () => void ((globalThis as { indexedDB?: unknown }).indexedDB = idb) };
};

const passkey = (secret: number, account: string) => {
    const root = rootFrom(CHAIN, new Uint8Array(32).fill(secret));
    const n = accountNumber(account);
    return { key: vaultWrapKey(CHAIN, root, n), p: vaultSecretOf(CHAIN, root, n), credentialId: new Uint8Array(16).fill(secret) };
};

let session: typeof import("./session");
let answer: typeof import("./answer").answer;
beforeEach(async () => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    session = await import("./session");
    answer = (await import("./answer")).answer;
    browser().use();
    const k = passkey(0x2a, "bob");
    await session.openWith("bob", k.key, k.credentialId, false, false, false, k.p);
});

/** What the vault answers the APP ITSELF (the way before this one: Supervisor says `service` is calling). */
const asApp = <T>(app: string, request: Record<string, unknown>) => answer(app, "bob", request as never) as Promise<T>;
/** What it answers Supervisor's host about an app's own keys. `as`: who Supervisor says is calling. */
const own = <T>(app: unknown, request: Record<string, unknown>, as = "host", account = "bob") =>
    answer(as, "host", { op: "ks/own", account, app, request } as never) as Promise<T>;
const xpubText = (key: string) => createBase58check(sha256).encode(hexToBytes(key));

describe("an app's own sub-seed keys, asked by the host for the app's client plugin (`ks/own`)", () => {
    // FAULT CAUGHT: the new way derives from anything but the app's sub-seed as before (the app-keys extension, a
    // seed of the host's, another suite): every address of a wallet moves.
    it("are the keys the vault answers that app itself: the same extended public key, as its 78 bytes, and the same signature", async () => {
        const before = (await asApp<{ extendedPublic: string }>("btcbridge", { op: "extended-public", key: ref(ACCOUNT) })).extendedPublic;
        const now = (await own<{ key: string }>("btcbridge", { op: "extended-public", key: ref(ACCOUNT) })).key;
        expect(now).toMatch(/^[0-9a-f]{156}$/);
        expect(xpubText(now)).toBe(before);
        const item = { kind: "ecdsa", key: ref(CHILD), digest: DIGEST };
        const signedBefore = (await asApp<{ signatures: string[] }>("btcbridge", { op: "sign", items: [item] })).signatures;
        expect((await own<{ signatures: string[] }>("btcbridge", { op: "sign", items: [item] })).signatures).toEqual(signedBefore);
    });

    // FAULT CAUGHT: the signature is made with the account path's key (not the child asked for), with a high s
    // (Bitcoin refuses it), or with a random nonce (two signatures of one digest give the key away to nobody, but a
    // repeated nonce over two digests does: the nonce must be the digest's own).
    it("sign with the key AT THE PATH ASKED: the signature verifies under the child public key anybody derives from the extended key; low s; the same twice", async () => {
        const account = HDKey.fromExtendedKey(xpubText((await own<{ key: string }>("btcbridge", { op: "extended-public", key: ref(ACCOUNT) })).key));
        const child = account.deriveChild(0).deriveChild(5).publicKey!;
        const sign = async () => (await own<{ signatures: string[] }>("btcbridge", { op: "sign", items: [{ kind: "ecdsa", key: ref(CHILD), digest: DIGEST }] })).signatures[0];
        const signature = await sign();
        expect(signature).toMatch(/^[0-9a-f]{128}$/);
        expect(secp256k1.verify(hexToBytes(signature), hexToBytes(DIGEST), child, { lowS: true })).toBe(true);
        expect(secp256k1.verify(hexToBytes(signature), hexToBytes(DIGEST), account.publicKey!, { lowS: true })).toBe(false);
        expect(secp256k1.Signature.fromCompact(signature).hasHighS()).toBe(false);
        expect(await sign()).toBe(signature);
        // (Taproot's: BIP340 under the same child, x-only.)
        const schnorrSig = (await own<{ signatures: string[] }>("btcbridge", { op: "sign", items: [{ kind: "schnorr", key: ref(CHILD), message: DIGEST }] })).signatures[0];
        expect(schnorr.verify(hexToBytes(schnorrSig), hexToBytes(DIGEST), child.slice(1))).toBe(true);
    });

    // FAULT CAUGHT: the app is not an input of the key (one hierarchy for every app: an app that leaks a child
    // key gives away every app's), or the account is not.
    it("another app, and another seed of the same app, have other keys", async () => {
        const key = async (app: string, seed = "bitcoin") => (await own<{ key: string }>(app, { op: "extended-public", key: ref(ACCOUNT, seed) })).key;
        const mine = await key("btcbridge");
        expect([await key("evil"), await key("btcwallet"), await key("btcbridge", "other")].filter((k) => k === mine)).toEqual([]);
    });

    // FAULT CAUGHT: an app (through the older `host:vault`, where Supervisor says the APP is calling and passes
    // its request on as it is) names another app and has that app's keys sign.
    it("is the host's request only: the same words from an app are refused, and nothing is signed", async () => {
        for (const as of ["evil", "btcbridge", "supervisor"])
            await expect(own("btcbridge", { op: "sign", items: [{ kind: "ecdsa", key: ref(CHILD), digest: DIGEST }] }, as)).rejects.toMatchObject({ code: "invalid-input" });
    });

    // FAULT CAUGHT: the wrapper is a way round to everything the vault does for whoever is named: the account's
    // own signing key (`ks/sign`, by naming the app `host`), a secret handed out (`derive-secret`), a sub-seed
    // made or destroyed.
    it("carries an app's wallet requests and no other: a key-store request, a derived secret, an erasable seed inside it are refused, whatever app is named", async () => {
        for (const app of ["btcbridge", "host"])
            for (const request of [
                { op: "ks/sign", digest: DIGEST, publicKey: "00" },
                { op: "ks/own", account: "bob", app: "btcbridge", request: { op: "status" } },
                { op: "ks/roots", account: "bob" },
                { op: "derive-secret", seed: "bitcoin", label: "x", length: 32 },
                { op: "create-erasable", seed: "erasable/x" },
                { op: "destroy-ticket", seed: "erasable/x" },
                { op: "public-key", key: ref(CHILD) },
                {},
            ])
                await expect(own(app, request)).rejects.toMatchObject({ code: "invalid-input" });
        // (What is not an account's name is no app.)
        for (const app of ["", "Not An App", "psibase/vault", undefined, 7])
            await expect(own(app, { op: "status" })).rejects.toMatchObject({ code: "invalid-input" });
    });

    // FAULT CAUGHT: a locked vault's keys are used (a kept copy of the secret), or its state is said as open.
    it("say the vault's state, and use nothing of a vault that is locked", async () => {
        expect(await own("btcbridge", { op: "status" })).toEqual({ state: "unlocked" });
        expect(await own("btcbridge", { op: "list-imported" })).toEqual({ names: [] });
        expect(await own("btcbridge", { op: "status" }, "host", "carol")).toEqual({ state: "none" });
        await session.lockVault("bob");
        expect(await own("btcbridge", { op: "status" })).toEqual({ state: "locked" });
        await expect(own("btcbridge", { op: "extended-public", key: ref(ACCOUNT) })).rejects.toMatchObject({ code: "locked" });
        await expect(own("btcbridge", { op: "sign", items: [{ kind: "ecdsa", key: ref(CHILD), digest: DIGEST }] })).rejects.toMatchObject({ code: "locked" });
    });
});

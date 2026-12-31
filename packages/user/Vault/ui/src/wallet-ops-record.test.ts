// @vitest-environment node
// THE VAULT ANSWERS A WALLET THE SAME KEYS AND THE SAME SIGNATURES AS IT DID WHILE THE BYTES OF ITS REQUESTS WERE TEXT.
//
// fixtures/wallet-ops-record.json holds what the vault answered an app about the keys under one of its own sub-seeds
// while a digest, a tweak, a public key and a signature crossed as hex text: asked by the app itself, and asked by
// Supervisor's host for the app's client plugin (`ks/own`). That form of the vault made the record, from the set-up
// below: a passkey's secret made up for tests. The record holds public keys and signatures of the digest written
// here; no private key and no secret. Held here:
//
//   - ASKED WITH BYTES, on each of the two roads, the vault signs the digest to THE RECORDED SIGNATURES (ECDSA by
//     rule, RFC 6979; Schnorr with the vault's random bytes fixed as they were for the record), with and without a
//     tweak, and each is the recorded public key's;
//   - THE OLDER PLUGIN INTERFACE'S ROAD (its JSON's hex made bytes, the vault, the answer's bytes made hex) answers
//     the record's own text, member for member;
//   - the extended key is the same key, as its text to the app and as its 78 bytes to the plugin's host.
import { readFileSync } from "node:fs";

import { schnorr, secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { createBase58check } from "@scure/base";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver } from "./browser.testkit";
import { accountNumber } from "./derive";
import { EITHER_CASE, fromWire, toWire } from "./keystore-wire";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { openVault } from "./vault.testkit";

type Signed = Record<"ecdsa" | "ecdsaTweaked" | "schnorr" | "schnorrTweaked", string>;
const record = JSON.parse(readFileSync(new URL("./fixtures/wallet-ops-record.json", import.meta.url), "utf8")) as {
    publicKey: { plain: string; tweaked: string };
    extendedPublic: string;
    extendedKey: string;
    signatures: { app: Signed; own: Signed };
};

const CHAIN = new Uint8Array(32).fill(7);
const hex = bytesToHex;
const bytes = hexToBytes;
const H = 0x80000000;
/** A wallet's account path (m/84'/1'/0') and a receiving key under it (…/0/5), as the record was asked. */
const ACCOUNT = [(H | 84) >>> 0, (H | 1) >>> 0, H >>> 0];
const CHILD = [...ACCOUNT, 0, 5];
/** What the record's signatures are of: 32 different bytes. And the tweak of its tweaked ones. */
const DIGEST = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
const TWEAK = Uint8Array.from({ length: 32 }, (_, i) => 0xa0 + i);
const ref = (path: number[], tweak?: unknown) => ({ seed: "bitcoin", suite: "bip39-bip32-k1-v1", path, ...(tweak === undefined ? {} : { tweak }) });
/** `value` as an array that is a window onto a larger buffer, other bytes before it and after. */
const cutOut = (value: Uint8Array): Uint8Array => {
    const whole = new Uint8Array(value.length + 48).fill(0xa5);
    whole.set(value, 32);
    return whole.subarray(32, 32 + value.length);
};

type Ask = (request: Record<string, unknown>) => Promise<unknown>;
let asApp: Ask;
let own: Ask;
const globals = globalThis as { indexedDB?: unknown };
const hadIndexedDB = "indexedDB" in globals;
const indexedDBBefore = globals.indexedDB;
beforeAll(async () => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(hex(CHAIN))));
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    globals.indexedDB = fakeIndexedDBOver(new Map());
    const session = await import("./session");
    const store = await import("./store");
    const { answer } = await import("./answer");
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x2a));
    const n = accountNumber("bob");
    await openVault(session, store, "bob", vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(0x2a), { derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
    asApp = (request) => answer("btc", "bob", request as never);
    own = (request) => answer("host", "host", { op: "ks/own", account: "bob", app: "btc", request } as never);
});
afterAll(() => {
    vi.unstubAllGlobals();
    if (hadIndexedDB) globals.indexedDB = indexedDBBefore;
    else delete globals.indexedDB;
});

/** The four signatures of the record, asked in one request: ECDSA and Schnorr, each without a tweak and with it. `as`: how a byte member is written. */
const items = (as: (value: Uint8Array) => unknown = (value) => value) => [
    { kind: "ecdsa", key: ref(CHILD), digest: as(DIGEST) },
    { kind: "ecdsa", key: ref(CHILD, as(TWEAK)), digest: as(DIGEST) },
    { kind: "schnorr", key: ref(CHILD), message: as(DIGEST) },
    { kind: "schnorr", key: ref(CHILD, as(TWEAK)), message: as(DIGEST) },
];
const ORDER = ["ecdsa", "ecdsaTweaked", "schnorr", "schnorrTweaked"] as const;
/**
 * `run`, WITH THE VAULT'S OWN RANDOM BYTES FIXED as they were while the record was signed (5a thirty-two times):
 * BIP340 mixes 32 random bytes into a Schnorr signature, and with them fixed one key and one message have one.
 */
const fixed = async <T>(run: () => Promise<T>): Promise<T> => {
    const random = vi.spyOn(globalThis.crypto, "getRandomValues").mockImplementation(((array: Uint8Array) => array.fill(0x5a)) as never);
    try {
        return await run();
    } finally {
        random.mockRestore();
    }
};

describe.each([
    ["asked by the app itself", () => asApp, "app"],
    ["asked by the host for the app's client plugin (`ks/own`)", () => own, "own"],
] as const)("ASKED WITH BYTES, %s", (_road, road, name) => {
    it("the recorded digest is signed to THE RECORDED SIGNATURES, ECDSA and Schnorr, without a tweak and with it; each is the recorded public key's over the digest", async () => {
        const recorded = record.signatures[name];
        const said = (await fixed(() => road()({ op: "sign", items: items() }))) as { signatures: Uint8Array[] };
        expect(said).toEqual({ signatures: ORDER.map((kind) => bytes(recorded[kind])) });
        const [plain, tweaked] = [bytes(record.publicKey.plain), bytes(record.publicKey.tweaked)];
        expect(secp256k1.verify(said.signatures[0], DIGEST, plain, { lowS: true })).toBe(true);
        expect(secp256k1.verify(said.signatures[1], DIGEST, tweaked, { lowS: true })).toBe(true);
        expect(schnorr.verify(said.signatures[2], DIGEST, plain.slice(1))).toBe(true);
        expect(schnorr.verify(said.signatures[3], DIGEST, tweaked.slice(1))).toBe(true);
        // (Each under its own key and not the other's: the tweak is used where it is given, and only there.)
        expect([secp256k1.verify(said.signatures[0], DIGEST, tweaked, { lowS: true }), schnorr.verify(said.signatures[3], DIGEST, plain.slice(1))]).toEqual([false, false]);
    });

    it("AN ARRAY THAT IS A WINDOW ONTO A LARGER BUFFER is read by its own bytes: the digest and the tweak, each cut out of a buffer that holds other bytes, are signed the same", async () => {
        const said = await fixed(() => road()({ op: "sign", items: items(cutOut) }));
        expect(said).toEqual({ signatures: ORDER.map((kind) => bytes(record.signatures[name][kind])) });
    });

    it("WITHOUT THE RANDOM BYTES FIXED a Schnorr signature is another one each time, and the key's all the same; an ECDSA signature is the recorded one", async () => {
        const said = (await road()({ op: "sign", items: items() })) as { signatures: Uint8Array[] };
        expect(said.signatures.slice(0, 2).map(hex)).toEqual([record.signatures[name].ecdsa, record.signatures[name].ecdsaTweaked]);
        expect(hex(said.signatures[2])).not.toBe(record.signatures[name].schnorr);
        expect(schnorr.verify(said.signatures[2], DIGEST, bytes(record.publicKey.plain).slice(1))).toBe(true);
    });
});

describe("THE KEYS: the recorded public keys, and the extended key as its text and as its 78 bytes", () => {
    it("`public-key`: the recorded key, 33 bytes; with the recorded tweak, the recorded tweaked key", async () => {
        expect(await asApp({ op: "public-key", key: ref(CHILD) })).toEqual({ publicKey: bytes(record.publicKey.plain) });
        expect(await asApp({ op: "public-key", key: ref(CHILD, TWEAK) })).toEqual({ publicKey: bytes(record.publicKey.tweaked) });
        expect(record.publicKey.tweaked).not.toBe(record.publicKey.plain);
    });

    it("THE EXPECTED KEY is held to: the recorded key is answered where it is the one expected, and nothing is answered or signed where another is", async () => {
        const [plain, tweaked] = [bytes(record.publicKey.plain), bytes(record.publicKey.tweaked)];
        expect(await asApp({ op: "public-key", key: { ...ref(CHILD), expected: plain } })).toEqual({ publicKey: plain });
        expect(await asApp({ op: "public-key", key: { ...ref(CHILD, TWEAK), expected: cutOut(tweaked) } })).toEqual({ publicKey: tweaked });
        for (const ask of [asApp, own]) {
            await expect(ask({ op: "sign", items: [{ kind: "ecdsa", key: { ...ref(CHILD), expected: tweaked }, digest: DIGEST }] })).rejects.toMatchObject({ code: "expected-public-key-mismatch" });
            expect(await ask({ op: "sign", items: [{ kind: "ecdsa", key: { ...ref(CHILD), expected: plain }, digest: DIGEST }] })).toEqual({ signatures: [bytes(record.signatures.app.ecdsa)] });
        }
    });

    it("`extended-public`: the app is answered the recorded text; the plugin's host (`ks/own`) the 78 bytes that text stands for, a Uint8Array", async () => {
        expect(await asApp({ op: "extended-public", key: ref(ACCOUNT) })).toEqual({ extendedPublic: record.extendedPublic });
        const said = (await own({ op: "extended-public", key: ref(ACCOUNT) })) as { key: Uint8Array };
        expect(said).toEqual({ key: bytes(record.extendedKey) });
        expect([said.key.length, createBase58check(sha256).encode(said.key)]).toEqual([78, record.extendedPublic]);
    });
});

describe("THE OLDER PLUGIN INTERFACE'S ROAD (`toWire` with its hex of either case, the vault, `fromWire`): the record's own text, member for member", () => {
    const road = async (request: Record<string, unknown>) => fromWire(request, await asApp(toWire(request, EITHER_CASE)));

    it("each recorded request, written as the text it was, is answered the text that was recorded; in capital letters too", async () => {
        for (const as of [hex, (value: Uint8Array) => hex(value).toUpperCase()]) {
            expect(await fixed(() => road({ op: "sign", items: items(as) }))).toEqual({ signatures: ORDER.map((kind) => record.signatures.app[kind]) });
            expect(await road({ op: "public-key", key: ref(CHILD) })).toEqual({ publicKey: record.publicKey.plain });
            expect(await road({ op: "public-key", key: { ...ref(CHILD, as(TWEAK)), expected: as(bytes(record.publicKey.tweaked)) } })).toEqual({ publicKey: record.publicKey.tweaked });
            expect(await road({ op: "extended-public", key: ref(ACCOUNT) })).toEqual({ extendedPublic: record.extendedPublic });
        }
    });
});

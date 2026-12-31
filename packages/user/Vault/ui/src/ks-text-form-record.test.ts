// @vitest-environment node
// THE KEY STORE ANSWERS THE SAME BYTES AS IT DID WHILE ITS MESSAGES CARRIED TEXT.
//
// fixtures/ks-text-form-record.json holds answers the key store gave while every digest, key, signature and sealed
// block in its messages was lowercase hex text and a child's number its decimal text. That form of the vault made
// the record itself, from the set-up below: a passkey's secret and two signing keys made up for tests. The record
// holds public keys, digests, signatures, one sealed block and the plain data it opens to; no private key and no
// secret. Held here:
//
//   - ASKED WITH BYTES, the vault signs the recorded digest to THE RECORDED SIGNATURE (signing is by rule, RFC 6979:
//     one key and one digest have one signature), opens the recorded block to the recorded data, and answers each
//     recorded public key;
//   - THE SEALED BLOCK IS RECORDED AS JSON TEXT (a nonce and a ciphertext in hex), and a sealed block is ONE PACKED
//     RECORD (sealed-data.ts) and nothing else. So the recorded text itself is refused, as anything is that is not
//     the record; and THE RECORDED NONCE AND CIPHERTEXT, PACKED AS THE RECORD, open to the recorded data: the key,
//     the cipher and what a block is bound to are the ones the record was sealed with.
//     WHY THE RECORDED BLOCK STAYS: it is the one block in this suite that the key store's DOOR opens and did not
//     seal itself. Every other test of the door seals and opens with the same code, and the fixed blocks the two
//     hosts share are opened below the door (session.ts `openBytes`; cli-login/terminal-secret.test.ts). FAULT
//     CAUGHT (planted, seen to fail in the four cases here that open the block and in no other test of the suite,
//     then removed): the door handing on the app where the name goes and the name where the app goes, in sealing and
//     in opening alike;
//   - THE ROAD OF A DOOR that makes a request out of another protocol's text (`toWire`, the vault, `fromWire`)
//     answers the record's own text, member for member;
//   - a public key is taken in every form the tree writes one.
import { readFileSync } from "node:fs";

import { p256 } from "@noble/curves/p256";
import { secp256k1 } from "@noble/curves/secp256k1";
import { bytesToHex, concatBytes, hexToBytes } from "@noble/hashes/utils";
import { afterAll, beforeAll, describe, expect, it, vi } from "vitest";

import { fakeIndexedDBOver } from "./browser.testkit";
import { accountNumber } from "./derive";
import { type PrivateKey, publicSpki, signedBy, toPkcs8 } from "./keystore-codec";
import { KEY_LENGTHS, MOST_CHILD, fromWire, toWire } from "./keystore-wire";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { VaultEnvelope } from "./sealed-data";
import { openVault } from "./vault.testkit";

type Signed = { publicKey: string; digest: string; signature: string };
const record = JSON.parse(readFileSync(new URL("./fixtures/ks-text-form-record.json", import.meta.url), "utf8")) as {
    sign: Record<"k1" | "r1", Signed>;
    roots: { enc: string; sig: string };
    accountKeys: { firstContact: string };
    appPub: { key: string };
    appXpub: { key: string };
    appPublic: { enc: string; sig: string };
    childPublic: { child7: string; childMost: string };
    appSign: { digest: string; signature: string };
    seal: { data: string; sealed: string };
};

const CHAIN = new Uint8Array(32).fill(7);
const hex = bytesToHex;
const bytes = hexToBytes;
/** The context the recorded signature of the app's key is bound to. */
const CONTEXT = hex(new TextEncoder().encode("note/1"));
/** The signing keys the record was made with, one on each curve: made up, and kept by no one. */
const KEYS: Record<"k1" | "r1", PrivateKey> = {
    k1: { curve: "k1", secret: new Uint8Array(32).fill(0x11) },
    r1: { curve: "r1", secret: new Uint8Array(32).fill(0x12) },
};
const pemOf = (key: PrivateKey) => `-----BEGIN PRIVATE KEY-----\n${Buffer.from(toPkcs8(key)).toString("base64")}\n-----END PRIVATE KEY-----\n`;
/** `value` as an array that is a window onto a larger buffer, other bytes before it and after. */
const cutOut = (value: Uint8Array): Uint8Array => {
    const whole = new Uint8Array(value.length + 48).fill(0xa5);
    whole.set(value, 32);
    return whole.subarray(32, 32 + value.length);
};

/**
 * The vault's own page in a browser that kept nothing: bob's vault is made with the tests' passkey, and the two keys
 * are handed in as the plugins hand a key in. What is asked: the key store's door, as Supervisor's `host` reaches it.
 */
let ask: (request: Record<string, unknown>) => Promise<unknown>;
beforeAll(async () => {
    vi.resetModules();
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(hex(CHAIN))));
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    vi.stubGlobal("indexedDB", fakeIndexedDBOver(new Map()));
    const session = await import("./session");
    const store = await import("./store");
    const { answer } = await import("./answer");
    const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x2a));
    const n = accountNumber("bob");
    await openVault(session, store, "bob", vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(0x2a), { derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
    ask = (request) => answer("host", "host", request as never);
    for (const key of Object.values(KEYS)) await ask({ op: "ks/import", privateKey: pemOf(key) });
});
afterAll(() => vi.unstubAllGlobals());

const SEALED = { account: "bob", app: "notes", name: "settings" };
/** The recorded block's nonce and ciphertext (it is JSON text, each in hex), packed as the one record a sealed block is. */
const packed = (recorded: string): Uint8Array => {
    const said = JSON.parse(new TextDecoder().decode(bytes(recorded))) as { nonce: string; data: string };
    return VaultEnvelope.encodeChecked({ version: 1, nonce: bytes(said.nonce), ciphertext: bytes(said.data) });
};

describe("ASKED WITH BYTES, the key store answers the bytes of the record", () => {
    it.each(["k1", "r1"] as const)("`ks/sign`, %s: the recorded digest is signed to THE RECORDED SIGNATURE; that signature and the one answered are the key's over the digest", async (curve) => {
        const key = KEYS[curve];
        const recorded = record.sign[curve];
        // (The record is of this key.)
        expect(recorded.publicKey).toBe(hex(publicSpki(key)));
        const said = (await ask({ op: "ks/sign", digest: bytes(recorded.digest), publicKey: publicSpki(key) })) as { signature: Uint8Array };
        expect(signedBy(key, bytes(recorded.digest), said.signature)).toBe(true);
        expect(signedBy(key, bytes(recorded.digest), bytes(recorded.signature))).toBe(true);
        expect(said).toEqual({ signature: bytes(recorded.signature) });
    });

    it("`ks/open`: the recorded nonce and ciphertext, packed as the record, open to the recorded data; `ks/seal`: what is sealed now opens again", async () => {
        const data = bytes(record.seal.data);
        expect(await ask({ op: "ks/open", ...SEALED, sealed: packed(record.seal.sealed) })).toEqual({ data });
        const again = (await ask({ op: "ks/seal", ...SEALED, data })) as { sealed: Uint8Array };
        expect(hex(again.sealed)).not.toBe(hex(packed(record.seal.sealed)));
        expect(await ask({ op: "ks/open", ...SEALED, sealed: again.sealed })).toEqual({ data });
    });

    it("`ks/open`: THE RECORDED BLOCK AS IT IS, JSON text, is refused as no sealed data, and the vault goes on answering", async () => {
        await expect(ask({ op: "ks/open", ...SEALED, sealed: bytes(record.seal.sealed) })).rejects.toMatchObject({ code: "invalid-input", message: "That is not sealed data of this vault's." });
        expect(await ask({ op: "ks/open", ...SEALED, sealed: packed(record.seal.sealed) })).toEqual({ data: bytes(record.seal.data) });
    });

    it("the account's roots and first-contact key, the app's keys, anybody's keys in an app, a child's key (7, and 2^64 - 1), the app's signature", async () => {
        const roots = { enc: bytes(record.roots.enc), sig: bytes(record.roots.sig) };
        expect(await ask({ op: "ks/roots", account: "bob" })).toEqual(roots);
        expect(await ask({ op: "ks/account-keys", account: "bob" })).toEqual({ firstContact: bytes(record.accountKeys.firstContact) });
        expect(await ask({ op: "ks/app-pub", account: "bob", app: "chat", label: "enc" })).toEqual({ key: bytes(record.appPub.key) });
        const xpub = bytes(record.appXpub.key);
        expect(await ask({ op: "ks/app-xpub", account: "bob", app: "chat", label: "in" })).toEqual({ key: xpub });
        expect(await ask({ op: "ks/app-public", account: "bob", app: "notes", roots })).toEqual({ enc: bytes(record.appPublic.enc), sig: bytes(record.appPublic.sig) });
        expect(await ask({ op: "ks/child-public", xpub, child: 7n })).toEqual({ key: bytes(record.childPublic.child7) });
        expect(await ask({ op: "ks/child-public", xpub, child: MOST_CHILD })).toEqual({ key: bytes(record.childPublic.childMost) });
        expect(await ask({ op: "ks/app-sign", account: "bob", app: "notes", items: [{ digest: bytes(record.appSign.digest), context: bytes(CONTEXT) }] })).toEqual({ signatures: [bytes(record.appSign.signature)] });
    });

    it("AN ARRAY THAT IS A WINDOW ONTO A LARGER BUFFER is read by its own bytes: the digest, the key and the sealed block, each cut out of a buffer that holds other bytes, are answered the same", async () => {
        const recorded = record.sign.k1;
        expect(await ask({ op: "ks/sign", digest: cutOut(bytes(recorded.digest)), publicKey: cutOut(publicSpki(KEYS.k1)) })).toEqual({ signature: bytes(recorded.signature) });
        expect(await ask({ op: "ks/open", ...SEALED, sealed: cutOut(packed(record.seal.sealed)) })).toEqual({ data: bytes(record.seal.data) });
    });
});

describe("THE ROAD OF A DOOR THAT HAS ANOTHER PROTOCOL'S TEXT (`toWire`, the vault, `fromWire`): the record's own text, member for member", () => {
    const road = async (request: Record<string, unknown>) => fromWire(request, await ask(toWire(request)));

    it("each recorded request, written as the text it was, is answered the text that was recorded", async () => {
        for (const curve of ["k1", "r1"] as const) {
            const { publicKey, digest, signature } = record.sign[curve];
            expect(await road({ op: "ks/sign", digest, publicKey }), curve).toEqual({ signature });
        }
        expect(await road({ op: "ks/roots", account: "bob" })).toEqual(record.roots);
        expect(await road({ op: "ks/account-keys", account: "bob" })).toEqual(record.accountKeys);
        expect(await road({ op: "ks/app-pub", account: "bob", app: "chat", label: "enc" })).toEqual(record.appPub);
        expect(await road({ op: "ks/app-xpub", account: "bob", app: "chat", label: "in" })).toEqual(record.appXpub);
        expect(await road({ op: "ks/app-public", account: "bob", app: "notes", roots: record.roots })).toEqual(record.appPublic);
        expect(await road({ op: "ks/child-public", xpub: record.appXpub.key, child: "7" })).toEqual({ key: record.childPublic.child7 });
        expect(await road({ op: "ks/child-public", xpub: record.appXpub.key, child: "18446744073709551615" })).toEqual({ key: record.childPublic.childMost });
        expect(await road({ op: "ks/app-sign", account: "bob", app: "notes", items: [{ digest: record.appSign.digest, context: CONTEXT }] })).toEqual({ signatures: [record.appSign.signature] });
        // (The sealed block goes in as the record packs the recorded nonce and ciphertext, in hex; the answer is the recorded text.)
        expect(await road({ op: "ks/open", ...SEALED, sealed: hex(packed(record.seal.sealed)) })).toEqual({ data: record.seal.data });
    });
});

// The tree writes a public key as DER SubjectPublicKeyInfo in four forms: on each of the two curves, the point whole
// (keystore-codec.ts `publicSpki`) or compressed (the common library's key-conversions.ts `publicKeyPairToDER`, which
// begins one with the bytes written below).
describe("A PUBLIC KEY IN EVERY FORM THE TREE WRITES ONE: `ks/sign` signs with the key kept under it", () => {
    const COMPRESSED = { k1: "3036301006072a8648ce3d020106052b8104000a032200", r1: "3039301306072a8648ce3d020106082a8648ce3d030107032200" };
    const point = { k1: secp256k1.getPublicKey(KEYS.k1.secret, true), r1: p256.getPublicKey(KEYS.r1.secret, true) };
    const FORMS: [string, "k1" | "r1", Uint8Array][] = [
        ["secp256k1, the point compressed", "k1", concatBytes(bytes(COMPRESSED.k1), point.k1)],
        ["P-256, the point compressed", "r1", concatBytes(bytes(COMPRESSED.r1), point.r1)],
        ["secp256k1, the point whole", "k1", publicSpki(KEYS.k1)],
        ["P-256, the point whole", "r1", publicSpki(KEYS.r1)],
    ];

    it("the four forms are of the four sizes a public key is taken in", () => {
        expect(FORMS.map(([, , der]) => der.length)).toEqual([...KEY_LENGTHS]);
    });

    it.each(FORMS)("%s", async (_form, curve, der) => {
        const recorded = record.sign[curve];
        expect(await ask({ op: "ks/sign", digest: bytes(recorded.digest), publicKey: der })).toEqual({ signature: bytes(recorded.signature) });
    });
});

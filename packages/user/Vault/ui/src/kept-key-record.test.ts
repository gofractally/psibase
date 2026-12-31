// @vitest-environment node
// A KEPT KEY'S PLAIN DATA IS ONE PACKED RECORD, AND A RECORD THAT DOES NOT OPEN IS NOT A KEY (keystore.ts `seal`,
// `unseal`, `opened`).
//
// The store is the real one over a stand-in for the browser's database (browser.testkit.ts), and keys are kept and
// read by the real functions. The two signing keys are made up for tests, one on each curve: the ones
// fixtures/ks-text-form-record.json holds signatures of (signing is by rule, RFC 6979: one key and one digest have
// one signature). Held here:
//
//   - KEPT AND READ AGAIN, a key signs the recorded digest to the recorded signature: each way a key is kept, each
//     of the three readers of a kept record, each curve;
//   - THE FORM, FROM OUTSIDE: a record this test seals itself, with the format library's types and under the label
//     that names the form, is a key the store signs with;
//   - A RECORD THAT DOES NOT OPEN (another label, another key, a changed byte, plain data that is not the record) IS
//     REMOVED as it is read, and the reader answers what it answers where no key is kept;
//   - A STORE THAT FAILS removes nothing: the failure is the call's.
import { readFileSync } from "node:fs";

import { bytesToHex, concatBytes, hexToBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { fixedBytes, record as packedRecord, u8 } from "../../../../../external/psio/js/src/types";
import { fakeIndexedDBOver } from "./browser.testkit";
import { accountNumber } from "./derive";
import { type PrivateKey, idOfPrivate, publicSpki, toPkcs8 } from "./keystore-codec";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "./passkey/account-keys";
import { openVault } from "./vault.testkit";

type Curve = "k1" | "r1";
const recorded = (
    JSON.parse(readFileSync(new URL("./fixtures/ks-text-form-record.json", import.meta.url), "utf8")) as {
        sign: Record<Curve, { publicKey: string; digest: string; signature: string }>;
    }
).sign;

const CHAIN = new Uint8Array(32).fill(7);
const hex = bytesToHex;
const bytes = hexToBytes;
/** The secrets of the two signing keys the record was made with: made up, and kept by no one. */
const SECRETS: Record<Curve, number> = { k1: 0x11, r1: 0x12 };
/** One of them, in an array of its own. */
const keyOf = (curve: Curve): PrivateKey => ({ curve, secret: new Uint8Array(32).fill(SECRETS[curve]) });
const pemOf = (key: PrivateKey) => `-----BEGIN PRIVATE KEY-----\n${Buffer.from(toPkcs8(key)).toString("base64")}\n-----END PRIVATE KEY-----\n`;
/** The id a key's record is kept under. */
const idOf = (curve: Curve) => `key:${idOfPrivate(keyOf(curve))}`;
const signatureOf = (curve: Curve) => bytes(recorded[curve].signature);

const STORE_FAILED = "UnknownError: the store cannot be reached";

let rows: Map<string, unknown>;
/** The id of the row whose reading fails as the store's own failure; none: every read answers. */
let failsAt: string | undefined;
let keystore: typeof import("./keystore");
let answer: typeof import("./answer").answer;
/** A document of the vault's over `rows`, its modules loaded anew. `own`: the vault's own page; not: a frame of the vault's whose storage the browser keeps apart. */
const load = async (own: boolean) => {
    vi.resetModules();
    const w: Record<string, unknown> = {};
    w.top = own ? w : {};
    vi.stubGlobal("window", w);
    keystore = await import("./keystore");
    answer = (await import("./answer")).answer;
};
beforeEach(async () => {
    rows = new Map();
    failsAt = undefined;
    vi.stubGlobal(
        "indexedDB",
        fakeIndexedDBOver(rows, (id) => {
            if (id === failsAt) throw new Error(STORE_FAILED);
        }),
    );
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(hex(CHAIN))));
    await load(true);
});
afterEach(() => vi.unstubAllGlobals());

/** How `run` ended: what it answered, or the code, the words and the detail it was refused with. */
const ending = (run: Promise<unknown>) =>
    run.then(
        (answered) => ({ answered }),
        (e: { code?: unknown; message?: unknown; detail?: unknown }) => ({ code: e.code, message: e.message, detail: e.detail }),
    );
/** The recorded digest signed by the key store, asked as Supervisor's `host` asks it (`ks/sign`); `epochs`: where the frame's storage is kept apart. */
const signed = (curve: Curve, epochs?: Record<string, number>) => ending(answer("host", "host", { op: "ks/sign", digest: bytes(recorded[curve].digest), publicKey: publicSpki(keyOf(curve)) } as never, epochs));

const V1 = "psibase/vault/keystore/v1";
const V2 = "psibase/vault/keystore/v2";
/** `plain`, sealed for the record `id` under `key` and bound to `label` and the id. */
const sealedAs = async (key: CryptoKey, label: string, id: string, plain: Uint8Array) => {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: new TextEncoder().encode(`${label}\n${id}`) }, key, plain as BufferSource));
    return { iv, data };
};
/** The plain data of THE FORM THE LABEL `v1` NAMES: JSON text, the curve by its name and the secret as hex. */
const textForm = (key: PrivateKey) => new TextEncoder().encode(JSON.stringify({ curve: key.curve, secret: hex(key.secret) }));
/** The plain data of the form the label `v2` names, made by the format library's types: the curve as a number, the secret as 32 bytes. */
const Packed = packedRecord("KeptKey", { curve: u8, secret: fixedBytes(32) }, { fixed: true });
const packedForm = (curve: number, secret: Uint8Array) => Packed.encodeChecked({ curve, secret });
/** A key that seals and opens, which the browser will not export: as the origin's own and a record's own are. */
const sealingKey = () => crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, ["encrypt", "decrypt"]);
/** This origin's own key for what is handed in, placed in the storage as the key store keeps it. */
const originKey = async () => {
    const key = await sealingKey();
    rows.set("keystore-key", { id: "keystore-key", key });
    return key;
};

describe("KEPT AND READ AGAIN, a key signs the recorded digest to THE RECORDED SIGNATURE", () => {
    describe.each(["k1", "r1"] as const)("%s", (curve) => {
        it("a key that was handed in (`keepGivenKey`)", async () => {
            await keystore.keepGivenKey(pemOf(keyOf(curve)));
            expect(await signed(curve)).toEqual({ answered: { signature: signatureOf(curve) } });
        });

        it("a key that was brought in for an account (`keepBroughtKey`)", async () => {
            await keystore.keepBroughtKey("bob", pemOf(keyOf(curve)), 3);
            expect(await signed(curve)).toEqual({ answered: { signature: signatureOf(curve) } });
        });

        it("an account's own key (`keepAccountKey`), by each of the three readers: `ks/sign`, the statement's signer (`signAsAccount`), and the one that reads it out for a frame of the vault's (`signingKeyForGrant`)", async () => {
            await keystore.keepAccountKey("bob", keyOf(curve), 3);
            expect({
                signed: await signed(curve),
                stated: await keystore.signAsAccount("bob", bytes(recorded[curve].digest)),
                readOut: await keystore.signingKeyForGrant("bob", { bob: 3 }),
            }).toEqual({
                signed: { answered: { signature: signatureOf(curve) } },
                stated: signatureOf(curve),
                readOut: { key: keyOf(curve), keptAt: 3 },
            });
        });
    });
});

describe("THE FORM, FROM OUTSIDE: the label `psibase/vault/keystore/v2` and the record's id bind the sealing, and the plain data is the packed record", () => {
    it.each([
        ["k1", 1],
        ["r1", 2],
    ] as const)("a record sealed here under the origin's key, the curve %s written as %i, is a key the store signs with", async (curve, number) => {
        const id = idOf(curve);
        rows.set(id, { id, ...(await sealedAs(await originKey(), V2, id, packedForm(number, keyOf(curve).secret))) });
        expect(await signed(curve)).toEqual({ answered: { signature: signatureOf(curve) } });
    });
});

describe("A RECORD THAT DOES NOT OPEN IS NOT A KEY: it is removed as it is read, and the answer is the one for a key that is not kept", () => {
    const id = idOf("k1");
    const secret = keyOf("k1").secret;
    /** Records under the k1 key's id that do not open, each by what makes it so: sealed under `origin`, the origin's own key, or not. */
    const NOT_OPENING: [string, (origin: CryptoKey) => Promise<{ iv: Uint8Array; data: Uint8Array }>][] = [
        ["the form the label `v1` names: JSON text with the secret as hex, bound to that label", async (origin) => sealedAs(origin, V1, id, textForm(keyOf("k1")))],
        ["that JSON text under this form's label", async (origin) => sealedAs(origin, V2, id, textForm(keyOf("k1")))],
        ["the packed record with a byte after it", async (origin) => sealedAs(origin, V2, id, concatBytes(packedForm(1, secret), Uint8Array.of(0)))],
        ["the packed record cut short by a byte", async (origin) => sealedAs(origin, V2, id, packedForm(1, secret).subarray(0, -1))],
        ["a curve's number the vault does not know (3)", async (origin) => sealedAs(origin, V2, id, packedForm(3, secret))],
        ["this form, sealed under another key than the origin's", async () => sealedAs(await sealingKey(), V2, id, packedForm(1, secret))],
        ["this form, sealed for another record's id", async (origin) => sealedAs(origin, V2, idOf("r1"), packedForm(1, secret))],
        [
            "this form, one byte of the sealed data changed since",
            async (origin) => {
                const sealed = await sealedAs(origin, V2, id, packedForm(1, secret));
                sealed.data[0] ^= 1;
                return sealed;
            },
        ],
    ];

    it.each(NOT_OPENING)("`ks/sign`, %s: answered as for a key that was never kept, and the record is gone", async (_what, sealed) => {
        const origin = await originKey();
        const neverKept = await signed("k1");
        rows.set(id, { id, ...(await sealed(origin)) });
        expect({ said: await signed("k1"), kept: rows.has(id) }).toEqual({ said: neverKept, kept: false });
        // (What a key that was never kept is answered: the code that has the caller ask for the key again, and no more than the public key's name.)
        expect(neverKept).toEqual({ code: "no-key", message: `no key is kept for the public key ${idOfPrivate(keyOf("k1"))}`, detail: { publicKey: idOfPrivate(keyOf("k1")) } });
    });

    /** An account's own record under the k1 key's id, in the form the label `v1` names: bob's, on this chain, at epoch 3, sealed under a key of the record's own. */
    const ownInTextForm = async () => {
        const key = await sealingKey();
        rows.set(id, { id, account: "bob", chain: hex(CHAIN), key, epoch: 3, ...(await sealedAs(key, V1, id, textForm(keyOf("k1")))) });
    };

    it("the statement's signer (`signAsAccount`), an account's own record in the form the label `v1` names: nothing, as where no key is kept for the account, and the record is gone", async () => {
        await ownInTextForm();
        expect({ said: await ending(keystore.signAsAccount("bob", bytes(recorded.k1.digest))), kept: rows.has(id) }).toEqual({ said: { answered: undefined }, kept: false });
    });

    it("the one that reads a key out for a frame of the vault's (`signingKeyForGrant`), the same record: nothing, and the record is gone", async () => {
        await ownInTextForm();
        expect({ said: await ending(keystore.signingKeyForGrant("bob", { bob: 3 })), kept: rows.has(id) }).toEqual({ said: { answered: undefined }, kept: false });
    });

    it("WHILE THE ACCOUNT'S VAULT IS LOCKED BY ITS HOLDER, NO RECORD OF ITS IS OPENED: `ks/sign` is answered `locked` as for any key of that vault, and the record stays for the passkey's unlock to write over", async () => {
        const [session, store] = [await import("./session"), await import("./store")];
        const root = rootFrom(CHAIN, new Uint8Array(64).fill(0x2a));
        const n = accountNumber("bob");
        await openVault(session, store, "bob", vaultWrapKey(CHAIN, root, n), new Uint8Array(16).fill(0x2a), { derived: vaultSecretOf(CHAIN, root, n), foundOwn: true });
        await store.lock(store.vaultId(hex(CHAIN), "bob"));
        await ownInTextForm();
        expect({ said: await signed("k1"), kept: rows.has(id) }).toEqual({
            said: { code: "locked", message: "bob's vault is locked. Its passkey unlocks it.", detail: { account: "bob" } },
            kept: true,
        });
    });

    it("IN A FRAME WHOSE STORAGE IS KEPT APART, with a grant that stands for the same key: the record is gone and THE GRANT'S KEY SIGNS, as where no record is kept there", async () => {
        await load(false);
        await (await import("./enter/kept")).keepGrant({
            chainId: CHAIN,
            account: "bob",
            app: "notes",
            epoch: 3,
            time: 1_800_000_000,
            partitionSecret: new Uint8Array(32).fill(1),
            signingKey: keyOf("k1"),
            serviceSecret: new Uint8Array(32).fill(2),
            settingsKey: new Uint8Array(32).fill(3),
            imported: {},
            erasable: {},
        });
        rows.set(id, { id, ...(await sealedAs(await originKey(), V1, id, textForm(keyOf("k1")))) });
        expect({ said: await signed("k1", { bob: 3 }), kept: rows.has(id) }).toEqual({ said: { answered: { signature: signatureOf("k1") } }, kept: false });
    });
});

describe("A STORE THAT CANNOT BE REACHED REMOVES NOTHING", () => {
    it("the origin's key cannot be read: the call fails with the store's own failure, the record stays, and it signs once the store answers again", async () => {
        const id = idOf("k1");
        await keystore.keepGivenKey(pemOf(keyOf("k1")));
        failsAt = "keystore-key";
        const said = await signed("k1");
        const kept = rows.has(id);
        failsAt = undefined;
        expect({ said, kept, after: await signed("k1") }).toEqual({
            said: { code: undefined, message: STORE_FAILED, detail: undefined },
            kept: true,
            after: { answered: { signature: signatureOf("k1") } },
        });
    });
});

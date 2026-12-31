// @vitest-environment node
// A KEPT KEY'S PLAIN DATA IS ONE PACKED RECORD, AND WHAT A RECORD SAYS AT ITS OPENING DECIDES WHAT BECOMES OF IT
// (keystore.ts `seal`, `unseal`, `opened`).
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
//   - A RECORD THAT SAYS ITSELF THAT IT IS NO KEY IS REMOVED as it is read, and the reader answers what it answers
//     where no key is kept: one the browser refuses to open (another label, another key, another record's id, a
//     changed byte), and one that opens and whose plain data the format's reader refuses;
//   - A RECORD OF A CURVE THIS BUILD DOES NOT KNOW STAYS IN THE STORE, and each reader answers as where no key is kept;
//   - WHATEVER ELSE IS THROWN AT THE OPENING IS THE CALL'S OWN FAILURE, and nothing is removed: another error of the
//     browser's `decrypt`, another error of the format's reader, a store that cannot be reached;
//   - WHERE THE VAULT IS HANDED THE SECRET ITSELF, WHAT IT KEEPS IS SEALED FROM THAT SECRET (`keepGivenKey`,
//     `keepBroughtKey`): kept over a record, whether or not that record opens, the key signs at once, and the record
//     keeps what else it says. An account's own record is SEALED ANEW also where it opens (another nonce, other
//     sealed data), UNDER THE KEY IT HAD: what was sealed before opens under the record's key afterwards, and the
//     record does not open under this origin's key;
//   - A KEEP WRITES A RECORD ONLY WHERE THE ONE UNDER THE KEY'S ID IS STILL THE ONE IT READ (`keepSealed`,
//     `keepAccountKey`, `dropBroughtKey`): the record is removed, written or sealed anew while the keep is at work,
//     and what is under the id afterwards is what that other left.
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
/** Told the id of each row as it is about to be read. */
let onRead: ((id: string) => void) | undefined;
let keystore: typeof import("./keystore");
let store: typeof import("./store");
let answer: typeof import("./answer").answer;
/** A document of the vault's over `rows`, its modules loaded anew. `own`: the vault's own page; not: a frame of the vault's whose storage the browser keeps apart. */
const load = async (own: boolean) => {
    vi.resetModules();
    const w: Record<string, unknown> = {};
    w.top = own ? w : {};
    vi.stubGlobal("window", w);
    keystore = await import("./keystore");
    store = await import("./store");
    answer = (await import("./answer")).answer;
};
beforeEach(async () => {
    rows = new Map();
    failsAt = undefined;
    onRead = undefined;
    vi.stubGlobal(
        "indexedDB",
        fakeIndexedDBOver(rows, (id) => {
            if (id === failsAt) throw new Error(STORE_FAILED);
            onRead?.(id);
        }),
    );
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(hex(CHAIN))));
    await load(true);
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** How `run` ended: what it answered, or the code, the words and the detail it was refused with. */
const ending = (run: Promise<unknown>) =>
    run.then(
        (answered) => ({ answered }),
        (e: { code?: unknown; message?: unknown; detail?: unknown }) => ({ code: e.code, message: e.message, detail: e.detail }),
    );
/** The recorded digest asked to be signed by the key store, as Supervisor's `host` asks it (`ks/sign`); `epochs`: where the frame's storage is kept apart. */
const asked = (curve: Curve, epochs?: Record<string, number>) => answer("host", "host", { op: "ks/sign", digest: bytes(recorded[curve].digest), publicKey: publicSpki(keyOf(curve)) } as never, epochs);
/** And how that ended. */
const signed = (curve: Curve, epochs?: Record<string, number>) => ending(asked(curve, epochs));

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
        const at = idOf(curve);
        rows.set(at, { id: at, ...(await sealedAs(await originKey(), V2, at, packedForm(number, keyOf(curve).secret))) });
        expect(await signed(curve)).toEqual({ answered: { signature: signatureOf(curve) } });
    });
});

/** The id of the k1 key's record, and that key's secret. */
const id = idOf("k1");
const secret = keyOf("k1").secret;
/** What `ks/sign` is answered for the k1 key WHERE NO KEY IS KEPT: the code that has the caller ask for the key again, and no more than the public key's name. */
const NO_KEY = { code: "no-key", message: `no key is kept for the public key ${idOfPrivate(keyOf("k1"))}`, detail: { publicKey: idOfPrivate(keyOf("k1")) } };
/** An account's own record under the k1 key's id, placed in the storage: bob's, on this chain, at epoch 3, `plain` sealed under a key of the record's own and bound to `label`. */
const ownRecord = async (label: string, plain: Uint8Array) => {
    const key = await sealingKey();
    const placed = { id, account: "bob", chain: hex(CHAIN), key, epoch: 3, ...(await sealedAs(key, label, id, plain)) };
    rows.set(id, placed);
    return placed;
};

it("WHERE NO KEY IS KEPT, `ks/sign` is answered `no-key` with the public key's name and no more: the answer the cases below hold a record's to", async () => {
    expect(await signed("k1")).toEqual(NO_KEY);
});

describe("A RECORD THAT SAYS ITSELF THAT IT IS NO KEY is removed as it is read, and the answer is the one for a key that is not kept", () => {
    type Sealing = (origin: CryptoKey) => Promise<{ iv: Uint8Array; data: Uint8Array }>;
    /** Records under the k1 key's id THE BROWSER REFUSES TO OPEN, each by what makes it so: sealed under `origin`, the origin's own key, or not. */
    const BROWSER_REFUSES: [string, Sealing][] = [
        ["the form the label `v1` names: JSON text with the secret as hex, bound to that label", async (origin) => sealedAs(origin, V1, id, textForm(keyOf("k1")))],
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
    /** Records that open, sealed under the origin's key and this form's label, WHOSE PLAIN DATA THE FORMAT'S READER REFUSES. */
    const READER_REFUSES: [string, Sealing][] = [
        ["JSON text with the secret as hex", async (origin) => sealedAs(origin, V2, id, textForm(keyOf("k1")))],
        ["the packed record with a byte after it", async (origin) => sealedAs(origin, V2, id, concatBytes(packedForm(1, secret), Uint8Array.of(0)))],
        ["the packed record cut short by a byte", async (origin) => sealedAs(origin, V2, id, packedForm(1, secret).subarray(0, -1))],
    ];
    /** `ks/sign` for the k1 key over the record `sealed` makes, and whether the record is there afterwards. */
    const signedOver = async (sealed: Sealing) => {
        rows.set(id, { id, ...(await sealed(await originKey())) });
        return { said: await signed("k1"), kept: rows.has(id) };
    };

    it.each(BROWSER_REFUSES)("`ks/sign`, THE BROWSER REFUSES TO OPEN IT, %s: answered as where no key is kept, and the record is gone", async (_what, sealed) => {
        expect(await signedOver(sealed)).toEqual({ said: NO_KEY, kept: false });
    });

    it.each(READER_REFUSES)("`ks/sign`, THE FORMAT'S READER REFUSES ITS PLAIN DATA, %s: answered as where no key is kept, and the record is gone", async (_what, sealed) => {
        expect(await signedOver(sealed)).toEqual({ said: NO_KEY, kept: false });
    });

    /** An account's own record in the form the label `v1` names. */
    const ownInTextForm = () => ownRecord(V1, textForm(keyOf("k1")));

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

    /** `other` is done, whole, WHILE THE NEXT RECORD IS BEING OPENED: the browser's opening waits for it, and then answers as it does. */
    const whileOpening = (other: () => Promise<unknown>) => {
        const open = crypto.subtle.decrypt.bind(crypto.subtle);
        vi.spyOn(crypto.subtle, "decrypt").mockImplementationOnce(async (...handed) => {
            await other();
            return open(...handed);
        });
    };

    it("REMOVED ONLY WHERE IT IS STILL THE ONE THAT DID NOT OPEN: the same key is kept under the id (`keepGivenKey`) while the record in the form the label `v1` names is being opened. This `ks/sign` is answered as where no key is kept, by the record it read; the record that was kept meanwhile is the very row afterwards, and the next `ks/sign` signs", async () => {
        rows.set(id, { id, ...(await sealedAs(await originKey(), V1, id, textForm(keyOf("k1")))) });
        let written: unknown;
        whileOpening(async () => {
            await keystore.keepGivenKey(pemOf(keyOf("k1")));
            written = rows.get(id);
        });
        expect({ said: await signed("k1"), same: written !== undefined && rows.get(id) === written, after: await signed("k1") }).toEqual({ said: NO_KEY, same: true, after: { answered: { signature: signatureOf("k1") } } });
    });

    it("AND WHERE NOTHING IS UNDER THE ID ANY MORE (the record was removed while it was being opened): answered as where no key is kept, and nothing is thrown", async () => {
        rows.set(id, { id, ...(await sealedAs(await originKey(), V1, id, textForm(keyOf("k1")))) });
        whileOpening(() => store.deleteRecord(id));
        expect({ said: await signed("k1"), kept: rows.has(id) }).toEqual({ said: NO_KEY, kept: false });
    });
});

describe("A RECORD THAT OPENS AND READS, OF A CURVE THIS BUILD DOES NOT KNOW (the number 3), STAYS IN THE STORE, and each reader answers as where no key is kept", () => {
    const unknownCurve = () => packedForm(3, secret);

    it("`ks/sign`: answered as where no key is kept, and the record is still there, unchanged", async () => {
        const placed = { id, ...(await sealedAs(await originKey(), V2, id, unknownCurve())) };
        rows.set(id, placed);
        expect({ said: await signed("k1"), left: rows.get(id) }).toEqual({ said: NO_KEY, left: placed });
    });

    it("the statement's signer (`signAsAccount`), an account's own record: nothing, and the record is still there, unchanged", async () => {
        const placed = await ownRecord(V2, unknownCurve());
        expect({ said: await ending(keystore.signAsAccount("bob", bytes(recorded.k1.digest))), left: rows.get(id) }).toEqual({ said: { answered: undefined }, left: placed });
    });

    it("the one that reads a key out for a frame of the vault's (`signingKeyForGrant`), the same record: nothing, and the record is still there, unchanged", async () => {
        const placed = await ownRecord(V2, unknownCurve());
        expect({ said: await ending(keystore.signingKeyForGrant("bob", { bob: 3 })), left: rows.get(id) }).toEqual({ said: { answered: undefined }, left: placed });
    });
});

describe("WHATEVER ELSE IS THROWN AT THE OPENING IS THE CALL'S OWN FAILURE: it goes up as it is, nothing is removed, and the key signs once the fault is gone", () => {
    /** The very thing `run` was refused with; nothing where it answered. */
    const thrownBy = (run: Promise<unknown>) =>
        run.then(
            () => undefined,
            (e: unknown) => e,
        );
    /** `ks/sign` for the k1 key, kept a moment ago, while `fault` is thrown once at the opening: whether what went up is `fault` itself, whether the record is there, and the next `ks/sign`. */
    const signedThrough = async (fault: unknown) => {
        const thrown = await thrownBy(asked("k1"));
        return { wentUp: thrown === fault, kept: rows.has(id), after: await signed("k1") };
    };
    const UNTOUCHED = { wentUp: true, kept: true, after: { answered: { signature: signatureOf("k1") } } };

    it("the browser's `decrypt` fails with another error than its refusal to open (an `InvalidAccessError`)", async () => {
        await keystore.keepGivenKey(pemOf(keyOf("k1")));
        const fault = new DOMException("the key is not one for this", "InvalidAccessError");
        vi.spyOn(crypto.subtle, "decrypt").mockRejectedValueOnce(fault);
        expect(await signedThrough(fault)).toEqual(UNTOUCHED);
    });

    it("the format's reader fails with another error than its refusal of the bytes (a `PsszError` of the kind `internal`)", async () => {
        await keystore.keepGivenKey(pemOf(keyOf("k1")));
        // (The library as the key store holds it now: the modules were loaded anew for this test.)
        const [{ TypeDef }, { PsszError }] = [await import("../../../../../external/psio/js/src/types"), await import("../../../../../external/psio/js/src/pssz")];
        const fault = new PsszError("internal", "TypeError: the reader itself failed");
        vi.spyOn(TypeDef.prototype, "decode").mockImplementationOnce(() => {
            throw fault;
        });
        expect(await signedThrough(fault)).toEqual(UNTOUCHED);
    });
});

describe("WHERE THE VAULT IS HANDED THE SECRET ITSELF, WHAT IT KEEPS IS SEALED FROM THAT SECRET: the next `ks/sign` signs, and the record keeps what else it says", () => {
    const pem = pemOf(keyOf("k1"));
    const SIGNS = { answered: { signature: signatureOf("k1") } };
    /** A record's sealing: the key of the record's own, its nonce and its sealed data. */
    type Sealed = { key?: CryptoKey; iv: Uint8Array; data: Uint8Array };
    /** A record as it was before a keep: its sealing, the label that names its form, and the plain data it holds. */
    type Before = { sealed: Sealed; label: string; plain: Uint8Array };
    /** Whether `sealed` opens under `key`, bound to `label` and the k1 key's id, TO `plain`: it does, it opens to other data (`false`), or the name of the browser's refusal. */
    const opensTo = (plain: Uint8Array, key: CryptoKey, sealed: Sealed, label: string) =>
        crypto.subtle.decrypt({ name: "AES-GCM", iv: sealed.iv as BufferSource, additionalData: new TextEncoder().encode(`${label}\n${id}`) }, key, sealed.data as BufferSource).then(
            (opened) => hex(new Uint8Array(opened)) === hex(plain),
            (e: { name?: unknown }) => e.name,
        );
    /** This origin's own key, in the storage before each case: no record below is sealed under it. */
    let origin: CryptoKey;
    beforeEach(async () => void (origin = await originKey()));
    /**
     * THE K1 KEY'S RECORD AFTER A KEEP, against the record as it was before (`was`): what it says besides its sealed
     * data; HOW IT IS SEALED; and what `ks/sign` is answered next. How it is sealed: whether its nonce and its sealed
     * data are others than before; whether it opens to the packed record under ITS OWN KEY; whether the sealed data of
     * before opens under that key to what it held (it does: the record's key is the one the record had); and whether
     * the record opens under this origin's key.
     */
    const afterwards = async (was: Before) => {
        const { iv, data, ...members } = rows.get(id) as Sealed & Record<string, unknown>;
        const packed = packedForm(1, secret);
        const sealing = {
            nonceAnew: hex(iv) !== hex(was.sealed.iv),
            dataAnew: hex(data) !== hex(was.sealed.data),
            underItsOwnKey: await opensTo(packed, members.key!, { iv, data }, V2),
            beforeUnderItsOwnKey: await opensTo(was.plain, members.key!, was.sealed, was.label),
            underTheOriginsKey: await opensTo(packed, origin, { iv, data }, V2),
        };
        return { members, sealing, signed: await signed("k1") };
    };
    /** SEALED ANEW, the packed record, UNDER THE KEY THE RECORD HAD and not under this origin's. */
    const SEALED = { nonceAnew: true, dataAnew: true, underItsOwnKey: true, beforeUnderItsOwnKey: true, underTheOriginsKey: "OperationError" };

    describe("OVER AN ACCOUNT'S OWN RECORD THAT DOES NOT OPEN: bob's, kept at epoch 3 under a key of the record's own, in the form the label `v1` names", () => {
        const OWN = { id, account: "bob", chain: hex(CHAIN), key: expect.any(CryptoKey), epoch: 3 };
        let was: Before;
        beforeEach(async () => void (was = { sealed: await ownRecord(V1, textForm(keyOf("k1"))), label: V1, plain: textForm(keyOf("k1")) }));

        it("the same key handed in (`keepGivenKey`): it signs, and the record is bob's own as before, sealed under THE KEY IT HAD and not under this origin's", async () => {
            await keystore.keepGivenKey(pem);
            expect(await afterwards(was)).toEqual({ members: OWN, sealing: SEALED, signed: SIGNS });
        });

        it("the same key brought in for that account (`keepBroughtKey`): it signs, and the record is bob's own as before, nobody added, sealed under the key it had", async () => {
            await keystore.keepBroughtKey("bob", pem, 5);
            expect(await afterwards(was)).toEqual({ members: OWN, sealing: SEALED, signed: SIGNS });
        });

        it("the same key brought in for another account (`keepBroughtKey`): it signs, and the record is bob's own as before and names the other, sealed under the key it had", async () => {
            await keystore.keepBroughtKey("carol", pem, 5);
            expect(await afterwards(was)).toEqual({ members: { ...OWN, broughtFor: [{ account: "carol", epoch: 5 }] }, sealing: SEALED, signed: SIGNS });
        });
    });

    describe("OVER AN ACCOUNT'S OWN RECORD THAT OPENS: bob's, kept at epoch 3 apart from its vault, and brought in for carol at epoch 4. IT IS SEALED ANEW ALL THE SAME: another nonce and other sealed data, under the key it had", () => {
        const OWN = { id, account: "bob", chain: hex(CHAIN), key: expect.any(CryptoKey), epoch: 3, apart: true, broughtFor: [{ account: "carol", epoch: 4 }] };
        let was: Before;
        beforeEach(async () => {
            await keystore.keepAccountKey("bob", keyOf("k1"), 3, true);
            await keystore.keepBroughtKey("carol", pem, 4);
            was = { sealed: rows.get(id) as Sealed, label: V2, plain: packedForm(1, secret) };
        });

        it("the same key handed in (`keepGivenKey`): sealed anew, every other member is the one it had, and it signs", async () => {
            await keystore.keepGivenKey(pem);
            expect(await afterwards(was)).toEqual({ members: OWN, sealing: SEALED, signed: SIGNS });
        });

        it("the same key brought in for that account (`keepBroughtKey`): sealed anew, every other member is the one it had, its epoch too, and it signs", async () => {
            await keystore.keepBroughtKey("bob", pem, 9);
            expect(await afterwards(was)).toEqual({ members: OWN, sealing: SEALED, signed: SIGNS });
        });

        it("the same key brought in for a third account (`keepBroughtKey`): sealed anew, every other member is the one it had, the third is named too, and it signs", async () => {
            await keystore.keepBroughtKey("dave", pem, 6);
            expect(await afterwards(was)).toEqual({
                members: { ...OWN, broughtFor: [...OWN.broughtFor, { account: "dave", epoch: 6 }] },
                sealing: SEALED,
                signed: SIGNS,
            });
        });
    });
});

describe("A KEEP WRITES A RECORD ONLY WHERE THE ONE UNDER THE KEY'S ID IS STILL THE ONE IT READ: what is under the id afterwards is what was left there while the keep was at work", () => {
    const pem = pemOf(keyOf("k1"));
    const SIGNS = { answered: { signature: signatureOf("k1") } };
    /** What a keep ends with where what is kept under the key's id changed while the key was being sealed. */
    const REFUSED = { code: undefined, message: "What is kept for this key changed while the key was being kept, so the key was not kept this time. Try again.", detail: undefined };
    /** `other` is done, whole, WHILE THE NEXT KEY IS BEING SEALED: the sealing waits for it. (A keep reads the record under the id, seals the key, and then writes.) */
    const whileSealing = (other: () => Promise<unknown>) => {
        const seal = crypto.subtle.encrypt.bind(crypto.subtle);
        vi.spyOn(crypto.subtle, "encrypt").mockImplementationOnce(async (...handed) => {
            await other();
            return seal(...handed);
        });
    };
    /** What the k1 key's record says now besides its sealed data. */
    const members = () => {
        const { iv: _iv, data: _data, ...said } = rows.get(id) as Record<string, unknown>;
        return said;
    };

    describe("OVER BOB'S OWN RECORD, AND BOB IS SIGNED OUT (`forgetAccountKey`) WHILE THE KEY IS BEING SEALED: the keep fails in words, no record is under the id, and `ks/sign` is answered as where no key is kept", () => {
        beforeEach(async () => void (await keystore.keepAccountKey("bob", keyOf("k1"), 3)));
        const signedOutMeanwhile = async (keep: () => Promise<unknown>) => {
            whileSealing(() => keystore.forgetAccountKey("bob"));
            return { ended: await ending(keep()), kept: rows.has(id), signed: await signed("k1") };
        };
        const NOTHING = { ended: REFUSED, kept: false, signed: NO_KEY };

        it("the same key handed in (`keepGivenKey`)", async () => {
            expect(await signedOutMeanwhile(() => keystore.keepGivenKey(pem))).toEqual(NOTHING);
        });

        it("the same key brought in for bob (`keepBroughtKey`)", async () => {
            expect(await signedOutMeanwhile(() => keystore.keepBroughtKey("bob", pem, 9))).toEqual(NOTHING);
        });

        it("the same key brought in for another account (`keepBroughtKey`)", async () => {
            expect(await signedOutMeanwhile(() => keystore.keepBroughtKey("carol", pem, 5))).toEqual(NOTHING);
        });
    });

    it("OVER A KEY BROUGHT IN FOR CAROL, which is no account's own, and carol is signed out while the same key handed in (`keepGivenKey`) is being sealed: the same", async () => {
        await keystore.keepBroughtKey("carol", pem, 4);
        whileSealing(() => keystore.forgetAccountKey("carol"));
        expect({ ended: await ending(keystore.keepGivenKey(pem)), kept: rows.has(id), signed: await signed("k1") }).toEqual({ ended: REFUSED, kept: false, signed: NO_KEY });
    });

    it("AN ACCOUNT'S OWN KEY IS KEPT (`keepAccountKey`) OVER A KEY BROUGHT IN FOR CAROL, and carol is signed out while it is being sealed: the record written is bob's own and names nobody else", async () => {
        await keystore.keepBroughtKey("carol", pem, 4);
        whileSealing(() => keystore.forgetAccountKey("carol"));
        await keystore.keepAccountKey("bob", keyOf("k1"), 5);
        expect({ members: members(), signed: await signed("k1") }).toEqual({ members: { id, account: "bob", chain: hex(CHAIN), key: expect.any(CryptoKey), epoch: 5 }, signed: SIGNS });
    });

    /**
     * THE RECORD UNDER THE K1 KEY'S ID IS REMOVED IN A TRANSACTION OF ITS OWN, by the store's own delete, as a sign-out
     * removes it (`forgetAccountKey`): STARTED, ONCE, AS THE RECORD IS ABOUT TO BE READ, so that it has its turn right
     * after the transaction that reads. Whether it was started, once it is done.
     */
    const removedAsItIsRead = () => {
        let removal: Promise<unknown> | undefined;
        onRead = (at) => {
            if (at === id) removal ??= store.deleteRecord(id);
        };
        return async () => {
            await removal;
            onRead = undefined;
            return removal !== undefined;
        };
    };

    it("A NAME COMES OFF A KEY (`dropBroughtKey`), bob's own record that was brought in for carol too, AND THE RECORD IS REMOVED RIGHT AFTER IT WAS READ for carol's name to come off: no record is under the id afterwards", async () => {
        await keystore.keepAccountKey("bob", keyOf("k1"), 3);
        await keystore.keepBroughtKey("carol", pem, 4);
        const removed = removedAsItIsRead();
        await keystore.dropBroughtKey("carol", idOfPrivate(keyOf("k1")));
        expect({ removed: await removed(), kept: rows.has(id), signed: await signed("k1") }).toEqual({ removed: true, kept: false, signed: NO_KEY });
    });

    it("THE SAME OVER A KEY THAT IS NO ACCOUNT'S OWN, brought in for carol and for dave, as carol's name comes off: no record is under the id afterwards", async () => {
        await keystore.keepBroughtKey("carol", pem, 4);
        await keystore.keepBroughtKey("dave", pem, 6);
        const removed = removedAsItIsRead();
        await keystore.dropBroughtKey("carol", idOfPrivate(keyOf("k1")));
        expect({ removed: await removed(), kept: rows.has(id), signed: await signed("k1") }).toEqual({ removed: true, kept: false, signed: NO_KEY });
    });

    it("NO RECORD IS UNDER THE ID WHEN THE KEEP READS, and an account's own key is kept under it (`keepAccountKey`) while the key handed in is being sealed: the keep fails in the same words, and the record is the very row that was written meanwhile, and signs", async () => {
        let written: unknown;
        whileSealing(async () => {
            await keystore.keepAccountKey("bob", keyOf("k1"), 3);
            written = rows.get(id);
        });
        expect({ ended: await ending(keystore.keepGivenKey(pem)), same: rows.get(id) === written, signed: await signed("k1") }).toEqual({ ended: REFUSED, same: true, signed: SIGNS });
    });

    it("THE RECORD UNDER THE ID IS SEALED ANEW while the key handed in is being sealed (the account's own key is kept again, under a new key of the record's own): the keep fails in the same words, and the record is the very row that was written meanwhile, and signs", async () => {
        await keystore.keepAccountKey("bob", keyOf("k1"), 3);
        let written: unknown;
        whileSealing(async () => {
            await keystore.keepAccountKey("bob", keyOf("k1"), 4);
            written = rows.get(id);
        });
        expect({ ended: await ending(keystore.keepGivenKey(pem)), same: rows.get(id) === written, signed: await signed("k1") }).toEqual({ ended: REFUSED, same: true, signed: SIGNS });
    });

    it("A RECORD WHOSE NONCE IS NO BYTES (no build writes one), and nothing is written under the id while the key handed in is being sealed: it is still the one that was read, the keep writes over it, and the key signs", async () => {
        await originKey();
        rows.set(id, { id, iv: "no bytes", data: new Uint8Array(48) });
        expect({ ended: await ending(keystore.keepGivenKey(pem)), signed: await signed("k1") }).toEqual({ ended: { answered: idOfPrivate(keyOf("k1")) }, signed: SIGNS });
    });
});

describe("A REMOVAL THAT FOLLOWS A LOOK AT THE RECORD JUDGES THE RECORD AS IT IS AT THE REMOVAL, by the test the look applied (store.ts `changeRecord`): another record is written under the id right after the look, and it is left where the test does not name it", () => {
    const SIGNS = { answered: { signature: signatureOf("k1") } };
    /**
     * `made` IS WRITTEN UNDER THE K1 KEY'S ID BY ANOTHER WRITER, in a transaction of its own (the store's own put):
     * STARTED, ONCE, AS THE RECORD UNDER THE ID IS ABOUT TO BE READ, so that it has its turn right after the transaction
     * that reads. Once it is done: whether it was started, and whether the row under the id is still the very row it wrote.
     */
    const writtenAsItIsRead = (made: unknown) => {
        let write: Promise<unknown> | undefined;
        let written: unknown;
        onRead = (at) => {
            if (at === id) write ??= store.putRecord(made as { id: string }).then(() => void (written = rows.get(id)));
        };
        return async () => {
            await write;
            onRead = undefined;
            return { started: write !== undefined, stays: written !== undefined && rows.get(id) === written };
        };
    };
    /** The record a keep of the k1 key as `account`'s own writes at `epoch` (`keepAccountKey`), taken from the storage. */
    const ownAt = async (account: string, epoch: number) => {
        await keystore.keepAccountKey(account, keyOf("k1"), epoch);
        return rows.get(id);
    };

    it("THE SIGN-OUT'S OWN (`forgetAccountKey`): bob's own record is under the id, and right after bob's sign-out looked at it THE SAME KEY IS KEPT THERE AS CAROL'S OWN. A record that is not the account's any more is left as it is: the row is the very one that was written, and it signs", async () => {
        const carols = await ownAt("carol", 5);
        await ownAt("bob", 3);
        const other = writtenAsItIsRead(carols);
        await keystore.forgetAccountKey("bob");
        expect({ ...(await other()), signed: await signed("k1") }).toEqual({ started: true, stays: true, signed: SIGNS });
    });

    it("AN ACCOUNT'S KEY FROM BEFORE, AS ITS NEW KEY IS KEPT (`keepAccountKey`): bob's own record is under the k1 key's id, bob's r1 key is kept, and right after that keep looked at the k1 record THE K1 KEY IS KEPT THERE AS CAROL'S OWN. It is left as it is, and signs; bob's new key is kept and signs", async () => {
        const carols = await ownAt("carol", 5);
        await ownAt("bob", 3);
        const other = writtenAsItIsRead(carols);
        await keystore.keepAccountKey("bob", keyOf("r1"), 4);
        expect({ ...(await other()), signed: await signed("k1"), bobs: await signed("r1") }).toEqual({ started: true, stays: true, signed: SIGNS, bobs: { answered: { signature: signatureOf("r1") } } });
    });

    it("THE STALE KEYS AT A PAGE'S START (`forgetStaleKeys`): bob's own record was kept at epoch 3 and his epoch reads 4, and right after the page looked at it HIS KEY IS KEPT ANEW AT EPOCH 4. The record written anew is judged by ITS stamp: it stays and signs, and bob is not named as one whose key went", async () => {
        const anew = await ownAt("bob", 4);
        await ownAt("bob", 3);
        const other = writtenAsItIsRead(anew);
        const gone = await keystore.forgetStaleKeys({ bob: 4 });
        expect({ ...(await other()), gone, signed: await signed("k1") }).toEqual({ started: true, stays: true, gone: [], signed: SIGNS });
    });

    it("A SIGNATURE ASKED FOR WHERE THE STORAGE IS KEPT APART (`ks/sign` in a frame; `signWithKept`): bob's own record was kept at epoch 3 and his epoch reads 4 there, and right after the signing read it HIS KEY IS KEPT ANEW AT EPOCH 4. The record written anew is judged by ITS stamp and stays; this call is answered by the record it read, as where no key is kept, and the next one signs", async () => {
        await load(false);
        const anew = await ownAt("bob", 4);
        await ownAt("bob", 3);
        const other = writtenAsItIsRead(anew);
        const { code, message } = (await signed("k1", { bob: 4 })) as { code?: unknown; message?: unknown };
        expect({ ...(await other()), said: { code, message }, next: await signed("k1", { bob: 4 }) }).toEqual({ started: true, stays: true, said: { code: NO_KEY.code, message: NO_KEY.message }, next: SIGNS });
    });
});

describe("A STORE THAT CANNOT BE REACHED REMOVES NOTHING", () => {
    it("the origin's key cannot be read: the call fails with the store's own failure, the record stays, and it signs once the store answers again", async () => {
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

// @vitest-environment node
// THE SUITE-3 DERIVATION (account-keys.ts, signer-rules.ts, secret-key.ts; gofractally/psibase#2554) AGAINST VECTORS
// MADE APART FROM IT: `packages/user/Vault/vectors/derivation-v3.json`, all of it written by a script of Python's
// standard library alone (hashlib, its own base58 and plain big-integer curve arithmetic), and read by the Rust tests
// too (rust/psibase_vault/tests/derivation_v3.rs). Every public key here is made with this page's curve library from
// the private key this code derives, so a vector that matches holds the hash chain, the reduction and the curve.
import { p256 } from "@noble/curves/p256";
import { p384 } from "@noble/curves/p384";
import { secp256k1 } from "@noble/curves/secp256k1";
import { sha512 } from "@noble/hashes/sha512";
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { readFileSync, readdirSync } from "node:fs";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
    SUITE,
    TYPE_LABEL,
    accountKeys,
    accountNumber,
    activeSecret,
    activeSeed,
    asSeed,
    guestSecret,
    listKey,
    listLocator,
    ownerSecret,
    ownerSeed,
    prfInput,
    privateKeyPem,
    publicKeyHex,
    rootFrom,
    rootOfSeed,
    seedOf,
    typeSeed,
    vaultSecretOf,
    vaultWrapKey,
    widened,
} from "./account-keys";
import { createPasskey, passkeyAnswer, readPasskey, unlockWith } from "./passkey";
import { exportedSecretKey, inPlaceOfPasskey, readSecretKey, secretKeyOf, standInId } from "./secret-key";
import { ORDER, p256PrivateKey, p384PrivateKey, reduceWide, secp256k1PrivateKey } from "./signer-rules";

type Key = { curve: string; typeSeed: string; privateKey: string; publicKey: string };
type Keys = Record<string, Key>;
/** What a root makes on one network. */
interface Below {
    name: string;
    chainId: string;
    account: string;
    accountNumber: string;
    ownerSeq: string;
    activeSeq: string;
    root: string;
    guestSeed: string;
    guest: Keys;
    ownerSeed: string;
    owner: Keys;
    activeSeed: string;
    active: Keys;
    listLocator: string;
    listKey: string;
    vaultWrapKey: string;
    vaultSecret: string;
}
/** From W (`secret`), 64 bytes. */
type Case = Below & { secret: string };
/** From a network's seed: the seed, the seed as it is written (`secretKey`), what stands in for a passkey's id, and W. */
type FromSeed = Below & { seed: string; secretKey: string; standInId: string; secret: string };
/** From a passkey's answer. */
type PasskeyCase = FromSeed & { answer: string };
/** From a secret key as a person types it. */
type SecretKeyCase = FromSeed & { typed: string };
const VECTORS = JSON.parse(readFileSync(new URL("../../../vectors/derivation-v3.json", import.meta.url), "utf8")) as {
    suite: number;
    prfInput: string;
    passkeySecretLabel: string;
    purposes: Record<string, number>;
    verifiers: Record<string, { number: string; curve: string }>;
    passkeys: PasskeyCase[];
    secretKeys: SecretKeyCase[];
    refused: { what: string; typed: string; reason: string }[];
    seedRule: { what: string; bytes: string; seed: string }[];
    cases: Case[];
    reductions: { curve: string; what: string; wide: string; privateKey: string }[];
};

/** Each key type: its label, its rule, and the compressed public key of a private key by this page's curve library. */
const TYPES = {
    "verify-k1": { label: TYPE_LABEL.k1, rule: secp256k1PrivateKey, publicOf: (d: Uint8Array) => secp256k1.getPublicKey(d, true), order: ORDER.secp256k1, size: 32, wide: 48, curveOrder: secp256k1.CURVE.n },
    "verify-r1": { label: TYPE_LABEL.r1, rule: p256PrivateKey, publicOf: (d: Uint8Array) => p256.getPublicKey(d, true), order: ORDER.p256, size: 32, wide: 48, curveOrder: p256.CURVE.n },
    "verify-384": { label: TYPE_LABEL.p384, rule: p384PrivateKey, publicOf: (d: Uint8Array) => p384.getPublicKey(d, true), order: ORDER.p384, size: 48, wide: 72, curveOrder: p384.CURVE.n },
} as const;
const CURVE_TYPE: Record<string, keyof typeof TYPES> = { secp256k1: "verify-k1", "P-256": "verify-r1", "P-384": "verify-384" };

const SPKI_K1 = "3036301006072a8648ce3d020106052b8104000a032200";

/** The vault's page on the network whose id is `chainId` (it asks its host once: session.ts), by its own way in. */
const pageOn = async (chainId: string) => {
    vi.stubGlobal("fetch", async () => new Response(JSON.stringify(chainId)));
    vi.resetModules();
    return import("./passkey");
};
const big = (bytes: Uint8Array) => BigInt("0x" + bytesToHex(bytes));
/** A passkey's answer as the device reports it. */
const answered = (hex: string) => ({ first: hexToBytes(hex).buffer as ArrayBuffer });

/** `root` makes on `v`'s network what `v` says: the two seeds, each seed's key of each type, and the root's other uses. */
const holdsBelow = (v: Below, root: Uint8Array) => {
    const chain = hexToBytes(v.chainId);
    const account = BigInt(v.accountNumber);
    const [ownerSeq, activeSeq] = [BigInt(v.ownerSeq), BigInt(v.activeSeq)];
    expect(accountNumber(v.account).toString()).toBe(v.accountNumber);
    expect(bytesToHex(root)).toBe(v.root);
    const owner = ownerSeed(chain, root, account, ownerSeq);
    expect(bytesToHex(owner)).toBe(v.ownerSeed);
    const active = activeSeed(chain, owner, account, activeSeq);
    expect(bytesToHex(active)).toBe(v.activeSeed);
    for (const [seed, keys] of [
        [owner, v.owner],
        [active, v.active],
        [hexToBytes(v.guestSeed), v.guest],
    ] as const) {
        for (const [name, key] of Object.entries(keys)) {
            const type = TYPES[name as keyof typeof TYPES];
            const typed = typeSeed(chain, seed, type.label);
            expect(bytesToHex(typed), name).toBe(key.typeSeed);
            const d = type.rule(typed);
            expect(bytesToHex(d), name).toBe(key.privateKey);
            expect(bytesToHex(type.publicOf(d)), name).toBe(key.publicKey);
        }
    }
    expect(Object.keys(v.owner).sort()).toEqual(Object.keys(TYPES).sort());
    expect(Object.keys(v.active).sort()).toEqual(Object.keys(TYPES).sort());
    // The account's keys and the guest key as the vault uses them: the secp256k1 keys of those seeds.
    expect(bytesToHex(ownerSecret(chain, root, account, ownerSeq))).toBe(v.owner["verify-k1"].privateKey);
    expect(bytesToHex(activeSecret(chain, root, account, ownerSeq, activeSeq))).toBe(v.active["verify-k1"].privateKey);
    expect(bytesToHex(guestSecret(chain, root))).toBe(v.guest["verify-k1"].privateKey);
    expect(publicKeyHex(guestSecret(chain, root))).toBe(SPKI_K1 + v.guest["verify-k1"].publicKey);
    const keys = accountKeys(chain, root, v.account, ownerSeq, activeSeq);
    expect(keys.owner).toEqual({ key: SPKI_K1 + v.owner["verify-k1"].publicKey, seq: v.ownerSeq });
    expect(keys.active).toEqual({ key: SPKI_K1 + v.active["verify-k1"].publicKey, seq: v.activeSeq });
    expect(bytesToHex(keys.ownerSecret)).toBe(v.owner["verify-k1"].privateKey);
    expect(keys.activePem).toBe(privateKeyPem(hexToBytes(v.active["verify-k1"].privateKey)));
    // The root's other uses: the leading 32 bytes of their own hashes.
    expect(bytesToHex(listLocator(chain, root))).toBe(v.listLocator);
    expect(bytesToHex(listKey(chain, root))).toBe(v.listKey);
    expect(bytesToHex(vaultWrapKey(chain, root, account))).toBe(v.vaultWrapKey);
    expect(bytesToHex(vaultSecretOf(chain, root, account))).toBe(v.vaultSecret);
    const all = [v.listLocator, v.listKey, v.vaultWrapKey, v.vaultSecret];
    for (const use of all) expect(use).toHaveLength(64);
    expect(new Set([...all, v.root.slice(0, 64), v.guestSeed.slice(0, 64), v.ownerSeed.slice(0, 64)]).size).toBe(7);
};

/** What the page unlocked is `v`'s root, guest key and account keys. */
const unlockedIs = (v: Below, unlocked: Awaited<ReturnType<typeof unlockWith>>) => {
    expect(bytesToHex(unlocked.chainId)).toBe(v.chainId);
    expect(bytesToHex(unlocked.root)).toBe(v.root);
    expect(unlocked.guest.publicKey).toBe(SPKI_K1 + v.guest["verify-k1"].publicKey);
    const keys = accountKeys(unlocked.chainId, unlocked.root, v.account, BigInt(v.ownerSeq), BigInt(v.activeSeq));
    expect(keys.owner).toEqual({ key: SPKI_K1 + v.owner["verify-k1"].publicKey, seq: v.ownerSeq });
    expect(keys.active).toEqual({ key: SPKI_K1 + v.active["verify-k1"].publicKey, seq: v.activeSeq });
};

describe("suite 3: the vectors", () => {
    it("are of this suite, the one input of the passkey, and these key types by their services' account numbers", () => {
        expect(SUITE).toBe(3);
        expect(VECTORS.suite).toBe(3);
        expect(new TextDecoder().decode(prfInput())).toBe(VECTORS.prfInput);
        expect(VECTORS.prfInput).toBe("psibase/prf/application-key/v1");
        expect(VECTORS.passkeySecretLabel).toBe("psibase/vault/passkey-secret/v1\n");
        expect(VECTORS.purposes.seed).toBe(11);
        expect(Object.values(VECTORS.purposes)).not.toContain(10);
        expect(Object.keys(VECTORS.verifiers).sort()).toEqual(Object.keys(TYPES).sort());
        for (const [name, type] of Object.entries(TYPES)) {
            expect(accountNumber(name).toString(), name).toBe(VECTORS.verifiers[name].number);
            expect(type.label.toString(), name).toBe(VECTORS.verifiers[name].number);
            expect(type.order, name).toBe(type.curveOrder);
        }
        expect(VECTORS.cases.length).toBeGreaterThanOrEqual(3);
    });

    for (const v of VECTORS.cases) {
        it(`${v.name}: from W, the root, the two seeds, each seed's key of each type, and the root's other uses`, () => {
            holdsBelow(v, rootFrom(hexToBytes(v.chainId), hexToBytes(v.secret)));
        });
    }
});

describe("suite 3: a passkey's answer, this network's seed of it, the seed written as a secret key, W, the root and what it makes", () => {
    it("has one passkey on two networks, and another passkey", () => {
        expect(VECTORS.passkeys.length).toBeGreaterThanOrEqual(3);
        const [here, there] = VECTORS.passkeys;
        expect(here.answer).toBe(there.answer);
        expect(here.chainId).not.toBe(there.chainId);
        expect(new Set(VECTORS.passkeys.map((p) => p.answer)).size).toBeGreaterThanOrEqual(2);
    });

    for (const p of VECTORS.passkeys) {
        it(`${p.name}: the answer makes this seed, this secret key, this W, this root and these keys`, () => {
            const chain = hexToBytes(p.chainId);
            const seed = seedOf(chain, hexToBytes(p.answer));
            expect(bytesToHex(seed)).toBe(p.seed);
            expect(exportedSecretKey(seed)).toBe(p.secretKey);
            const w = widened(seed);
            expect(bytesToHex(w)).toBe(p.secret);
            expect(bytesToHex(rootFrom(chain, w))).toBe(p.root);
            holdsBelow(p, rootOfSeed(chain, seed));
        });

        it(`${p.name}: by the page's way in, what the device answered unlocks that root and those keys`, async () => {
            const page = await pageOn(p.chainId);
            unlockedIs(p, await page.unlockWith({ credentialId: Uint8Array.of(1), secret: page.passkeyAnswer(answered(p.answer))!, secretIs: "answer" }));
            vi.unstubAllGlobals();
        });
    }

    it("one passkey on two networks has two seeds, so two secret keys, two roots and other keys: a key that leaks is of one network", async () => {
        const [here, there] = VECTORS.passkeys;
        const page = await pageOn(here.chainId);
        const one = await page.unlockWith({ credentialId: Uint8Array.of(1), secret: page.passkeyAnswer(answered(here.answer))!, secretIs: "answer" });
        const pageThere = await pageOn(there.chainId);
        const other = await pageThere.unlockWith({ credentialId: Uint8Array.of(1), secret: pageThere.passkeyAnswer(answered(there.answer))!, secretIs: "answer" });
        expect(bytesToHex(one.root)).toBe(here.root);
        expect(bytesToHex(other.root)).toBe(there.root);
        expect(bytesToHex(other.root)).not.toBe(bytesToHex(one.root));
        expect(other.guest.publicKey).not.toBe(one.guest.publicKey);
        const [shownHere, shownThere] = [exportedSecretKey(seedOf(one.chainId, hexToBytes(here.answer))), exportedSecretKey(seedOf(other.chainId, hexToBytes(there.answer)))];
        expect(shownHere).toBe(here.secretKey);
        expect(shownThere).toBe(there.secretKey);
        expect(shownHere).not.toBe(shownThere);
        // The key shown HERE, typed THERE: a seed there, and not the passkey's root or keys there.
        const strayed = await pageThere.unlockWith(inPlaceOfPasskey(secretKeyOf(shownHere)!));
        expect(bytesToHex(strayed.root)).not.toBe(there.root);
        expect(bytesToHex(strayed.root)).not.toBe(here.root);
        expect(strayed.guest.publicKey).not.toBe(other.guest.publicKey);
        expect(accountKeys(strayed.chainId, strayed.root, "alice", 0n, 0n).owner.key).not.toBe(accountKeys(other.chainId, other.root, "alice", 0n, 0n).owner.key);
        vi.unstubAllGlobals();
    });

    it("W is SHA-512 of the label and the seed's 32 bytes, written out: no network is in it", () => {
        const seed = new Uint8Array(32).fill(0x5a);
        expect(bytesToHex(widened(seed))).toBe(bytesToHex(sha512(Uint8Array.from([...new TextEncoder().encode("psibase/vault/passkey-secret/v1\n"), ...seed]))));
        expect(widened(seed)).toHaveLength(64);
        for (const length of [0, 31, 33, 64]) expect(() => widened(new Uint8Array(length))).toThrow("32 bytes");
    });
});

describe("suite 3: a secret key typed in place of a passkey holds the seed of the network it is typed on", () => {
    it("has a passkey's key typed where it was shown and on another network, a key as a person pastes it, and the older form", () => {
        expect(VECTORS.secretKeys.length).toBeGreaterThanOrEqual(4);
        expect(new Set(VECTORS.secretKeys.map((k) => k.chainId)).size).toBeGreaterThanOrEqual(2);
        expect(VECTORS.secretKeys.some((k) => /\s/.test(k.typed))).toBe(true);
        expect(VECTORS.secretKeys.some((k) => k.typed.length === 51 && k.typed.startsWith("5"))).toBe(true);
    });

    for (const k of VECTORS.secretKeys) {
        it(`${k.name}: what is typed holds this seed, which is written as this key and makes this root and these keys`, () => {
            const chain = hexToBytes(k.chainId);
            const read = readSecretKey(k.typed);
            if (!("seed" in read)) throw new Error(`not read as a secret key: ${read.why}`);
            expect(bytesToHex(read.seed)).toBe(k.seed);
            expect(bytesToHex(secretKeyOf(k.typed)!)).toBe(k.seed);
            // (Written again, it is the one form a key is written in: 52 characters that start with K or L.)
            expect(exportedSecretKey(read.seed)).toBe(k.secretKey);
            expect(k.secretKey).toMatch(/^[KL][1-9A-HJ-NP-Za-km-z]{51}$/);
            expect(bytesToHex(standInId(read.seed))).toBe(k.standInId);
            expect(bytesToHex(widened(read.seed))).toBe(k.secret);
            holdsBelow(k, rootOfSeed(chain, read.seed));
        });

        it(`${k.name}: by the page's way in, the key typed unlocks that root and those keys`, async () => {
            const page = await pageOn(k.chainId);
            const typed = secretKeyOf(k.typed)!;
            const unlocked = await page.unlockWith(inPlaceOfPasskey(typed));
            unlockedIs(k, unlocked);
            // (What was typed is gone when the root is made of it.)
            expect(Array.from(typed)).toEqual(new Array(32).fill(0));
            vi.unstubAllGlobals();
        });
    }

    it("a passkey's secret key, typed where it was shown, is the passkey's own root and keys there; typed on another network it is neither network's", async () => {
        const [here, there] = VECTORS.passkeys;
        const [typedHere, typedThere] = VECTORS.secretKeys;
        expect(typedHere.typed).toBe(here.secretKey);
        expect(typedThere.typed).toBe(here.secretKey);
        expect([typedHere.chainId, typedThere.chainId]).toEqual([here.chainId, there.chainId]);
        const page = await pageOn(here.chainId);
        const byPasskey = await page.unlockWith({ credentialId: Uint8Array.of(1), secret: page.passkeyAnswer(answered(here.answer))!, secretIs: "answer" });
        const byKey = await page.unlockWith(inPlaceOfPasskey(secretKeyOf(typedHere.typed)!));
        expect(bytesToHex(byKey.root)).toBe(bytesToHex(byPasskey.root));
        expect(byKey.guest.publicKey).toBe(byPasskey.guest.publicKey);
        expect(accountKeys(byKey.chainId, byKey.root, "alice", 0n, 0n).activePem).toBe(accountKeys(byPasskey.chainId, byPasskey.root, "alice", 0n, 0n).activePem);
        const elsewhere = await (await pageOn(there.chainId)).unlockWith(inPlaceOfPasskey(secretKeyOf(typedThere.typed)!));
        expect(bytesToHex(elsewhere.root)).toBe(typedThere.root);
        expect([here.root, there.root]).not.toContain(bytesToHex(elsewhere.root));
        vi.unstubAllGlobals();
    });

    it("what is typed and is no secret key is read as none, each for its reason", () => {
        const reasons = ["empty", "test-network", "start", "too-short", "too-long", "check", "not-a-key"];
        expect([...new Set(VECTORS.refused.map((r) => r.reason))].sort()).toEqual([...reasons].sort());
        for (const r of VECTORS.refused) {
            expect(readSecretKey(r.typed), r.what).toEqual({ why: r.reason });
            expect(secretKeyOf(r.typed), r.what).toBeUndefined();
        }
    });

    it("a key is written from a seed only: 32 bytes that are a key number, as 52 characters that start with K or L", () => {
        for (const length of [0, 31, 33, 64]) expect(() => exportedSecretKey(new Uint8Array(length))).toThrow("32 bytes");
        // (0 and the group's order are no key number: nothing is written for them.)
        expect(() => exportedSecretKey(new Uint8Array(32))).toThrow();
        expect(() => exportedSecretKey(hexToBytes(ORDER.secp256k1.toString(16)))).toThrow();
        expect(exportedSecretKey(hexToBytes("0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d"))).toBe("KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617");
    });
});

describe("suite 3: 32 bytes as a seed", () => {
    it("are the seed as they are where they are a key number, and are made one by the key numbers' own rule where they are not", () => {
        expect(VECTORS.seedRule.map((r) => r.what)).toEqual(expect.arrayContaining(["one", "n-1", "zero", "n", "all ones"]));
        for (const r of VECTORS.seedRule) {
            const bytes = hexToBytes(r.bytes);
            const seed = asSeed(bytes);
            expect(bytesToHex(seed), r.what).toBe(r.seed);
            const n = big(seed);
            expect(n > 0n && n < secp256k1.CURVE.n, r.what).toBe(true);
            // (Every seed can be written, and read back.)
            expect(bytesToHex(secretKeyOf(exportedSecretKey(seed))!), r.what).toBe(r.seed);
            // (A copy: wiping what was given leaves the seed.)
            bytes.fill(0xee);
            expect(bytesToHex(seed), r.what).toBe(r.seed);
        }
        for (const length of [0, 31, 33, 64]) expect(() => asSeed(new Uint8Array(length))).toThrow("32 bytes");
    });
});

describe("suite 3: a private key from a type seed", () => {
    it("reduces the wide number to 1..n-1 at the edges, as the vectors have it", () => {
        expect(VECTORS.reductions.length).toBeGreaterThanOrEqual(27);
        for (const r of VECTORS.reductions) {
            const type = TYPES[CURVE_TYPE[r.curve]];
            const d = reduceWide(hexToBytes(r.wide), type.order, type.size);
            expect(bytesToHex(d), `${r.curve}: ${r.what}`).toBe(r.privateKey);
            expect(hexToBytes(r.wide)).toHaveLength(type.wide);
        }
    });

    it("is never 0 and always below the order, over many seeds, and is the reduction of the seed's own stream", () => {
        for (const [name, type] of Object.entries(TYPES)) {
            const seen = new Set<string>();
            for (let i = 0; i < 2000; ++i) {
                const seed = sha512(Uint8Array.of(i & 0xff, i >> 8, type.size));
                const d = type.rule(seed);
                expect(d, name).toHaveLength(type.size);
                const n = big(d);
                expect(n >= 1n && n < type.curveOrder, `${name} seed ${i}`).toBe(true);
                // (The stream: SHA-512(seed || 0), then SHA-512(seed || 1), cut to 48 bytes, or 72 for P-384.)
                const stream = Uint8Array.from([...sha512(Uint8Array.from([...seed, 0])), ...sha512(Uint8Array.from([...seed, 1]))]).slice(0, type.wide);
                expect(n, `${name} seed ${i}`).toBe((big(stream) % (type.curveOrder - 1n)) + 1n);
                seen.add(bytesToHex(d));
            }
            expect(seen.size, name).toBe(2000);
        }
    });

    it("takes a type seed of 64 bytes and nothing else", () => {
        for (const type of Object.values(TYPES)) for (const length of [0, 32, 63, 65]) expect(() => type.rule(new Uint8Array(length))).toThrow("64 bytes");
    });
});

describe("suite 3: what is 32 bytes, what is 64, and what a passkey gives", () => {
    const chain = new Uint8Array(32).fill(7);
    it("a seed is made of an answer of 32 bytes, a root of a seed of 32 or of W of 64, and every use of a root takes 64", () => {
        expect(() => rootFrom(chain, new Uint8Array(32))).toThrow("64 bytes");
        expect(rootFrom(chain, new Uint8Array(64))).toHaveLength(64);
        expect(seedOf(chain, new Uint8Array(32))).toHaveLength(32);
        expect(rootOfSeed(chain, new Uint8Array(32).fill(1))).toHaveLength(64);
        for (const length of [0, 31, 33, 64]) {
            expect(() => seedOf(chain, new Uint8Array(length))).toThrow("32 bytes");
            expect(() => rootOfSeed(chain, new Uint8Array(length))).toThrow("32 bytes");
        }
        const short = new Uint8Array(32);
        for (const use of [() => guestSecret(chain, short), () => ownerSeed(chain, short, 1n, 0n), () => activeSeed(chain, short, 1n, 0n), () => typeSeed(chain, short, 1n), () => listLocator(chain, short), () => listKey(chain, short), () => vaultWrapKey(chain, short, 1n), () => vaultSecretOf(chain, short, 1n)])
            expect(use).toThrow("64 bytes");
    });

    it("the seed of an answer is the leading 32 bytes of the network's own hash of it: another on every network, and not the answer", () => {
        const answer = new Uint8Array(32).fill(0xa1);
        const hash = sha512(Uint8Array.from([3, 0, 0, 0, 11, ...chain, ...answer]));
        expect(bytesToHex(seedOf(chain, answer))).toBe(bytesToHex(hash.slice(0, 32)));
        expect(bytesToHex(seedOf(new Uint8Array(32).fill(8), answer))).not.toBe(bytesToHex(seedOf(chain, answer)));
        expect(bytesToHex(seedOf(chain, answer))).not.toBe(bytesToHex(answer));
        // (The answer is the caller's to wipe: it is as it was.)
        expect(Array.from(answer)).toEqual(new Array(32).fill(0xa1));
    });

    it("an owner private key does not lead to the active key: the active seed comes from the owner SEED", () => {
        const root = rootFrom(chain, new Uint8Array(64).fill(1));
        const n = accountNumber("alice");
        expect(() => activeSeed(chain, ownerSecret(chain, root, n, 0n), n, 0n)).toThrow("64 bytes");
    });

    it("the passkey's answer is its first answer of 32 bytes, whatever else it reports; a passkey that gives none gives nothing", () => {
        const first = new Uint8Array(32).fill(0xa1);
        const second = new Uint8Array(32).fill(0xb2);
        const want = bytesToHex(first);
        expect(bytesToHex(passkeyAnswer({ first })!)).toBe(want);
        expect(bytesToHex(passkeyAnswer({ first, second })!)).toBe(want);
        expect(bytesToHex(passkeyAnswer({ first: new Uint8Array([9, ...first, 9]).subarray(1, 33) })!)).toBe(want);
        expect(bytesToHex(passkeyAnswer({ first: first.buffer })!)).toBe(want);
        expect(passkeyAnswer(undefined)).toBeUndefined();
        expect(passkeyAnswer({})).toBeUndefined();
        expect(passkeyAnswer({ second })).toBeUndefined();
        for (const length of [0, 31, 33, 64]) expect(passkeyAnswer({ first: new Uint8Array(length) })).toBeUndefined();
        // (A copy: the page wipes it, and what the device handed over is not the page's to change.)
        const given = passkeyAnswer({ first })!;
        given.fill(0);
        expect(Array.from(first)).toEqual(new Array(32).fill(0xa1));
    });

    describe("at the device", () => {
        const first = new Uint8Array(32).fill(0xa1);
        const asked: { made: unknown[]; used: unknown[] } = { made: [], used: [] };
        beforeEach(() => {
            asked.made = [];
            asked.used = [];
            vi.stubGlobal("fetch", async () => new Response(JSON.stringify("07".repeat(32))));
        });
        const device = (results: Record<string, unknown>) => {
            vi.stubGlobal("window", { location: { hostname: "vault.example" }, PublicKeyCredential: {} });
            const credential = { rawId: Uint8Array.of(9, 9).buffer, response: { userHandle: new ArrayBuffer(0) }, getClientExtensionResults: () => ({ prf: { enabled: true, results } }) };
            vi.stubGlobal("navigator", {
                credentials: {
                    get: async (o: unknown) => (asked.used.push(o), credential),
                    create: async (o: unknown) => (asked.made.push(o), credential),
                },
            });
        };
        const evalOf = (o: unknown) => (o as { publicKey: { extensions: { prf: { eval: Record<string, Uint8Array> } } } }).publicKey.extensions.prf.eval;
        const make = () => createPasskey("example", { name: "alice@07", displayName: "alice" }, () => undefined);

        it("asks the passkey ONE input, where it is made and where it is used", async () => {
            device({ first: first.buffer });
            await make();
            await readPasskey();
            expect(asked.made).toHaveLength(1);
            expect(asked.used).toHaveLength(1);
            for (const o of [...asked.made, ...asked.used]) {
                expect(Object.keys(evalOf(o))).toEqual(["first"]);
                expect(new TextDecoder().decode(evalOf(o).first)).toBe("psibase/prf/application-key/v1");
            }
        });

        it("a passkey that gives ONLY the first answer makes an account's keys and opens them again: one request each", async () => {
            device({ first: first.buffer });
            const made = await make();
            expect(bytesToHex(made.secret)).toBe(bytesToHex(first));
            expect(made.secretIs).toBe("answer");
            const atMaking = await unlockWith(made);
            // (What the passkey answered is gone when the root is made of it.)
            expect(Array.from(made.secret)).toEqual(new Array(32).fill(0));
            const keysAtMaking = accountKeys(atMaking.chainId, atMaking.root, "alice", 0n, 0n);
            const atUse = await unlockWith(await readPasskey());
            // (The page asks its host for the network once: whichever it is, the root is that network's root of its seed of the answer.)
            expect(bytesToHex(atUse.root)).toBe(bytesToHex(rootOfSeed(atUse.chainId, seedOf(atUse.chainId, first))));
            expect(bytesToHex(atUse.root)).toBe(bytesToHex(atMaking.root));
            const keysAtUse = accountKeys(atUse.chainId, atUse.root, "alice", 0n, 0n);
            expect(keysAtUse.owner).toEqual(keysAtMaking.owner);
            expect(keysAtUse.active).toEqual(keysAtMaking.active);
            expect(atUse.guest.publicKey).toBe(atMaking.guest.publicKey);
            expect(asked.made).toHaveLength(1);
            expect(asked.used).toHaveLength(1);
        });

        it("a passkey that gives a first AND a second answer reaches the root of one that gives only the first", async () => {
            device({ first: first.buffer });
            const one = await unlockWith(await readPasskey());
            const oneMade = await unlockWith(await make());
            device({ first: first.buffer, second: new Uint8Array(32).fill(0xb2).buffer });
            const two = await unlockWith(await readPasskey());
            const twoMade = await unlockWith(await make());
            expect(bytesToHex(two.root)).toBe(bytesToHex(one.root));
            expect(bytesToHex(twoMade.root)).toBe(bytesToHex(one.root));
            expect(bytesToHex(oneMade.root)).toBe(bytesToHex(one.root));
            expect(two.guest.publicKey).toBe(one.guest.publicKey);
            // (And a different first answer is a different root: the first answer is what decides it.)
            device({ first: new Uint8Array(32).fill(0xa2).buffer, second: new Uint8Array(32).fill(0xb2).buffer });
            expect(bytesToHex((await unlockWith(await readPasskey())).root)).not.toBe(bytesToHex(one.root));
        });
    });
});

describe("suite 3: nothing of suite 2 is left", () => {
    const SRC = new URL("../", import.meta.url);
    const files = (dir: URL): URL[] =>
        readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
            const at = new URL(entry.name + (entry.isDirectory() ? "/" : ""), dir);
            return entry.isDirectory() ? files(at) : /\.ts$/.test(entry.name) && !/\.test\.ts$/.test(entry.name) ? [at] : [];
        });
    const sources = files(SRC).map((at) => ({ at: at.pathname.slice(SRC.pathname.length), text: readFileSync(at, "utf8") }));
    const having = (pattern: RegExp) => sources.filter((s) => pattern.test(s.text)).map((s) => s.at);

    it("one module hashes with the suite's prefix, and it is SHA-512 with suite 3", () => {
        expect(sources.length).toBeGreaterThan(40);
        // (The suite's number is written by one module.)
        expect(having(/u32le\((ACCOUNT_)?SUITE\)/)).toEqual(["passkey/account-keys.ts"]);
        expect(having(/ACCOUNT_SUITE/)).toEqual([]);
        const text = sources.find((s) => s.at === "passkey/account-keys.ts")!.text;
        expect(text).toMatch(/export const SUITE = 3;/);
        const h = text.slice(text.indexOf("const H = "), text.indexOf("const leading32"));
        expect(h).toMatch(/^const H = [^]*=>\s*sha512\(/);
        // (No other hash is called in the derivation: sha256 is this module's for a message's digest only.)
        const derivation = text.slice(text.indexOf("const H = "), text.indexOf("account name -> number"));
        expect(derivation).not.toMatch(/sha256|counter/);
    });

    it("the passkey's input is asked for in one place, and a root is made in one place", () => {
        expect(having(/psibase\/prf\/application-key/)).toEqual(["passkey/account-keys.ts"]);
        expect(having(/PURPOSE\.root\b/)).toEqual(["passkey/account-keys.ts"]);
        // (Every root, 32 bytes or not, was once also made in derive.ts: it makes none.)
        expect(having(/\brootFrom\s*=/)).toEqual(["passkey/account-keys.ts"]);
        expect(sources.find((s) => s.at === "derive.ts")!.text).not.toMatch(/passkeySecret|prfInput/);
    });

    it("no use of a root takes 32 bytes of it", () => {
        expect(having(/need\(\s*(root|owner|prfOutput|passkeySecret)\s*,\s*32\b/)).toEqual([]);
        expect(having(/\[0-9a-f\]\{64\}\$\/\.test\(read\.root\)/)).toEqual([]);
    });
});

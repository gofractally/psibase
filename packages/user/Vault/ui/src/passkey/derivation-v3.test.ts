// @vitest-environment node
// THE SUITE-3 DERIVATION (account-keys.ts, signer-rules.ts; gofractally/psibase#2554) AGAINST VECTORS MADE APART FROM
// IT: `packages/user/Vault/vectors/derivation-v3.json`, written by a script of Python's standard library alone
// (hashlib and plain big-integer curve arithmetic), and read by the Rust tests too
// (rust/psibase_vault/tests/derivation_v3.rs). Its `passkeys` alone are written from THIS side (the test that says
// so, run with VAULT_WRITE_VECTORS=1), and the Rust tests hold the Rust code to them. Every public key here is made with this page's curve library from the
// private key this code derives, so a vector that matches holds the hash chain, the reduction and the curve.
import { p256 } from "@noble/curves/p256";
import { p384 } from "@noble/curves/p384";
import { secp256k1 } from "@noble/curves/secp256k1";
import { sha512 } from "@noble/hashes/sha512";
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
    SUITE,
    TYPE_LABEL,
    accountKeys,
    accountNumber,
    activeSecret,
    activeSeed,
    guestSecret,
    listKey,
    listLocator,
    ownerSecret,
    ownerSeed,
    prfInput,
    privateKeyPem,
    publicKeyHex,
    rootFrom,
    rootFromSecretKey,
    typeSeed,
    vaultSecretOf,
    vaultWrapKey,
    widened,
} from "./account-keys";
import { createPasskey, passkeySecret, readPasskey, unlockWith } from "./passkey";
import { exportedSecretKey, inPlaceOfPasskey, secretKeyOf } from "./secret-key";
import { ORDER, p256PrivateKey, p384PrivateKey, reduceWide, secp256k1PrivateKey } from "./signer-rules";

type Key = { curve: string; typeSeed: string; privateKey: string; publicKey: string };
type Keys = Record<string, Key>;
interface Case {
    name: string;
    chainId: string;
    secret: string;
    account: string;
    accountNumber: string;
    ownerSeq: string;
    activeSeq: string;
    root: string;
    /** The secret key shown for the root: the root, written out. */
    secretKey: string;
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
/** A secret key as a person types it (`typed`): its 64 bytes are the root of the network it is typed on. */
type SecretKeyCase = Omit<Case, "secret"> & { typed: string };
/** A passkey's answer, the W it is made into, W's root on one network, that root written as a secret key, and what it makes. */
interface PasskeyCase {
    name: string;
    chainId: string;
    answer: string;
    account: string;
    ownerSeq: string;
    activeSeq: string;
    secret?: string;
    secretKeyText?: string;
    root?: string;
    ownerPublicKey?: string;
    activePublicKey?: string;
    guestPublicKey?: string;
}
const VECTORS_AT = new URL("../../../vectors/derivation-v3.json", import.meta.url);
const VECTORS = JSON.parse(readFileSync(VECTORS_AT, "utf8")) as {
    suite: number;
    prfInput: string;
    passkeySecretLabel: string;
    passkeys: PasskeyCase[];
    verifiers: Record<string, { number: string; curve: string }>;
    cases: Case[];
    secretKeys: SecretKeyCase[];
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
/** As a person pastes a key: capitals, spaces, line ends, 0x. */
const pasted = (key: string) => `0x ${key.toUpperCase().match(/.{8}/g)!.join(" ")}\n`.replace(/ (?=.{60}$)/, "\n");
const big = (bytes: Uint8Array) => BigInt("0x" + bytesToHex(bytes));

describe("suite 3: the vectors", () => {
    it("are of this suite, the one input of the passkey, and these key types by their services' account numbers", () => {
        expect(SUITE).toBe(3);
        expect(VECTORS.suite).toBe(3);
        expect(new TextDecoder().decode(prfInput())).toBe(VECTORS.prfInput);
        expect(VECTORS.prfInput).toBe("psibase/prf/application-key/v1");
        expect(VECTORS.passkeySecretLabel).toBe("psibase/vault/passkey-secret/v1\n");
        expect(Object.keys(VECTORS.verifiers).sort()).toEqual(Object.keys(TYPES).sort());
        for (const [name, type] of Object.entries(TYPES)) {
            expect(accountNumber(name).toString(), name).toBe(VECTORS.verifiers[name].number);
            expect(type.label.toString(), name).toBe(VECTORS.verifiers[name].number);
            expect(type.order, name).toBe(type.curveOrder);
        }
        expect(VECTORS.cases.length).toBeGreaterThanOrEqual(3);
    });

    for (const v of VECTORS.cases) {
        const chain = hexToBytes(v.chainId);
        const account = BigInt(v.accountNumber);
        const ownerSeq = BigInt(v.ownerSeq);
        const activeSeq = BigInt(v.activeSeq);
        const secret = () => hexToBytes(v.secret);

        it(`${v.name}: the root, the two seeds, and each seed's key of each type`, () => {
            expect(accountNumber(v.account).toString()).toBe(v.accountNumber);
            const root = rootFrom(chain, secret());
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
        });

        it(`${v.name}: the account's keys and the guest key as the vault uses them are the secp256k1 keys of those seeds`, () => {
            const root = rootFrom(chain, secret());
            expect(bytesToHex(ownerSecret(chain, root, account, ownerSeq))).toBe(v.owner["verify-k1"].privateKey);
            expect(bytesToHex(activeSecret(chain, root, account, ownerSeq, activeSeq))).toBe(v.active["verify-k1"].privateKey);
            expect(bytesToHex(guestSecret(chain, root))).toBe(v.guest["verify-k1"].privateKey);
            expect(publicKeyHex(guestSecret(chain, root))).toBe(SPKI_K1 + v.guest["verify-k1"].publicKey);
            const keys = accountKeys(chain, root, v.account, ownerSeq, activeSeq);
            expect(keys.owner).toEqual({ key: SPKI_K1 + v.owner["verify-k1"].publicKey, seq: v.ownerSeq });
            expect(keys.active).toEqual({ key: SPKI_K1 + v.active["verify-k1"].publicKey, seq: v.activeSeq });
            expect(bytesToHex(keys.ownerSecret)).toBe(v.owner["verify-k1"].privateKey);
            expect(keys.activePem).toBe(privateKeyPem(hexToBytes(v.active["verify-k1"].privateKey)));
        });

        it(`${v.name}: the root's other uses are the leading 32 bytes of their own hashes`, () => {
            const root = rootFrom(chain, secret());
            expect(bytesToHex(listLocator(chain, root))).toBe(v.listLocator);
            expect(bytesToHex(listKey(chain, root))).toBe(v.listKey);
            expect(bytesToHex(vaultWrapKey(chain, root, account))).toBe(v.vaultWrapKey);
            expect(bytesToHex(vaultSecretOf(chain, root, account))).toBe(v.vaultSecret);
            const all = [v.listLocator, v.listKey, v.vaultWrapKey, v.vaultSecret];
            for (const use of all) expect(use).toHaveLength(64);
            expect(new Set([...all, v.root.slice(0, 64), v.guestSeed.slice(0, 64), v.ownerSeed.slice(0, 64)]).size).toBe(7);
        });

        it(`${v.name}: the secret key shown for the root is the root, and typed back it is that root; W typed is not`, async () => {
            expect(exportedSecretKey(rootFrom(chain, secret()))).toBe(v.secretKey);
            expect(v.secretKey).toBe(v.root);
            expect(pasted(v.secretKey)).not.toBe(v.secretKey);
            expect(bytesToHex(rootFromSecretKey(secretKeyOf(pasted(v.secretKey))!))).toBe(v.root);
            // (By the page's way in, on the case's network.)
            const page = await pageOn(v.chainId);
            const byKey = await page.unlockWith(inPlaceOfPasskey(secretKeyOf(pasted(v.secretKey))!));
            expect(bytesToHex(byKey.root)).toBe(v.root);
            expect(byKey.guest.publicKey).toBe(SPKI_K1 + v.guest["verify-k1"].publicKey);
            // (W is never a secret key: typed as one it is a root of its own, and not this passkey's.)
            const byW = await page.unlockWith(inPlaceOfPasskey(secret()));
            expect(bytesToHex(byW.root)).toBe(v.secret);
            expect(bytesToHex(byW.root)).not.toBe(v.root);
            vi.unstubAllGlobals();
        });
    }
});

describe("suite 3: a secret key typed in place of a passkey is the root of the network it is typed on", () => {
    it("has a key typed on two networks, and a key as a person pastes it", () => {
        expect(VECTORS.secretKeys.length).toBeGreaterThanOrEqual(3);
        expect(new Set(VECTORS.secretKeys.map((k) => k.chainId)).size).toBeGreaterThanOrEqual(2);
        expect(VECTORS.secretKeys.some((k) => k.typed !== k.secretKey)).toBe(true);
    });

    for (const k of VECTORS.secretKeys) {
        const chain = hexToBytes(k.chainId);
        const account = BigInt(k.accountNumber);
        const [ownerSeq, activeSeq] = [BigInt(k.ownerSeq), BigInt(k.activeSeq)];

        it(`${k.name}: the 64 bytes typed are the root, and what the root makes is what the vectors say`, async () => {
            const typed = secretKeyOf(k.typed)!;
            expect(bytesToHex(typed)).toBe(k.secretKey);
            const root = rootFromSecretKey(typed);
            expect(bytesToHex(root)).toBe(k.root);
            expect(bytesToHex(root)).toBe(bytesToHex(typed));
            // (A copy: wiping what was typed leaves the root.)
            typed.fill(0);
            expect(bytesToHex(root)).toBe(k.root);
            const owner = ownerSeed(chain, root, account, ownerSeq);
            expect(bytesToHex(owner)).toBe(k.ownerSeed);
            expect(bytesToHex(activeSeed(chain, owner, account, activeSeq))).toBe(k.activeSeed);
            expect(bytesToHex(listLocator(chain, root))).toBe(k.listLocator);
            expect(bytesToHex(listKey(chain, root))).toBe(k.listKey);
            expect(bytesToHex(vaultWrapKey(chain, root, account))).toBe(k.vaultWrapKey);
            expect(bytesToHex(vaultSecretOf(chain, root, account))).toBe(k.vaultSecret);
            // By the page's way in, on the key's network: the root, the guest key and the account's two keys.
            const page = await pageOn(k.chainId);
            const byKey = await page.unlockWith(inPlaceOfPasskey(secretKeyOf(k.typed)!));
            expect(bytesToHex(byKey.root)).toBe(k.root);
            expect(byKey.guest.publicKey).toBe(SPKI_K1 + k.guest["verify-k1"].publicKey);
            const keys = accountKeys(byKey.chainId, byKey.root, k.account, ownerSeq, activeSeq);
            expect(keys.owner).toEqual({ key: SPKI_K1 + k.owner["verify-k1"].publicKey, seq: k.ownerSeq });
            expect(keys.active).toEqual({ key: SPKI_K1 + k.active["verify-k1"].publicKey, seq: k.activeSeq });
            // (Shown again, it is the key that was typed.)
            expect(exportedSecretKey(byKey.root)).toBe(k.secretKey);
            vi.unstubAllGlobals();
        });
    }

    it("the same key typed on two networks is the SAME root on both (it is the root), and other keys on each", async () => {
        const [here, there] = [VECTORS.secretKeys[0], VECTORS.secretKeys[1]];
        expect(here.secretKey).toBe(there.secretKey);
        expect(here.chainId).not.toBe(there.chainId);
        const one = await (await pageOn(here.chainId)).unlockWith(inPlaceOfPasskey(secretKeyOf(here.typed)!));
        const other = await (await pageOn(there.chainId)).unlockWith(inPlaceOfPasskey(secretKeyOf(there.typed)!));
        expect(bytesToHex(one.chainId)).toBe(here.chainId);
        expect(bytesToHex(other.chainId)).toBe(there.chainId);
        expect(bytesToHex(one.root)).toBe(here.secretKey);
        expect(bytesToHex(other.root)).toBe(bytesToHex(one.root));
        expect(accountKeys(other.chainId, other.root, "alice", 0n, 0n).owner.key).not.toBe(accountKeys(one.chainId, one.root, "alice", 0n, 0n).owner.key);
        expect(other.guest.publicKey).not.toBe(one.guest.publicKey);
        vi.unstubAllGlobals();
    });

    it("a passkey's answer on two networks is two DIFFERENT roots, so two different secret keys: the key shown on one opens nothing of the passkey's on the other", async () => {
        const [here, there] = [VECTORS.secretKeys[0].chainId, VECTORS.secretKeys[1].chainId];
        const answer = () => ({ first: new Uint8Array(32).fill(0xa1).buffer as ArrayBuffer });
        const pageHere = await pageOn(here);
        const one = await pageHere.unlockWith({ credentialId: Uint8Array.of(1), secret: pageHere.passkeySecret(answer())!, secretIs: "passkey" });
        const pageThere = await pageOn(there);
        const other = await pageThere.unlockWith({ credentialId: Uint8Array.of(1), secret: pageThere.passkeySecret(answer())!, secretIs: "passkey" });
        const [shownHere, shownThere] = [exportedSecretKey(one.root), exportedSecretKey(other.root)];
        expect(shownHere).not.toBe(shownThere);
        expect(shownHere).toBe(bytesToHex(rootFrom(hexToBytes(here), widened(new Uint8Array(32).fill(0xa1)))));
        expect(shownThere).toBe(bytesToHex(rootFrom(hexToBytes(there), widened(new Uint8Array(32).fill(0xa1)))));
        // (Neither is W: W is in no key that is shown.)
        const w = bytesToHex(widened(new Uint8Array(32).fill(0xa1)));
        expect([shownHere, shownThere]).not.toContain(w);
        // The key shown HERE, typed THERE: not the passkey's root there, and not its keys.
        const strayed = await pageThere.unlockWith(inPlaceOfPasskey(secretKeyOf(shownHere)!));
        expect(bytesToHex(strayed.root)).not.toBe(bytesToHex(other.root));
        expect(strayed.guest.publicKey).not.toBe(other.guest.publicKey);
        expect(accountKeys(strayed.chainId, strayed.root, "alice", 0n, 0n).owner.key).not.toBe(accountKeys(other.chainId, other.root, "alice", 0n, 0n).owner.key);
        vi.unstubAllGlobals();
    });
});

/** What `p` gives by this code: W of its answer, W's root on its network, that root as a secret key is written, and what it makes. */
const madeOf = (p: PasskeyCase): Required<PasskeyCase> => {
    const chain = hexToBytes(p.chainId);
    const secret = widened(hexToBytes(p.answer));
    const root = rootFrom(chain, secret);
    const keys = accountKeys(chain, root, p.account, BigInt(p.ownerSeq), BigInt(p.activeSeq));
    return {
        name: p.name,
        chainId: p.chainId,
        answer: p.answer,
        account: p.account,
        ownerSeq: p.ownerSeq,
        activeSeq: p.activeSeq,
        secret: bytesToHex(secret),
        secretKeyText: exportedSecretKey(root),
        root: bytesToHex(root),
        ownerPublicKey: keys.owner.key.slice(SPKI_K1.length),
        activePublicKey: keys.active.key.slice(SPKI_K1.length),
        guestPublicKey: publicKeyHex(guestSecret(chain, root)).slice(SPKI_K1.length),
    };
};

describe("suite 3: a passkey's answer, the secret W it is made into, and its root on a network written as a secret key", () => {
    // THE `passkeys` OF THE FILE ARE WRITTEN HERE AND NOWHERE ELSE: `VAULT_WRITE_VECTORS=1 yarn vitest run
    // src/passkey/derivation-v3.test.ts`. What each is OF (its name, network, answer, account, sequence numbers) is
    // kept; what is made of them is made again by this code. Nothing else of the file is touched.
    it.runIf(process.env.VAULT_WRITE_VECTORS === "1")("writes what this code makes of each passkey's answer", () => {
        writeFileSync(VECTORS_AT, JSON.stringify({ ...JSON.parse(readFileSync(VECTORS_AT, "utf8")), passkeys: VECTORS.passkeys.map(madeOf) }, null, 2) + "\n");
    });

    it("W is SHA-512 of the label and the 32 bytes, written out: no network is in it", () => {
        const answer = new Uint8Array(32).fill(0x5a);
        expect(bytesToHex(widened(answer))).toBe(bytesToHex(sha512(Uint8Array.from([...new TextEncoder().encode("psibase/vault/passkey-secret/v1\n"), ...answer]))));
        expect(widened(answer)).toHaveLength(64);
        for (const length of [0, 31, 33, 64]) expect(() => widened(new Uint8Array(length))).toThrow("32 bytes");
    });

    it("has at least two passkeys, on two networks", () => {
        expect(VECTORS.passkeys.length).toBeGreaterThanOrEqual(2);
        expect(new Set(VECTORS.passkeys.map((p) => p.chainId)).size).toBeGreaterThanOrEqual(2);
    });

    for (const p of VECTORS.passkeys) {
        it(`${p.name}: the answer makes this W, this root and these keys`, () => {
            expect(madeOf(p)).toEqual(p);
            expect(p.secret).toHaveLength(128);
            expect(p.root).toHaveLength(128);
        });

        it(`${p.name}: the passkey's root here, shown as a secret key and typed back, is the SAME root and the same owner and active keys`, async () => {
            const chain = hexToBytes(p.chainId);
            const page = await pageOn(p.chainId);
            // By the passkey: what the device answered, as the page reads it.
            const byPasskey = await page.unlockWith({ credentialId: Uint8Array.of(1), secret: page.passkeySecret({ first: hexToBytes(p.answer).buffer as ArrayBuffer })!, secretIs: "passkey" });
            // What was unlocked, shown: the text a person keeps. It is the root, and it is not W.
            const shown = exportedSecretKey(byPasskey.root);
            expect(shown).toBe(p.secretKeyText);
            expect(shown).toBe(p.root);
            expect(shown).not.toBe(p.secret);
            expect(shown).toMatch(/^[0-9a-f]{128}$/);
            // Typed back under "Other options", with no passkey.
            const byKey = await page.unlockWith(inPlaceOfPasskey(secretKeyOf(pasted(shown))!));
            expect(bytesToHex(byKey.root)).toBe(bytesToHex(byPasskey.root));
            expect(bytesToHex(byKey.root)).toBe(p.root);
            const [n, o, a] = [p.account, BigInt(p.ownerSeq), BigInt(p.activeSeq)];
            const keys = accountKeys(chain, byKey.root, n, o, a);
            const passkeys = accountKeys(chain, byPasskey.root, n, o, a);
            expect(keys.owner).toEqual(passkeys.owner);
            expect(keys.active).toEqual(passkeys.active);
            expect(keys.activePem).toBe(passkeys.activePem);
            expect(keys.owner.key).toBe(SPKI_K1 + p.ownerPublicKey);
            expect(keys.active.key).toBe(SPKI_K1 + p.activePublicKey);
            expect(byKey.guest.publicKey).toBe(byPasskey.guest.publicKey);
            expect(byKey.guest.publicKey).toBe(SPKI_K1 + p.guestPublicKey);
            vi.unstubAllGlobals();
        });
    }

    it("shows only a root: 64 bytes, as 128 small hex characters", () => {
        expect(exportedSecretKey(new Uint8Array(64).fill(0xab))).toBe("ab".repeat(64));
        for (const length of [0, 32, 63, 65]) expect(() => exportedSecretKey(new Uint8Array(length))).toThrow("64 bytes");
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

describe("suite 3: what is 64 bytes, and what a passkey gives", () => {
    const chain = new Uint8Array(32).fill(7);
    it("a root is made of 64 bytes and of nothing shorter, and every use of a root takes 64", () => {
        expect(() => rootFrom(chain, new Uint8Array(32))).toThrow("64 bytes");
        expect(rootFrom(chain, new Uint8Array(64))).toHaveLength(64);
        for (const length of [0, 32, 63, 65]) expect(() => rootFromSecretKey(new Uint8Array(length))).toThrow("64 bytes");
        const short = new Uint8Array(32);
        for (const use of [() => guestSecret(chain, short), () => ownerSeed(chain, short, 1n, 0n), () => activeSeed(chain, short, 1n, 0n), () => typeSeed(chain, short, 1n), () => listLocator(chain, short), () => listKey(chain, short), () => vaultWrapKey(chain, short, 1n), () => vaultSecretOf(chain, short, 1n)])
            expect(use).toThrow("64 bytes");
    });

    it("an owner private key does not lead to the active key: the active seed comes from the owner SEED", () => {
        const root = rootFrom(chain, new Uint8Array(64).fill(1));
        const n = accountNumber("alice");
        expect(() => activeSeed(chain, ownerSecret(chain, root, n, 0n), n, 0n)).toThrow("64 bytes");
    });

    it("the passkey's secret is its first answer made 64 bytes, whatever else it reports; a passkey that gives none gives nothing", () => {
        const first = new Uint8Array(32).fill(0xa1);
        const second = new Uint8Array(32).fill(0xb2);
        const want = bytesToHex(widened(first));
        expect(bytesToHex(passkeySecret({ first })!)).toBe(want);
        expect(bytesToHex(passkeySecret({ first, second })!)).toBe(want);
        expect(bytesToHex(passkeySecret({ first: new Uint8Array([9, ...first, 9]).subarray(1, 33) })!)).toBe(want);
        expect(bytesToHex(passkeySecret({ first: first.buffer })!)).toBe(want);
        expect(passkeySecret(undefined)).toBeUndefined();
        expect(passkeySecret({})).toBeUndefined();
        expect(passkeySecret({ second })).toBeUndefined();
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
            expect(bytesToHex(made.secret)).toBe(bytesToHex(widened(first)));
            expect(made.secretIs).toBe("passkey");
            const atMaking = await unlockWith(made);
            const keysAtMaking = accountKeys(atMaking.chainId, atMaking.root, "alice", 0n, 0n);
            const atUse = await unlockWith(await readPasskey());
            // (The page asks its host for the network once: whichever it is, the root is that network's root of W.)
            expect(bytesToHex(atUse.root)).toBe(bytesToHex(rootFrom(atUse.chainId, widened(first))));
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

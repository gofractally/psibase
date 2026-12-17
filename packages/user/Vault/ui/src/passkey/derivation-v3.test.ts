// @vitest-environment node
// THE SUITE-3 DERIVATION (account-keys.ts, signer-rules.ts; gofractally/psibase#2554) AGAINST VECTORS MADE APART FROM
// IT: `packages/user/Vault/vectors/derivation-v3.json`, written by a script of Python's standard library alone
// (hashlib and plain big-integer curve arithmetic), and read by the Rust tests too
// (rust/psibase_vault/tests/derivation_v3.rs). Every public key here is made with this page's curve library from the
// private key this code derives, so a vector that matches holds the hash chain, the reduction and the curve.
import { p256 } from "@noble/curves/p256";
import { p384 } from "@noble/curves/p384";
import { secp256k1 } from "@noble/curves/secp256k1";
import { sha512 } from "@noble/hashes/sha512";
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { readFileSync, readdirSync } from "node:fs";
import { beforeEach, describe, expect, it, vi } from "vitest";

import {
    SUITE,
    VERIFIER,
    accountKeys,
    accountNumber,
    activeSecret,
    activeSeed,
    guestSecret,
    listKey,
    listLocator,
    ownerSecret,
    ownerSeed,
    prfInputs,
    privateKeyPem,
    publicKeyHex,
    rootFrom,
    rootFromSecretKey,
    typeSeed,
    vaultSecretOf,
    vaultWrapKey,
} from "./account-keys";
import { combine } from "./fallback";
import { OnlyOneOutput, Unsupported, bothOutputs, createPasskey, readPasskey, unlockWith, unlockWithSecretKey } from "./passkey";
import { inPlaceOfPasskey, secretKeyOf } from "./secret-key";
import { ORDER, p256PrivateKey, p384PrivateKey, reduceWide, secp256k1PrivateKey } from "./signer-rules";

type Key = { curve: string; typeSeed: string; privateKey: string; publicKey: string };
type Keys = Record<string, Key>;
interface Case {
    name: string;
    chainId: string;
    out1: string;
    out2: string;
    typedSecret: string;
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
const VECTORS = JSON.parse(readFileSync(new URL("../../../vectors/derivation-v3.json", import.meta.url), "utf8")) as {
    suite: number;
    prfInputs: { first: string; second: string };
    verifiers: Record<string, { number: string; curve: string }>;
    cases: Case[];
    reductions: { curve: string; what: string; wide: string; privateKey: string }[];
};

/** Each key type: its label, its rule, and the compressed public key of a private key by this page's curve library. */
const TYPES = {
    "verify-k1": { label: VERIFIER.k1, rule: secp256k1PrivateKey, publicOf: (d: Uint8Array) => secp256k1.getPublicKey(d, true), order: ORDER.secp256k1, size: 32, wide: 48, curveOrder: secp256k1.CURVE.n },
    "verify-r1": { label: VERIFIER.r1, rule: p256PrivateKey, publicOf: (d: Uint8Array) => p256.getPublicKey(d, true), order: ORDER.p256, size: 32, wide: 48, curveOrder: p256.CURVE.n },
    "verify-384": { label: VERIFIER.p384, rule: p384PrivateKey, publicOf: (d: Uint8Array) => p384.getPublicKey(d, true), order: ORDER.p384, size: 48, wide: 72, curveOrder: p384.CURVE.n },
} as const;
const CURVE_TYPE: Record<string, keyof typeof TYPES> = { secp256k1: "verify-k1", "P-256": "verify-r1", "P-384": "verify-384" };

const SPKI_K1 = "3036301006072a8648ce3d020106052b8104000a032200";
const big = (bytes: Uint8Array) => BigInt("0x" + bytesToHex(bytes));

describe("suite 3: the vectors", () => {
    it("are of this suite, these two inputs of the passkey, and these key types by their services' account numbers", () => {
        expect(SUITE).toBe(3);
        expect(VECTORS.suite).toBe(3);
        const inputs = prfInputs();
        expect(Object.keys(inputs)).toEqual(["first", "second"]);
        expect(new TextDecoder().decode(inputs.first)).toBe(VECTORS.prfInputs.first);
        expect(new TextDecoder().decode(inputs.second)).toBe(VECTORS.prfInputs.second);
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
        const secret = () => Uint8Array.from([...hexToBytes(v.out1), ...hexToBytes(v.out2)]);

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

        it(`${v.name}: the secret typed in place of the passkey is the two answers it stands for`, async () => {
            expect(v.typedSecret).toBe(v.out1 + v.out2);
            // (As a person pastes it: capitals, spaces, line ends, 0x.)
            const pasted = `0x ${v.typedSecret.toUpperCase().match(/.{8}/g)!.join(" ")}\n`.replace(/ (?=.{60}$)/, "\n");
            expect(pasted).not.toBe(v.typedSecret);
            expect(bytesToHex(rootFromSecretKey(chain, secretKeyOf(pasted)!))).toBe(v.root);
            expect(bytesToHex(rootFrom(chain, bothOutputs({ first: hexToBytes(v.out1).buffer as ArrayBuffer, second: hexToBytes(v.out2).buffer as ArrayBuffer })!))).toBe(v.root);
            // (And by the page's own two ways in, on the network the page is on: it asks its host once, so the cases of one network.)
            if (v.chainId !== VECTORS.cases[0].chainId) return;
            vi.stubGlobal("fetch", async () => new Response(JSON.stringify(v.chainId)));
            const byKey = await unlockWithSecretKey(inPlaceOfPasskey(secretKeyOf(pasted)!));
            const byPasskey = await unlockWith({ credentialId: Uint8Array.of(1), secret: bothOutputs({ first: hexToBytes(v.out1).buffer as ArrayBuffer, second: hexToBytes(v.out2).buffer as ArrayBuffer })! });
            expect(bytesToHex(byKey.root)).toBe(v.root);
            expect(bytesToHex(byPasskey.root)).toBe(v.root);
            expect(byKey.guest.publicKey).toBe(SPKI_K1 + v.guest["verify-k1"].publicKey);
            expect(byPasskey.guest.publicKey).toBe(byKey.guest.publicKey);
            vi.unstubAllGlobals();
        });
    }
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

describe("suite 3: what is 64 bytes and what is refused", () => {
    const chain = new Uint8Array(32).fill(7);
    it("a root is made of 64 bytes and of nothing shorter, and every use of a root takes 64", () => {
        expect(() => rootFrom(chain, new Uint8Array(32))).toThrow("64 bytes");
        expect(rootFrom(chain, new Uint8Array(64))).toHaveLength(64);
        const short = new Uint8Array(32);
        for (const use of [() => guestSecret(chain, short), () => ownerSeed(chain, short, 1n, 0n), () => activeSeed(chain, short, 1n, 0n), () => typeSeed(chain, short, 1n), () => listLocator(chain, short), () => listKey(chain, short), () => vaultWrapKey(chain, short, 1n), () => vaultSecretOf(chain, short, 1n)])
            expect(use).toThrow("64 bytes");
    });

    it("an owner private key does not lead to the active key: the active seed comes from the owner SEED", () => {
        const root = rootFrom(chain, new Uint8Array(64).fill(1));
        const n = accountNumber("alice");
        expect(() => activeSeed(chain, ownerSecret(chain, root, n, 0n), n, 0n)).toThrow("64 bytes");
    });

    it("the passkey's secret is its first answer then its second; a passkey that gives neither gives nothing", () => {
        const first = new Uint8Array(32).fill(0xa1);
        const second = new Uint8Array(32).fill(0xb2);
        expect(bytesToHex(bothOutputs({ first, second })!)).toBe("a1".repeat(32) + "b2".repeat(32));
        expect(bytesToHex(bothOutputs({ first: first.buffer, second: new Uint8Array([9, ...second, 9]).subarray(1, 33) })!)).toBe("a1".repeat(32) + "b2".repeat(32));
        expect(bothOutputs(undefined)).toBeUndefined();
        expect(bothOutputs({})).toBeUndefined();
    });

    it("a passkey that answers only the first input is REFUSED, in a person's words, and nothing is made of the one answer", () => {
        const first = new Uint8Array(32).fill(0xa1);
        for (const results of [{ first }, { first, second: new Uint8Array(31) }, { first: new Uint8Array(31), second: new Uint8Array(32) }]) {
            expect(() => bothOutputs(results)).toThrow(OnlyOneOutput);
            expect(() => bothOutputs(results)).toThrow(Unsupported);
            expect(() => bothOutputs(results)).toThrow("This passkey gave only part of the secret your keys are made from, so it can't be used here. Use a passkey kept by another device or password manager.");
        }
    });

    describe("at the device", () => {
        const first = new Uint8Array(32).fill(0xa1);
        let noPrfAsked: number;
        beforeEach(() => {
            noPrfAsked = 0;
        });
        const device = (results: Record<string, unknown>, discarded: string[] = []) => {
            vi.stubGlobal("window", { location: { hostname: "vault.example" }, PublicKeyCredential: { signalUnknownCredential: async (o: { credentialId: string }) => void discarded.push(o.credentialId) } });
            const credential = { rawId: Uint8Array.of(9, 9).buffer, response: { userHandle: new ArrayBuffer(0) }, getClientExtensionResults: () => ({ prf: { enabled: true, results } }) };
            vi.stubGlobal("navigator", { credentials: { get: async () => credential, create: async () => credential } });
        };

        it("a use of a passkey that gives one answer is refused, and is not taken for a passkey with no secret", async () => {
            device({ first: first.buffer });
            const { onPasskeyWithoutSecret } = await import("./passkey");
            onPasskeyWithoutSecret(async () => {
                noPrfAsked++;
                return new Uint8Array(64);
            });
            await expect(readPasskey()).rejects.toBeInstanceOf(OnlyOneOutput);
            expect(noPrfAsked).toBe(0);
            onPasskeyWithoutSecret(undefined);
        });

        it("a passkey just made that gives one answer is refused and not left in the password manager", async () => {
            const discarded: string[] = [];
            device({ first: first.buffer }, discarded);
            await expect(createPasskey("example", { name: "alice@07", displayName: "alice" }, () => undefined)).rejects.toBeInstanceOf(OnlyOneOutput);
            expect(discarded).toEqual(["CQk"]);
        });

        it("a passkey that gives both is used: 64 bytes at the making and at a use", async () => {
            device({ first: first.buffer, second: new Uint8Array(32).fill(0xb2).buffer });
            const want = "a1".repeat(32) + "b2".repeat(32);
            expect(bytesToHex((await readPasskey()).secret)).toBe(want);
            expect(bytesToHex((await createPasskey("example", { name: "alice@07", displayName: "alice" }, () => undefined)).secret)).toBe(want);
        });
    });

    it("a passkey with no secret at all stands in 64 bytes for the two answers (its password's keyed hash)", () => {
        const secret = combine("credential-id", Uint8Array.of(1, 2, 3), new Uint8Array(32).fill(5));
        expect(secret).toHaveLength(64);
        // (HMAC-SHA-512, key 05 x32, message "psibase/passkey-fallback/credential-id/v1" || 01 02 03: worked out with Python's hmac.)
        expect(bytesToHex(secret)).toBe("1c5cd4ed371dc3a020a54ab964494f47a6e3ee4aedced526c3dbc25be67c363abccafaf410923aad8a70824b6670077a8260729902a59f8e6d02e3b291f30162");
        expect(rootFrom(chain, secret)).toHaveLength(64);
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

// What the vault does with an unlocked secret (gofractally/psibase#2334,
// sections 3 to 5): finds the key a reference names, among the caller's own
// and nobody else's, and uses it. A private key never leaves this module;
// what comes out is a public key, a signature or derived bytes.
//
// The caller is `owner`: the service Supervisor says is calling. A sub-seed
// is the owner's by construction (the owner is an input to it), so there is
// no table of who may use what and nothing to look up: another service
// naming the same seed gets another key.
import { p256 } from "@noble/curves/p256";
import { schnorr, secp256k1 } from "@noble/curves/secp256k1";
import { randomBytes } from "@noble/hashes/utils";
import { HDKey } from "@scure/bip32";
import { mnemonicToSeedSync, validateMnemonic } from "@scure/bip39";
import { wordlist } from "@scure/bip39/wordlists/english";

import {
    type Scope,
    type Slip10Key,
    type Suite,
    bip32Derive,
    bip32Master,
    erasableSubSeed,
    fixedSubSeed,
    serviceSecret,
    settingsKey,
    phraseOf,
    slip10P256Derive,
    slip10P256Master,
    suiteFault,
} from "./derive";

export interface KeyRef {
    /** The sub-seed's name, in the owner's own space. */
    seed: string;
    suite: Suite;
    path: number[];
    /** secp256k1 only: an x-only tweak added to the key at use. */
    tweak?: Uint8Array;
    /** Refused if the key is not this one (compressed SEC1). */
    expected?: Uint8Array;
}

export class VaultError extends Error {
    constructor(
        readonly code:
            | "locked"
            | "no-key"
            | "wrong-passkey"
            | "invalid-input"
            | "unsupported-suite"
            | "expected-public-key-mismatch"
            /** This place holds one app's keys, and another service's were asked for; or the vault's own storage is needed and this is not it. */
            | "not-here"
            /** Under the dock's pages, the dock's grant is there and carries no vault secret (it was placed before one was carried, or from a vault P was not in): entering the dock again places one that does. */
            | "no-secret"
            /** The account has published no key roots: there is no key of it, and nothing stands in for one. */
            | "no-roots",
        message: string,
        /** What the one who asked can act on, beside the words: never anything secret. */
        readonly detail?: Record<string, unknown>,
    ) {
        super(message);
        this.name = "VaultError";
    }
}

/**
 * Names of this form are hierarchies brought in from outside as a BIP39
 * phrase, which the vault keeps (they cannot be derived). Every other name
 * is a sub-seed derived from V. The two never share a name, so bringing a
 * phrase in can never change the keys an app already has.
 */
export const IMPORTED = "imported/";

/**
 * Names of this form are erasable sub-seeds: each depends on 32 random
 * bytes the vault keeps, and is gone, with every key under it, once those
 * are deleted. A name of this kind that has nothing kept for it is an
 * error, never a quiet fall back to a sub-seed that cannot be destroyed.
 */
export const ERASABLE = "erasable/";

/** A BIP39 phrase in the English word list, normalized; nothing if it is not one. */
export const cleanPhrase = (text: string): string | undefined => {
    const phrase = text.trim().toLowerCase().split(/\s+/).join(" ");
    return validateMnemonic(phrase, wordlist) ? phrase : undefined;
};

const K1_N = secp256k1.CURVE.n;
const big = (bytes: Uint8Array) =>
    BigInt("0x" + Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join(""));
const bytes32 = (n: bigint) => {
    const out = new Uint8Array(32);
    for (let i = 31; i >= 0; --i) {
        out[i] = Number(n & 0xffn);
        n >>= 8n;
    }
    return out;
};
const same = (a: Uint8Array, b: Uint8Array) =>
    a.length === b.length && a.every((v, i) => v === b[i]);
const is32 = (b: unknown): b is Uint8Array => b instanceof Uint8Array && b.length === 32;

/**
 * The x-only tweak of BIP341, as arithmetic only: the even-Y form of the
 * key, plus the tweak, modulo the order. The caller computed the tweak.
 */
export const tweakXOnly = (secret: Uint8Array, tweak: Uint8Array): Uint8Array => {
    const t = big(tweak);
    if (!is32(tweak) || t >= K1_N)
        throw new VaultError("invalid-input", "the tweak is not below the curve's order");
    let d = big(secret);
    // Odd Y: use the negated key, whose point has the same x and even Y.
    if (secp256k1.getPublicKey(secret, true)[0] === 3) d = K1_N - d;
    const tweaked = (d + t) % K1_N;
    if (tweaked === 0n) throw new VaultError("invalid-input", "the tweaked key is zero");
    return bytes32(tweaked);
};

/**
 * One account's vault, unlocked, as one service may use it. Masters are
 * kept for the life of this object: making one is the slow step (the
 * BIP39 seed), and a page asks for many keys under the same seed.
 */
export class Keys {
    private k1 = new Map<string, HDKey>();
    private r1 = new Map<string, Slip10Key>();

    /**
     * Set where this object is ONE service's keys only (an app's partition,
     * which was given that service's secret and not V): the service.
     */
    private only?: string;

    constructor(
        /** V; or, with `forService`, one service's secret. */
        private readonly v: Uint8Array,
        private readonly scope: Scope,
        /** Phrases brought in from outside, by `${owner}\n${name}`. */
        private readonly imported: ReadonlyMap<string, string> = new Map(),
        /** The kept bytes of erasable sub-seeds, by `${owner}\n${name}`. */
        private readonly erasable: ReadonlyMap<string, Uint8Array> = new Map(),
    ) {}

    /**
     * The keys of one service, from that service's secret (V_S) and its own
     * entries of the vault's state: what an app's partition holds. Any
     * other owner's keys are not here (`not-here`).
     */
    static forService(
        service: string,
        vs: Uint8Array,
        scope: Scope,
        imported: ReadonlyMap<string, string> = new Map(),
        erasable: ReadonlyMap<string, Uint8Array> = new Map(),
    ): Keys {
        const keys = new Keys(vs, scope, imported, erasable);
        keys.only = service;
        return keys;
    }

    /** The owner's own secret, from which its sub-seeds are made. */
    private secretOf(owner: string): Uint8Array {
        if (this.only === undefined) return serviceSecret(this.v, this.scope, owner);
        if (owner !== this.only)
            throw new VaultError("not-here", `the keys of ${owner} are not kept under this app's pages in this browser`, { service: owner });
        return this.v;
    }

    private subSeed(owner: string, seed: string) {
        if (seed.startsWith(IMPORTED))
            throw new VaultError("unsupported-suite", "an imported phrase is a secp256k1 hierarchy");
        if (seed.startsWith(ERASABLE)) {
            const e = this.erasable.get(`${owner}\n${seed}`);
            if (!e)
                throw new VaultError("invalid-input", "that sub-seed was destroyed, or was never made");
            return erasableSubSeed(this.secretOf(owner), this.scope, owner, seed, e);
        }
        return fixedSubSeed(this.secretOf(owner), this.scope, owner, seed);
    }

    /** The owner's settings key (derive.ts `settingsKey`). */
    settingsKey(owner: string): Uint8Array {
        return settingsKey(this.secretOf(owner), this.scope, owner);
    }

    /** The owner's erasable sub-seeds that still exist, by name. */
    listErasable(owner: string): string[] {
        const prefix = `${owner}\n`;
        return [...this.erasable.keys()].filter((k) => k.startsWith(prefix)).map((k) => k.slice(prefix.length));
    }

    private importedPhrase(owner: string, seed: string) {
        const phrase = this.imported.get(`${owner}\n${seed}`);
        if (!phrase) throw new VaultError("invalid-input", "there is no such imported phrase");
        return phrase;
    }

    private k1Node(owner: string, ref: KeyRef): HDKey {
        const id = `${owner}\n${ref.seed}`;
        let master = this.k1.get(id);
        if (!master) {
            master = ref.seed.startsWith(IMPORTED)
                ? HDKey.fromMasterSeed(mnemonicToSeedSync(this.importedPhrase(owner, ref.seed)))
                : bip32Master(this.subSeed(owner, ref.seed));
            this.k1.set(id, master);
        }
        return bip32Derive(master, ref.path);
    }

    /** The owner's imported phrases, by name. */
    listImported(owner: string): string[] {
        const prefix = `${owner}\n`;
        return [...this.imported.keys()].filter((k) => k.startsWith(prefix)).map((k) => k.slice(prefix.length));
    }

    /** The private scalar a reference names, and its compressed public key. */
    private secret(owner: string, ref: KeyRef): { secret: Uint8Array; publicKey: Uint8Array } {
        let secret: Uint8Array;
        let publicKey: Uint8Array;
        if (ref.suite === "bip39-bip32-k1-v1") {
            secret = this.k1Node(owner, ref).privateKey!;
            if (ref.tweak) secret = tweakXOnly(secret, ref.tweak);
            publicKey = secp256k1.getPublicKey(secret, true);
        } else if (ref.suite === "slip10-p256-v1") {
            if (ref.tweak)
                throw new VaultError("invalid-input", "a tweak applies to secp256k1 keys only");
            const id = `${owner}\n${ref.seed}`;
            let master = this.r1.get(id);
            if (!master)
                this.r1.set(id, (master = slip10P256Master(this.subSeed(owner, ref.seed))));
            secret = slip10P256Derive(master, ref.path).key;
            publicKey = p256.getPublicKey(secret, true);
        } else {
            // THE RULE'S OWN SENTENCE (derive.ts `suiteFault`): what names no suite is told that a key names one,
            // and is not called a word. (A word the rule knows and no key is made for here would be named.) No
            // request comes this far: its key's suite is judged first, by the same rule (answer.ts `refOf`).
            throw new VaultError("unsupported-suite", suiteFault(ref.suite) ?? `unsupported suite ${String(ref.suite)}`);
        }
        if (ref.expected && !same(ref.expected, publicKey))
            throw new VaultError(
                "expected-public-key-mismatch",
                "the key is not the one that was expected",
            );
        return { secret, publicKey };
    }

    /** Compressed SEC1. */
    publicKey(owner: string, ref: KeyRef): Uint8Array {
        return this.secret(owner, ref).publicKey;
    }

    /**
     * The extended public key at a path, in BIP32's serialization. It
     * reveals every non-hardened key below it, and nothing of any other
     * service's: their sub-seeds are different.
     */
    extendedPublic(owner: string, ref: KeyRef): string {
        if (ref.suite !== "bip39-bip32-k1-v1" || ref.tweak)
            throw new VaultError(
                "unsupported-suite",
                "an extended public key is a secp256k1 hierarchy's",
            );
        return this.k1Node(owner, ref).publicExtendedKey;
    }

    /**
     * ECDSA over the 32 bytes given, with no further hashing. Deterministic
     * nonce (RFC 6979), low S; 64 bytes, r || s. Checked against the public
     * key before it is returned.
     */
    signEcdsaDigest(owner: string, ref: KeyRef, digest: Uint8Array): Uint8Array {
        if (!is32(digest)) throw new VaultError("invalid-input", "a digest is 32 bytes");
        const { secret, publicKey } = this.secret(owner, ref);
        const curve = ref.suite === "slip10-p256-v1" ? p256 : secp256k1;
        const signature = curve.sign(digest, secret, { lowS: true }).toCompactRawBytes();
        if (!curve.verify(signature, digest, publicKey, { lowS: true }))
            throw new Error("the signature did not verify");
        return signature;
    }

    /** BIP340 over exactly 32 bytes; the auxiliary randomness is the vault's. */
    signSchnorr(owner: string, ref: KeyRef, message: Uint8Array): Uint8Array {
        if (ref.suite !== "bip39-bip32-k1-v1")
            throw new VaultError("unsupported-suite", "Schnorr signatures are secp256k1's");
        if (!is32(message)) throw new VaultError("invalid-input", "a message is 32 bytes");
        const { secret, publicKey } = this.secret(owner, ref);
        const signature = schnorr.sign(message, secret, randomBytes(32));
        if (!schnorr.verify(signature, message, publicKey.slice(1)))
            throw new Error("the signature did not verify");
        return signature;
    }

    /**
     * The 24 words of one of the owner's secp256k1 hierarchies. This is
     * private material: only the vault's own export page calls it, after
     * its prompt and a passkey check, and shows the words on the vault's
     * origin. It is not reachable from the frame.
     */
    phrase(owner: string, seed: string): string {
        return seed.startsWith(IMPORTED)
            ? this.importedPhrase(owner, seed)
            : phraseOf(this.subSeed(owner, seed));
    }
}

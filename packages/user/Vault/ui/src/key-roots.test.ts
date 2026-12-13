// The key roots (key-roots.ts): BIP32's own vectors for the two CKD functions, the properties the design rests on,
// what it costs, and the vectors this code shares with rust/psibase_app_keys (same inputs, same bytes).
//
//   KEY_ROOTS_WRITE_VECTORS=1 yarn vitest run src/key-roots.test.ts     writes vectors/cross.json again (then run the
//                                                                      Rust tests: they must agree with what was written)
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { secp256k1 } from "@noble/curves/secp256k1";
import { hmac } from "@noble/hashes/hmac";
import { sha256 } from "@noble/hashes/sha256";
import { sha512 } from "@noble/hashes/sha512";
import { bytesToHex, hexToBytes, randomBytes, utf8ToBytes } from "@noble/hashes/utils";
import { createBase58check } from "@scure/base";
import { HDKey } from "@scure/bip32";
import { describe, expect, it } from "vitest";

import { accountNumber } from "./derive";
import {
    type AppScope,
    HARDENED,
    KeyRootError,
    type Xprv,
    type Xpub,
    appNumber,
    appPath,
    appPrivate,
    appPublic,
    appSecret,
    boxOpen,
    boxSeal,
    ckdPriv,
    ckdPrivWith,
    ckdPub,
    ckdPubWith,
    decapsulate,
    decodeXpub,
    encapsulate,
    encodeXpub,
    publicOf,
    rootFromChild,
    rootPrivate,
    sealTo,
    signFor,
    signedDigest,
    verifyFor,
} from "./key-roots";

const VECTORS = fileURLToPath(new URL("../../../../../rust/psibase_app_keys/vectors/", import.meta.url));
const N = secp256k1.CURVE.n;
const hex = bytesToHex;
const bytes32 = (n: bigint) => hexToBytes(n.toString(16).padStart(64, "0"));
const code = (run: () => unknown): string => {
    try {
        run();
    } catch (e) {
        return e instanceof KeyRootError ? e.code : `other: ${String(e)}`;
    }
    return "";
};

// ------------------------------------------------------------ BIP32's own

const b58 = createBase58check(sha256);
/** An extended key of BIP32's serialization: its chain code and key (a private key without its leading zero). */
const parse = (text: string) => {
    const raw = b58.decode(text);
    expect(raw.length).toBe(78);
    const chainCode = raw.slice(13, 45);
    const key = raw.slice(45);
    return text.startsWith("xprv") ? { chainCode, key: key.slice(1) } : { chainCode, key };
};
const indexOf = (step: string) => (step.endsWith("h") ? Number(step.slice(0, -1)) + HARDENED : Number(step));

interface Bip32 {
    vectors: { vector: number; seed: string; chains: { path: string; xprv: string; xpub: string }[] }[];
}
const bip32 = JSON.parse(readFileSync(`${VECTORS}bip32.json`, "utf8")) as Bip32;

describe("BIP32's test vectors 1 to 4", () => {
    let steps = 0;
    let publicSteps = 0;
    for (const vector of bip32.vectors) {
        it(`vector ${vector.vector}: every chain, by CKDpriv; every non-hardened step also by CKDpub from the parent's public key`, () => {
            const i = hmac(sha512, utf8ToBytes("Bitcoin seed"), hexToBytes(vector.seed));
            const byPath = new Map<string, Xprv>([["m", { key: i.slice(0, 32), chainCode: i.slice(32) }]]);
            for (const chain of vector.chains) {
                const want = parse(chain.xprv);
                const wantPublic = parse(chain.xpub);
                if (chain.path !== "m") {
                    const at = chain.path.lastIndexOf("/");
                    const parent = byPath.get(chain.path.slice(0, at))!;
                    const index = indexOf(chain.path.slice(at + 1));
                    byPath.set(chain.path, ckdPriv(parent, index));
                    ++steps;
                    if (index < HARDENED) {
                        const child = ckdPub(publicOf(parent), index);
                        expect(hex(child.key)).toBe(hex(wantPublic.key));
                        expect(hex(child.chainCode)).toBe(hex(wantPublic.chainCode));
                        ++publicSteps;
                    } else {
                        expect(code(() => ckdPub(publicOf(parent), index))).toBe("invalid-input");
                    }
                }
                const got = byPath.get(chain.path)!;
                expect(hex(got.key)).toBe(hex(want.key));
                expect(hex(got.chainCode)).toBe(hex(want.chainCode));
                expect(hex(publicOf(got).key)).toBe(hex(wantPublic.key));
                expect(hex(wantPublic.chainCode)).toBe(hex(want.chainCode));
            }
        });
    }
    it("that was 13 derived keys, 6 of them also by public derivation", () => {
        expect([steps, publicSteps]).toEqual([13, 6]);
    });

    it("and the library the vault's wallets use (@scure/bip32) gives the same children as this code, public and private, for random parents", () => {
        for (let n = 0; n < 50; ++n) {
            const master = HDKey.fromMasterSeed(randomBytes(32));
            const index = Number(BigInt("0x" + hex(randomBytes(4))) & 0x7fffffffn);
            const theirs = master.deriveChild(index);
            const parent: Xprv = { key: master.privateKey!, chainCode: master.chainCode! };
            const ours = ckdPriv(parent, index);
            expect(hex(ours.key)).toBe(hex(theirs.privateKey!));
            expect(hex(ours.chainCode)).toBe(hex(theirs.chainCode!));
            expect(hex(ckdPub(publicOf(parent), index).key)).toBe(hex(theirs.publicKey!));
        }
    });
});

// ------------------------------------------------------------- the roots

const CHAIN = new Uint8Array(32).fill(7);
const P = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
const roots = (p: Uint8Array = P, account = "alice", chain: Uint8Array = CHAIN) => {
    const enc = rootPrivate(p, chain, account, "enc");
    const sig = rootPrivate(p, chain, account, "sig");
    return { enc, sig, encPublic: publicOf(enc), sigPublic: publicOf(sig) };
};
const scope = (app: string, account = "alice"): AppScope => ({ chainId: CHAIN, account: accountNumber(account), app: appNumber(app) });
const randomApp = () => (BigInt("0x" + hex(randomBytes(8))) % ((1n << 64n) - 1n)) + 1n;

describe("the two roots", () => {
    it("are a hardened derivation from P: another P, account, chain or kind gives an unrelated root; the same gives the same", () => {
        const a = roots();
        const again = roots();
        expect(hex(a.enc.key)).toBe(hex(again.enc.key));
        expect(hex(a.enc.chainCode)).toBe(hex(again.enc.chainCode));
        const all = [a.enc, a.sig, roots(new Uint8Array(32).fill(9)).enc, roots(P, "bob").enc, roots(P, "alice", new Uint8Array(32).fill(8)).enc];
        expect(new Set(all.map((x) => hex(x.key))).size).toBe(5);
        expect(new Set(all.map((x) => hex(x.chainCode))).size).toBe(5);
        for (const x of all) expect(BigInt("0x" + hex(x.key)) > 0n && BigInt("0x" + hex(x.key)) < N).toBe(true);
    });

    it("are not any key the vault already makes from P: the account's keys, an app's secret, a settings key", async () => {
        const { serviceSecret, settingsKey } = await import("./derive");
        const s = { chainId: CHAIN, account: "alice" };
        const vs = serviceSecret(P, s, "chat");
        const others = [hex(vs), hex(settingsKey(vs, s, "chat")), hex(P)];
        const r = roots();
        for (const mine of [r.enc.key, r.enc.chainCode, r.sig.key, r.sig.chainCode]) expect(others).not.toContain(hex(mine));
    });

    it("a root as the chain holds it is 65 bytes, and one that is not a point of the curve is refused before anything is made from it", () => {
        const r = roots();
        const wire = encodeXpub(r.encPublic);
        expect(wire.length).toBe(65);
        expect(hex(decodeXpub(wire).key)).toBe(hex(r.encPublic.key));
        expect(code(() => decodeXpub(wire.slice(1)))).toBe("invalid-input");
        const off = wire.slice();
        off[0] = 4;
        expect(code(() => decodeXpub(off))).toBe("invalid-key");
        // x = 5 is not the x of a point of secp256k1 (5^3 + 7 is not a square mod p).
        const notOnCurve = new Uint8Array(65);
        notOnCurve[0] = 2;
        notOnCurve[32] = 5;
        expect(code(() => decodeXpub(notOnCurve))).toBe("invalid-key");
        expect(code(() => decodeXpub(new Uint8Array(65)))).toBe("invalid-key");
    });
});

describe("an app's key", () => {
    it("the path is the app's number, 22 + 21 + 21 bits from the top, every step non-hardened, and no two numbers share one", () => {
        expect(appPath(1n)).toEqual([0, 0, 1]);
        expect(appPath((1n << 64n) - 1n)).toEqual([0x3fffff, 0x1fffff, 0x1fffff]);
        expect(appPath((5n << 42n) | (6n << 21n) | 7n)).toEqual([5, 6, 7]);
        for (let n = 0; n < 200; ++n) {
            const app = randomApp();
            const [a, b, c] = appPath(app);
            expect(a < HARDENED && b < HARDENED && c < HARDENED).toBe(true);
            expect((BigInt(a) << 42n) | (BigInt(b) << 21n) | BigInt(c)).toBe(app);
        }
        expect(code(() => appPath(0n))).toBe("invalid-input");
        expect(code(() => appPath(1n << 64n))).toBe("invalid-input");
    });

    it("PROPERTY: for random roots and random apps, the public key anybody derives is the public key of the private key the vault derives", () => {
        for (let n = 0; n < 100; ++n) {
            const r = roots(randomBytes(32));
            const app = randomApp();
            for (const [xprv, xpub] of [[r.enc, r.encPublic], [r.sig, r.sigPublic]] as [Xprv, Xpub][]) {
                expect(hex(secp256k1.getPublicKey(appPrivate(xprv, app), true))).toBe(hex(appPublic(xpub, app)));
            }
        }
    });

    it("another app, another account, the other root: another key", () => {
        const r = roots();
        const keys = [
            appPublic(r.encPublic, appNumber("chat")),
            appPublic(r.encPublic, appNumber("forum")),
            appPublic(r.encPublic, appNumber("chat") + 1n),
            appPublic(r.sigPublic, appNumber("chat")),
            appPublic(roots(P, "bob").encPublic, appNumber("chat")),
        ];
        expect(new Set(keys.map(hex)).size).toBe(5);
    });

    it("a step that has no key (I_L not below the order; the point at infinity; the scalar zero) fails as BIP32 says, on both sides, and is not passed over", () => {
        const r = roots();
        const point = secp256k1.ProjectivePoint.fromHex(r.encPublic.key);
        const d = BigInt("0x" + hex(r.enc.key));
        const withLeft = (left: bigint) => Uint8Array.from([...bytes32(left), ...new Uint8Array(32).fill(1)]);
        // I_L >= n.
        expect(code(() => ckdPubWith(point, withLeft(N)))).toBe("invalid-child");
        expect(code(() => ckdPrivWith(d, withLeft(N)))).toBe("invalid-child");
        expect(code(() => ckdPubWith(point, withLeft((1n << 256n) - 1n)))).toBe("invalid-child");
        // I_L = n - d: the child would be the scalar zero, the point at infinity.
        expect(code(() => ckdPubWith(point, withLeft(N - d)))).toBe("invalid-child");
        expect(code(() => ckdPrivWith(d, withLeft(N - d)))).toBe("invalid-child");
        // The largest tweak that has a key, and zero (the parent's own key again), are keys on both sides alike.
        for (const left of [N - 1n, 0n, 1n]) {
            if (left === N - d) continue;
            expect(hex(secp256k1.getPublicKey(ckdPrivWith(d, withLeft(left)).key, true))).toBe(hex(ckdPubWith(point, withLeft(left)).key));
        }
    });
});

describe("WHAT IT COSTS: the published root and one app's private key are the root's private key", () => {
    it("from ONE leaked child key and the public extended key, the parent's private key; and so the account's key in every other app", () => {
        const r = roots();
        const app = appNumber("chat");
        const [i1, i2, i3] = appPath(app);
        // Suppose Chat's code were ever handed its own private key ...
        const leaked = appPrivate(r.enc, app);
        // ... then with the chain's row (public) each step is undone ...
        const p1 = ckdPub(r.encPublic, i1);
        const p2 = ckdPub(p1, i2);
        const d2 = rootFromChild(leaked, p2, i3);
        const d1 = rootFromChild(d2, p1, i2);
        const recovered = rootFromChild(d1, r.encPublic, i1);
        expect(hex(recovered)).toBe(hex(r.enc.key));
        // ... and the account's private key in an app that never leaked anything is made.
        const forum = appPrivate({ key: recovered, chainCode: r.encPublic.chainCode }, appNumber("forum"));
        expect(hex(secp256k1.getPublicKey(forum, true))).toBe(hex(appPublic(r.encPublic, appNumber("forum"))));
    });

    it("the two roots are apart: the sealing root, even whole, gives nothing of the signing root", () => {
        const r = roots();
        expect(hex(r.enc.key)).not.toBe(hex(r.sig.key));
        expect(hex(appPublic(r.encPublic, appNumber("chat")))).not.toBe(hex(appPublic(r.sigPublic, appNumber("chat"))));
    });
});

// ------------------------------------------------------- sealing, signing

const LABEL = utf8ToBytes("note/1");

describe("sealing to an app's key", () => {
    const r = roots();
    const chat = scope("chat");
    const key = appPublic(r.encPublic, chat.app);
    const secret = () => appPrivate(r.enc, chat.app);

    it("the sender, from the public key alone, and the vault, from the private key, make the same secret; a fresh one-time key makes another", () => {
        const a = encapsulate(key, chat, LABEL, randomBytes(32));
        const b = encapsulate(key, chat, LABEL, randomBytes(32));
        expect(hex(decapsulate(secret(), chat, LABEL, a.eph))).toBe(hex(a.secret));
        expect(hex(a.secret)).not.toBe(hex(b.secret));
        expect(a.secret.length).toBe(32);
    });

    it("the secret is bound to the label (the message type), the app, the account and the network: any other gives another secret", () => {
        const sent = encapsulate(key, chat, LABEL, randomBytes(32));
        const others = [
            decapsulate(secret(), chat, utf8ToBytes("note/2"), sent.eph),
            decapsulate(secret(), chat, new Uint8Array(), sent.eph),
            decapsulate(secret(), { ...chat, app: appNumber("forum") }, LABEL, sent.eph),
            decapsulate(secret(), { ...chat, account: accountNumber("bob") }, LABEL, sent.eph),
            decapsulate(secret(), { ...chat, chainId: new Uint8Array(32).fill(8) }, LABEL, sent.eph),
            // Another app's key of the same account (what app Y's operation would use):
            decapsulate(appPrivate(r.enc, appNumber("forum")), { ...chat, app: appNumber("forum") }, LABEL, sent.eph),
            decapsulate(appPrivate(r.enc, appNumber("forum")), chat, LABEL, sent.eph),
            // The signing root's child is not the sealing key:
            decapsulate(appPrivate(r.sig, chat.app), chat, LABEL, sent.eph),
        ];
        for (const other of others) expect(hex(other)).not.toBe(hex(sent.secret));
    });

    it("a one-time key that is not a point of the curve, or a context over 256 bytes, is refused", () => {
        const bad = new Uint8Array(33);
        bad[0] = 2;
        bad[32] = 5;
        expect(code(() => decapsulate(secret(), chat, LABEL, bad))).toBe("invalid-key");
        expect(code(() => decapsulate(secret(), chat, LABEL, new Uint8Array(33)))).toBe("invalid-key");
        expect(code(() => decapsulate(secret(), chat, LABEL, new Uint8Array(32)))).toBe("invalid-input");
        expect(code(() => decapsulate(secret(), chat, new Uint8Array(257), encapsulate(key, chat, LABEL, randomBytes(32)).eph))).toBe("invalid-input");
        expect(code(() => encapsulate(key, chat, LABEL, new Uint8Array(32)))).toBe("invalid-key");
    });

    it("a box opens with its secret and label, and with nothing else; a changed box does not open", async () => {
        const note = utf8ToBytes("for bob, who has never opened this app");
        const sealed = await sealTo(key, chat, LABEL, note, randomBytes(32));
        const eph = sealed.slice(0, 33);
        const box = sealed.slice(33);
        const opened = await boxOpen(decapsulate(secret(), chat, LABEL, eph), LABEL, box);
        expect(hex(opened)).toBe(hex(note));
        // The secret a wrong label gives does not open it, and the right secret under a wrong label does not either.
        await expect(boxOpen(decapsulate(secret(), chat, utf8ToBytes("note/2"), eph), utf8ToBytes("note/2"), box)).rejects.toThrow();
        await expect(boxOpen(decapsulate(secret(), chat, LABEL, eph), utf8ToBytes("note/2"), box)).rejects.toThrow();
        await expect(boxOpen(decapsulate(appPrivate(r.enc, appNumber("forum")), { ...chat, app: appNumber("forum") }, LABEL, eph), LABEL, box)).rejects.toThrow();
        const changed = box.slice();
        changed[0] ^= 1;
        await expect(boxOpen(decapsulate(secret(), chat, LABEL, eph), LABEL, changed)).rejects.toThrow();
        expect(hex(await boxSeal(decapsulate(secret(), chat, LABEL, eph), LABEL, note))).toBe(hex(box));
    });
});

describe("signing under an app's key", () => {
    const r = roots();
    const chat = scope("chat");
    const key = appPublic(r.sigPublic, chat.app);
    const digest = sha256(utf8ToBytes("a message"));

    it("verifies under the public key anybody derives from the signing root; not under another app's, account's or root's", () => {
        const signature = signFor(appPrivate(r.sig, chat.app), chat, LABEL, digest);
        expect(signature.length).toBe(64);
        expect(verifyFor(key, chat, LABEL, digest, signature)).toBe(true);
        expect(verifyFor(appPublic(r.sigPublic, appNumber("forum")), chat, LABEL, digest, signature)).toBe(false);
        expect(verifyFor(appPublic(r.encPublic, chat.app), chat, LABEL, digest, signature)).toBe(false);
        expect(verifyFor(appPublic(roots(P, "bob").sigPublic, chat.app), chat, LABEL, digest, signature)).toBe(false);
    });

    it("a signature for one label (message type), app, account or network is not one for another", () => {
        const signature = signFor(appPrivate(r.sig, chat.app), chat, LABEL, digest);
        expect(verifyFor(key, chat, utf8ToBytes("note/2"), digest, signature)).toBe(false);
        expect(verifyFor(key, chat, new Uint8Array(), digest, signature)).toBe(false);
        expect(verifyFor(key, { ...chat, app: appNumber("forum") }, LABEL, digest, signature)).toBe(false);
        expect(verifyFor(key, { ...chat, account: accountNumber("bob") }, LABEL, digest, signature)).toBe(false);
        expect(verifyFor(key, { ...chat, chainId: new Uint8Array(32).fill(8) }, LABEL, digest, signature)).toBe(false);
        expect(verifyFor(key, chat, LABEL, sha256(utf8ToBytes("another")), signature)).toBe(false);
        // A label cannot run into the digest: its length is signed before it.
        expect(hex(signedDigest(chat, utf8ToBytes("ab"), digest))).not.toBe(hex(signedDigest(chat, utf8ToBytes("a"), Uint8Array.from([98, ...digest.slice(0, 31)]))));
    });

    it("is never a signature of the bare digest, and a high S is refused", () => {
        const signature = signFor(appPrivate(r.sig, chat.app), chat, LABEL, digest);
        expect(secp256k1.verify(signature, digest, key)).toBe(false);
        const s = BigInt("0x" + hex(signature.slice(32)));
        expect(s <= N / 2n).toBe(true);
        const high = Uint8Array.from([...signature.slice(0, 32), ...bytes32(N - s)]);
        expect(secp256k1.verify(high, signedDigest(chat, LABEL, digest), key, { lowS: false })).toBe(true);
        expect(verifyFor(key, chat, LABEL, digest, high)).toBe(false);
        expect(verifyFor(key, chat, LABEL, digest, signature.slice(1))).toBe(false);
    });
});

// ---------------------------------- the vectors shared with the Rust code

describe("an app's own secret (`appSecret`)", () => {
    const chain = new Uint8Array(32).fill(9);
    const made = (p: number, account = "bob") => ({ enc: rootPrivate(new Uint8Array(32).fill(p), chain, account, "enc"), sig: rootPrivate(new Uint8Array(32).fill(p), chain, account, "sig") });
    const scope = (app: string, account = "bob"): AppScope => ({ chainId: chain, account: accountNumber(account), app: appNumber(app) });
    const label = utf8ToBytes("store/1");

    it("is the same wherever the passkey is; another for every app, context, account, network, root and passkey", () => {
        const { enc, sig } = made(1);
        const secret = appSecret(enc, scope("chat"), label);
        expect(secret.length).toBe(32);
        expect(hex(appSecret(made(1).enc, scope("chat"), label))).toBe(hex(secret));
        const others = [
            appSecret(enc, scope("chat"), utf8ToBytes("store/2")),
            appSecret(enc, scope("chat"), utf8ToBytes("own/1")),
            appSecret(enc, scope("mail"), label),
            appSecret(enc, scope("chat", "alice"), label),
            appSecret(enc, { ...scope("chat"), chainId: new Uint8Array(32).fill(3) }, label),
            appSecret(sig, scope("chat"), label),
            appSecret(made(2).enc, scope("chat"), label),
        ].map(hex);
        expect(new Set([hex(secret), ...others]).size).toBe(8);
    });
    it("IS NO KEY AND IS NEVER WHAT OPENING A BOX ANSWERS, whatever one-time key and context are asked of that", () => {
        const { enc, sig } = made(1);
        const s = scope("chat");
        const secret = hex(appSecret(enc, s, label));
        const appEnc = appPrivate(enc, s.app);
        const appSig = appPrivate(sig, s.app);
        for (const key of [enc.key, enc.chainCode, sig.key, appEnc, appSig]) expect(secret).not.toBe(hex(key));
        // A context made to look like the secret's whole info, and the secret's own; the app's own key, the root's,
        // the generator and a random point as the box's one-time key.
        const u64 = (v: bigint) => {
            const b = new Uint8Array(8);
            new DataView(b.buffer).setBigUint64(0, v, true);
            return b;
        };
        const imitation = Uint8Array.from([...utf8ToBytes("psibase/vault/app-secret/v1"), ...u64(s.account), ...u64(s.app), 7, 0, ...label]);
        const points = [appPublic(publicOf(enc), s.app), publicOf(enc).key, secp256k1.ProjectivePoint.BASE.toRawBytes(true), secp256k1.getPublicKey(randomBytes(32), true)];
        for (const eph of points) for (const context of [label, imitation]) for (const key of [appEnc, appSig]) expect(hex(decapsulate(key, s, context, eph))).not.toBe(secret);
    });
    it("bounds: a context of 1 to 256 bytes; an account and an app that are ones; a root that is a key", () => {
        const { enc } = made(1);
        expect(() => appSecret(enc, scope("chat"), new Uint8Array(0))).toThrow(KeyRootError);
        expect(() => appSecret(enc, scope("chat"), new Uint8Array(257))).toThrow(KeyRootError);
        expect(appSecret(enc, scope("chat"), new Uint8Array(256)).length).toBe(32);
        expect(appSecret(enc, scope("chat"), new Uint8Array(1)).length).toBe(32);
        expect(() => appSecret(enc, { ...scope("chat"), app: 0n }, label)).toThrow(KeyRootError);
        expect(() => appSecret({ key: new Uint8Array(32), chainCode: enc.chainCode }, scope("chat"), label)).toThrow(KeyRootError);
        // (The context's length is written before it.)
        expect(hex(appSecret(enc, scope("chat"), utf8ToBytes("ab")))).not.toBe(hex(appSecret(enc, scope("chat"), utf8ToBytes("a"))));
    });
});

describe("vectors shared with rust/psibase_app_keys (vectors/cross.json)", () => {
    const made = async () => {
        const out = [];
        const cases: [number, string, string[]][] = [
            [1, "alice", ["chat", "forum", "key-roots", "a"]],
            [0xa5, "bob", ["chat", "zzzzzzzzzz"]],
        ];
        for (const [fill, account, apps] of cases) {
            const chain = new Uint8Array(32).fill(7 + (fill & 1));
            const p = Uint8Array.from({ length: 32 }, (_, i) => (fill + i * 3) & 0xff);
            const enc = rootPrivate(p, chain, account, "enc");
            const sig = rootPrivate(p, chain, account, "sig");
            const context = utf8ToBytes(`note/${fill}`);
            const ephemeral = sha256(utf8ToBytes(`ephemeral ${fill}`));
            const digest = sha256(utf8ToBytes(`digest ${fill}`));
            const plaintext = utf8ToBytes(`a note for ${account}`);
            const perApp = [];
            for (const name of apps) {
                const app = appNumber(name);
                const s: AppScope = { chainId: chain, account: accountNumber(account), app };
                const encKey = appPublic(publicOf(enc), app);
                const sigKey = appPublic(publicOf(sig), app);
                const kem = encapsulate(encKey, s, context, ephemeral);
                const sealed = await sealTo(encKey, s, context, plaintext, ephemeral);
                const signature = signFor(appPrivate(sig, app), s, context, digest);
                perApp.push({
                    app: name,
                    app_number: app.toString(),
                    path: appPath(app),
                    enc_public: hex(encKey),
                    sig_public: hex(sigKey),
                    // (A private key in a file: these are test inputs nobody's account has.)
                    enc_private: hex(appPrivate(enc, app)),
                    eph: hex(kem.eph),
                    kem_secret: hex(kem.secret),
                    sealed: hex(sealed),
                    signed_digest: hex(signedDigest(s, context, digest)),
                    signature: hex(signature),
                    app_secret: hex(appSecret(enc, s, context)),
                });
            }
            out.push({
                chain_id: hex(chain),
                p: hex(p),
                account,
                account_number: accountNumber(account).toString(),
                enc_root_private: hex(enc.key),
                enc_root_chain_code: hex(enc.chainCode),
                sig_root_private: hex(sig.key),
                enc_root: hex(encodeXpub(publicOf(enc))),
                sig_root: hex(encodeXpub(publicOf(sig))),
                context: hex(context),
                ephemeral: hex(ephemeral),
                digest: hex(digest),
                plaintext: hex(plaintext),
                apps: perApp,
            });
        }
        return { about: "Made by packages/user/Vault/ui/src/key-roots.test.ts (KEY_ROOTS_WRITE_VECTORS=1); rust/psibase_app_keys/tests/vectors.rs makes every value again from the inputs. Test inputs only.", cases: out };
    };

    it("this code makes exactly the file's bytes", async () => {
        const now = JSON.stringify(await made(), null, 1) + "\n";
        if (process.env.KEY_ROOTS_WRITE_VECTORS === "1") writeFileSync(`${VECTORS}cross.json`, now);
        expect(now).toBe(readFileSync(`${VECTORS}cross.json`, "utf8"));
    });
});

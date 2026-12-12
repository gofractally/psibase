// AN ACCOUNT'S KEY FOR AN APP, WHICH ANYBODY CAN WORK OUT (app-root.ts; packages/user/Chat/KEYS-DESIGN.md).
// The arithmetic only: nothing here is wired into the vault yet.
import { p256 } from "@noble/curves/p256";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { type AppScope, type Role, ROOT_KIND, appPublic, appSecret, appTweak, publicOf, rootFromAppSecret, rootSecret } from "./app-root";
import { vaultSecretFrom } from "./derive";
import { rootFrom } from "./passkey/account-keys";

const CHAIN = new Uint8Array(32).fill(7);
const P = new Uint8Array(32).map((_, i) => i + 1);
const N = p256.CURVE.n;
const big = (b: Uint8Array) => BigInt("0x" + bytesToHex(b));
const scope = (app: string, account = "alice", chainId = CHAIN): AppScope => ({ chainId, account, app });
const roots = (p = P, account = "alice", chainId = CHAIN) => {
    const seal = rootSecret(p, chainId, account, "seal");
    const sign = rootSecret(p, chainId, account, "sign");
    return { seal, sign, sealPublic: publicOf(seal), signPublic: publicOf(sign) };
};

describe("the roots", () => {
    it("come from P: one passkey gives the same roots on every device, another passkey others", () => {
        const passkey = new Uint8Array(32).fill(0x42);
        const onDevice = () => vaultSecretFrom(CHAIN, rootFrom(CHAIN, passkey), "alice");
        expect(bytesToHex(rootSecret(onDevice(), CHAIN, "alice", "seal"))).toBe(bytesToHex(rootSecret(onDevice(), CHAIN, "alice", "seal")));
        const other = vaultSecretFrom(CHAIN, rootFrom(CHAIN, new Uint8Array(32).fill(0x43)), "alice");
        expect(bytesToHex(rootSecret(other, CHAIN, "alice", "seal"))).not.toBe(bytesToHex(rootSecret(onDevice(), CHAIN, "alice", "seal")));
    });

    it("are two secrets, and differ by account and by network", () => {
        const r = roots();
        const all = [r.seal, r.sign, roots(P, "bob").seal, roots(P, "alice", new Uint8Array(32).fill(8)).seal].map(bytesToHex);
        expect(new Set(all).size).toBe(4);
        expect(ROOT_KIND).toEqual({ seal: 8, sign: 9 });
        for (const d of [r.seal, r.sign]) expect(big(d) >= 1n && big(d) < N).toBe(true);
    });

    it("refuse what is not a secret, an account or a role", () => {
        expect(() => rootSecret(new Uint8Array(31), CHAIN, "alice", "seal")).toThrow();
        expect(() => rootSecret(P, new Uint8Array(31), "alice", "seal")).toThrow();
        expect(() => rootSecret(P, CHAIN, "Not A Name", "seal")).toThrow();
        expect(() => rootSecret(P, CHAIN, "alice", "other" as Role)).toThrow();
    });
});

describe("an app's key", () => {
    it("the private key the holder derives is the private key of the public key anybody derives", () => {
        const r = roots();
        for (const app of ["chat", "forum", "home", "a", "x-intro"]) {
            for (const role of ["seal", "sign"] as Role[]) {
                const rootSecretKey = role === "seal" ? r.seal : r.sign;
                const rootPublic = role === "seal" ? r.sealPublic : r.signPublic;
                // Anybody, from the chain's row and the app's name; the vault, from the root's private key.
                const anybody = appPublic(rootPublic, scope(app), role);
                const holder = appSecret(rootSecretKey, scope(app), role);
                expect(bytesToHex(p256.getPublicKey(holder, true))).toBe(bytesToHex(anybody));
                expect(anybody.length).toBe(33);
                // d_app = d_root + t (mod n), with the t everybody can make.
                expect((big(rootSecretKey) + big(appTweak(rootPublic, scope(app), role))) % N).toBe(big(holder));
            }
        }
    });

    it("what is sealed to the derived public key is opened with the derived private key; a signature verifies under it", () => {
        const r = roots();
        const pub = appPublic(r.sealPublic, scope("chat"), "seal");
        const eph = p256.utils.randomPrivateKey();
        const senders = p256.getSharedSecret(eph, pub, true);
        const holders = p256.getSharedSecret(appSecret(r.seal, scope("chat"), "seal"), p256.getPublicKey(eph, true), true);
        expect(bytesToHex(holders)).toBe(bytesToHex(senders));
        // Another app's key does not open it.
        expect(bytesToHex(p256.getSharedSecret(appSecret(r.seal, scope("forum"), "seal"), p256.getPublicKey(eph, true), true))).not.toBe(bytesToHex(senders));

        const digest = sha256(new TextEncoder().encode("said in chat"));
        const sig = p256.sign(digest, appSecret(r.sign, scope("chat"), "sign"), { lowS: true }).toCompactRawBytes();
        expect(p256.verify(sig, digest, appPublic(r.signPublic, scope("chat"), "sign"), { lowS: true })).toBe(true);
        expect(p256.verify(sig, digest, appPublic(r.signPublic, scope("forum"), "sign"), { lowS: true })).toBe(false);
        expect(p256.verify(sig, digest, r.signPublic, { lowS: true })).toBe(false);
    });

    it("is another key for another app, account, network or role, and none is the root", () => {
        const r = roots();
        const keys = [
            appPublic(r.sealPublic, scope("chat"), "seal"),
            appPublic(r.sealPublic, scope("forum"), "seal"),
            appPublic(r.sealPublic, scope("chat", "bob"), "seal"),
            appPublic(r.sealPublic, scope("chat", "alice", new Uint8Array(32).fill(8)), "seal"),
            appPublic(r.sealPublic, scope("chat"), "sign"),
            appPublic(r.signPublic, scope("chat"), "sign"),
            r.sealPublic,
            r.signPublic,
        ].map(bytesToHex);
        expect(new Set(keys).size).toBe(keys.length);
    });

    it("two apps' public keys look unrelated: their tweaks share no more bits than chance, over 64 apps", () => {
        const r = roots();
        const apps = Array.from({ length: 64 }, (_, i) => `app${i}`);
        const tweaks = apps.map((app) => appTweak(r.sealPublic, scope(app), "seal"));
        expect(new Set(tweaks.map(bytesToHex)).size).toBe(64);
        // Hamming distance between neighbours: 256 fair coins each, so about 128; far from 0 and from 256.
        let least = 256;
        let most = 0;
        for (let i = 1; i < tweaks.length; ++i) {
            let bits = 0;
            for (let j = 0; j < 32; ++j) for (let x = tweaks[i][j] ^ tweaks[i - 1][j]; x; x &= x - 1) ++bits;
            least = Math.min(least, bits);
            most = Math.max(most, bits);
        }
        expect(least).toBeGreaterThan(80);
        expect(most).toBeLessThan(176);
        // (What relates them is the public difference of their tweaks, and nothing else: P_a - P_b = (t_a - t_b) G.)
        const a = p256.ProjectivePoint.fromHex(appPublic(r.sealPublic, scope("app0"), "seal"));
        const b = p256.ProjectivePoint.fromHex(appPublic(r.sealPublic, scope("app1"), "seal"));
        const diff = (((big(tweaks[0]) - big(tweaks[1])) % N) + N) % N;
        expect(a.subtract(b).equals(p256.ProjectivePoint.BASE.multiply(diff))).toBe(true);
    });

    it("the tweak is made from the root that is given: another root, another tweak", () => {
        const r = roots();
        expect(bytesToHex(appTweak(r.sealPublic, scope("chat"), "seal"))).not.toBe(bytesToHex(appTweak(r.signPublic, scope("chat"), "seal")));
    });

    it("refuses a root that is not a point of the curve, and names that are not accounts", () => {
        const r = roots();
        expect(() => appPublic(new Uint8Array(33), scope("chat"), "seal")).toThrow();
        expect(() => appPublic(r.sealPublic.slice(0, 32), scope("chat"), "seal")).toThrow();
        // (x = 5 is not the x of a point of P-256 with this prefix or the other: no y squares to it.)
        const off = new Uint8Array(33);
        off[0] = 2;
        off[32] = 5;
        let refused = 0;
        for (const prefix of [2, 3]) {
            off[0] = prefix;
            try {
                appPublic(off, scope("chat"), "seal");
            } catch {
                ++refused;
            }
        }
        // (Both or neither: a prefix only chooses which root of y.)
        expect([0, 2]).toContain(refused);
        // An uncompressed point is not what the chain holds.
        expect(() => appPublic(p256.getPublicKey(r.seal, false), scope("chat"), "seal")).toThrow();
        expect(() => appPublic(r.sealPublic, scope("Not An App"), "seal")).toThrow();
        expect(() => appPublic(r.sealPublic, scope("chat", ""), "seal")).toThrow();
        expect(() => appSecret(new Uint8Array(32), scope("chat"), "seal")).toThrow();
        expect(() => appSecret(hexToBytes("f".repeat(64)), scope("chat"), "seal")).toThrow();
    });
});

describe("WHAT IT COSTS: one app's private key is the root, and so every app's", () => {
    it("d_root = d_app - t: from ONE leaked app key and what everybody knows, the account's key in every other app", () => {
        const r = roots();
        // Suppose Chat's code were ever handed its own private key ...
        const leaked = appSecret(r.seal, scope("chat"), "seal");
        // ... then, with the chain's row and the app's name, whoever has it has the root ...
        const recovered = rootFromAppSecret(leaked, r.sealPublic, scope("chat"), "seal");
        expect(bytesToHex(recovered)).toBe(bytesToHex(r.seal));
        // ... and the account's private key in an app that never leaked anything.
        const forum = appSecret(recovered, scope("forum"), "seal");
        expect(bytesToHex(p256.getPublicKey(forum, true))).toBe(bytesToHex(appPublic(r.sealPublic, scope("forum"), "seal")));
    });

    it("the two roots are apart: a leaked sealing key gives nothing of the signing root", () => {
        const r = roots();
        const recovered = rootFromAppSecret(appSecret(r.seal, scope("chat"), "seal"), r.sealPublic, scope("chat"), "seal");
        expect(bytesToHex(recovered)).not.toBe(bytesToHex(r.sign));
        expect(bytesToHex(publicOf(recovered))).not.toBe(bytesToHex(r.signPublic));
    });
});

describe("vectors (chain id 32 x 07, P = 01..20, account alice)", () => {
    it("the roots and Chat's keys", () => {
        const r = roots();
        expect({
            sealRoot: bytesToHex(r.seal),
            sealRootPublic: bytesToHex(r.sealPublic),
            signRoot: bytesToHex(r.sign),
            signRootPublic: bytesToHex(r.signPublic),
            chatSealTweak: bytesToHex(appTweak(r.sealPublic, scope("chat"), "seal")),
            chatSealPublic: bytesToHex(appPublic(r.sealPublic, scope("chat"), "seal")),
            chatSealSecret: bytesToHex(appSecret(r.seal, scope("chat"), "seal")),
            chatSignTweak: bytesToHex(appTweak(r.signPublic, scope("chat"), "sign")),
            chatSignPublic: bytesToHex(appPublic(r.signPublic, scope("chat"), "sign")),
            forumSealPublic: bytesToHex(appPublic(r.sealPublic, scope("forum"), "seal")),
        }).toEqual(VECTORS);
    });
});

// (The first five were made a second way, without this module or its curve library: HMAC and SHA-256 by Node, the
// points by OpenSSL, the sum by plain arithmetic, the names by a second copy of the encoding. 2026-12-12.)
const VECTORS = {
    // sealRoot .. chatSealSecret: checked that second way.
    sealRoot: "56f13d7644fa238e4a6abdff52792e42a12da4569fb3d81e0e3136c9be720112",
    sealRootPublic: "03268eb106d361fd37306e58e16b7746ad36849ada2b5d8d5b3b52a009cb21fc04",
    signRoot: "9026d0bdfddbec3c43fffc1f972f4e0a078cad2e07e6631a2cf4bf9c8562c220",
    signRootPublic: "022f20830e70194fbe02406f36f248f41f77e3023a92db7396da3434bcbcbae498",
    chatSealTweak: "09e72d381a66b6f275f322c70f65f6be146ec96ac68d5147ad59b6fb2c12eeae",
    chatSealPublic: "03a389ec555da868a733648473a0a0dcfc8f8d4854e8d89fca3bd5853280fa3705",
    chatSealSecret: "60d86aae5f60da80c05de0c661df2500b59c6dc166412965bb8aedc4ea84efc0",
    chatSignTweak: "ca84f44e87ff9899424c78aef71dcf8be415a91853877b06982f57dde2762078",
    chatSignPublic: "03af16f30090545666fd773243d951106315a0a02295dfc34a9542f8fc24dc3f0f",
    forumSealPublic: "03ffc6d0ae253d6981c0465affb6cc6752f96b7cc887f6e982f1d9d508f5b40181",
};

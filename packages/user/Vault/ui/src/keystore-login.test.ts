// The account's sign-in to an app, signed by the signing key the vault's own storage keeps for the account
// (keystore.ts `signedLoginAs`): which key signs, what it signs, and when nothing is signed.
//
// The store is the real one over a stand-in for the browser's database; the network's packing routes are stood in for.
import { p256 } from "@noble/curves/p256";
import { secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex, hexToBytes, randomBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { PrivateKey } from "./keystore-codec";
import { loginData } from "./login-tx";
import { publicKeyHex } from "./passkey/account-keys";

const CHAIN = new Uint8Array(32).fill(7);
const browser = () => {
    const rows = new Map<string, unknown>();
    const request = <T>(tx: { oncomplete?: () => void }, result: T) => {
        const req = { result };
        queueMicrotask(() => tx.oncomplete?.());
        return req;
    };
    const db = {
        createObjectStore: () => undefined,
        close: () => undefined,
        transaction: () => {
            const tx: { oncomplete?: () => void; objectStore: () => unknown } = {
                objectStore: () => ({
                    get: (id: string) => request(tx, rows.get(id)),
                    put: (row: { id: string }) => (rows.set(row.id, row), request(tx, row.id)),
                    delete: (id: string) => (rows.delete(id), request(tx, undefined)),
                    getAllKeys: () => request(tx, [...rows.keys()]),
                }),
            };
            return tx;
        },
    };
    (globalThis as { indexedDB?: unknown }).indexedDB = {
        open: () => {
            const req: { result: typeof db; onsuccess?: () => void } = { result: db };
            queueMicrotask(() => req.onsuccess?.());
            return req;
        },
    };
};

/** What was asked of the network's packing routes, in order. */
let packed: { path: string; body: { transaction?: unknown; actions?: unknown; claims?: unknown; proofs?: string[] } }[];
let keystore: typeof import("./keystore");
beforeEach(async () => {
    vi.resetModules();
    packed = [];
    vi.stubGlobal("fetch", async (url: string, init?: { body?: string }) => {
        if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(CHAIN)));
        if (url === "/common/rootdomain") return new Response(JSON.stringify("psibase.example"));
        if (url.startsWith("/common/pack/")) {
            packed.push({ path: url, body: JSON.parse(init!.body!) });
            return new Response(new Uint8Array(url.endsWith("/Transaction") ? [1, 2, 3] : [4, 5]));
        }
        return new Response("", { status: 404 });
    });
    const w: Record<string, unknown> = {};
    w.top = w;
    vi.stubGlobal("window", w);
    browser();
    keystore = await import("./keystore");
});
afterEach(() => vi.unstubAllGlobals());

const k1 = (): PrivateKey => ({ curve: "k1", secret: randomBytes(32) });

describe("the sign-in signed by the key kept for the account", () => {
    it("is the account's, to the app named, on this network, under the kept key's public half, and that key's signature", async () => {
        const bob = k1();
        const carol = k1();
        await keystore.keepAccountKey("bob", bob);
        await keystore.keepAccountKey("carol", carol);
        const login = await keystore.signedLoginAs("bob", "tokens");
        expect(typeof login).toBe("string");
        expect(packed.map((p) => p.path)).toEqual(["/common/pack/Transaction", "/common/pack/SignedTransaction"]);
        const tx = packed[0]!.body as { actions: unknown; claims: unknown };
        expect(tx.actions).toEqual([{ sender: "bob", service: "tokens", method: "loginSys", rawData: bytesToHex(loginData("psibase.example")) }]);
        expect(tx.claims).toEqual([{ service: "verify-k1", rawData: publicKeyHex(bob.secret) }]);
        const proofs = packed[1]!.body.proofs!;
        expect(proofs).toHaveLength(1);
        const digest = sha256(new Uint8Array([1, 2, 3]));
        expect(secp256k1.verify(hexToBytes(proofs[0]!), digest, secp256k1.getPublicKey(bob.secret, true))).toBe(true);
        // (Not the other account's key.)
        expect(secp256k1.verify(hexToBytes(proofs[0]!), digest, secp256k1.getPublicKey(carol.secret, true))).toBe(false);
    });

    it("is nothing, and nothing is packed, where no key is kept for the account", async () => {
        await keystore.keepAccountKey("carol", k1());
        expect(await keystore.signedLoginAs("bob", "tokens")).toBeUndefined();
        expect(packed).toEqual([]);
    });

    it("is nothing for a kept key of another curve: a sign-in made here is checked under secp256k1", async () => {
        await keystore.keepAccountKey("bob", { curve: "r1", secret: p256.utils.randomPrivateKey() });
        expect(await keystore.signedLoginAs("bob", "tokens")).toBeUndefined();
        expect(packed).toEqual([]);
    });
});

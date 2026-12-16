// The account's sign-in to an app as the vault's own pages sign it (login-tx.ts).
import { secp256k1 } from "@noble/curves/secp256k1";
import { sha256 } from "@noble/hashes/sha256";
import { hexToBytes } from "@noble/hashes/utils";
import { describe, expect, it, vi } from "vitest";

import { fromB64Url } from "./enter/transport";
import { LOGIN_SECONDS, loginData, loginTransaction, signedLogin, signedLoginBy } from "./login-tx";
import { publicKeyHex } from "./passkey/account-keys";

const hex = (bytes: Uint8Array) => Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");

describe("the sign-in that is signed", () => {
    it("is one action, loginSys, from the account to the app, with this network's name, never broadcast, good for five minutes", () => {
        const now = Date.UTC(2026, 0, 2, 3, 4, 5, 678);
        const tx = loginTransaction("alice", "tokens", "psibase.example", "02ab", now);
        expect(tx.actions).toEqual([{ sender: "alice", service: "tokens", method: "loginSys", rawData: hex(loginData("psibase.example")) }]);
        expect(tx.claims).toEqual([{ service: "verify-k1", rawData: "02ab" }]);
        expect(tx.tapos).toEqual({ refBlockIndex: 0, refBlockSuffix: now % 0x1_0000_0000, flags: 1, expiration: "2026-01-02T03:09:05Z" });
        expect(LOGIN_SECONDS).toBe(300);
    });

    it("is packed by the network, signed over the digest of what it packed, and returned packed with that one proof", async () => {
        const secret = sha256(new TextEncoder().encode("a test key"));
        const publicHex = publicKeyHex(secret);
        const packedTx = new Uint8Array([1, 2, 3, 4]);
        const packedSigned = new Uint8Array([9, 8, 7]);
        const pack = vi.fn(async (path: string) => (path === "/common/pack/Transaction" ? packedTx : packedSigned));
        const on = { rootHost: async () => "psibase.example", pack };
        const sign = vi.fn((digest: Uint8Array) => secp256k1.sign(digest, secret, { lowS: true }).toCompactHex());
        const login = await signedLoginBy("alice", "tokens", publicHex, sign, on);
        expect(Array.from(fromB64Url(login))).toEqual([9, 8, 7]);
        // What was packed names the account, the app and the network asked for, and the key.
        const [[firstPath, tx], [secondPath, signed]] = pack.mock.calls as unknown as [[string, ReturnType<typeof loginTransaction>], [string, { transaction: unknown; proofs: string[] }]];
        expect(firstPath).toBe("/common/pack/Transaction");
        expect(tx.actions).toEqual([{ sender: "alice", service: "tokens", method: "loginSys", rawData: hex(loginData("psibase.example")) }]);
        expect(tx.claims).toEqual([{ service: "verify-k1", rawData: publicHex }]);
        // The digest signed is of the bytes the network packed, and the proof is that signature.
        expect(sign.mock.calls.map(([digest]) => hex(digest))).toEqual([hex(sha256(packedTx))]);
        expect(secondPath).toBe("/common/pack/SignedTransaction");
        expect(signed.transaction).toEqual(tx);
        expect(signed.proofs).toHaveLength(1);
        expect(secp256k1.verify(hexToBytes(signed.proofs[0]!), sha256(packedTx), secp256k1.getPublicKey(secret, true))).toBe(true);
    });

    it("fails where the network does not say its name", async () => {
        await expect(signedLoginBy("alice", "tokens", "02ab", () => "00", { rootHost: async () => Promise.reject(new Error("the network did not say its name")), pack: async () => new Uint8Array() })).rejects.toThrow("did not say its name");
    });

    it("with the key in hand: the proof is that key's, under the public key handed in, by the network's own routes on this host", async () => {
        const secret = sha256(new TextEncoder().encode("another test key"));
        const asked: [string, unknown][] = [];
        vi.stubGlobal("fetch", async (url: string, init?: { body?: string }) => {
            asked.push([url, init?.body ? JSON.parse(init.body) : undefined]);
            if (url === "/common/rootdomain") return new Response(JSON.stringify("psibase.example"));
            return new Response(new Uint8Array(url === "/common/pack/Transaction" ? [5, 5, 5] : [6, 6]));
        });
        try {
            expect(Array.from(fromB64Url(await signedLogin("alice", "tokens", publicKeyHex(secret), secret)))).toEqual([6, 6]);
        } finally {
            vi.unstubAllGlobals();
        }
        expect(asked.map(([url]) => url)).toEqual(["/common/rootdomain", "/common/pack/Transaction", "/common/pack/SignedTransaction"]);
        const signed = asked[2]![1] as { transaction: ReturnType<typeof loginTransaction>; proofs: string[] };
        expect(signed.transaction.actions[0]).toMatchObject({ sender: "alice", service: "tokens", rawData: hex(loginData("psibase.example")) });
        expect(secp256k1.verify(hexToBytes(signed.proofs[0]!), sha256(new Uint8Array([5, 5, 5])), secp256k1.getPublicKey(secret, true))).toBe(true);
    });
});

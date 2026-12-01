import { hex } from "@scure/base";
import { p2tr, p2wpkh } from "@scure/btc-signer";
import { describe, expect, it } from "vitest";

import { HARDENED } from "../keys";
import { accountPath, formatPath } from "./accounts";
import { mockAccount } from "./testing";

// The vectors are the ones published in BIP84 and BIP86 for the mnemonic
// "abandon … about" (the mock keys' mnemonic).

describe("BIP84 native segwit", () => {
    it("derives the published mainnet addresses", async () => {
        const account = await mockAccount("segwit", "mainnet");
        expect(formatPath(account.path)).toBe("m/84'/0'/0'");
        // The BIP shows this key as a zpub; the same key with xpub version bytes.
        expect(account.xpub).toBe(
            "xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V",
        );
        const first = account.address(0, 0);
        expect(first.address).toBe("bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu");
        expect(hex.encode(first.publicKey)).toBe(
            "0330d54fd0dd420a6e5f8d3624f5f3482cae350f79d5f0753bf5beef9c2d91af3c",
        );
        expect(formatPath(first.path)).toBe("m/84'/0'/0'/0/0");
        expect(account.address(0, 1).address).toBe(
            "bc1qnjg0jd8228aq7egyzacy8cys3knf9xvrerkf9g",
        );
        expect(account.address(1, 0).address).toBe(
            "bc1q8c6fshw2dlwun7ekn9qwf37cu2rn755upcp6el",
        );
        expect(first.script).toEqual(p2wpkh(first.publicKey).script);
    });

    it("uses coin type 1 and the tb prefix on test networks", async () => {
        for (const net of ["testnet4", "signet"] as const) {
            const account = await mockAccount("segwit", net);
            expect(account.path).toEqual([
                (HARDENED | 84) >>> 0,
                (HARDENED | 1) >>> 0,
                HARDENED,
            ]);
            // Widely published first testnet address of this mnemonic.
            expect(account.address(0, 0).address).toBe(
                "tb1q6rz28mcfaxtmd6v789l9rrlrusdprr9pqcpvkl",
            );
        }
    });
});

describe("BIP86 taproot", () => {
    it("derives the published mainnet keys and addresses", async () => {
        const account = await mockAccount("taproot", "mainnet");
        expect(account.xpub).toBe(
            "xpub6BgBgsespWvERF3LHQu6CnqdvfEvtMcQjYrcRzx53QJjSxarj2afYWcLteoGVky7D3UKDP9QyrLprQ3VCECoY49yfdDEHGCtMMj92pReUsQ",
        );
        const first = account.address(0, 0);
        expect(hex.encode(first.taproot!.internalKey)).toBe(
            "cc8a4bc64d897bddc5fbc2f670f7a8ba0b386779106cf1223c6fc5d7cd6fc115",
        );
        expect(hex.encode(first.taproot!.outputKey)).toBe(
            "a60869f0dbcf1dc659c9cecbaf8050135ea9e8cdc487053f1dc6880949dc684c",
        );
        expect(hex.encode(first.script)).toBe(
            "5120a60869f0dbcf1dc659c9cecbaf8050135ea9e8cdc487053f1dc6880949dc684c",
        );
        expect(first.address).toBe(
            "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr",
        );
        expect(account.address(0, 1).address).toBe(
            "bc1p4qhjn9zdvkux4e44uhx8tc55attvtyu358kutcqkudyccelu0was9fqzwh",
        );
        expect(account.address(1, 0).address).toBe(
            "bc1p3qkhfews2uk44qtvauqyr2ttdsw7svhkl9nkm9s9c3x4ax5h60wqwruhk7",
        );
    });

    it("agrees with the library's own taproot construction", async () => {
        const account = await mockAccount("taproot", "testnet4");
        for (let i = 0; i < 5; i++) {
            const a = account.address(0, i);
            const lib = p2tr(
                a.taproot!.internalKey,
                undefined,
                account.network.address,
            );
            expect(a.address).toBe(lib.address);
            expect(a.script).toEqual(lib.script);
            expect(a.taproot!.tweak.length).toBe(32);
        }
    });

    it("builds account paths", () => {
        expect(formatPath(accountPath("taproot", { coinType: 1 }))).toBe(
            "m/86'/1'/0'",
        );
    });
});

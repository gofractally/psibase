import { bytesToHex, hexToBytes, utf8ToBytes } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { serviceSecret, settingsKey } from "../derive";
import { VaultEnvelope } from "../sealed-data";
import { recordText } from "./cli-login-link";
import { secretForTerminal } from "./terminal-secret";

const P = new Uint8Array(32).fill(7);
const CHAIN = new Uint8Array(32).fill(0xc4);

describe("what a terminal is handed of the account", () => {
    it("is the vault secret itself, whole, and the record carries it and nothing made from it", () => {
        const secret = secretForTerminal(P);
        expect(hexToBytes(secret)).toEqual(P);
        const text = recordText({ chain: "c0ffee", account: "alice", privateKey: "K", expires: 1, secret });
        const record = JSON.parse(text) as Record<string, unknown>;
        // Catches: the record still carrying the roots or the master of the sign-in's version 2 (a terminal's
        // vault takes no such record), or a version other than the terminal's.
        expect(Object.keys(record)).toEqual(["v", "chain", "account", "keyType", "privateKey", "expires", "secret"]);
        expect(record.v).toBe(3);
        expect(record.secret).toBe(secret);
    });

    it("is refused where it is not 32 bytes", () => {
        expect(() => secretForTerminal(new Uint8Array(31))).toThrow();
        expect(() => secretForTerminal(new Uint8Array(64))).toThrow();
    });

    // THE TERMINAL'S VAULT SEALS WITH THIS VAULT'S KEY. A terminal's vault (rust/psibase_vault `sealing`) makes an
    // app's settings key from P itself, in Rust; a file sealed by either must open in the other. The hex below is
    // what derive.ts makes here, and rust/psibase_vault/tests/sealing.rs holds the SAME hex to the Rust derivation:
    // change one side's derivation and its own test fails. (The whole path, session.ts `sealBytes` / `openBytes`
    // against a running terminal, is walked on a chain: packages/user/KeyNotes/e2e.)
    it("makes, in the terminal's vault, the settings key this vault makes: K(K(P, 4, app), 6, app)", () => {
        const scope = { chainId: CHAIN, account: "alice" };
        expect(bytesToHex(settingsKey(serviceSecret(P, scope, "home"), scope, "home"))).toBe("45087d8f29d4984ceb038ead172bd4fd119bef072e2e9fb897b440f82876b27b");
    });
});

// A SEALED BLOCK IS THE SAME BYTES HERE AND IN THE TERMINAL'S VAULT: one packed record (../sealed-data.ts; in Rust,
// rust/psibase_vault/src/sealing.rs `VaultEnvelope`). THIS SUITE AND rust/psibase_vault/tests/sealing.rs HOLD THE
// SAME THREE TEXTS BELOW, under the same names, and each holds its own side to them: what this page's code packs
// and seals is these bytes, and the block the terminal sealed opens here; there, what the terminal's code packs and
// seals is these bytes, and the block this page sealed opens. All of it is made up for tests: P = 07 x 32, the chain
// c4 x 32, alice's data in home under "preferences", and a nonce of one byte twelve times.
const PLAIN = '{"v":1,"at":5,"values":{"look":"dark"}}';
/** The record of version 1, the nonce 1b x 12 and the twenty bytes a0 to b3 as its ciphertext. */
const RECORD = "11000000011b1b1b1b1b1b1b1b1b1b1b1b11000000a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3";
/** `PLAIN`, sealed by this page's code with the nonce 2c x 12. */
const SEALED_BY_THE_PAGE = "11000000012c2c2c2c2c2c2c2c2c2c2c2c11000000ca62a5d0b1247eff84e0c3cc440f6ba44fc1c9c73c5029d3eb282d908ed30d36b6008e892f24d32da88508de60fad279f9531ecb540c7e";
/** `PLAIN`, sealed by the terminal's vault with the nonce 1b x 12. */
const SEALED_BY_THE_TERMINAL = "11000000011b1b1b1b1b1b1b1b1b1b1b1b110000004abaa1b968e7b7d24d490cd9ce1b438b036f826ba9625833d81467be8ccc53d578cde346f7519cd590087905763940590a176320e2452f";

describe("a sealed block is the same bytes in this vault and in the terminal's", () => {
    let session: typeof import("../session");
    const scope = { chainId: CHAIN, account: "alice" };
    const key = () => settingsKey(serviceSecret(P, scope, "home"), scope, "home");
    beforeEach(async () => {
        vi.resetModules();
        vi.stubGlobal("fetch", async () => new Response(JSON.stringify(bytesToHex(CHAIN))));
        session = await import("../session");
    });
    afterEach(() => {
        vi.restoreAllMocks();
        vi.unstubAllGlobals();
    });

    it("THE RECORD PACKS TO THE BYTES THE TERMINAL'S RECORD PACKS TO: how long what comes before the ciphertext is, the version, the nonce, where the ciphertext begins, the ciphertext", () => {
        const packed = VaultEnvelope.encodeChecked({ version: 1, nonce: new Uint8Array(12).fill(0x1b), ciphertext: Uint8Array.from({ length: 20 }, (_, i) => 0xa0 + i) });
        expect(bytesToHex(packed)).toBe(RECORD);
    });

    it("WHAT THIS PAGE SEALS with the nonce 2c x 12 is, byte for byte, the block the terminal's suite opens as the page's", async () => {
        vi.spyOn(crypto, "getRandomValues").mockImplementation((array) => (array as Uint8Array).fill(0x2c));
        expect(bytesToHex(await session.sealBytes(key(), "alice", "home", "preferences", utf8ToBytes(PLAIN)))).toBe(SEALED_BY_THE_PAGE);
    });

    it("THE BLOCK THE TERMINAL'S VAULT SEALED (the nonce 1b x 12) opens here, to what was sealed", async () => {
        expect(new TextDecoder().decode(await session.openBytes(key(), "alice", "home", "preferences", hexToBytes(SEALED_BY_THE_TERMINAL)))).toBe(PLAIN);
    });
});

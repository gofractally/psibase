import { bytesToHex, hexToBytes } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { serviceSecret, settingsKey } from "../derive";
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

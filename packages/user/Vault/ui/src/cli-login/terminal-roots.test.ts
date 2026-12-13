import { hexToBytes } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { appNumber, appPrivate, appPublic, decapsulate, encapsulate, encodeXpub, publicOf, rootPrivate } from "../key-roots";
import { accountNumber } from "../passkey/account-keys";
import { recordText } from "./cli-login-link";
import { rootsForTerminal } from "./terminal-roots";

const P = new Uint8Array(32).fill(7);
const CHAIN = new Uint8Array(32).fill(0xc4);

describe("the key roots a terminal is handed", () => {
    it("are the account's two roots, private key and chain code, as this vault makes them from P", () => {
        const handed = rootsForTerminal(P, CHAIN, "alice");
        for (const kind of ["enc", "sig"] as const) {
            expect(handed[kind]).toMatch(/^[0-9a-f]{128}$/);
            const root = rootPrivate(P, CHAIN, "alice", kind);
            const bytes = hexToBytes(handed[kind]);
            expect(bytes.slice(0, 32)).toEqual(root.key);
            expect(bytes.slice(32)).toEqual(root.chainCode);
        }
        expect(handed.enc).not.toBe(handed.sig);
        // Of this account, on this network, from this passkey's secret: any other gives other roots.
        expect(rootsForTerminal(P, CHAIN, "bob").enc).not.toBe(handed.enc);
        expect(rootsForTerminal(P, new Uint8Array(32).fill(1), "alice").enc).not.toBe(handed.enc);
        expect(rootsForTerminal(new Uint8Array(32).fill(8), CHAIN, "alice").enc).not.toBe(handed.enc);
    });

    it("open in the terminal what was sealed to the roots the chain holds", () => {
        const handed = rootsForTerminal(P, CHAIN, "alice");
        // What the chain holds: the public roots this vault publishes.
        const published = encodeXpub(publicOf(rootPrivate(P, CHAIN, "alice", "enc")));
        const app = appNumber("notes-x");
        const scope = { chainId: CHAIN, account: accountNumber("alice"), app };
        const context = new TextEncoder().encode("note/1");
        const sealedTo = appPublic({ key: published.slice(0, 33), chainCode: published.slice(33) }, app);
        const { eph, secret } = encapsulate(sealedTo, scope, context, new Uint8Array(32).fill(5));
        // What the terminal's vault does with what it was handed.
        const bytes = hexToBytes(handed.enc);
        const mine = appPrivate({ key: bytes.slice(0, 32), chainCode: bytes.slice(32) }, app);
        expect(decapsulate(mine, scope, context, eph)).toEqual(secret);
    });

    it("go in the record, after what was there", () => {
        const roots = rootsForTerminal(P, CHAIN, "alice");
        const record = JSON.parse(recordText({ chain: "c4".repeat(32), account: "alice", privateKey: "K", expires: 5, roots }));
        expect(Object.keys(record)).toEqual(["v", "chain", "account", "keyType", "privateKey", "expires", "roots"]);
        expect(record.roots).toEqual(roots);
    });
});

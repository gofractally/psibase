import { hexToBytes } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { appNumber, appPrivate, appPublic, decapsulate, encapsulate, encodeXpub, publicOf, rootPrivate } from "../key-roots";
import { childPrivate, childPublic, extensionOf, firstContactPrivate, masterFrom, plainPrivate, publicKeyOf } from "../app-keys";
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

    it("come with the account's app-keys master, which opens what is sealed to a key the account published and to its first-contact key", () => {
        const handed = rootsForTerminal(P, CHAIN, "alice");
        const whose = { chainId: CHAIN, account: accountNumber("alice") };
        expect(handed.master).toMatch(/^[0-9a-f]{64}$/);
        expect(hexToBytes(handed.master)).toEqual(masterFrom(P, whose, 0));
        // Of this account, on this network, from this passkey's secret.
        expect(rootsForTerminal(P, CHAIN, "bob").master).not.toBe(handed.master);
        expect(rootsForTerminal(P, new Uint8Array(32).fill(1), "alice").master).not.toBe(handed.master);
        expect(rootsForTerminal(new Uint8Array(32).fill(8), CHAIN, "alice").master).not.toBe(handed.master);
        // It is not P, and neither root.
        expect(handed.master).not.toBe(Buffer.from(P).toString("hex"));
        expect(handed.enc.includes(handed.master) || handed.sig.includes(handed.master)).toBe(false);
        // What the terminal's vault does with it: the app's own key (what the app publishes), and first contact.
        const m = hexToBytes(handed.master);
        const app = appNumber("notes-x");
        const scope = { chainId: CHAIN, account: accountNumber("alice"), app };
        const context = new TextEncoder().encode("note/1");
        const plain = plainPrivate(extensionOf(m, whose, app), whose, app, "enc");
        const sealedPlain = encapsulate(publicKeyOf(plain), scope, context, new Uint8Array(32).fill(5));
        expect(decapsulate(plain, scope, context, sealedPlain.eph)).toEqual(sealedPlain.secret);
        const first = firstContactPrivate(m, whose);
        const sealedFirst = encapsulate(childPublic(publicOf(first), app), scope, context, new Uint8Array(32).fill(6));
        expect(decapsulate(childPrivate(first, app), scope, context, sealedFirst.eph)).toEqual(sealedFirst.secret);
    });

    it("go in the record, after what was there", () => {
        const roots = rootsForTerminal(P, CHAIN, "alice");
        const record = JSON.parse(recordText({ chain: "c4".repeat(32), account: "alice", privateKey: "K", expires: 5, roots }));
        expect(Object.keys(record)).toEqual(["v", "chain", "account", "keyType", "privateKey", "expires", "roots"]);
        expect(record.roots).toEqual(roots);
    });
});

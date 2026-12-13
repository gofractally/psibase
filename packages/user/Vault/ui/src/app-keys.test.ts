// Each app's keys from its own private extension of the master (app-keys.ts): what differs from what, what a leak
// costs, and the vectors this code shares with rust/psibase_app_keys (same inputs, same bytes).
//
//   APP_KEYS_WRITE_VECTORS=1 yarn vitest run src/app-keys.test.ts     writes vectors/app-keys.json again (then run
//                                                                    the Rust tests: they must agree with it)
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex as hex, utf8ToBytes } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import {
    type Whose,
    appSecret,
    childPath,
    childPrivate,
    childPublic,
    extendedPrivate,
    extensionOf,
    firstContactPrivate,
    isLabel,
    masterFrom,
    plainPrivate,
    publicKeyOf,
} from "./app-keys";
import { accountNumber } from "./derive";
import { type AppScope, KeyRootError, type Xprv, appNumber, boxOpen, ckdPub, decapsulate, decodeXpub, encapsulate, encodeXpub, publicOf, rootFromChild, rootPrivate, sealTo } from "./key-roots";

const VECTORS = fileURLToPath(new URL("../../../../../rust/psibase_app_keys/vectors/", import.meta.url));
const code = (run: () => unknown): string => {
    try {
        run();
    } catch (e) {
        return e instanceof KeyRootError ? e.code : `other: ${String(e)}`;
    }
    return "";
};

const CHAIN = new Uint8Array(32).fill(8);
const P = Uint8Array.from({ length: 32 }, (_, i) => (1 + i * 3) & 0xff);
const alice: Whose = { chainId: CHAIN, account: accountNumber("alice") };
const bob: Whose = { chainId: CHAIN, account: accountNumber("bob") };
const chat = appNumber("chat");
const mail = appNumber("mail");
const M = masterFrom(P, alice, 0);
const E = extensionOf(M, alice, chat);

describe("the master and an app's extension", () => {
    it("the master is of the account, the network, the generation and the passkey's secret: another of any is another master", () => {
        const others = [masterFrom(P, bob, 0), masterFrom(P, { ...alice, chainId: new Uint8Array(32).fill(9) }, 0), masterFrom(P, alice, 1), masterFrom(sha256(P), alice, 0)];
        const all = new Set([M, ...others].map(hex));
        expect(all.size).toBe(5);
        expect(hex(masterFrom(P, alice, 0))).toBe(hex(M));
    });

    it("TWO ACCOUNTS ON ONE PASSKEY SECRET share no key of any app", () => {
        const theirs = extensionOf(masterFrom(P, bob, 0), bob, chat);
        expect(hex(theirs)).not.toBe(hex(E));
        expect(hex(plainPrivate(theirs, bob, chat, "enc"))).not.toBe(hex(plainPrivate(E, alice, chat, "enc")));
        expect(hex(firstContactPrivate(masterFrom(P, bob, 0), bob).key)).not.toBe(hex(firstContactPrivate(M, alice).key));
    });

    it("the master is not a key root's seed, and no key root is made from it (the roots that sign are as they were)", () => {
        const root = rootPrivate(P, CHAIN, "alice", "sig");
        expect(hex(root.key)).not.toBe(hex(M));
        expect(hex(firstContactPrivate(M, alice).key)).not.toBe(hex(rootPrivate(P, CHAIN, "alice", "enc").key));
    });

    it("an app's extension is the app's: another app's is another, and so is every key under it", () => {
        const other = extensionOf(M, alice, mail);
        expect(hex(other)).not.toBe(hex(E));
        expect(hex(plainPrivate(other, alice, mail, "enc"))).not.toBe(hex(plainPrivate(E, alice, chat, "enc")));
        expect(hex(extendedPrivate(other, alice, mail, "in").key)).not.toBe(hex(extendedPrivate(E, alice, chat, "in").key));
        // (One app's extension under another app's number is not that app's keys either: the number is in each step.)
        expect(hex(plainPrivate(E, alice, mail, "enc"))).not.toBe(hex(plainPrivate(other, alice, mail, "enc")));
    });

    it("what is not an account's number, a generation, or 32 bytes is refused", () => {
        expect(code(() => masterFrom(P, { ...alice, account: 0n }, 0))).toBe("invalid-input");
        expect(code(() => masterFrom(P, alice, -1))).toBe("invalid-input");
        expect(code(() => masterFrom(P, alice, 2 ** 32))).toBe("invalid-input");
        expect(code(() => masterFrom(P.slice(1), alice, 0))).toBe("invalid-input");
        expect(code(() => extensionOf(M, alice, 0n))).toBe("invalid-input");
        expect(code(() => extensionOf(M, alice, 1n << 64n))).toBe("invalid-input");
    });
});

describe("an app's keys under its labels", () => {
    it("each label is a step of its own: two labels, and the two kinds under one label, are unrelated keys", () => {
        const keys = [plainPrivate(E, alice, chat, "enc"), plainPrivate(E, alice, chat, "enc2"), extendedPrivate(E, alice, chat, "enc").key, extendedPrivate(E, alice, chat, "enc2").key];
        expect(new Set(keys.map(hex)).size).toBe(4);
        expect(hex(plainPrivate(E, alice, chat, "enc"))).toBe(hex(keys[0]));
    });

    it("a label is 1 to 32 of a-z, 0-9, '.', '_', '-', starting with a letter or a digit; anything else is refused", () => {
        for (const good of ["a", "enc", "0", "in.2", "a_b-c", "a".repeat(32)]) expect(isLabel(good), good).toBe(true);
        for (const bad of ["", "A", ".a", "-a", "_a", "a b", "a/b", "é", "a".repeat(33), "enc\n"]) {
            expect(isLabel(bad), JSON.stringify(bad)).toBe(false);
            expect(code(() => plainPrivate(E, alice, chat, bad))).toBe("invalid-input");
            expect(code(() => extendedPrivate(E, alice, chat, bad))).toBe("invalid-input");
        }
        // (A label's length is written before it: no label runs into what follows.)
        expect(hex(plainPrivate(E, alice, chat, "a"))).not.toBe(hex(plainPrivate(E, alice, chat, "a0")));
    });

    it("an extended key's children: the public key anybody derives is the public key of the private key the vault derives", () => {
        const xprv = extendedPrivate(E, alice, chat, "in");
        const xpub = decodeXpub(encodeXpub(publicOf(xprv)));
        for (const selector of [1n, 2n, chat, (1n << 64n) - 1n]) {
            expect(hex(publicKeyOf(childPrivate(xprv, selector)))).toBe(hex(childPublic(xpub, selector)));
        }
        expect(hex(childPublic(xpub, 1n))).not.toBe(hex(childPublic(xpub, 2n)));
        expect(code(() => childPublic(xpub, 0n))).toBe("invalid-input");
    });

    it("a box sealed to a plain key is opened with it and with no other", async () => {
        const scope: AppScope = { ...alice, app: chat };
        const d = plainPrivate(E, alice, chat, "enc");
        const context = utf8ToBytes("note/1");
        const sealed = await sealTo(publicKeyOf(d), scope, context, utf8ToBytes("hello"), sha256(utf8ToBytes("e")));
        const open = (key: Uint8Array, s: AppScope) => boxOpen(decapsulate(key, s, context, sealed.slice(0, 33)), context, sealed.slice(33));
        expect(new TextDecoder().decode(await open(d, scope))).toBe("hello");
        await expect(open(plainPrivate(E, alice, chat, "enc2"), scope)).rejects.toThrow();
        await expect(open(plainPrivate(extensionOf(M, alice, mail), alice, mail, "enc"), { ...alice, app: mail })).rejects.toThrow();
    });
});

describe("the first-contact key", () => {
    const xprv = firstContactPrivate(M, alice);
    const xpub = publicOf(xprv);

    it("a sender derives the account's first-contact key IN AN APP from the published extended key; the vault opens with that app's child and no other app's", async () => {
        const context = utf8ToBytes("note/1");
        const scope: AppScope = { ...alice, app: chat };
        const sealed = await sealTo(childPublic(xpub, chat), scope, context, utf8ToBytes("first"), sha256(utf8ToBytes("e")));
        const open = (app: bigint) => boxOpen(decapsulate(childPrivate(xprv, app), { ...alice, app }, context, sealed.slice(0, 33)), context, sealed.slice(33));
        expect(new TextDecoder().decode(await open(chat))).toBe("first");
        // The app that asks is in the key AND in the secret's derivation: another app's child opens nothing.
        await expect(open(mail)).rejects.toThrow();
        // (Even the right child under another app's name opens nothing.)
        await expect(boxOpen(decapsulate(childPrivate(xprv, chat), { ...alice, app: mail }, context, sealed.slice(0, 33)), context, sealed.slice(33))).rejects.toThrow();
    });

    it("WHAT IT COSTS: one app's first-contact private key and the PUBLISHED extended key give the first-contact private key, and so every app's first-contact key", () => {
        const [i1, i2, i3] = childPath(chat);
        const x1 = ckdPub(xpub, i1);
        const x2 = ckdPub(x1, i2);
        const leaked = childPrivate(xprv, chat);
        const recovered = rootFromChild(rootFromChild(rootFromChild(leaked, x2, i3), x1, i2), xpub, i1);
        expect(hex(recovered)).toBe(hex(xprv.key));
        const all: Xprv = { key: recovered, chainCode: xpub.chainCode };
        expect(hex(childPrivate(all, mail))).toBe(hex(childPrivate(xprv, mail)));
    });

    it("AND NOTHING ELSE: it is not the master, an extension, or a key of an app's own, and none of those is made from it", () => {
        // (Each is an HMAC under a secret the first-contact key is not: there is no function from it to them. What can
        // be shown is that they are other bytes, under every reading of the first-contact key's two halves.)
        const mine = [M, E, plainPrivate(E, alice, chat, "enc"), extendedPrivate(E, alice, chat, "enc").key].map(hex);
        for (const half of [xprv.key, xprv.chainCode]) expect(mine).not.toContain(hex(half));
        expect(mine).not.toContain(hex(extensionOf(xprv.key, alice, chat)));
    });
});

describe("a secret of the account's own in an app", () => {
    const scope: AppScope = { ...alice, app: chat };
    it("is of the app, the account, the network and the context, and is no key of the app's", () => {
        const secret = appSecret(E, scope, utf8ToBytes("chat/store/1"));
        expect(secret.length).toBe(32);
        expect(hex(appSecret(E, scope, utf8ToBytes("chat/store/1")))).toBe(hex(secret));
        expect(hex(appSecret(E, scope, utf8ToBytes("chat/store/2")))).not.toBe(hex(secret));
        expect(hex(appSecret(extensionOf(M, alice, mail), { ...alice, app: mail }, utf8ToBytes("chat/store/1")))).not.toBe(hex(secret));
        expect([E, plainPrivate(E, alice, chat, "enc")].map(hex)).not.toContain(hex(secret));
    });
    it("a context is 1 to 256 bytes", () => {
        expect(code(() => appSecret(E, scope, new Uint8Array(0)))).toBe("invalid-input");
        expect(code(() => appSecret(E, scope, new Uint8Array(257)))).toBe("invalid-input");
        expect(appSecret(E, scope, new Uint8Array(256)).length).toBe(32);
    });
});

// ---------------------------------- the vectors shared with the Rust code

describe("vectors shared with rust/psibase_app_keys (vectors/app-keys.json)", () => {
    const made = async () => {
        const out = [];
        const cases: [number, string, number, string[]][] = [
            [1, "alice", 0, ["chat", "key-roots", "a"]],
            [0xa5, "bob", 3, ["chat", "zzzzzzzzzz"]],
        ];
        for (const [fill, account, generation, apps] of cases) {
            const chain = new Uint8Array(32).fill(7 + (fill & 1));
            const p = Uint8Array.from({ length: 32 }, (_, i) => (fill + i * 3) & 0xff);
            const whose: Whose = { chainId: chain, account: accountNumber(account) };
            const m = masterFrom(p, whose, generation);
            const first = firstContactPrivate(m, whose);
            const context = utf8ToBytes(`note/${fill}`);
            const secretContext = utf8ToBytes(`store/${fill}`);
            const ephemeral = sha256(utf8ToBytes(`ephemeral ${fill}`));
            const plaintext = utf8ToBytes(`a note for ${account}`);
            const perApp = [];
            for (const name of apps) {
                const app = appNumber(name);
                const scope: AppScope = { ...whose, app };
                const e = extensionOf(m, whose, app);
                const sealedTo = async (key: Uint8Array) => {
                    const kem = encapsulate(key, scope, context, ephemeral);
                    return { public: hex(key), eph: hex(kem.eph), kem_secret: hex(kem.secret), sealed: hex(await sealTo(key, scope, context, plaintext, ephemeral)) };
                };
                const labels = [];
                for (const label of ["enc", "in.2"]) {
                    const plain = plainPrivate(e, whose, app, label);
                    const extended = extendedPrivate(e, whose, app, label);
                    labels.push({
                        label,
                        // (Private keys in a file: these are test inputs nobody's account has.)
                        plain_private: hex(plain),
                        plain: await sealedTo(publicKeyOf(plain)),
                        extended_private: hex(extended.key),
                        extended_chain_code: hex(extended.chainCode),
                        extended_public: hex(encodeXpub(publicOf(extended))),
                        children: await Promise.all([1n, 0xfedcba9876543210n].map(async (selector) => ({ selector: selector.toString(), private: hex(childPrivate(extended, selector)), ...(await sealedTo(childPublic(publicOf(extended), selector))) }))),
                    });
                }
                perApp.push({
                    app: name,
                    app_number: app.toString(),
                    extension: hex(e),
                    secret: hex(appSecret(e, scope, secretContext)),
                    first_contact_private: hex(childPrivate(first, app)),
                    first_contact: await sealedTo(childPublic(publicOf(first), app)),
                    labels,
                });
            }
            out.push({
                chain_id: hex(chain),
                p: hex(p),
                account,
                account_number: whose.account.toString(),
                generation,
                master: hex(m),
                first_contact_private: hex(first.key),
                first_contact: hex(encodeXpub(publicOf(first))),
                context: hex(context),
                secret_context: hex(secretContext),
                ephemeral: hex(ephemeral),
                plaintext: hex(plaintext),
                apps: perApp,
            });
        }
        return { about: "Made by packages/user/Vault/ui/src/app-keys.test.ts (APP_KEYS_WRITE_VECTORS=1); rust/psibase_app_keys/tests/app_keys.rs makes every value again from the inputs. Test inputs only.", cases: out };
    };

    it("this code makes exactly the file's bytes", async () => {
        const now = JSON.stringify(await made(), null, 1) + "\n";
        if (process.env.APP_KEYS_WRITE_VECTORS === "1") writeFileSync(`${VECTORS}app-keys.json`, now);
        expect(now).toBe(readFileSync(`${VECTORS}app-keys.json`, "utf8"));
    });
});

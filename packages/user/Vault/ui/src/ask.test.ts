// The ask (ask.ts) against the vectors `psibase_app_keys` pins (rust/psibase_app_keys/tests/ask_key.rs): the
// same bytes from the same masters, and what does not open.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { bytesToHex as hex, hexToBytes } from "@noble/hashes/utils";
import { describe, expect, it } from "vitest";

import { extendedPrivate, extensionOf, plainPrivate, publicKeyOf } from "./app-keys";
import { KEY_ROOTS, answer, answerSecret, ask, askKey, openAnswer } from "./ask";
import { appNumber, decodeXpub, encodeXpub, publicOf } from "./key-roots";

const file = JSON.parse(readFileSync(fileURLToPath(new URL("../../../../../rust/psibase_app_keys/vectors/app-keys.json", import.meta.url)), "utf8")) as {
    cases: { chain_id: string; account: string; account_number: string; master: string; first_contact: string }[];
};
const person = (name: string) => {
    const c = file.cases.find((c) => c.account === name)!;
    return { m: hexToBytes(c.master), whose: { chainId: hexToBytes(c.chain_id), account: BigInt(c.account_number) }, first: hexToBytes(c.first_contact) };
};
const alice = person("alice");
const bob = person("bob");
const chat = appNumber("chat");
const NONCE = new Uint8Array(16).fill(0x5a);
const open = async (asker: typeof alice, asked: typeof bob, first: Uint8Array, app: bigint, answered: Uint8Array) => openAnswer(answerSecret(asker.m, asker.whose, asked.whose.account, first, app, answered), answered);

describe("the ask", () => {
    it("is the library's vector: the ask key, the ask, the answer of each kind, and what it opens to", async () => {
        expect(appNumber("key-roots")).toBe(KEY_ROOTS);
        expect(hex(askKey(decodeXpub(alice.first)))).toBe("020688bbfa11c2aab3a7e19af1af013e6509c9eb187d4749b4f15b3d618e9f6726");
        expect(hex(askKey(decodeXpub(bob.first)))).toBe("03e2dd8eeb65d7f1d7db13019b28ec9f73e1a9ad813286b0d4ef0373bf3e17b8ee");
        const asked = ask(alice.m, alice.whose, bob.whose.account, bob.first, chat, NONCE);
        expect(hex(asked)).toBe(`${"5a".repeat(16)}032be02e9abc3f596a5c0e46d32d52ebd224175235f8d92450b1ff24591e9603e6`);
        const plain = await answer(bob.m, bob.whose, chat, 1, asked);
        expect(hex(plain)).toBe(`${"5a".repeat(16)}70e08b9040bd8423eff454f6d5ace6b6bc118aeaa6d4562fc8ada4ef0baa49a70b0c972b38f6f7d5df9fa90a22c6bd943f40`);
        const e = extensionOf(bob.m, bob.whose, chat);
        expect(await open(alice, bob, bob.first, chat, plain)).toEqual({ kind: 1, key: publicKeyOf(plainPrivate(e, bob.whose, chat, "enc")) });
        const extended = await answer(bob.m, bob.whose, chat, 2, asked);
        expect(hex(extended)).toBe(
            `${"5a".repeat(16)}f774a88aa9774ae35cc4fe29f9455a619409dba1c5332bfe23fc53ddd30e7c1b12a133e88cdbf50a73c67db8000dba19f85da4ab3c0ab156bbacfbbf18586a55fe1858350f67f8ced4445e79fb14700249c0`,
        );
        expect(await open(alice, bob, bob.first, chat, extended)).toEqual({ kind: 2, key: encodeXpub(publicOf(extendedPrivate(e, bob.whose, chat, "enc"))) });
    });

    it("an answer is of one ask, one app, one account and one asker; nobody else answers", async () => {
        const asked = ask(alice.m, alice.whose, bob.whose.account, bob.first, chat, new Uint8Array(16).fill(1));
        const answered = await answer(bob.m, bob.whose, chat, 1, asked);
        expect(await open(alice, bob, bob.first, chat, answered)).toBeDefined();
        // An old answer under a new ask's bytes; another app; another account's row; another asker; a changed byte.
        const replayed = answered.slice();
        replayed.fill(2, 0, 16);
        expect(await open(alice, bob, bob.first, chat, replayed)).toBeUndefined();
        expect(await open(alice, bob, bob.first, KEY_ROOTS, answered)).toBeUndefined();
        expect(await open(alice, bob, alice.first, chat, answered)).toBeUndefined();
        expect(await open(alice, alice, bob.first, chat, answered)).toBeUndefined();
        expect(await open(bob, bob, bob.first, chat, answered)).toBeUndefined();
        const changed = answered.slice();
        changed[changed.length - 1] ^= 1;
        expect(await open(alice, bob, bob.first, chat, changed)).toBeUndefined();
        expect(await open(alice, bob, bob.first, chat, answered.slice(0, 60))).toBeUndefined();
        // SOMEBODY ELSE ANSWERS (alice's own vault, for the ask made to bob): it does not open.
        expect(await open(alice, bob, bob.first, chat, await answer(alice.m, alice.whose, chat, 1, asked))).toBeUndefined();
        // TWO DEVICES OF BOB THAT DECLARE DIFFERENT KINDS never seal two texts under one secret: the kind is in it.
        const [one, two] = [answerSecret(alice.m, alice.whose, bob.whose.account, bob.first, chat, answered)!, answerSecret(alice.m, alice.whose, bob.whose.account, bob.first, chat, await answer(bob.m, bob.whose, chat, 2, asked))!];
        expect(hex(one.secret)).not.toBe(hex(two.secret));
        // Refused: an ask of the wrong length, a one-time key that is no point, a kind that is none, a row that is none.
        await expect(answer(bob.m, bob.whose, chat, 1, asked.slice(0, 48))).rejects.toThrow();
        const bad = asked.slice();
        bad[16] = 5;
        await expect(answer(bob.m, bob.whose, chat, 1, bad)).rejects.toThrow();
        await expect(answer(bob.m, bob.whose, chat, 3 as never, asked)).rejects.toThrow();
        expect(() => ask(alice.m, alice.whose, bob.whose.account, new Uint8Array(65), chat, NONCE)).toThrow();
        expect(() => ask(alice.m, alice.whose, bob.whose.account, bob.first, chat, new Uint8Array(15))).toThrow();
        // The same ask is the same bytes on any of the asker's devices; another nonce or app, another one-time key.
        expect(hex(ask(alice.m, alice.whose, bob.whose.account, bob.first, chat, new Uint8Array(16).fill(1)))).toBe(hex(asked));
        expect(hex(ask(alice.m, alice.whose, bob.whose.account, bob.first, chat, new Uint8Array(16).fill(3)).slice(16))).not.toBe(hex(asked.slice(16)));
    });
});

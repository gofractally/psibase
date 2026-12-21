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
        expect(hex(askKey(decodeXpub(alice.first)))).toBe("022904448b3d6fab738f08b3afd0b8cce72487133b380dea715bc4b8eaa7ce054d");
        expect(hex(askKey(decodeXpub(bob.first)))).toBe("038558d60b07baa5179eb8f03bb41743747be4193cf08c4cbeaddf4dcfb9fecd50");
        const asked = ask(alice.m, alice.whose, bob.whose.account, bob.first, chat, NONCE);
        expect(hex(asked)).toBe(`${"5a".repeat(16)}030db28dc537f100a8f0649f6d4062759d899d32221baedc92edfce1c40f058d1d`);
        const plain = await answer(bob.m, bob.whose, chat, 1, asked);
        expect(hex(plain)).toBe(`${"5a".repeat(16)}75b1887ce9747185c02fa21e58c89901bdef5e97facfbdf10cc049beb77cb7b1097657817566ac68c45bdb7604619088f3fa`);
        const e = extensionOf(bob.m, bob.whose, chat);
        expect(await open(alice, bob, bob.first, chat, plain)).toEqual({ kind: 1, key: publicKeyOf(plainPrivate(e, bob.whose, chat, "enc")) });
        const extended = await answer(bob.m, bob.whose, chat, 2, asked);
        expect(hex(extended)).toBe(
            `${"5a".repeat(16)}575622e16fe39accbce89eb1b8d62db5f5d75387c50b0541e5599697ef3393911f95dff5d4e4b187508bbbd22208a86115f72fb227d98220385b03eab293585cee6bc10b6a99989465b11638f91bbce1c95d`,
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

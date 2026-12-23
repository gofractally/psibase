// A request's secret as text (secret.ts), held to the network's own vectors
// (libraries/psibase/common/tests/secret-text-vectors.json), which the
// form's first reader and writer (rust/psibase/src/secret_text.rs) is held
// to as well: so what one view of Favor writes, the other reads.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { FAVOR_REQUEST, KEYS_FROM, NotASecret, SECRET_KINDS, TEXT, blank, secretFromText, secretOf, secretText, secretWritten, sha256 } from "./secret";

type Vectors = {
    length: number;
    kinds: { kind: number; key: boolean; first: string }[];
    valid: { name: string; kind: number; secret: string; text: string }[];
    whitespace: { name: string; text: string; kind: number; same_as: string }[];
    refused: { name: string; text: string; expecting: number; why: string }[];
};
// (The bundle runs from .test-build/, beside src/: five folders up is the tree's root.)
const vectors: Vectors = JSON.parse(readFileSync(new URL("../../../../../libraries/psibase/common/tests/secret-text-vectors.json", import.meta.url), "utf8"));
const bytesOf = (hex: string) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const hexOf = (bytes: Uint8Array) => Buffer.from(bytes).toString("hex");
/** What reading said, as the vectors name it: the secret's hex, or why not. */
const read = (expecting: number, text: string) => {
    const said = secretFromText(expecting, text);
    return "secret" in said ? hexOf(said.secret) : said.not;
};

test("the hash under the check is SHA-256, at every length a block's edge makes different", () => {
    for (const length of [0, 1, 33, 34, 55, 56, 57, 63, 64, 65, 119, 120, 128, 1000]) {
        const data = Uint8Array.from({ length }, (_, i) => (i * 151 + length) & 0xff);
        assert.equal(hexOf(sha256(data)), createHash("sha256").update(data).digest("hex"), `${length} bytes`);
    }
});

test("the kinds of secret this page knows are the table's, and every other line of the table is a key's from 0x80 up", () => {
    assert.equal(TEXT, vectors.length);
    assert.deepEqual(
        vectors.kinds.filter((kind) => !kind.key).map((kind) => kind.kind),
        [...SECRET_KINDS],
    );
    assert.deepEqual(SECRET_KINDS, [FAVOR_REQUEST]);
    for (const kind of vectors.kinds.filter((kind) => kind.key)) assert.ok(kind.kind >= KEYS_FROM, `${kind.kind}`);
    assert.equal(vectors.kinds.find((kind) => kind.kind === FAVOR_REQUEST)?.first, "3");
});

test("every secret of the vectors is written as its text and read back from it; a key's kind is never written", () => {
    let secrets = 0;
    for (const one of vectors.valid) {
        if (SECRET_KINDS.includes(one.kind)) {
            ++secrets;
            assert.equal(secretText(one.kind, bytesOf(one.secret)), one.text, one.name);
            assert.equal(one.text.length, TEXT, one.name);
            assert.equal(read(one.kind, one.text), one.secret, one.name);
        } else {
            // (A private key of the vectors: not written, and read as nothing but "a private key".)
            assert.throws(() => secretText(one.kind, bytesOf(one.secret)), /is not a kind of secret that is written as text/, one.name);
            assert.equal(read(FAVOR_REQUEST, one.text), "private-key", one.name);
            assert.equal(read(one.kind, one.text), `asked:${one.kind}`, one.name);
        }
    }
    assert.ok(secrets >= 60 && vectors.valid.length - secrets >= 40, `${secrets} of ${vectors.valid.length}`);
    assert.throws(() => secretText(FAVOR_REQUEST, new Uint8Array(31)), /a secret is 32 bytes/);
});

test("what a pasted line has at its ends is no part of it", () => {
    assert.ok(vectors.whitespace.length >= 6);
    for (const one of vectors.whitespace) {
        assert.notEqual(one.text, one.same_as, one.name);
        assert.deepEqual(secretFromText(one.kind, one.text), secretFromText(one.kind, one.same_as), one.name);
        assert.ok("secret" in secretFromText(one.kind, one.text), one.name);
    }
    for (const nothing of ["", " ", "\n\t", "\u00a0\u200b\ufeff", "\u0085\u2060"]) assert.equal(blank(nothing), true, JSON.stringify(nothing));
    for (const something of ["3", " x ", "\u200bK\u200b"]) assert.equal(blank(something), false, JSON.stringify(something));
});

test("every text the vectors refuse is refused, for the reason they give", () => {
    const reasons = new Set<string>();
    for (const one of vectors.refused) {
        const said = read(one.expecting, one.text);
        // (One vector's text is refused by its check or by its length, whichever a reader comes to first.)
        if (one.why === "check-or-length") assert.ok(said === "check" || said === "length", `${one.name}: ${said}`);
        else assert.equal(said, one.why, one.name);
        reasons.add(one.why.replace(/:\d+$/, ""));
    }
    assert.deepEqual([...reasons].sort(), ["asked", "character", "check", "check-or-length", "length", "other", "private-key"]);
});

test("Favor's own: the plugin's hex digits become the text, in either case, and a text becomes hex digits in lower case", () => {
    const mine = vectors.valid.filter((v) => v.kind === FAVOR_REQUEST);
    // (Among them a secret of bytes below 0x10, and one with letters in its hex digits.)
    assert.ok(mine.some((v) => /^(0[0-9a-f])+$/.test(v.secret)) && mine.some((v) => /[a-f]/.test(v.secret)));
    for (const one of mine) {
        assert.equal(secretWritten(one.secret), one.text, one.name);
        assert.equal(secretWritten(one.secret.toUpperCase()), one.text, one.name);
        assert.equal(secretOf(one.text), one.secret, one.name);
        assert.equal(secretOf(` ${one.text}\n`), one.secret, one.name);
    }
    for (const not of ["", "5b".repeat(31), "5b".repeat(33), "zz".repeat(32)]) assert.throws(() => secretWritten(not), /a secret is 32 bytes/, not);
});

test("what is not a request's secret is said why, in a sentence that has nothing of what was typed; a private key is said to be one", () => {
    const secret = vectors.valid.find((v) => v.kind === FAVOR_REQUEST)!;
    const key = vectors.valid.find((v) => v.kind === 0x80)!;
    const other = vectors.refused.find((v) => v.why.startsWith("other:") && v.expecting === FAVOR_REQUEST)!;
    const wrong = secret.text.slice(0, -1) + (secret.text.endsWith("2") ? "3" : "2");
    const said = (typed: string) => {
        try {
            secretOf(typed);
        } catch (error) {
            assert.ok(error instanceof NotASecret, typed);
            assert.ok(!error.message.includes(typed.trim() || "\u0000"), "the sentence repeats what was typed");
            return [error.message, error.privateKey];
        }
        return assert.fail(`${typed} was read`);
    };
    assert.deepEqual(said(key.text), ["That looks like a private key, not a request's secret. It was not sent anywhere; keep it to yourself.", true]);
    // (64 hex digits, a secret as the page wrote it before: not the length of one. A character the form never has.)
    assert.deepEqual(said("5b".repeat(32)), ["That is not a request's secret: one is 51 letters and digits and begins with 3.", false]);
    assert.deepEqual(said(secret.text.replace(/.$/, "0")), ["That is not a request's secret: one is 51 letters and digits and begins with 3.", false]);
    assert.deepEqual(said(wrong), ["That is not a request's secret: a character in it is wrong or missing.", false]);
    assert.deepEqual(said(other.text), ["That is not a request's secret: it is a code of some other kind.", false]);
});

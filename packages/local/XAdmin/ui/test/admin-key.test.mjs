// THE NODE ADMIN'S SECRET KEY (src/lib/admin-key.ts; gofractally/psibase#3019):
// 32 bytes, made by the page or given by the person, written and read as
// one line of text in Bitcoin's wallet import format (WIF).
//
// The ground truth is libraries/psibase/common/tests/wif-vectors.json: the
// file the C++ definition (psibase/wif.hpp), Rust's psibase::wif,
// common-lib's wif.ts and psinode.py are held to. This page's reader is a
// fifth one (it cannot import common-lib's here: that one needs the package
// `hash.js`), so it is held to every case of that file: each valid string
// reads to its 32 bytes, each invalid one is refused for the file's reason.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test, { mock } from "node:test";

import {
    AdminKeyError,
    KEY_FAULTS,
    makeKey,
    newKeyText,
    readKey,
    withKey,
    writeKey,
} from "../src/lib/admin-key.ts";

const vectors = JSON.parse(
    readFileSync(
        new URL(
            "../../../../../libraries/psibase/common/tests/wif-vectors.json",
            import.meta.url,
        ),
        "utf8",
    ),
);
const hex = (bytes) => Buffer.from(bytes).toString("hex");
const unhex = (text) => new Uint8Array(Buffer.from(text, "hex"));

/** The order of the secp256k1 group: a key is a number below it, and not zero. */
const ORDER = "fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141";

/** Rejects with the page's refusal for `fault`, whose words are the page's sentence for it. */
const refused = (promise, fault, note) =>
    assert.rejects(
        promise,
        (e) => {
            assert.ok(e instanceof AdminKeyError, `${note}: ${e}`);
            assert.equal(e.fault, fault, note);
            assert.equal(e.message, KEY_FAULTS[fault], note);
            return true;
        },
        note,
    );

test("a well-formed secret key reads to exactly its 32 bytes, in each of its four spellings", async () => {
    assert.ok(vectors.valid.length >= 12);
    // The same 32 bytes are written four ways (with or without the mark for a compressed public key, for the main
    // network or a test network): all four are the same key here, because nothing is made of a key but its 32 bytes.
    const spellings = new Set();
    for (const v of vectors.valid) {
        const key = await readKey(v.wif);
        assert.ok(key instanceof Uint8Array, v.name);
        assert.equal(key.length, 32, v.name);
        assert.equal(hex(key), v.secret, v.name);
        spellings.add(`${v.compressed}/${v.network}`);
    }
    assert.equal(spellings.size, 4);
});

test("a key is written in one spelling: 52 characters that start with K or L", async () => {
    let written = 0;
    for (const v of vectors.valid) {
        const text = await writeKey(unhex(v.secret));
        // Whatever spelling the vector is, the page writes the compressed, main-network one of its 32 bytes.
        const one = vectors.valid.find((o) => o.secret === v.secret && o.compressed && o.network === "mainnet");
        assert.equal(text, one.wif, v.name);
        assert.match(text, /^[KL][1-9A-HJ-NP-Za-km-z]{51}$/, v.name);
        written += 1;
    }
    assert.ok(written >= 12);
    // (The definition's own example.)
    assert.equal(await writeKey(unhex("0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d")), "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617");
});

test("white space at the ends is not part of the key", async () => {
    assert.ok(vectors.whitespace.length >= 3);
    for (const v of vectors.whitespace) assert.equal(hex(await readKey(v.text)), hex(await readKey(v.wif)), v.name);
});

test("every malformed key is refused, each for its own reason", async () => {
    assert.ok(vectors.invalid.length >= 29);
    const seen = new Set();
    for (const v of vectors.invalid) {
        await refused(readKey(v.text), v.error, v.name);
        seen.add(v.error);
    }
    // Every reason there is has a case: a wrong check, a wrong first byte, a wrong length, a character that is not
    // one, a wrong mark, and a number that is no key.
    assert.deepEqual([...seen].sort(), ["bad-character", "bad-checksum", "bad-flag", "bad-length", "bad-secret", "bad-version"]);
    assert.deepEqual(Object.keys(KEY_FAULTS).sort(), [...seen].sort());
});

test("what is not a key at all is refused: hex, a phrase, base64, the older key forms, and no text", async () => {
    const secret = "0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d";
    const never = [
        // The 32 bytes as hex, with and without a prefix: no secret is ever read as hex.
        secret,
        secret.toUpperCase(),
        `0x${secret}`,
        // Hex whose every character is also one of a key's: still not a key.
        "a".repeat(64),
        "1234567891234567891234567891234567891234567891234567",
        Buffer.from(secret, "hex").toString("base64"),
        Buffer.from(secret, "hex").toString("base64url"),
        "correct horse battery staple",
        "correcthorsebatterystaplecorrecthorsebatterystaplexyz",
        "PVT_K1_2bfGi9rYsXQSXXTvJbDAPhHLQUojjaNLomdm3cEJ1XTzMqUt3V",
        // A key and something after it.
        "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617 KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617",
    ];
    for (const text of never) await assert.rejects(readKey(text), AdminKeyError, text);
    for (const nothing of [undefined, null, 5, {}, new Uint8Array(32).fill(7)]) await refused(readKey(nothing), "bad-length", String(nothing));
});

test("a refusal says why in a sentence, and says nothing of what was typed", async () => {
    const sentences = Object.values(KEY_FAULTS);
    assert.equal(new Set(sentences).size, 6);
    for (const words of sentences) {
        assert.match(words, /^[A-Z].*\.$/, words);
        // Words a person reads: none of the format's own.
        assert.doesNotMatch(words, /hex|base ?58|checksum|\bwif\b|payload|byte|0x/i, words);
    }
    for (const v of vectors.invalid) {
        const typed = v.text.trim();
        if (typed.length < 8) continue;
        await assert.rejects(readKey(v.text), (e) => !e.message.includes(typed) && !e.message.includes(typed.slice(0, 8)) && !String(e.stack).includes(typed), v.name);
    }
});

test("a new key is 32 bytes from the browser's secure random source, and from nothing else", () => {
    const filled = [];
    const real = crypto.getRandomValues.bind(crypto);
    const secure = mock.method(crypto, "getRandomValues", (bytes) => {
        real(bytes);
        filled.push(Uint8Array.from(bytes));
        return bytes;
    });
    // (The fault this is here for: a key made of `Math.random`, of the time, or of anything guessable.)
    const guessable = mock.method(Math, "random", () => {
        throw new Error("a key was made with Math.random");
    });
    const clock = mock.method(Date, "now", () => {
        throw new Error("a key was made from the time");
    });
    let key;
    try {
        key = makeKey();
    } finally {
        secure.mock.restore();
        guessable.mock.restore();
        clock.mock.restore();
    }
    assert.ok(key instanceof Uint8Array);
    assert.equal(key.length, 32);
    assert.equal(filled.length, 1, "the secure source was asked once");
    assert.equal(filled[0].length, 32);
    assert.equal(hex(key), hex(filled[0]), "the key is not the bytes the secure source gave");
    assert.notEqual(hex(makeKey()), hex(key));
});

test("a draw that is no key is drawn again, and a source that never gives one is said so", () => {
    // Zero, the group's order and all ones are 32 bytes that are no key; one below the order is the last that is.
    const draws = ["00".repeat(32), ORDER, "ff".repeat(32), ORDER.slice(0, 63) + "0"];
    const given = [];
    const key = makeKey((bytes) => {
        bytes.set(unhex(draws[given.length]));
        given.push(bytes);
        return bytes;
    });
    assert.equal(given.length, 4);
    assert.equal(hex(key), ORDER.slice(0, 63) + "0");
    // What was drawn and not used is wiped.
    for (const dropped of given.slice(0, 3)) assert.equal(hex(dropped), "00".repeat(32));
    // A source that is broken (it gives nothing but zeros) does not hang the page, and is not taken for a key.
    let asked = 0;
    assert.throws(
        () => makeKey((bytes) => ((asked += 1), bytes.fill(0))),
        (e) => !(e instanceof AdminKeyError) && /random/.test(e.message),
    );
    assert.ok(asked >= 2 && asked <= 16, `asked ${asked} times`);
});

test("what is not a key is not written", async () => {
    for (const not of [new Uint8Array(31).fill(1), new Uint8Array(33).fill(1), new Uint8Array(0), unhex("00".repeat(32)), unhex(ORDER), unhex("ff".repeat(32))]) await refused(writeKey(not), "bad-secret", hex(not));
    for (const not of [undefined, null, "0c".repeat(32), Array(32).fill(1), new Uint8Array(32).fill(1).buffer]) await refused(writeKey(not), "bad-secret", String(not));
});

test("a key that was written reads back to the bytes it was made from", async () => {
    for (let i = 0; i < 64; ++i) {
        const key = makeKey();
        const kept = hex(key);
        const text = await writeKey(key);
        // Writing does not change the key it was given.
        assert.equal(hex(key), kept);
        assert.equal(hex(await readKey(text)), kept);
        // One wrong character is caught by the check digits. (A fault: a reader that skips them.)
        const at = (i * 7) % text.length;
        const other = text[at] === "2" ? "3" : "2";
        await assert.rejects(readKey(text.slice(0, at) + other + text.slice(at + 1)), AdminKeyError);
    }
    // The first and the last numbers that are keys.
    for (const edge of ["00".repeat(31) + "01", ORDER.slice(0, 63) + "0"]) assert.equal(hex(await readKey(await writeKey(unhex(edge)))), edge);
});

test("the new key's text: made, written, and the bytes wiped", async () => {
    const given = [];
    const text = await newKeyText((bytes) => {
        bytes.set(unhex("0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d"));
        given.push(bytes);
        return bytes;
    });
    assert.equal(text, "KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617");
    // (The text is what the screen shows; the bytes it was written from are not left behind.)
    assert.equal(given.length, 1);
    assert.equal(hex(given[0]), "00".repeat(32));
    const a = await newKeyText();
    const b = await newKeyText();
    assert.match(a, /^[KL][1-9A-HJ-NP-Za-km-z]{51}$/);
    assert.notEqual(a, b);
    assert.equal((await readKey(a)).length, 32);
});

test("a malformed key is refused before anything is done with it; a good one is used once and wiped", async () => {
    // `withKey` is what every screen sends a typed key through: the text is read first, and what uses the key (a
    // request to the node) is not reached with a text that is no key.
    for (const v of vectors.invalid) {
        const used = [];
        await refused(withKey(v.text, async (key) => used.push(key)), v.error, v.name);
        assert.equal(used.length, 0, `${v.name}: something was done with a text that is no key`);
    }
    // A good one: its 32 bytes, once; and whatever became of them, the bytes are wiped when the use is over.
    const seen = [];
    const answer = await withKey(" KwdMAjGmerYanjeui5SHS7JkmpZvVipYvB2LJGU1ZxJwYvP98617\n", async (key) => {
        seen.push({ key, bytes: hex(key) });
        return "what the use answered";
    });
    assert.equal(answer, "what the use answered");
    assert.equal(seen.length, 1);
    assert.equal(seen[0].bytes, "0c28fca386c7a227600b2fe50b7cae11ec86d3bf1fbe471be89827e19d72aa1d");
    assert.equal(hex(seen[0].key), "00".repeat(32), "the key was not wiped after its use");
    // The use failed (the node refused): the same error, and the bytes are wiped all the same.
    const failed = [];
    const refusal = new Error("the node's own words");
    await assert.rejects(
        withKey("5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ", async (key) => {
            failed.push(key);
            throw refusal;
        }),
        (e) => e === refusal,
    );
    assert.equal(hex(failed[0]), "00".repeat(32));
    // ... and when the use throws at once.
    const thrown = [];
    await assert.rejects(
        withKey("5HueCGU8rMjxEXxiPuD5BDku4MkFqeZyd4dZ1jvhTVqvbTLvyTJ", (key) => {
            thrown.push(key);
            throw refusal;
        }),
        (e) => e === refusal,
    );
    assert.equal(hex(thrown[0]), "00".repeat(32));
});

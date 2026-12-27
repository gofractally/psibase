// WHICH CODE CHECKS A KEY NOW, as a page reads it (src/checkers.ts; gofractally/psibase#3275): the packed list
// every host answers at `GET /common/checkers`, one entry for each checker account that holds code the chain runs.
// The cases are the vector file's (doc/consensus/vectors/checkers.json: read, not copied; the terminal's reader is
// held to the same file). What is refused here beyond the file's own refused cases is MADE OF the file's bytes.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { afterEach, test } from "node:test";

const { NO_CHECKER, NO_CHECKERS_HERE, cannotCheckHere, checkerOf, fetchCheckers, fetchCheckersBytes, readCheckers } = await import("../src/checkers.ts");

const file = JSON.parse(readFileSync(new URL("../../../../../../../doc/consensus/vectors/checkers.json", import.meta.url), "utf8"));
const bytesOf = (hex) => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
const hexOf = (bytes) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
/** A list as the file writes one: each account's number in decimal, each hash in hex. */
const written = (checkers) => checkers.map((checker) => ({ account: checker.account.toString(), codeHash: hexOf(checker.codeHash) }));

// (Of a case this reads its name, its packed bytes, its outcome and, of an accepted one, each entry's account and hash: nothing else.)
const ACCEPTED = file.cases.filter((c) => c.outcome === "accepted").map((c) => ({ name: c.name, packed: c.packed, entries: c.entries.map(({ account, codeHash }) => ({ account, codeHash })) }));
const REFUSED = file.cases.filter((c) => c.outcome === "refused");
// (A file that lacks either kind, or has a case of neither, is an error here: not a test that holds nothing.)
if (!ACCEPTED.length || !REFUSED.length || ACCEPTED.length + REFUSED.length !== file.cases.length) throw new Error("doc/consensus/vectors/checkers.json: every case is accepted or refused, and there are both");
/** The file's empty list, its first list of exactly one entry, and its first of more than one: what the cases made here are made of. */
const EMPTY = ACCEPTED.find((c) => c.entries.length === 0);
const ONE = ACCEPTED.find((c) => c.entries.length === 1);
const SOME = ACCEPTED.find((c) => c.entries.length > 1);
if (!EMPTY || !ONE || !SOME) throw new Error("doc/consensus/vectors/checkers.json: no accepted case of no entry, of one entry, or of several");

// THE LIST'S FRAMING AS THESE CASES ARE MADE (two functions; the first test below holds them to the file's own bytes):
/** The bytes of a packed list's entries. */
const bodyOf = (packed) => packed;
/** `entries` (the bytes of one or more each) as a packed list. */
const listOf = (...entries) => Uint8Array.from(entries.flatMap((entry) => [...entry]));

/** The bytes of the one entry of the file's list of one, and of the entries of its list of several. */
const ENTRY = bodyOf(bytesOf(ONE.packed));
const OTHERS = bodyOf(bytesOf(SOME.packed));
const NOT_ONE = /^Error: not a packed list of checkers: the length is no multiple of 40$/;

test("what the cases here are made of is the file's own packing: an entry is 40 bytes, and the file's lists packed again are the file's bytes", () => {
    assert.equal(ENTRY.length, 40);
    assert.equal(OTHERS.length, 40 * SOME.entries.length);
    assert.equal(hexOf(listOf(ENTRY)), ONE.packed);
    assert.equal(hexOf(listOf(OTHERS)), SOME.packed);
    assert.equal(hexOf(listOf()), EMPTY.packed);
});

for (const c of ACCEPTED)
    test(`read: ${c.name}`, () => {
        assert.deepEqual(written(readCheckers(bytesOf(c.packed))), c.entries);
    });

for (const c of REFUSED)
    test(`refused as a whole: ${c.name}`, () => {
        // (In which words: the length's where the bytes are no multiple of 40, whatever else they hold; otherwise one of the two for an entry. The file's `why` is not compared.)
        const words = bytesOf(c.packed).length % 40 ? NOT_ONE : /^Error: (a checker whose hash is 32 zero bytes, which name no code|a checker account listed twice)$/;
        assert.throws(() => readCheckers(bytesOf(c.packed)), words);
    });

test("bytes whose length is no multiple of 40 are refused: a byte short, a byte more, an account and no hash more, an entry of the width that left, of one entry and of several", () => {
    for (const packed of [bytesOf(ONE.packed), bytesOf(SOME.packed)]) {
        assert.throws(() => readCheckers(packed.subarray(0, packed.length - 1)), NOT_ONE, "a byte short");
        assert.throws(() => readCheckers(Uint8Array.of(...packed, 0)), NOT_ONE, "a byte more");
        assert.throws(() => readCheckers(Uint8Array.of(...packed, ...ENTRY.subarray(0, 8))), NOT_ONE, "an account and no hash more");
        assert.throws(() => readCheckers(Uint8Array.of(...packed, ...ENTRY.subarray(0, 16))), NOT_ONE, "an entry of the width that left more");
        assert.throws(() => readCheckers(packed.subarray(0, packed.length - 32)), NOT_ONE, "a hash short");
    }
});

test("a hash of 32 zero bytes names no code: the whole list is refused, wherever the entry stands; a hash with any byte that is not zero names code", () => {
    const zero = Uint8Array.of(...ENTRY.subarray(0, 8), ...new Uint8Array(32));
    for (const packed of [listOf(zero), listOf(zero, OTHERS), listOf(OTHERS, zero)])
        assert.throws(() => readCheckers(packed), /^Error: a checker whose hash is 32 zero bytes, which name no code$/);
    // (One byte that is not zero, wherever it stands: the first, the ninth, the last. A reader that looked at a part of the 32 calls two of these no code.)
    for (const at of [0, 8, 31]) {
        const hash = new Uint8Array(32);
        hash[at] = 1;
        assert.deepEqual(written(readCheckers(listOf(Uint8Array.of(...ENTRY.subarray(0, 8), ...hash)))), [{ account: ONE.entries[0].account, codeHash: hexOf(hash) }], `byte ${at}`);
    }
});

test("the file's hash whose first eight bytes are zero is read whole, as the hash of code", () => {
    const made = ACCEPTED.filter((c) => c.entries.some((entry) => /^0{16}/.test(entry.codeHash) && !/^0{64}$/.test(entry.codeHash)));
    assert.ok(made.length > 0, "doc/consensus/vectors/checkers.json has no accepted case with such a hash");
    for (const c of made) assert.deepEqual(written(readCheckers(bytesOf(c.packed))), c.entries, c.name);
});

test("the same account twice is refused as a whole, with the same hash or another; the same HASH under two accounts is not", () => {
    const otherHash = Uint8Array.of(...ENTRY.subarray(0, 8), ...ENTRY.subarray(8).map((byte) => byte ^ 0x55));
    for (const packed of [listOf(ENTRY, ENTRY), listOf(ENTRY, otherHash), listOf(ENTRY, OTHERS, ENTRY)]) assert.throws(() => readCheckers(packed), /^Error: a checker account listed twice$/);
    // Another account (the first account's number with one bit turned) holding the first's code.
    const otherAccount = Uint8Array.of(ENTRY[0] ^ 1, ...ENTRY.subarray(1));
    assert.deepEqual(
        readCheckers(listOf(ENTRY, otherAccount)).map((checker) => hexOf(checker.codeHash)),
        [ONE.entries[0].codeHash, ONE.entries[0].codeHash],
    );
});

test("the entry of one account is found by its number; an account with no entry is a refusal in its own words, never another's entry", () => {
    for (const c of ACCEPTED) {
        const checkers = readCheckers(bytesOf(c.packed));
        for (const entry of c.entries) assert.deepEqual(written([checkerOf(checkers, BigInt(entry.account))]), [entry], `${c.name}: ${entry.account}`);
        // A number no entry of the list has.
        let absent = 1n;
        while (c.entries.some((entry) => BigInt(entry.account) === absent)) ++absent;
        assert.throws(() => checkerOf(checkers, absent), (e) => e.message === NO_CHECKER, c.name);
    }
    assert.equal(NO_CHECKER, "this chain cannot check that type of key");
});

const realFetch = globalThis.fetch;
afterEach(() => {
    globalThis.fetch = realFetch;
});
const AS_BYTES = "application/octet-stream";
/** The host answers `status` and `body`, as the content type `type` (none where it is null); what was asked of it is written to `seen`. */
const host = (status, body, type = AS_BYTES, seen = []) => {
    globalThis.fetch = async (url, init) => {
        seen.push([url, init]);
        return new Response(body, { status, headers: type === null ? {} : { "Content-Type": type } });
    };
    return seen;
};

/** How the list is asked for: for bytes, and never out of a cache. Nothing else goes with the request. */
const ASKED = { cache: "no-store", headers: { Accept: AS_BYTES } };

test("the list is asked of the host as bytes, never out of a cache, and is the packed list it answers", async () => {
    const seen = host(200, bytesOf(SOME.packed));
    assert.deepEqual([written(await fetchCheckers("https://net.example/")), seen], [SOME.entries, [["https://net.example/common/checkers", ASKED]]]);
    // (This page's own host where none is named.)
    const own = host(200, bytesOf(ONE.packed));
    assert.deepEqual([written(await fetchCheckers()), own], [ONE.entries, [["/common/checkers", ASKED]]]);
});

test("it is asked each time: an answer that changed is the one given, and nothing of the first is kept", async () => {
    host(200, bytesOf(ONE.packed));
    assert.deepEqual(written(await fetchCheckers()), ONE.entries);
    host(200, bytesOf(SOME.packed));
    assert.deepEqual(written(await fetchCheckers()), SOME.entries);
});

test("the empty list, answered as bytes, IS an answer: this chain has no key checker, and every lookup refuses", async () => {
    host(200, bytesOf(EMPTY.packed));
    const none = await fetchCheckers();
    assert.deepEqual(none, []);
    assert.throws(() => checkerOf(none, BigInt(ONE.entries[0].account)), (e) => e.message === NO_CHECKER);
});

test("a host that has no such path (404) is its own outcome, in its own words", async () => {
    host(404, "Not found", "text/plain");
    await assert.rejects(fetchCheckers(), (e) => e.message === NO_CHECKERS_HERE);
    assert.equal(NO_CHECKERS_HERE, "this network does not say which code checks a key");
});

test("any other status is a request that failed, and says the status", async () => {
    host(503, bytesOf(ONE.packed));
    await assert.rejects(fetchCheckers(), /^Error: the network did not say which code checks a key \(503\)$/);
});

test("a 200 that is not answered as bytes is no answer, whatever its body: a list's bytes, a page, nothing at all", async () => {
    for (const [body, type] of [
        [bytesOf(ONE.packed), "text/html"],
        [bytesOf(ONE.packed), null],
        ["<!doctype html><p>", "text/html; charset=utf-8"],
        [bytesOf(EMPTY.packed), "text/plain"],
        [bytesOf(EMPTY.packed), null],
    ]) {
        host(200, body, type);
        await assert.rejects(fetchCheckers(), /^Error: the network did not say which code checks a key: its answer is not bytes$/, String(type));
    }
    // (The content type's parameters and its letters' case are not what is held.)
    host(200, bytesOf(ONE.packed), "Application/Octet-Stream; charset=binary");
    assert.deepEqual(written(await fetchCheckers()), ONE.entries);
});

test("bytes that are no packed list, or a list that is refused, are no answer: the reader's words are given", async () => {
    host(200, bytesOf(ONE.packed).subarray(0, 15));
    await assert.rejects(fetchCheckers(), /^Error: the network did not say which code checks a key: not a packed list of checkers: the length is no multiple of 40$/);
    host(200, listOf(ENTRY, ENTRY));
    await assert.rejects(fetchCheckers(), /^Error: the network did not say which code checks a key: a checker account listed twice$/);
});

// THE BODY AS IT CAME (`fetchCheckersBytes`): the same one request and the same test of the answer, for a reader
// that hands the bytes on UNREAD (the supervisor's host, to a client plugin that asks `key_checkers`).
test("the body is handed on as the host gave it, unread: a list, bytes that are no list, a list this reader refuses, no bytes at all", async () => {
    for (const body of [bytesOf(SOME.packed), bytesOf(ONE.packed).subarray(0, 15), listOf(ENTRY, ENTRY), bytesOf(EMPTY.packed)]) {
        host(200, body);
        assert.equal(hexOf(await fetchCheckersBytes("https://net.example")), hexOf(body));
    }
});

test("what a host answered instead is carried as data beside the words: its status, its content type, and what its body said", async () => {
    const failureOf = async () => {
        try {
            await fetchCheckersBytes();
        } catch (e) {
            return { words: e.message, status: e.status, type: e.type, said: e.said };
        }
        return assert.fail("the reading did not fail");
    };
    host(404, "Not found", "text/plain");
    assert.deepEqual(await failureOf(), { words: NO_CHECKERS_HERE, status: 404, type: "text/plain", said: "Not found" });
    host(503, "busy", "text/plain");
    assert.deepEqual(await failureOf(), { words: "the network did not say which code checks a key (503)", status: 503, type: "text/plain", said: "busy" });
    // (A 200 that is not bytes: what it is said to be is its content type, and its body is not read.)
    host(200, "<!doctype html><p>", "text/html; charset=utf-8");
    assert.deepEqual(await failureOf(), { words: "the network did not say which code checks a key: its answer is not bytes", status: 200, type: "text/html; charset=utf-8", said: "" });
    // (A host that was not reached answered nothing: what the browser threw, as it is.)
    const lost = new TypeError("Failed to fetch");
    globalThis.fetch = async () => {
        throw lost;
    };
    await assert.rejects(fetchCheckersBytes(), (e) => e === lost);
});

// WHAT MAKES A 200 THE LIST is the MEDIA TYPE of its content type, as HTTP has it: the part before the first `;`,
// trimmed, its letters' case not counted. Each case below differs from `application/octet-stream` in one of those.
test("a 200 is the list when the media type of its content type is application/octet-stream: other letters' case, parameters after a `;`, space before the `;`", async () => {
    /** The body read from a host that answers the list as the content type `type`. */
    const readAs = async (type) => {
        host(200, bytesOf(ONE.packed), type);
        return hexOf(await fetchCheckersBytes());
    };
    assert.equal(await readAs("Application/Octet-Stream"), ONE.packed);
    assert.equal(await readAs("application/octet-stream;charset=binary"), ONE.packed);
    assert.equal(await readAs("application/octet-stream ; charset=binary"), ONE.packed);
});

test("a media type that only BEGINS as application/octet-stream is not bytes, and the content type is carried as it came", async () => {
    host(200, bytesOf(ONE.packed), "Application/Octet-StreamX; Version=1");
    await assert.rejects(fetchCheckersBytes(), (e) => e.status === 200 && e.type === "Application/Octet-StreamX; Version=1");
});

// WHAT A PAGE TELLS A PERSON OF A READING THAT FAILED hangs on which of two kinds it is: one that asking again cannot
// mend, and one that it may.
test("a reading that failed is one of two kinds: THIS NETWORK CANNOT (no such path; no entry for the key's type), which asking again does not mend, or it DID NOT ANSWER, which it may", async () => {
    const failureOf = async (reading) => {
        try {
            await reading();
        } catch (e) {
            return e;
        }
        return assert.fail("the reading did not fail");
    };
    host(404, "Not found", "text/plain");
    assert.equal(cannotCheckHere(await failureOf(() => fetchCheckers())), true, "no such path");
    host(200, bytesOf(EMPTY.packed));
    assert.equal(cannotCheckHere(await failureOf(async () => checkerOf(await fetchCheckers(), BigInt(ONE.entries[0].account)))), true, "no entry");

    for (const [name, status, body, type] of [
        ["another status", 503, bytesOf(ONE.packed), AS_BYTES],
        ["not bytes", 200, bytesOf(ONE.packed), "text/html"],
        ["a byte short", 200, bytesOf(ONE.packed).subarray(0, 15), AS_BYTES],
        ["a list that is refused", 200, listOf(ENTRY, ENTRY), AS_BYTES],
    ]) {
        host(status, body, type);
        assert.equal(cannotCheckHere(await failureOf(() => fetchCheckers())), false, name);
    }
    // (No answer at all: the browser's own error, whatever it says.)
    globalThis.fetch = async () => {
        throw new TypeError("Failed to fetch");
    };
    assert.equal(cannotCheckHere(await failureOf(() => fetchCheckers())), false, "no answer");
    // (And a failure that carries nothing: it is not this network's "cannot".)
    assert.equal(cannotCheckHere(undefined), false, "nothing thrown with it");
});

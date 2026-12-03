// @vitest-environment node
// What the host makes of the node's answers to a push that said `after`
// (push-after.ts). The node's words are RTransact.cpp's, as on head 2f9cdcb3b.
import { describe, expect, it } from "vitest";

import { NOT_HELD, afterBlock, notHeld, notTried, notTriedAnswer } from "./push-after";

const WORDS = {
    tooFar: "Not tried: the transaction asked to be tried at or after block 70, which is more than 2 blocks above this node's head, block 59.",
    givenUp: "Not tried: the transaction asked to be tried at or after block 60, and this node's head, block 59, did not reach it in 3 seconds.",
    late: "Not tried: the transaction asked to be tried at or after block 60, and this node did not get to it in time.",
    noSession:
        "Not tried: the transaction asked to be tried at or after block 60, which is above this node's head, block 59. A node holds a transaction for a later block only for a request that carries an account's session.",
    tooLarge:
        "Not tried: the transaction asked to be tried at or after block 60, which is above this node's head, block 59, and is 70000 bytes. A node holds a transaction of at most 65536 bytes for a later block.",
    tooMany: "Not tried: this node already holds 4 transactions of alice for a later block, which is as many as it holds for one account.",
    full: "Not tried: this node already holds as much as it holds for a later block (64 transactions or 1048576 bytes).",
};

describe("the node's answer to a push that said `after`", () => {
    it("is a `Not tried` answer only when it is not 200 and its text begins with the node's words; as text or as bytes", () => {
        expect(notTriedAnswer(409, WORDS.givenUp)).toEqual({ status: 409, text: WORDS.givenUp });
        expect(notTriedAnswer(401, new TextEncoder().encode(WORDS.noSession))).toEqual({ status: 401, text: WORDS.noSession });
        // Applied; a refusal that is not about holding (the chain refused it, the body was too large for a push at all); no body.
        expect(notTriedAnswer(200, WORDS.givenUp)).toBeUndefined();
        expect(notTriedAnswer(409, "something else")).toBeUndefined();
        expect(notTriedAnswer(413, "The transaction is 2000000 bytes. push_transaction accepts at most 1048576 bytes.")).toBeUndefined();
        expect(notTriedAnswer(401, '{"error":"sign-in required"}')).toBeUndefined();
        expect(notTriedAnswer(409, null)).toBeUndefined();
        expect(notTriedAnswer(500, undefined)).toBeUndefined();
    });
    it("409 (too far above the head, the head did not get there, the node did not get to it): NOT tried, said in words with the node's, as the host's failure; it is not `not-held`, so nothing sends it again", () => {
        for (const text of [WORDS.tooFar, WORDS.givenUp, WORDS.late]) {
            const failure = notTried({ status: 409, text });
            expect(failure).toBe(`host: the node did not try this transaction: nothing was applied, and it was not sent again. The node said: ${text}`);
            expect(notHeld(new Error(failure))).toBe(false);
        }
    });
    it("401 (no account's session), 413 (over 64 KiB), 429 (4 held for the account), 503 (the node holds as much as it holds): `not-held`, with the status and the node's words", () => {
        for (const [status, text] of [
            [401, WORDS.noSession],
            [413, WORDS.tooLarge],
            [429, WORDS.tooMany],
            [503, WORDS.full],
        ] as const) {
            const failure = notTried({ status, text });
            expect(failure).toBe(`${NOT_HELD}: ${status}: ${text}`);
            expect(notHeld(new Error(failure))).toBe(true);
            expect(notHeld(failure)).toBe(true);
        }
    });
    it("no other failure reads as `not-held`", () => {
        for (const text of ["chain: not-held: x", "host: the node did not try this transaction", "not-held", "", "timeout"]) expect(notHeld(new Error(text)), text).toBe(false);
    });
});

describe("a block a push may name", () => {
    it("is a whole number from 1 to 2^32 - 1; anything else is no `after`", () => {
        expect(afterBlock(60)).toBe(60);
        expect(afterBlock(0xffff_ffff)).toBe(0xffff_ffff);
        for (const not of [0, -1, 1.5, 0x1_0000_0000, NaN, Infinity, "60", null, undefined, {}]) expect(afterBlock(not), String(not)).toBe(0);
    });
});

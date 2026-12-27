// THE HEAD A TRANSACTION IS SIGNED FOR (doc/consensus/claims.md, section 8; signing-head.ts): what a reading of
// `GET /common/tapos/head` comes to, the one reading a signing holds, and what the door holds a signed transaction
// to for that head. The heads and the transactions are the vector file's (read, not copied): its first transaction
// is one signed for its first head, eight seconds ahead of that head's time.
import { sha256 } from "@noble/hashes/sha256";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { transactionBytes } from "@psibase/common-lib";
import { readSigningHead } from "@psibase/common-lib/tapos";

import { fromHex, toHex } from "./host";
import { NOT_FOR_HEAD, Signing, TOO_LATE, askNode, headOf, whyNoHead, whyNotForHead, whyTooLate } from "./signing-head";
import { packSignedTransaction } from "./transaction";

type HeadCase = { name: string; headTime: string; refBlockIndex: number; refBlockNum: number; refBlockId: string; packed: string };
type TransactionCase = { name: string; transaction: string; id: string; blockId: string; signedHash: string };
/** A transaction whose one claim has a longer fixed part, which a node takes: the claim's bytes there (`packed`, the last of `transaction`) and in the plain form. */
type LongerCase = { name: string; packed: string; plain: string; transaction: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as {
    signingHead: HeadCase[];
    transactions: TransactionCase[];
    takenLonger: LongerCase[];
};
const PACKED = fromHex(file.signingHead[0].packed);
const HEAD = readSigningHead(PACKED);
const TX = Object.fromEntries(file.transactions.map((c) => [c.name, c]));
const ONE = TX["one action, one claim, a recent block"];
const PROOF = new Uint8Array(64).fill(0x5a);
/** What the frame's `sign` recorded: the key, the signature, and the digest the key store was asked to sign. */
const made = (digest?: string) => [{ key: Uint8Array.of(1), signature: PROOF, ...(digest === undefined ? {} : { digest: fromHex(digest) }) }];
const signedOf = (c: TransactionCase, proofs: Uint8Array[] = [PROOF]) => packSignedTransaction(fromHex(c.transaction), proofs);

describe("what a reading of the chain's head comes to", () => {
    it("the node's 67 bytes: the head, with the bytes as they came", () => {
        for (const c of file.signingHead) {
            const read = headOf({ status: 200, body: fromHex(c.packed) });
            const members = read.is === "head" ? [toHex(read.packed), read.head.headTime, read.head.refBlockIndex, read.head.refBlockNum, toHex(read.head.refBlockId)] : read;
            expect(members, c.name).toEqual([c.packed, BigInt(c.headTime), c.refBlockIndex, c.refBlockNum, c.refBlockId]);
        }
    });
    it("404: the chain has no head yet; that is its own outcome, whatever came with it", () => {
        expect(headOf({ status: 404 })).toEqual({ is: "no-head" });
        expect(headOf({ status: 404, body: PACKED })).toEqual({ is: "no-head" });
    });
    it("any other status but 200: the request failed, though a head came with it", () => {
        for (const status of [0, 204, 301, 500, 503]) expect(headOf({ status, body: PACKED }), String(status)).toEqual({ is: "failed", why: `the node answered ${status}` });
    });
    it("200 with bytes that are no head, or a head that contradicts itself: the answer does not hold together", () => {
        const rows: [string, Uint8Array | undefined, RegExp][] = [
            ["no body", undefined, /not a packed signing head/],
            ["one byte short", PACKED.subarray(0, 66), /not a packed signing head/],
            ["a byte after the 67", Uint8Array.from([...PACKED, 0]), /not a packed signing head/],
            ["a JSON text, as the head was answered in the form that left", new TextEncoder().encode('{"refBlockIndex":3,"refBlockSuffix":1,"time":"2027-01-15T08:00:00Z"}'), /not a packed signing head/],
            // Under the head 390 the index 4 names block 388, and the head says 387 (the index is the byte at 1 + 4 + 8 = 13).
            ["an index that does not name its block", Uint8Array.from([...PACKED.subarray(0, 13), 4, ...PACKED.subarray(14)]), /index does not name its block/],
        ];
        for (const [what, body, why] of rows) {
            const read = headOf({ status: 200, body });
            expect(read.is === "unsound" ? read.why : `it is ${read.is}`, what).toMatch(why);
        }
    });
    it("the three ways of having no head are told apart in words, and each says that nothing was signed", () => {
        expect(whyNoHead({ is: "no-head" })).toBe("the chain has no head block yet: nothing was signed");
        expect(whyNoHead({ is: "failed", why: "the node answered 503" })).toBe("the chain's head could not be read (the node answered 503): nothing was signed");
        expect(whyNoHead({ is: "unsound", why: "not a packed signing head" })).toBe(
            "the node's answer for the chain's head does not hold together (not a packed signing head): nothing was signed",
        );
    });
    it("where no key would have signed (a transaction that carries no claim), each says instead what its caller has it say", () => {
        const reads = [{ is: "no-head" }, { is: "failed", why: "the node answered 503" }, { is: "unsound", why: "not a packed signing head" }] as const;
        expect(reads.map((read) => whyNoHead(read, "nothing was sent"))).toEqual([
            "the chain has no head block yet: nothing was sent",
            "the chain's head could not be read (the node answered 503): nothing was sent",
            "the node's answer for the chain's head does not hold together (not a packed signing head): nothing was sent",
        ]);
    });
});

describe("one signing holds one reading of the head", () => {
    it("asks once, however often the head is wanted, and hands back the same reading", () => {
        let asked = 0;
        const signing = new Signing(
            () => (asked++, { status: 200, body: PACKED }),
            () => 0,
        );
        const first = signing.head();
        expect([signing.head() === first, asked]).toEqual([true, 1]);
    });
    it("asks nobody before the head is wanted, and holds nothing until then", () => {
        let asked = 0;
        const signing = new Signing(
            () => (asked++, { status: 200, body: PACKED }),
            () => 0,
        );
        expect([signing.held(), asked]).toEqual([undefined, 0]);
    });
    it("a reading that gave no head is the signing's reading too: nobody is asked again, and no head is held", () => {
        const answers: [string, { status: number; body?: Uint8Array }][] = [
            ["no-head", { status: 404 }],
            ["failed", { status: 500 }],
            ["unsound", { status: 200, body: Uint8Array.of(1) }],
        ];
        for (const [is, answer] of answers) {
            let asked = 0;
            const signing = new Signing(
                () => (asked++, answer),
                () => 0,
            );
            const first = signing.head();
            signing.head();
            expect([first.is, asked, signing.held()], is).toEqual([is, 1, undefined]);
        }
    });
    it("a reader that throws: the request failed, in its words; an Error and a plugin's refusal alike", () => {
        const thrown: unknown[] = [new Error("the network is gone"), { code: 0, producer: { service: "host", plugin: "client" }, message: "the network is gone" }];
        for (const e of thrown) {
            const signing = new Signing(
                () => {
                    throw e;
                },
                () => 0,
            );
            expect(signing.head()).toEqual({ is: "failed", why: "the network is gone" });
        }
    });
    it("counts the host's clock from the moment the answer came, not from when it was asked for", () => {
        let now = 1_000;
        const signing = new Signing(
            () => {
                // The node takes a quarter of a second to answer.
                now += 250;
                return { status: 200, body: PACKED };
            },
            () => now,
        );
        signing.head();
        now = 4_250;
        expect(signing.held()).toEqual({ head: HEAD, sinceMs: 3_000 });
    });
});

describe("the node is asked for the head by one synchronous request of the host's own", () => {
    /** Where the frame that asks is: the supervisor's own host. */
    const at = (url: string) => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(url);
    beforeEach(() => at("https://supervisor.net.example/host.html"));
    afterEach(() => {
        vi.unstubAllGlobals();
        at("about:blank");
    });
    /** A browser's request that answers `status` and `text`; what was asked of it is written to `seen`. */
    const stub = (status: number, text: string, seen: unknown[], fails = false) =>
        vi.stubGlobal(
            "XMLHttpRequest",
            class {
                status = 0;
                responseText = "";
                open(...args: unknown[]) {
                    seen.push(["open", ...args]);
                }
                setRequestHeader(name: string, value: string) {
                    seen.push(["header", name, value]);
                }
                overrideMimeType(type: string) {
                    seen.push(["type", type]);
                }
                send(body: unknown) {
                    seen.push(["send", body]);
                    if (fails) throw new Error("the network is gone");
                    this.status = status;
                    this.responseText = text;
                }
            },
        );
    /** Bytes as a browser hands them over under the charset that keeps every byte: 128 and above in the private range. */
    const kept = (bytes: Uint8Array) => Array.from(bytes, (b) => String.fromCharCode(b < 0x80 ? b : 0xf700 | b)).join("");

    it("a GET, synchronous, that says it wants no answer out of the browser's cache, read so that every byte survives: the status and the body's bytes as they are", () => {
        const seen: unknown[] = [];
        stub(200, kept(PACKED), seen);
        const answer = askNode("/common/tapos/head");
        expect([seen, answer.status, toHex(answer.body ?? new Uint8Array(0))]).toEqual([
            [["open", "GET", "/common/tapos/head", false], ["header", "Cache-Control", "no-cache"], ["type", "text/plain; charset=x-user-defined"], ["send", null]],
            200,
            file.signingHead[0].packed,
        ]);
    });
    it("THE HEADER GOES ONLY TO THIS ORIGIN'S OWN NODE, however its address is written: to another host of the network it would put a request of the browser's own before the one for the head, and none is sent", () => {
        const headers = (uri: string) => {
            const seen: [string, ...unknown[]][] = [];
            stub(200, kept(PACKED), seen);
            askNode(uri);
            return seen.filter(([what]) => what === "header");
        };
        expect([headers("https://supervisor.net.example/common/tapos/head"), headers("https://transact.net.example/common/tapos/head")]).toEqual([[["header", "Cache-Control", "no-cache"]], []]);
    });
    it("a 404 comes back as a 404, which is the chain having no head", () => {
        stub(404, "Not found", []);
        expect(headOf(askNode("/common/tapos/head"))).toEqual({ is: "no-head" });
    });
    it("a request that cannot be made throws (which a signing reads as a failed request: above)", () => {
        stub(0, "", [], true);
        expect(() => askNode("/common/tapos/head")).toThrow("the network is gone");
    });
});

describe("what the door holds a signed transaction to for the head it was signed for", () => {
    it("passes the file's transaction, signed for the file's head by the file's hash", () => {
        expect(whyNotForHead(signedOf(ONE), made(ONE.signedHash), HEAD, 0)).toBeUndefined();
    });
    it("a header that names another block than the head's is refused, in the libraries' one sentence", () => {
        expect(whyNotForHead(signedOf(ONE), made(ONE.signedHash), { ...HEAD, refBlockIndex: 4 }, 0)).toBe(
            `${NOT_FOR_HEAD}: the transaction's header does not name the block it would be signed for`,
        );
    });
    it("claims with a budget of 0 are refused, though all else of it is right; no claim and a budget of 0 is what no claim states", () => {
        // The file's transaction with its budget (the two bytes after the size, the 8 of the expiration, the 2 flags and the index) written 0.
        const zero = fromHex(ONE.transaction);
        zero[15] = 0;
        zero[16] = 0;
        const digest = toHex(sha256(transactionBytes.signedPreimage(HEAD.refBlockId, sha256(zero))));
        expect(whyNotForHead(packSignedTransaction(zero, [PROOF]), made(digest), HEAD, 0)).toBe(`${NOT_FOR_HEAD}: it carries claims and states no budget for their proofs`);
        expect(whyNotForHead(signedOf(TX["no claim"], []), [], HEAD, 0)).toBeUndefined();
    });
    it("what the key store signed must be the hash for THAT block and THIS transaction: the bare id, the hash for a fork's block and the hash of another transaction are refused", () => {
        const rows: Record<string, string> = {
            "the bare id (what the form that left signed)": ONE.id,
            "the hash for a fork's block 387": TX["the same transaction on a fork with another block 387"].signedHash,
            "the hash of another transaction for this block": TX["two actions, two claims"].signedHash,
        };
        for (const [what, digest] of Object.entries(rows))
            expect(whyNotForHead(signedOf(ONE), made(digest), HEAD, 0), what).toBe(`${NOT_FOR_HEAD}: what the key store signed is not this transaction for the block its header names`);
    });
    it("a signature whose digest was not recorded is no signature for this head; nor is a second one for something else beside the right one", () => {
        expect(whyNotForHead(signedOf(ONE), made(), HEAD, 0)).toBe(`${NOT_FOR_HEAD}: what the key store signed is not this transaction for the block its header names`);
        expect(whyNotForHead(signedOf(ONE), [...made(ONE.signedHash), ...made(ONE.id)], HEAD, 0)).toBe(
            `${NOT_FOR_HEAD}: what the key store signed is not this transaction for the block its header names`,
        );
    });
    it("HASH MODE: a signature that comes when the transaction's life is over is too late; a millisecond before, it is not", () => {
        // The file's transaction expires at 1,800,000,008 and its head's time is 1,800,000,000: it lives 8 seconds.
        expect(whyNotForHead(signedOf(ONE), made(ONE.signedHash), HEAD, 7_999)).toBeUndefined();
        expect(whyNotForHead(signedOf(ONE), made(ONE.signedHash), HEAD, 8_000)).toBe(TOO_LATE);
    });
    it("the same rule alone, for a page's call: too late at the 8 seconds, not before; and the sentence is the plain one", () => {
        expect(whyTooLate(signedOf(ONE), HEAD, 7_999)).toBeUndefined();
        expect(whyTooLate(signedOf(ONE), HEAD, 8_000)).toBe(TOO_LATE);
        expect(TOO_LATE).toBe("the signature came later than this transaction can live; nothing was sent. Try again.");
    });
    it("A PAGE'S CALL WHOSE CLAIM HAS A LONGER FIXED PART, WHICH A NODE TAKES, IS NOT CALLED TOO LATE HERE, however late it is: the door reads with the signer's exact reader, which does not read that form, and leaves it to the node (the file's `takenLonger` case of a fixed part of 40; with its claim in the plain form the same transaction is too late at its 8 seconds)", () => {
        const c = file.takenLonger.find((one) => one.name === "a fixed part of 40, places 40 and 41")!;
        // (The case's transaction is in hash mode and expires 8 seconds after the file's head's time; its one claim's own bytes are its last.)
        const plain = c.transaction.slice(0, -c.packed.length) + c.plain;
        expect(whyTooLate(packSignedTransaction(fromHex(plain), [PROOF]), HEAD, 8_000)).toBe(TOO_LATE);
        for (const sinceMs of [8_000, 1_000_000_000]) expect(whyTooLate(packSignedTransaction(fromHex(c.transaction), [PROOF]), HEAD, sinceMs), String(sinceMs)).toBeUndefined();
    });
    it("SEQUENCED: its header holds a sequence and no time, so it is never too late", () => {
        const sequenced = TX["sequenced, an old block"];
        // The head that names that case's block: index 129 is the multiple 8,192 under a head a little past it.
        const head = { ...HEAD, headNum: 8_200, refBlockIndex: 129, refBlockNum: 8_192, refBlockId: fromHex(sequenced.blockId) };
        expect(whyNotForHead(signedOf(sequenced), made(sequenced.signedHash), head, 1_000_000_000)).toBeUndefined();
        expect(whyTooLate(signedOf(sequenced), head, 1_000_000_000)).toBeUndefined();
    });
    it("bytes that are no signed transaction in its one form do not pass the host's door; a page's door, which only looks for too late, leaves them to the node", () => {
        expect(whyNotForHead(Uint8Array.of(1, 2, 3), [], HEAD, 0)).toMatch(new RegExp(`^${NOT_FOR_HEAD}: `));
        expect(whyTooLate(Uint8Array.of(1, 2, 3), HEAD, 1_000_000_000)).toBeUndefined();
    });
});

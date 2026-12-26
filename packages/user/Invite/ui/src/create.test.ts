import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

import { methodToNumber } from "../../../../../external/psio/js/src/compress-name";
import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import type { Checker } from "../../../CommonApi/common/packages/common-lib/src/checkers";
import { SIGNATURE_CHECK_GAS, type SigningHead, budgetOutcome } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { type Bytes, LIMIT_TOO_SMALL, LIST_FAILED, NETWORK_CANNOT, NOT_IN_TIME, NO_ANSWER, type Node, OUT_OF_FUEL, type Sent, askCheckers, askHead, detailFor, failedReply, isFuelRefusal, isTimeRefusal, refusalOf, sendFresh } from "./create";
import { make, open, sign } from "./link";
import { FILE_HEAD, FILE_HEADS, HOST_CHECKERS, type Read, fromHex, headOfCase, idOfCode, packCheckers, preimageOf, readSigned, toHex, wireOf } from "./new-form.testkit";

const ACTION = { sender: "cred-sys", service: "invite", method: "newAccount", rawData: "0401000000ff" };
const TOO_EARLY = "transaction was submitted too early: it may expire at most 10 seconds after the block's time";
const EXPIRED = "transaction has expired";
/** What a chain says of a transaction that names a block it does not hold: the node and Transact say it in the same words. */
const OTHER_BLOCK = "the transaction names a block this chain does not hold";
/** The chain's time in the tests: 2027-01-15T08:00:00Z, in seconds. */
const S = 1_800_000_000;

// THE INVITE'S KEY: a real one, opened as the accept page opens it (link.ts), so that the proof in what is sent
// is checked as a signature and not as a word a double returned.
let KEY: { sign: CryptoKey; publicKey: Bytes };
let VERIFY: CryptoKey;
beforeAll(async () => {
    const made = await make();
    KEY = (await open(made.sealed, made.secret))!;
    VERIFY = await crypto.subtle.importKey("spki", KEY.publicKey, { name: "ECDSA", namedCurve: "P-256" }, false, ["verify"]);
});
/** The claim as the accept page gives it: the invite's key, and the default checker ACCOUNT of a key of its type, by name. */
const claim = () => ({ account: "verify-r1", rawData: toHex(KEY.publicKey) });
/** What is said, to the page and to whoever helps, where the host's list has no entry for that account. */
const NO_CHECKER = "this chain cannot check that type of key";

type Clock = { seconds: number; index?: number; limit?: bigint };
/** The whole id of the block a head names at `index`: one no other index has. */
const blockIdOf = (index: number) => Uint8Array.from({ length: 32 }, (_, i) => (index + i + 1) & 0xff);
/** The head of a chain whose time is `seconds`, naming the block at `index`, under the pair of the file's first head unless `limit` says otherwise. */
const headAt = ({ seconds, index = 7, limit = FILE_HEAD.claimGasLimit }: Clock): SigningHead => ({ ...FILE_HEAD, headTime: BigInt(seconds), refBlockIndex: index, refBlockId: blockIdOf(index), claimGasLimit: limit });
const headerOf = ({ tapos }: Read) => ({ expiration: tapos.expiration, flags: tapos.flags, refBlockIndex: tapos.refBlockIndex });

/**
 * A node whose chain is at `clock`, and which answers each sending with the next of `answers`. `log`: every asking
 * of the node and of the key, in order; `heads`: each head it answered; `handed`: what the key was handed to sign;
 * `sent`: each sending, read back with psio's records (new-form.testkit.ts), not with the module that packed it.
 * `host.checkers`: what it answers for the code that checks a key, at each asking (a test may change it).
 */
const nodeOf = (clock: Clock, answers: Sent[], checkers: Checker[] = HOST_CHECKERS) => {
    const log: string[] = [];
    const heads: SigningHead[] = [];
    const handed: Bytes[] = [];
    const sent: Read[] = [];
    const host = { checkers };
    const node: Node = {
        head: async () => {
            log.push("head");
            heads.push(headAt(clock));
            return heads[heads.length - 1];
        },
        checkers: async () => {
            log.push("checkers");
            return host.checkers;
        },
        sign: async (bytes) => {
            log.push("sign");
            handed.push(bytes);
            return sign(KEY.sign, bytes);
        },
        send: async (bytes) => {
            log.push("send");
            sent.push(readSigned(bytes));
            return answers.shift() ?? { ok: false, why: "no answer left" };
        },
    };
    return { node, log, heads, handed, sent, host };
};

afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

// THE CREATING TRANSACTION, as doc/consensus/claims.md has it (sections 2, 3 and 8): packed by the page itself,
// with the 13-byte header, a budget counted in the head's pair, and signed for the whole id of the block it names.
describe("the creating transaction", () => {
    it("is hash mode: it ends 8 seconds after the HEAD's time, carries no flag, and names the block the head gives", async () => {
        const { node, sent } = nodeOf({ seconds: S, index: 7 }, [{ ok: true }]);
        await sendFresh(node, ACTION, claim());
        expect(sent.map(headerOf)).toEqual([{ expiration: BigInt(S + 8), flags: 0, refBlockIndex: 7 }]);
    });

    for (const limit of [FILE_HEAD.claimGasLimit, FILE_HEAD.claimGasLimit * 2n])
        it(`states the smallest budget that covers one setup and one signature check under the head's pair (limit ${limit})`, async () => {
            const { node, sent } = nodeOf({ seconds: S, limit }, [{ ok: true }]);
            await sendFresh(node, ACTION, claim());
            expect(budgetOutcome(limit, FILE_HEAD.claimGasSetup, sent[0].tapos.claimBudget, [SIGNATURE_CHECK_GAS]).refused).toBeNull();
            expect(budgetOutcome(limit, FILE_HEAD.claimGasSetup, sent[0].tapos.claimBudget - 1, [SIGNATURE_CHECK_GAS]).refused).toBe("a run is over the budget");
        });

    it("has the one action, by the numbers of its names, with its bytes as they were given", async () => {
        const { node, sent } = nodeOf({ seconds: S }, [{ ok: true }]);
        await sendFresh(node, ACTION, claim());
        expect(sent[0].actions.map((a) => [a.sender, a.service, a.method, toHex(a.rawData)])).toEqual([
            [accountNumber("cred-sys"), accountNumber("invite"), methodToNumber("newAccount"), "0401000000ff"],
        ]);
    });

    it("has one claim: the invite's key, and THE ID THE HOST ANSWERED for the code verify-r1 holds now (not that account's number, not another entry's id)", async () => {
        const { node, sent } = nodeOf({ seconds: S }, [{ ok: true }]);
        await sendFresh(node, ACTION, claim());
        expect(sent[0].claims.map((c) => [toHex(c.verifier), toHex(c.rawData)])).toEqual([[toHex(idOfCode("the code verify-r1 holds")), toHex(KEY.publicKey)]]);
        // (What it would be if the checker were named by its account: these 8 bytes are not that.)
        expect(toHex(idOfCode("the code verify-r1 holds"))).not.toBe(wireOf(accountNumber("verify-r1")));
    });

    it("looks its key's checker ACCOUNT up in the one table (common-lib verifier.ts: the default for a P-256 key), and keeps no name of its own: where the table names another account, that one is the invite key's", async () => {
        const table = "../../../CommonApi/common/packages/common-lib/src/verifier";
        vi.resetModules();
        vi.doMock(table, () => ({ verifierForKeyType: (type: string) => (type === "secp256r1" ? "verify-new" : "verify-other") }));
        try {
            expect((await import("./create")).INVITE_KEY_CHECKER).toBe("verify-new");
        } finally {
            vi.doUnmock(table);
            vi.resetModules();
        }
    });

    it("READS THE ID FOR EACH CREATING TRANSACTION: the host's answer changed between two presses, and the second carries the new id", async () => {
        const { node, sent, host } = nodeOf({ seconds: S }, [{ ok: false, why: "account already exists" }, { ok: true }]);
        await sendFresh(node, ACTION, claim());
        // (The checker account was given other code between the two.)
        host.checkers = [{ account: accountNumber("verify-r1"), codeId: idOfCode("the code verify-r1 holds after it was replaced") }];
        await sendFresh(node, ACTION, claim());
        expect(sent.map((one) => toHex(one.claims[0].verifier))).toEqual([toHex(idOfCode("the code verify-r1 holds")), toHex(idOfCode("the code verify-r1 holds after it was replaced"))]);
    });

    it("hands the key the 86 bytes whose hash it signs: the tag, the WHOLE id of the block it names, the transaction's id", async () => {
        const { node, heads, handed, sent } = nodeOf({ seconds: S }, [{ ok: true }]);
        await sendFresh(node, ACTION, claim());
        expect(handed.map(toHex)).toEqual([toHex(preimageOf(sent[0].transaction, heads[0].refBlockId))]);
    });

    it("carries one proof: the key's signature for the block it names", async () => {
        const { node, heads, sent } = nodeOf({ seconds: S }, [{ ok: true }]);
        await sendFresh(node, ACTION, claim());
        expect(sent[0].proofs.map((proof) => proof.length)).toEqual([64]);
        expect(await crypto.subtle.verify({ name: "ECDSA", hash: "SHA-256" }, VERIFY, sent[0].proofs[0], preimageOf(sent[0].transaction, heads[0].refBlockId))).toBe(true);
    });

    it("never reads this computer's clock", async () => {
        // The computer believes it is 2031; the chain is in 2027.
        const now = vi.spyOn(Date, "now").mockReturnValue(Date.parse("2031-06-01T00:00:00Z"));
        const { node, sent } = nodeOf({ seconds: S }, [{ ok: true }]);
        await sendFresh(node, ACTION, claim());
        expect(sent[0].tapos.expiration).toBe(BigInt(S + 8));
        expect(now).not.toHaveBeenCalled();
    });

    it("reads the head and which code checks a key when it is called, once each, and asks the node nothing else before it sends: no head of an earlier press is kept", async () => {
        const clock = { seconds: S, index: 100 };
        const { node, log, sent } = nodeOf(clock, [{ ok: false, why: "account already exists" }, { ok: true }]);
        // An earlier press (the name was taken a moment before): it read the head of its own moment.
        await sendFresh(node, ACTION, claim());
        // The person chooses another name and takes 45 seconds over the passkey; the chain goes on.
        clock.seconds = S + 45;
        clock.index = 17;
        log.length = 0;
        await sendFresh(node, ACTION, claim());
        expect(log).toEqual(["head", "checkers", "sign", "send"]);
        expect(headerOf(sent[1])).toEqual({ expiration: BigInt(S + 53), flags: 0, refBlockIndex: 17 });
    });
});

// WHICH CODE CHECKS A KEY NOW, AS THE PAGE ASKS FOR IT (gofractally/psibase#3275): `GET /common/checkers` of this
// page's own host, read with the shared library's reader (common-lib checkers.ts, held to its own vector file). The
// answers here are packed with psio's records (new-form.testkit.ts), another packer than that reader.
describe("which code checks a key now, asked by the page", () => {
    /** A host that answers `bytes` with `status`, as bytes; `asked`: what each asking was made with. */
    const answering = (bytes: Uint8Array<ArrayBuffer>, status = 200, asked: unknown[][] = []) =>
        vi.stubGlobal("fetch", async (...args: unknown[]) => {
            asked.push(args);
            return new Response(bytes, { status, headers: { "Content-Type": "application/octet-stream" } });
        });

    it("reads the host's list, entry by entry in its order, from the bytes it answers; asked of this page's own host, once, and never a cache", async () => {
        const asked: unknown[][] = [];
        answering(packCheckers(HOST_CHECKERS), 200, asked);
        expect((await askCheckers()).map((c) => [c.account, toHex(c.codeId)])).toEqual(HOST_CHECKERS.map((c) => [c.account, toHex(c.codeId)]));
        expect(asked).toEqual([["/common/checkers", { cache: "no-store" }]]);
    });

    it("says in the library's words that the host has no such path (404)", async () => {
        answering(new TextEncoder().encode("Not Found"), 404);
        await expect(askCheckers()).rejects.toThrow(/^this network does not say which code checks a key$/);
    });

    it("takes no answer that is a byte short of a list", async () => {
        answering(packCheckers(HOST_CHECKERS).slice(0, -1));
        await expect(askCheckers()).rejects.toThrow("not a packed list of checkers");
    });
});

// THE SIGNING HEAD AS THE PAGE ASKS FOR IT (section 8): `GET /common/tapos/head` answers packed bytes; the cases
// are those of doc/consensus/vectors/signed-transaction.json, read from the file.
describe("the node's signing head, asked by the page", () => {
    /** A node that answers `bytes` with `status`; `asked`: what each asking was made with. */
    const answering = (bytes: Uint8Array, status = 200, asked: unknown[][] = []) =>
        vi.stubGlobal("fetch", async (...args: unknown[]) => {
            asked.push(args);
            return { ok: status >= 200 && status < 300, status, arrayBuffer: async () => Uint8Array.from(bytes).buffer };
        });

    for (const c of FILE_HEADS)
        it(`reads ${c.name} from the bytes the node answers`, async () => {
            answering(fromHex(c.packed));
            expect(await askHead()).toEqual(headOfCase(c));
        });

    it("asks this page's own host, once, and never a cache", async () => {
        const asked: unknown[][] = [];
        answering(fromHex(FILE_HEADS[0].packed), 200, asked);
        await askHead();
        expect(asked).toEqual([["/common/tapos/head", { cache: "no-store" }]]);
    });

    it("says in its own words that the network did not answer, with the status", async () => {
        answering(new TextEncoder().encode("Not Found"), 404);
        await expect(askHead()).rejects.toThrow("the network did not say where its chain is (404)");
    });

    it("takes no answer that is a byte short of a head", async () => {
        answering(fromHex(FILE_HEADS[0].packed).slice(0, 66));
        await expect(askHead()).rejects.toThrow("not a packed signing head");
    });

    it("takes no answer that has a byte after the head", async () => {
        answering(Uint8Array.of(...fromHex(FILE_HEADS[0].packed), 0));
        await expect(askHead()).rejects.toThrow("not a packed signing head");
    });
});

describe("a refusal of the header's time", () => {
    it("is recognised in the chain's words, and nothing else is", () => {
        expect(isTimeRefusal(TOO_EARLY)).toBe(true);
        expect(isTimeRefusal(EXPIRED)).toBe(true);
        expect(isTimeRefusal("The transaction expired before it was in a block.")).toBe(true);
        expect(isTimeRefusal("This invite has expired")).toBe(false);
        expect(isTimeRefusal("account already exists")).toBe(false);
        expect(isTimeRefusal("unreachable")).toBe(false);
        expect(isTimeRefusal("duplicate transaction")).toBe(false);
    });

    it("is read from a reply that is an error status: the node refuses such a transaction before it tries it", () => {
        // (What the node answers the page that signed its clock + 60 s: status 500 and its answer for a refusal,
        // whose text is Transact's own words with no service name before them.)
        const refused = (text: string) => JSON.stringify({ cause: "service", error: { trxId: "00".repeat(32), bytes: "00" }, text });
        expect(refusalOf(500, refused(TOO_EARLY))).toBe(TOO_EARLY);
        expect(isTimeRefusal(refusalOf(500, refused(TOO_EARLY)))).toBe(true);
        expect(refusalOf(500, refused("transaction has expired"))).toBe("transaction has expired");
        expect(refusalOf(500, refused("something else"))).toBe("unreachable");
        // A 500 that is not JSON is the node's words for the same refusal (a failed serve run, as the node answers
        // Transact's own refusals today): the time's refusal is known in them.
        expect(refusalOf(500, TOO_EARLY)).toBe(TOO_EARLY);
        expect(isTimeRefusal(refusalOf(500, `service 'transact' aborted with message: ${TOO_EARLY}`))).toBe(true);
        expect(refusalOf(500, "something else")).toBe("unreachable");
        // A 500 with no body, or with JSON of another form, says nothing that is relied on.
        expect(refusalOf(500, "")).toBe("unreachable");
        expect(refusalOf(500, "{}")).toBe("unreachable");
        expect(refusalOf(502, "")).toBe("unreachable");
        expect(refusalOf(401, refused(TOO_EARLY))).toBe("closed");
        expect(refusalOf(403, "")).toBe("closed");
    });

    /** Two signings: the first refused with `refusal`, by which time the chain is 20 seconds and 20 blocks on. */
    const twice = async (refusal: string) => {
        const clock = { seconds: S, index: 100 };
        const made = nodeOf(clock, [{ ok: false, why: refusal }, { ok: true }]);
        const send = made.node.send;
        made.node.send = async (bytes) => {
            const said = await send(bytes);
            // (By the time the refusal is back the chain is elsewhere.)
            clock.seconds = S + 20;
            clock.index = 120;
            return said;
        };
        return { ...made, result: await sendFresh(made.node, ACTION, claim()) };
    };

    for (const refusal of [TOO_EARLY, EXPIRED]) {
        it(`reads the head again and signs again once: "${refusal.slice(0, 60)}"`, async () => {
            const { result, log } = await twice(refusal);
            expect(result).toEqual({ ok: true });
            expect(log).toEqual(["head", "checkers", "sign", "send", "head", "checkers", "sign", "send"]);
        });
    }

    it("gives each signing the header of its own head", async () => {
        const { sent } = await twice(TOO_EARLY);
        expect(sent.map(headerOf)).toEqual([
            { expiration: BigInt(S + 8), flags: 0, refBlockIndex: 100 },
            { expiration: BigInt(S + 28), flags: 0, refBlockIndex: 120 },
        ]);
    });

    it("signs each time for the block of its own head", async () => {
        const { heads, handed, sent } = await twice(TOO_EARLY);
        expect(handed.map(toHex)).toEqual([toHex(preimageOf(sent[0].transaction, heads[0].refBlockId)), toHex(preimageOf(sent[1].transaction, heads[1].refBlockId))]);
    });

    it("sends the same action and claim the second time", async () => {
        const { sent } = await twice(TOO_EARLY);
        expect([sent[1].actions, sent[1].claims]).toEqual([sent[0].actions, sent[0].claims]);
    });

    it("the second signing is a transaction formed anew: it carries the id the host answers THEN, where the checker's code was replaced meanwhile", async () => {
        const made = nodeOf({ seconds: S }, [{ ok: false, why: TOO_EARLY }, { ok: true }]);
        const send = made.node.send;
        made.node.send = async (bytes) => {
            const said = await send(bytes);
            // (By the time the refusal is back the checker account holds other code.)
            made.host.checkers = [{ account: accountNumber("verify-r1"), codeId: idOfCode("the code verify-r1 holds after it was replaced") }];
            return said;
        };
        expect(await sendFresh(made.node, ACTION, claim())).toEqual({ ok: true });
        expect(made.sent.map((one) => toHex(one.claims[0].verifier))).toEqual([toHex(idOfCode("the code verify-r1 holds")), toHex(idOfCode("the code verify-r1 holds after it was replaced"))]);
    });

    it("is not tried a third time: two refusals are told as not in time", async () => {
        const { node, log } = nodeOf({ seconds: S }, [{ ok: false, why: TOO_EARLY }, { ok: false, why: EXPIRED }, { ok: true }]);
        expect(await sendFresh(node, ACTION, claim())).toEqual({ ok: false, why: NOT_IN_TIME });
        expect(log.filter((step) => step === "send")).toHaveLength(2);
        expect(log.filter((step) => step === "sign")).toHaveLength(2);
    });

    it("any other refusal is returned as it is, with no second signing", async () => {
        for (const why of ["account already exists", "This invite has expired", "unreachable", "closed", "refused"]) {
            const { node, log } = nodeOf({ seconds: S }, [{ ok: false, why }, { ok: true }]);
            expect(await sendFresh(node, ACTION, claim())).toEqual({ ok: false, why });
            expect(log.filter((step) => step === "send")).toHaveLength(1);
        }
    });

    it("a refusal that names another block than was signed is not one of the time, and nothing signs again by itself", async () => {
        expect(isTimeRefusal(OTHER_BLOCK)).toBe(false);
        const { node, log } = nodeOf({ seconds: S }, [{ ok: false, why: OTHER_BLOCK }, { ok: true }]);
        expect(await sendFresh(node, ACTION, claim())).toEqual({ ok: false, why: OTHER_BLOCK });
        expect(log).toEqual(["head", "checkers", "sign", "send"]);
    });

    it("the second refusal, if of another kind, is the one told", async () => {
        const { node } = nodeOf({ seconds: S }, [{ ok: false, why: TOO_EARLY }, { ok: false, why: "account already exists" }]);
        expect(await sendFresh(node, ACTION, claim())).toEqual({ ok: false, why: "account already exists" });
    });

    it("a head that cannot be read is an error, not a guess from the clock", async () => {
        const { node, log } = nodeOf({ seconds: S }, [{ ok: true }]);
        node.head = async () => {
            throw new Error("the network did not say where its chain is");
        };
        await expect(sendFresh(node, ACTION, claim())).rejects.toThrow("did not say where its chain is");
        expect(log).toEqual([]);
    });

    // A LIST THAT CANNOT BE READ, as the host really answers it (the page's own asking, `askCheckers`, over a host
    // that answers `status`, `body` and the content type): never a guess, the key is asked nothing, nothing is sent,
    // and the page is told WHICH OF TWO KINDS it is, with the library's words kept for whoever is asked to help.
    const list = packCheckers(HOST_CHECKERS);
    for (const [what, status, body, type, why, detail] of [
        ["the host has no such path (404)", 404, new TextEncoder().encode("Not Found"), "text/plain", "network-cannot", "this network does not say which code checks a key"],
        ["the host answers another status", 503, list, "application/octet-stream", "no-answer", "the network did not say which code checks a key (503)"],
        ["the answer is not bytes", 200, list, "text/html", "no-answer", "the network did not say which code checks a key: its answer is not bytes"],
        ["the answer is a byte short of a list", 200, list.slice(0, -1), "application/octet-stream", "no-answer", "the network did not say which code checks a key: not a packed list of checkers: the length is no multiple of 16"],
    ] as const)
        it(`a list of checkers that cannot be read because ${what} is told as "${why}": the key is asked nothing and nothing is sent`, async () => {
            vi.stubGlobal("fetch", async () => new Response(body, { status, headers: { "Content-Type": type } }));
            const { node, log } = nodeOf({ seconds: S }, [{ ok: true }]);
            node.checkers = askCheckers;
            expect([await sendFresh(node, ACTION, claim()), log]).toEqual([{ ok: false, why, detail }, ["head"]]);
        });

    it('a list of checkers that is not answered at all is told as "no-answer", in the browser\'s words: the key is asked nothing and nothing is sent', async () => {
        vi.stubGlobal("fetch", async () => {
            throw new TypeError("Failed to fetch");
        });
        const { node, log } = nodeOf({ seconds: S }, [{ ok: true }]);
        node.checkers = askCheckers;
        expect([await sendFresh(node, ACTION, claim()), log]).toEqual([{ ok: false, why: "no-answer", detail: "Failed to fetch" }, ["head"]]);
    });
});

describe("what is not signed", () => {
    it("is a transaction the chain's limit does not cover one signature of: the page says so, and the key is asked nothing", async () => {
        const { node, log } = nodeOf({ seconds: S, limit: SIGNATURE_CHECK_GAS }, [{ ok: true }]);
        expect(await sendFresh(node, ACTION, claim())).toEqual({ ok: false, why: "the chain's limit for proofs does not cover one signature", detail: "the chain's limit for proofs does not cover one signature" });
        expect(log).toEqual(["head"]);
    });

    it("the vault's window is told that as a refusal, with the sentence for whoever is asked to help", () => {
        expect(failedReply({ why: LIMIT_TOO_SMALL, detail: LIMIT_TOO_SMALL })).toEqual({ created: false, code: "refused", detail: "the chain's limit for proofs does not cover one signature" });
    });

    it("is a transaction whose key THIS CHAIN CANNOT CHECK: the host's list has no entry for the key type's checker account, the page says so, the key is asked nothing and nothing is sent", async () => {
        const others = HOST_CHECKERS.filter((checker) => checker.account !== accountNumber("verify-r1"));
        for (const checkers of [[], others, [{ account: accountNumber("verify-r1") + 1n, codeId: idOfCode("the code verify-r1 holds") }]] as Checker[][]) {
            const { node, log } = nodeOf({ seconds: S }, [{ ok: true }], checkers);
            expect([await sendFresh(node, ACTION, claim()), log], `${checkers.length} entries`).toEqual([{ ok: false, why: "network-cannot", detail: NO_CHECKER }, ["head", "checkers"]]);
        }
    });

    // WHAT THE PERSON IS TOLD OF A LIST THAT COULD NOT BE HAD. The vault's window is told the kind as a code of its
    // own (never "refused", whose sentence says to press again), and the library's words go with it for "Details".
    it("the vault's window is told each kind by its own code, with the library's words for whoever is asked to help", () => {
        expect(failedReply({ why: NETWORK_CANNOT, detail: NO_CHECKER })).toEqual({ created: false, code: "network-cannot", detail: "this chain cannot check that type of key" });
        expect(failedReply({ why: NO_ANSWER, detail: "the network did not say which code checks a key (503)" })).toEqual({ created: false, code: "no-answer", detail: "the network did not say which code checks a key (503)" });
    });

    it('the person is told to press again ONLY where pressing again can help: where this network cannot, the sentence says whom to tell; where it did not answer, "press again" is true', () => {
        expect(LIST_FAILED[NETWORK_CANNOT]).not.toMatch(/again/i);
        expect(LIST_FAILED[NETWORK_CANNOT]).toMatch(/Tell whoever invited you\.$/);
        expect(LIST_FAILED[NO_ANSWER]).toMatch(/press again\.$/);
    });

    it("the words behind Details are those of THIS page's last creation, and only for the failure the vault's window tells back: one it found by itself has none here", () => {
        const last = { code: "no-answer", detail: "the network did not say which code checks a key (503)" };
        expect(detailFor("no-answer", last)).toBe("the network did not say which code checks a key (503)");
        expect(detailFor("network-cannot", last)).toBeUndefined();
        expect(detailFor("no-answer", undefined)).toBeUndefined();
    });

    for (const [what, action, account] of [
        ["the sender", { ...ACTION, sender: "Cred Sys" }, "verify-r1"],
        ["the service", { ...ACTION, service: "Cred Sys" }, "verify-r1"],
        ["the claim's checker account", ACTION, "Cred Sys"],
    ] as const)
        it(`is a transaction in which ${what} is no account's name: the node and the key are asked nothing`, async () => {
            const { node, log } = nodeOf({ seconds: S }, [{ ok: true }]);
            await expect(sendFresh(node, action, { ...claim(), account })).rejects.toThrow("Cred Sys is not an account's name");
            expect(log).toEqual([]);
        });

    for (const [what, action, key] of [
        ["the action's", { ...ACTION, rawData: "040g" }, "aa"],
        ["the claim's", ACTION, "abc"],
    ] as const)
        it(`is a transaction in which ${what} bytes are not written as bytes: the node and the key are asked nothing`, async () => {
            const { node, log } = nodeOf({ seconds: S }, [{ ok: true }]);
            await expect(sendFresh(node, action, { account: "verify-r1", rawData: key })).rejects.toThrow("is not bytes in hex");
            expect(log).toEqual([]);
        });
});

describe("a refusal for the invitation's prepaid fuel", () => {
    // What a node answered the first use of an invite on a chain just started (gofractally/psibase#2532).
    const SHORT = "cred-sys.0 has insufficient resource balance";

    it("is recognised when it is the credential's reserve that is short, and nothing else is", () => {
        expect(isFuelRefusal(SHORT)).toBe(true);
        expect(isFuelRefusal("cred-sys.4294967295 has insufficient resource balance")).toBe(true);
        // Another account's fuel, the credential account's own, or other words: not this.
        expect(isFuelRefusal("alice has insufficient resource balance")).toBe(false);
        expect(isFuelRefusal("alice.cred-sys.0 has insufficient resource balance")).toBe(false);
        expect(isFuelRefusal("cred-sys has insufficient resource balance")).toBe(false);
        expect(isFuelRefusal("account already exists")).toBe(false);
        expect(isFuelRefusal("")).toBe(false);
    });

    it("is tried once more by itself, after a short wait, from a head read again", async () => {
        const { node, log } = nodeOf({ seconds: S }, [{ ok: false, why: SHORT }, { ok: true }]);
        const waited: number[] = [];
        node.pause = async (ms) => {
            log.push("pause");
            waited.push(ms);
        };
        expect(await sendFresh(node, ACTION, claim())).toEqual({ ok: true });
        // (Two sendings, each from a head of its own: the log says both.)
        expect(log).toEqual(["head", "checkers", "sign", "send", "pause", "head", "checkers", "sign", "send"]);
        expect(waited.length).toBe(1);
        expect(waited[0]).toBeGreaterThanOrEqual(1000);
    });

    it("is not tried a third time: the second is told as the invitation's fuel not covering the account", async () => {
        const { node, log } = nodeOf({ seconds: S }, [{ ok: false, why: SHORT }, { ok: false, why: SHORT }, { ok: true }]);
        node.pause = async () => undefined;
        expect(await sendFresh(node, ACTION, claim())).toEqual({ ok: false, why: OUT_OF_FUEL });
        expect(log.filter((l) => l === "send").length).toBe(2);
    });

    it("has its own one more try: a refusal of the time before it does not use it up, and the last refusal is the one told", async () => {
        const first = nodeOf({ seconds: S }, [{ ok: false, why: TOO_EARLY }, { ok: false, why: SHORT }, { ok: true }]);
        first.node.pause = async () => undefined;
        expect(await sendFresh(first.node, ACTION, claim())).toEqual({ ok: true });
        const second = nodeOf({ seconds: S }, [{ ok: false, why: SHORT }, { ok: false, why: "account already exists" }]);
        second.node.pause = async () => undefined;
        expect(await sendFresh(second.node, ACTION, claim())).toEqual({ ok: false, why: "account already exists" });
        // Never more than four sendings, whatever is answered.
        const many = nodeOf({ seconds: S }, [{ ok: false, why: SHORT }, { ok: false, why: TOO_EARLY }, { ok: false, why: TOO_EARLY }, { ok: true }]);
        many.node.pause = async () => undefined;
        expect(await sendFresh(many.node, ACTION, claim())).toEqual({ ok: false, why: NOT_IN_TIME });
    });
});

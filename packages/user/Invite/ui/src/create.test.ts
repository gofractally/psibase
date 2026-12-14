import { afterEach, describe, expect, it, vi } from "vitest";

import type { HeadTapos } from "../../../CommonApi/common/packages/common-lib/src/tapos";
import { type Bytes, NOT_IN_TIME, type Node, OUT_OF_FUEL, type Sent, type Unsigned, isFuelRefusal, isTimeRefusal, refusalOf, sendFresh } from "./create";

const ACTION = { sender: "cred-sys", service: "invite", method: "newAccount", rawData: "00" };
const CLAIM = { service: "verify-r1", rawData: "aa" };
const TOO_EARLY = "transaction was submitted too early: it may expire at most 10 seconds after the block's time";
const EXPIRED = "transaction has expired";

const headAt = (time: string, blockNum = 135): HeadTapos => ({ refBlockIndex: blockNum & 0x7f, refBlockSuffix: 3141592653, blockNum, time });

/** A node whose chain's time is `clock.time`, and which answers each sending with the next of `answers`. */
const nodeOf = (clock: { time: string; blockNum?: number }, answers: Sent[]) => {
    const log: string[] = [];
    const signed: Unsigned[] = [];
    const node: Node = {
        head: async () => {
            log.push("head");
            return headAt(clock.time, clock.blockNum);
        },
        pack: async (transaction) => {
            log.push("pack");
            return new TextEncoder().encode(JSON.stringify(transaction)) as Bytes;
        },
        sign: async (packed) => {
            log.push("sign");
            signed.push(JSON.parse(new TextDecoder().decode(packed)));
            return `proof-${signed.length}`;
        },
        packSigned: async (whole) => {
            log.push("packSigned");
            return new TextEncoder().encode(JSON.stringify(whole)) as Bytes;
        },
        send: async () => {
            log.push("send");
            return answers.shift() ?? { ok: false, why: "no answer left" };
        },
    };
    return { node, log, signed };
};

afterEach(() => vi.restoreAllMocks());

describe("the creating transaction's header", () => {
    it("is hash mode, 8 seconds after the HEAD's time, with the head's reference block", async () => {
        const { node, signed } = nodeOf({ time: "2027-01-15T08:00:00.750000Z", blockNum: 135 }, [{ ok: true }]);
        expect(await sendFresh(node, ACTION, CLAIM)).toEqual({ ok: true });
        expect(signed).toEqual([
            {
                tapos: { refBlockIndex: 7, refBlockSuffix: 3141592653, flags: 0, expiration: "2027-01-15T08:00:08Z" },
                actions: [ACTION],
                claims: [CLAIM],
            },
        ]);
    });

    it("never reads this computer's clock", async () => {
        // The computer believes it is 2031; the chain is in 2027.
        const now = vi.spyOn(Date, "now").mockReturnValue(Date.parse("2031-06-01T00:00:00Z"));
        const { node, signed } = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: true }]);
        await sendFresh(node, ACTION, CLAIM);
        expect(signed[0].tapos.expiration).toBe("2027-01-15T08:00:08Z");
        expect(now).not.toHaveBeenCalled();
    });

    it("is built after the prompt: from the head when the keys arrive, not when the page was opened", async () => {
        const clock = { time: "2027-01-15T08:00:00.000000Z", blockNum: 100 };
        const { node, log, signed } = nodeOf(clock, [{ ok: true }]);
        // The person presses; the vault's window shows the passkey's prompt.
        let answerPrompt!: () => void;
        const prompt = new Promise<void>((resolve) => (answerPrompt = resolve));
        const created = prompt.then(() => sendFresh(node, ACTION, CLAIM));
        await Promise.resolve();
        // While the prompt is open nothing is read, made or signed.
        expect(log).toEqual([]);
        // The person takes 45 seconds over it; the chain goes on.
        clock.time = "2027-01-15T08:00:45.000000Z";
        clock.blockNum = 145;
        answerPrompt();
        expect(await created).toEqual({ ok: true });
        expect(log).toEqual(["head", "pack", "sign", "packSigned", "send"]);
        expect(signed[0].tapos).toEqual({ refBlockIndex: 145 & 0x7f, refBlockSuffix: 3141592653, flags: 0, expiration: "2027-01-15T08:00:53Z" });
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

    for (const refusal of [TOO_EARLY, EXPIRED]) {
        it(`reads the head again and signs again once: "${refusal.slice(0, 60)}"`, async () => {
            const clock = { time: "2027-01-15T08:00:00.000000Z", blockNum: 100 };
            const { node, log, signed } = nodeOf(clock, [{ ok: false, why: refusal }, { ok: true }]);
            const send = node.send;
            node.send = async (bytes) => {
                const said = await send(bytes);
                // (By the time the refusal is back the chain is elsewhere.)
                clock.time = "2027-01-15T08:00:20.000000Z";
                clock.blockNum = 120;
                return said;
            };
            expect(await sendFresh(node, ACTION, CLAIM)).toEqual({ ok: true });
            expect(log).toEqual(["head", "pack", "sign", "packSigned", "send", "head", "pack", "sign", "packSigned", "send"]);
            expect(signed.map((t) => t.tapos.expiration)).toEqual(["2027-01-15T08:00:08Z", "2027-01-15T08:00:28Z"]);
            expect(signed.map((t) => t.tapos.refBlockIndex)).toEqual([100, 120]);
            expect(signed[1].actions).toEqual([ACTION]);
        });
    }

    it("is not tried a third time: two refusals are told as not in time", async () => {
        const { node, log } = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: false, why: TOO_EARLY }, { ok: false, why: EXPIRED }, { ok: true }]);
        expect(await sendFresh(node, ACTION, CLAIM)).toEqual({ ok: false, why: NOT_IN_TIME });
        expect(log.filter((step) => step === "send")).toHaveLength(2);
        expect(log.filter((step) => step === "sign")).toHaveLength(2);
    });

    it("any other refusal is returned as it is, with no second signing", async () => {
        for (const why of ["account already exists", "This invite has expired", "unreachable", "closed", "refused"]) {
            const { node, log } = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: false, why }, { ok: true }]);
            expect(await sendFresh(node, ACTION, CLAIM)).toEqual({ ok: false, why });
            expect(log.filter((step) => step === "send")).toHaveLength(1);
        }
    });

    it("the second refusal, if of another kind, is the one told", async () => {
        const { node } = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: false, why: TOO_EARLY }, { ok: false, why: "account already exists" }]);
        expect(await sendFresh(node, ACTION, CLAIM)).toEqual({ ok: false, why: "account already exists" });
    });

    it("a head that cannot be read is an error, not a guess from the clock", async () => {
        const { node, log } = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: true }]);
        node.head = async () => {
            throw new Error("the network did not say where its chain is");
        };
        await expect(sendFresh(node, ACTION, CLAIM)).rejects.toThrow("did not say where its chain is");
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
        const { node, log, signed } = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: false, why: SHORT }, { ok: true }]);
        const waited: number[] = [];
        node.pause = async (ms) => {
            log.push("pause");
            waited.push(ms);
        };
        expect(await sendFresh(node, ACTION, CLAIM)).toEqual({ ok: true });
        expect(log).toEqual(["head", "pack", "sign", "packSigned", "send", "pause", "head", "pack", "sign", "packSigned", "send"]);
        expect(waited.length).toBe(1);
        expect(waited[0]).toBeGreaterThanOrEqual(1000);
        expect(signed.length).toBe(2);
    });

    it("is not tried a third time: the second is told as the invitation's fuel not covering the account", async () => {
        const { node, log } = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: false, why: SHORT }, { ok: false, why: SHORT }, { ok: true }]);
        node.pause = async () => undefined;
        expect(await sendFresh(node, ACTION, CLAIM)).toEqual({ ok: false, why: OUT_OF_FUEL });
        expect(log.filter((l) => l === "send").length).toBe(2);
    });

    it("has its own one more try: a refusal of the time before it does not use it up, and the last refusal is the one told", async () => {
        const first = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: false, why: TOO_EARLY }, { ok: false, why: SHORT }, { ok: true }]);
        first.node.pause = async () => undefined;
        expect(await sendFresh(first.node, ACTION, CLAIM)).toEqual({ ok: true });
        const second = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: false, why: SHORT }, { ok: false, why: "account already exists" }]);
        second.node.pause = async () => undefined;
        expect(await sendFresh(second.node, ACTION, CLAIM)).toEqual({ ok: false, why: "account already exists" });
        // Never more than four sendings, whatever is answered.
        const many = nodeOf({ time: "2027-01-15T08:00:00.000000Z" }, [{ ok: false, why: SHORT }, { ok: false, why: TOO_EARLY }, { ok: false, why: TOO_EARLY }, { ok: true }]);
        many.node.pause = async () => undefined;
        expect(await sendFresh(many.node, ACTION, CLAIM)).toEqual({ ok: false, why: NOT_IN_TIME });
    });
});

import { describe, expect, it } from "vitest";

import type { MerkleProof, ProofSource } from "./bitcoin/esplora";
import { batchKey, batchStateText, depositStep, lastShared, missingHeaders, payoutStateText, payoutStep, proofStateText } from "./proofs";
import type { Relay } from "./relay";

const id = (height: number, fork = "") => `${fork}${height}`.padStart(64, "0");
const header = (height: number, fork = "") => `${fork}${height}`.padStart(160, "a");
const TXID = "ee".repeat(32);

/** A Bitcoin server with the blocks 0..tip (those from `forkAt` on are another branch's), and one payment in the block `paidAt`. */
const server = (tip: number, paidAt?: number, forkAt = Infinity, known = paidAt !== undefined) => {
    const asked: string[] = [];
    const fork = (height: number) => (height >= forkAt ? "f" : "");
    const source: ProofSource = {
        tipHeight: async () => tip,
        blockHashAt: async (height) => (asked.push(`hash ${height}`), height <= tip ? id(height, fork(height)) : undefined),
        blockHeader: async (hash) => {
            const height = Number(hash.replace(/^0+f?/, ""));
            asked.push(`header ${height}`);
            return header(height, fork(height));
        },
        txHex: async () => "0200beef",
        hasTx: async () => known,
        merkleProof: async (): Promise<MerkleProof | undefined> => (paidAt === undefined ? undefined : { blockHeight: paidAt, merkle: ["ab".repeat(32)], pos: 1 }),
    };
    return { source, asked };
};

/** A relay on regtest that trusts block 11 and has the blocks up to `height`. */
const relay = (height: number, required = 2, network = "regtest") =>
    ({
        network,
        height,
        first: 11,
        required,
        paused: false,
        blocks: Array.from({ length: height - 10 }, (_, i) => ({ height: height - i, id: id(height - i), time: 0, confirmations: i + 1, provable: i + 1 >= required })),
    }) satisfies Pick<Relay, "network" | "height" | "first" | "required" | "paused" | "blocks">;

describe("a person's own proof of a payment", () => {
    // THE FAULT THIS CATCHES: headers asked of the server and brought again that the relay already has.
    it("is the proof alone where the relay has the blocks", async () => {
        const { source, asked } = server(20, 19);
        expect(await depositStep(source, relay(20), TXID)).toEqual({
            kind: "prove",
            proof: { headers: [], raw: "0200beef", block: id(19), siblings: ["ab".repeat(32)], position: 1 },
        });
        expect(asked.filter((a) => a.startsWith("header"))).toEqual([]);
    });

    // THE FAULT THIS CATCHES: a depositor left waiting for somebody else's relayer; headers brought out of order,
    // or past the block that makes the payment deep enough.
    it("brings the headers the relay lacks, oldest first, up to the block that makes it deep enough", async () => {
        // Paid in block 19 while the relay is at 17; two confirmations: the relay needs 18, 19 and 20.
        const { source } = server(25, 19);
        const step = await depositStep(source, relay(17), TXID);
        expect(step.kind === "prove" && step.proof.headers).toEqual([header(18), header(19), header(20)]);
        expect(step.kind === "prove" && step.proof.block).toBe(id(19));
    });

    // THE FAULT THIS CATCHES: a proof sent before Bitcoin itself made the payment deep enough (the chain refuses
    // it, and the person is told it failed).
    it("waits while Bitcoin has not confirmed it, or not deeply enough", async () => {
        expect(await depositStep(server(20).source, relay(20), TXID)).toEqual({ kind: "wait", why: "Bitcoin has not confirmed it yet." });
        // In the newest block: one confirmation of the two needed.
        expect(await depositStep(server(21, 21).source, relay(20), TXID)).toEqual({ kind: "wait", why: "Bitcoin is at block 21. Block 22 is needed." });
        expect(await depositStep(server(20, 5).source, relay(20), TXID)).toMatchObject({ kind: "wait" });
        expect(await depositStep(server(20, 19).source, { ...relay(20), paused: true }, TXID)).toEqual({ kind: "wait", why: "The relay is stopped." });
    });

    // THE FAULT THIS CATCHES: more headers put in one transaction than the relay takes (the whole proof refused).
    it("brings one transaction's worth of headers first where the relay is far behind", async () => {
        const { source } = server(100, 80);
        const step = await depositStep(source, relay(20), TXID);
        expect(step.kind).toBe("headers");
        expect(step.kind === "headers" && [step.headers.length, step.headers[0], step.headers[31]]).toEqual([32, header(21), header(52)]);
    });

    // THE FAULT THIS CATCHES: headers brought that do not link to the relay's chain (every one refused), where the
    // relay follows a branch Bitcoin left.
    it("brings the server's branch from where the two last agree, past the relay's newest block", async () => {
        // The relay has 18..20 of a branch the server does not: they agree up to 17.
        const { source } = server(22, 19, 18);
        expect(await lastShared(source, relay(20))).toBe(17);
        const missing = await missingHeaders(source, relay(20), 19);
        expect(missing).toEqual({ headers: [18, 19, 20, 21].map((h) => header(h, "f")), more: false });
        // Nothing in common among the blocks the relay shows: nothing is brought.
        expect(await missingHeaders(server(22, 19, 0).source, relay(20), 19)).toEqual({ wait: "Your Bitcoin server and the relay do not have a block in common." });
    });

    it("does not bring headers on Signet, where each needs its block signature", async () => {
        const step = await depositStep(server(25, 19).source, relay(17, 2, "signet"), TXID);
        expect(step.kind === "wait" && step.why).toContain("On Signet");
        // (Where the relay has the blocks, the proof is the same on every network.)
        expect((await depositStep(server(25, 19).source, relay(20, 2, "signet"), TXID)).kind).toBe("prove");
    });

    it("says how far a proof is", () => {
        expect(proofStateText(undefined, true)).toBe("its proof is next");
        expect(proofStateText(undefined, false)).toBe("waiting for its proof here");
        expect(proofStateText({ kind: "working", what: "proving it here…" }, true)).toBe("proving it here…");
        expect(proofStateText({ kind: "failed", why: "Merkle proof does not match header" }, true)).toBe("its proof failed: Merkle proof does not match header");
    });
});

describe("a person's own payment out, once two have signed it", () => {
    const RAW = "02000000feed";

    // THE FAULT THIS CATCHES: a signed payment that sits on this network until somebody else sends it to Bitcoin.
    it("is sent to Bitcoin where Bitcoin does not have it", async () => {
        expect(await payoutStep(server(20).source, relay(20), TXID, RAW)).toEqual({ kind: "send", raw: RAW });
        // The whole transaction is not at hand yet: nothing is sent, and nothing fails.
        expect(await payoutStep(server(20).source, relay(20), TXID, undefined)).toEqual({ kind: "wait", why: "The signed transaction is being read." });
    });

    // THE FAULT THIS CATCHES: a transaction sent again at every look while it waits for a block.
    it("waits while Bitcoin has it and has not confirmed it", async () => {
        expect(await payoutStep(server(20, undefined, Infinity, true).source, relay(20), TXID, RAW)).toEqual({ kind: "wait", why: "Bitcoin has not confirmed it yet." });
    });

    // THE FAULT THIS CATCHES: a paid withdrawal that stays "on its way" here until somebody else proves it; the
    // proof made of the server's copy of the transaction where the bridge's own is at hand.
    it("is proven with the headers the relay lacks once Bitcoin has confirmed it", async () => {
        const step = await payoutStep(server(25, 19).source, relay(17), TXID, RAW);
        expect(step).toEqual({
            kind: "prove",
            proof: { headers: [header(18), header(19), header(20)], raw: RAW, block: id(19), siblings: ["ab".repeat(32)], position: 1 },
        });
        // (The transaction as the server has it, where the bridge's was not read.)
        const fromServer = await payoutStep(server(25, 19).source, relay(20), TXID, undefined);
        expect(fromServer.kind === "prove" && fromServer.proof.raw).toBe("0200beef");
        expect(await payoutStep(server(21, 21).source, relay(20), TXID, RAW)).toEqual({ kind: "wait", why: "Bitcoin is at block 21. Block 22 is needed." });
    });

    it("says how far it is", () => {
        expect(payoutStateText(undefined, true)).toBe("sending it to Bitcoin is next");
        expect(payoutStateText(undefined, false)).toBe("ready to send to Bitcoin");
        expect(payoutStateText({ kind: "waiting", why: "Sent to Bitcoin, waiting for a block." }, true)).toBe("Sent to Bitcoin, waiting for a block");
        expect(payoutStateText({ kind: "failed", why: "bad-txns-inputs-missingorspent" }, true)).toBe("it failed: bad-txns-inputs-missingorspent");
    });
});

describe("a withdrawal that waits for its batch", () => {
    const at = (seconds: number) => `t${seconds}`;

    // THE FAULTS THIS CATCHES: "having it made is next" said before the time the bridge named (the bridge would
    // refuse); nothing said of when; a refusal shown as if it were still on its way.
    it("says from when the batch can be made, and then how far having it made is", () => {
        expect(batchStateText(undefined, true, 900, false, at)).toBe("from t900");
        expect(batchStateText(undefined, true, 900, true, at)).toBe("having it made is next");
        expect(batchStateText(undefined, false, 900, true, at)).toBe("it can be made now");
        expect(batchStateText({ kind: "working", what: "having the batch made…" }, true, 900, true, at)).toBe("having the batch made…");
        expect(batchStateText({ kind: "failed", why: "Withdrawal batch is not due" }, true, 900, true, at)).toBe(
            "it could not be made: Withdrawal batch is not due",
        );
        expect(batchKey(7n)).toBe("batch:7");
    });
});

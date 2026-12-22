import { afterEach, describe, expect, it, vi } from "vitest";

import type { MerkleProof, ProofSource } from "./bitcoin/esplora";
import { loadOwnProofs, saveOwnProofs } from "./prefs";
import {
    type ProofState,
    type Sends,
    batchKey,
    backgroundText,
    batchStateText,
    depositStep,
    lastShared,
    missingHeaders,
    payoutButtonText,
    payoutPressSends,
    payoutStateText,
    payoutStep,
    proofButtonText,
    proofStateText,
    tryDeposit,
    tryPayout,
} from "./proofs";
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
        expect(proofStateText(undefined, false)).toBe("waiting for you to prove it (uses your fuel)");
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
        expect(payoutStateText(undefined, false)).toBe("waiting for you to send it to Bitcoin");
        expect(payoutStateText({ kind: "waiting", why: "Sent to Bitcoin, waiting for a block." }, true)).toBe("Sent to Bitcoin, waiting for a block");
        expect(payoutStateText({ kind: "failed", why: "bad-txns-inputs-missingorspent" }, true)).toBe("it failed: bad-txns-inputs-missingorspent");
    });
});

describe("a withdrawal that waits for its batch", () => {
    const at = (seconds: number) => `t${seconds}`;

    // THE FAULTS THIS CATCHES: nothing said of when; "started for you" promised where the person did not allow it
    // (their withdrawal then waits with nobody starting it); a batch that waits for the person's press not saying
    // so, or not saying that it is on their fuel; the app's own refused start kept from them; a refusal of their
    // press shown as if it were still on its way.
    it("says from when the batch can be started and by whom, and then how far starting it is", () => {
        expect(batchStateText(undefined, false, "", 900, false, at)).toBe("from t900");
        expect(batchStateText(undefined, true, "", 900, false, at)).toBe("from t900, started for you then");
        // (The plugin offers the press: it waits for the person, whoever would have started it, and says what it costs.)
        expect(batchStateText(undefined, false, "", 900, true, at)).toBe("waiting for you to start it (uses your fuel)");
        expect(batchStateText(undefined, true, "", 900, true, at)).toBe("waiting for you to start it (uses your fuel)");
        expect(batchStateText(undefined, true, "it needs fuel", 900, true, at)).toBe("it was not started for you: it needs fuel");
        expect(batchStateText({ kind: "working", what: "starting the batch…" }, true, "it needs fuel", 900, true, at)).toBe("starting the batch…");
        expect(batchStateText({ kind: "failed", why: "Withdrawal batch is not due" }, false, "", 900, true, at)).toBe(
            "it could not be started: Withdrawal batch is not due",
        );
        expect(batchKey(7n)).toBe("batch:7");
    });

    // THE FAULTS THIS CATCHES: "On" said where the person said no (they wait for a start that never comes); a person
    // who said no left with a button that asks nothing and no word on where the setting is; a question that could
    // not be put shown as their "no".
    it("says whether the app starts payments out itself, and what became of asking", () => {
        expect(backgroundText(false, undefined)).toBe("Off: each waits for your press.");
        expect(backgroundText(true, undefined)).toMatch(/^On: started when each is due, while this app is open \(uses your fuel\)/);
        expect(backgroundText(true, { on: true })).toMatch(/^On: /);
        expect(backgroundText(false, { on: false })).toMatch(/^Off: .*switch on Background transactions for this app in Home's settings\.$/);
        expect(backgroundText(false, { failed: "the app is not open in Home" })).toBe("Off: you could not be asked: the app is not open in Home");
    });
});

describe("what the page sends with nobody pressing", () => {
    const RAW = "02000000feed";
    /** This browser's storage, as a person's who was never here: nothing kept. */
    const fresh = () => {
        const kept = new Map<string, string>();
        vi.stubGlobal("localStorage", { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) });
    };
    afterEach(() => vi.unstubAllGlobals());
    /** What a try sent, and what it said last. */
    const watch = () => {
        const sent: string[] = [];
        const said: ProofState[] = [];
        const sends: Sends = {
            headers: async (headers) => void sent.push(`headers ${headers.length}`),
            prove: async (proof) => void sent.push(`prove with ${proof.headers.length} headers`),
            broadcast: async (raw) => void sent.push(`broadcast ${raw}`),
        };
        return { sent, said, sends, say: (state: ProofState) => void said.push(state), last: () => said[said.length - 1] };
    };

    // THE FAULTS THIS CATCHES: the page's part on for a person who never chose (a transaction signed as them, on
    // their fuel, that nobody pressed for: `loadOwnProofs` answering true with nothing kept turns every line of
    // this red); a look that sends; a proof that waits and does not say that it waits for the person, or what it
    // costs them.
    it("nothing, for a person who never chose: what can be done waits for their press, and says so", async () => {
        fresh();
        const own = loadOwnProofs();
        expect(own).toBe(false);

        // A deposit that is deep enough, with headers the relay lacks.
        const deposit = watch();
        await tryDeposit(server(25, 19).source, relay(17), TXID, own, deposit.sends, deposit.say);
        expect(deposit.sent).toEqual([]);
        expect(deposit.last()).toEqual({ kind: "ready", what: "prove" });
        expect(proofStateText(deposit.last(), own)).toBe("waiting for you to prove it (uses your fuel)");
        expect(proofButtonText(deposit.last())).toBe("Prove it now");

        // A signed payment out that Bitcoin does not have: not sent to Bitcoin either.
        const unsent = watch();
        await tryPayout(server(20).source, relay(20), TXID, RAW, own, unsent.sends, unsent.say);
        expect(unsent.sent).toEqual([]);
        expect(payoutStateText(unsent.last(), own)).toBe("waiting for you to send it to Bitcoin");
        expect(payoutButtonText(unsent.last())).toBe("Send it now");

        // The same payment once Bitcoin has confirmed it.
        const confirmed = watch();
        await tryPayout(server(25, 19).source, relay(17), TXID, RAW, own, confirmed.sends, confirmed.say);
        expect(confirmed.sent).toEqual([]);
        expect(payoutStateText(confirmed.last(), own)).toBe("confirmed on Bitcoin, waiting for you to prove it (uses your fuel)");
        expect(payoutButtonText(confirmed.last())).toBe("Prove it now");

        // The relay far behind: headers first, and those wait too.
        const behind = watch();
        await tryDeposit(server(80, 60).source, relay(20), TXID, own, behind.sends, behind.say);
        expect(behind.sent).toEqual([]);
        expect(proofStateText(behind.last(), own)).toBe("waiting for you to bring Bitcoin headers (uses your fuel)");
        expect(proofButtonText(behind.last())).toBe("Bring headers");
    });

    // THE FAULTS THIS CATCHES: a press that looks again and sends nothing (the proof never leaves); more than one
    // transaction for one press; the payment handed to Bitcoin again when it is the proof that is next.
    it("the press sends what is next, and only that: one transaction, or the payment to Bitcoin", async () => {
        const deposit = watch();
        await tryDeposit(server(25, 19).source, relay(17), TXID, true, deposit.sends, deposit.say);
        expect(deposit.sent).toEqual(["prove with 3 headers"]);
        expect(deposit.last()).toEqual({ kind: "working", what: "proven, being credited…" });

        const unsent = watch();
        await tryPayout(server(20).source, relay(20), TXID, RAW, true, unsent.sends, unsent.say);
        expect(unsent.sent).toEqual([`broadcast ${RAW}`]);
        expect(unsent.last()).toEqual({ kind: "waiting", why: "Sent to Bitcoin, waiting for a block." });

        const confirmed = watch();
        await tryPayout(server(25, 19).source, relay(17), TXID, RAW, true, confirmed.sends, confirmed.say);
        expect(confirmed.sent).toEqual(["prove with 3 headers"]);

        const behind = watch();
        await tryDeposit(server(80, 60).source, relay(20), TXID, true, behind.sends, behind.say);
        expect(behind.sent).toEqual(["headers 32"]);
    });

    // THE FAULTS THIS CATCHES: a press on "Look again" that sends a transaction the button did not name, for a
    // person who did not switch the page's part on; a wait (Bitcoin has not confirmed it) said as something to press for.
    it("\"Look again\" only looks unless the person switched the page's part on; what it finds waits under a button that names it", async () => {
        const waiting: ProofState = { kind: "waiting", why: "Sent to Bitcoin, waiting for a block." };
        expect(payoutButtonText(waiting)).toBe("Look again");
        expect(payoutPressSends(waiting, false)).toBe(false);
        expect(payoutPressSends(waiting, true)).toBe(true);
        // Every other button of a payment out names a send, and its press sends.
        for (const state of [undefined, { kind: "ready", what: "send" }, { kind: "ready", what: "prove" }, { kind: "failed", why: "refused" }] as const)
            expect(payoutPressSends(state, false)).toBe(true);
        expect(payoutButtonText({ kind: "failed", why: "refused" })).toBe("Try again");

        const still = watch();
        await tryPayout(server(20, undefined, Infinity, true).source, relay(20), TXID, RAW, false, still.sends, still.say);
        expect(still.sent).toEqual([]);
        expect(still.last()).toEqual({ kind: "waiting", why: "Bitcoin has not confirmed it yet." });
    });

    // THE FAULTS THIS CATCHES: the person's choice not kept (they are asked nothing again and the page forgets);
    // "off" read as on; the switched-on page not sending (the behaviour they chose).
    it("a person who switched it on is kept as on, and then each is sent as soon as it can be made", async () => {
        fresh();
        saveOwnProofs(true);
        expect(loadOwnProofs()).toBe(true);
        const deposit = watch();
        await tryDeposit(server(25, 19).source, relay(17), TXID, loadOwnProofs(), deposit.sends, deposit.say);
        expect(deposit.sent).toEqual(["prove with 3 headers"]);
        saveOwnProofs(false);
        expect(loadOwnProofs()).toBe(false);
    });
});

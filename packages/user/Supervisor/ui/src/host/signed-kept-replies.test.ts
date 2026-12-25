// @vitest-environment node
// THE CLIENT HELD TO WHAT A NODE REALLY ANSWERED. The node side's proof service ran on a Rust node and on a C++ node,
// and what was sent and what came back was kept as files, for each kind of node (`rust-`, `cpp-`):
//   push-<level>-json.sent.bin, .reply.json      a transfer pushed and answered at level "block", and one at "final";
//   tx_proof-<level>-<which>.sent.bin            a question put to `/tx_proof` about that transfer, packed, and its
//     with .answer.json or .answer.bin           answer: as the node writes it in JSON, or packed;
//   tx_proof-nobody, tx_proof-bad-body           a question with no session (status 401) and one with a byte after
//     .answer.txt                                the body (status 400): the words of the refusal.
//
// THIS FILE RUNS ONLY WHERE THE ENVIRONMENT NAMES THAT FOLDER: PROOF_KEPT_REPLIES=<folder>. The files are one run's
// and are not in the repository. Without the variable this file has ONE test, skipped, whose title says so: a skip
// here is never a pass.
//
// Nothing of a kept file is written in this file: no id, no block, no byte. Every test's title names the file it
// holds the client to.
//
// WHAT GOES THROUGH THE CLIENT, as a push and a pass go:
//   the push     the bytes that left and the node's JSON reply, through the seam (signed-log.ts `noteSending`,
//                `noteAnswered`) and the fold (signed-rows.ts `foldNoted`) into a store in memory;
//   the asking   what is sent for the row (signed-proofs.ts `requestFor`, `packRequest`), and the node's answer
//                through the transport (signed-transport.ts `askForProof`), the pass (`askProofs`) and what an
//                answer makes of a row (`afterAnswer`, `answeredRow`).
//
// WHAT THE KEPT FILES DO NOT HOLD, and so what is not held here:
//   - THE REQUEST THE BROWSER SENDS FOR A ROW THAT HAS A PROOF names the proof's block by its number as well as by
//     its id (`id`, `block`, `have`). The kept run sent `id` and `have`. So that request is held member by member and
//     NOT byte for byte, and no kept answer is the node's answer to the browser's own form of it;
//   - only the answer to the question by the id alone is kept PACKED, which is the one form the client reads. The
//     answers "unchanged" and "unknown", and "proof" to the other questions, are kept as the node's JSON: they are
//     packed here by the client's own `packAnswer`, which holds the client to what the node SAID, not to its bytes;
//   - the push's packed reply (`push-<level>-packed`): the client reads the JSON reply and no other.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { bytesToHex as hex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it } from "vitest";

import { dropHeld, heldNotes, noteAnswered, noteSending, setFold } from "./signed-log";
import { type ProofAnswer, afterAnswer, answeredRow, askProofs, packAnswer, packRequest, readAnswer, readRequest, requestFor } from "./signed-proofs";
import { type SignedRow, foldNoted, memorySigned, packedProof, provenOf, readSent, stateOf } from "./signed-rows";
import { askForProof } from "./signed-transport";

const FOLDER = process.env.PROOF_KEPT_REPLIES;

type Block = { number: number; id: string };
type PushReply = { level: string; id: string; block: Block; proof: unknown };
type Answered = { outcome: string; block: Block | null; final: boolean | null; proof: unknown };

const bytes = (name: string) => new Uint8Array(readFileSync(resolve(FOLDER ?? "", name)));
const words = (name: string) => readFileSync(resolve(FOLDER ?? "", name), "utf8");
/** A block as the client keeps one: its id in small letters (a node writes a hash in either case). */
const low = (block: Block): Block => ({ number: block.number, id: block.id.toLowerCase() });
/** An answer the node wrote as JSON, as the client's functions take one: the proof as its own record, packed. */
const said = (name: string): ProofAnswer => {
    const json = JSON.parse(words(name)) as Answered;
    return { outcome: json.outcome, ...(json.block ? { block: low(json.block) } : {}), ...(json.final !== null ? { final: json.final } : {}), ...(json.proof ? { proof: packedProof(json.proof) } : {}) };
};
/** An answer with its proof as hex: what two answers are compared by. */
const shown = (answer: ProofAnswer | undefined) => answer && { ...answer, ...(answer.proof ? { proof: hex(answer.proof) } : {}) };

/**
 * THE ID OF WHAT WAS SENT, by a reader of this file's own (not signed-rows.ts, which is what is under test): the
 * packed transaction lies between the first two offsets of the signed record, and its SHA-256 is the id.
 */
const idOf = (body: Uint8Array): string => {
    const view = new DataView(body.buffer, body.byteOffset, body.byteLength);
    return createHash("sha256")
        .update(body.subarray(4 + view.getUint32(4, true), 4 + view.getUint32(8, true)))
        .digest("hex");
};

/** The walk's own reader of a proof (e2e/proof-reader.mjs): nothing of the supervisor's. */
type Read = { refused?: string; why?: string; blockId?: string; blockNum?: number };
const walksReader = async () => (await import(/* @vite-ignore */ new URL("../../e2e/proof-reader.mjs", import.meta.url).href)) as { blockOf(proof: unknown, transactionId: string): Read };

const CHAIN = "c0ffee";
const PUSHED_TO = "https://transact.network.example/push_transaction";
const ASKED_OF = "https://transact.network.example/tx_proof";
const [SENT_AT, ANSWERED_AT, CHECKED_AT, ASKED_AT] = [1_000, 1_500, 2_000, 9_000];

/**
 * A PUSH AS IT GOES: noted where it leaves, the node's answer noted (none: it never came), and folded into the rows of
 * a store in memory. Gives the store and the one row.
 */
const pushed = async (body: Uint8Array, reply?: string) => {
    const sent = noteSending(body, { path: "plugin", app: "tokens" }, PUSHED_TO, SENT_AT);
    if (reply !== undefined) noteAnswered(sent, 200, reply, ANSWERED_AT);
    const store = memorySigned();
    await foldNoted({ chain: async () => CHAIN, store, now: () => CHECKED_AT });
    const rows = await store.list(CHAIN, readSent(body).actions[0]?.sender ?? "");
    if (rows.length !== 1) throw new Error(`the fold wrote ${rows.length} rows for one push`);
    return { store, row: rows[0]! };
};
/** The node, as the transport meets it: one answer of this status with this body. */
const node = (status: number, body: Uint8Array) => (async () => new Response(body as BodyInit, { status })) as typeof fetch;

if (!FOLDER) {
    it.skip("SKIPPED FOR WANT OF THE FOLDER: PROOF_KEPT_REPLIES names no folder of a node's kept replies, so the client was held to none here", () => undefined);
} else {
    /** This origin's localStorage for a test (the test environment has none): a map. */
    const storage = () => {
        const map = new Map<string, string>();
        return {
            get length() {
                return map.size;
            },
            key: (i: number) => [...map.keys()][i] ?? null,
            getItem: (key: string) => map.get(key) ?? null,
            setItem: (key: string, value: string) => void map.set(key, value),
            removeItem: (key: string) => void map.delete(key),
            clear: () => map.clear(),
        };
    };
    const before = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
    beforeEach(() => {
        Object.defineProperty(globalThis, "localStorage", { value: storage(), configurable: true, writable: true });
        for (const [name] of heldNotes()) dropHeld(name);
        // (The fold is run by each test itself.)
        setFold(undefined);
    });
    afterEach(() => {
        if (before) Object.defineProperty(globalThis, "localStorage", before);
        else delete (globalThis as { localStorage?: unknown }).localStorage;
    });

    for (const kind of ["rust", "cpp"]) {
        for (const level of ["block", "final"]) {
            describe(`a ${kind} node, the transfer it answered at level "${level}"`, () => {
                const push = `${kind}-push-${level}-json`;
                const ask = `${kind}-tx_proof-${level}`;
                const body = bytes(`${push}.sent.bin`);
                const replied = words(`${push}.reply.json`);
                const reply = JSON.parse(replied) as PushReply;
                const block = low(reply.block);
                /** The row of the push as the node answered it; with the node's word alone (as if it gave no proof); with no answer. */
                const proven = () => pushed(body, replied);
                const worded = () => pushed(body, JSON.stringify({ ...reply, proof: null }));
                const never = () => pushed(body);

                // THE PUSH.
                it(`${push}.sent.bin: the row's id is the id of the bytes that left`, async () => {
                    expect((await proven()).row.id).toBe(idOf(body));
                });
                it(`${push}.reply.json: the node answered with that same id`, async () => {
                    const { row } = await proven();
                    expect(row.answer?.id).toBe(row.id);
                });
                it(`${push}.reply.json: the row says proven in the block the reply names (a push's answer says nothing of that block being final to the proof)`, async () => {
                    expect(provenOf((await proven()).row)).toEqual({ is: "proven", block, at: CHECKED_AT });
                });
                it(`${push}.reply.json: beside it the node's word is "${level === "final" ? "final" : "in-block"}"`, async () => {
                    expect(stateOf((await proven()).row)).toBe(level === "final" ? "final" : "in-block");
                });
                it(`${push}.reply.json: the walk's own reader (e2e/proof-reader.mjs) comes to the same block from the same reply`, async () => {
                    const read = (await walksReader()).blockOf(reply.proof, idOf(body));
                    expect({ refused: read.refused, why: read.why, block: { number: read.blockNum, id: read.blockId } }).toEqual({ refused: undefined, why: undefined, block });
                });

                // WHAT IS ASKED, for each state of the row.
                it.each(["id", "id-packed", "id-not-sender"])(`${ask}-%s.sent.bin: a row no answer came for asks by the id alone, and that is these bytes`, async (which) => {
                    expect(hex(packRequest(requestFor((await never()).row)!))).toBe(hex(bytes(`${ask}-${which}.sent.bin`)));
                });
                it(`${ask}-block.sent.bin: a row with only the node's word for a block asks with that block's number, and that is these bytes`, async () => {
                    expect(hex(packRequest(requestFor((await worded()).row)!))).toBe(hex(bytes(`${ask}-block.sent.bin`)));
                });
                it(`${ask}-id-have.sent.bin: read, it asks by the row's id with the block of the row's proof as \`have\``, async () => {
                    const { row } = await proven();
                    expect(readRequest(bytes(`${ask}-id-have.sent.bin`))).toEqual({ id: row.id, have: row.proof?.block.id });
                });
                it(`${ask}-id-have.sent.bin: packed by the client, those two members are these bytes`, () => {
                    const kept = bytes(`${ask}-id-have.sent.bin`);
                    expect(hex(packRequest(readRequest(kept)!))).toBe(hex(kept));
                });
                it(`${ask}-id-have.sent.bin: THE BROWSER'S REQUEST FOR A PROVEN ROW IS NOT THESE BYTES: it names the number of the proof's block too (no kept answer is the node's to that form)`, async () => {
                    const { row } = await proven();
                    expect(requestFor(row)).toEqual({ ...readRequest(bytes(`${ask}-id-have.sent.bin`)), block: block.number });
                });

                // THE PACKED ANSWER, which is the form the client reads.
                it(`${ask}-id-packed.answer.bin: read, it says what the node's own JSON of that answer says (${ask}-id.answer.json)`, () => {
                    expect(shown(readAnswer(bytes(`${ask}-id-packed.answer.bin`)))).toEqual(shown(said(`${ask}-id.answer.json`)));
                });
                it(`${ask}-id-packed.answer.bin: packed again by the client, it is these bytes`, () => {
                    const kept = bytes(`${ask}-id-packed.answer.bin`);
                    expect(hex(packAnswer(readAnswer(kept)!))).toBe(hex(kept));
                });
                it.each(["id", "id-have-other", "block"])(`${ask}-%s.answer.json ("proof"): what the node wrote as JSON, packed by the client, is the bytes the node packs (${ask}-id-packed.answer.bin)`, (which) => {
                    expect(hex(packAnswer(said(`${ask}-${which}.answer.json`)))).toBe(hex(bytes(`${ask}-id-packed.answer.bin`)));
                });
                it(`${ask}-id-packed: a pass asks by the id alone (the kept request) and, answered with the kept bytes through the transport, writes the row as proven in that block, final by the node's word`, async () => {
                    const { store, row } = await never();
                    const asked: string[] = [];
                    const pass = await askProofs({
                        chain: async () => CHAIN,
                        store,
                        account: () => row.account,
                        now: () => ASKED_AT,
                        ask: (packed) => {
                            asked.push(hex(packed));
                            return askForProof(ASKED_OF, "a-session", packed, node(200, bytes(`${ask}-id-packed.answer.bin`)));
                        },
                    });
                    expect({ pass, asked, proven: provenOf((await store.list(CHAIN, row.account))[0]!) }).toEqual({
                        pass: { asked: 1, written: 1 },
                        asked: [hex(bytes(`${ask}-id-packed.sent.bin`))],
                        proven: { is: "proven", block, at: ASKED_AT, final: true },
                    });
                });
                it(`${ask}-id-packed.answer.bin: for the row the push's answer already proved, it adds only the node's word that the block is final`, async () => {
                    const { row } = await proven();
                    expect(afterAnswer(row, bytes(`${ask}-id-packed.answer.bin`), ASKED_AT)).toEqual({ ...row, proof: { ...row.proof, final: true } });
                });

                // THE ANSWERS KEPT AS THE NODE'S JSON ALONE, packed here by the client.
                it(`${ask}-id-have.answer.json ("unchanged"): it names the block of the row's proof and says that block is final`, async () => {
                    const { row } = await proven();
                    expect(shown(readAnswer(packAnswer(said(`${ask}-id-have.answer.json`))))).toEqual({ outcome: "unchanged", block: row.proof?.block, final: true });
                });
                it(`${ask}-id-have.answer.json ("unchanged"): it adds only \`final\` to the proven row`, async () => {
                    const { row } = await proven();
                    expect(afterAnswer(row, packAnswer(said(`${ask}-id-have.answer.json`)), ASKED_AT)).toEqual({ ...row, proof: { ...row.proof, final: true } });
                });
                it(`${ask}-id-have-other: a row whose proof is of ANOTHER block (the one the kept request names as \`have\`) is given the proof of the block the transaction is in: proven there, final as said, the other block withdrawn`, async () => {
                    const { row } = await proven();
                    const kept = readRequest(bytes(`${ask}-id-have-other.sent.bin`));
                    const forked: SignedRow = { ...row, proof: { ...row.proof!, block: { number: block.number, id: kept?.have ?? "" } } };
                    const after = afterAnswer(forked, packAnswer(said(`${ask}-id-have-other.answer.json`)), ASKED_AT);
                    expect({ asks: requestFor(forked), proven: after && provenOf(after), withdrawn: after?.withdrawn }).toEqual({
                        asks: { ...kept, block: block.number },
                        proven: { is: "proven", block, at: ASKED_AT, final: true },
                        withdrawn: [{ number: block.number, id: kept?.have, at: CHECKED_AT }],
                    });
                });
                it(`${ask}-id-not-sender.answer.json ("unknown", what one who did not send it is told): nothing of the row changes; it is written as asked once with nothing new`, async () => {
                    const { row } = await proven();
                    expect(answeredRow(row, packAnswer(said(`${ask}-id-not-sender.answer.json`)), ASKED_AT)).toEqual({ ...row, asked: { at: ASKED_AT, times: 1 } });
                });
            });
        }

        // (The statuses are the kept run's own record of them: 401 with no session, 400 for a byte after the body.)
        describe(`a ${kind} node, what is not an answer`, () => {
            const body = bytes(`${kind}-push-block-json.sent.bin`);
            it.each([
                ["nobody", 401, "session"],
                ["bad-body", 400, "request"],
            ] as const)(`${kind}-tx_proof-%s.answer.txt (the body of a status %i): the pass stops ("%s") and writes nothing`, async (which, status, stopped) => {
                const { store, row } = await pushed(body);
                const pass = await askProofs({
                    chain: async () => CHAIN,
                    store,
                    account: () => row.account,
                    now: () => ASKED_AT,
                    ask: (packed) => askForProof(ASKED_OF, "a-session", packed, node(status, bytes(`${kind}-tx_proof-${which}.answer.txt`))),
                });
                expect({ pass, rows: await store.list(CHAIN, row.account) }).toEqual({ pass: { asked: 1, written: 0, stopped }, rows: [row] });
            });
            it.each(["nobody", "bad-body"])(`${kind}-tx_proof-%s.answer.txt: had it come with a status 200, it is no answer and changes nothing of a row`, async (which) => {
                const { row } = await pushed(body);
                expect(afterAnswer(row, bytes(`${kind}-tx_proof-${which}.answer.txt`), ASKED_AT)).toBeUndefined();
            });
        });
    }
}

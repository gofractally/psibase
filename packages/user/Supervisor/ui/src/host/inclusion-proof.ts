// THE CHECK OF A PROOF THAT A BLOCK HOLDS A TRANSACTION (gofractally/psibase#3278).
//
// A node that says "your transaction is in this block" hands the sender a
// proof of it: one record (`InclusionProofRecord`). This file is the reader's
// check of that record and nothing else: pure functions, no storage, no
// network, and NOTHING HERE THROWS, whatever the bytes are. A proof that
// does not prove is a returned value that names the step that refused it and
// says why in one sentence.
//
// WHAT A PROOF THAT CHECKS PROVES: that the block with THIS ID holds the
// transaction, at this place, and what the transaction was billed (its
// subjective data, as the block holds it).
// WHAT IT DOES NOT: that the block is the chain's. That stays the node's
// word, or that of whatever shows the block's id to be final. A proof of a
// block that was later forked out still checks; whoever keeps a proof keeps
// the block's id with it.
//
// WHOM IT IS FOR: the sender of the transaction, as their own assurance that
// the block of that id holds it; it is not made to be shown to anyone else.
// A block's own producer could, with about 2^64 hashes inside its own turn of
// blocks, build a second set of transactions under the same id (a node of the
// tree is `TREE_NODE_BYTES` bytes), and the only one such a proof could fool is
// the sender: so nothing that pays or convinces a third party may rely on it,
// and proofs for another party belong to the merkle service's events.
//
// THE RULE (the node side states it in
// packages/system/Transact/include/services/system/InclusionProof.hpp and
// libraries/psibase/common/include/psibase/TransactionTree.hpp; the worked
// examples every reader is held to are
// doc/consensus/vectors/inclusion-proof.json):
//   header    the bytes are taken as a block's header only if they are
//             EXACTLY the packing of the header read from them, that header
//             has no `authCode` (the code of auth services is never in the
//             bytes a block's id is the hash of), and it has
//             `deploymentRoot` (every block's header has it, from the first
//             block of every chain: one without it is of no block a node
//             takes);
//   leaf      SHA-256(00, transaction id, SHA-256(list(subjective))), where
//             list is the number of items in four bytes, low byte first,
//             then each item as its length, the same way, and its bytes;
//   node      the first `TREE_NODE_BYTES` (16) bytes of SHA-256(01,
//             header.previous, le32(level), le32(index), left, right).
//             `place` and `leaves` say how many nodes lie over the leaf,
//             which side the reader's value is on at each, and how long the
//             other side is: `TREE_LEAF_BYTES` (32) where it is a lone leaf,
//             `TREE_NODE_BYTES` where it is a node. The tree has RFC 6962's
//             shape: over the leaves [a, b), with k the largest power of two
//             smaller than b - a, the node of the tree over [a, a+k) and the
//             tree over [a+k, b), with level = log2(k) + 1 and
//             index = a / 2^level;
//   trxHash   SHA-256(root, proofHash) is the header's `trxHash` (the root is
//             the last node, or the leaf itself in a tree of one leaf);
//   block id  SHA-256(header) with the block's number, high byte first, in
//             place of its first four bytes.
//
// Every member is read with psio's records. Nothing is read by where it lies
// in the bytes: optional members of a header move what comes after them.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex } from "@noble/hashes/utils";

import * as psio from "../../../../../../external/psio/js/src/index";

const { record, list, optional, variant } = psio;
const { bytes, fixedBytes, u8, u32, u64 } = psio;

/** The length of a leaf of the block's tree: a whole SHA-256. The node side's `psibase::treeLeafBytes` (TransactionTree.hpp). */
export const TREE_LEAF_BYTES = 32;
/**
 * THE LENGTH OF A NODE of the block's tree: the first so many bytes of its SHA-256. The node side writes it once as
 * `psibase::treeNodeBytes` (TransactionTree.hpp), and this is its pair: THE ONE PLACE HERE THAT SAYS IT. The bytes a
 * path must have and the cut of every node both come from here, and the check is right for any length up to a whole
 * hash (with 32 a node is its whole hash, and every other side of a path is 32 bytes).
 */
export const TREE_NODE_BYTES = 16;

/** A SHA-256, in line. */
const hash = fixedBytes(32);
/** An AccountNumber is its u64. */
const account = u64;

/**
 * The proof as it is packed, in the reply to a push and in the answer to a question for the proof:
 *   place, leaves   the place of the transaction's leaf in the block's tree, from 0, and how many leaves that tree has;
 *   subjective      the transaction's subjective data, the items as the block holds them: what it was billed;
 *   siblings        the other sides from the leaf up, one after the other;
 *   proofHash       the hash of the block's signatures section;
 *   header          the block's header, exactly the bytes that are hashed to the block's id.
 * THE ONE PLACE THAT SAYS HOW A PROOF'S BYTES LIE. The record is declared never to change (the node side's
 * `definitionWillNotChange`, psio's `fixed` here): no length leads it and it has no room for a later member. Its
 * fixed part is place, leaves, where `subjective` and `siblings` begin, proofHash, where `header` begins; then the
 * three, with nothing between them, and `header` runs to the end of the bytes.
 */
export const InclusionProofRecord = record(
    "InclusionProof",
    {
        place: u32,
        leaves: u32,
        subjective: list(bytes),
        siblings: bytes,
        proofHash: hash,
        header: bytes,
    },
    { fixed: true },
);

// A block's header, as libraries/psibase/common/include/psibase/block.hpp declares it (`BlockHeader` and what it
// holds). All of it is declared, though the check reads three members: bytes are a header only if EVERY member
// is what its type says and the whole is what packing it gives.
/**
 * A producer's claim: the code that checks it, by the 32 bytes of that code's hash (code the consensus record lists
 * in `services`), and what is claimed. THE CLAIM IS EXACT WITH THE HEADER IT LIES IN (`exactly`): its fixed part is
 * the hash and one place, and a claim with a place more makes other bytes than the record's packing, so no header.
 * (A TRANSACTION's claim with a place more is another matter, which a node takes:
 * doc/consensus/vectors/signed-transaction.json, `takenLonger`. This file reads no transaction.)
 */
const Claim = record("Claim", { verifier: hash, rawData: bytes });
const Producer = record("Producer", { name: account, auth: Claim, finality: optional(Claim) });
const CftConsensus = record("CftConsensus", { producers: list(Producer) });
const BftConsensus = record("BftConsensus", { producers: list(Producer) });
const BlockHeaderAuthAccount = record("BlockHeaderAuthAccount", { codeNum: account, codeHash: hash, vmType: u8, vmVersion: u8 });
/** The chain's limits on service code: 28 numbers of 32 bits, in this order. */
const VMOptions = record(
    "VMOptions",
    Object.fromEntries(
        [
            "max_mutable_global_bytes",
            "max_pages",
            "max_table_elements",
            "max_stack_bytes",
            "max_module_bytes",
            "max_type_section_elements",
            "max_import_section_elements",
            "max_function_section_elements",
            "max_table_section_elements",
            "max_memory_section_elements",
            "max_global_section_elements",
            "max_export_section_elements",
            "max_element_section_elements",
            "max_data_section_elements",
            "max_element_segment_elements",
            "max_data_segment_bytes",
            "max_symbol_bytes",
            "max_type_size",
            "max_function_params",
            "max_function_results",
            "max_function_locals",
            "max_func_local_bytes",
            "max_code_bytes",
            "max_br_table_elements",
            "max_nested_structures",
            "max_block_params",
            "max_branch_local_pairs",
            "max_module_branch_local_pairs",
        ].map((name) => [name, u32]),
    ),
);
const BlockHeaderWasmConfig = record("BlockHeaderWasmConfig", { numExecutionMemories: u32, vmOptions: VMOptions });
const Consensus = record("Consensus", {
    data: variant({ CftConsensus, BftConsensus }),
    services: list(BlockHeaderAuthAccount),
    wasmConfig: BlockHeaderWasmConfig,
    // (The listed code that checks one signature for a block's finality, named as a claim names its code: the hash.)
    aggregateFinality: optional(hash),
});
const BlockHeaderCode = record("BlockHeaderCode", { vmType: u8, vmVersion: u8, code: bytes });
const StateDeltaRef = record("StateDeltaRef", { id: hash, size: u64 }, { fixed: true });
const DeltaSetRef = record("DeltaSetRef", { through: u32, id: hash }, { fixed: true });
/**
 * A block's header. `time` is whole seconds since 1970 in 32 bits.
 * `deploymentRoot`, its last member, is the root of the chain's deployment: a SHA-256 in line, in a fifth optional
 * place after `deltaSet`. A header that has it is hashed with it, so it is under the block's id; a record that ended
 * at `deltaSet` would read such a header, pack it back four places long and refuse every proof over it. The place
 * holds exactly the 32 bytes or the header is not taken (`exactly`): a fifth place that is there and holds nothing,
 * or bytes of another length, is no packed header at all, and a sixth place is a header packed another way.
 * THE RECORD reads a header with the member and one without it, each an exact packing with an id of its own; THE
 * RULE that every block's header has it is the reader's (`readHeader`), in words of its own.
 */
export const BlockHeaderRecord = record("BlockHeader", {
    previous: hash,
    blockNum: u32,
    time: u32,
    producer: account,
    term: u32,
    commitNum: u32,
    consensusState: hash,
    trxHash: hash,
    eventMerkleRoot: hash,
    newConsensus: optional(Consensus),
    authCode: optional(list(BlockHeaderCode)),
    previousDelta: optional(StateDeltaRef),
    deltaSet: optional(DeltaSetRef),
    deploymentRoot: optional(hash),
});

/**
 * Where a proof was refused:
 *   input     what the caller handed in is not a proof's bytes, a transaction id of 32 bytes, or a block id of 64 hex digits;
 *   record    the bytes are not exactly the packing of a proof;
 *   header    the proof's header is not exactly the packing of a header, or it has `authCode`, or it has no `deploymentRoot`;
 *   place     there is no such place among that many leaves;
 *   path      the siblings are not exactly the bytes the place asks for;
 *   trxHash   what the leaf folds to is not under the header's `trxHash`;
 *   blockId   the proof is of another block than the one expected.
 */
export type InclusionStep = "input" | "record" | "header" | "place" | "path" | "trxHash" | "blockId";

/** A proof that proves nothing: the step that refused it, and why in one sentence. */
export type InclusionRefused = { proven: false; step: InclusionStep; why: string };

/** One node over the leaf, as the reader makes it: where it is, the side the reader's own value is on, the other side, and the node. */
export type InclusionFoldStep = { level: number; index: number; side: "left" | "right"; other: Uint8Array; value: Uint8Array };

/** What a header that is taken says: the block's number and id, the id of the block before it, and `trxHash`. Ids are 64 lower-case hex digits. */
export type HashedHeader = { blockNum: number; blockId: string; previous: string; trxHash: Uint8Array };

/** What a proof that checks proves TO THE SENDER of the transaction (their own assurance: "WHOM IT IS FOR", above), and every value on the way to it. */
export type InclusionProven = HashedHeader & {
    proven: true;
    /** The top of the block's tree: the last node (`TREE_NODE_BYTES`), or the leaf itself (`TREE_LEAF_BYTES`) in a tree of one leaf. */
    root: Uint8Array;
    /** What the transaction was billed: the items as the proof gives them. */
    subjective: Uint8Array[];
    /** As the proof says them. The place is proven; the number of leaves only where it changes the form of the path. */
    place: number;
    leaves: number;
    proofHash: Uint8Array;
    /** The header's bytes, as they were hashed. */
    header: Uint8Array;
    /** The bytes of list(subjective), their SHA-256, and the leaf. */
    subjectiveList: Uint8Array;
    subjectiveHash: Uint8Array;
    leaf: Uint8Array;
    /** The nodes from the leaf up; none in a tree of one leaf. */
    steps: InclusionFoldStep[];
    /** root and proofHash, one after the other: what is hashed to `trxHash`. */
    trxPreimage: Uint8Array;
};

const refused = (step: InclusionStep, why: string): InclusionRefused => ({ proven: false, step, why });

const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((byte, i) => byte === b[i]);

const joined = (parts: Uint8Array[]): Uint8Array => {
    let size = 0;
    for (const part of parts) size += part.length;
    const out = new Uint8Array(size);
    let at = 0;
    for (const part of parts) {
        out.set(part, at);
        at += part.length;
    }
    return out;
};

/** A number of 32 bits as four bytes, low byte first. */
const le32 = (value: number): Uint8Array => {
    const out = new Uint8Array(4);
    new DataView(out.buffer).setUint32(0, value, true);
    return out;
};

const LEAF = Uint8Array.of(0x00);
const NODE = Uint8Array.of(0x01);

type Packing<T> = { validate(packed: Uint8Array): { ok: boolean }; decode(packed: Uint8Array): T; encodeChecked(value: T): Uint8Array };
/**
 * The value of bytes that are EXACTLY its packing. "unread": the bytes are no such value at all; "inexact": they
 * read as one, and packing what was read gives other bytes (a place the type does not have, a place at the end
 * that holds nothing): one value would then have two byte strings, and two hashes.
 */
const exactly = <T>(type: Packing<T>, packed: Uint8Array): { value: T } | "unread" | "inexact" => {
    if (!type.validate(packed).ok) return "unread";
    const value = type.decode(packed);
    return same(type.encodeChecked(value), packed) ? { value } : "inexact";
};

/** A header's facts with the bytes the fold needs. */
type ReadHeader = { blockNum: number; id: Uint8Array; previous: Uint8Array; trxHash: Uint8Array };

const readHeader = (header: Uint8Array): ReadHeader | InclusionRefused => {
    const read = exactly(BlockHeaderRecord, header);
    if (read === "unread") return refused("header", "the proof's header is not a packed block header");
    if (read === "inexact") return refused("header", "the proof's header is not exactly the packing of the header it holds");
    const { previous, blockNum, trxHash, authCode, deploymentRoot } = read.value;
    if (authCode !== null) return refused("header", "the proof's header has authCode, which the bytes a block's id is the hash of never have");
    // (THE RULE: every block's header has it, from the first block of every chain. Exact bytes without it are a
    // header's packing, and of no block a node takes.)
    if (deploymentRoot === null) return refused("header", "the proof's header has no deploymentRoot, which the header of every block has");
    const id = sha256(header);
    // (the number, high byte first, over the first four bytes)
    new DataView(id.buffer, id.byteOffset, id.byteLength).setUint32(0, blockNum, false);
    return { blockNum, id, previous, trxHash };
};

/**
 * What `run` answers; and if it fails, a refusal at the step it had reached (`at` is told each step as it begins).
 * Both checks of this file are made inside it: nothing leaves them as a throw.
 */
const guarded = <T>(run: (at: (step: InclusionStep) => void) => T): T | InclusionRefused => {
    let step: InclusionStep = "input";
    try {
        return run((now) => void (step = now));
    } catch (e) {
        return refused(step, `the bytes could not be checked: ${String((e as Error)?.message ?? e).slice(0, 200)}`);
    }
};

/**
 * A block's header AS IT IS HASHED TO THE BLOCK'S ID (no `authCode`, and `deploymentRoot` is there): the block's
 * number, its id, the id of the block before it and `trxHash`; or why the bytes are not such a header (step
 * "header"). Never throws.
 */
export const readHashedHeader = (header: Uint8Array): HashedHeader | InclusionRefused =>
    guarded((at) => {
        at("header");
        const read = readHeader(header);
        if ("proven" in read) return read;
        return { blockNum: read.blockNum, blockId: bytesToHex(read.id), previous: bytesToHex(read.previous), trxHash: read.trxHash };
    });

/** A node over the leaf: where it is, whether the leaf lies under its left, and how many bytes its other side is. */
export type InclusionPathStep = { level: number; index: number; left: boolean; other: number };

/**
 * The nodes over leaf `place` of a tree of `leaves` leaves, from the leaf up; undefined where there is no such place
 * (the numbers are not whole numbers of 32 bits with place < leaves). At most 32 of them, whatever the numbers: each
 * node covers at most half of what the node above it covers.
 */
export const pathOf = (place: number, leaves: number): InclusionPathStep[] | undefined => {
    if (!(Number.isInteger(place) && Number.isInteger(leaves) && place >= 0 && place < leaves && leaves <= 0xffff_ffff)) return undefined;
    const down: InclusionPathStep[] = [];
    let a = 0;
    let b = leaves;
    while (b - a > 1) {
        // k = 2^log: the largest power of two smaller than b - a
        const log = 31 - Math.clz32(b - a - 1);
        const k = 2 ** log;
        const left = place < a + k;
        // (the other side is a lone leaf where it covers one leaf, a node otherwise)
        const covered = left ? b - (a + k) : k;
        down.push({ level: log + 1, index: Math.floor(a / 2 ** (log + 1)), left, other: covered === 1 ? TREE_LEAF_BYTES : TREE_NODE_BYTES });
        if (left) b = a + k;
        else a += k;
    }
    return down.reverse();
};

const HEX_ID = /^[0-9a-fA-F]{64}$/;

const check = (packed: Uint8Array, transactionId: Uint8Array, expectedBlockId: string | undefined, at: (step: InclusionStep) => void): InclusionProven | InclusionRefused => {
    if (!(packed instanceof Uint8Array)) return refused("input", "the proof is not bytes");
    if (!(transactionId instanceof Uint8Array) || transactionId.length !== 32) return refused("input", "the transaction id is not 32 bytes");
    if (expectedBlockId !== undefined && (typeof expectedBlockId !== "string" || !HEX_ID.test(expectedBlockId)))
        return refused("input", "the block id to compare with is not 64 hex digits");

    at("record");
    // (psio's `validate` already refuses every inexact record known; the comparison with its own packing is kept all the same, as the node side's check makes it: `isExactPssz`.)
    const read = exactly(InclusionProofRecord, packed);
    if (read === "unread") return refused("record", "the bytes are not a packed proof");
    if (read === "inexact") return refused("record", "the bytes are not exactly the packing of the proof they hold");
    const { place, leaves, subjective, siblings, proofHash } = read.value;

    at("header");
    const header = readHeader(read.value.header);
    if ("proven" in header) return header;

    at("place");
    const path = pathOf(place, leaves);
    if (!path) return refused("place", `there is no place ${place} among ${leaves} leaves`);

    at("path");
    let pathBytes = 0;
    for (const step of path) pathBytes += step.other;
    if (siblings.length !== pathBytes)
        return refused("path", `the path of place ${place} among ${leaves} leaves is ${path.length} hashes in ${pathBytes} bytes, and the proof has ${siblings.length} bytes`);

    at("trxHash");
    const listed: Uint8Array[] = [le32(subjective.length)];
    for (const item of subjective) listed.push(le32(item.length), item);
    const subjectiveList = joined(listed);
    const subjectiveHash = sha256(subjectiveList);
    const leaf = sha256(joined([LEAF, transactionId, subjectiveHash]));
    const steps: InclusionFoldStep[] = [];
    let top = leaf;
    let taken = 0;
    for (const step of path) {
        const other = siblings.subarray(taken, taken + step.other);
        taken += step.other;
        const [left, right] = step.left ? [top, other] : [other, top];
        const value = sha256(joined([NODE, header.previous, le32(step.level), le32(step.index), left, right])).subarray(0, TREE_NODE_BYTES);
        steps.push({ level: step.level, index: step.index, side: step.left ? "left" : "right", other, value });
        top = value;
    }
    const root = top;
    const trxPreimage = joined([root, proofHash]);
    if (!same(sha256(trxPreimage), header.trxHash)) return refused("trxHash", "what the transaction and the path fold to is not under the header's trxHash");

    at("blockId");
    const blockId = bytesToHex(header.id);
    if (expectedBlockId !== undefined && blockId !== expectedBlockId.toLowerCase()) return refused("blockId", `the proof is of block ${blockId}, not of block ${expectedBlockId.toLowerCase()}`);

    return {
        proven: true,
        blockNum: header.blockNum,
        blockId,
        previous: bytesToHex(header.previous),
        trxHash: header.trxHash,
        root,
        subjective,
        place,
        leaves,
        proofHash,
        header: read.value.header,
        subjectiveList,
        subjectiveHash,
        leaf,
        steps,
        trxPreimage,
    };
};

/**
 * THE WHOLE CHECK. `packed`: the proof's bytes (a packed `InclusionProofRecord`). `transactionId`: the SHA-256 of
 * the packed transaction that was signed, 32 bytes. `expectedBlockId`: the id of the block the transaction is said
 * to be in, 64 hex digits; absent: the proof is checked and says which block it is of.
 *
 * Proven: the block of that id holds the transaction at `place`, billed `subjective`. Refused: the step and why.
 * It never throws, and its cost does not grow with `leaves`: at most 32 nodes are hashed.
 */
export const checkInclusionProof = (packed: Uint8Array, transactionId: Uint8Array, expectedBlockId?: string): InclusionProven | InclusionRefused =>
    guarded((at) => check(packed, transactionId, expectedBlockId, at));

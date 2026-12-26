// TEST SUPPORT, and nothing a page loads: THE NODE SIDE'S WORKED PROOFS, EACH GIVEN A DEPLOYMENT ROOT IN ITS HEADER.
//
// The worked examples every reader of a proof is held to (doc/consensus/vectors/inclusion-proof.json, and the
// proofs packages/system/Transact/test/tx-proof-vectors.json carries) were written with headers that have no
// `deploymentRoot`. Every block's header has one, from the first block of every chain, and the reader refuses a
// header without it (inclusion-proof.ts, THE RULE): as the files stand, each of their proofs is refused at "header".
//
// So the tests that read those files give each header a root HERE, with the record's own packing, and work the
// block's id out again from the new bytes by the rule's text. NOTHING ELSE OF A CASE MOVES: the hashed list, the
// leaf, every node of the fold, the root and the bytes hashed to `trxHash` do not hang on a header's optional
// members, and stay the file's. (The record's packing of a header with a root is held to bytes made by hand, and to
// the node side's own, in inclusion-proof.test.ts.)
//
// WHEN THE NODE SIDE WRITES THOSE FILES WITH ROOTS IN THEIR HEADERS THIS FILE GOES: `rooted` then finds a root in
// every header and changes nothing, and the tests read the files as they are.
import { sha256 } from "@noble/hashes/sha256";
import { bytesToHex as hex, hexToBytes as unhex } from "@noble/hashes/utils";

import { BlockHeaderRecord, InclusionProofRecord } from "./inclusion-proof";

/**
 * The root the tests' headers carry: the hash of these words, and of nothing a chain has. THE SAME ROOT THE NODE
 * SIDE'S TEST GIVES every header of the worked proofs it writes (libraries/psibase/common/tests/inclusion_proof.cpp,
 * `hashOf("deployment root")`): the header, the packed record and the block's id each case has here are then, byte
 * for byte, the ones those files will hold once they are written with roots, and taking this file out moves no id.
 */
export const TEST_DEPLOYMENT_ROOT = sha256(new TextEncoder().encode("deployment root"));

const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((byte, i) => byte === b[i]);

/**
 * A block's id by the rule's text, with nothing of inclusion-proof.ts: the SHA-256 of the header's bytes, with the
 * block's number, high byte first, in place of its first four. 64 lower-case hex digits.
 */
export const blockIdByHand = (header: Uint8Array, blockNum: number): string => {
    const id = Uint8Array.from(sha256(header));
    new DataView(id.buffer).setUint32(0, blockNum, false);
    return hex(id);
};

/**
 * `header` with `TEST_DEPLOYMENT_ROOT` in it, by the record's own packing. The bytes as they are where they are not
 * exactly the packing of a header (a case that must be refused for that keeps its bytes), and where the header has a
 * root already.
 */
export const headerWithRoot = (header: Uint8Array): Uint8Array => {
    if (!BlockHeaderRecord.validate(header).ok) return header;
    const read = BlockHeaderRecord.decode(header);
    if (read.deploymentRoot !== null || !same(BlockHeaderRecord.encodeChecked(read), header)) return header;
    return BlockHeaderRecord.encodeChecked({ ...read, deploymentRoot: TEST_DEPLOYMENT_ROOT });
};

/** A packed proof with `headerWithRoot` of its header; the bytes as they are where they are no packed proof. */
export const proofWithRoot = (packed: Uint8Array): Uint8Array => {
    if (!InclusionProofRecord.validate(packed).ok) return packed;
    const read = InclusionProofRecord.decode(packed);
    return InclusionProofRecord.encodeChecked({ ...read, header: headerWithRoot(read.header) });
};

type Proves = { blockId: string; packed: string; header: string; headerBlockNum: number };
type Refused = { blockId: string; packed: string };

/**
 * The cases of doc/consensus/vectors/inclusion-proof.json with a root in every header that is a header: of a case
 * that proves, `header`, `packed` and `blockId` (the id of the new bytes) are the three members that move; of a
 * record that must be refused, `packed`, and `blockId` where it is the id of one of the file's proofs (it is then
 * that proof's new id: the record is still held against the block it was made to miss or to match).
 * `moved`: each id of the file and the id its block has with the root, in the file's order.
 */
export const rooted = <P extends Proves, R extends Refused>(file: { proves: P[]; refused?: R[] }): { proves: P[]; refused: R[]; moved: { from: string; to: string }[] } => {
    const moved: { from: string; to: string }[] = [];
    const proves = file.proves.map((one) => {
        const header = headerWithRoot(unhex(one.header));
        const blockId = blockIdByHand(header, one.headerBlockNum);
        if (!moved.some((m) => m.from === one.blockId)) moved.push({ from: one.blockId, to: blockId });
        return { ...one, header: hex(header), packed: hex(proofWithRoot(unhex(one.packed))), blockId };
    });
    const refused = (file.refused ?? []).map((one) => ({
        ...one,
        packed: hex(proofWithRoot(unhex(one.packed))),
        blockId: moved.find((m) => m.from === one.blockId.toLowerCase())?.to ?? one.blockId,
    }));
    return { proves, refused, moved };
};

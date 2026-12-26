// HOW THE TEST OF THE CREATING TRANSACTION READS IT BACK (create.test.ts). The page packs with the shared library's
// module (common-lib transaction-bytes.ts); here the same records are declared with psio, as the browser host
// declares them (packages/user/Supervisor/ui/src/host/transaction.ts), so what the page packed is read back by
// ANOTHER packer, and what a key signs is worked out by another hasher. For tests only: no page imports this file.
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import * as psio from "../../../../../external/psio/js/src/index";
import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import type { Checker } from "../../../CommonApi/common/packages/common-lib/src/checkers";
import type { SigningHead } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";

const { record, list, optional, nested, bytes, fixedBytes, u8, u16, u64, i64 } = psio;

const Tapos = record("Tapos", { expiration: i64, flags: u16, refBlockIndex: u8, claimBudget: u16 }, { fixed: true });
const Action = record("Action", { sender: u64, service: u64, method: u64, rawData: bytes });
const Claim = record("Claim", { verifier: fixedBytes(8), rawData: bytes });
const Transaction = record("Transaction", { tapos: Tapos, actions: list(Action), claims: list(Claim) });
const SignedTransaction = record("SignedTransaction", {
    transaction: nested(Transaction, { deferred: true }),
    proofs: list(bytes),
    subjectiveData: optional(list(bytes)),
});

export type Read = {
    /** The packed `Transaction`: what the id is the hash of. */
    transaction: Uint8Array<ArrayBuffer>;
    proofs: Uint8Array<ArrayBuffer>[];
    tapos: { expiration: bigint; flags: number; refBlockIndex: number; claimBudget: number };
    actions: { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array }[];
    claims: { verifier: Uint8Array; rawData: Uint8Array }[];
};

/** A packed signed transaction as the page sends it, read with psio's records. Throws where the bytes are not one. */
export const readSigned = (packed: Uint8Array): Read => {
    if (!SignedTransaction.validate(packed).ok) throw new Error("not a packed signed transaction");
    const signed = SignedTransaction.decode(packed);
    const transaction = Uint8Array.from(signed.transaction as Uint8Array);
    if (!Transaction.validate(transaction).ok) throw new Error("not a packed transaction of the new form");
    const { tapos, actions, claims } = Transaction.decode(transaction);
    return {
        transaction,
        proofs: (signed.proofs as Uint8Array[]).map((proof) => Uint8Array.from(proof)),
        tapos: { expiration: tapos.expiration, flags: tapos.flags, refBlockIndex: tapos.refBlockIndex, claimBudget: tapos.claimBudget },
        actions: (actions as Read["actions"]).map((a) => ({ sender: a.sender, service: a.service, method: a.method, rawData: Uint8Array.from(a.rawData) })),
        claims: (claims as Read["claims"]).map((c) => ({ verifier: Uint8Array.from(c.verifier), rawData: Uint8Array.from(c.rawData) })),
    };
};

export const fromHex = (hex: string): Uint8Array<ArrayBuffer> => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
export const toHex = (data: Uint8Array): string => Array.from(data, (b) => b.toString(16).padStart(2, "0")).join("");
/** A 64-bit number as its 8 bytes, least significant first, in hex. */
export const wireOf = (value: bigint): string => toHex(Uint8Array.from({ length: 8 }, (_, i) => Number((value >> BigInt(8 * i)) & 0xffn)));

/** A head a node answers a signer: its members, and `packed`, the bytes of the answer. */
export type HeadCase = { name: string; headNum: number; headTime: string; refBlockIndex: number; refBlockNum: number; refBlockId: string; isFinal: boolean; claimGasLimit: string; claimGasSetup: string; packed: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as { signingHead: HeadCase[] };

/** Every case of the file's list `signingHead` (a file without the list is an error here, not a test that holds nothing). */
export const FILE_HEADS: HeadCase[] = file.signingHead;
if (!FILE_HEADS.length) throw new Error("doc/consensus/vectors/signed-transaction.json has no case of a signing head");

/** A case of the file's list `signingHead` as its members are read. */
export const headOfCase = (c: HeadCase): SigningHead => ({
    headNum: c.headNum,
    headTime: BigInt(c.headTime),
    refBlockIndex: c.refBlockIndex,
    refBlockNum: c.refBlockNum,
    refBlockId: fromHex(c.refBlockId),
    isFinal: c.isFinal,
    claimGasLimit: BigInt(c.claimGasLimit),
    claimGasSetup: BigInt(c.claimGasSetup),
});

/** The first head of the file: the pair a chain boots with. */
export const FILE_HEAD: SigningHead = headOfCase(FILE_HEADS[0]);

/**
 * The 86 bytes whose SHA-256 a key signs, in the rule's own words (doc/consensus/claims.md, section 3): the tag,
 * the named block's whole id, and the transaction's id (the SHA-256 of the packed transaction).
 */
export const preimageOf = (transaction: Uint8Array, blockId: Uint8Array): Uint8Array<ArrayBuffer> =>
    Uint8Array.from(Buffer.concat([Buffer.from("psibase:transaction:v1", "ascii"), blockId, createHash("sha256").update(transaction).digest()]));

// ---- which code checks a key now (`GET /common/checkers`; gofractally/psibase#3275) ----

/**
 * An id as the chain makes one (the first 8 bytes of the hash of code), for code this test only NAMES: so no id
 * here is an account's number, and none is copied from anywhere.
 */
export const idOfCode = (named: string): Uint8Array<ArrayBuffer> => Uint8Array.from(createHash("sha256").update(named, "utf8").digest().subarray(0, 8));

const Checkers = list(record("Checker", { account: u64, codeId: fixedBytes(8) }, { fixed: true }));

/** A host's answer to `GET /common/checkers` for `checkers`, packed with psio's records: ANOTHER packer than the reader the page reads it with. */
export const packCheckers = (checkers: Checker[]): Uint8Array<ArrayBuffer> => Uint8Array.from(Checkers.encodeChecked(checkers.map(({ account, codeId }) => ({ account, codeId }))));

/**
 * What a host answers where each of these checker accounts holds code, with an account no page knows among them:
 * the list of these tests unless one says otherwise. `verify-r1` (the checker of the invite's key) is neither its
 * first entry nor its last.
 */
export const HOST_CHECKERS: Checker[] = [
    { account: accountNumber("verify-k1"), codeId: idOfCode("the code verify-k1 holds") },
    { account: accountNumber("verify-r1"), codeId: idOfCode("the code verify-r1 holds") },
    { account: accountNumber("another-checker"), codeId: idOfCode("the code of an account no page knows") },
];

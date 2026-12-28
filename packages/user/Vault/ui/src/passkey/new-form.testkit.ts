// HOW THE TESTS OF WHAT THIS PAGE SIGNS BY ITSELF READ IT BACK (signup.test.ts: the sign-in; checker-label.test.ts:
// the same, with the derivation's keys). The page packs with the shared library's module (common-lib
// transaction-bytes.ts); here the same records are declared with psio, as the browser host declares them
// (packages/user/Supervisor/ui/src/host/transaction.ts), so what the page packed is read back by ANOTHER packer.
// For tests only: no page imports this file.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { sha256 } from "@noble/hashes/sha256";
import { concatBytes, utf8ToBytes } from "@noble/hashes/utils";

import * as psio from "../../../../../../external/psio/js/src/index";
import type { Checker } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { fromB64Url } from "../enter/transport";
import { accountNumber } from "./account-keys";
import type { AskCheckers, AskHead, SigningHead } from "./signing";

const { record, list, optional, nested, bytes, fixedBytes, u8, u16, u64, i64 } = psio;

const Tapos = record("Tapos", { expiration: i64, flags: u16, refBlockIndex: u8, claimBudget: u16 }, { fixed: true });
const Action = record("Action", { sender: u64, service: u64, method: u64, rawData: bytes });
const Claim = record("Claim", { verifier: fixedBytes(32), rawData: bytes });
const Transaction = record("Transaction", { tapos: Tapos, actions: list(Action), claims: list(Claim) });
const SignedTransaction = record("SignedTransaction", {
    transaction: nested(Transaction, { deferred: true }),
    proofs: list(bytes),
    subjectiveData: optional(list(bytes)),
});

export type Read = {
    /** The packed `Transaction`: what the id is the hash of. */
    transaction: Uint8Array;
    proofs: Uint8Array[];
    tapos: { expiration: bigint; flags: number; refBlockIndex: number; claimBudget: number };
    actions: { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array }[];
    claims: { verifier: Uint8Array; rawData: Uint8Array }[];
};

/** A packed `Transaction` of the new form, read with psio's records. Throws where the bytes are not one. */
export const readTransaction = (transaction: Uint8Array): Omit<Read, "transaction" | "proofs"> => {
    if (!Transaction.validate(transaction).ok) throw new Error("not a packed transaction of the new form");
    const { tapos, actions, claims } = Transaction.decode(transaction);
    return {
        tapos: { expiration: tapos.expiration, flags: tapos.flags, refBlockIndex: tapos.refBlockIndex, claimBudget: tapos.claimBudget },
        actions: (actions as Read["actions"]).map((a) => ({ sender: a.sender, service: a.service, method: a.method, rawData: Uint8Array.from(a.rawData) })),
        claims: (claims as Read["claims"]).map((c) => ({ verifier: Uint8Array.from(c.verifier), rawData: Uint8Array.from(c.rawData) })),
    };
};

/** A packed signed transaction as the page hands it on (base64url), read with psio's records. Throws where the bytes are not one. */
export const readSigned = (handed: string): Read => {
    const packed = fromB64Url(handed);
    if (!SignedTransaction.validate(packed).ok) throw new Error("not a packed signed transaction");
    const signed = SignedTransaction.decode(packed);
    const transaction = Uint8Array.from(signed.transaction as Uint8Array);
    return { transaction, proofs: (signed.proofs as Uint8Array[]).map((proof) => Uint8Array.from(proof)), ...readTransaction(transaction) };
};

export const fromHex = (hex: string): Uint8Array => Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
export const toHex = (data: Uint8Array): string => Array.from(data, (b) => b.toString(16).padStart(2, "0")).join("");
/** A 64-bit number as its 8 bytes, least significant first, in hex: as the file writes an account's or a method's number. */
export const wireOf = (value: bigint): string => toHex(Uint8Array.from({ length: 8 }, (_, i) => Number((value >> BigInt(8 * i)) & 0xffn)));

/** A head a node answers a signer: its members, and `packed`, the 67 bytes of the answer. */
export type HeadCase = { name: string; headNum: number; headTime: string; refBlockIndex: number; refBlockNum: number; refBlockId: string; isFinal: boolean; claimGasLimit: string; claimGasSetup: string; packed: string };
/** A sign-in's own data: `packed` is `loginSys`'s arguments for the two, `method` the 8 bytes of `loginSys`'s number. */
export type LoginDataCase = { rootHost: string; nonce: number; method: string; packed: string };
const file = JSON.parse(readFileSync(resolve(import.meta.dirname, "../../../../../../doc/consensus/vectors/signed-transaction.json"), "utf8")) as {
    signingHead: HeadCase[];
    loginData: LoginDataCase[];
    transactions: { name: string; transaction: string }[];
};

/** Every case of the file's list `loginData` (a file without the list is an error here, not a test that holds nothing). */
export const LOGIN_DATA: LoginDataCase[] = file.loginData;
if (!LOGIN_DATA.length) throw new Error("doc/consensus/vectors/signed-transaction.json has no case of a sign-in's data");

/** The file's sign-in (`a sign-in: it names no block`), packed: one loginSys action, whole. */
export const FILE_SIGN_IN: Uint8Array = fromHex(file.transactions.find((c) => c.name.startsWith("a sign-in"))!.transaction);

/** Every case of the file's list `signingHead`. */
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

/** The first head of the file: block 387 named at index 3, the pair a chain boots with. */
export const FILE_HEAD: SigningHead = headOfCase(FILE_HEADS[0]);

/**
 * What a key signs, in the rule's own words (doc/consensus/claims.md, section 3) and with another hasher than the
 * page's: SHA-256 of the tag, the named block's whole id (32 zero bytes for a sign-in), and the transaction's id.
 */
export const signedHashOf = (transaction: Uint8Array, blockId: Uint8Array | null): Uint8Array =>
    sha256(concatBytes(utf8ToBytes("psibase:transaction:v1"), blockId ?? new Uint8Array(32), sha256(transaction)));

/** A node's head as the page's signing is given it: a function that writes each asking into `log`. */
export const askOf =
    (head: SigningHead, log: string[]): AskHead =>
    async () => {
        log.push("head");
        return head;
    };

// ---- which code checks a key now (`GET /common/checkers`; gofractally/psibase#3275) ----

/**
 * A hash as the chain names code by one (SHA-256, all 32 bytes), for code this test only NAMES: so no hash here is
 * an account's number, and none is copied from anywhere.
 */
export const hashOfCode = (named: string): Uint8Array => sha256(utf8ToBytes(named));

const Checkers = list(record("Checker", { account: u64, codeHash: fixedBytes(32) }, { fixed: true }));

/** A host's answer to `GET /common/checkers` for `checkers`, packed with psio's records: ANOTHER packer than the reader the page reads it with. */
export const packCheckers = (checkers: Checker[]): Uint8Array => Checkers.encodeChecked(checkers.map(({ account, codeHash }) => ({ account, codeHash })));

/**
 * What a host answers where each of these checker accounts holds code, with an account no page knows among them:
 * the list of these tests unless one says otherwise. `verify-k1` is neither its first entry nor its last.
 */
export const HOST_CHECKERS: Checker[] = [
    { account: accountNumber("verify-r1"), codeHash: hashOfCode("the code verify-r1 holds") },
    { account: accountNumber("verify-k1"), codeHash: hashOfCode("the code verify-k1 holds") },
    { account: accountNumber("another-checker"), codeHash: hashOfCode("the code of an account no page knows") },
];

/** A host's list as the page's signing is given it: a function that writes each asking into `log`. */
export const checkersOf =
    (checkers: Checker[], log: string[]): AskCheckers =>
    async () => {
        log.push("checkers");
        return checkers;
    };

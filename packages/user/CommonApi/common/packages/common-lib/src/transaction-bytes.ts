// THE TRANSACTION'S BYTES, as doc/consensus/claims.md fixes them
// (gofractally/psibase#3275, #3274): the 13-byte header, a claim that names
// its checker by the 32 bytes of its code's hash, the transaction's id, what
// a key signs, the block one byte names, the 16-bit budget for a
// transaction's proofs, the head a signer reads, and the outer record that
// is pushed.
//
// THIS IS A SIGNER'S READER, EXACT ON PURPOSE: `readTransaction` takes a
// transaction in the plain form only, the one form `packTransaction` writes,
// because the id and the signatures are over the bytes as they are sent, and
// a signer that dropped bytes it does not show would sign what the person
// never saw. Whoever reads what a chain ACCEPTED (a block, a proof, a signed
// log) uses the format's own reader of a record (psio's), which takes what a
// node takes (a record whose fixed part is longer, read as its known
// members), and not this module.
//
// A SIGNER'S ORDER (claims.md, section 8): the person says yes; then the
// head is read, once (`readSigningHead` of what `GET /common/tapos/head`
// answers); the transaction is built from it (`refBlockIndex`, an
// expiration counted from `headTime`, `signatureBudget` of its pair);
// `whatAKeySigns` of the packed transaction and that same head; one proof
// for each claim; `packSignedTransaction`; push. After a refusal that names
// another block nothing is signed again without the person. A sign-in
// (`packLoginData` in its one action, flag 1, index 0) is signed for no head.
//
// Pure functions: nothing here asks a node, and this module imports
// nothing (a page or a script that wants only this takes this file). It is
// held to the three vector files under doc/consensus/vectors
// (test/transaction-bytes.test.mjs).
//
// THIS IS THE ONE FORM. The helpers that ask a node build on it: tapos.ts
// (the head, and a header for it) and rpc.ts (a signer of a transaction
// written in JSON). The form before it (a 15-byte header that carried 4
// bytes of the named block's id, and a signature over the bare id) is read
// and written nowhere.

// ---- the records (claims.md, section 2) ----

/** A transaction's header: 13 bytes, in this order, with no heading. */
export type Tapos = {
    /** Seconds since 1970; of a sequenced transaction, its sequence number (gofractally/psibase#2512). */
    expiration: bigint;
    /** 1: do not broadcast; 2: sequenced. The chain refuses any other bit. */
    flags: number;
    /** Which block is named (`namedBlock`); 0 in a sign-in, which names none. */
    refBlockIndex: number;
    /** The budget for the proofs of this transaction's claims, as a 16-bit pattern (`budgetGas`); 0 with no claim. */
    claimBudget: number;
};
/** An action: the sender, the service and the method by their 64-bit numbers. */
export type Action = { sender: bigint; service: bigint; method: bigint; rawData: Uint8Array };
/** A claim: the 32 bytes of the hash of the code that checks it (`codeHash` of that code as it is stored), and what is claimed (for a signature, the public key). */
export type Claim = { verifier: Uint8Array; rawData: Uint8Array };
export type Transaction = { tapos: Tapos; actions: Action[]; claims: Claim[] };

export const TAPOS_BYTES = 13;
/** The flag of a transaction that is never sent to the chain. A sign-in carries it. */
export const DO_NOT_BROADCAST_FLAG = 1;
/** The flag of a sequenced transaction. */
export const SEQUENCED_FLAG = 2;
const KNOWN_FLAGS = DO_NOT_BROADCAST_FLAG | SEQUENCED_FLAG;
/**
 * A hash-mode transaction expires this many seconds after the head's time
 * (`SigningHead.headTime`, never this computer's clock): the one place the
 * number is written. The chain takes none that expires more than 10 seconds
 * after the block that takes it.
 */
export const HASH_SIGN_AHEAD_SECONDS = 8;
/** The fixed part of each record: an action's three numbers and one offset, a claim's hash and one offset, a transaction's header and two offsets. */
const ACTION_FIXED = 28;
/** A code's hash, in bytes. */
const HASH_BYTES = 32;
const CLAIM_FIXED = HASH_BYTES + 4;
const TRANSACTION_FIXED = TAPOS_BYTES + 8;

const whole = (value: number, max: number, what: string): number => {
    if (!Number.isInteger(value) || value < 0 || value > max) throw new RangeError(`${what} is not a whole number from 0 to ${max}`);
    return value;
};
const unsigned64 = (value: bigint, what: string): bigint => {
    if (typeof value !== "bigint" || value < 0n || value >= 2n ** 64n) throw new RangeError(`${what} is not a 64-bit unsigned number`);
    return value;
};
const viewOf = (bytes: Uint8Array): DataView => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
const join = (parts: Uint8Array[]): Uint8Array => {
    const out = new Uint8Array(parts.reduce((size, part) => size + part.length, 0));
    let at = 0;
    for (const part of parts) {
        out.set(part, at);
        at += part.length;
    }
    return out;
};
const same = (a: Uint8Array, b: Uint8Array): boolean => a.length === b.length && a.every((byte, i) => byte === b[i]);
const u32 = (value: number): Uint8Array => {
    const out = new Uint8Array(4);
    viewOf(out).setUint32(0, value, true);
    return out;
};
const u64 = (value: bigint, what: string): Uint8Array => {
    const out = new Uint8Array(8);
    viewOf(out).setBigUint64(0, unsigned64(value, what), true);
    return out;
};

/** The header's 13 bytes. Throws on a member that does not fit its bytes, and on flags the chain refuses. */
export const packTapos = (tapos: Tapos): Uint8Array => {
    if (typeof tapos.expiration !== "bigint" || tapos.expiration < -(2n ** 63n) || tapos.expiration >= 2n ** 63n)
        throw new RangeError("expiration is not a 64-bit signed number");
    if (whole(tapos.flags, 0xffff, "flags") & ~KNOWN_FLAGS) throw new RangeError("flags has a bit the chain refuses");
    const out = new Uint8Array(TAPOS_BYTES);
    const view = viewOf(out);
    view.setBigInt64(0, tapos.expiration, true);
    view.setUint16(8, tapos.flags, true);
    view.setUint8(10, whole(tapos.refBlockIndex, 0xff, "refBlockIndex"));
    view.setUint16(11, whole(tapos.claimBudget, 0xffff, "claimBudget"), true);
    return out;
};

/** A header from its 13 bytes. Throws on bytes that are not 13, and on flags the chain refuses. */
export const readTapos = (bytes: Uint8Array): Tapos => {
    if (bytes.length !== TAPOS_BYTES) throw new Error("a header is 13 bytes");
    const view = viewOf(bytes);
    const tapos = { expiration: view.getBigInt64(0, true), flags: view.getUint16(8, true), refBlockIndex: view.getUint8(10), claimBudget: view.getUint16(11, true) };
    if (tapos.flags & ~KNOWN_FLAGS) throw new Error("flags has a bit the chain refuses");
    return tapos;
};

/** A list of records of varying size: one 4-byte offset for each, counted from the list's start, then the records. */
const packList = (items: Uint8Array[]): Uint8Array => {
    let at = 4 * items.length;
    const offsets = items.map((item) => {
        const offset = u32(at);
        at += item.length;
        return offset;
    });
    return join([...offsets, ...items]);
};
const packAction = (action: Action): Uint8Array =>
    join([u32(ACTION_FIXED), u64(action.sender, "sender"), u64(action.service, "service"), u64(action.method, "method"), u32(ACTION_FIXED), action.rawData]);
/** A claim in its plain form: the size of its fixed part (36), the hash, the offset of `rawData` (36 again), `rawData`. */
const packClaim = (claim: Claim): Uint8Array => {
    if (claim.verifier.length !== HASH_BYTES) throw new RangeError("a claim's verifier is the 32 bytes of its code's hash");
    return join([u32(CLAIM_FIXED), claim.verifier, u32(CLAIM_FIXED), claim.rawData]);
};

/** The packed `Transaction`: it begins `15000000`. Throws on a member that does not fit its bytes. */
export const packTransaction = (transaction: Transaction): Uint8Array => {
    const actions = packList(transaction.actions.map(packAction));
    const claims = packList(transaction.claims.map(packClaim));
    return join([u32(TRANSACTION_FIXED), packTapos(transaction.tapos), u32(TRANSACTION_FIXED), u32(TRANSACTION_FIXED + actions.length), actions, claims]);
};

// Reading takes each member where the plain form has it and follows the offsets wherever they point inside the
// bytes given (a read outside them throws, and a list is never longer than its bytes), and what was read is then
// packed again: only bytes that are exactly that packing are taken. THE PACKING AGAIN IS THE RULE HERE, and the
// one refusal of everything that is not the plain form: a claim of another width (the 8 bytes a claim had), a
// fixed part that is shorter or longer than this reader's, an offset that leaves a byte nobody reads. So nothing
// rides beside what is read, and what is signed is what was read.
const readList = <T>(bytes: Uint8Array, one: (item: Uint8Array) => T): T[] => {
    if (bytes.length === 0) return [];
    const view = viewOf(bytes);
    const starts: number[] = [];
    for (let at = 0; at < view.getUint32(0, true); at += 4) starts.push(view.getUint32(at, true));
    return starts.map((start, i) => one(bytes.subarray(start, starts[i + 1] ?? bytes.length)));
};
const readAction = (bytes: Uint8Array): Action => {
    const view = viewOf(bytes);
    return { sender: view.getBigUint64(4, true), service: view.getBigUint64(12, true), method: view.getBigUint64(20, true), rawData: bytes.slice(4 + view.getUint32(28, true)) };
};
const readClaim = (bytes: Uint8Array): Claim => ({ verifier: bytes.slice(4, 4 + HASH_BYTES), rawData: bytes.slice(4 + viewOf(bytes).getUint32(4 + HASH_BYTES, true)) });

/**
 * A packed `Transaction`, read as a signer reads one: in its plain form only. Throws on bytes that cannot be read
 * as one at all, and on bytes that are read but are not what `packTransaction` writes of what was read: a claim
 * of the form that left (8 bytes where the hash is), the header that left (15 bytes), and a record whose fixed
 * part is longer than this reader's, WHICH A NODE TAKES (it reads the members it knows and drops the bytes they
 * do not name). A signer refuses that one because it would sign bytes it cannot show.
 */
export const readTransaction = (packed: Uint8Array): Transaction => {
    const NOT_ONE = "not a packed transaction";
    let transaction: Transaction;
    let again: Uint8Array;
    try {
        const body = packed.subarray(4);
        const view = viewOf(body);
        const actionsAt = view.getUint32(TAPOS_BYTES, true);
        const claimsAt = view.getUint32(TAPOS_BYTES + 4, true);
        transaction = {
            tapos: readTapos(body.subarray(0, TAPOS_BYTES)),
            actions: readList(body.subarray(actionsAt, claimsAt), readAction),
            claims: readList(body.subarray(claimsAt), readClaim),
        };
        again = packTransaction(transaction);
    } catch {
        throw new Error(NOT_ONE);
    }
    if (!same(again, packed)) throw new Error(`${NOT_ONE} in its plain form: a signer signs only bytes it can show`);
    return transaction;
};

/** The fixed part of the outer record: the offsets of the transaction and of the proofs. `subjectiveData`, absent, is not written. */
const SIGNED_FIXED = 8;

/**
 * The packed `SignedTransaction` of a packed `Transaction` and its proofs
 * (one for each claim, in the claims' order), with no `subjectiveData`:
 * what is pushed. The record does not look inside the transaction it
 * carries, so neither does this.
 */
export const packSignedTransaction = (transaction: Uint8Array, proofs: Uint8Array[]): Uint8Array =>
    join([u32(SIGNED_FIXED), u32(SIGNED_FIXED), u32(SIGNED_FIXED + transaction.length), transaction, packList(proofs)]);

/**
 * A packed list of byte strings, read strictly: its items, each as bytes of
 * its own. Null: the bytes are not one. A list of no item is no bytes; any
 * other is a table of one 4-byte place for each item, counted from the
 * list's start, then the items, each from its place to the next and the
 * last to the end. So the first place is the size of the table, and no
 * place is before the one in front of it or beyond the end.
 */
const readByteList = (list: Uint8Array): Uint8Array[] | null => {
    if (list.length === 0) return [];
    if (list.length < 4) return null;
    const view = viewOf(list);
    const table = view.getUint32(0, true);
    if (table === 0 || table % 4 !== 0) return null;
    const places: number[] = [];
    let previous = table;
    for (let at = 0; at < table; at += 4) {
        const here = view.getUint32(at, true);
        if (here < previous || here > list.length) return null;
        places.push(here);
        previous = here;
    }
    return places.map((here, i) => list.slice(here, i + 1 < places.length ? places[i + 1] : list.length));
};

/**
 * A packed `SignedTransaction`, read strictly: the twin of
 * `packSignedTransaction`. What it gives is what that was given: the packed
 * `Transaction` (what the id is the hash of, and what `readTransaction`
 * reads) and the proofs, in the claims' order, each as bytes of its own (a
 * copy: nothing given back is a view of `packed`). As the record, it does
 * not look inside the transaction.
 *
 * Throws on anything `packSignedTransaction` could not have written:
 *   - a record that carries `subjectiveData`, or any member beside the two
 *     (the fixed part is exactly the two places). A pushed transaction has
 *     none, and a node refuses one that does;
 *   - a place that is not where that member is written: the transaction
 *     directly after the fixed part, the proofs directly after the
 *     transaction and inside the bytes;
 *   - proofs that are not one list in its one form (`readByteList`).
 * The record has no lengths: each member ends where the next begins, and
 * the last where the bytes end. So bytes after the last proof ARE that
 * proof's, and a caller that has more bytes than the record hands in the
 * record alone. Bytes that are no member's are refused: after a record
 * with no proof, before the transaction, in the list's table.
 *
 * The places are checked before anything is copied: the work is in
 * proportion to the bytes given, whatever they hold.
 */
export const readSignedTransaction = (packed: Uint8Array): { transaction: Uint8Array; proofs: Uint8Array[] } => {
    const NOT_ONE = "not a packed signed transaction";
    /** The heading: 4 bytes in front of the fixed part, which every place is counted from. */
    const HEADING = 4;
    if (packed.length < HEADING + SIGNED_FIXED) throw new Error(NOT_ONE);
    const view = viewOf(packed);
    if (view.getUint32(0, true) !== SIGNED_FIXED) throw new Error(NOT_ONE);
    if (view.getUint32(HEADING, true) !== SIGNED_FIXED) throw new Error(NOT_ONE);
    const proofsAt = view.getUint32(HEADING + 4, true);
    if (proofsAt < SIGNED_FIXED || proofsAt > packed.length - HEADING) throw new Error(NOT_ONE);
    const proofs = readByteList(packed.subarray(HEADING + proofsAt));
    if (proofs === null) throw new Error(NOT_ONE);
    return { transaction: packed.slice(HEADING + SIGNED_FIXED, HEADING + proofsAt), proofs };
};

// ---- the id, and what a key signs (sections 2 and 3) ----

const sha256 = async (bytes: Uint8Array): Promise<Uint8Array> => new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource));

/** The transaction's id: SHA-256 of the packed `Transaction`. */
export const transactionId = (packed: Uint8Array): Promise<Uint8Array> => sha256(packed);

/** 22 bytes of ASCII, no terminator. */
const SIGNED_TAG = Uint8Array.from("psibase:transaction:v1", (letter) => letter.charCodeAt(0));

/**
 * The 86 bytes whose hash a key signs: the tag, the WHOLE id of the block the
 * transaction names, the transaction's id. `blockId` is null for a SIGN-IN,
 * which names no block (its `refBlockIndex` is 0): 32 zero bytes stand there,
 * and they are put there here, never handed in.
 *
 * For readers and tests, which have only an id. A SIGNER DOES NOT GO BY
 * THIS: it goes by `whatAKeySigns`, which holds the transaction to the head
 * it is signed for and a sign-in to its flag.
 */
export const signedPreimage = (blockId: Uint8Array | null, id: Uint8Array): Uint8Array => {
    if (blockId !== null && blockId.length !== 32) throw new RangeError("a block's id is 32 bytes");
    if (id.length !== 32) throw new RangeError("a transaction's id is 32 bytes");
    if (blockId !== null && blockId.every((byte) => byte === 0)) throw new RangeError("no block has the id of 32 zero bytes: a sign-in is given no block");
    return join([SIGNED_TAG, blockId ?? new Uint8Array(32), id]);
};

/** What a key signs: SHA-256 of `signedPreimage`. A proof for a signature is the signature of this under the claim's key. (As `signedPreimage`: for readers and tests; a signer goes by `whatAKeySigns`.) */
export const signedHash = async (blockId: Uint8Array | null, id: Uint8Array): Promise<Uint8Array> => sha256(signedPreimage(blockId, id));

/** What both libraries say of a header that is not the head's (the Rust library's `NOT_THE_HEADS_BLOCK`). */
export const NOT_THE_HEADS_BLOCK = "the transaction's header does not name the block it would be signed for";

/**
 * What a key signs for a PACKED transaction (section 8, step 4): its id,
 * the 86 bytes, and their hash. A signer that hashes what it is given (as
 * WebCrypto's ECDSA does) is given `preimage`; one that takes a digest,
 * `signedHash`.
 *
 * THE ONE WAY A SIGNER GOES. `head` is the head the transaction was built
 * from (`readSigningHead`): its `refBlockId` is the block's whole id, and a
 * transaction whose header does not carry that head's `refBlockIndex` is
 * not signed, so a header built from one head is never signed with
 * another's id. `head` is null for a SIGN-IN, which is signed only if it
 * carries flag 1 (do not broadcast) and names no block: a node refuses any
 * other. Bytes that are not one transaction in its plain form are never
 * signed (`readTransaction`): not those of a claim with a longer fixed
 * part either, though a node takes them.
 */
export const whatAKeySigns = async (
    packed: Uint8Array,
    head: { refBlockIndex: number; refBlockId: Uint8Array } | null,
): Promise<{ id: Uint8Array; preimage: Uint8Array; signedHash: Uint8Array }> => {
    const { tapos } = readTransaction(packed);
    if (head === null) {
        if (!(tapos.flags & DO_NOT_BROADCAST_FLAG)) throw new Error("a sign-in carries flag 1 (do not broadcast)");
        if (tapos.refBlockIndex !== 0) throw new Error("a sign-in names no block: its index is 0");
    } else if (tapos.refBlockIndex !== head.refBlockIndex) throw new Error(NOT_THE_HEADS_BLOCK);
    const id = await transactionId(packed);
    const preimage = signedPreimage(head === null ? null : head.refBlockId, id);
    return { id, preimage, signedHash: await sha256(preimage) };
};

// ---- a sign-in's data (section 3) ----

/** The fixed part of a sign-in's data: the offset of the text, and the nonce. */
const LOGIN_FIXED = 8;

/**
 * The data of a sign-in's one action (`loginSys` of transact): `rootHost`
 * (text) and `nonce` (u32), in that order. A sign-in is accepted once and
 * expires on a whole second, so `nonce` is any number two sign-ins of that
 * second do not share (the fraction of the second, or a count). Throws on
 * a nonce that is not a whole number of 32 bits, and on text that has no
 * bytes of its own (half of a pair of UTF-16 units).
 */
export const packLoginData = (rootHost: string, nonce: number): Uint8Array => {
    const text = new TextEncoder().encode(rootHost);
    if (new TextDecoder("utf-8", { ignoreBOM: true }).decode(text) !== rootHost) throw new RangeError("rootHost is not well-formed text");
    return join([u32(LOGIN_FIXED), u32(LOGIN_FIXED), u32(whole(nonce, 0xffffffff, "nonce")), text]);
};

// ---- the block one byte names (section 4) ----

/** The chain's first block. */
const FIRST_BLOCK = 2;
/** An old slot holds a block whose number is a multiple of this. */
const OLD_EVERY = 8192;

/**
 * The number of the block that `refBlockIndex` names when the node's head is
 * block `head`; null where the slot was never written (the node refuses such
 * a transaction).
 *   - under 128: the newest block whose number has those low 7 bits;
 *   - 128 or more: the newest block whose number is a multiple of 8,192 and
 *     whose number / 8,192 has those low 7 bits. No block has the number 0,
 *     so the chain's first block (2) stands in the first old slot (128)
 *     until block 1,048,576 takes it.
 */
export const namedBlock = (head: number, refBlockIndex: number): number | null => {
    if (whole(head, 0xffffffff, "head") < FIRST_BLOCK) throw new RangeError("the first block of a chain is 2");
    const low = whole(refBlockIndex, 0xff, "index") & 0x7f;
    if (refBlockIndex < 0x80) {
        const recent = head - ((head - low) & 0x7f);
        return recent >= FIRST_BLOCK ? recent : null;
    }
    const newest = Math.floor(head / OLD_EVERY);
    const old = newest - ((newest - low) & 0x7f);
    if (old >= 1) return old * OLD_EVERY;
    return low === 0 ? FIRST_BLOCK : null;
};

// ---- the budget (section 7) ----

/** The value of the pattern 0xffff: the whole limit. */
export const BUDGET_TOP = 1_048_512;
/** No block a transaction may name is this far behind the head. */
export const BUDGET_REACH = 1_048_576;

/** The value of a 16-bit pattern: 3 bits of exponent, 13 of mantissa. Every pattern is valid, and a larger one is never less. */
export const budgetValue = (pattern: number): number => {
    const exponent = whole(pattern, 0xffff, "claimBudget") >> 13;
    const mantissa = pattern & 0x1fff;
    return exponent === 0 ? mantissa : (8192 + mantissa) << (exponent - 1);
};

/** The gas a pattern states under the chain's limit `limit` for one transaction's proofs: that share of it, rounded down. */
export const budgetGas = (limit: bigint, pattern: number): bigint => (unsigned64(limit, "limit") * BigInt(budgetValue(pattern))) / BigInt(BUDGET_TOP);

/** The smallest pattern whose gas is at least `needed`; null where even the whole limit is not. */
export const smallestBudget = (limit: bigint, needed: bigint): number | null => {
    if (budgetGas(limit, 0xffff) < needed) return null;
    let low = 0;
    let high = 0xffff;
    while (low < high) {
        const middle = (low + high) >> 1;
        if (budgetGas(limit, middle) >= needed) high = middle;
        else low = middle + 1;
    }
    return low;
};

/**
 * What one signature check needs beyond its setup, for every standard
 * checker: a provisional number until it is measured, and the one place it
 * is written. The chain's pair (limit and setup) is never a constant: a
 * signer reads it from the head it signs for.
 */
export const SIGNATURE_CHECK_GAS = 50_000_000n;

/**
 * The budget a signer states (section 8, step 3): the smallest whose gas
 * covers `setup` and the proof's need for each claim (`needs`, one for each
 * claim, in gas beyond the setup); with no claim that is 0, and the chain
 * refuses anything else. Null: the chain's limit does not cover these claims.
 */
export const claimBudgetFor = (limit: bigint, setup: bigint, needs: bigint[]): number | null =>
    smallestBudget(
        limit,
        needs.reduce((sum, need) => sum + setup + need, 0n),
    );

/**
 * The budget for a transaction with `signatures` claims, each the check of
 * one signature by a standard checker; 0 with none. `limit` and `setup` are
 * the head's pair (`SigningHead.claimGasLimit`, `claimGasSetup`). Null: the
 * chain's limit does not cover that many.
 */
export const signatureBudget = (limit: bigint, setup: bigint, signatures: number): number | null =>
    claimBudgetFor(limit, setup, new Array<bigint>(whole(signatures, 0xffff, "signatures")).fill(SIGNATURE_CHECK_GAS));

/** What a node keeps of the chain's settings: the current pair, the previous one, and the block where they changed. */
export type BudgetRecord = { limit: bigint; setup: bigint; previousLimit: bigint; previousSetup: bigint; changeBlock: number };

/** The pair a transaction is held to: the one in force at the block it names (`named`). With null, no block named, the answer is the current pair: what a node holds a service's question to. A sign-in names no block either and is not held through this: the node that checks it goes by the pair of its own signing head. */
export const pairInForce = (record: BudgetRecord, named: number | null): { limit: bigint; setup: bigint } =>
    named === null || named >= record.changeBlock ? { limit: record.limit, setup: record.setup } : { limit: record.previousLimit, setup: record.previousSetup };

/** Whether the pair may change in block `block`: only if it never changed, or its last change is BUDGET_REACH blocks back (no transaction can then name a block under a pair the node has forgotten). */
export const pairMayChange = (record: BudgetRecord, block: number): boolean =>
    (record.limit === record.previousLimit && record.setup === record.previousSetup) || block - record.changeBlock >= BUDGET_REACH;

/**
 * The node's sums over a transaction's claims, for a signer that wants to
 * know beforehand: the gas the pattern states, why the node refuses (null:
 * it does not), and what the sender is billed if it does not (the whole
 * stated gas). `used` is what each claim's run draws beyond its setup.
 */
export const budgetOutcome = (limit: bigint, setup: bigint, pattern: number, used: bigint[]): { gas: bigint; refused: string | null; billed: bigint | null } => {
    const gas = budgetGas(limit, pattern);
    const refuse = (why: string) => ({ gas, refused: why, billed: null });
    const claims = BigInt(used.length);
    if (claims === 0n) return pattern === 0 ? { gas, refused: null, billed: gas } : refuse("a transaction with no claim states the budget 0");
    if (claims * setup > gas) return refuse("the budget is under the setup of its claims");
    const most = gas - claims * setup;
    if (used.some((run) => run > most)) return refuse("a run is over the budget");
    if (used.reduce((sum, run) => sum + run, 0n) > most) return refuse("the runs together are over the budget");
    return { gas, refused: null, billed: gas };
};

// ---- the head a signer reads (section 8) ----

/**
 * What a node answers a signer (`GET /common/tapos/head`, packed, as
 * `application/octet-stream`): the block to name, the head's time, and the
 * pair the budget is counted in, all of ONE state. Read after the person
 * said yes, once for one signing. Not consensus; it may gain members.
 */
export type SigningHead = {
    headNum: number;
    /** The head's time in whole seconds since 1970: an expiration or a sequence is counted from this. */
    headTime: bigint;
    /** The block to name: the newest final block while the chain's record still holds it, otherwise the head. */
    refBlockIndex: number;
    refBlockNum: number;
    /** Its WHOLE id: what goes into `signedHash` (`whatAKeySigns`). */
    refBlockId: Uint8Array;
    /** Whether the named block is final. A signature for a block that is not final is no signature on a fork without it. */
    isFinal: boolean;
    /** The pair in force for a transaction that names that block; a sign-in reads the head for these alone. */
    claimGasLimit: bigint;
    claimGasSetup: bigint;
};

/** The size of the members this reader knows: 4 + 8 + 1 + 4 + 32 + 1 + 8 + 8. */
const SIGNING_HEAD_KNOWN = 66;

/**
 * The head from its packed bytes: one byte, the size of the members that
 * follow (66 today; more once the record gains members, which are passed
 * over), then the members, and nothing after them: later members are
 * covered by the size growing, so bytes beyond the size it states are not
 * a head. Throws on bytes that are not one, and on a head
 * that contradicts itself: an index that does not name its block under its
 * own head (`namedBlock`), or an id that does not begin with its block's
 * number (most significant byte first, as every block's id does).
 */
export const readSigningHead = (packed: Uint8Array): SigningHead => {
    const NOT_ONE = "not a packed signing head";
    if (packed.length < 1 || packed[0] < SIGNING_HEAD_KNOWN || packed.length !== 1 + packed[0]) throw new Error(NOT_ONE);
    const view = viewOf(packed.subarray(1));
    const final = view.getUint8(49);
    if (final > 1) throw new Error(NOT_ONE);
    const head = {
        headNum: view.getUint32(0, true),
        headTime: view.getBigInt64(4, true),
        refBlockIndex: view.getUint8(12),
        refBlockNum: view.getUint32(13, true),
        refBlockId: packed.slice(18, 50),
        isFinal: final === 1,
        claimGasLimit: view.getBigUint64(50, true),
        claimGasSetup: view.getBigUint64(58, true),
    };
    if (namedBlock(head.headNum, head.refBlockIndex) !== head.refBlockNum) throw new Error("a signing head whose index does not name its block");
    if (view.getUint32(17, false) !== head.refBlockNum) throw new Error("a signing head whose block's id does not begin with its number");
    return head;
};

// ---- the hash of verify code (section 5) ----

/**
 * The hash of code: SHA-256 of its bytes as they are stored, which is the module COMPRESSED (the hash does not look
 * inside). A claim's `verifier` is the hash of the code that checks it, all 32 bytes; nothing names code by a
 * part of them. Never build one into a program: it changes whenever the code is rebuilt.
 */
export const codeHash = (code: Uint8Array): Promise<Uint8Array> => sha256(code);

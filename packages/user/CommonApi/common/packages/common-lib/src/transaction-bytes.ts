// THE TRANSACTION'S BYTES, as doc/consensus/claims.md fixes them
// (gofractally/psibase#3275, #3274): the 13-byte header, a claim that names
// its checker by 8 bytes of its code's hash, the transaction's id, what a
// key signs, the block one byte names, and the 16-bit budget for a
// transaction's proofs.
//
// Pure functions: nothing here asks a node, and this module imports
// nothing (a page or a script that wants only this takes this file). It is
// held to the three vector files under doc/consensus/vectors
// (test/transaction-bytes.test.mjs).
//
// NO NODE SPEAKS THESE BYTES YET, and nothing calls this: the helpers of
// rpc.ts and tapos.ts still build the present form.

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
/** A claim: the 8 bytes of the id of the code that checks it (`codeId`), and what is claimed (for a signature, the public key). */
export type Claim = { verifier: Uint8Array; rawData: Uint8Array };
export type Transaction = { tapos: Tapos; actions: Action[]; claims: Claim[] };

export const TAPOS_BYTES = 13;
const KNOWN_FLAGS = 1 | 2;
/** The fixed part of each record: an action's three numbers and one offset, a claim's 8 bytes and one offset, a transaction's header and two offsets. */
const ACTION_FIXED = 28;
const CLAIM_FIXED = 12;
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
const packClaim = (claim: Claim): Uint8Array => {
    if (claim.verifier.length !== 8) throw new RangeError("a claim's verifier is 8 bytes");
    return join([u32(CLAIM_FIXED), claim.verifier, u32(CLAIM_FIXED), claim.rawData]);
};

/** The packed `Transaction`: it begins `15000000`. Throws on a member that does not fit its bytes. */
export const packTransaction = (transaction: Transaction): Uint8Array => {
    const actions = packList(transaction.actions.map(packAction));
    const claims = packList(transaction.claims.map(packClaim));
    return join([u32(TRANSACTION_FIXED), packTapos(transaction.tapos), u32(TRANSACTION_FIXED), u32(TRANSACTION_FIXED + actions.length), actions, claims]);
};

// Reading follows the offsets wherever they point inside the bytes given (a read outside them throws, and a list
// is never longer than its bytes), and what was read is then packed again: only bytes that are exactly that
// packing are a transaction. So nothing rides beside what is read, and there is one way to write each.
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
const readClaim = (bytes: Uint8Array): Claim => ({ verifier: bytes.slice(4, 12), rawData: bytes.slice(4 + viewOf(bytes).getUint32(12, true)) });

/** A packed `Transaction`, read strictly. Throws on bytes that are not exactly one in its one form (the present form's are not). */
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
    if (!same(again, packed)) throw new Error(`${NOT_ONE} in its one form`);
    return transaction;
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
 */
export const signedPreimage = (blockId: Uint8Array | null, id: Uint8Array): Uint8Array => {
    if (blockId !== null && blockId.length !== 32) throw new RangeError("a block's id is 32 bytes");
    if (id.length !== 32) throw new RangeError("a transaction's id is 32 bytes");
    if (blockId !== null && blockId.every((byte) => byte === 0)) throw new RangeError("no block has the id of 32 zero bytes: a sign-in is given no block");
    return join([SIGNED_TAG, blockId ?? new Uint8Array(32), id]);
};

/** What a key signs: SHA-256 of `signedPreimage`. A proof for a signature is the signature of this under the claim's key. */
export const signedHash = async (blockId: Uint8Array | null, id: Uint8Array): Promise<Uint8Array> => sha256(signedPreimage(blockId, id));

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

/** What a node keeps of the chain's settings: the current pair, the previous one, and the block where they changed. */
export type BudgetRecord = { limit: bigint; setup: bigint; previousLimit: bigint; previousSetup: bigint; changeBlock: number };

/** The pair a transaction is held to: the one in force at the block it names (`named`; null for a sign-in, which is held to the current pair). */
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

// ---- the id of verify code (section 5) ----

/** The hash of code: SHA-256 of its bytes as they are stored, which is the module COMPRESSED (the id does not look inside). */
export const codeHash = (code: Uint8Array): Promise<Uint8Array> => sha256(code);

/** The id of code: the first 8 bytes of its hash, in order. A claim's `verifier` is one. Never build one into a program: it changes whenever the code is rebuilt. */
export const codeId = (hash: Uint8Array): Uint8Array => {
    if (hash.length !== 32) throw new RangeError("a code hash is 32 bytes");
    return hash.slice(0, 8);
};

/** An id as it is written (in JSON, a claim's `verifier`): 16 hex digits, the first 16 of the code's hash. */
export const codeIdHex = (id: Uint8Array): string => {
    if (id.length !== 8) throw new RangeError("a code id is 8 bytes");
    return Array.from(id, (byte) => byte.toString(16).padStart(2, "0")).join("");
};

/** The 8 bytes of an id from its 16 hex digits (either case). */
export const codeIdOfHex = (text: string): Uint8Array => {
    if (!/^[0-9a-fA-F]{16}$/.test(text)) throw new RangeError("a code id is 16 hex digits");
    return Uint8Array.from(text.match(/../g) ?? [], (pair) => parseInt(pair, 16));
};

/**
 * The node's rule when code is stored, for a page that wants to know
 * beforehand: `bound` is the whole hash the node first saw this code's id
 * with (null: the id is free), `put` the hash of the code being stored. An
 * id is bound for good: the same code again is accepted, other code is
 * refused for ever, and the id of 8 zero bytes (a claim that names no code)
 * is refused. What the id is bound to afterwards is in `bound`.
 */
export const bindCode = (bound: Uint8Array | null, put: Uint8Array): { accepted: boolean; bound: Uint8Array | null } => {
    if (codeId(put).every((byte) => byte === 0)) return { accepted: false, bound };
    if (bound === null) return { accepted: true, bound: put };
    return { accepted: same(bound, put), bound };
};

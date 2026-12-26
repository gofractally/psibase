// THE IDS A KEY'S CLAIM MAY CARRY (gofractally/psibase#3275; doc/consensus/claims.md).
//
// A claim names its checker by the id of its CODE, not by the account that holds the code. The host does not form a
// key's claim (the account's auth plugin does, inside the signing); it holds what leaves to this: the claim the key
// store adds carries
//   - an id the network's list of key checkers holds NOW (`GET /common/checkers`: common-lib checkers.ts), or
//   - an id THE SENDER'S OWN RECORD holds beside a key (the auth service's record, read by ../auth-record.ts and
//     through ../stored-checker.ts: a key that was stored before its checker account was given other code keeps the
//     id it was stored with). EVERY key of the record: an owner key that was replaced still signs for the account
//     while it counts, with the id it was stored with, which the list may hold no more.
// ONE FUNCTION makes that set (`keyClaimIds`), for both of its uses: the key store's own claim carries one of them,
// and no evidence does (consent.ts `whyNotSigned`).
//
// READ FOR EACH CHECK (`readKeyIds`), and a check is made anew in every round of every signing: nothing of it is
// kept, no constant stands in for either reading, and where one of them did not come nothing is signed.
//
// AN ID HERE IS A NUMBER: a claim's 8 bytes as the host's reader of a transaction gives them (transaction.ts
// `claimsOf`: least significant byte first). No id is turned into an account's name and no name into an id; a
// checker ACCOUNT's number is not an id, and is in the set only if a reading gave it as one.
import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Checker, fetchCheckers } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { codeId } from "../../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { AUTH_SERVICE, type AuthRecord, keysOf, recordOf, recordRequest } from "../auth-record";
import { storedChecker } from "../stored-checker";

/** One GraphQL query of a service, as the check's other readers ask it (./verifiers.ts); undefined: the node did not answer it. */
export type Ask = (service: string, query: string) => Promise<string | undefined>;

/** A code's id (8 bytes, in order) as the number a packed claim's 8 bytes are read as. */
export const idNumber = (codeId: Uint8Array): bigint => new DataView(codeId.buffer, codeId.byteOffset, codeId.byteLength).getBigUint64(0, true);

/**
 * THE SET: the ids of `listed` (the network's key checkers, as read now), then what the sender's record answered
 * beside each of its keys (`recorded`, as it came), each through the one place that turns a record's answer into a
 * claim's 8 bytes (`storedChecker`). What the record gave no checker for adds nothing. Each id once.
 */
export const keyClaimIds = (listed: readonly Checker[], recorded: readonly unknown[]): bigint[] => {
    const ids = new Set<bigint>(listed.map((checker) => idNumber(checker.codeId)));
    for (const beside of recorded) {
        const id = storedChecker(beside);
        if (id !== undefined) ids.add(id);
    }
    return [...ids];
};

/** One prepared query of a service, POSTed to its `/pql`: the answer's bytes; undefined: the node did not answer it. */
export type AskPrepared = (service: string, request: Uint8Array) => Promise<Uint8Array | undefined>;
/** What is said where the sender's record did not come: not the same as an account the service holds no record of. */
export const NO_RECORD_READ = "the account's record could not be read";

/**
 * What `user`'s record answers beside EVERY key it holds (../auth-record.ts `keysOf`: the owner key, the key its
 * devices sign with, the keys of a change that waits, each owner key that was replaced), as it came: the 8 bytes of
 * a checker's id. None: the auth service holds no record of the account (it signs another way), so no key of it is
 * stored. Throws `NO_RECORD_READ` where the node did not answer, or answered what is no answer to the question.
 */
const recordedOf = async (user: string, ask: AskPrepared): Promise<unknown[]> => {
    const answer = await ask(AUTH_SERVICE, recordRequest(user));
    let record: AuthRecord | null | undefined;
    try {
        record = answer === undefined ? undefined : recordOf(answer);
    } catch {
        record = undefined;
    }
    if (record === undefined) throw new Error(NO_RECORD_READ);
    return record === null ? [] : keysOf(record).map((key) => key.checker);
};

/**
 * The ids a key's claim of `user` may carry, READ NOW: the network's list (`listed`: this origin's own host, never
 * out of a cache), then the user's record. Throws in the list's reader's words where the list did not come, and
 * `NO_RECORD_READ` where the record did not: neither reading stands in for the other.
 */
export const readKeyIds = async (user: string, ask: AskPrepared, listed: () => Promise<Checker[]> = () => fetchCheckers()): Promise<bigint[]> => {
    const checkers = await listed();
    return keyClaimIds(checkers, await recordedOf(user, ask));
};

// ---- THE ID OF THE CODE AN ACCOUNT HOLDS: what a claim of EVIDENCE carries ----
//
// An app's plugin names the checker of its evidence by ACCOUNT, and the host decides by that account (consent.ts,
// EVIDENCE: whose account it is, and what the person is shown). ONLY THE HOST WRITES THE ID: it reads here which code
// the account holds NOW, for the transaction that is being formed, every time, and keeps none of it.
//   - The question is `setcode`'s `code(account)` with two members, the code's hash and its kind.
//   - The account holds code a claim could name where the row is there, its hash's first 8 bytes are not zeros (a row
//     without code has the hash of zeros, and 8 zero bytes name no code whatever follows them) and its kind is 0.
//   - NO FLAG IS ASKED: the flag `isVerify` says "one of the chain's own verify services", which an app's checker is
//     not, and the node reads no flag for a transaction's claim.
// (Never for a KEY's checker: that id comes from the network's list and the sender's record, above, and nowhere else.)

/** The service that keeps every account's code row. */
const CODE_SERVICE = "setcode";
/** The kind of code (`vmType`) a claim's checker is. */
const CHECKER_KIND = 0;

/**
 * The id of the code `account` holds now, as the number a claim's 8 bytes are read as: the first 8 bytes of the
 * code's hash. `account`: the name as the plugin's piece gave it (an account's, or an app's validator `name+255`).
 * Throws, in words for the person: that the account holds no code; that its code is of a kind that checks no claim;
 * or that its code could not be read (the node did not answer, or answered what is no answer to the question: that
 * is not "no code"). What is no account's name is put into no question.
 */
export const readCodeId = async (account: string, ask: Ask): Promise<bigint> => {
    const unread = new Error(`the code of ${account} could not be read`);
    if (account.startsWith("#") || accountNumberFromString(account) === 0n) throw unread;
    const text = await ask(CODE_SERVICE, `{ code(account: ${JSON.stringify(account)}) { codeHash vmType } }`);
    let said: unknown;
    try {
        said = text === undefined ? undefined : JSON.parse(text);
    } catch {
        said = undefined;
    }
    const answer = typeof said === "object" && said !== null ? (said as { data?: unknown; errors?: unknown }) : undefined;
    const data = answer?.data;
    if (!answer || answer.errors !== undefined || typeof data !== "object" || data === null || !("code" in data)) throw unread;
    const row = (data as { code: { codeHash?: unknown; vmType?: unknown } | null }).code;
    if (row === null) throw new Error(`${account} holds no code`);
    const { codeHash: hash, vmType: kind } = row;
    if (typeof hash !== "string" || !/^[0-9a-fA-F]{64}$/.test(hash) || typeof kind !== "number") throw unread;
    const id = idNumber(codeId(Uint8Array.from(hash.match(/../g) ?? [], (pair) => parseInt(pair, 16))));
    if (id === 0n) throw new Error(`${account} holds no code`);
    if (kind !== CHECKER_KIND) throw new Error(`the code of ${account} is of a kind (${kind}) that checks no claim`);
    return id;
};

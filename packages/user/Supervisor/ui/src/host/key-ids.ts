// THE HASHES A KEY'S CLAIM MAY CARRY (gofractally/psibase#3275; doc/consensus/claims.md).
// (WHAT THIS FILE HOLDS IS WHOLE HASHES OF CODE, 32 bytes each. Its name is older than that; giving it another is
// a change of its own, which moves every file that imports it.)
//
// A claim names its checker by the hash of its CODE, all 32 bytes, not by the account that holds the code. The host
// does not form a key's claim (the account's auth plugin does, inside the signing); it holds what leaves to this:
// the claim the key store adds carries
//   - a hash the network's list of key checkers holds NOW (`GET /common/checkers`: common-lib checkers.ts), or
//   - a hash THE SENDER'S OWN RECORD holds beside a key (the auth service's record, read by the Vault page's
//     auth-record.ts and through ../stored-checker.ts: a key that was stored before its checker account was given other code keeps the
//     hash it was stored with). EVERY key of the record: an owner key that was replaced still signs for the account
//     while it counts, with the hash it was stored with, which the list may hold no more.
// ONE FUNCTION makes that set (`keyClaimHashes`), for both of its uses: the key store's own claim carries one of
// them, and no evidence does (consent.ts `whyNotSigned`).
//
// READ FOR EACH CHECK (`readKeyHashes`), and a check is made anew in every round of every signing: nothing of it is
// kept, no constant stands in for either reading, and where one of them did not come nothing is signed.
//
// A HASH IS ITS 32 BYTES, AND IN A SET ITS TEXT (../stored-checker.ts `hashText`: 64 hex digits, small letters).
// Two are the same only where every byte is: no part of a hash is read or compared by itself, and nothing shorter
// stands for one. No hash is turned into an account's name and no name into a hash; a checker ACCOUNT's number is
// no hash.
import { accountNumberFromString } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { type Checker, fetchCheckers } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { AUTH_SERVICE, type AuthRecord, keysOf, recordOf, recordRequest } from "../../../../Vault/ui/src/auth-record";
import { hashText, storedChecker } from "../stored-checker";

/** One GraphQL query of a service, as the check's other readers ask it (./verifiers.ts); undefined: the node did not answer it. */
export type Ask = (service: string, query: string) => Promise<string | undefined>;

/**
 * THE SET, each hash as its text (`hashText`): the hashes of `listed` (the network's key checkers, as read now),
 * then what the sender's record answered beside each of its keys (`recorded`, as it came), each through the one
 * place that turns a record's answer into a claim's verifier (`storedChecker`). What the record gave no checker
 * for adds nothing. Each hash once.
 */
export const keyClaimHashes = (listed: readonly Checker[], recorded: readonly unknown[]): string[] => {
    const hashes = new Set<string>(listed.map((checker) => hashText(checker.codeHash)));
    for (const beside of recorded) {
        const hash = storedChecker(beside);
        if (hash !== undefined) hashes.add(hashText(hash));
    }
    return [...hashes];
};

/** One prepared query of a service, POSTed to its `/pql`: the answer's bytes; undefined: the node did not answer it. */
export type AskPrepared = (service: string, request: Uint8Array) => Promise<Uint8Array | undefined>;
/** What is said where the sender's record did not come: not the same as an account the service holds no record of. */
export const NO_RECORD_READ = "the account's record could not be read";

/**
 * What `user`'s record answers beside EVERY key it holds (auth-record.ts `keysOf`: the owner key, the key its
 * devices sign with, the keys of a change that waits, each owner key that was replaced), as it came: the bytes of
 * a checker's hash. None: the auth service holds no record of the account (it signs another way), so no key of it
 * is stored. Throws `NO_RECORD_READ` where the node did not answer, or answered what is no answer to the question.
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
 * The hashes a key's claim of `user` may carry, READ NOW, each as its text: the network's list (`listed`: this
 * origin's own host, never out of a cache), then the user's record. Throws in the list's reader's words where the
 * list did not come, and `NO_RECORD_READ` where the record did not: neither reading stands in for the other.
 */
export const readKeyHashes = async (user: string, ask: AskPrepared, listed: () => Promise<Checker[]> = () => fetchCheckers()): Promise<string[]> => {
    const checkers = await listed();
    return keyClaimHashes(checkers, await recordedOf(user, ask));
};

// ---- THE HASH OF THE CODE AN ACCOUNT HOLDS: what a claim of EVIDENCE carries ----
//
// An app's plugin names the checker of its evidence by ACCOUNT, and the host decides by that account (consent.ts,
// EVIDENCE: whose account it is, and what the person is shown). ONLY THE HOST WRITES THE HASH: it reads here which
// code the account holds NOW, for the transaction that is being formed, every time, and keeps none of it.
//   - The question is `setcode`'s `code(account)` with two members, the code's hash and its kind.
//   - The account holds code a claim could name where the row is there, its hash is not 32 zero bytes (a row without
//     code has the hash of zeros, which names no code; NOTHING ELSE NAMES NONE: a hash with zero bytes at its
//     beginning and another byte after them names code as any other does) and its kind is 0.
//   - NO FLAG IS ASKED: the flag `isVerify` says "one of the chain's own verify services", which an app's checker is
//     not, and the node reads no flag for a transaction's claim.
// (Never for a KEY's checker: that hash comes from the network's list and the sender's record, above, and nowhere
// else.)

/** The service that keeps every account's code row. */
const CODE_SERVICE = "setcode";
/** The kind of code (`vmType`) a claim's checker is. */
const CHECKER_KIND = 0;

/**
 * The hash of the code `account` holds now, as a claim's verifier is written: all 32 bytes, in the order the node
 * gave them. `account`: the name as the plugin's piece gave it (an account's, or an app's validator `name+255`).
 * Throws, in words for the person: that the account holds no code; that its code is of a kind that checks no claim;
 * or that its code could not be read (the node did not answer, or answered what is no answer to the question: that
 * is not "no code"). What is no account's name is put into no question.
 */
export const readCodeHash = async (account: string, ask: Ask): Promise<Uint8Array> => {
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
    const { codeHash: written, vmType: kind } = row;
    if (typeof written !== "string" || !/^[0-9a-fA-F]{64}$/.test(written) || typeof kind !== "number") throw unread;
    const hash = Uint8Array.from(written.match(/../g) ?? [], (pair) => parseInt(pair, 16));
    if (hash.every((byte) => byte === 0)) throw new Error(`${account} holds no code`);
    if (kind !== CHECKER_KIND) throw new Error(`the code of ${account} is of a kind (${kind}) that checks no claim`);
    return hash;
};

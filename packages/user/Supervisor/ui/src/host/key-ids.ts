// THE IDS A KEY'S CLAIM MAY CARRY (gofractally/psibase#3275; doc/consensus/claims.md).
//
// A claim names its checker by the id of its CODE, not by the account that holds the code. The host does not form a
// key's claim (the account's auth plugin does, inside the signing); it holds what leaves to this: the claim the key
// store adds carries
//   - an id the network's list of key checkers holds NOW (`GET /common/checkers`: common-lib checkers.ts), or
//   - an id THE SENDER'S OWN RECORD holds beside a key (the auth service's record, through ../stored-checker.ts: a
//     key that was stored before its checker account was given other code keeps the id it was stored with).
// ONE FUNCTION makes that set (`keyClaimIds`), for both of its uses: the key store's own claim carries one of them,
// and no evidence does (consent.ts `whyNotSigned`).
//
// READ FOR EACH CHECK (`readKeyIds`), and a check is made anew in every round of every signing: nothing of it is
// kept, no constant stands in for either reading, and where one of them did not come nothing is signed.
//
// AN ID HERE IS A NUMBER: a claim's 8 bytes as the host's reader of a transaction gives them (transaction.ts
// `claimsOf`: least significant byte first). No id is turned into an account's name and no name into an id; a
// checker ACCOUNT's number is not an id, and is in the set only if a reading gave it as one.
import { type Checker, fetchCheckers } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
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

/** The service that keeps an account's keys. */
const AUTH_SERVICE = "auth-sig";
/** What is said where the sender's record did not come: not the same as an account the service holds no record of. */
export const NO_RECORD_READ = "the account's record could not be read";

/**
 * What `user`'s record answers beside each key it holds (the owner key, the key its devices sign with), as it
 * came. None: the auth service holds no record of the account (it signs another way), so no key of it is stored.
 * Throws `NO_RECORD_READ` where the node did not answer, or answered what is no answer to the question.
 */
const recordedOf = async (user: string, ask: Ask): Promise<unknown[]> => {
    const text = await ask(AUTH_SERVICE, `{ account(name: ${JSON.stringify(user)}) { owner { verifier } active { verifier } } }`);
    let said: unknown;
    try {
        said = text === undefined ? undefined : JSON.parse(text);
    } catch {
        said = undefined;
    }
    const answer = typeof said === "object" && said !== null ? (said as { data?: unknown; errors?: unknown }) : undefined;
    const data = answer?.data;
    if (!answer || answer.errors !== undefined || typeof data !== "object" || data === null || !("account" in data)) throw new Error(NO_RECORD_READ);
    const record = (data as { account: { owner?: { verifier?: unknown } | null; active?: { verifier?: unknown } | null } | null }).account;
    return record ? [record.owner?.verifier, record.active?.verifier] : [];
};

/**
 * The ids a key's claim of `user` may carry, READ NOW: the network's list (`listed`: this origin's own host, never
 * out of a cache), then the user's record. Throws in the list's reader's words where the list did not come, and
 * `NO_RECORD_READ` where the record did not: neither reading stands in for the other.
 */
export const readKeyIds = async (user: string, ask: Ask, listed: () => Promise<Checker[]> = () => fetchCheckers()): Promise<bigint[]> => {
    const checkers = await listed();
    return keyClaimIds(checkers, await recordedOf(user, ask));
};

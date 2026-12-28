// AN ACCOUNT'S RECORD AS THE AUTH SERVICE HOLDS IT NOW, READ IN ONE PLACE (gofractally/psibase#3275).
//
// The record is asked with ONE query, prepared when the page is built (./queries/record.graphql, against the schema
// the service publishes: packages/system/AuthSig/schema.bin) and POSTed to the service's `/pql`. The answer is packed
// bytes, read here as values: beside every key, `checker` is the hash of the code that checks the key's signatures,
// all 32 bytes of it, and `key` the key's DER bytes. Neither is text, and nothing here makes text of a hash.
//
// Every reader of the record in this package asks through here (the host's check: host/key-ids.ts; the key
// directory's doors: host/publish-roots-doors.ts; the sign-in pages: sign-in/device.ts), so the bytes of
// packages/system/AuthSig/test/vectors/record-pql.json hold all of them (./auth-record.test.ts). What a checker's
// bytes are to a claim is said in one other place, ./stored-checker.ts.
//
// (It imports the account codec's source, the prepared query and its small run time: the sign-in pages take it with
// them, and none of the compiler.)
import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
// (./generated/*.pql are not in the checkout: `yarn queries` makes them (../prepare-queries.mjs), and `yarn test`, `yarn typecheck` and `yarn build` run that first.)
import { type RecordData, recordQuery } from "./generated/record.pql";
import { requestsQuery } from "./generated/requests.pql";

/** The record of one account, as the prepared query's answer gives it. */
export type AuthRecord = NonNullable<RecordData["account"]>;
/** One key of a record: the hash of its checker's code (32 bytes), the key (DER), its number. */
export type RecordKey = { checker: Uint8Array; key: Uint8Array; seq: bigint };

/** The service that keeps an account's keys. */
export const AUTH_SERVICE = "auth-sig";
/** Where the service takes a prepared query, and what the request says it is. */
export const RECORD_PATH = "/pql";
export const RECORD_TYPE = "application/x-pql";

/** The request for the record of `name`: the prepared query and the account's number. */
export const recordRequest = (name: string): Uint8Array => recordQuery.request({ name: { value: accountNumber(name) } });

/**
 * What the service answered, read. Null: the service holds no record of the account (it signs another way, or is no
 * account). Throws where the bytes are no answer to the query: a refusal (in the service's words), a service whose
 * record has other members than this page was built for, a field that failed, or bytes that are no answer at all.
 * A failed reading is never "no record".
 */
export const recordOf = (answer: Uint8Array): AuthRecord | null => {
    // (Each key's bytes are its own: nothing handed on shares the answer's memory.)
    const read = recordQuery.read(answer, { copy: true });
    if (read.kind === "refused") throw new Error(read.reason || "the service refused the question");
    if (read.kind === "otherDefinitions") throw new Error("the account's record has another form than this page was built for");
    if (read.data === null || read.errors.length > 0) throw new Error(read.errors[0]?.message ?? "the account's record was not answered");
    return read.data.account;
};

/**
 * THE RECOVERY REQUESTS THAT WAIT FOR AN ACCOUNT, BY THEIR IDS ALONE (./queries/requests.graphql): a second prepared
 * query, asked at the same door as the record and in the same way. It is asked by a page that shows HOW MANY sets of
 * new keys wait and nothing of them; the keys of a request are not asked for here.
 */
export const requestsRequest = (name: string): Uint8Array => requestsQuery.request({ name: { value: accountNumber(name) } });

/**
 * What the service answered to `requestsRequest`, read: the id of every request that waits, in the service's order
 * (that of the ids). Null: the service holds no record of the account. Throws as `recordOf` does, and for the same
 * reasons: a failed reading is never "no request waits".
 */
export const requestsOf = (answer: Uint8Array): { id: number }[] | null => {
    const read = requestsQuery.read(answer, { copy: true });
    if (read.kind === "refused") throw new Error(read.reason || "the service refused the question");
    if (read.kind === "otherDefinitions") throw new Error("the account's recovery requests have another form than this page was built for");
    if (read.data === null || read.errors.length > 0) throw new Error(read.errors[0]?.message ?? "the account's recovery requests were not answered");
    return read.data.account === null ? null : read.data.account.recoveryRequests.map(({ id }) => ({ id }));
};

/**
 * EVERY KEY THE RECORD HOLDS: the owner key, the key its devices sign with, the two keys of a change that waits,
 * and each owner key that was replaced and still counts. A signature of any of them may be the account's, so a
 * claim for any of them carries the hash beside it.
 */
export const keysOf = (record: AuthRecord): RecordKey[] => [
    record.owner,
    record.active,
    ...(record.pending?.owner ? [record.pending.owner] : []),
    ...(record.pending?.active ? [record.pending.active] : []),
    ...record.priorOwners,
];

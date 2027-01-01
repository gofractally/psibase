// THE RECOVERY REQUESTS THAT WAIT FOR AN ACCOUNT, BY THEIR IDS ALONE (./queries/requests.graphql): a prepared query of
// this package, asked at the same door as the account's record and in the same way (the record's own query and its
// reader are the Vault page's, ../../../Vault/ui/src/auth-record.ts, which this package imports). It is asked by a
// page that shows HOW MANY sets of new keys wait and nothing of them; the keys of a request are not asked for here.
//
// (It imports the account codec's source, the prepared query and its small run time: the sign-in pages take it with
// them, and none of the compiler.)
import { accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
// (./generated/*.pql are not in the checkout: `yarn queries` makes them (../prepare-queries.mjs), and `yarn test`, `yarn typecheck` and `yarn build` run that first.)
import { requestsQuery } from "./generated/requests.pql";

/** The request for the recovery requests that wait for `name`: the prepared query and the account's number. */
export const requestsRequest = (name: string): Uint8Array => requestsQuery.request({ name: { value: accountNumber(name) } });

/**
 * What the service answered to `requestsRequest`, read: the id of every request that waits, in the service's order
 * (that of the ids). Null: the service holds no record of the account. Throws as the record's reader does
 * (`recordOf`), and for the same reasons: a refusal (in the service's words), a service whose record has other
 * members than this page was built for, a field that failed, or bytes that are no answer at all. A failed reading is
 * never "no request waits".
 */
export const requestsOf = (answer: Uint8Array): { id: number }[] | null => {
    const read = requestsQuery.read(answer, { copy: true });
    if (read.kind === "refused") throw new Error(read.reason || "the service refused the question");
    if (read.kind === "otherDefinitions") throw new Error("the account's recovery requests have another form than this page was built for");
    if (read.data === null || read.errors.length > 0) throw new Error(read.errors[0]?.message ?? "the account's recovery requests were not answered");
    return read.data.account === null ? null : read.data.account.recoveryRequests.map(({ id }) => ({ id }));
};

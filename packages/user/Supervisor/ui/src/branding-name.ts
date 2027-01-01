// THE NETWORK'S NAME, ASKED OF THE BRANDING SERVICE BY A PREPARED QUERY.
//
// The question is ONE query, prepared when the page is built (./queries/branding/network-name.graphql, against the
// schema the service publishes: packages/user/Branding/schema.bin) and POSTed to the service's `/pql`. It takes
// nothing, so the request is the same bytes whoever asks; the answer is packed bytes, read here as the name.
//
// The bytes of packages/user/Branding/service/tests/vectors/branding-pql.json hold both halves
// (./branding-name.test.ts). The legacy frame asks through this file (./utils.ts). An answer that is no name is
// said in the one sentence this package has for it, which the page host's own question says too (./host/no-name.ts).
//
// (It imports the prepared query and its small run time, and none of the compiler.)
// (./generated/** is not in the checkout: `yarn queries` makes it (../prepare-queries.mjs), and `yarn test`, `yarn typecheck` and `yarn build` run that first.)
import { networkNameQuery } from "./generated/branding/network-name.pql";
import { PQL } from "./host/door";
import { NO_NAME } from "./host/no-name";

/** Where the service takes a prepared query, and what the request says it is (./host/door.ts). */
export const NAME_PATH = "/pql";
export const NAME_TYPE = PQL;

/** The request for the network's name: the prepared query, which takes nothing. */
export const networkNameRequest = (): Uint8Array => networkNameQuery.request();

/**
 * The name the service answered. Throws `NO_NAME` where the bytes are no name: a refusal, a query prepared for
 * other definitions than the service has, a field that failed, or bytes that are no answer to the question.
 */
export const networkNameOf = (answer: Uint8Array): string => {
    const name = (() => {
        try {
            const read = networkNameQuery.read(answer);
            return read.kind === "data" && read.errors.length === 0 ? read.data?.networkName : undefined;
        } catch {
            return undefined;
        }
    })();
    if (typeof name !== "string") throw new Error(NO_NAME);
    return name;
};

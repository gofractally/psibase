import { custodyQuery } from "@/generated/custody.pql";
import { zCustody } from "@/lib/schemas";

import { useLiveQuery } from "./use-live-query";

/**
 * Whether `custodian` would take the user's deposit of a token in its
 * holding of type `kind`, on what terms, and what it holds for them there
 * now, as the client plugin answers it from the chain: a live query, open
 * while the page is, answered again when something of the user's changed
 * (what the user moved there among it). Nothing is asked until the token
 * is known.
 */
export const useCustody = (
    user: string,
    tokenId: number | undefined,
    custodian: string,
    kind: number,
    enabled = true,
) =>
    useLiveQuery(
        "custody",
        custodyQuery,
        enabled && tokenId !== undefined && user !== "" ? { token: tokenId, custodian, kind } : undefined,
        user,
        (data) => (data.custody ? zCustody.parse(data.custody) : undefined),
    );

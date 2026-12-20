import { addressAtQuery } from "@/generated/addressAt.pql";
import { type AddressArg } from "@/lib/commands";
import { zAddressState } from "@/lib/schemas";

import { useLiveQuery } from "./use-live-query";

/** An address as a live query's variables name one (its tag as the number it is, exact). */
export const addressVariables = (tokenId: number, address: AddressArg) => ({
    token: tokenId,
    trustee: address.trustee,
    beneficiary: address.beneficiary,
    kind: address.kind,
    tag: BigInt(address.tag),
});

/**
 * What is at one address of a token, and whether its issuer has frozen
 * it, as the client plugin answers it from the chain: a live query, open
 * while it is shown and answered again when something of the user's
 * changed (a freeze the user made among it). The node tells the
 * address's two accounts and the token's issuer, and refuses anybody else.
 */
export const useAddressState = (
    tokenId: number,
    address: AddressArg,
    enabled = true,
) =>
    useLiveQuery(
        "addressAt",
        addressAtQuery,
        enabled ? addressVariables(tokenId, address) : undefined,
        null,
        (data) => (data.addressAt ? zAddressState.parse(data.addressAt) : undefined),
    );

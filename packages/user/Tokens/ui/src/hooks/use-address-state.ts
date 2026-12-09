import { useQuery } from "@tanstack/react-query";

import { type AddressArg } from "@/lib/commands";
import QueryKey from "@/lib/query-keys";
import { zAddressState } from "@/lib/schemas";

import { callWallet, pluginAddress } from "@/lib/plugin";

/**
 * What is at one address of a token, and whether its issuer has frozen
 * it: read from the chain each time it is asked for. The node tells the
 * address's two accounts and the token's issuer, and refuses anybody else.
 */
export const useAddressState = (
    tokenId: number,
    address: AddressArg,
    enabled = true,
) =>
    useQuery({
        queryKey: QueryKey.addressState(tokenId, address),
        enabled,
        // What it says is what a transaction is about to be judged by.
        staleTime: 0,
        gcTime: 0,
        retry: false,
        queryFn: async () =>
            zAddressState.parse(
                await callWallet("address_at", {
                    token: tokenId,
                    address: pluginAddress(address),
                }),
            ),
    });

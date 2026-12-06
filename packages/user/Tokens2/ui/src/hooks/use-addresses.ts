import { useQuery } from "@tanstack/react-query";

import { type AddressArg } from "@/lib/commands";
import QueryKey from "@/lib/query-keys";
import { zActivityPage } from "@/lib/schemas";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";

// (The rows of one token that the user is a party of were read here, for
// the addresses page. They are the wallet's client plugin's answer now,
// in three groups: hooks/use-groups.ts.)

/**
 * The history of one address: the movements in and out of it, newest
 * first. For a payment that waits these are the event that sent it and,
 * once it ended, the one that ended it, each with its own memo.
 */
export const useAddressHistory = (
    user: string,
    tokenId: number,
    address: AddressArg,
    enabled: boolean,
) =>
    useQuery({
        queryKey: QueryKey.addressHistory(user, tokenId, address),
        enabled,
        staleTime: 0,
        queryFn: async () =>
            zActivityPage.parse(
                await callPluginFunction(tokens2.queries.addressHistory, [
                    tokenId,
                    address,
                    25,
                    "",
                ]),
            ),
    });

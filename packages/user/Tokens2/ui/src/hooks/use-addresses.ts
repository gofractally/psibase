import { useInfiniteQuery, useQuery } from "@tanstack/react-query";

import { type AddressArg } from "@/lib/commands";
import QueryKey from "@/lib/query-keys";
import { zActivityPage, zAddressPage } from "@/lib/schemas";

import { callPluginFunction, tokens2 } from "@shared/lib/plugins";

/** How many rows of each of the two lists one page asks for. */
export const ADDRESS_PAGE_SIZE = 100;

type After = { mine: string | undefined; held: string | undefined };

/**
 * The signed-in user's rows of one token, from both of the service's
 * lists (what the user is the beneficiary of; what the user is the
 * trustee of for somebody else), a page of each at a time. A list that
 * was read to its end is not asked for again; `hasNextPage` says that one
 * of them goes on, so what was loaded is not all there is.
 *
 * It is read at a block and is not kept current by events: the page that
 * shows it reads it again when the live wallet shows that something of
 * the user's changed, and after each of its own commands.
 */
export const useAddresses = (user: string, tokenId: number) =>
    useInfiniteQuery({
        queryKey: QueryKey.addresses(user, tokenId),
        initialPageParam: { mine: "", held: "" } as After,
        queryFn: async ({ pageParam }) =>
            zAddressPage.parse(
                await callPluginFunction(tokens2.queries.addresses, [
                    tokenId,
                    ADDRESS_PAGE_SIZE,
                    pageParam.mine,
                    pageParam.held,
                ]),
            ),
        getNextPageParam: (last): After | undefined =>
            last.nextMine || last.nextHeld
                ? {
                      mine: last.nextMine || undefined,
                      held: last.nextHeld || undefined,
                  }
                : undefined,
        staleTime: 0,
        refetchOnWindowFocus: false,
    });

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

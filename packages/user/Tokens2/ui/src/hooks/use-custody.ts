import type { Custody } from "@/lib/schemas";

import { useQuery } from "@tanstack/react-query";

import QueryKey from "@/lib/query-keys";
import { walletPlugin } from "@/lib/wallet-plugin";

/**
 * Whether `custodian` would take the user's deposit of a token in its
 * holding of type `kind`, on what terms, and what it holds for them there
 * now: read from the chain each time the page is opened, and again after
 * the user moved something (the page asks). Nothing is asked until the
 * token is known.
 */
export const useCustody = (
    user: string,
    tokenId: number | undefined,
    custodian: string,
    kind: number,
    enabled = true,
) =>
    useQuery({
        queryKey: QueryKey.custody(user, tokenId, custodian, kind),
        enabled: enabled && tokenId !== undefined,
        // What it says is what a transaction is about to be judged by.
        staleTime: 0,
        gcTime: 0,
        queryFn: async (): Promise<Custody> => {
            const terms = await walletPlugin().call("custody", {
                token: tokenId!,
                custodian,
                kind,
            });
            return {
                takesDeposits: terms.takes_deposits,
                withdrawable: terms.withdrawable,
                wholeOnly: terms.whole_only,
                opened: terms.opened,
                held: terms.held,
            };
        },
    });

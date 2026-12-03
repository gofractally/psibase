import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

import { ownedReader, readAs, retryUnlessAnother } from "@/lib/account-reads";
import { first } from "@/lib/plugin";
import QueryKey from "@/lib/query-keys";
import { tokenInfo } from "@/lib/store";
import { TOKEN_NAME_PATTERN, noteTokens } from "@/lib/wallet";
import { walletPlugin } from "@/lib/wallet-plugin";

import { walletStore } from "./use-wallet";

/** A token's public details, for a token the wallet does not hold. */
export const useToken = (tokenId: number | undefined, enabled = true) =>
    useQuery({
        queryKey: QueryKey.token(tokenId),
        enabled: enabled && tokenId !== undefined,
        queryFn: async () => {
            const found = await walletPlugin().call("token", { id: tokenId! });
            const token = found ? tokenInfo(found) : null;
            if (token) noteTokens([token]);
            return token;
        },
    });

/**
 * The token a person named, by its symbol ("cfe") or its number ("3",
 * "#3"); `null` if there is none. Nothing is asked until the text has the
 * form of one or the other.
 */
export const useFoundToken = (name: string) => {
    const text = name.trim().toLowerCase();
    return useQuery({
        queryKey: QueryKey.tokenNamed(text),
        enabled: TOKEN_NAME_PATTERN.test(text),
        queryFn: async () => {
            const found = await walletPlugin().call("find_token", {
                name: text,
            });
            const token = found ? tokenInfo(found) : null;
            if (token) noteTokens([token]);
            return token;
        },
    });
};

/**
 * The tokens the signed-in user owns (may mint, recall, configure), and
 * those whose ownership waits for the user to accept it: the first
 * hundred, and whether there are more. Read again when the plugin says
 * they changed (`owned_changed`).
 */
export const useOwnedTokens = (user: string) => {
    const queryClient = useQueryClient();
    useEffect(() => {
        const store = walletStore();
        return store.onOwned(
            ownedReader(store, queryClient, QueryKey.ownedTokens(user), user),
        );
    }, [queryClient, user]);
    return useQuery({
        queryKey: QueryKey.ownedTokens(user),
        retry: retryUnlessAnother,
        queryFn: async () => {
            // Kept only if the wallet is this account's when it is asked
            // and still when it is answered (lib/account-reads.ts).
            const got = await readAs(walletStore(), user, () =>
                walletPlugin().call("owned_tokens", { page: first(100) }),
            );
            const tokens = got.edges.map(({ node }) => ({
                token: tokenInfo(node.token),
                ownershipPending: node.ownership_pending,
            }));
            noteTokens(tokens.map((owned) => owned.token));
            return { tokens, more: got.pageInfo.hasNextPage };
        },
    });
};

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

import QueryKey from "@/lib/query-keys";
import { z } from "zod";

import { zPluginToken } from "@/lib/groups";
import {
    FIRST_PAGE,
    callWallet,
    callWalletAs,
    walletPlugin,
} from "@/lib/plugin";
import { TOKEN_NAME_PATTERN, followsToken, noteTokens } from "@/lib/wallet";

/** A page of tokens, as the plugin answers a list. */
const zTokenPage = z.object({
    edges: z.array(z.object({ node: zPluginToken })),
    pageInfo: z.object({ hasNextPage: z.boolean() }).passthrough(),
});

const fetchToken = async (tokenId: number) => {
    const token =
        zPluginToken.nullish().parse(await callWallet("token", { id: tokenId })) ??
        null;
    if (token) noteTokens([token]);
    return token;
};

/**
 * A token's public details, for a token the wallet does not hold. Read
 * each time a page that shows them opens (`staleTime: 0`, said here
 * because the shared query client's default is to read once:
 * gofractally/psibase#2583): its issuer can rename it, change its rules or
 * cancel it, and nothing tells this page of a token outside the wallet.
 */
export const useToken = (tokenId: number | undefined, enabled = true) =>
    useQuery({
        queryKey: QueryKey.token(tokenId),
        enabled: enabled && tokenId !== undefined,
        staleTime: 0,
        queryFn: () => fetchToken(tokenId!),
    });

/**
 * The token a person named, by its number ("3", "#3") or by what it is
 * called ("psi", "alice.gold", "alice.#7"); `null` if there is none.
 * Nothing is asked until the text has one of the forms. Asked each time
 * a page that names it opens (`staleTime: 0`, as `useToken`): a name that
 * found nothing can be given to a token later, and nothing tells the page.
 */
export const useFoundToken = (name: string) => {
    // (As typed: the plugin reads capitals as small letters.)
    const text = name.trim();
    return useQuery({
        queryKey: QueryKey.tokenNamed(text),
        enabled: TOKEN_NAME_PATTERN.test(text),
        staleTime: 0,
        queryFn: async () => {
            const token =
                zPluginToken
                    .nullish()
                    .parse(await callWallet("find_token", { name: text })) ??
                null;
            if (token) noteTokens([token]);
            return token;
        },
    });
};

/**
 * Reads the labels of tokens the wallet does not mention (a history
 * entry of a token the user no longer holds), so that they are named as
 * every other token is. They are read each time: an issuer can name a
 * token it had not named, and nothing tells this page when that happens
 * to a token outside the wallet. A token that cannot be read
 * keeps the name it had.
 */
export const nameTokens = async (tokenIds: readonly number[]) => {
    const others = [...new Set(tokenIds)].filter((id) => !followsToken(id));
    await Promise.all(
        others.map((id) => fetchToken(id).catch(() => undefined)),
    );
};

/**
 * The tokens the signed-in user issues (may mint, take, freeze,
 * configure): those it created. `enabled` false holds the question back
 * (see `Issued` in the layout for why one would).
 *
 * The list is the client plugin's own table, which the plugin changes
 * when the chain's events say so: a token the user created is put into it
 * when the events of its block have come, which is AFTER the command that
 * created it was answered. The plugin says each change (`issued_changed`),
 * and the list is read again then: a read made because the command was
 * answered is made before the table has the token, and nothing else
 * would ask again.
 */
export const useIssuedTokens = (user: string, enabled = true) => {
    const client = useQueryClient();
    useEffect(() => {
        let stop = () => {};
        try {
            stop = walletPlugin().on("issued_changed", () => {
                void client.invalidateQueries({
                    queryKey: QueryKey.issuedTokens(user),
                });
            });
        } catch (error) {
            // No such frame (a test, an older host).
            console.warn("The wallet's events are not listened to:", error);
        }
        return () => stop();
    }, [client, user]);
    return useQuery({
        queryKey: QueryKey.issuedTokens(user),
        enabled,
        queryFn: async () => {
            const page = zTokenPage.parse(
                await callWalletAs(user, "issued_tokens", { page: FIRST_PAGE }),
            );
            const issued = {
                tokens: page.edges.map((edge) => edge.node),
                more: page.pageInfo.hasNextPage,
            };
            noteTokens(issued.tokens);
            return issued;
        },
    });
};

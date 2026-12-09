import { useQueries } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { ownAddress } from "@/lib/commands";
import QueryKey from "@/lib/query-keys";
import { type TokenInfo, zAddressState } from "@/lib/schemas";
import { noteTokens } from "@/lib/wallet";

import { zPluginToken } from "@/lib/groups";
import { callWallet, callWalletAs, pluginAddress } from "@/lib/plugin";

// BALANCES KEPT BY ITS ISSUER. A token that routes reads to its issuer's
// contract keeps its balances in that contract's own tables: the token
// service has no rows of it, so it is in none of the wallet's lists and
// no list can be asked for (a list cannot be proxied). The wallet asks
// for the user's own balance by its address, which the node answers
// through the issuer; and since nothing tells it which such tokens a
// user holds, it remembers, on this device, the ones the user opened.

const key = (user: string) => `tokens.kept-by-issuer.${user}`;

const read = (user: string): number[] => {
    try {
        const ids: unknown = JSON.parse(localStorage.getItem(key(user)) ?? "[]");
        return Array.isArray(ids)
            ? ids.filter((id): id is number => Number.isInteger(id))
            : [];
    } catch {
        return [];
    }
};

const changed = new Set<() => void>();

/** Remembers that `user` looks at this token, whose issuer keeps its balances. */
export const rememberKept = (user: string, tokenId: number) => {
    if (user === "") return;
    const ids = read(user);
    if (ids.includes(tokenId)) return;
    try {
        localStorage.setItem(key(user), JSON.stringify([...ids, tokenId]));
    } catch {
        // Not remembered: the token is still reached by its address.
    }
    changed.forEach((tell) => tell());
};

export type KeptBalance = {
    token: TokenInfo;
    /** As the issuer's contract answered; undefined while or if it did not. */
    amount: string | undefined;
    failed: boolean;
};

/** The user's own balance of one token whose issuer keeps its balances. */
const fetchKept = async (user: string, tokenId: number) => {
    const token = zPluginToken
        .nullish()
        .parse(await callWallet("token", { id: tokenId }));
    if (!token) return null;
    noteTokens([token]);
    const state = zAddressState.parse(
        await callWalletAs(user, "address_at", {
            token: tokenId,
            address: pluginAddress(ownAddress(user)),
        }),
    );
    return { token, amount: state.amount };
};

/**
 * The tokens kept by their issuers that this user has opened on this
 * device, each with the user's balance as the issuer's contract says it
 * now. Asked each time: nothing tells the wallet when such a balance
 * changes.
 */
export const useIssuerKept = (user: string, also?: number): KeptBalance[] => {
    const [ids, setIds] = useState(() => read(user));
    useEffect(() => {
        const tell = () => setIds(read(user));
        tell();
        changed.add(tell);
        return () => void changed.delete(tell);
    }, [user]);
    const all = also !== undefined && !ids.includes(also) ? [...ids, also] : ids;
    const answers = useQueries({
        queries: all.map((tokenId) => ({
            queryKey: [...QueryKey.addressState(tokenId, ownAddress(user)), "kept"],
            enabled: user !== "",
            staleTime: 0,
            retry: false,
            queryFn: () => fetchKept(user, tokenId),
        })),
    });
    // (A token that no longer routes its reads is an ordinary token
    // again, and is in the wallet's own lists.)
    return answers.flatMap((answer) =>
        answer.data && (answer.data.token.proxies & 8) !== 0
            ? [
                  {
                      token: answer.data.token,
                      amount: answer.data.amount,
                      failed: false,
                  },
              ]
            : [],
    );
};

import { useEffect, useMemo, useState } from "react";

import { keptByIssuerQuery } from "@/generated/keptByIssuer.pql";
import { ownAddress } from "@/lib/commands";
import { type TokenInfo, zAddressState } from "@/lib/schemas";
import { noteTokens } from "@/lib/wallet";

import { addressVariables } from "./use-address-state";
import { tokenOfAnswer } from "./use-live-wallet";
import { useLiveQueries } from "./use-live-query";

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

/**
 * The tokens kept by their issuers that this user has opened on this
 * device, each with the user's balance as the issuer's contract says it
 * now: a live query for each, which the plugin reads again when something
 * of the user's changed (nothing tells it when such a balance changes
 * otherwise).
 */
export const useIssuerKept = (user: string, also?: number): KeptBalance[] => {
    const [ids, setIds] = useState(() => read(user));
    useEffect(() => {
        const tell = () => setIds(read(user));
        tell();
        changed.add(tell);
        return () => void changed.delete(tell);
    }, [user]);
    const all = useMemo(
        () => (also !== undefined && !ids.includes(also) ? [...ids, also] : ids),
        [ids, also],
    );
    // One live query for each: the token, and the user's own balance of
    // it by its address, which the node answers through the issuer.
    const list = useMemo(
        () => (user === "" ? [] : all.map((tokenId) => addressVariables(tokenId, ownAddress(user)))),
        [user, all],
    );
    const answers = useLiveQueries("keptByIssuer", keptByIssuerQuery, list, user, (data) => {
        if (!data.token) return null;
        const token = tokenOfAnswer(data.token);
        noteTokens([token]);
        return { token, amount: data.addressAt ? zAddressState.parse(data.addressAt).amount : undefined };
    });
    // (A token that no longer routes its reads is an ordinary token
    // again, and is in the wallet's own lists.)
    return answers.flatMap((answer) =>
        answer && (answer.token.proxies & 8) !== 0
            ? [{ token: answer.token, amount: answer.amount, failed: false }]
            : [],
    );
};

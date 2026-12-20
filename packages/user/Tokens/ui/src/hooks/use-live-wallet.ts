import { useMemo } from "react";

import { type WalletData, walletQuery } from "@/generated/wallet.pql";
import { zPluginToken } from "@/lib/groups";
import { written } from "@/lib/live";
import {
    type TokenInfo,
    type Wallet,
    zBalance,
    zHeld,
    zPendingTransfer,
} from "@/lib/schemas";
import { noteWalletTokens } from "@/lib/wallet";

import { useLiveQuery } from "./use-live-query";

/**
 * `not-live`: the node answered the wallet's query and sends no events,
 * because it sends them to as many as it allows. The wallet shown is as of
 * that answer.
 */
export type LiveStatus = "connecting" | "live" | "reconnecting" | "not-live";

export type LiveWallet = {
    /** The last wallet the view held; `null` until the first one. */
    wallet: Wallet | null;
    status: LiveStatus;
    /**
     * Why there is no wallet to show, in words, where the plugin could
     * not be started or could not read it; undefined otherwise.
     */
    error?: string;
    /** Opens the wallet's query anew: what "Try again" presses. */
    retry: () => void;
};

/** The plugin's word for how current its tables are, as the page's. */
const statusOf = (state: string): LiveStatus =>
    state === "live" || state === "silent"
        ? "live"
        : state === "snapshot"
          ? "not-live"
          : state === "starting"
            ? "connecting"
            : "reconnecting";

/** A token as a live answer has one, as the pages hold it. */
export const tokenOfAnswer = (token: unknown): TokenInfo => zPluginToken.parse(written(token));

type Read = {
    state: string;
    wallet: Wallet | null;
    /** Why a list of the wallet's could not be read (the node refused the wallet's query), in the plugin's words. */
    failed?: string;
};

/**
 * What the wallet's query answered, as the pages hold it. The lists are
 * null until the plugin's own first answer has come: there is no wallet
 * yet then, and the liveness says why.
 */
export const walletOfAnswer = (user: string, data: WalletData, block: number, failed?: string): Read => {
    // (Null only where the field failed: the wallet is then not known to be current.)
    const state = data.liveness?.state ?? "ended";
    const { balances, waiting, heldForMe, mentioned } = data;
    if (!balances || !waiting || !heldForMe || !mentioned)
        return failed === undefined ? { state, wallet: null } : { state, wallet: null, failed };
    const tokens = new Map<number, TokenInfo>();
    for (const { node } of balances.edges) tokens.set(node.token.id, tokenOfAnswer(node.token));
    for (const token of mentioned) if (!tokens.has(token.id)) tokens.set(token.id, tokenOfAnswer(token));
    return {
        state,
        wallet: {
            user,
            block,
            tokens: [...tokens.values()],
            balances: balances.edges.map(({ node }) =>
                zBalance.parse({
                    tokenId: node.token.id,
                    amount: node.amount,
                    heldForMe: node.heldForMe,
                    heldForOthers: node.heldForOthers,
                    state: node.state,
                    frozen: node.frozen,
                    accepted: node.accepted,
                }),
            ),
            pending: waiting.edges.map(({ node }) =>
                zPendingTransfer.parse({ ...node, settling: node.settling === true }),
            ),
            heldForMe: heldForMe.edges.map(({ node }) => zHeld.parse({ ...node, account: user })),
            moreBalances: balances.pageInfo.hasNextPage,
            morePending: waiting.pageInfo.hasNextPage,
            moreHeld: heldForMe.pageInfo.hasNextPage,
        },
    };
};

/**
 * The signed-in user's wallet, kept current by the wallet's CLIENT PLUGIN.
 *
 * ONE LIVE QUERY (src/queries/wallet.graphql): the first page of each of
 * the user's lists, the details of the tokens they name, and whether the
 * plugin is being kept current. The plugin holds the lists, follows the
 * chain's events itself and answers the query again when its answer
 * changed; this hook shows each answer. It listens for no event, reads
 * nothing again and keeps no timer; this page opens no socket and reaches
 * no supervisor of its own.
 *
 * Use it once (the layout does) and read the result from `useWallet`.
 */
export function useLiveWallet(user: string | null | undefined): LiveWallet {
    const live = useLiveQuery(
        "wallet",
        walletQuery,
        user ? {} : undefined,
        user ?? null,
        (data, block, failed) => walletOfAnswer(user!, data, block, failed),
    );
    const wallet = live.data?.wallet ?? null;
    // Before anything is drawn from it: tokens are named by what these
    // details carry.
    useMemo(() => {
        if (wallet) noteWalletTokens(wallet.tokens);
    }, [wallet]);
    if (!user) return { wallet: null, status: "connecting", retry: live.refetch };
    const said = live.data ? statusOf(live.data.state) : "connecting";
    return {
        wallet,
        // (Not "live" before there is a wallet to show; and what cannot
        // be had now is being tried, whatever was shown before.)
        status: live.error ? "reconnecting" : said === "live" && !wallet ? "connecting" : said,
        error: wallet ? undefined : (live.error?.message ?? live.data?.failed),
        retry: live.refetch,
    };
}

import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { z } from "zod";

import { zPluginToken } from "@/lib/groups";
import { activityChanged } from "@/lib/history-merge";
import { retryDelayMs } from "@/lib/live-socket";
import { FIRST_PAGE, callWallet, callWalletAs, walletPlugin } from "@/lib/plugin";
import { type TokenInfo, type Wallet, zTokenState } from "@/lib/schemas";
import { noteWalletTokens } from "@/lib/wallet";

import { refreshHistoryHead } from "./use-history";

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
};

// WHAT THE WALLET'S CLIENT PLUGIN ANSWERS (its records in snake case, a
// connection's own members in camel case).
const page = <T extends z.ZodTypeAny>(node: T) =>
    z.object({
        edges: z.array(z.object({ node })),
        pageInfo: z.object({ hasNextPage: z.boolean() }).passthrough(),
        block: z.number().int().default(0),
    });

const zBalances = page(
    z.object({
        token: zPluginToken,
        amount: z.string(),
        held_for_me: z.string(),
        held_for_others: z.string(),
        state: zTokenState,
        frozen: z.boolean(),
        accepted: z.boolean(),
    }),
);

const zWaiting = page(
    z.object({
        token_id: z.number().int(),
        creditor: z.string(),
        debitor: z.string(),
        amount: z.string(),
        memo: z.string(),
        tag: z.string(),
        frozen: z.boolean(),
        // (A trailing optional of the plugin's record: absent or null is no.)
        settling: z.boolean().nullish(),
    }),
);

const zHeld = page(
    z.object({
        token_id: z.number().int(),
        custodian: z.string(),
        amount: z.string(),
        kind: z.number().int(),
        tag: z.string(),
        withdrawable: z.boolean(),
        whole_only: z.boolean(),
        frozen: z.boolean(),
    }),
);

const zLiveness = z
    .object({ state: z.string(), block: z.number().int().default(0) })
    .passthrough();

/** The plugin's word for how current its tables are, as the page's. */
const statusOf = (state: string): LiveStatus =>
    state === "live" || state === "silent"
        ? "live"
        : state === "snapshot"
          ? "not-live"
          : state === "starting"
            ? "connecting"
            : "reconnecting";

/** The plugin's events after which the wallet is read again. */
const CHANGES = [
    "synced",
    "balance_changed",
    "escrow_changed",
    "token_changed",
    "answered",
];

/**
 * The signed-in user's wallet, kept current by the wallet's CLIENT PLUGIN.
 *
 * The plugin holds the user's lists and follows the chain's events itself
 * (one subscription for every view of the wallet, made by the supervisor
 * the page is given: its own on the wallet's host, the dock's under the
 * dock). This hook reads the first page of each list AS THE ACCOUNT THE
 * PAGE SHOWS and reads them again when the plugin says something of the
 * user's changed. Nothing is polled; this page opens no socket and
 * reaches no supervisor of its own.
 *
 * Use it once (the layout does) and read the result from `useWallet`.
 */
export function useLiveWallet(user: string | null | undefined): LiveWallet {
    const queryClient = useQueryClient();
    const [live, setLive] = useState<{
        user: string;
        wallet: Wallet | null;
        status: LiveStatus;
    } | null>(null);
    const shown = useRef<Wallet | null>(null);

    useEffect(() => {
        if (!user) return;
        shown.current = null;

        let disposed = false;
        let attempt = 0;
        let reading = false;
        let again = false;
        let status: LiveStatus = "connecting";
        // The plugin's count of the movements that name the user: what
        // says that history is to be read again.
        let since = 0;
        let moves = 0;
        let timer: ReturnType<typeof setTimeout> | undefined;

        const setStatus = (next: LiveStatus) => {
            status = next;
            setLive((old) => ({
                user,
                wallet: old?.user === user ? old.wallet : null,
                // (Not "live" before there is a wallet to show.)
                status: next === "live" && !shown.current ? "connecting" : next,
            }));
        };

        const show = (wallet: Wallet) => {
            const before = shown.current;
            shown.current = wallet;
            setLive({
                user,
                wallet,
                status: status === "connecting" ? "live" : status,
            });
            // New history is read when, and only when, something moved
            // that history records.
            if (before && activityChanged(before, wallet)) {
                void refreshHistoryHead(queryClient, user, wallet.block);
            }
        };

        /** The details of tokens the lists mention and the balances do not carry. */
        const others = async (
            ids: readonly number[],
            known: Map<number, TokenInfo>,
        ) => {
            await Promise.all(
                [...new Set(ids)]
                    .filter((id) => !known.has(id))
                    .map(async (id) => {
                        const token = zPluginToken
                            .nullish()
                            .parse(await callWallet("token", { id }));
                        if (token) known.set(id, token);
                    }),
            );
        };

        const readOnce = async (): Promise<Wallet> => {
            const [balances, waiting, held] = await Promise.all([
                callWalletAs(user, "balances", { page: FIRST_PAGE }).then((a) => zBalances.parse(a)),
                callWalletAs(user, "waiting", { page: FIRST_PAGE }).then((a) => zWaiting.parse(a)),
                callWalletAs(user, "held_for_me", { page: FIRST_PAGE }).then((a) => zHeld.parse(a)),
            ]);
            const tokens = new Map<number, TokenInfo>(
                balances.edges.map(({ node }) => [node.token.id, node.token]),
            );
            await others(
                [
                    ...waiting.edges.map(({ node }) => node.token_id),
                    ...held.edges.map(({ node }) => node.token_id),
                ],
                tokens,
            );
            return {
                user,
                block: Math.max(balances.block, waiting.block, held.block),
                since,
                moves,
                tokens: [...tokens.values()],
                balances: balances.edges.map(({ node }) => ({
                    tokenId: node.token.id,
                    amount: node.amount,
                    heldForMe: node.held_for_me,
                    heldForOthers: node.held_for_others,
                    state: node.state,
                    frozen: node.frozen,
                    accepted: node.accepted,
                })),
                pending: waiting.edges.map(({ node }) => ({
                    tokenId: node.token_id,
                    creditor: node.creditor,
                    debitor: node.debitor,
                    amount: node.amount,
                    memo: node.memo,
                    tag: node.tag,
                    frozen: node.frozen,
                    settling: node.settling === true,
                })),
                heldForMe: held.edges.map(({ node }) => ({
                    custodian: node.custodian,
                    account: user,
                    tokenId: node.token_id,
                    amount: node.amount,
                    kind: node.kind,
                    tag: node.tag,
                    withdrawable: node.withdrawable,
                    wholeOnly: node.whole_only,
                    frozen: node.frozen,
                })),
                moreBalances: balances.pageInfo.hasNextPage,
                morePending: waiting.pageInfo.hasNextPage,
                moreHeld: held.pageInfo.hasNextPage,
            };
        };

        // One read at a time; a change heard during a read is one more
        // read after it, not a second one beside it.
        const read = async () => {
            if (disposed) return;
            if (reading) {
                again = true;
                return;
            }
            reading = true;
            clearTimeout(timer);
            try {
                do {
                    again = false;
                    const wallet = await readOnce();
                    if (disposed) return;
                    // Before anything is drawn from it: tokens are named
                    // by what these details carry.
                    noteWalletTokens(wallet.tokens);
                    attempt = 0;
                    show(wallet);
                } while (again);
            } catch (error) {
                // A wallet that cannot be read is tried again, and the
                // reason is in the console for whoever looks: the page
                // itself only says that it is trying.
                console.warn("The wallet could not be read:", error);
                if (disposed) return;
                setStatus("reconnecting");
                timer = setTimeout(() => void read(), retryDelayMs(attempt++));
            } finally {
                reading = false;
            }
        };

        const hear = (state: unknown) => {
            const said = zLiveness.safeParse(state);
            if (!said.success || disposed) return;
            const next = statusOf(said.data.state);
            if (next !== status) setStatus(next);
        };

        setStatus("connecting");
        let stops: (() => void)[] = [];
        try {
            const plugin = walletPlugin();
            stops = [
                ...CHANGES.map((event) => plugin.on(event, () => void read())),
                plugin.on("history_changed", (args) => {
                    const said = z
                        .object({ since: z.number(), moves: z.number() })
                        .safeParse(args);
                    if (said.success) ({ since, moves } = said.data);
                    void read();
                }),
                plugin.on("stale", () => {
                    if (!disposed) setStatus("reconnecting");
                }),
                plugin.on("liveness_changed", (args) =>
                    hear((args as { liveness?: unknown }).liveness),
                ),
            ];
        } catch (error) {
            console.warn("The wallet's events are not listened to:", error);
        }
        void callWalletAs(user, "liveness")
            .then(hear)
            .catch(() => undefined);
        void read();

        return () => {
            disposed = true;
            clearTimeout(timer);
            stops.forEach((stop) => stop());
        };
    }, [user, queryClient]);

    if (!user || live?.user !== user) {
        return { wallet: null, status: "connecting" };
    }
    return { wallet: live.wallet, status: live.status };
}

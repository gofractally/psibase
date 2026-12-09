import { thisApp } from "@/lib/host";
import type { Fuel, Wallet } from "@/lib/schemas";

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo } from "react";

import { account, clientPlugin } from "@psibase/common-lib";

import { figuresOf, fuelSaid, zForm, zGroups, type Draft } from "@/lib/groups";
import QueryKey from "@/lib/query-keys";

// WHAT THE WALLET'S CLIENT PLUGIN ANSWERS, DISPLAY-READY: one token's
// balances in three groups (`groups`), the three figures of each token of
// the list (`figures`), and what a row's action asks (`form`). The same
// answers the terminal view draws (Tokens/cli-view). Each is asked AS
// THE ACCOUNT THE PAGE SHOWS (`account.callAs`): a page drawn for one
// account is never answered with another's.

/** The wallet's own app: this page's host names it. */
const wallet = () => thisApp();

const FIRST = { first: 100, after: null, last: null, before: null };

/**
 * What changes when something of the user's did, as the live wallet
 * holds it: an amount, a payment that waits, a freeze. A read that is
 * made at a block is made again when this changes.
 */
export const useWalletStamp = (live: Wallet) =>
    useMemo(
        () =>
            JSON.stringify([
                live.since,
                live.moves,
                live.balances.map((b) => [b.tokenId, b.amount, b.state, b.frozen]),
                live.pending.map((p) => [p.tag, p.frozen]),
                live.heldForMe.map((h) => [h.custodian, h.kind, h.tag, h.amount, h.frozen]),
            ]),
        [live],
    );

/** The plugin's events that say a balance or an escrow changed. */
const CHANGES = ["balance_changed", "escrow_changed", "token_changed"];

/**
 * Reads again what the plugin answered under `key` when the plugin says
 * that something of the user's changed. (The plugin keeps its own tables
 * current; the page's live wallet may hear of the same block a moment
 * before or after, so both are listened to.)
 */
const useReadAgainOnChange = (key: readonly unknown[], enabled: boolean) => {
    const client = useQueryClient();
    const name = JSON.stringify(key);
    useEffect(() => {
        if (!enabled) return;
        let stops: (() => void)[] = [];
        try {
            const plugin = clientPlugin<
                Record<string, { args: object; result: unknown }>,
                Record<string, object>
            >();
            stops = CHANGES.map((event) =>
                plugin.on(event, () => {
                    void client.invalidateQueries({ queryKey: JSON.parse(name) });
                }),
            );
        } catch (error) {
            // No such frame (a test, an older host): the stamp still reads again.
            console.warn("The wallet's events are not listened to:", error);
        }
        return () => stops.forEach((stop) => stop());
    }, [client, name, enabled]);
};

/**
 * One token's balances in three groups, as the plugin answers them: read
 * at a block, and again when the live wallet or the plugin says something
 * changed, and after each command given here (`again` of the caller:
 * invalidate `QueryKey.groups`). `rows`: how many rows of each of the
 * token's two lists are read (more, when the user asks for more).
 */
export const useGroups = (
    user: string,
    tokenId: number | undefined,
    fuel: Fuel | undefined,
    stamp: string,
    rows: number,
) => {
    const said = fuelSaid(fuel);
    useReadAgainOnChange(QueryKey.groups(user, tokenId ?? 0), tokenId !== undefined);
    return useQuery({
        queryKey: [...QueryKey.groups(user, tokenId ?? 0), rows, said, stamp],
        enabled: tokenId !== undefined && user !== "",
        staleTime: 0,
        retry: 1,
        refetchOnWindowFocus: false,
        // What was shown stays until the new answer is here.
        placeholderData: (previous, query) =>
            query?.queryKey[2] === tokenId ? previous : undefined,
        queryFn: async () => {
            try {
                return zGroups.parse(
                    await account.callAs(user, wallet(), "groups", {
                        token: tokenId,
                        fuel: said,
                        rows,
                    }),
                );
            } catch (error) {
                console.error("A token's balances could not be read:", error);
                throw error;
            }
        },
    });
};

/**
 * The user's tokens, each with the three figures of its groups: from the
 * plugin's own tables, which its events keep current.
 */
export const useFigures = (
    user: string | null | undefined,
    fuel: Fuel | undefined,
    stamp: string,
) => {
    const said = fuelSaid(fuel);
    useReadAgainOnChange(QueryKey.figures(user), !!user);
    return useQuery({
        queryKey: [...QueryKey.figures(user), said, stamp],
        enabled: !!user,
        staleTime: 0,
        retry: 1,
        refetchOnWindowFocus: false,
        placeholderData: (previous) => previous,
        queryFn: async () => {
            try {
                return figuresOf(
                    await account.callAs(user!, wallet(), "figures", {
                        fuel: said,
                        page: FIRST,
                    }),
                );
            } catch (error) {
                console.error("The wallet's tokens could not be listed:", error);
                throw error;
            }
        },
    });
};

/** What a row's action asks, as the plugin says it for the draft as it stands. */
export const askForm = async (user: string, draft: Draft) =>
    zForm.parse(await account.callAs(user, wallet(), "form", { draft }));

/**
 * The address of the wallet's own page for a draft, where it has one: a
 * keeper's deposit or withdrawal ("/deposit?custodian=…"), as the plugin
 * writes it (`link_to`).
 */
export const linkTo = async (user: string, draft: Draft): Promise<string> => {
    const to: unknown = await account.callAs(user, wallet(), "link_to", { draft });
    if (typeof to !== "string" || !to.startsWith("/"))
        throw new Error("The wallet gave no page for it.");
    return to;
};

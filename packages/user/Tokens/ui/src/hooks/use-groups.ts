import { thisApp } from "@/lib/host";

import { account } from "@psibase/common-lib";

import { type FiguresData, figuresQuery } from "@/generated/figures.pql";
import { groupsQuery } from "@/generated/groups.pql";
import { figuresOf, zForm, zGroups, type Draft } from "@/lib/groups";
import { written } from "@/lib/live";

import { useLiveQuery } from "./use-live-query";

// WHAT THE WALLET'S CLIENT PLUGIN ANSWERS, DISPLAY-READY: one token's
// balances in three groups (`groups`), the three figures of each token of
// the list (`figures`), and what a row's action asks (`form`). The same
// answers the terminal view draws (Tokens/cli-view). `groups` and
// `figures` are LIVE QUERIES (src/queries): each is answered again by the
// plugin when its answer changed, and nothing here reads again. An answer
// for another account than the page shows is shown to nobody (lib/live.ts).

/** The wallet's own app: this page's host names it. */
const wallet = () => thisApp();

/**
 * One token's balances in three groups, as the plugin answers them, kept
 * current by the plugin. `rows`: how many rows of each of the token's two
 * lists are read (more, when the user asks for more).
 */
export const useGroups = (user: string, tokenId: number | undefined, rows: number) =>
    useLiveQuery(
        "groups",
        groupsQuery,
        tokenId !== undefined && user !== "" ? { token: tokenId, rows } : undefined,
        user,
        (data, block) =>
            data.groups ? zGroups.parse({ ...(written(data.groups) as object), block }) : undefined,
        // (More rows of the same token: what is shown stays meanwhile.)
        `groups ${tokenId}`,
    );

/**
 * The user's tokens, each with the three figures of its groups: from the
 * plugin's own tables, which its events keep current.
 */
export const useFigures = (user: string | null | undefined) =>
    useLiveQuery("figures", figuresQuery, user ? {} : undefined, user ?? null, (data) =>
        data.figures ? figuresOfAnswer(data.figures) : undefined,
    );

/**
 * The list a live answer has, as the page holds it: each row is the
 * plugin's record (read as the plugin writes one); the list's own members
 * are a connection's, named as GraphQL names them.
 */
export const figuresOfAnswer = (figures: NonNullable<FiguresData["figures"]>) =>
    figuresOf({
        edges: figures.edges.map((edge) => ({ node: written(edge.node) })),
        pageInfo: figures.pageInfo,
    });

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

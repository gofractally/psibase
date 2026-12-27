import { zFigure, zPluginToken } from "./groups";

import { z } from "zod";

// THE PERSON'S OWN LIST OF THEIR TOKENS, as the wallet's client plugin
// answers it (`tokenList`, gofractally/psibase#2848): in the order the
// person put them in, each under the name they gave it, grouped by issuer
// where they asked for that. The order, the names and the groups are the
// plugin's, kept on this device by the plugin (in its kept tables, never
// in this page's own storage); the page draws the answer and hands back
// what the person asks (hooks/use-token-list.ts). It has no order, no
// name and no rule of its own.

/** A token as the list shows it: the plugin's `ListedToken`. */
export const zListedToken = z.object({
    token: zPluginToken,
    /** Its unique name: always shown, beside `own_name` where there is one. */
    token_name: z.string(),
    /** The person's own name for it; empty: none. */
    own_name: z.string(),
    /**
     * What its issuer calls it, and what its issuer says it is: the
     * issuer's words, shown beside the unique name and never in its
     * place (components/issuer-words.tsx). Empty: none, or the person
     * neither accepted the token nor issues it.
     */
    display_name: z.string(),
    description: z.string(),
    route: z.string(),
    /** Only what is not zero: the plugin leaves the rest out. */
    figures: z.array(zFigure),
    waiting: z.boolean(),
    to_claim: z.string(),
    status: z.string(),
    names: z.array(z.string()),
});
export type ListedToken = z.infer<typeof zListedToken>;

const zTokenGroup = z.object({
    /** The issuer whose tokens these are; empty: the list is not grouped. */
    issuer: z.string(),
    folded: z.boolean(),
    tokens: z.array(zListedToken),
});
export type TokenGroup = z.infer<typeof zTokenGroup>;

/** The plugin's `TokenList`. */
export const zTokenList = z.object({
    groups: z.array(zTokenGroup),
    by_issuer: z.boolean(),
    searchable: z.boolean(),
    more: z.boolean(),
    no_match: z.string(),
    /** Only what a search found: every group open, and no fold offered. */
    searched: z.boolean(),
});
export type TokenList = z.infer<typeof zTokenList>;

/** Every token of the list, in the list's order. */
export const tokensOf = (list: TokenList): ListedToken[] =>
    list.groups.flatMap((group) => group.tokens);

/**
 * The token a wide window shows beside the list before one is chosen:
 * the first that is drawn (the first of a group that is not folded away);
 * every group folded: the first of the list.
 */
export const firstShown = (list: TokenList): ListedToken | undefined =>
    list.groups.find((group) => !group.folded && group.tokens.length > 0)?.tokens[0] ??
    tokensOf(list)[0];

/**
 * The most characters of a person's own name for a token: what the field
 * lets them type. (The rule is the plugin's, `own_list::NAME_MAX`: it
 * refuses a longer name in its own words.)
 */
export const OWN_NAME_MAX = 24;

/**
 * WHERE A ROW IS WHILE IT IS DRAGGED: `ids` (the rows of one list, in the
 * order shown) with `id` moved to where `over` is. Nothing of the list is
 * changed by it: it is what the page draws until the row is let go, when
 * the plugin is asked for the one move it came to (`moveOf`).
 */
export const draggedTo = (ids: readonly number[], id: number, over: number): number[] => {
    const from = ids.indexOf(id);
    const to = ids.indexOf(over);
    if (from < 0 || to < 0 || from === to) return [...ids];
    const next = ids.filter((x) => x !== id);
    next.splice(to, 0, id);
    return next;
};

/**
 * The one move that puts `id` where it is in `ids`: just after the row
 * before it, or just before the row after it where it is first. Nothing:
 * `id` is alone, or not there.
 */
export const moveOf = (
    ids: readonly number[],
    id: number,
): { beside: number; after: boolean } | undefined => {
    const at = ids.indexOf(id);
    if (at < 0 || ids.length < 2) return undefined;
    return at === 0
        ? { beside: ids[1], after: false }
        : { beside: ids[at - 1], after: true };
};

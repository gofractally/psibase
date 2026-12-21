// ONE TOKEN'S BALANCES IN THREE GROUPS, and the three figures of a token
// in the list (gofractally/psibase#2404), AS THE WALLET'S CLIENT PLUGIN
// ANSWERS THEM (Tokens/client-plugin: `groups`, `figures`, `form`,
// `place`). The grouping, a row's name, what its terms let the user do and
// who may move it otherwise are the plugin's, the same in the terminal
// view; this page draws the records and hands a row's draft back. Nothing
// here computes a word or an amount.
import { type Fuel, type TokenInfo, zIcon, zTag } from "./schemas";

import { z } from "zod";

/** A token as the client plugin writes one (its members in snake case). */
export const zPluginToken = z
    .object({
        id: z.number().int(),
        precision: z.number().int(),
        name: z.string().default(""),
        label: z.string().default(""),
        issuer: z.string(),
        unrecallable: z.boolean(),
        unfreezable: z.boolean(),
        approves_holders: z.boolean(),
        open_to_all: z.boolean(),
        issuer_sees_all: z.boolean(),
        keeps_history: z.boolean(),
        uncancellable: z.boolean(),
        proxies: z.number().int(),
        may_proxy: z.number().int(),
        cancelled: z.number().int(),
        issued: z.string(),
        retired: z.string(),
        max_issued: z.string(),
        icon: zIcon,
    })
    .transform(
        (t): TokenInfo => ({
            id: t.id,
            precision: t.precision,
            name: t.name,
            label: t.label,
            issuer: t.issuer,
            unrecallable: t.unrecallable,
            unfreezable: t.unfreezable,
            approvesHolders: t.approves_holders,
            openToAll: t.open_to_all,
            issuerSeesAll: t.issuer_sees_all,
            keepsHistory: t.keeps_history,
            uncancellable: t.uncancellable,
            proxies: t.proxies,
            mayProxy: t.may_proxy,
            cancelled: t.cancelled,
            issued: t.issued,
            retired: t.retired,
            maxIssued: t.max_issued,
            icon: t.icon,
        }),
    );

const zAddress = z.object({
    trustee: z.string(),
    beneficiary: z.string(),
    kind: z.number().int(),
    tag: zTag,
    name: z.string(),
});

/**
 * What does a row's action: the plugin's own record, handed back to it as
 * it came (`form`, `place`) with what the user typed written into the
 * members a form's fields name. The page reads `kind` and `option` only
 * to know what was done afterwards.
 */
const zDraft = z.object({ kind: z.string(), option: z.string() }).passthrough();
export type Draft = z.infer<typeof zDraft>;

const zRowAction = z.object({
    label: z.string(),
    primary: z.boolean(),
    /** Something is asked first: `form(draft)` says what. */
    form: z.boolean(),
    draft: zDraft,
});
export type RowAction = z.infer<typeof zRowAction>;

const zMark = z.object({ text: z.string(), tone: z.string() });

const zGroupRow = z.object({
    address: zAddress,
    key: z.string(),
    /** balance, sub, waiting, fuel or holding. */
    what: z.string(),
    /** The other account of the address; empty under the user's own. */
    party: z.string(),
    name: z.string(),
    memo: z.string(),
    amount: z.string(),
    figure: z.string(),
    note: z.string(),
    detail: z.array(z.string()),
    marks: z.array(zMark),
    actions: z.array(zRowAction),
    more: z.array(zRowAction),
    names: z.array(z.string()),
});
export type GroupRow = z.infer<typeof zGroupRow>;

const zGroup = z.object({
    /** yours, held-for-you or held-by-you. */
    id: z.string(),
    heading: z.string(),
    role: z.string(),
    party_heading: z.string(),
    name_heading: z.string(),
    amount_heading: z.string(),
    total: z.string(),
    total_note: z.string(),
    empty: z.string(),
    rows: z.array(zGroupRow),
});
export type Group = z.infer<typeof zGroup>;

export const zGroups = z.object({
    token: zPluginToken,
    token_name: z.string(),
    title: z.string(),
    accepted: z.boolean(),
    refused: z.boolean(),
    balance: zGroupRow,
    yours: zGroup,
    held_for_you: zGroup,
    held_by_you: zGroup,
    to_claim: z.string(),
    notes: z.array(z.string()),
    more: z.string(),
    block: z.number().int(),
    names: z.array(z.string()),
});
export type Groups = z.infer<typeof zGroups>;

export const zFigure = z.object({
    id: z.string(),
    label: z.string(),
    figure: z.string(),
    zero: z.boolean(),
});

const zTokenFigures = z.object({
    token: zPluginToken,
    token_name: z.string(),
    route: z.string(),
    figures: z.array(zFigure),
    waiting: z.boolean(),
    to_claim: z.string(),
    status: z.string(),
    names: z.array(z.string()),
});
export type TokenFigures = z.infer<typeof zTokenFigures>;

// (A connection's own members are written in camel case, as GraphQL
// writes them; the records in it as the plugin's are.)
const zFiguresPage = z.object({
    edges: z.array(z.object({ node: zTokenFigures })),
    pageInfo: z.object({ hasNextPage: z.boolean() }).passthrough(),
});

/** What the plugin answered `figures`: the rows, and whether there are more. */
export const figuresOf = (answer: unknown) => {
    const page = zFiguresPage.parse(answer);
    return {
        rows: page.edges.map((edge) => edge.node),
        more: page.pageInfo.hasNextPage,
    };
};

const zField = z.object({
    name: z.string(),
    label: z.string(),
    unit: z.string(),
    value: z.string(),
    placeholder: z.string(),
    problem: z.string(),
    optional: z.boolean(),
    fixed: z.boolean().nullish(),
});
export type Field = z.infer<typeof zField>;

/** What a command asks, as the plugin lays it out (`form(draft)`). */
export const zForm = z.object({
    kind: z.string(),
    title: z.string(),
    fields: z.array(zField),
    note: z.string(),
    caution: z.string(),
    problem: z.string(),
    action: z.string(),
    doing: z.string(),
    done: z.string(),
    failed: z.string(),
    ready: z.boolean(),
    draft: zDraft,
    names: z.array(z.string()),
});
export type Form = z.infer<typeof zForm>;

/** What a command did, in the plugin's words. */
export const zReceipt = z
    .object({
        block: z.number().int().nullish(),
        text: z.string().nullish(),
    })
    .passthrough();

/**
 * What the billing service's plugin told this page of the user's fuel, as
 * the wallet's plugin takes it: it words the fuel row from it and asks
 * nobody. Nothing, where the billing service said nothing.
 */
export const fuelSaid = (fuel: Fuel | undefined) =>
    fuel
        ? { token: fuel.token, credit: fuel.credit, waiting: fuel.waiting }
        : null;

/**
 * The fields of a form in which a NAME is typed: a token's or a
 * sub-account's name (`name`, and `other`: the second of two
 * sub-accounts) and a tag (a number, or at a person's own sub-account
 * its name). A name has no capitals, and the plugin reads what is typed in lower case; so it is shown in
 * lower case as it is typed, and a person sees the name that will be
 * stored. Whether it is a name is still the plugin's to say (the field's
 * `problem`): the page has no rule of its own.
 */
const NAMES = new Set(["name", "other", "tag"]);

/** A draft with what the user typed into a form's field (`Draft::set`). */
export const withTyped = (draft: Draft, field: string, value: string): Draft => {
    // The members a field's name goes to are the name itself, but for
    // the token and a keeper's type, which are typed as text.
    const member =
        field === "token" ? "token_text" : field === "type" ? "type_text" : field;
    return { ...draft, [member]: NAMES.has(field) ? value.toLowerCase() : value };
};

/** Every row of a token's groups, the user's own balance first. */
export const rowsOf = (groups: Groups): GroupRow[] => [
    ...(groups.yours.rows.length === 0 ? [groups.balance] : groups.yours.rows),
    ...groups.held_for_you.rows,
    ...groups.held_by_you.rows,
];

/**
 * The pieces of one of the plugin's sentences: plain text, and the
 * accounts it wrote `@name` (those the record lists, and no others: a
 * memo is never passed here).
 */
export const piecesOf = (
    text: string,
    names: readonly string[],
): { text: string; name: boolean }[] => {
    const pieces: { text: string; name: boolean }[] = [];
    let rest = text;
    while (rest !== "") {
        let found: { at: number; name: string } | undefined;
        let from = 0;
        while (found === undefined) {
            const at = rest.indexOf("@", from);
            if (at < 0) break;
            const after = rest.slice(at + 1);
            const name = names
                .filter((n) => after.startsWith(n) && !/^[a-z0-9]/.test(after.slice(n.length)))
                .sort((a, b) => b.length - a.length)[0];
            if (name !== undefined) found = { at, name };
            from = at + 1;
        }
        if (found === undefined) {
            pieces.push({ text: rest, name: false });
            break;
        }
        if (found.at > 0) pieces.push({ text: rest.slice(0, found.at), name: false });
        pieces.push({ text: `@${found.name}`, name: true });
        rest = rest.slice(found.at + 1 + found.name.length);
    }
    return pieces;
};

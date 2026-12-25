import { tokenWordsQuery } from "@/generated/tokenWords.pql";

import { useLiveQuery } from "./use-live-query";

import { z } from "zod";

// WHAT A TOKEN'S ISSUER SAYS OF IT is the wallet's client plugin's to
// have: a LIVE QUERY (src/queries/tokenWords.graphql), answered at once
// from what the plugin holds and again when the node has answered or the
// issuer says something else. The page decides nothing about whose words
// are read (the plugin's rule: a token the person accepted, or issues):
// it names the tokens it shows.

/** The plugin's `TokenWords`: both empty where nothing is shown. */
export const zTokenWords = z.object({
    token: z.number(),
    displayName: z.string(),
    description: z.string(),
});
export type TokenWords = z.infer<typeof zTokenWords>;

const zWords = z.array(zTokenWords);

/** What the issuer of one token says of it; undefined: not answered, or not asked. */
export const useTokenWords = (
    user: string | null | undefined,
    tokenId: number | undefined,
): TokenWords | undefined =>
    useLiveQuery(
        "tokenWords",
        tokenWordsQuery,
        user && tokenId !== undefined ? { tokens: [tokenId] } : undefined,
        user ?? null,
        (data): TokenWords[] | undefined =>
            data.tokenWords ? zWords.parse(data.tokenWords) : undefined,
    ).data?.[0];

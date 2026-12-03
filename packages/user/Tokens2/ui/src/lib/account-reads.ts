// Lists the page keeps PER ACCOUNT beside the store: a history, the tokens
// the user owns. Each is kept under its account's name, and the plugin
// answers for whoever its host runs as NOW. The account can change in
// this tab without a reload, and the pages of the account that was stay
// on screen for a moment after it did. So nothing here is read for an
// account unless the store's wallet is that account's, and nothing read
// is kept unless it still is when the answer comes: an answer for
// another account is never kept under this one's name.
import type { QueryClient, QueryKey } from "@tanstack/react-query";

import { mergeHead } from "./history-merge";

/** Whose wallet the plugin answers for now (the store). */
export type Who = { user: () => string | undefined };

/** The read was not made, or its answer not kept: the wallet is not this account's. */
export class NotThisAccount extends Error {
    constructor(user: string) {
        super(`the wallet is no longer open as ${user}`);
        this.name = "NotThisAccount";
    }
}

/**
 * Reads for `user`: only while the wallet is theirs, checked before the
 * read and again when its answer has come.
 */
export async function readAs<T>(
    who: Who,
    user: string,
    read: () => Promise<T>,
): Promise<T> {
    if (who.user() !== user) throw new NotThisAccount(user);
    const got = await read();
    if (who.user() !== user) throw new NotThisAccount(user);
    return got;
}

/** Never retried: it is not a failure of the read. */
export const retryUnlessAnother = (failures: number, error: unknown) =>
    !(error instanceof NotThisAccount) && failures < 3;

type Page = { items: { cursor: string }[]; next: string };
type Pages<P> = { pages: P[]; pageParams: string[] };

/**
 * What a history list does when the plugin says the history has new
 * entries: reads the first page again and puts what is new in front of
 * what is shown. It never makes a list: one that is not there (not read
 * yet, or gone with the page that showed it) has its own first read.
 */
export const headReader = <P extends Page>(
    who: Who,
    queryClient: QueryClient,
    key: QueryKey,
    user: string,
    readFirst: () => Promise<P>,
) => {
    let turn = 0;
    return async () => {
        if (who.user() !== user) return;
        // Not read yet: its own first read has what is new.
        if (queryClient.getQueryData(key) === undefined) return;
        const mine = ++turn;
        try {
            const fresh = await readAs(who, user, readFirst);
            if (mine !== turn) return;
            queryClient.setQueryData<Pages<P>>(key, (old) =>
                old ? mergeHead(old, fresh) : old,
            );
        } catch (error) {
            if (error instanceof NotThisAccount) return;
            // The list stays as it is; the next change reads again.
            console.warn("The history could not be read again:", error);
        }
    };
};

/**
 * What the list of owned tokens does when the plugin says they changed:
 * it is read again, if the wallet is still that account's.
 */
export const ownedReader =
    (who: Who, queryClient: QueryClient, key: QueryKey, user: string) => () => {
        if (who.user() !== user) return;
        void queryClient.invalidateQueries({ queryKey: key });
    };

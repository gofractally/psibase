import type { PqlTypedQuery } from "psio/pql-runtime";

import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import { type Live, watchLive } from "@/lib/live";

/**
 * What a component holds of one live query: the members a page reads of a
 * read (`data`, `error`, `isPending`, ...), which is what the pages read
 * before their reads were live queries. `refetch` opens the query anew: it
 * is what a "Try again" button presses, and nothing calls it by itself.
 */
export type LiveQuery<T> = {
    data: T | undefined;
    error: Error | null;
    /** No answer yet, and no failure. */
    isPending: boolean;
    isLoading: boolean;
    isError: boolean;
    isSuccess: boolean;
    /** What is shown is an earlier query's answer (see `view`); otherwise never: a live query's answers come by themselves. */
    isFetching: boolean;
    isPlaceholderData: boolean;
    /** The block the answer is as of. */
    block: number;
    /** Changes by others arrive by themselves (the node sends the plugin its events). */
    followed: boolean;
    refetch: () => void;
};

const IDLE: Live<never> = { data: undefined, error: undefined, block: 0, followed: false };

/**
 * One live query of the wallet's client plugin, for as long as the
 * component is shown: `query` prepared at build (src/queries), with these
 * `variables`, for `user` (null: what is public). `pick` takes what the
 * component shows out of the answer's data and checks it; undefined: the
 * answer does not have it (yet). It is also given why a field of the
 * answer failed, if one did (that field is null in the data), for a
 * component that shows the rest. `variables` undefined: nothing is asked.
 *
 * What was shown stays while a later answer cannot be shown (the plugin
 * is being started again, a field failed): `error` then says why beside
 * it, and the component decides what to do with both.
 */
export function useLiveQuery<V extends object, D, T>(
    name: string,
    query: PqlTypedQuery<V, D>,
    variables: V | undefined,
    user: string | null,
    pick: (data: D, block: number, failed: string | undefined) => T | undefined,
    /**
     * What the component shows, where several queries in turn show the
     * same thing (a list read with more rows): what was shown stays until
     * the next query's answer is here, and `isFetching` says so meanwhile.
     */
    view: string = name,
): LiveQuery<T> {
    const key = variables === undefined ? undefined : JSON.stringify([name, user, variables], (_, v: unknown) => (typeof v === "bigint" ? `${v}n` : v));
    const held = useRef<{ key: string | undefined; watch?: ReturnType<typeof watchLive<V, D>> }>({ key: undefined });
    const picker = useRef(pick);
    picker.current = pick;

    const subscribe = useCallback(
        (tell: () => void) => {
            if (key === undefined || variables === undefined) {
                held.current = { key };
                return () => {};
            }
            const watch = watchLive(name, query, variables, user, tell);
            held.current = { key, watch };
            return () => {
                watch.stop();
                if (held.current.watch === watch) held.current = { key: undefined };
            };
        },
        // (`key` says the query, its variables and the account.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [key],
    );
    const live = useSyncExternalStore(
        subscribe,
        () => (held.current.key === key && held.current.watch ? held.current.watch.read() : IDLE),
        // (Drawn without a browser: nothing is open, nothing is answered.)
        () => IDLE,
    );

    // What the component shows of the answer, and what it last showed for
    // this query (kept while an answer that came later cannot be shown).
    const last = useRef<{ view: string; key: string | undefined; value: unknown }>({ view, key: undefined, value: undefined });
    const shown = useMemo(() => {
        if (live.data === undefined) return { value: undefined as T | undefined, error: live.error };
        try {
            return { value: picker.current(live.data, live.block, live.error), error: live.error };
        } catch (e) {
            console.error(`The wallet's answer to ${name} could not be read:`, e);
            return { value: undefined as T | undefined, error: "The wallet's answer could not be read." };
        }
    }, [live, name]);
    const sameView = last.current.view === view && variables !== undefined && view !== name;
    if (last.current.key !== key && !sameView) last.current = { view, key, value: undefined };
    if (shown.value !== undefined) last.current = { view, key, value: shown.value };
    const data = shown.value !== undefined ? shown.value : (last.current.value as T | undefined);
    // (What is shown is an earlier query's answer: this one's is on its way.)
    const earlier = data !== undefined && last.current.key !== key;

    const refetch = useCallback(() => held.current.watch?.retry(), []);
    // (A failure beside something still shown is said by `error`; `isError`
    // is that there is nothing to show but the failure.)
    const failed = shown.value === undefined && shown.error !== undefined;
    return {
        data,
        error: failed ? new Error(shown.error) : null,
        isPending: data === undefined && !failed,
        isLoading: key !== undefined && data === undefined && !failed,
        isError: failed && data === undefined,
        isSuccess: data !== undefined,
        isFetching: earlier,
        isPlaceholderData: false,
        block: live.block,
        followed: live.followed,
        refetch,
    };
}

/**
 * Several live queries of one kind, one for each of `list` (the same query
 * with other variables): what each answered, in the list's order;
 * undefined where there is no answer that can be shown (yet). For a list
 * whose length is the user's (a hook is called a fixed number of times).
 */
export function useLiveQueries<V extends object, D, T>(
    name: string,
    query: PqlTypedQuery<V, D>,
    list: readonly V[],
    user: string | null,
    pick: (data: D, block: number) => T | undefined,
): (T | undefined)[] {
    const key = JSON.stringify([name, user, list], (_, v: unknown) => (typeof v === "bigint" ? `${v}n` : v));
    const watches = useRef<ReturnType<typeof watchLive<V, D>>[]>([]);
    const [, setTold] = useState(0);
    useEffect(() => {
        const tell = () => setTold((n) => n + 1);
        const opened = list.map((variables) => watchLive(name, query, variables, user, tell));
        watches.current = opened;
        tell();
        return () => {
            opened.forEach((watch) => watch.stop());
            if (watches.current === opened) watches.current = [];
        };
        // (`key` says the query, every one's variables and the account.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [key]);
    return list.map((_, i) => {
        const live = watches.current[i]?.read();
        if (!live || live.data === undefined) return undefined;
        try {
            return pick(live.data, live.block);
        } catch (e) {
            console.error(`The wallet's answer to ${name} could not be read:`, e);
            return undefined;
        }
    });
}

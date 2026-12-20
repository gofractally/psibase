import type { PqlTypedQuery } from "psio/pql-runtime";

import { useCallback, useRef, useSyncExternalStore } from "react";

import { LINGER_MS, type Live, watchLive } from "@/lib/live";
import type { LivePlugin } from "@/lib/bridge-plugin";

const IDLE: Live<never> = { data: undefined, error: undefined, block: 0, followed: false };

/** What a component holds of one live query. `retry` opens the query anew: it is what "Try again" and "read again" press, and nothing calls it by itself. */
export type LiveQuery<D> = Live<D> & { retry: () => void };

/**
 * One live query of this app's client plugin, for as long as the component
 * is shown: `query` prepared at build (src/queries), with these
 * `variables`, for `user` (null: what is anybody's to see). `variables`
 * undefined, or no `plugin`: nothing is asked.
 */
export function useLiveQuery<V extends object, D>(
    plugin: LivePlugin | undefined,
    name: string,
    query: PqlTypedQuery<V, D>,
    variables: V | undefined,
    user: string | null,
    linger: number = LINGER_MS,
): LiveQuery<D> {
    const key = variables === undefined || plugin === undefined ? undefined : JSON.stringify([name, user, variables], (_, v: unknown) => (typeof v === "bigint" ? `${v}n` : v));
    const held = useRef<{ key: string | undefined; watch?: ReturnType<typeof watchLive<V, D>> }>({ key: undefined });
    const subscribe = useCallback(
        (tell: () => void) => {
            if (key === undefined || variables === undefined || plugin === undefined) {
                held.current = { key };
                return () => {};
            }
            const watch = watchLive(plugin, name, query, variables, user, tell, linger);
            held.current = { key, watch };
            return () => {
                watch.stop();
                if (held.current.watch === watch) held.current = { key: undefined };
            };
        },
        // (`key` says the query, its variables and the account.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [plugin, key],
    );
    const live = useSyncExternalStore(
        subscribe,
        () => (held.current.key === key && held.current.watch ? held.current.watch.read() : IDLE),
        () => IDLE,
    );
    const retry = useCallback(() => held.current.watch?.retry(), []);
    return { ...live, retry };
}

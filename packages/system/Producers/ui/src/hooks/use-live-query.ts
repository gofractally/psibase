import type { PqlTypedQuery } from "psio/pql-runtime";

import { useCallback, useRef, useSyncExternalStore } from "react";

import { type Live, keyOf, watchLive } from "@/lib/live";
import type { ProducersPlugin } from "@/lib/plugin";

const IDLE: Live<never> = { data: undefined, error: undefined, block: 0, followed: false };

export type LiveQuery<D> = Live<D> & { retry: () => void };

export function useLiveQuery<V extends object, D>(
    plugin: ProducersPlugin,
    name: string,
    query: PqlTypedQuery<V, D>,
    variables: V | undefined,
    user: string | null,
): LiveQuery<D> {
    const key = variables === undefined ? undefined : keyOf(name, user, variables);
    const held = useRef<{ key: string | undefined; watch?: ReturnType<typeof watchLive<V, D>> }>({ key: undefined });
    const subscribe = useCallback(
        (tell: () => void) => {
            if (key === undefined || variables === undefined) {
                held.current = { key };
                return () => {};
            }
            const watch = watchLive(plugin, name, query, variables, user, tell);
            held.current = { key, watch };
            return () => {
                watch.stop();
                if (held.current.watch === watch) held.current = { key: undefined };
            };
        },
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

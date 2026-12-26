import type { Desk, TicketsPlugin } from "./plugin";
import type { PqlTypedQuery } from "psio/pql-runtime";

import { createContext, useContext, useEffect, useState } from "react";

import { type Answer, WAITING, watch } from "./live";

export const why = (error: unknown) =>
    error instanceof Error ? error.message : String(error);
export const go = (route: string) => {
    location.hash = route;
};
export type Session = {
    desk: Desk;
    block: number;
    pending: boolean;
    plugin: TicketsPlugin;
    run: (task: () => Promise<unknown>, success?: string) => void;
};
export const Context = createContext<Session | null>(null);
export const useSession = () => useContext(Context)!;
export function useLive<V extends object, D>(
    plugin: TicketsPlugin,
    query: PqlTypedQuery<V, D>,
    variables: V,
) {
    const [state, set] = useState<{ variables: V; value: Answer<D> }>();
    useEffect(
        () =>
            watch(plugin, query, variables, (value) =>
                set({ variables, value }),
            ),
        [plugin, query, variables],
    );
    return state?.variables === variables ? state.value : WAITING;
}

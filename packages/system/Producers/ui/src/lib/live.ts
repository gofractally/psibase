// Mirrors packages/user/AppStore/ui/src/lib/live.ts, without its timer.
import type { PqlTypedQuery } from "psio/pql-runtime";

import type { ProducersPlugin } from "./plugin";

export type Live<T> = {
    data: T | undefined;
    error: string | undefined;
    block: number;
    followed: boolean;
};

const WAITING: Live<never> = { data: undefined, error: undefined, block: 0, followed: false };

type Entry = {
    state: Live<unknown>;
    listeners: Set<() => void>;
    open: () => void;
    close: () => void;
};

const UPDATED = "Producers was updated. Reload this page.";
const ENDED = "Producers stopped answering.";

const opened = new WeakMap<ProducersPlugin, Map<string, Entry>>();
const of = (plugin: ProducersPlugin): Map<string, Entry> => {
    let entries = opened.get(plugin);
    if (!entries) opened.set(plugin, (entries = new Map()));
    return entries;
};

export const keyOf = (name: string, user: string | null, variables: object) =>
    JSON.stringify([name, user, variables], (_, v: unknown) => (typeof v === "bigint" ? `${v}n` : v));

const make = <V extends object, D>(plugin: ProducersPlugin, query: PqlTypedQuery<V, D>, variables: V): Entry => {
    let stop: (() => void) | undefined;
    let stops: (() => void)[] = [];
    const entry: Entry = {
        state: WAITING,
        listeners: new Set(),
        open: () => {
            stop?.();
            stop = undefined;
            set(WAITING);
            try {
                stop = plugin.live(query.request(variables), onItem, (error) => {
                    stop = undefined;
                    set({ ...WAITING, error: error || ENDED });
                });
                if (stops.length === 0) {
                    stops = [plugin.onSession(() => entry.open())];
                }
            } catch (e) {
                return set({ ...WAITING, error: (e as Error)?.message || String(e) });
            }
        },
        close: () => {
            stop?.();
            stop = undefined;
            stops.forEach((end) => end());
            stops = [];
        },
    };
    const set = (state: Live<unknown>) => {
        entry.state = state;
        entry.listeners.forEach((tell) => tell());
    };
    const onItem = (item: { block: number; followed: boolean; answer: Uint8Array }) => {
        let answer;
        try {
            answer = query.read(item.answer);
        } catch (e) {
            return set({ ...WAITING, error: (e as Error)?.message || String(e) });
        }
        if (answer.kind === "otherDefinitions") return set({ ...WAITING, error: UPDATED });
        if (answer.kind === "refused") return set({ ...WAITING, error: answer.reason });
        set({
            data: answer.data ?? undefined,
            error: answer.errors[0]?.message,
            block: item.block,
            followed: item.followed,
        });
    };
    return entry;
};

export const watchLive = <V extends object, D>(
    plugin: ProducersPlugin,
    name: string,
    query: PqlTypedQuery<V, D>,
    variables: V,
    user: string | null,
    tell: () => void,
): { read: () => Live<D>; retry: () => void; stop: () => void } => {
    const entries = of(plugin);
    const key = keyOf(name, user, variables);
    let entry = entries.get(key);
    if (!entry) {
        entry = make(plugin, query, variables);
        entries.set(key, entry);
        entry.open();
    }
    const held = entry;
    held.listeners.add(tell);
    return {
        read: () => held.state as Live<D>,
        retry: () => held.open(),
        stop: () => {
            held.listeners.delete(tell);
            if (held.listeners.size !== 0 || entries.get(key) !== held) return;
            entries.delete(key);
            held.close();
        },
    };
};

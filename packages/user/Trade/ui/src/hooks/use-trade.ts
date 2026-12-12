// The page's one connection to its plugin: subscribe first, then read;
// after that only events.
//
// WHAT IS ASKED, AND HOW OFTEN (each line is one call of the plugin):
// - `enter(market)`: public. Once when the page opens, once when another
//   market is chosen, once after a `reset`. The same for a visitor.
// - `mine(market)`: personal. Only with an account signed in; once after
//   each `enter`. Never for a visitor.
// - nothing else unless the person presses (more depth, more orders, the
//   history, the wallet's balance, a command).
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import type { TradePlugin } from "@/lib/plugin";
import { type Dirty, Store } from "@/lib/store";
import { withKept } from "@/lib/token-cache";

export type Trade = {
    store: Store;
    plugin: TradePlugin;
    user: string;
    /** "starting" | "live" | "stale" | "not live" */
    status: string;
    loading: boolean;
    failure: string;
    open: (market: number) => void;
};

export const useTrade = (plugin: TradePlugin): Trade => {
    const store = useMemo(() => new Store(), []);
    const [user, setUser] = useState(() => plugin.state().user ?? "");
    const [status, setStatus] = useState<string>(() => plugin.state().status);
    const [loading, setLoading] = useState(true);
    const [failure, setFailure] = useState("");
    const turn = useRef(0);

    const load = useCallback(
        async (market: number, who: string) => {
            const mine = ++turn.current;
            setLoading(true);
            setFailure("");
            try {
                const entered = await plugin.call("enter", { market });
                if (mine !== turn.current) return;
                store.setEntered({ ...entered, tokens: withKept(entered.tokens) });
                if (who && entered.market) {
                    const own = await plugin.call("mine", { market: entered.market });
                    if (mine !== turn.current) return;
                    store.setMine({ ...own, tokens: withKept(own.tokens) });
                } else {
                    store.clearMine();
                }
            } catch (e) {
                if (mine === turn.current) setFailure(e instanceof Error ? e.message : String(e));
            } finally {
                if (mine === turn.current) setLoading(false);
            }
        },
        [plugin, store],
    );

    useEffect(() => {
        // Subscribe first, then read: events are not replayed.
        const offBlock = plugin.on("block", ({ delta }) => store.applyDelta(delta));
        const offReset = plugin.on("reset", () => void load(store.marketId, plugin.state().user ?? ""));
        let known = plugin.state().user ?? "";
        const offState = plugin.onState((s) => {
            setStatus(s.status);
            if ((s.user ?? "") !== known) {
                known = s.user ?? "";
                setUser(known);
                void load(store.marketId, known);
            }
        });
        const offSession = plugin.onSession((s) => {
            known = s.user ?? "";
            setUser(known);
            void load(store.marketId, known);
        });
        // (`/?market=N` opens that market; otherwise the first there is.)
        void load(Number(new URLSearchParams(location.search).get("market")) || 0, known);
        return () => {
            offBlock();
            offReset();
            offState();
            offSession();
        };
    }, [plugin, store, load]);

    const open = useCallback((market: number) => void load(market, plugin.state().user ?? ""), [load, plugin]);
    return { store, plugin, user, status, loading, failure, open };
};

/** Draws its component again in the frame after `pick` says its part of the store changed. */
export const useStorePart = (store: Store, pick: (dirty: Dirty) => boolean): number => {
    const version = useRef(0);
    const subscribe = useCallback(
        (changed: () => void) =>
            store.onFlush((dirty) => {
                if (pick(dirty)) {
                    version.current += 1;
                    changed();
                }
            }),
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [store],
    );
    return useSyncExternalStore(subscribe, () => version.current);
};

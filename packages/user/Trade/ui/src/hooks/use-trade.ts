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
    /** How the tokens named are written, asked of the plugin for those the page does not know yet (an account's only: its own balances and orders). */
    learn: (ids: number[]) => Promise<void>;
};

export const useTrade = (plugin: TradePlugin): Trade => {
    const store = useMemo(() => new Store(), []);
    const [user, setUser] = useState(() => plugin.state().user ?? "");
    const [status, setStatus] = useState<string>(() => plugin.state().status);
    const [loading, setLoading] = useState(true);
    const [failure, setFailure] = useState("");
    const turn = useRef(0);
    // The market that was asked for last (by the address, or by the person): what is read again when the
    // session changes or the stream is opened again WHILE the first read is still on its way. (Reading "the
    // market held" then would be none yet, and the page would open the first market instead of the one named.)
    const wanted = useRef(Number(new URLSearchParams(location.search).get("market")) || 0);

    const load = useCallback(
        async (market: number, who: string) => {
            const mine = ++turn.current;
            wanted.current = market;
            setLoading(true);
            setFailure("");
            try {
                const t0 = performance.now();
                const entered = await plugin.call("enter", { market });
                if (mine !== turn.current) return;
                store.timing.enter ??= performance.now() - t0;
                store.setEntered({ ...entered, tokens: withKept(entered.tokens) });
                wanted.current = entered.market;
                // The address names the market shown: a reload, or a link, opens it again.
                if (entered.market) {
                    const query = new URLSearchParams(location.search);
                    if (query.get("market") !== String(entered.market)) {
                        query.set("market", String(entered.market));
                        history.replaceState(null, "", `${location.pathname}?${query}${location.hash}`);
                    }
                }
                // (An account with no market yet has balances all the same: its own rows are read with market 0.)
                if (who) {
                    const t1 = performance.now();
                    const own = await plugin.call("mine", { market: entered.market });
                    if (mine !== turn.current) return;
                    store.timing.mine ??= performance.now() - t1;
                    store.setMine({ ...own, tokens: withKept(own.tokens) });
                    // A build that lists an account's orders one market at a time: the other markets' are asked
                    // AFTER the page is shown (one personal request a market, at most 8 markets), so that the one
                    // balance counts every order. Until they are in, and where there are too many markets, the page
                    // says where a figure is of the open market only.
                    if (!own.all_orders && store.markets.size > 1) {
                        const t2 = performance.now();
                        void plugin.call("other_orders", {}).then(
                            (others) => {
                                if (mine !== turn.current) return;
                                store.timing.others ??= performance.now() - t2;
                                store.addOrders(others.orders, others.whole);
                            },
                            () => undefined,
                        );
                    }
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

    const asked = useRef(new Map<number, Promise<void>>());
    const learn = useCallback(
        async (ids: number[]) => {
            const waits: Promise<void>[] = [];
            for (const id of new Set(ids)) {
                if (!id || store.tokens.get(id)?.known) continue;
                let wait = asked.current.get(id);
                if (!wait) {
                    wait = plugin.call("token", { id }).then(
                        (info) => {
                            store.tokens.set(id, info);
                            store.setMarkets([]);
                        },
                        () => undefined,
                    );
                    asked.current.set(id, wait);
                }
                waits.push(wait);
            }
            await Promise.all(waits);
        },
        [plugin, store],
    );

    useEffect(() => {
        // Subscribe first, then read: events are not replayed.
        const offBlock = plugin.on("block", ({ delta }) => {
            store.applyDelta(delta);
            // A balance of a token, or an order in a market, that the page has not been told how to write (it came
            // by its event): asked once. Only an account has such rows.
            if (delta.balances.length !== 0 || delta.orders.length !== 0) {
                const ids = delta.balances.map((b) => b.token);
                for (const o of delta.orders) {
                    const m = store.markets.get(o.market);
                    if (m) ids.push(m.base, m.quote);
                }
                if (ids.some((id) => !store.tokens.get(id)?.known)) void learn(ids);
            }
        });
        const offReset = plugin.on("reset", () => void load(wanted.current, plugin.state().user ?? ""));
        let known = plugin.state().user ?? "";
        const offState = plugin.onState((s) => {
            setStatus(s.status);
            if ((s.user ?? "") !== known) {
                known = s.user ?? "";
                setUser(known);
                void load(wanted.current, known);
            }
        });
        const offSession = plugin.onSession((s) => {
            known = s.user ?? "";
            setUser(known);
            void load(wanted.current, known);
        });
        // (`/?market=N` opens that market; otherwise the first there is.)
        void load(wanted.current, known);
        return () => {
            offBlock();
            offReset();
            offState();
            offSession();
        };
    }, [plugin, store, load, learn]);

    const open = useCallback((market: number) => void load(market, plugin.state().user ?? ""), [load, plugin]);
    return { store, plugin, user, status, loading, failure, open, learn };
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

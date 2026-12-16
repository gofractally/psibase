// The page's state: what the client plugin answered last, kept current by
// its event. Subscribe first, then read (client-plugins.md, "Adopting the
// host in a web page").
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { ClientPluginState } from "@psibase/common-lib";

import {
    type BridgePlugin,
    type ChainSeen,
    type Deposit,
    type Holdings,
    PAGE,
    type Progress,
    type Sendable,
    type Waiting,
    nodesOf,
} from "@/lib/plugin";
import { notGranted, why } from "@/lib/words";

export type Bridge = ReturnType<typeof useBridge>;

const NOTHING: Holdings = { wrapped: [], locked: [] };

export const useBridge = (plugin: BridgePlugin) => {
    const [status, setStatus] = useState<ClientPluginState>(() => plugin.state());
    const [session, setSession] = useState(0);
    /** Counts the plugin's word that something changed: a chain's provider may have. */
    const [changes, setChanges] = useState(0);
    const [loaded, setLoaded] = useState(false);
    const [failure, setFailure] = useState<string | null>(null);
    const [deposits, setDeposits] = useState<Deposit[]>([]);
    const [waiting, setWaiting] = useState<Waiting[]>([]);
    const [sent, setSent] = useState<Progress[]>([]);
    const [holdings, setHoldings] = useState<Holdings>(NOTHING);
    /**
     * The tokens the person can choose from in the send form. Null: the
     * plugin could not list them (`tokensNotGranted`: because the wallet
     * has not let the bridge see the balances), and the form takes the
     * token as text.
     */
    const [tokens, setTokens] = useState<Sendable[] | null>(null);
    const [tokensNotGranted, setTokensNotGranted] = useState(false);
    /** A transfer whose link opened the page, or that somebody not signed in opened: shown, not kept. (The page takes it away when it is kept or forgotten.) */
    const [shown, setShown] = useState<Waiting | null>(null);
    /** Chains the person named on this page (a provider entered for one not yet listed). */
    const [named, setNamed] = useState<string[]>([]);
    /** Each other chain as it is shown: its proven name and its provider. */
    const [seen, setSeen] = useState<Record<string, ChainSeen>>({});
    /** The chains the plugin lists: sent to from this device, or a kept link is from. */
    const [listed, setListed] = useState<string[]>([]);

    const user = status.status === "starting" ? undefined : status.user;

    // THE CHAINS ON THE PAGE: those the plugin lists (`chains`), and
    // those something shown names besides: a link opened and not kept, a
    // token here that came from one, a chain just sent to.
    const chains = useMemo(() => {
        const all = [
            ...listed,
            ...waiting.map((row) => row.from_chain),
            ...(shown ? [shown.from_chain] : []),
            ...sent.map((row) => row.to_chain),
            ...holdings.wrapped.map((row) => row.home_chain),
            ...holdings.locked.map((row) => row.chain),
            // (The home of a token of another chain the person holds.)
            ...(tokens ?? []).map((token) => token.home_chain).filter((chain) => chain !== ""),
            ...named,
        ];
        return [...new Set(all)];
    }, [listed, waiting, shown, sent, holdings, tokens, named]);

    // ---- reading ----

    const reading = useRef({ now: false, again: false });
    const read = useCallback(async () => {
        if (reading.current.now) {
            reading.current.again = true;
            return;
        }
        reading.current.now = true;
        try {
            do {
                reading.current.again = false;
                // What is here for anybody; then the signed-in account's own.
                const here = await plugin.call("holdings", {});
                setHoldings(here);
                if (plugin.state().user) {
                    const [mine, given, held] = await Promise.all([
                        plugin.call("sent", { page: PAGE }),
                        plugin.call("waiting", { page: PAGE }),
                        plugin.call("deposits", {}),
                    ]);
                    setSent(nodesOf(mine));
                    setWaiting(nodesOf(given));
                    setDeposits(held);
                    // The person's tokens, where the wallet lets the bridge see them.
                    try {
                        setTokens(await plugin.call("sendable", {}));
                        setTokensNotGranted(false);
                    } catch (error) {
                        setTokens(null);
                        setTokensNotGranted(notGranted(error));
                    }
                } else {
                    setSent([]);
                    setWaiting([]);
                    setDeposits([]);
                    setTokens(null);
                    setTokensNotGranted(false);
                }
                setFailure(null);
                setLoaded(true);
            } while (reading.current.again);
        } catch (error) {
            setFailure(why(error));
            setLoaded(true);
        } finally {
            reading.current.now = false;
        }
    }, [plugin]);

    // Subscribe first, then read.
    useEffect(() => {
        const stops = [
            plugin.on("transfers_changed", () => {
                setChanges((n) => n + 1);
                void read();
            }),
            plugin.onState(setStatus),
            // Another account, or the plugin was started again: everything read is void.
            plugin.onSession(() => setSession((n) => n + 1)),
        ];
        return () => stops.forEach((stop) => stop());
    }, [plugin, read]);

    useEffect(() => {
        if (user === undefined) return;
        void read();
    }, [user, session, read]);

    // Each chain as it is shown: the plugin's list, and one call for
    // each chain on the page the list does not have.
    const key = chains.join(",");
    const readChains = useCallback(async () => {
        const found: Record<string, ChainSeen> = {};
        let own: ChainSeen[] = [];
        try {
            own = await plugin.call("chains", {});
        } catch {
            // Each is asked for by itself below.
        }
        for (const one of own) found[one.chain] = one;
        for (const chain of key ? key.split(",") : []) {
            if (found[chain]) continue;
            try {
                found[chain] = await plugin.call("chain", { chain });
            } catch (error) {
                found[chain] = { chain, name: "", name_time: 0, same_name: false, provider: "", problem: why(error) };
            }
        }
        setListed((was) => {
            const now = own.map((one) => one.chain);
            return was.join(",") === now.join(",") ? was : now;
        });
        setSeen(found);
    }, [plugin, key]);

    useEffect(() => {
        if (user === undefined) return;
        void readChains();
    }, [user, session, changes, readChains]);

    const providers = useMemo(() => Object.fromEntries(Object.entries(seen).map(([chain, one]) => [chain, one.provider])), [seen]);

    return {
        plugin,
        user,
        loaded,
        failure,
        deposits,
        waiting,
        shown,
        setShown,
        sent,
        holdings,
        tokens,
        tokensNotGranted,
        chains,
        seen,
        providers,
        name: (chain: string) => setNamed((was) => (was.includes(chain) ? was : [...was, chain])),
        read,
        readChains,
    };
};

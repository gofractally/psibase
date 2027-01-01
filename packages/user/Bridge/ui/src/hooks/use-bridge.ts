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
    nextOf,
    nodesOf,
    pageAfter,
} from "@/lib/plugin";
import { notGranted, why } from "@/lib/words";

export type Bridge = ReturnType<typeof useBridge>;

const NOTHING: Holdings = { wrapped: [], locked: [] };

/** The two lists the chain gives by pages: what is held for the person, and the wrapped tokens here. */
export type Paged = "deposits" | "wrapped";
/** Where each of them goes on: the cursor its next page is asked after. Null: all of it is shown. */
type More = Record<Paged, string | null>;
const NO_MORE: More = { deposits: null, wrapped: null };
/** What became of the last press for more of a list, as the page shows it by that list's button. */
export type Pressed = {
    /** Its next part is being fetched. */
    loading: boolean;
    /** The last press failed: the reason as it was given. Null: it did not, or a later press went well. */
    failed: string | null;
    /** The last press brought no row, and more may follow. */
    none: boolean;
};
const NOT_PRESSED: Pressed = { loading: false, failed: null, none: false };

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
     * The chain's two lists come a page at a time. A read asks for the first
     * page of each; the next page of one is asked only when the person asks
     * for more of it (`showMore`). Nothing is asked on a timer.
     */
    const [more, setMore] = useState<More>(NO_MORE);
    const [pressed, setPressed] = useState<Record<Paged, Pressed>>({ deposits: NOT_PRESSED, wrapped: NOT_PRESSED });
    /** One list's press, changed in part. */
    const press = useCallback((list: Paged, now: Partial<Pressed>) => setPressed((was) => ({ ...was, [list]: { ...was[list], ...now } })), []);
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
    // Where each paged list goes on, and how many times a read started it
    // again: the answer to "more" that comes back after its list was read
    // again belongs to the list as it was, and is dropped.
    const paging = useRef({ after: NO_MORE, started: { deposits: 0, wrapped: 0 } });
    /** A press for more of a list is out: its call has not come back. */
    const asking = useRef<Record<Paged, boolean>>({ deposits: false, wrapped: false });
    const goesOn = useCallback(
        (list: Paged, after: string | null, again: boolean) => {
            paging.current.after = { ...paging.current.after, [list]: after };
            if (again) {
                paging.current.started[list] += 1;
                // A press that is out asked for more of the list as it was: its call is abandoned (`showMore` drops
                // what it answers), and the button can be pressed at once, whether or not that call ever comes back.
                // (What was said of the last press was said of the list as it was, too.)
                asking.current[list] = false;
                press(list, NOT_PRESSED);
            }
            setMore(paging.current.after);
        },
        [press],
    );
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
                // (The FIRST PAGE of each list: a read starts every list again.)
                const here = await plugin.call("holdings", { page: PAGE });
                setHoldings({ wrapped: nodesOf(here.wrapped), locked: here.locked });
                goesOn("wrapped", nextOf(here.wrapped), true);
                if (plugin.state().user) {
                    const [mine, given, held] = await Promise.all([
                        plugin.call("sent", { page: PAGE }),
                        plugin.call("waiting", { page: PAGE }),
                        plugin.call("deposits", { page: PAGE }),
                    ]);
                    setSent(nodesOf(mine));
                    setWaiting(nodesOf(given));
                    setDeposits(nodesOf(held));
                    goesOn("deposits", nextOf(held), true);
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
                    goesOn("deposits", null, true);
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
    }, [plugin, goesOn]);

    // THE NEXT PAGE of one list, when the person asks for more of it: one
    // press, one call, and its rows go after those shown. One call at a
    // time for a list. What became of the press is said by that list's
    // button (`pressed`): never in the page's own line of failure.
    const showMore = useCallback(
        async (list: Paged) => {
            const after = paging.current.after[list];
            if (after === null || asking.current[list]) return;
            asking.current[list] = true;
            const started = paging.current.started[list];
            const readAgain = () => started !== paging.current.started[list];
            // It went well: a failure said of an earlier press is taken
            // away; and where no row came and more may follow, that is said.
            const arrived = (rows: number, next: string | null) => {
                goesOn(list, next, false);
                press(list, { failed: null, none: rows === 0 && next !== null });
            };
            press(list, { loading: true });
            try {
                if (list === "deposits") {
                    const answer = await plugin.call("deposits", { page: pageAfter(after) });
                    if (readAgain()) return;
                    setDeposits((was) => [...was, ...nodesOf(answer)]);
                    arrived(answer.edges.length, nextOf(answer));
                } else {
                    const answer = await plugin.call("holdings", { page: pageAfter(after) });
                    if (readAgain()) return;
                    // (What is locked came with the first page.)
                    setHoldings((was) => ({ ...was, wrapped: [...was.wrapped, ...nodesOf(answer.wrapped)] }));
                    arrived(answer.wrapped.edges.length, nextOf(answer.wrapped));
                }
            } catch (error) {
                if (!readAgain()) press(list, { failed: why(error) });
            } finally {
                // (An abandoned call ends nothing: the read freed the button, and a later press may be out.)
                if (!readAgain()) {
                    asking.current[list] = false;
                    press(list, { loading: false });
                }
            }
        },
        [plugin, goesOn, press],
    );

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
        /** Whether more of each paged list can be asked for, asking for it, and what became of the last press. */
        moreDeposits: more.deposits !== null,
        moreWrapped: more.wrapped !== null,
        showMore,
        pressed,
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

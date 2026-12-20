// What the page shows, from the plugin: who is signed in, the network's
// part (anybody's to see) and the account's part. EVERY VIEW IS ONE LIVE
// QUERY of this app's client plugin, prepared when the page is built
// (src/queries): the plugin answers it at once and again when its answer
// changes (its service's billing and block events, its own commands, the
// wallet's word of the fuel escrow). The page renders answers and sends
// intents: it reads nothing by a call, listens to no event of the
// plugin's, and keeps no timer. "read again" and "Try again" open the
// queries anew, on the person's press. Nothing is kept beyond the page.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useMemo, useState } from "react";

import { autoFillQuery } from "@/generated/autoFill.pql";
import { barsQuery } from "@/generated/bars.pql";
import { fuelQuery } from "@/generated/fuel.pql";
import { historyQuery } from "@/generated/history.pql";
import { holdingQuery } from "@/generated/holding.pql";
import { overviewQuery } from "@/generated/overview.pql";
import { ownBarsQuery } from "@/generated/ownBars.pql";
import { paramsQuery } from "@/generated/params.pql";
import { quoteQuery } from "@/generated/quote.pql";
import { seenQuery } from "@/generated/seen.pql";
import { written } from "@/lib/live";
import {
    type AutoFillSetting,
    type Bar,
    type Fuel,
    type History,
    type Holding,
    type Move,
    type Overview,
    type OwnBar,
    type Param,
    type Quote,
    ROWS,
    type ResourcesPlugin,
} from "@/lib/plugin";

import { type LiveQuery, useLiveQuery } from "./use-live-query";

/** An answer, or why there is none. */
export type Read<T> = { value: T; problem: null } | { value: null; problem: string };

/**
 * What a view has of one live query: the part of the answer it shows (as
 * the plugin declares the record), why there is none, or null while the
 * first answer is on its way.
 */
const read = <D, T>(live: LiveQuery<D>, pick: (data: D) => unknown): Read<T> | null => {
    const picked = live.data === undefined ? undefined : pick(live.data);
    if (picked !== undefined && picked !== null) return { value: written(picked) as T, problem: null };
    if (live.error !== undefined) return { value: null, problem: live.error };
    return null;
};

export type Network = {
    overview: Read<Overview>;
    bars: Read<Bar[]>;
    params: Read<Param[]>;
};

export type Own = {
    holding: Read<Holding>;
    fuel: Read<Fuel>;
    bars: Read<OwnBar[]>;
    history: Read<History>;
};

type Older = { from: string; rows: Move[]; more: boolean; cursor: string };

const decimal = (text: string) => parseFloat(text) || 0;
const higher = (a: string, b: string) => (decimal(b) > decimal(a) ? b : a);
const lower = (a: string, b: string) => (decimal(b) < decimal(a) ? b : a);

/** The bars with the one still open brought up to the network's figures now. */
export const withOpenBar = (bars: Bar[], now: Overview): Bar[] => {
    const open = bars[bars.length - 1];
    if (!open || open.complete) return bars;
    const next: Bar = {
        ...open,
        spot_close: now.spot,
        spot_high: higher(open.spot_high, now.spot),
        spot_low: lower(open.spot_low, now.spot),
        surge_close: now.surge,
        surge_high: higher(open.surge_high, now.surge),
        surge_low: lower(open.surge_low, now.surge),
        cpu_close: now.cpu,
        cpu_high: higher(open.cpu_high, now.cpu),
        cpu_low: lower(open.cpu_low, now.cpu),
        net_close: now.net,
        net_high: higher(open.net_high, now.net),
        net_low: lower(open.net_low, now.net),
        in_use: now.in_use,
        reserved: now.reserved,
        system: now.system,
        pool: now.pool,
        capacity: now.capacity,
        index: now.index,
    };
    return [...bars.slice(0, -1), next];
};

const NO_BARS: Read<Bar[]> = { value: [], problem: null };

export const useResources = (plugin: ResourcesPlugin, days: number) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    useEffect(() => plugin.onState(setState), [plugin]);

    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;
    const known = user !== undefined;
    const NONE = useMemo(() => ({}), []);

    // THE NETWORK'S PART: anybody's to see. (A network that does not bill has no prices over time: not asked.)
    // (Asked once the client has said who is signed in, or that nobody is: a query opened before that is refused
    // by the client itself. If the plugin then cannot be started, this is the query that says why, and the page
    // shows that with "Try again" in place of "Reading" for ever.)
    const overviewLive = useLiveQuery(plugin, "overview", overviewQuery, known ? NONE : undefined, null);
    const overview = read<typeof overviewLive.data & object, Overview>(overviewLive, (data) => data.overview);
    const bills = overview?.value?.billing === true;
    const barsLive = useLiveQuery(plugin, "bars", barsQuery, known && bills ? { days } : undefined, null);
    const paramsLive = useLiveQuery(plugin, "params", paramsQuery, known ? NONE : undefined, null);
    const bars = bills ? read<typeof barsLive.data & object, Bar[]>(barsLive, (data) => data.bars) : NO_BARS;
    const params = read<typeof paramsLive.data & object, Param[]>(paramsLive, (data) => data.params);

    // THE ACCOUNT'S PART: its own, each answer naming the account it is of.
    const mine = user && bills ? {} : undefined;
    const account = user || null;
    const holdingLive = useLiveQuery(plugin, "holding", holdingQuery, mine, account);
    const fuelLive = useLiveQuery(plugin, "fuel", fuelQuery, mine, account);
    const ownBarsLive = useLiveQuery(plugin, "ownBars", ownBarsQuery, mine && { days }, account);
    const historyLive = useLiveQuery(plugin, "history", historyQuery, mine && { count: ROWS, before: "" }, account);
    const seenLive = useLiveQuery(plugin, "seen", seenQuery, mine, account);
    const autoFillLive = useLiveQuery(plugin, "autoFill", autoFillQuery, mine, account);
    const holding = read<typeof holdingLive.data & object, Holding>(holdingLive, (data) => data.holding);
    const fuel = read<typeof fuelLive.data & object, Fuel>(fuelLive, (data) => data.fuel);
    const ownBars = read<typeof ownBarsLive.data & object, OwnBar[]>(ownBarsLive, (data) => data.ownBars);
    const first = read<typeof historyLive.data & object, History>(historyLive, (data) => data.history);
    const seen = read<typeof seenLive.data & object, Move[]>(seenLive, (data) => data.seen)?.value ?? null;
    const autoFill = read<typeof autoFillLive.data & object, AutoFillSetting>(autoFillLive, (data) => data.autoFill);

    // "Show older": the page before the oldest row shown, one more query,
    // answered once (what is older than a row does not change). What it
    // answers is joined to the rows held here; the newest page read anew
    // (another cursor) starts the list over.
    const [older, setOlder] = useState<Older | null>(null);
    const [asking, setAsking] = useState<string | null>(null);
    const olderLive = useLiveQuery(plugin, "history", historyQuery, mine && asking !== null ? { count: ROWS, before: asking } : undefined, account, 0);
    const from = first?.value?.cursor ?? "";
    const kept = older && older.from === from ? older : null;
    const next = read<typeof olderLive.data & object, History>(olderLive, (data) => data.history);
    useEffect(() => {
        if (asking === null || !next) return;
        if (next.value) {
            const page = next.value;
            setOlder((was) => ({ from, rows: [...(was && was.from === from ? was.rows : []), ...page.rows], more: page.more, cursor: page.cursor }));
        }
        setAsking(null);
        // (`next` is this page's answer: one for each cursor asked.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [asking, next?.value, next?.problem, from]);
    const showOlder = useCallback(() => {
        const last = kept ?? first?.value;
        if (last?.more && asking === null) setAsking(last.cursor);
    }, [kept, first, asking]);

    /**
     * The person's "read again" and "Try again", on a press: a query that ended or was never answered is opened
     * anew (which is also what makes the plugin read again what failed), and the plugin is asked to read anew what
     * the open queries select (its intent `read_again`: it answers nothing; the queries are answered again by
     * themselves). Nothing calls this by itself.
     */
    const lives = [overviewLive, barsLive, paramsLive, holdingLive, fuelLive, ownBarsLive, historyLive, seenLive, autoFillLive];
    const retries = lives.map((live) => (live.error !== undefined ? live.retry : null));
    const again = useCallback(() => {
        retries.forEach((retry) => retry?.());
        // (Where the plugin cannot be reached this fails, and the query opened anew says why.)
        void plugin.call("read_again", {}).catch(() => undefined);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [plugin, ...retries]);

    // The network's part once each of its queries has answered or failed;
    // the open bar of every chart is brought up to the figures now.
    const network: Network | null = useMemo(() => {
        if (!overview || !params || !bars) return null;
        const now = overview.value;
        return { overview, params, bars: bars.value && now?.billing ? { value: withOpenBar(bars.value, now), problem: null } : bars };
        // (Each `Read` is made anew with every render: what they were read from says whether they changed.)
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [overviewLive.data, overviewLive.error, barsLive.data, barsLive.error, paramsLive.data, paramsLive.error, bills]);
    const own: Own | null = useMemo(
        () => (user && bills && holding && fuel && ownBars && first ? { holding, fuel, bars: ownBars, history: first } : null),
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [user, bills, holdingLive.data, holdingLive.error, fuelLive.data, fuelLive.error, ownBarsLive.data, ownBarsLive.error, historyLive.data, historyLive.error],
    );

    const history: Move[] = [...(seen ?? []), ...(first?.value?.rows ?? []), ...(kept?.rows ?? [])];
    const moreHistory = kept ? kept.more : (first?.value?.more ?? false);

    return {
        user,
        network,
        own,
        history,
        seen: seen ?? [],
        moreHistory,
        showOlder,
        again,
        /** The account's auto-fill setting on this device, as the plugin keeps it; null: not answered yet. */
        autoFill: user && bills ? autoFill : null,
        /** Whether changes made elsewhere arrive by themselves now (the node sends the plugin its events). */
        followed: fuelLive.followed || overviewLive.followed,
    };
};

/**
 * What reserving `bytes` costs and giving them back pays, now: one live
 * query for the amount typed (let go of when another is typed), answered
 * again when the account's disk or the network's figures are.
 */
export const useQuote = (plugin: ResourcesPlugin, bytes: number | null, user: string): { quote: Quote | null; problem: string | null } => {
    const live = useLiveQuery(plugin, "quote", quoteQuery, bytes === null ? undefined : { bytes }, user || null, 0);
    const answered = read<typeof live.data & object, Quote>(live, (data) => data.quote);
    return { quote: answered?.value ?? null, problem: answered?.problem ?? null };
};

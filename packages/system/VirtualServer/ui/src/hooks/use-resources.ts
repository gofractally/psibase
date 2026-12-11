// What the page shows, from the plugin: who is signed in, the network's
// part (anybody's to see) and the account's part. READ at the start, when
// the range changes, and after a command of the account's own. KEPT UP
// without asking again by the plugin's two events while the page is open:
// `network`, the network's figures of each new block (the tiles, and the
// open bar of every chart), and `billed`, the account's disk and fuel
// after each transaction it paid for. Until the service says the network's
// figures each block (gofractally/psibase#2451), the page asks the plugin
// for them as of a later block than it shows (`overview_after`): the node
// holds that question until it has the block, so one question is open at a
// time and none is asked while the page is hidden. Nothing is kept beyond
// the page.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";

import {
    type Bar,
    type Fuel,
    type History,
    type Holding,
    type Live,
    type Move,
    type Overview,
    type OwnBar,
    type Param,
    ROWS,
    type ResourcesPlugin,
} from "@/lib/plugin";
import { why } from "@/lib/words";

/** An answer, or why there is none. */
export type Read<T> = { value: T; problem: null } | { value: null; problem: string };

const read = async <T>(answer: Promise<T>): Promise<Read<T>> => {
    try {
        return { value: await answer, problem: null };
    } catch (error) {
        return { value: null, problem: why(error) };
    }
};

const none = <T>(): Promise<Read<T[]>> => Promise.resolve({ value: [], problem: null });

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

type Older = { rows: Move[]; more: boolean; cursor: string };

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

/** The network's part with its figures as of a later block: the tiles, and the open bar. */
const following = (was: Network | null, overview: Overview): Network | null =>
    was?.overview.value?.billing
        ? {
              ...was,
              overview: { value: overview, problem: null },
              bars: was.bars.value ? { value: withOpenBar(was.bars.value, overview), problem: null } : was.bars,
          }
        : was;

/** The least time between two questions for the network's figures. */
const PACE_MS = 3000;

/** The holding with what a billing event says of the account's disk after a transaction. */
const withLive = (holding: Holding, live: Live): Holding => ({
    ...holding,
    reserved: live.reserved,
    in_use: live.in_use,
    reserved_text: live.reserved_text,
    in_use_text: live.in_use_text,
    avg_cost_text: live.avg_cost_text,
    cost_in_use_text: live.cost_in_use_text,
    cost_in_use_per_mb_text: live.cost_in_use_per_mb_text,
    give_back_text: live.give_back_text,
    give_back_per_mb_text: live.give_back_per_mb_text,
});

export const useResources = (plugin: ResourcesPlugin, days: number) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    const [session, setSession] = useState(0);
    /** Counts the account's own commands and the reader's "read again". */
    const [changes, setChanges] = useState(0);
    const [network, setNetwork] = useState<Network | null>(null);
    const [own, setOwn] = useState<Own | null>(null);
    const [older, setOlder] = useState<Older | null>(null);
    /** What the account's transactions did to its disk since the page was opened, newest first. */
    const [seen, setSeen] = useState<Move[]>([]);
    /** The latest reading of each part: an answer to an earlier one is dropped. */
    const reading = useRef({ network: 0, own: 0 });
    /** The service said a block's figures itself: the page need not ask for them. */
    const told = useRef(false);

    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;

    useEffect(() => {
        const stops = [
            plugin.on("disk_changed", () => setChanges((n) => n + 1)),
            // A new block: the tiles, and the open bar of every chart.
            plugin.on("network", ({ overview }) => {
                told.current = true;
                setNetwork((was) => following(was, overview));
            }),
            // A transaction the account paid for: its disk and fuel after it.
            plugin.on("billed", ({ live }) => {
                setOwn((was) =>
                    was
                        ? {
                              ...was,
                              holding: was.holding.value ? { value: withLive(was.holding.value, live), problem: null } : was.holding,
                              // (The event says the fuel that remains, not how it is parted between the credit and what waits:
                              // that part of the last reading is void until the fuel is read again.)
                              fuel: was.fuel.value
                                  ? { value: { ...was.fuel.value, balance_text: live.fuel_text, balance: live.fuel_text.replace(".", ""), credit: "", credit_text: "", waiting: "", waiting_text: "" }, problem: null }
                                  : was.fuel,
                          }
                        : was,
                );
                if (live.row.kinds) setSeen((rows) => [live.row, ...rows].slice(0, 100));
            }),
            plugin.onState(setState),
            // Another account, or the plugin was started again: everything read is void.
            plugin.onSession(() => {
                setNetwork(null);
                setOwn(null);
                setOlder(null);
                setSeen([]);
                setSession((n) => n + 1);
            }),
        ];
        return () => stops.forEach((stop) => stop());
    }, [plugin]);

    useEffect(() => {
        if (user === undefined) return;
        const mine = ++reading.current.network;
        void (async () => {
            const overview = await read(plugin.call("overview", {}));
            // A network that does not bill has no prices over time: not asked.
            const bills = overview.value?.billing === true;
            const [bars, params] = await Promise.all([bills ? read(plugin.call("bars", { days })) : none<Bar>(), read(plugin.call("params", {}))]);
            if (mine === reading.current.network) setNetwork({ overview, bars, params });
        })();
    }, [plugin, user, days, session, changes]);

    const bills = network?.overview.value?.billing === true;
    // The network's figures as of later blocks, one question at a time, for
    // as long as the page is shown and the service does not say them itself.
    const reads = `${session}/${changes}/${days}`;
    useEffect(() => {
        if (!bills) return;
        let over = false;
        let block = 0;
        setNetwork((was) => {
            block = was?.overview.value?.block ?? 0;
            return was;
        });
        const shown = () =>
            new Promise<void>((resolve) => {
                if (document.visibilityState !== "hidden") return resolve();
                const again = () => {
                    if (document.visibilityState === "hidden") return;
                    document.removeEventListener("visibilitychange", again);
                    resolve();
                };
                document.addEventListener("visibilitychange", again);
            });
        void (async () => {
            while (!over && !told.current) {
                await shown();
                const asked = Date.now();
                let next: Overview;
                try {
                    next = await plugin.call("overview_after", { block });
                } catch {
                    // The figures stay as they were read; "read again" asks anew.
                    return;
                }
                if (over || told.current || !next.billing) return;
                block = Math.max(block, next.block);
                setNetwork((was) => following(was, next));
                // (A node that does not hold the question answers at once: not asked more than once in a while.)
                const wait = PACE_MS - (Date.now() - asked);
                if (wait > 0) await new Promise((done) => setTimeout(done, wait));
            }
        })();
        return () => {
            over = true;
        };
    }, [plugin, bills, reads]);

    useEffect(() => {
        if (!user || !bills) return;
        const mine = ++reading.current.own;
        void (async () => {
            const [holding, fuel, bars, history] = await Promise.all([
                read(plugin.call("holding", {})),
                read(plugin.call("fuel", {})),
                read(plugin.call("own_bars", { days })),
                read(plugin.call("history", { count: ROWS, before: "" })),
            ]);
            if (mine !== reading.current.own) return;
            setOwn({ holding, fuel, bars, history });
            setOlder(null);
            // What was seen since the page was opened is in the kept history
            // now, where one is kept; where none is, it is all there is.
            if (holding.value?.history_on) setSeen([]);
        })();
    }, [plugin, user, bills, days, session, changes]);

    /** "Show older": the page before the oldest row shown. */
    const showOlder = useCallback(async () => {
        const from = older ?? own?.history.value;
        if (!from?.more) return;
        const mine = reading.current.own;
        const next = await read(plugin.call("history", { count: ROWS, before: from.cursor }));
        if (mine !== reading.current.own || !next.value) return;
        setOlder({ rows: [...(older?.rows ?? []), ...next.value.rows], more: next.value.more, cursor: next.value.cursor });
    }, [plugin, own, older]);

    const again = useCallback(() => setChanges((n) => n + 1), []);

    const history: Move[] = [...seen, ...(own?.history.value?.rows ?? []), ...(older?.rows ?? [])];
    const moreHistory = older ? older.more : (own?.history.value?.more ?? false);

    return { user, network, own: user && bills ? own : null, history, seen, moreHistory, showOlder, again };
};

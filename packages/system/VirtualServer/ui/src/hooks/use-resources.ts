// What the page shows, read from the plugin: who is signed in, the
// network's part (anybody's to see) and the account's part. Read at the
// start, when the range changes, and again when the plugin says the
// account's disk changed or the reader asks. Nothing is kept.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";

import {
    type Day,
    type Fuel,
    type History,
    type Holding,
    type Move,
    type Overview,
    type OwnDay,
    type Param,
    type PriceDay,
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
    days: Read<Day[]>;
    prices: Read<PriceDay[]>;
    params: Read<Param[]>;
};

export type Own = {
    holding: Read<Holding>;
    fuel: Read<Fuel>;
    days: Read<OwnDay[]>;
    history: Read<History>;
};

type Older = { rows: Move[]; more: boolean; cursor: string };

export const useResources = (plugin: ResourcesPlugin, days: number) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    const [session, setSession] = useState(0);
    /** Counts the plugin's events and the reader's "read again". */
    const [changes, setChanges] = useState(0);
    const [network, setNetwork] = useState<Network | null>(null);
    const [own, setOwn] = useState<Own | null>(null);
    const [older, setOlder] = useState<Older | null>(null);
    /** The latest reading of each part: an answer to an earlier one is dropped. */
    const reading = useRef({ network: 0, own: 0 });

    /** Signed in: the account; nobody: ""; not known yet: undefined. */
    const user = state.status === "starting" ? undefined : state.user;

    useEffect(() => {
        const stops = [
            plugin.on("disk_changed", () => setChanges((n) => n + 1)),
            plugin.onState(setState),
            // Another account, or the plugin was started again: everything read is void.
            plugin.onSession(() => {
                setNetwork(null);
                setOwn(null);
                setOlder(null);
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
            // A network that does not bill has no prices by day: not asked.
            const bills = overview.value?.billing === true;
            const [daily, prices, params] = await Promise.all([
                bills ? read(plugin.call("disk_days", { days })) : none<Day>(),
                bills ? read(plugin.call("price_days", { days })) : none<PriceDay>(),
                read(plugin.call("params", {})),
            ]);
            if (mine === reading.current.network) setNetwork({ overview, days: daily, prices, params });
        })();
    }, [plugin, user, days, session, changes]);

    const bills = network?.overview.value?.billing === true;
    useEffect(() => {
        if (!user || !bills) return;
        const mine = ++reading.current.own;
        void (async () => {
            const [holding, fuel, ownDays, history] = await Promise.all([
                read(plugin.call("holding", {})),
                read(plugin.call("fuel", {})),
                read(plugin.call("own_days", { days })),
                read(plugin.call("history", { count: ROWS, before: "" })),
            ]);
            if (mine !== reading.current.own) return;
            setOwn({ holding, fuel, days: ownDays, history });
            setOlder(null);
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

    const history: Move[] = [...(own?.history.value?.rows ?? []), ...(older?.rows ?? [])];
    const moreHistory = older ? older.more : (own?.history.value?.more ?? false);

    return { user, network, own: user && bills ? own : null, history, moreHistory, showOlder, again };
};

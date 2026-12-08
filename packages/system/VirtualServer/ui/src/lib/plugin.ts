// The resource service's client plugin (../../client-plugin/src/lib.rs and
// disk.rs), as this page calls it. The page is a VIEW of it: everything
// shown is one of these answers, and each of the page's two commands is one
// of these methods. Nothing else is asked of anything.
import type { ClientPluginState } from "@psibase/common-lib";

/** A whole number: as one, or as text where it does not fit a JS number. */
export type Count = number | string;

/** What every account sees: prices now, and the network's disk. */
export type Overview = {
    /** False: the network does not bill, and the rest is empty. */
    billing: boolean;
    symbol: string;
    cpu_text: string;
    cpu_usage_pct: string;
    net_text: string;
    net_usage_pct: string;
    capacity: Count;
    in_use: Count;
    reserved: Count;
    system: Count;
    /** Freed disk waiting in the pool every account shares. */
    pool: Count;
    left: Count;
    capacity_text: string;
    in_use_text: string;
    reserved_text: string;
    system_text: string;
    pool_text: string;
    left_text: string;
    allocated_pct: number;
    spot: string;
    spot_text: string;
    surge: string;
    surge_text: string;
    surge_on: boolean;
    surge_pct: string;
    index: string;
    index_text: string;
    index_window: string;
    block: number;
};

/** One UTC day of the network's disk. Prices are decimals, per MB. */
export type Day = {
    /** Days since 1970. */
    day: number;
    spot_open: string;
    spot_high: string;
    spot_low: string;
    spot_close: string;
    surge_open: string;
    surge_high: string;
    surge_low: string;
    surge_close: string;
    in_use: Count;
    reserved: Count;
    system: Count;
    /** Freed disk waiting in the pool every account shares. */
    pool: Count;
    capacity: Count;
    index: string;
};

/** One UTC day of the prices of CPU time (per ms) and network use (per kB). */
export type PriceDay = {
    day: number;
    cpu_open: string;
    cpu_high: string;
    cpu_low: string;
    cpu_close: string;
    net_open: string;
    net_high: string;
    net_low: string;
    net_close: string;
};

/** One day of the account's disk at its close, in bytes. */
export type OwnDay = { day: number; in_use: Count; reserved: Count };

/** A setting of the network, in plain words. */
export type Param = { name: string; value: string };

/** The signed-in account's disk. */
export type Holding = {
    account: string;
    reserved: Count;
    in_use: Count;
    reserved_text: string;
    in_use_text: string;
    /** The account's share of freed disk that its next transaction makes reserved; 0: none. */
    waiting: Count;
    waiting_text: string;
    /** Empty: nothing is reserved. */
    avg_cost_text: string;
    /** What giving all of it back pays now: the reservation's value. */
    give_back_text: string;
    give_back_per_mb_text: string;
    give_back_fee_pct: string;
    /** What the disk in use cost, and that per MB (empty: none is in use). */
    cost_in_use_text: string;
    cost_in_use_per_mb_text: string;
    spot_text: string;
    surge_on: boolean;
    surge_pct: string;
    taken_text: string;
    allowance_text: string;
};

/** What reserving costs and giving back pays, now: estimates. */
export type Quote = {
    bytes: Count;
    disk_text: string;
    curve_text: string;
    network_surge_text: string;
    account_surge_text: string;
    total_text: string;
    total: string;
    /** Empty: nobody is signed in. */
    back_text: string;
    give_back_bytes: Count;
    give_back_disk_text: string;
    give_back_text: string;
    give_back_fee_text: string;
    give_back: string;
    estimate: string;
};

/** One movement of the account's disk. */
export type Move = {
    block: number;
    /** Seconds since 1970; 0: not said. */
    time: Count;
    kind: string;
    action: string;
    disk_text: string;
    /** Empty: no tokens moved. */
    tokens_text: string;
    reserved_text: string;
    avg_cost_text: string;
    detail: string;
    reserved: Count;
    in_use: Count;
};

export type History = { rows: Move[]; more: boolean; cursor: string };

/** The user's fuel: what every transaction, and a reservation, is paid from. */
export type Fuel = {
    enabled: boolean;
    token: number;
    balance: string;
    balance_text: string;
    capacity: string;
    capacity_text: string;
    threshold_percent: number;
    credit: string;
    credit_text: string;
    waiting: string;
    waiting_text: string;
};

type None = Record<string, never>;

export type Methods = {
    overview: { args: None; result: Overview };
    disk_days: { args: { days: number }; result: Day[] };
    price_days: { args: { days: number }; result: PriceDay[] };
    params: { args: None; result: Param[] };
    holding: { args: None; result: Holding };
    quote: { args: { bytes: number }; result: Quote };
    history: { args: { count: number; before: string }; result: History };
    own_days: { args: { days: number }; result: OwnDay[] };
    fuel: { args: None; result: Fuel };
    reserve: { args: { bytes: number }; result: string };
    give_back: { args: { bytes: number }; result: string };
};

export type Events = {
    /** The account's disk changed by this client's own command. */
    disk_changed: None;
};

/**
 * What the page has of the plugin: `clientPlugin<Methods, Events>()` of
 * common-lib is one; the tests give another.
 */
export interface ResourcesPlugin {
    call<K extends keyof Methods>(
        method: K,
        args: Methods[K]["args"],
    ): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(
        event: K,
        handler: (args: Events[K]) => void,
    ): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
}

/** The ranges every chart is drawn over, in days. */
export const RANGES = [
    { days: 7, label: "7 d" },
    { days: 30, label: "30 d" },
    { days: 90, label: "90 d" },
    { days: 365, label: "1 y" },
] as const;

/** The history is read 20 rows at a time. */
export const ROWS = 20;

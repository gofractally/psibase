// The resource service's client plugin (../../client-plugin/src/lib.rs and
// disk.rs), as this page calls it. The page is a VIEW of it: everything
// shown is one of these answers or one of its events, and each of the
// page's commands is one of these methods. Nothing else is asked of
// anything.
import type { ClientPluginState } from "@psibase/common-lib";

/** A whole number: as one, or as text where it does not fit a JS number. */
export type Count = number | string;

/** What every account sees: prices now, and the network's disk. */
export type Overview = {
    /** False: the network does not bill, and the rest is empty. */
    billing: boolean;
    token_label: string;
    cpu_text: string;
    cpu_usage_pct: string;
    net_text: string;
    net_usage_pct: string;
    /** The two prices as decimals: per ms, per kB. */
    cpu: string;
    net: string;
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

/**
 * One bar of the network's resources. Prices are decimals: disk per MB,
 * CPU per ms, network per kB.
 */
export type Bar = {
    /** The second the bar starts at, since 1970. */
    time: number;
    /** False: the bar is still open (the newest one). */
    complete: boolean;
    spot_open: string;
    spot_high: string;
    spot_low: string;
    spot_close: string;
    surge_open: string;
    surge_high: string;
    surge_low: string;
    surge_close: string;
    cpu_open: string;
    cpu_high: string;
    cpu_low: string;
    cpu_close: string;
    net_open: string;
    net_high: string;
    net_low: string;
    net_close: string;
    in_use: Count;
    reserved: Count;
    system: Count;
    pool: Count;
    capacity: Count;
    index: string;
};

/** The account's disk at the end of one bar, in bytes. */
export type OwnBar = { time: number; in_use: Count; reserved: Count };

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
    /** Whether the network keeps a record of each of the account's transactions. */
    history_on: boolean;
    /** What each kept record costs; empty: nothing. */
    history_price_text: string;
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

/** What one transaction did to the account's disk. */
export type Move = {
    block: number;
    /** Seconds since 1970; 0: not said. */
    time: Count;
    /** Each of reserve, giveBack, useReserved, useMarket, free, pooled, redeemed that applies; `same`: it wrote and removed as much; empty: it touched no disk. */
    kinds: string;
    action: string;
    disk_text: string;
    /** Empty: no tokens moved for disk. */
    tokens_text: string;
    reserved_text: string;
    in_use_text: string;
    avg_cost_text: string;
    detail: string;
    reserved: Count;
    in_use: Count;
};

export type History = { rows: Move[]; more: boolean; cursor: string };

/** The account's disk and fuel after a transaction of its own, as its billing event says it. */
export type Live = {
    row: Move;
    reserved: Count;
    in_use: Count;
    reserved_text: string;
    in_use_text: string;
    avg_cost_text: string;
    cost_in_use_text: string;
    cost_in_use_per_mb_text: string;
    give_back_text: string;
    give_back_per_mb_text: string;
    /** The fuel that remains, as a decimal. */
    fuel_text: string;
};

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
    /** The first fuel the account was given, as the chain's history has it: what the top-up level starts at. "0": the chain keeps none. */
    initial: string;
    initial_text: string;
    /** The least a top-up level may be chosen as: what the network says an account needs to act. */
    least: string;
    least_text: string;
};

/** The account's auto-fill setting on this device, as the plugin keeps it. */
export type AutoFillSetting = {
    on: boolean;
    threshold_percent: number;
    /** The account's own top-up level in the smallest unit, as digits; "": its initial amount. */
    top_up: string;
    /** When it was changed on this device (ms); 0: nothing is kept here, and these are the defaults. */
    at: Count;
};

type None = Record<string, never>;

export type Methods = {
    overview: { args: None; result: Overview };
    /** The overview as of some blocks after `block`: answered when the node has that block. */
    overview_after: { args: { block: number }; result: Overview };
    bars: { args: { days: number }; result: Bar[] };
    params: { args: None; result: Param[] };
    holding: { args: None; result: Holding };
    quote: { args: { bytes: number }; result: Quote };
    history: { args: { count: number; before: string }; result: History };
    own_bars: { args: { days: number }; result: OwnBar[] };
    fuel: { args: None; result: Fuel };
    reserve: { args: { bytes: number }; result: string };
    give_back: { args: { bytes: number }; result: string };
    keep_history: { args: { on: boolean }; result: string };
    /**
     * Fills the fuel to its top-up level from the account's balance of the billing token (as much as it has). The
     * transaction's id; empty: nothing was missing, or there was nothing to buy it with.
     */
    fill: { args: None; result: string };
    /** The account's auto-fill setting on this device. */
    auto_fill: { args: None; result: AutoFillSetting };
    /**
     * Keeps the auto-fill setting ON THIS DEVICE: on or off, filled when below `threshold_percent` (1 to 100) of the
     * top-up level, and that level in the smallest unit ("": the account's initial amount). NO TRANSACTION.
     */
    set_auto_fill: { args: { on: boolean; threshold_percent: number; top_up: string; at: number }; result: null };
};

export type Events = {
    /** The account's disk changed by this client's own command. */
    disk_changed: None;
    /** A transaction the account paid for was applied. */
    billed: { live: Live };
    /** The network's figures as of a new block. */
    network: { overview: Overview };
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

/**
 * The ranges every chart is drawn over: the days, and the bars the service
 * keeps for each (their length in seconds, and in words).
 */
export const RANGES = [
    { days: 7, label: "7 d", seconds: 7_200, bar: "2 hours" },
    { days: 30, label: "30 d", seconds: 28_800, bar: "8 hours" },
    { days: 90, label: "90 d", seconds: 86_400, bar: "day" },
    { days: 365, label: "1 y", seconds: 345_600, bar: "4 days" },
] as const;

/** The history is read 20 rows at a time. */
export const ROWS = 20;

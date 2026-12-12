// The trade app's client plugin (../../client-plugin/api/src/lib.rs), as
// this page calls it. The page speaks to nothing else: no fetch, no
// socket, no other plugin. An amount is atoms as decimal digits (never a
// JavaScript number: they pass 2^53); a u64 id comes as a number or as
// digits and is made a number here (order ids count from 1).
import type { ClientPluginState } from "@psibase/common-lib";

export type TokenInfo = { id: number; precision: number; label: string; known: boolean };
export type Market = { id: number; base: number; quote: number; pool_base: string; pool_quote: string; shares: string; fee_base: string; fee_quote: string };
/** side: 0 bid, 1 ask. `remaining` is of the asset the side offers. */
export type Level = { market: number; side: number; m: number; x: number; generation: number; remaining: string; gone: boolean };
/**
 * side: 0 buy, 1 sell (the taker's). `time`: the time of the trade's block in whole seconds since 1970 (Amendment 12,
 * D1), 0 where it is not known: a trade that came by its event before its block's time was said, or a list of a build
 * from before the amendment. `at`: the PAGE's own note of when its event arrived (ms of this device's clock).
 * `waiting`: the page holds it out of the candles until its block's time is said (lib/store.ts).
 */
export type Trade = { market: number; side: number; base: string; quote: string; fee: string; pool_base: string; legs: number; block: number; time: number; at?: number; waiting?: boolean };
/** A candle of one interval (Amendment 11, C1): each of the four prices as the (quote, base) of the trade that set it. Newest first in an answer. */
export type Candle = { start: number; open_quote: string; open_base: string; high_quote: string; high_base: string; low_quote: string; low_base: string; close_quote: string; close_base: string; volume_base: string; volume_quote: string; trades: number };
/**
 * `next`: the cursor for older candles ("": none). `pending`: how many of the newest trades that came by events
 * are NOT in these candles yet (the index trails the events by a block). `unavailable`: this build of the service
 * has no `candles` query.
 */
export type Candles = { block: number; rows: Candle[]; next: string; pending: number; unavailable: boolean };
export type Balance = { token: number; amount: string };
export type Share = { market: number; shares: string };
export type Order = { id: number; market: number; side: number; m: number; x: number; generation: number; taken: string; remaining: string; claimable: string; closed: boolean; gone: boolean };
export type Activity = { market: number; kind: number; token: number; amount: string; base: string; quote: string; fee: string; order: number; /** The block's time, seconds since 1970 (D1); 0: not known. */ time: number };
export type Entered = { block: number; markets: Market[]; more_markets: boolean; market: number; tokens: TokenInfo[]; bids: Level[]; more_bids: boolean; asks: Level[]; more_asks: boolean; trades: Trade[] };
export type Mine = { block: number; user: string; market: number; balances: Balance[]; shares: Share[]; orders: Order[]; more_orders: boolean; tokens: TokenInfo[] };
/** `time`: the time of block `block` in whole seconds since 1970 where the host said it (a block's own notice, which follows the block's events); 0 where it did not. */
export type Delta = { block: number; time: number; markets: Market[]; levels: Level[]; trades: Trade[]; balances: Balance[]; shares: Share[]; orders: Order[]; activity: Activity[] };
export type Receipt = { block: number };
/** The user's side of a token in the wallet. state: "granted" | "ask" | "off". */
export type Wallet = { token: number; state: string; balance: string; waiting: { tag: string; amount: string }[] };

export type Methods = {
    enter: { args: { market: number }; result: Entered };
    more_levels: { args: { side: number }; result: { levels: Level[]; more: boolean } };
    candles: { args: { market: number; interval: number; first: number; after: string }; result: Candles };
    mine: { args: { market: number }; result: Mine };
    more_orders: { args: Record<string, never>; result: { orders: Order[]; more: boolean } };
    history: { args: { market: number; after: string }; result: { rows: Activity[]; next: string } };
    token: { args: { id: number }; result: TokenInfo };
    wallet: { args: { token: number }; result: Wallet };
    grant_wallet: { args: Record<string, never>; result: boolean };
    collect: { args: { token: number; tag: string; amount: string; back: string }; result: Receipt };
    deposit: { args: { token: number; amount: string; back: string }; result: Receipt };
    withdraw: { args: { token: number; amount: string }; result: Receipt };
    create: { args: { base: number; quote: number; x0: string; y0: string }; result: Receipt };
    join: { args: { market: number; shares: string }; result: Receipt };
    leave: { args: { market: number; shares: string }; result: Receipt };
    place: { args: { market: number; side: number; m: number; x: number; amount: string }; result: Receipt };
    cancel: { args: { order: number }; result: Receipt };
    /** The account's orders in the open market, oldest first, at most 16 a transaction; `left` not 0: call again. */
    cancel_all: { args: Record<string, never>; result: { block: number; cancelled: number; left: number } };
    claim: { args: { order: number }; result: Receipt };
    take: { args: { market: number; side: number; amount: string; limit_m: number; limit_x: number; rest: boolean }; result: Receipt };
};

export type Events = { block: { delta: Delta }; reset: Record<string, never> };

/** What the page uses of `clientPlugin()`; the mock (src/mock/plugin.ts) is the same shape. */
export interface TradePlugin {
    call<K extends keyof Methods>(method: K, args: Methods[K]["args"]): Promise<Methods[K]["result"]>;
    on<K extends keyof Events>(event: K, handler: (args: Events[K]) => void): () => void;
    state(): ClientPluginState;
    onState(handler: (state: ClientPluginState) => void): () => void;
    onSession(handler: (state: ClientPluginState) => void): () => void;
    proceed(need: { hop: string }): void;
}

/** An id that came as a number or as digits. */
export const idOf = (v: number | string): number => (typeof v === "number" ? v : Number(v));

export const KIND_WORDS = ["Deposit", "Withdraw", "New market", "Join pool", "Leave pool", "Order placed", "Order cancelled", "Claimed", "Trade"] as const;

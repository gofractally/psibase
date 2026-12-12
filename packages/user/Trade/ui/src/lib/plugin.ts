// The trade app's client plugin (../../client-plugin/api/src/lib.rs), as
// this page calls it. The page speaks to nothing else: no fetch, no
// socket, no other plugin. An amount is atoms as decimal digits (never a
// JavaScript number: they pass 2^53); a u64 id comes as a number or as
// digits and is made a number here (order ids count from 1).
import type { ClientPluginState } from "@psibase/common-lib";

export type TokenInfo = { id: number; precision: number; label: string; known: boolean };
/**
 * `bid_*`, `ask_*`: the best buyer's and best seller's price on the grid (Amendment 16, R4). `*_known` false: not
 * known (a build without it, or the best level went and nothing was read since); known with `m` 0: the side is empty.
 */
export type Market = { id: number; base: number; quote: number; pool_base: string; pool_quote: string; shares: string; fee_base: string; fee_quote: string; bid_m: number; bid_x: number; bid_known: boolean; ask_m: number; ask_x: number; ask_known: boolean };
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
/** `kind`: 0 deposit, 1 withdraw, 2 create, 3 join, 4 leave, 5 place, 6 cancel, 7 an order's proceeds paid, 8 a take that BOUGHT, 9 a take that SOLD (Amendment 17, U1; a build from before it writes 8 for every take). */
export type Activity = { market: number; kind: number; token: number; amount: string; base: string; quote: string; fee: string; order: number; /** The block's time, seconds since 1970 (D1); 0: not known. */ time: number; /** Its block (Amendment 16, R2, or the block its event came in); 0: not known. */ block: number };
export type Entered = { block: number; markets: Market[]; more_markets: boolean; market: number; tokens: TokenInfo[]; bids: Level[]; more_bids: boolean; asks: Level[]; more_asks: boolean; trades: Trade[] };
export type Mine = { block: number; user: string; market: number; balances: Balance[]; shares: Share[]; orders: Order[]; more_orders: boolean; tokens: TokenInfo[]; /** The orders are of EVERY market (Amendment 16, R1); false: of `market` only. */ all_orders: boolean; /** The service settles an account's orders by itself (Amendment 15). */ collects: boolean };
/** `time`: the time of block `block` in whole seconds since 1970 where the host said it (a block's own notice, which follows the block's events); 0 where it did not. */
export type Delta = { block: number; time: number; markets: Market[]; levels: Level[]; trades: Trade[]; balances: Balance[]; shares: Share[]; orders: Order[]; activity: Activity[] };
export type Receipt = { block: number };
/** The user's side of a token in the wallet. state: "granted" | "ask" | "off". */
export type Wallet = { token: number; state: string; balance: string; waiting: { tag: string; amount: string }[] };

/** A token in the user's wallet: the wallet's word for it and the balance there, in atoms. */
export type Holding = { token: number; precision: number; label: string; issuer_name: string; wallet: string };
/** state: "granted" | "ask" | "off". */
export type Holdings = { state: string; rows: Holding[]; more: boolean };

export type Methods = {
    enter: { args: { market: number }; result: Entered };
    more_levels: { args: { side: number }; result: { levels: Level[]; more: boolean } };
    candles: { args: { market: number; interval: number; first: number; after: string }; result: Candles };
    mine: { args: { market: number }; result: Mine };
    more_orders: { args: Record<string, never>; result: { orders: Order[]; more: boolean; whole: boolean } };
    /** For a build that lists orders one market at a time: the orders of every other market (one request each, at most 8 markets). `whole`: all are held now. */
    other_orders: { args: Record<string, never>; result: { orders: Order[]; more: boolean; whole: boolean } };
    history: { args: { market: number; after: string }; result: { rows: Activity[]; next: string; unavailable: boolean } };
    /** The account's history over every market (Amendment 16, R3); `unavailable`: a build without it. */
    activity: { args: { after: string }; result: { rows: Activity[]; next: string; unavailable: boolean } };
    /** Every market with its pool and best prices, read now (Amendment 16, R4); `unavailable`: a build without the best prices. */
    spreads: { args: Record<string, never>; result: { block: number; markets: Market[]; more_markets: boolean; unavailable: boolean } };
    token: { args: { id: number }; result: TokenInfo };
    wallet: { args: { token: number }; result: Wallet };
    grant_wallet: { args: Record<string, never>; result: boolean };
    /** The tokens in the user's wallet (the first hundred), under the user's grant. */
    holdings: { args: Record<string, never>; result: Holdings };
    collect: { args: { token: number; tag: string; amount: string; back: string }; result: Receipt };
    deposit: { args: { token: number; amount: string; back: string }; result: Receipt };
    withdraw: { args: { token: number; amount: string }; result: Receipt };
    /** A new market, funded in the same transaction: `deposit_*` (atoms, "0" for none) are moved from the wallet and deposited first. All or nothing. */
    create: { args: { base: number; quote: number; x0: string; y0: string; deposit_base: string; deposit_quote: string; back: string }; result: Receipt };
    /** Adding to a pool, funded the same way. */
    join: { args: { market: number; shares: string; deposit_base: string; deposit_quote: string; back: string }; result: Receipt };
    leave: { args: { market: number; shares: string }; result: Receipt };
    place: { args: { market: number; side: number; m: number; x: number; amount: string }; result: Receipt };
    cancel: { args: { order: number }; result: Receipt };
    /** The account's orders in `market` (0: in every market held); a build from before Amendment 15: at most 16 a transaction; `left` not 0: call again. */
    cancel_all: { args: { market: number }; result: { block: number; cancelled: number; left: number } };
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

export const KIND_WORDS = ["Deposit", "Withdraw", "New market", "Join pool", "Leave pool", "Order placed", "Order cancelled", "Paid from an order", "Trade", "Trade"] as const;

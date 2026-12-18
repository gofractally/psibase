// THE ONE CONTRACT between the exchange's page and whatever answers it.
//
// Everything the page shows and does goes through an `ExHooks` and through
// nothing else. There are two: `hooks-live.ts` (the client plugin of the app
// on `ex`; not built yet) and `hooks-dummy.ts` (a market simulation in
// memory: the mock and the tests). Which one a build has is the build's
// choice (`#hooks`); the page never asks.
//
// ONE-WAY FLOW. A view OPENS A LIVE QUERY (`Live<T>`: answered now and again
// at every change, until stopped) and SENDS INTENTS (answered with a
// `Receipt` that is PENDING at once; what became of it arrives on
// `onReceipt`). There is no one-shot read of anything that can change, and
// the page starts no timer to refresh. The one read that is a promise,
// `historyPage`, is of records that never change (lib/history.ts keeps them).
//
// SHAPES. All types of this file follow the client plugin's schema
// (exchange-design.md section 5, with the service's types of section 4 in
// snake_case), plus what the owner added on 12-18 (the exchange balance per
// token; deposit / withdraw / transfer with a side). When
// mocks/trade/build/plugin.schema exists these are made to match it field
// for field: this file is the only place that changes.
//
// AMOUNTS are whole numbers of a token's smallest unit (`Quantity`, a u64, a
// bigint here). They are turned into text with a decimal point only where
// they are drawn (lib/num.ts), and typed text is turned into them there.

// ------------------------------------------------------------- scalars
/** u64: an amount in the token's smallest unit. */
export type Quantity = bigint;
/** u64 */
export type U64 = bigint;
/** u32 */
export type TokenId = number;
/** u32 */
export type MarketId = number;
/** u64 */
export type OrderId = bigint;
/** u64 */
export type StopId = bigint;
/** u64: block number << 32 | number in the block. */
export type Seq = bigint;
/** u32: parts per million. */
export type Ppm = number;
/** u16: collateral over what is borrowed, x 1000 (1250 = 1.25). */
export type Margin = number;
/** u32 */
export type Seconds = number;
/** u32: seconds since 1970. */
export type Time = number;

export type Mode = "SPOT" | "MARGIN";
export type Side = "BUY" | "SELL";
export type OrderKind = "STANDARD" | "POST_ONLY" | "LEND";
export type StopBasis = "FAST" | "AVERAGE";
/** Where a deposit goes, a withdrawal comes from, and the two ends of a transfer. */
export type Account = "spot" | "margin";

/** A price of the market's grid: m * 2^x quote atoms per base atom; 512 <= m <= 1023. Where an order RESTS. */
export type Price = { m: number; x: number };
/** Any exact price: quote atoms per base atom, as a fraction; both at least 1. What a person types; where a take stops. */
export type Ratio = { quote: Quantity; base: Quantity };
export type Pair = { base: Quantity; quote: Quantity };
export type PpmPair = { base: Ppm; quote: Ppm };

// ------------------------------------------------------------- the market
export type Pool = {
    base: Quantity;
    quote: Quantity;
    /** The pool's share token: a token like any other. */
    share_token: TokenId;
    /** Shares outstanding. */
    shares: Quantity;
};
export type RateRule = { period: Seconds; gain: Ppm; max_step: Ppm; floor: Ppm; ceiling: Ppm };
export type Edge = { bid: Price | null; ask: Price | null };

export type Market = {
    id: MarketId;
    base: TokenId;
    quote: TokenId;
    /** Of what the taker pays; set when the market is made. */
    taker_fee: Ppm;
    pool: Pool;
    best_bid: Price | null;
    best_ask: Price | null;
    /** Significant bits of a resting price. */
    grid_bits: number;
    /** The most levels one take may cross; past it the rest is returned. */
    max_levels: number;
    // margin and lending (stage 2)
    creation_margin: Margin;
    maintenance_margin: Margin;
    borrowed: Pair;
    utilisation: PpmPair;
    utilisation_target: Ppm;
    rate: PpmPair;
    rate_rule: RateRule;
    edge: Edge;
    notice: Seconds;
};

/** All limit orders of one price and side, pooled. `remaining`: in the token the side offers (a bid: quote; an ask: base). */
export type Level = { side: Side; price: Price; remaining: Quantity; lendable: Quantity };

export type DayStats = { /** Parts per million of the price a day ago; negative: down. */ change: number; high: Pair; low: Pair; volume: Pair; fees: Quantity };

/** One market as a view shows it. Limit orders only, best first, at most 100 a side; the pool is `market.pool`. */
export type MarketView = { market: Market; day: DayStats; bids: Level[]; asks: Level[] };

/** The depth chart's two curves at one price: what the pool and the orders would trade from the market price to it, in base atoms. */
export type DepthPoint = { price: Price; pool: Quantity; orders: Quantity; lendable: Quantity };

// ------------------------------------------- records that never change
/** A public trade. Key: seq. */
export type Trade = { seq: Seq; market: MarketId; side: Side; base: Quantity; quote: Quantity; fee: Quantity; pool_base: Quantity; time: Time };
/** A candle. `closed`: its interval is over and it will not change. A price is quote / base. */
export type Candle = { start: Time; closed: boolean; open: Pair; high: Pair; low: Pair; close: Pair; volume: Pair; trades: number };
export type RatePoint = { time: Time; closed: boolean; rate: Ppm; utilisation: Ppm };
/** The pool at the start of an interval, and the fees taken in it (quote atoms). */
export type PoolPoint = { time: Time; closed: boolean; base: Quantity; quote: Quantity; shares: Quantity; fees: Quantity };

export type What =
    | "COMMIT" | "PLACE" | "FILL" | "PAY" | "FEE" | "REFUND" | "CLAIM" | "CANCEL" | "EXPIRE"
    | "ENTER" | "EXIT" | "BORROW" | "REPAY" | "COVER" | "INTEREST" | "DEPOSIT" | "WITHDRAW"; // prettier-ignore

/** One movement between the person's rows and the exchange, decoded. Never changes once its block is final. */
export type Entry = {
    /** The key and the cursor. */
    key: U64;
    block: number;
    time: Time;
    what: What;
    market: MarketId | null;
    side: Side | null;
    price: Price | null;
    order: OrderId | null;
    /** The token and amount that moved, and into (true) or out of the person's rows. */
    token: TokenId;
    amount: Quantity;
    incoming: boolean;
    /** The deal: both amounts and the fee, where the movement is a leg of one. */
    base: Quantity | null;
    quote: Quantity | null;
    fee: Quantity | null;
    memo: string;
};
/**
 * A page of the person's history, newest first. `older`: the key to ask the next page before; null: there is none.
 * `final`: every row is final, so the page will never differ (it is kept; lib/history.ts never asks for it again).
 */
export type HistoryPage = { rows: Entry[]; older: U64 | null; final: boolean };

// ------------------------------------------------- records that change
export type OrderChange = { price: Price; amount: Quantity };
export type Order = {
    id: OrderId;
    market: MarketId;
    mode: Mode;
    side: Side;
    kind: OrderKind;
    /** Its resting price. */
    price: Price;
    /** In the token the order offers (a buy: quote; a sell: base). */
    remaining: Quantity;
    /** In the token the order receives. */
    taken: Quantity;
    claimable: Quantity;
    /** Null: until cancelled. */
    expires: Time | null;
    earning: boolean;
    interest: Quantity;
    notice_ends: Time | null;
    after_notice: OrderChange | null;
};

export type Position = { market: MarketId; borrowed: Pair; /** Borrowed over collateral. */ ratio: Ppm; line: Price | null; free: Pair; supported: Quantity };
export type Stop = { id: StopId; market: MarketId; mode: Mode; side: Side; trigger: Price; basis: StopBasis; worst: Ratio; amount: Quantity; armed: boolean };
/** Shares on their way out of the pool. */
export type Exit = { market: MarketId; shares: Quantity; paid: Pair; ends: Time | null };

/** What an order would do now. Base atoms unless said. */
export type Quote = {
    /** What would trade now: base, and the quote paid or received for it. */
    base: Quantity;
    quote: Quantity;
    fee: Quantity;
    /** The smallest order at this price, in base atoms. */
    minimum: Quantity;
    /** Where the part that does not trade would wait; null: nothing would wait. */
    rests_at: Price | null;
    rests: Quantity;
    returned: Quantity;
    /** False: it would not fill whole inside its price and the level limit. */
    fills: boolean;
    /** How far one order can reach now on the side taken; null: fewer levels hold orders than one order may cross. */
    reach: Price | null;
    // stage 2
    earning: boolean | null;
    borrowed: Quantity | null;
    ratio_after: Ppm | null;
    line: Price | null;
    covers: number | null;
};
export type OrderInput = {
    market: MarketId;
    mode: Mode;
    side: Side;
    /** Base atoms. */
    amount: Quantity;
    /** Any price. */
    limit: Ratio;
    kind: OrderKind;
    /** Null: until cancelled. */
    expires: Time | null;
};

/** What entering the pool with these amounts would do now. */
export type PoolEntry = {
    shares: Quantity;
    /** What leaves the side in excess for the conversion, fee included. */
    converted: Pair;
    /** What the conversion buys of the other side. */
    bought: Pair;
    fee: Quantity;
    paid_in: Pair;
    returned: Pair;
    price_before: Ratio;
    price_after: Ratio;
    levels: number;
    whole: boolean;
};

// ------------------------------------------------------- the person's own
/**
 * One token of the person's at the exchange (owner, 12-18). `available`: the EXCHANGE balance, which is what an
 * order spends and where fills and refunds land; it is not the wallet. `in_orders`: in open orders.
 */
export type Balance = {
    token: TokenId;
    available: Quantity;
    in_orders: Quantity;
    /** In the Margin account (stage 2); 0 otherwise. */
    margin: Quantity;
    /** In the person's wallet: what a deposit can bring. Null: the app may not read it. */
    in_wallet: Quantity | null;
    /** For a pool's share token: the market whose pool it is, and what the shares are worth in its quote token. */
    pool_of: MarketId | null;
    worth: Quantity | null;
};
/** Of a token in the Margin account, what may leave it now (to Spot or to the wallet) without breaking the margin limit. */
export type Movable = { token: TokenId; amount: Quantity };

export type TokenInfo = { id: TokenId; precision: number; /** What a person calls it: "BTC", "BTC/USD Pool". */ symbol: string; /** Its name at the token service (Details only). */ name: string; pool_of: MarketId | null };

export type Session = { /** Null: nobody is signed in. */ user: string | null };
export type Scheme = "auto" | "dark" | "light";
/** The person's settings that this page honours. */
export type Settings = {
    scheme: Scheme;
    /** The expiry preselected in the order form; null: until cancelled. */
    default_expiry: Seconds | null;
    /** How far under the previewed result an entry or a sale may end and still stand. */
    tolerance: Ppm;
};
/** What of the design is switched on. `stage2`: margin, lending and stops (built against dummy data; not on a network yet). */
export type Features = { stage2: boolean };
export type Liveness = { live: boolean; block: number; final: number | null };
export type Permission = { read: boolean; commit: boolean; asked: boolean };
export type ReceiptState = "PENDING" | "ACCEPTED" | "REFUSED";
export type Receipt = { id: U64; state: ReceiptState; /** The service's words. */ refused: string | null };

export type Stop_ = () => void;
/** A live query: `handler` is answered now and again at every change. Returns the stop. */
export type Live<T> = (handler: (value: T) => void) => Stop_;

export interface ExHooks {
    // ------------------------------------------------ live queries
    features: Live<Features>;
    settings: Live<Settings>;
    session: Live<Session>;
    status: Live<Liveness>;
    permission: Live<Permission>;
    tokens: Live<TokenInfo[]>;
    marketList: Live<Market[]>;
    market(id: MarketId): Live<MarketView | null>;
    /** At most 200 points a side, by rising price, out to `span` from the market price (0: all there is). */
    depth(market: MarketId, span: Ppm): Live<DepthPoint[]>;
    /** Newest first. */
    trades(market: MarketId, last: number): Live<Trade[]>;
    /** Newest first; only the first can be open. */
    candles(market: MarketId, interval: Seconds, last: number): Live<Candle[]>;
    rateHistory(market: MarketId, token: TokenId, interval: Seconds, last: number): Live<RatePoint[]>;
    poolHistory(market: MarketId, interval: Seconds, last: number): Live<PoolPoint[]>;
    /** Every token the person has at the exchange or in the wallet, pool shares among them. */
    balances: Live<Balance[]>;
    movable(token: TokenId): Live<Movable>;
    openOrders: Live<Order[]>;
    lending: Live<Order[]>;
    openPositions: Live<Position[]>;
    armedStops: Live<Stop[]>;
    exit(market: MarketId): Live<Exit | null>;
    quote(order: OrderInput, worst_price: Ratio | null): Live<Quote>;
    poolEntry(market: MarketId, base: Quantity, quote: Quantity): Live<PoolEntry>;
    /** The newest of the person's history: the live tail. */
    history(market: MarketId | null, last: number): Live<HistoryPage>;
    /** An older page: rows before `before`. Kept for good where `final`. */
    historyPage(market: MarketId | null, before: U64, last: number): Promise<HistoryPage>;
    onReceipt(handler: (receipt: Receipt) => void): Stop_;
    /** The time the picture is at, in seconds. */
    now(): Time;

    // ----------------------------------------------------- intents
    /** Home is asked to sign somebody in. */
    signIn(): void;
    requestPermission(): Promise<Receipt>;
    /** Wallet to the exchange balance, or straight to Margin. */
    deposit(token: TokenId, amount: Quantity, to: Account): Promise<Receipt>;
    /** Back to the wallet, from the exchange balance or from Margin (no more than `movable`). */
    withdraw(token: TokenId, amount: Quantity, from: Account): Promise<Receipt>;
    /** Spot to Margin: always. Margin to Spot: no more than `movable`. */
    transfer(token: TokenId, amount: Quantity, from: Account, to: Account): Promise<Receipt>;
    createMarket(base: TokenId, quote: TokenId, base_amount: Quantity, quote_amount: Quantity, taker_fee: Ppm): Promise<Receipt>;
    placeLimit(order: OrderInput): Promise<Receipt>;
    /** Trades inside `worst_price`; the rest is returned; refused under `at_least` (0: fill what fits; the amount: all or nothing). */
    take(market: MarketId, mode: Mode, side: Side, amount: Quantity, worst_price: Ratio, at_least: Quantity): Promise<Receipt>;
    cancel(order: OrderId): Promise<Receipt>;
    cancelAll(market: MarketId | null): Promise<Receipt>;
    /** One token or both, any proportion; refused under `at_least` shares. */
    enterPool(market: MarketId, base: Quantity, quote: Quantity, at_least: Quantity): Promise<Receipt>;
    exitPool(market: MarketId, shares: Quantity, at_least: Pair): Promise<Receipt>;
    cancelExit(market: MarketId): Promise<Receipt>;
    refresh(): void;
    forgetHistory(): void;
    // stage 2
    moveLendingOrder(order: OrderId, limit: Ratio, amount: Quantity): Promise<Receipt>;
    giveNotice(order: OrderId): Promise<Receipt>;
    payBack(market: MarketId, worst_price: Ratio): Promise<Receipt>;
    placeStop(market: MarketId, mode: Mode, side: Side, trigger: Ratio, basis: StopBasis, worst: Ratio, amount: Quantity): Promise<Receipt>;
    cancelStop(id: StopId): Promise<Receipt>;
}

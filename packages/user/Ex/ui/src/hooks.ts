// THE ONE CONTRACT between the exchange's page and whatever answers it.
//
// Everything the page shows and does goes through an `ExHooks` and through
// nothing else. There are two: `hooks-live.ts` (the client plugin of the app
// on `ex`; not built yet) and `hooks-dummy.ts` (a market simulation in
// memory: the mock and the tests). Which one a build has is the build's
// choice (`#hooks`); the page never asks.
//
// ONE-WAY FLOW. A view OPENS A LIVE QUERY (`Live<T>`: answered now and again
// at every change, until stopped) and SENDS INTENTS (a promise of a
// `Receipt`). There is no one-shot read and the page starts no timer to
// refresh. Nothing is signed here: an intent ends in the hooks, which ask
// Home's frame.
//
// PART 1 is `mocks/trade/build/plugin.schema` (stage 1, with its changes up
// to (9) of 2026-12-18: expiration and stops are the CLIENT's; `markets` by
// id and paged; `prev_close` and `day`; `pool_history`, `rate_history`),
// type for type and field for field, with the schema's own names. WHAT
// KEEPS EACH FIELD CURRENT is build/live.md: the plugin folds the service's
// events into its picture and answers every open query again; nothing here
// is asked for on a timer. When `Stamp.live` is false the view says "Not
// live" and the picture is read again only on the person's own action or a
// navigation. PART 2 is what the confirmed
// mock shows that plugin.schema does not answer yet; each line says what it
// is for. PART 3 is stage 2 (margin, lending, the exit queue):
// `mocks/trade/build2/plugin-2.schema`; each of its parts has its own switch
// (`Open`), and a view whose part is closed is not drawn.
//
// AMOUNTS are whole numbers of a token's smallest unit (`Quantity`, a u64, a
// bigint here). They become text with a decimal point only where they are
// drawn (lib/num.ts), and typed text becomes an amount there.

// =============================================================== PART 1
// plugin.schema

export type AccountNumber = string;
export type TokenId = number;
export type MarketId = number;
export type OrderId = bigint;
/** An amount in the token's smallest unit. */
export type Quantity = bigint;
/** The key of a history entry: the token service's sequence number. */
export type Seq = bigint;
/** The key of a public trade. */
export type TradeSeq = bigint;
/** Seconds since 1970. */
export type Time = number;
/** Parts per million. */
export type Ppm = number;

export type Side = "BUY" | "SELL";
export type OrderKind = "STANDARD" | "POST_ONLY" | "LEND"; // LEND: stage 2
export type Mode = "SPOT" | "MARGIN"; // MARGIN: stage 2
/** A deposit's destination; MARGIN: stage 2. */
export type Target = "SPOT" | "MARGIN";
export type What = "DEPOSIT" | "WITHDRAW" | "PLACE" | "FILL" | "PAY" | "FEE" | "CLAIM" | "CANCEL" | "ENTER" | "EXIT" | "OTHER"
    // stage 2 (plugin-2.schema)
    | "MOVE" | "BORROW" | "REPAY" | "COVER" | "REWARD" | "INTEREST"; // prettier-ignore
export type ReceiptState = "APPLIED" | "REFUSED";
/** NONE: no expiration. ARMED: permission held, the plugin will send the cancel. ASK: no permission, the view asks at the time. DUE: the time has passed and the cancel is not yet in a block. */
export type AutoState = "NONE" | "ARMED" | "ASK" | "DUE";
export type StopState = "ARMED" | "ASK" | "SENT" | "DONE" | "FAILED" | "CANCELLED";

/** A price of the market's grid: m * 2^x quote atoms per base atom; 512 <= m <= 1023. Where an order RESTS. */
export type Price = { m: number; x: number };
/** Any exact price: quote atoms per base atom, as a fraction; both at least 1. What a person types; where a take stops. */
export type Ratio = { quote: Quantity; base: Quantity };
export type RatioInput = Ratio;
export type Pair = { base: Quantity; quote: Quantity };

/** Every live answer carries these. */
export type Stamp = { block: number; live: boolean };

export type TokenInfo = { id: TokenId; name: string | null; precision: number; listable: boolean };

export type Pool = { base: Quantity; quote: Quantity; fee_base: Quantity; fee_quote: Quantity; shares: Quantity };
export type Market = {
    id: MarketId;
    base: TokenInfo;
    quote: TokenInfo;
    fee_ppm: Ppm;
    share_token: TokenId;
    side_pool_of: MarketId | null;
    pool: Pool;
    best_bid: Price | null;
    best_ask: Price | null;
    /**
     * The last trade's price; the last price before today 00:00 UTC; today's candle. The view shows the change since
     * 00:00 UTC. (`best_bid`, `best_ask` are live only for the market whose book is open: in a list row they are the
     * values of the load, so the page reads the best prices from the book it holds open.)
     */
    last: Ratio | null;
    prev_close: Ratio | null;
    day: Candle | null;
};
/** `remaining`: in the token the side offers (a bid: quote; an ask: base). */
export type Level = { side: Side; price: Price; remaining: Quantity };
export type Trade = { seq: TradeSeq; side: Side; base: Quantity; quote: Quantity; time: Time };
/** `base`, `quote`: the volume. */
export type Candle = { start: Time; open: Ratio; high: Ratio; low: Ratio; close: Ratio; base: Quantity; quote: Quantity };
/**
 * One interval of a market's pool, with what the charts draw worked out: `size_quote` = 2 * quote; a share's value as
 * exact ratios (`share_quote` = quote / shares, `share_base` = base / shares, each as { quote: the amount, base: the shares }).
 * `base`, `quote`: the pool at the interval's close, fees beside the reserves included. `fee_*`: taken in the interval.
 * A point exists ONLY for an interval in which the pool changed: the one before is carried forward when drawing
 * (lib/pool.ts `carried`). Closed intervals never change; the open one is live.
 */
export type PoolPoint = {
    start: Time; base: Quantity; quote: Quantity; shares: Quantity; fee_base: Quantity; fee_quote: Quantity;
    size_quote: bigint; share_quote: Ratio; share_base: Ratio;
}; // prettier-ignore
/** STAGE 2 (always empty in stage 1): the borrow rate of one token at an interval's close, and what it follows. */
export type RatePoint = { start: Time; token: TokenId; rate_ppm: Ppm; borrowed: Quantity; lendable: Quantity };
export type Order = {
    id: OrderId;
    market: MarketId;
    side: Side;
    kind: OrderKind;
    /** Its resting price. */
    price: Price;
    /** In the token the order offers. */
    remaining: Quantity;
    /** Proceeds of its fills not yet collected, in the token it receives. */
    claimable: Quantity;
    open: boolean;
    /**
     * CLIENT state, not the service's: when the plugin cancels it (while the app is open on one of the person's devices).
     * Null: until cancelled, or made on a device whose record this device has not received.
     */
    expires: Time | null;
    auto: AutoState;
};
/** A client-side stop. Nothing of it is on the chain until it fires. */
export type Stop = {
    id: string;
    market: MarketId;
    side: Side;
    trigger: Ratio;
    amount: Quantity;
    worst_price: Ratio;
    at_least: Quantity;
    state: StopState;
    made: Time;
    /** The device that armed it and alone may fire it; `here`: this is that device. */
    device: string;
    here: boolean;
    /** True while this device has a live picture of the market and would fire it. */
    watching: boolean;
    /** SENT, DONE, FAILED: the transaction and, for FAILED, the service's text. */
    tx: string | null;
    refused: string | null;
};

/**
 * The person's funds for one token. `spot`: the EXCHANGE balance, which is what an order spends and where fills and
 * refunds land. `wallet`: outside the exchange, what a deposit can bring; null: the app may not read it.
 */
export type Balance = {
    token: TokenInfo; wallet: Quantity | null; spot: Quantity; in_orders: Quantity; claimable: Quantity;
    /** STAGE 2 (plugin-2.schema; absent where the plugin has none of it): in margin accounts (all markets) and owed there. */
    margin?: Quantity; borrowed?: Quantity;
    /** STAGE 2: interest lend orders may claim; proceeds of pool exits to claim. */
    interest?: Quantity; exit_claimable?: Quantity;
}; // prettier-ignore

/**
 * One line of the person's history: what ONE action moved between the person and the exchange (a match), decoded.
 * `avg`: THE PERSON'S PRICE of a trade, the average of the match (quote/base of the deal); null where the line is no
 * trade. `price`: one level's (where an order rests), a detail and never the line's price. `legs`: the transfers in the line.
 */
export type Entry = {
    seq: Seq;
    time: Time;
    what: What;
    market: MarketId | null;
    side: Side | null;
    price: Price | null;
    order: OrderId | null;
    token: TokenId;
    amount: Quantity;
    incoming: boolean;
    base: Quantity | null;
    quote: Quantity | null;
    fee: Quantity | null;
    avg: Ratio | null;
    legs: number;
    memo: string;
    /** False while it is not final: shown, not yet kept. */
    final: boolean;
};

/** What an order would do now. For a market order: kind STANDARD and `at_least`; `rests*` are then null / 0. */
export type Quote = {
    base: Quantity;
    quote: Quantity;
    fee: Quantity;
    /** The most the order can take from the exchange balance, in the token paid. */
    at_most: Quantity;
    levels: number;
    /** Where the part that does not trade would wait; null: nothing would wait. */
    rests_at: Price | null;
    /** Base atoms. */
    rests: Quantity;
    /** Base atoms not traded and not resting. */
    returned: Quantity;
    /** The smallest order at rests_at (or at the limit rounded back), base atoms. */
    minimum: Quantity;
    /** How far one order can reach now on the side taken; null: fewer levels hold orders than one order may cross. */
    reach: Price | null;
    /** The refusal the action would give now, or null. */
    refused: string | null;
};
export type PoolEntry = {
    shares: Quantity;
    sold: Pair;
    bought: Pair;
    fee: Quantity;
    paid_in: Pair;
    returned: Pair;
    price_before: Ratio;
    price_after: Ratio;
    levels: number;
    whole: boolean;
    refused: string | null;
};
/** read: the wallet's read grant for this app. deposit: a standing permission exists for this token into the exchange balance. */
export type Permission = { read: boolean; deposit: boolean };
/**
 * APPLIED: in a block. REFUSED: `refused` is the service's or the wallet's text. (Where the wallet must ask the person
 * first, Home shows the wallet's page over this one and the intent waits for the answer: the page sees only the end.)
 */
export type Receipt = { state: ReceiptState; id: string | null; refused: string | null };
export type OrderInput = { market: MarketId; mode: Mode; side: Side; /** Base atoms. */ amount: Quantity; limit: RatioInput; kind: OrderKind;
    /** CLIENT side: not sent to the service. Null: until cancelled. A time already past is refused by the plugin, `expired`. */
    expires: Time | null;
    /** Ask in the same approval sheet for the one later cancel. False: the view asks at the time. */
    auto: boolean;
};
export type StopInput = { market: MarketId; side: Side; trigger: RatioInput; amount: Quantity; worst_price: RatioInput; at_least: Quantity; auto: boolean };
/** A typed decimal price as the exact fraction, and where it would rest. */
export type ParsedPrice = { limit: Ratio; rests_at: Price; shown: string };

/**
 * A list that COULD NOT BE READ just now: the read failed, whoever failed it and whatever it said. It is never an
 * empty list, and a view never says "none" for it: it marks it "Not available". `unread`: the words of whoever
 * failed it, which are shown behind Details and nowhere else, and which nothing reads.
 */
export type Unread = { unread: string };

export type Stop_ = () => void;
/** A live query: `handler` is answered now and again at every change. Returns the stop. */
export type Live<T> = (handler: (value: T) => void) => Stop_;

export interface PluginQueries {
    // ---- live, public picture ----
    /** By id, at most 100 a page (`after`: the cursor of the page before; null: the first); the view may sort what it holds. */
    markets(first: number, after: string | null): Live<Market[]>;
    market(id: MarketId): Live<Market | null>;
    side_pools_of(market: MarketId, first: number, after: string | null): Live<Market[]>;
    /** At most 100 a side, best first. */
    book(market: MarketId): Live<Level[]>;
    /** Newest first, at most 100. */
    trades(market: MarketId, last: number, before: TradeSeq | null): Live<Trade[]>;
    /** Newest first, at most 500. `interval` in seconds: 60, 300, 900, 3600, 14400, 86400. */
    candles(market: MarketId, interval: number, last: number, before: Time | null): Live<Candle[]>;
    /** Newest first, at most 500; the pool charts (size, fees over time, a share's value). */
    pool_history(market: MarketId, interval: number, last: number, before: Time | null): Live<PoolPoint[]>;
    /** STAGE 2: always empty in stage 1. */
    rate_history(market: MarketId, token: TokenId, interval: number, last: number, before: Time | null): Live<RatePoint[]>;
    stamp: Live<Stamp>;
    // ---- live, personal picture ----
    orders(market: MarketId | null): Live<Order[]>;
    /** The person's stops, newest first, at most 100; DONE, FAILED and CANCELLED are kept 30 days. */
    stops(market: MarketId | null): Live<Stop[]>;
    /** True: the permission-in-advance exists in this build. False: every expiration and stop is ASK. */
    auto_permission: Live<boolean>;
    /** Null: the tokens of the open market and any held. */
    balances(tokens: TokenId[] | null): Live<Balance[]>;
    /**
     * The person's tokens AS THE WALLET LISTS THEM (the wallet's own list, a line that holds nothing included): what a
     * new market can be made of. Null: the wallet has not let this app read (`request_read`), or could not say.
     */
    wallet_tokens: Live<Balance[] | null>;
    /**
     * Newest first, at most 100 a page. Rows that are `final` never change (lib/history.ts keeps such pages).
     * `Unread`: it could not be read (the token service keeps the transfers, and may refuse the read).
     */
    history(market: MarketId | null, what: What[] | null, order: OrderId | null, last: number, before: Seq | null): Live<Entry[] | Unread>;
    has_permission(token: TokenId | null): Live<Permission>;
    // ---- previews ----
    /** `at_least` null: a limit order. Not null: a market order (0: fill what fits; the amount: all or nothing). */
    quote(order: OrderInput, at_least: Quantity | null): Live<Quote>;
    pool_entry(market: MarketId, base: Quantity, quote: Quantity): Live<PoolEntry>;
    /** Null: not a price. */
    parse_price(market: MarketId, side: Side, text: string): Live<ParsedPrice | null>;
}
export interface PluginIntents {
    request_read(): Promise<Receipt>;
    /** From the wallet into the exchange balance (or, stage 2, the Margin account of `market`). */
    deposit(token: TokenId, amount: Quantity, target: Target, market: MarketId | null, standing: boolean): Promise<Receipt>;
    /** The exchange balance back to the wallet. */
    withdraw(token: TokenId, amount: Quantity): Promise<Receipt>;
    /**
     * ONE transaction: the market, and before it what the exchange balance lacks of the two amounts, paid in from the
     * wallet (the person's own transfers, each approved in the wallet). Declined or refused: nothing has moved.
     */
    create_market(base: TokenId, quote: TokenId, base_amount: Quantity, quote_amount: Quantity, fee_ppm: Ppm): Promise<Receipt>;
    place_limit(order: OrderInput): Promise<Receipt>;
    /** `mode` (stage 2; absent: SPOT): MARGIN pays from and into the Margin account of the market. */
    take(market: MarketId, side: Side, amount: Quantity, worst_price: RatioInput, at_least: Quantity, mode?: Mode): Promise<Receipt>;
    cancel(order: OrderId): Promise<Receipt>;
    cancel_all(market: MarketId): Promise<Receipt>;
    claim(order: OrderId): Promise<Receipt>;
    /** Sets, changes or clears (null) the client-side expiration of a resting order. No transaction unless permission is asked. */
    set_expiry(order: OrderId, expires: Time | null, auto: boolean): Promise<Receipt>;
    /** Arms a client-side stop. No transaction; with auto, the approval sheet for the one later take. */
    place_stop(stop: StopInput): Promise<Receipt>;
    cancel_stop(id: string): Promise<Receipt>;
    /** Called by the page at its ONE wake-up (the earliest `expires`). Does what is due; reads nothing from the node. */
    tick(): Promise<boolean>;
    enter_pool(market: MarketId, base: Quantity, quote: Quantity, at_least: Quantity): Promise<Receipt>;
    exit_pool(market: MarketId, shares: Quantity, at_least_base: Quantity, at_least_quote: Quantity): Promise<Receipt>;
    forget_history(): Promise<boolean>;
    // STAGE 2 (present in plugin.schema; in stage 1 they answer REFUSED `margin not open`)
    /** Exchange balance to Margin: always allowed. */
    to_margin(market: MarketId, token: TokenId, amount: Quantity): Promise<Receipt>;
    /** Margin to the exchange balance: no more than `movable`. */
    to_spot(market: MarketId, token: TokenId, amount: Quantity): Promise<Receipt>;
    /** Margin straight to the wallet: the same limit. */
    withdraw_margin(market: MarketId, token: TokenId, amount: Quantity): Promise<Receipt>;
}

// =============================================================== PART 2
// What the confirmed mock shows that plugin.schema does not answer yet.

export type Session = { /** Null: nobody is signed in. */ user: string | null };
export type Scheme = "auto" | "dark" | "light";
/** The person's settings that this page honours. */
export type Settings = {
    scheme: Scheme;
    /** The expiry preselected in the order form, in seconds from now; null: until cancelled. */
    default_expiry: number | null;
    /** How far under the previewed result an entry, an exit or a sale of shares may end and still stand. */
    tolerance: Ppm;
};
/** What is switched on in the page itself. `stage2`: the Stop order type and the person's stops. (Margin, borrowing, lending and the exit queue are switched per market: `Open`, PART 3.) */
export type Features = { stage2: boolean };

export interface PageHooks {
    /** Who is signed in: Home says. */
    session: Live<Session>;
    /** Dark, light or the device's, and the form's defaults: the person's settings. */
    settings: Live<Settings>;
    features: Live<Features>;
    /** The time the picture is at, in seconds: for "in 3 d" beside an order. Not a refresh. */
    now(): Time;
    /** Home is asked to sign somebody in. */
    sign_in(): void;
    /** The Refresh button of a view that is not live: the person asks for the picture to be read again. It stays not live. */
    refresh(): void;
}

// =============================================================== PART 3
// Stage 2 (margin, lending, the pool's exit queue): `mocks/trade/build2/plugin-2.schema`, type for type and field
// for field, with the schema's own names; what keeps each field current is build2/live-2.md. Where the schema
// EXTENDS a stage 1 type, the added fields are asked for apart (so that PART 1 stays stage 1's contract):
//   Market  -> `market_margin(market)`: open, params, debt, clock, leaving, leaving_per_day
//   Order   -> `lending(market)`: the lend orders with their added fields (`LendOrder`)
//   Quote   -> `margin_quote(order, at_least)`: the fields of the schema's operation 19
//   Balance -> its four added fields, absent where the plugin has none of stage 2
// EVERY PART HAS ITS OWN SWITCH (`Open`, per market). A view whose part is closed is not drawn; with every part
// closed the page is stage 1's. A plugin that has none of stage 2 answers `market_margin` with null: all closed.

export type Pocket = "WALLET" | "SPOT" | "MARGIN";
export type PositionSide = "NONE" | "LONG" | "SHORT";
export type PlanKind = "LEAVE" | "MOVE";

export type MarginParams = {
    creation_margin_ppm: Ppm; maintenance_margin_ppm: Ppm; speed_ppm: Ppm; util_target_ppm: Ppm; debt_limit_ppm: Ppm; rate_period: number;
    rate_floor_ppm: Ppm; rate_ceiling_ppm: Ppm; penalty_ppm: Ppm; notice_secs: number; exit_rate_ppm: Ppm; exit_day: number;
    /** Everything else of the market's parameters, for Details. */
    all: string;
}; // prettier-ignore
/** The parts that are open; the views hide what is closed. */
export type Open = { margin: boolean; borrow: boolean; lend: boolean; exit_queue: boolean };
/** One token's borrowing in a market: the header's Borrow rate and the rate view's two lines. */
export type Debt = {
    token: TokenInfo; borrowed: Quantity; pool: Quantity; utilisation_ppm: Ppm; target_ppm: Ppm; limit: Quantity; rate_ppm: Ppm; next_step: Time; climbing: boolean;
    /** The depth chart's earning threshold as a price; null: nothing is borrowed. `earning_to`: the furthest level that earns now. */
    earning_threshold: Ratio | null; earning_to: Price | null;
    minimum_borrow: Quantity; minimum_lend: Quantity;
}; // prettier-ignore
/** The reference price and the two prices the pool does not trade beyond. */
export type Clock = { reference: Ratio; band_low: Ratio | null; band_high: Ratio | null; time: Time };
/** What stage 2 adds to a `Market`. `debt`: base, then quote. `leaving`: shares waiting to leave the pool, and shares a day that can. */
export type MarketMargin = { id: MarketId; open: Open; params: MarginParams; debt: [Debt, Debt]; clock: Clock; leaving: Quantity; leaving_per_day: Quantity };

/** One step of the depth chart: at this price, cumulative from the market: the pool's curve, all orders, the lendable part of them. */
export type DepthPoint = { price: Ratio; pool: Quantity; orders: Quantity; lendable: Quantity };
/** `threshold_*`: where lend orders stop earning, each side; null: nothing borrowed. `mine`: the person's lend orders in this span. */
export type Depth = { bids: DepthPoint[]; asks: DepthPoint[]; threshold_bid: Ratio | null; threshold_ask: Ratio | null; mine: Price[] };

/** A lend order: an `Order`, and what stage 2 adds to it. */
export type LendOrder = Order & {
    lendable: boolean; earning: boolean;
    /** Interest it may claim now; what it has been paid. */
    interest: Quantity; interest_paid: Quantity;
    /** Null: no notice. With a notice: when it ends, and what the person planned. */
    notice_ends: Time | null; plan: PlanKind | null; plan_limit: Ratio | null; plan_amount: Quantity | null; plan_auto: AutoState;
    /** True: Edit and cancel work at once. False: the button reads Give notice. */
    free: boolean;
}; // prettier-ignore

/** The person's margin account in one market: the position card. */
export type Position = {
    market: MarketId; side: PositionSide;
    /** What is held (the card's Holding and Collateral) and what is owed (Borrowed). */
    holding: Pair; borrowed: Pair;
    /** Both in quote at the reference price. */
    collateral_value: Quantity; borrowed_value: Quantity;
    /** Borrowed over collateral; the limit for new borrowing (800,000 at 1.25); how much of the way to the line is used. */
    ratio_ppm: Ppm | null; limit_ppm: Ppm; to_limit_ppm: Ppm | null;
    /** Liq. price; null: nothing borrowed. */
    line: Ratio | null;
    at_risk: boolean;
    /** The average price of the trades that built what is held; null when the history does not reach back. */
    entry: Ratio | null;
    rate_ppm: Ppm | null;
    /** The most a transfer to Spot could move now. */
    free: Pair;
    /** In the margin account but not yet counted (a deposit made outside this app): the view offers Refresh. */
    uncounted: Pair;
}; // prettier-ignore

/** The person leaving a pool. `done_by`: an estimate from the queue's size and rate as they stand. */
export type Exit = { market: MarketId; asked: Quantity; waiting: Quantity; paid: Pair; claimable: Pair; done_by: Time | null };

/** A Margin order before it is sent (the schema's operation 19): what would trade now, and the position after. */
export type MarginQuote = {
    base: Quantity; quote: Quantity; fee: Quantity;
    /** The average price of what would trade now: quote / base. Null: nothing would. */
    avg: Ratio | null;
    at_most: Quantity;
    /** What would be borrowed and paid back, and the position after. */
    borrow: Quantity; repay: Quantity; ratio_after_ppm: Ppm | null; line_after: Ratio | null;
    /** Liquidations of others this order would run first; why it stopped (0 no, 1 the level limit, 2 held for a borrower, 3 the pool at its limit). */
    covers: number; stopped: number;
    /** Base atoms that would not trade: in Margin nothing waits, so they are returned. */
    returned: Quantity;
    refused: string | null;
}; // prettier-ignore
/** A pay back before it is sent (operation 22). */
export type PayBackQuote = { base: Quantity; quote: Quantity; fee: Quantity; avg: Ratio | null; repay: Quantity; ratio_after_ppm: Ppm | null; line_after: Ratio | null; refused: string | null };
/** A transfer between pockets before it is sent: the dialog's Max and what it leaves. */
export type MovePreview = { max: Quantity; ratio_after_ppm: Ppm | null; line_after: Ratio | null; refused: string | null };
/** A lend order, or an edit of one, before it is sent. `earning` false: the form says Not earning at this price. `free` false: it needs notice, ending at `notice_ends`. */
export type LendPreview = { earning: boolean; threshold: Ratio | null; free: boolean; notice_ends: Time | null; refused: string | null };
export type PlanInput = { kind: PlanKind; limit: RatioInput | null; amount: Quantity | null; auto: boolean };

export interface Stage2Queries {
    /** Null: the plugin has none of stage 2 (every part is closed). */
    market_margin(market: MarketId): Live<MarketMargin | null>;
    /** At most 200 points a side. `span_ppm`: how far from the reference price the chart reaches (20,000, 100,000, 500,000, 2,000,000). */
    depth(market: MarketId, span_ppm: Ppm): Live<Depth>;
    position(market: MarketId): Live<Position | null>;
    /** At most 100. */
    positions: Live<Position[]>;
    /** The person's lend orders, at most 256. */
    lending(market: MarketId | null): Live<LendOrder[]>;
    exit(market: MarketId): Live<Exit | null>;
    exits: Live<Exit[]>;
    /** `quote` for an order with mode MARGIN. `at_least` null: the form's limit, which in Margin is the worst price. */
    margin_quote(order: OrderInput, at_least: Quantity | null): Live<MarginQuote>;
    /** `amount` null: all that is owed. */
    pay_back_quote(market: MarketId, amount: Quantity | null, worst_price: RatioInput): Live<PayBackQuote>;
    move_preview(market: MarketId, token: TokenId, from: Pocket, to: Pocket, amount: Quantity | null): Live<MovePreview>;
    /** `order` null: a new lend order at (side, limit, amount). Set: an edit of it. */
    lend_preview(market: MarketId, side: Side, limit: RatioInput, amount: Quantity, order: OrderId | null): Live<LendPreview>;
}
export interface Stage2Intents {
    /** SPOT to MARGIN, MARGIN to SPOT, MARGIN to WALLET. (WALLET to MARGIN is `deposit`.) Any other pair is refused. */
    transfer(market: MarketId, token: TokenId, amount: Quantity, from: Pocket, to: Pocket): Promise<Receipt>;
    /** Sells collateral for what is owed. `amount` null: all of it. */
    pay_back(market: MarketId, amount: Quantity | null, worst_price: RatioInput): Promise<Receipt>;
    /** Counts what the margin account holds (a deposit made outside this app). */
    refresh_margin(market: MarketId): Promise<Receipt>;
    /** Edit of a lend order. */
    move_lending_order(order: OrderId, limit: RatioInput, amount: Quantity): Promise<Receipt>;
    /** Notice, with what should happen at its end kept by the plugin. */
    give_notice(order: OrderId, then: PlanInput): Promise<Receipt>;
    /** Changes or clears (null) the plan; no transaction. */
    set_notice_plan(order: OrderId, then: PlanInput | null): Promise<Receipt>;
    claim_exit(market: MarketId): Promise<Receipt>;
    cancel_exit(market: MarketId): Promise<Receipt>;
    /** Details only (a keeper's tool). */
    cover(market: MarketId, max: number): Promise<Receipt>;
}

export interface ExHooks extends PluginQueries, PluginIntents, PageHooks, Stage2Queries, Stage2Intents {}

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
// id and paged; `prev_close` and `day`; `pool_history`),
// type for type and field for field, with the schema's own names. WHAT
// KEEPS EACH FIELD CURRENT is build/live.md: the plugin folds the service's
// events into its picture and answers every open query again; nothing here
// is asked for on a timer. When `Stamp.live` is false the view says "Not
// live" and the picture is read again only on the person's own action or a
// navigation; where the supervisor's host is the one that says so, with its
// reason (`Stamp.reason`), the view says that reason where it says "Not
// live". PART 2 is what the confirmed
// mock shows that plugin.schema does not answer yet; each line says what it
// is for. PART 3 is stage 2 (margin, lending): shapes of the design
// (exchange-design.md section 5), answered by the dummy only when its
// `stage2` switch is on.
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
/** The key of a history entry: it orders the entries, newest highest. */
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
/**
 * What a line of the person's history is. FILL: they traded as the taker (a take, or an order that traded as it was
 * placed). PAYOUT: proceeds of their orders were paid to them (`order` null: of the orders one "Cancel all" cancelled,
 * summed). DEPOSIT, WITHDRAW: between their wallet and the exchange. ENTER, EXIT: a pool.
 */
export type What = "DEPOSIT" | "WITHDRAW" | "FILL" | "PAYOUT" | "ENTER" | "EXIT" | "BORROW" | "MOVE" | "FORCED_COVER";
/** A place funds are moved between (the Transfer sheet's From and To): the margin account of a market, the exchange balance, the person's own balance. */
export type MoveTo = "MARGIN" | "SPOT" | "WALLET";
/** Where a MOVE line's funds went: into the margin account of a market, or out of it to the exchange balance. (Out to the person's own balance is that move and then a withdrawal: two lines.) */
export type MovedTo = "MARGIN" | "SPOT";
export type ReceiptState = "APPLIED" | "REFUSED" | "COLLECTED";
/** NONE: no expiration. ARMED: permission held, the plugin will send the cancel. ASK: no permission, the view asks at the time. DUE: the time has passed and the cancel is not yet in a block. */
export type AutoState = "NONE" | "ARMED" | "ASK" | "DUE";
/** DISMISSED: it was sent, its result was never known, and the person put it away. */
export type StopState = "ARMED" | "ASK" | "SENT" | "DONE" | "FAILED" | "CANCELLED" | "DISMISSED";
/**
 * STOP: a SELL is sent at or under its trigger, a BUY at or over it (a loss is stopped). TAKE_PROFIT: the other way
 * about (a SELL at or over, a BUY at or under). Absent: STOP.
 */
export type StopKind = "STOP" | "TAKE_PROFIT";

/** A price of the market's grid: m * 2^x quote atoms per base atom; 512 <= m <= 1023. Where an order RESTS. */
export type Price = { m: number; x: number };
/** Any exact price: quote atoms per base atom, as a fraction; both at least 1. What a person types; where a take stops. */
export type Ratio = { quote: Quantity; base: Quantity };
export type RatioInput = Ratio;
export type Pair = { base: Quantity; quote: Quantity };

/**
 * Every live answer carries these. `live` false: nothing arrives by itself now. `reason`: why, in the words of the
 * supervisor's host where it is the host that says so (the node is at its limit; the connection dropped; this app's
 * updates are on hold until the person's next action here). There only then: nothing here makes up a reason.
 */
export type Stamp = { block: number; live: boolean; reason?: string };

/**
 * A TOKEN, AND WHAT THE WALLET SAYS OF IT TO THIS PERSON (the wallet's one answer for a token). `name`: THE HANDLE, the
 * true identifier, as the wallet writes it and never changed by the page ("psi", "mybank.usd-savings", "ex.#5"); null:
 * not read yet. `own_name`: this person's own label for it; `issuer_name`: the name its issuer gave it; `coin`: its
 * picture, `issuer_coin`: its issuer's (the coin's other side), each an image's address. Null or absent: there is none
 * (an own label not given; an issuer that named or drew nothing), and the page draws a lettered disc for a picture.
 * (What the page calls a token is `view.ts` `tokenShown`, and nothing else.)
 */
export type TokenInfo = {
    id: TokenId;
    name: string | null;
    precision: number;
    listable: boolean;
    own_name?: string | null;
    issuer_name?: string | null;
    coin?: string | null;
    issuer_coin?: string | null;
};
/**
 * A MARKET'S SHORT NAMES FOR ITS TWO TOKENS, given by the person who made the market: 1 to 8 capital letters and digits
 * each (`shortName` in `view.ts` shapes what is typed). They are what the page calls the two tokens in that market
 * unless the person has their own label for one.
 */
export type ShortNames = { base: string; quote: string };

export type Pool = { base: Quantity; quote: Quantity; fee_base: Quantity; fee_quote: Quantity; shares: Quantity };
export type Market = {
    id: MarketId;
    base: TokenInfo;
    quote: TokenInfo;
    fee_ppm: Ppm;
    share_token: TokenId;
    /** The short names its maker gave its two tokens (`ShortNames`), as the market's row keeps them. "": none was given. */
    base_name: string;
    quote_name: string;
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
/**
 * A row of a market's tape: a trade, or (`cover` true) A FORCED COVER, the exchange's own sale (`side` SELL, where the
 * quote token was owed) or purchase (BUY, where the base was) of `base` to pay a loan down. A cover's `quote` over
 * its `base` is the cover's own average price, the fee in it: no price the market reached. It is in no candle, no
 * volume, no last price and no figure of the day (the plugin feeds none of them from it, and the page works none out
 * of the tape). `seq`: the row's own number; the numbers of a tape have gaps.
 */
export type Trade = { seq: TradeSeq; side: Side; base: Quantity; quote: Quantity; time: Time; cover: boolean };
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
    /** SPOT, or MARGIN: an order of the person's margin account of its market (it pays from that account and is paid into it). */
    mode: Mode;
    /**
     * Of a margin order where the person owes: what of the loan a cancel, and a claim, would pay back NOW, in atoms of
     * the token owed (as of the newest event heard: a press lands a block later). Null: a spot order, or nothing is owed.
     */
    cancel_repays: Quantity | null;
    claim_repays: Quantity | null;
    /**
     * CLIENT state, not the service's: when the plugin cancels it (while Exchange is open on this device and the
     * person's switch is on: `auto_permission`; off, the row asks then).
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
    /**
     * The device that armed it and alone may fire it, by itself or at the person's press (`send_stop`), and alone says what
     * became of an order sent for it; `here`: this is that device.
     */
    device: string;
    here: boolean;
    /** True while this device has a live picture of the market and would fire it. */
    watching: boolean;
    /**
     * DONE: the transaction that did it. SENT: a transaction that is in a block AND OF WHICH NO MORE IS KNOWN (the
     * exchange's answer of it was not handed on; `unread`: one was, and could not be read): it was sent, and nothing is
     * said of a thing sold or bought. FAILED: the service's text.
     */
    tx: string | null;
    refused: string | null;
    /**
     * ASK: its order was sent and the exchange took it AS A COLLECTION ONLY, from this many covered borrowers: nothing
     * was sold or bought, and the press (`send_stop`) sends it again. Null: otherwise.
     */
    collected: number | null;
    unread: boolean;
    /**
     * SENT, its order is not on its way now, and WHAT BECAME OF IT IS NOT KNOWN: it is in a block and nothing said what
     * it did (`tx`), or no answer came to it, or the app closed while it was out. Nothing sends it again; the person
     * may put it away (`dismiss_stop`). False while its order is out, and of every stop that is not SENT. SAID ONLY ON
     * THE STOP'S OWN DEVICE (`here`): on another device its order may be out on that one.
     */
    unknown: boolean;
    /** The account it trades on (absent: SPOT) and which way its trigger is read (absent: STOP). */
    mode?: Mode;
    kind?: StopKind;
};

/**
 * The person's funds for one token. `spot`: the EXCHANGE balance, which is what an order spends and where fills and
 * refunds land. `wallet`: outside the exchange, what a deposit can bring; null: the app may not read it.
 */
export type Balance = { token: TokenInfo; wallet: Quantity | null; spot: Quantity; in_orders: Quantity; claimable: Quantity };

/**
 * One line of the person's history: what ONE action of theirs did (`What`). A FILL: `side`, `base`, `quote`, `fee` of
 * the trade, `order` the order it left resting (null: none); `avg`: THE PERSON'S PRICE, the average of the trade
 * (quote/base). A PAYOUT: `base`, `quote` paid, `order` the order paid (null: several, summed). An ENTER, an EXIT:
 * `base`, `quote` paid into the pool for the shares (out of the exchange balance: not `incoming`), or out of it for
 * them. `token`, `amount`, `incoming`: what the line moved to or from the exchange balance, of one token. `seq` orders
 * the lines, newest highest.
 * A FORCED_COVER (margin; the exchange's doing, not the person's): some of the margin account's collateral sold to
 * pay the loan down. `side` SELL: `base` was sold (the charge in it) and `quote` paid back; BUY: `quote` was sold (the
 * charge in it) and `base` bought back and paid back; `avg`: the cover's own price. `repaid` of `loan_token` (and
 * `amount` of `token`): what of the loan it paid back. `fee`: its charge, in atoms of `fee_token`, THE TOKEN SOLD.
 * A BORROW: a margin order that waits borrowed at its posting: `side`, `order`; `token` and `amount`, what was
 * borrowed. A MOVE: `token`, `amount`, `to`; `incoming` only into the margin account.
 */
export type Entry = {
    seq: Seq;
    time: Time;
    what: What;
    market: MarketId | null;
    side: Side | null;
    order: OrderId | null;
    token: TokenId;
    amount: Quantity;
    incoming: boolean;
    base: Quantity | null;
    quote: Quantity | null;
    fee: Quantity | null;
    /** A forced cover: the token its charge (`fee`) is counted in, the one sold. Null on every other line (a trade's fee is of the token the taker paid with). */
    fee_token: TokenId | null;
    avg: Ratio | null;
    memo: string;
    /** False while it is not final: shown, not yet kept. */
    final: boolean;
    /** SPOT or MARGIN; null: a deposit or a withdrawal. */
    mode: Mode | null;
    /**
     * On a margin line: what the action borrowed, paid back of the loan, and of that payment was interest, in atoms of
     * `loan_token` (null: it neither borrowed nor paid back). 0: none. Null on a spot line.
     */
    borrowed: Quantity | null;
    repaid: Quantity | null;
    interest: Quantity | null;
    loan_token: TokenId | null;
    /** A MOVE: where to. */
    to: MovedTo | null;
};

/** What an order would do now. For a market order: kind STANDARD and `at_least`; `rests*` are then null / 0. */
export type Quote = {
    base: Quantity;
    quote: Quantity;
    /**
     * ALL THAT THE TRADE IS CHARGED, in atoms of the token handed over (BUY: the quote token; SELL: the base token):
     * the market's fee AND what the pool charges over it (`surcharge`), TOGETHER, as the exchange's trade says its fee.
     * Where `surcharge` is over 0 it is therefore NOT the market's rate of the trade: a form then writes "Fee" without
     * the rate, and the surcharge on a line of its own under it. The page subtracts nothing and divides nothing.
     */
    fee: Quantity;
    /**
     * What the order takes from the balance it pays from, in the token paid: the trade, `fee` (the surcharge in it)
     * and what rests. A form's "You pay" of a purchase is this figure, and no sum of the page's.
     */
    at_most: Quantity;
    levels: number;
    /** Where the part that does not trade would wait; null: nothing would wait. */
    rests_at: Price | null;
    /** Base atoms. */
    rests: Quantity;
    /** Base atoms not traded and not resting. */
    returned: Quantity;
    /** The smallest LIMIT order at rests_at (or at the limit rounded back), base atoms. A market order is not held by it. */
    minimum: Quantity;
    /**
     * The least a MARKET order on this side must hand over, its fee with it, in atoms of the token it pays with (BUY:
     * the quote token; SELL: the base token): the exchange's figure, held to one whole token. One that would hand over
     * less is refused `order too small`. A limit order is not held by it.
     */
    least_take: Quantity;
    /** How far one order can reach now on the side taken; null: fewer levels hold orders than one order may cross. */
    reach: Price | null;
    /**
     * The refusal the action would give now, or null. (A reading that refuses for anything but what the person has
     * says why and NOT what the order would have done: the plugin's has no figures then. The form reads the same
     * order filled as far as it goes for how much there is.)
     */
    refused: string | null;
    /**
     * THE PART OF `fee` that the pool charges over the market's fee (a trade far from the pool's average price; a trade
     * back after a forced cover), in atoms of the same token. It is INSIDE `fee`, and so inside `at_most`. 0: none.
     */
    surcharge: Quantity;
    /** Why the order would be refused, as a kind and its figures, where the plugin knows the refusal by kind; else null (`refused` has the text). */
    refusal: Refusal | null;
    /** A MARGIN order that would be accepted: what it does to the margin account. Null: a spot order, a refused one, or the account is not known. */
    margin: MarginQuote | null;
    /**
     * THE READING COULD NOT BE HAD (then `refused` is `not read` and every figure is nought): what failed the read, as
     * it came. The page says such a reading by its kind and writes this text nowhere but behind "Details"
     * (`lib/failure.ts`, `unreadSaid`). Absent: the reading was had.
     */
    unread?: string;
};
/**
 * WHY A MARGIN ACTION WOULD BE REFUSED NOW: the plugin's kind (`view.ts`, `REFUSALS`, has each kind's sentence) and
 * its figures; one that is null is not known, or none passes. `token`: the token the figures are of. `more`: the
 * collateral that is missing. `most`: the largest amount that passes; `most_borrow`: what that one borrows. `least`:
 * the least loan. `below`, `above`: the nearest prices either side at which an order may rest now. `least_order`: NO
 * AMOUNT PASSES, FOR THE SMALLEST ORDER IS TOO LARGE: that smallest order of this kind at this price, in atoms of the
 * market's base token (the unit `most` and the order's amount are in); `most` and `most_borrow` are null then. Null
 * everywhere else. Where `most` and `least_order` are both null on a kind that says `more`, none passes either: the
 * smallest order is refused for something else (its loan would be under the least loan).
 */
export type Refusal = {
    kind: string; token: TokenId | null; more: Quantity | null; most: Quantity | null; most_borrow: Quantity | null; least: Quantity | null; below: Price | null; above: Price | null;
    least_order: Quantity | null;
}; // prettier-ignore
/**
 * What a margin order that would be accepted does to the margin account. `borrows`: what it borrows, in atoms of the
 * token it pays with; `borrows_now`: part of that is for what would wait in the book (the loan is taken at the
 * posting, and interest runs while it waits). `uses`: what it pays with of the account's own. `repays`: what it pays
 * back of the loan, atoms of the token owed. After it: the account's two balances, the token owed and how much (null
 * and 0: nothing), the collateral, a day's interest (atoms of the token owed), and whether the collateral still
 * carries the loan. `at_after`, `in_a_day_after`: the forced-cover price after it, as `Owes.at`: null, nothing would
 * be owed or no price brings a cover.
 * `level_after` (`Features.margin_level`): as `Owes.level`.
 */
export type MarginQuote = {
    uses: Quantity; borrows: Quantity; borrows_now: boolean; repays: Quantity; held_after: Pair; owes_token: TokenId | null; owes_after: Quantity;
    collateral_after: Quantity; interest_day_after: Quantity; holds_after: boolean; at_after: Pair | null; in_a_day_after: Pair | null; level_after: Ppm | null;
}; // prettier-ignore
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
    /** THE READING COULD NOT BE HAD (then `refused` is `not read` and every figure is nought): what failed the read, as it came (as `Quote.unread`). Absent: it was had. */
    unread?: string;
};
/** read: the wallet's read grant for this app. deposit: a standing permission exists for this token into the exchange balance. */
export type Permission = { read: boolean; deposit: boolean };
/**
 * APPLIED: in a block. REFUSED: `refused` is a sentence written for a person, alone (what the chain refused, in the
 * service's words; what a plugin said in its own), or any other failure as it came, its kind before its text
 * (`kind: text`: `lib/failure.ts` reads it and has the page's words for each kind). (Where the wallet must ask the person
 * first, Home shows the wallet's page over this one and the intent waits for the answer: the page sees only the end.)
 * `more`: said after an applied `cancel_all` and by nothing else. One press cancels 32 orders at the most: whether
 * orders of the person's are still open in that market after it. Absent: not said.
 * `undecided`: with a refusal that is the wallet's question ended with no answer, HOW it ended, where Home says it
 * (the page's words for each: `lib/failure.ts`). Absent: not said.
 * `block`: of an APPLIED intent, THE BLOCK ITS ACTION WAS APPLIED IN, the same number live answers are stamped with
 * (`Stamp.block`): no answer stamped before it shows what the action did, and the first stamped with it or later does.
 * Null or absent: none is named (a refusal, an intent that sent nothing, a host that says none); it is never a guess.
 * COLLECTED: in a block, AND NOT DONE. At the most one action may collect from covered borrowers the exchange took the
 * action as a collection only: it handed over for `collected` of them (at least one) and did nothing else of what was
 * asked. The same thing sent again is done, or collects on.
 * `outcome`: of an APPLIED intent, what its action's own answer says became of it. "DONE": what was asked happened.
 * "UNREAD": the answer could not be read, and nothing is known of what became of it. Absent: the plugin was handed no
 * answer, and "applied" is all that is known.
 */
export type Receipt = { state: ReceiptState; id: string | null; refused: string | null; more?: boolean; /** Of a refusal the plugin knows by kind (`view.ts` words it); absent: `refused` is all that is said. */ kind?: string; undecided?: Undecided; block?: number | null; collected?: number; outcome?: "DONE" | "UNREAD" };
/** How the wallet's question ended with no answer: the person closed it; another was up; the person has blocked this app's questions; it could not be shown. */
export type Undecided = "closed" | "busy" | "blocked" | "cannot-show";
export type OrderInput = { market: MarketId; mode: Mode; side: Side; /** Base atoms. */ amount: Quantity; limit: RatioInput; kind: OrderKind;
    /** CLIENT side: not sent to the service. Null: until cancelled. A time already past is refused by the plugin, `expired`. */
    expires: Time | null;
    /** Ask in the same approval sheet for the one later cancel. False: the view asks at the time. */
    auto: boolean;
};
export type StopInput = { market: MarketId; side: Side; trigger: RatioInput; amount: Quantity; worst_price: RatioInput; at_least: Quantity; auto: boolean; mode?: Mode; kind?: StopKind };
/** A typed decimal price as the exact fraction, and where it would rest. */
export type ParsedPrice = { limit: Ratio; rests_at: Price; shown: string };

/**
 * A list that COULD NOT BE READ just now: the read failed, whoever failed it and whatever it said. It is never an
 * empty list, and a view never says "none" for it: it marks it "Not available". `unread`: the words of whoever
 * failed it, which are shown behind Details and nowhere else, and which nothing reads.
 * THE PERSON'S BALANCES AND MARGIN ACCOUNTS ARE SUCH LISTS (`balances`, `positions`): where the wallet could not say
 * a signed-in person's rows the answer is this, and an empty list means "read, and none". No view draws an account
 * that could not be read as an empty one, and nothing rests on a nought that was not read (`lib/rows.ts`).
 */
export type Unread = { unread: string };

/**
 * How the history shown stands. `behind`: when the person's trades and payouts were last read a line of their last
 * action may have been missing: the view is not live until they are read again. `failed`: the last read did not
 * come, in the words of whoever failed it (shown behind Details and nowhere else); what is shown is what was held
 * before it. Null: it came.
 */
export type HistoryState = { behind: boolean; failed: string | null };

export type Stop_ = () => void;
/**
 * A live query: `handler` is answered now and again at every change. Returns the stop. `stamp`: what the answer
 * carries (the block it is stamped with, and the plugin's word of its source); absent only where a stand-in says none.
 */
export type Live<T> = (handler: (value: T, stamp?: Stamp) => void) => Stop_;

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
    stamp: Live<Stamp>;
    // ---- live, personal picture ----
    orders(market: MarketId | null): Live<Order[]>;
    /** The person's stops, newest first, at most 100; DONE, FAILED and CANCELLED are kept 30 days. */
    stops(market: MarketId | null): Live<Stop[]>;
    /**
     * THE PERSON'S SWITCH, as the plugin was last told it by the host ("Background transactions" for Exchange, for who
     * is signed in, on this device). True: an order's time and a stop of this device go by themselves. False: each
     * asks, and the person's press sends (`Order.auto` and `Stop.state` say ASK). The plugin asks the host again at the
     * moment each is reached, so this follows what the person changed in the host's settings from then on.
     */
    auto_permission: Live<boolean>;
    /** Null: the tokens of the open market and any held. Nobody signed in: none. `Unread`: a signed-in person's balances could not be read. */
    balances(tokens: TokenId[] | null): Live<Balance[] | Unread>;
    /**
     * The person's tokens AS THE WALLET LISTS THEM (the wallet's own list, a line that holds nothing included): what a
     * new market can be made of. Null: the wallet has not let this app read (`request_read`), or could not say.
     */
    wallet_tokens: Live<Balance[] | null>;
    /**
     * Newest first, at most 100 a page. Rows that are `final` never change (lib/history.ts keeps such pages).
     * `Unread`: it could not be read.
     */
    history(market: MarketId | null, what: What[] | null, order: OrderId | null, last: number, before: Seq | null): Live<Entry[] | Unread>;
    /** How the history shown stands (not behind where it could not be read: `history` says that). */
    history_state: Live<HistoryState>;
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
     * `names`: the short names of the two tokens in this market, each as `shortName` leaves what was typed (never a
     * ninth character); absent: none. A name the exchange does not take is refused `bad name` (`kind` BAD_NAME).
     */
    create_market(base: TokenId, quote: TokenId, base_amount: Quantity, quote_amount: Quantity, fee_ppm: Ppm, names?: ShortNames): Promise<Receipt>;
    place_limit(order: OrderInput): Promise<Receipt>;
    /** Fills what fits inside the worst price now and returns the rest; nothing waits. `mode` absent: SPOT. */
    take(market: MarketId, side: Side, amount: Quantity, worst_price: RatioInput, at_least: Quantity, mode?: Mode): Promise<Receipt>;
    cancel(order: OrderId): Promise<Receipt>;
    cancel_all(market: MarketId): Promise<Receipt>;
    claim(order: OrderId): Promise<Receipt>;
    /**
     * Sets, changes or clears (null) the client-side expiration of a resting order. No transaction. `auto`: the
     * record's own permission for the one cancel at that time. THE PAGE ALWAYS WRITES IT TRUE (no order has a choice
     * of its own): whether the cancel goes by itself is the person's switch's to say (`auto_permission`).
     */
    set_expiry(order: OrderId, expires: Time | null, auto: boolean): Promise<Receipt>;
    /** Arms a client-side stop. No transaction. `auto`: as `set_expiry`'s, always written true by the page. */
    place_stop(stop: StopInput): Promise<Receipt>;
    /**
     * THE ONE QUESTION ("Send without asking"): the host asks the person, in its own sentences with the exchange's
     * purposes set apart, whether the exchange may send by itself on this device. CALLED AT THE PERSON'S PRESS AND
     * NOWHERE ELSE: never as the page is drawn, never by a row or a form by itself. True: the switch is on now (and
     * what was already due went in this call). False: it is not (the person said no, now or earlier; the question
     * was closed; no answer could be had): the plugin cannot tell these apart, and neither can the page.
     */
    allow_auto(): Promise<boolean>;
    cancel_stop(id: string): Promise<Receipt>;
    /**
     * THE PRESS ON A STOP THAT ASKS, ON ITS OWN DEVICE (`Stop.here`; another device's is refused, as one there is not):
     * one transaction of exactly the order the stop holds, and its receipt. The plugin
     * keeps the stop by what the exchange answered (done: DONE; a collection only: it still asks, with `collected`;
     * nothing known, or no answer came: SENT, `unknown`; refused: it still asks). The page keeps no book of it and
     * cancels nothing itself.
     */
    send_stop(id: string): Promise<Receipt>;
    /**
     * THE PERSON PUTS AWAY A STOP WHOSE RESULT IS NOT KNOWN (`Stop.unknown`; any other is refused). No transaction. It
     * ends DISMISSED: sent, result not known; never done, and never cancelled (which is of a stop that was not sent).
     */
    dismiss_stop(id: string): Promise<Receipt>;
    /** Called by the page at its ONE wake-up (the earliest `expires`). Does what is due; reads nothing from the node. */
    tick(): Promise<boolean>;
    enter_pool(market: MarketId, base: Quantity, quote: Quantity, at_least: Quantity): Promise<Receipt>;
    exit_pool(market: MarketId, shares: Quantity, at_least_base: Quantity, at_least_quote: Quantity): Promise<Receipt>;
    forget_history(): Promise<boolean>;
    // MARGIN (where margin is not open they answer REFUSED `margin not open`, kind NOT_OPEN)
    /** Exchange balance to Margin: always allowed. */
    to_margin(market: MarketId, token: TokenId, amount: Quantity): Promise<Receipt>;
    /** Margin to the exchange balance: no more than the move's quote says (`margin_move`). */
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
/**
 * WHAT IS SWITCHED ON, each flag named for what it switches. On a network (the live hooks) `margin`, `margin_level`,
 * `order_most` and `profit` are on: the rest is what the plugin has no answer for yet, kept in the mock-up (the dummy
 * hooks) and absent from the live page.
 * `margin`: the margin order form, the Positions tab and their sheets (components/margin.tsx), over the plugin's own
 * figures; offered in a market whose margin is open (`MarginMarket.open`).
 * `stage2`: over dummy data, the pool's exit over 24 h; `lending` and `stops` go with it.
 * `stops`: the Stop order type of the Spot form and the person's stops among the open orders (the plugin's own:
 * kept, watched and sent on the device). A flag of its own, so that it goes on on a network without the rest of
 * `stage2`.
 * `lending`: the Lending tab, the Lend order kind and its tag, "Give notice".
 * `margin_stops`: the Stop tab of the margin form and "Stop / take profit" of a position.
 * `profit`: a position's profit or loss, a button that opens its guide (`Owes.profit`: the plugin's, on on a network).
 * `order_most`: Max and the percent buttons of the margin form (`order_most`: asked at a press, on on a network).
 * `margin_level`: the margin level as a figure and its bar (`Owes.level`, `level_after`: the plugin's, on on a
 * network); without the flag the page says only "Under 1.25x" where the collateral does not carry the loan.
 * `margin_first` (the sample page of a margin state alone): where the address names no form, the form opens on Margin.
 */
export type Features = {
    stage2: boolean; stops?: boolean; margin?: boolean; lending?: boolean; margin_stops?: boolean;
    profit?: boolean; order_most?: boolean; margin_level?: boolean; margin_first?: boolean;
}; // prettier-ignore

export interface PageHooks {
    /** Who is signed in: Home says. */
    session: Live<Session>;
    /**
     * WHETHER THE PAGE IS SHOWN TO THE PERSON: in front (not behind another app, nor under Home's settings) and its tab
     * visible. The host says it: now, and at every change. (The document's own word is about the tab alone.)
     */
    shown: Live<boolean>;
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
// MARGIN, as the plugin says it (client-plugin/api/schema.graphql; CONTRACT-NOTES 18). The page reads these shapes and
// works out none of their figures: what is owed, the collateral, the interest, the forced-cover price, what an order
// or a move would do. Every figure is AS OF the newest event heard of the market (`as_of`): a press lands a block
// later, and the interest of the seconds between is charged first.

/** One token of a market, as borrowers see it: all that is owed of it here, the rate now (a year), the least loan one action may make. */
export type MarginSide = { token: TokenId; borrowed: Quantity; rate_ppm: Ppm; min_borrow: Quantity };
/**
 * Margin in one market. `open`: margin is open on this network. `open_margin_ppm`: the collateral a loan must have, in
 * millionths of what is owed (1,250,000: 1.25 times); 0: not said. A side is null where the token has no loans' row here.
 */
export type MarginMarket = { market: MarketId; open: boolean; open_margin_ppm: Ppm; base: MarginSide | null; quote: MarginSide | null; as_of: Time };
/**
 * WHAT THE PERSON OWES in a market. `amount` of `token`, the interest up to `as_of` in it. `collateral`: the margin
 * account's balance of the other token. `rate_ppm`: the rate now, a year; `interest_day`: a day's interest at it, atoms
 * of the token owed. `holds`: the collateral carries the loan (1.25 times); false: only a market order that pays the
 * loan down is accepted. `at`, `in_a_day`: the forced-cover price (as the two reserves of a pool standing at it:
 * quote over base), and the same a day on, THE PLUGIN'S OWN FIGURES (the page works neither out); null: no price
 * brings a cover (nothing is drawn for it). `due_at`: the time at which interest alone brings it (null: none; the
 * page draws no due time). `borrowed`: what was borrowed and is not paid back; `cost`: what that was traded for;
 * `entry`: the two as a price (null: either is 0).
 * `level`: THE MARGIN LEVEL, in millionths, rounded down (1,600,000: 1.60x). It is the service's own test, so the
 * market's figure is exactly where the service refuses: the page never works a level out. 4,294,967,295 stands for
 * itself and anything over. (A quote's `level_after` is against the pool before the order's own trade, a position's
 * `level` against the pool the trade left: the two differ a little.)
 * `near`: THE LEVEL IS NEAR WHERE A COVER IS FORCED, the plugin's word (the lowest third of the way from 1.00x up to
 * the market's figure; with 1.25x, under 1.0833x). `profit` (drawn where `Features.profit` is on): WHAT THE LOAN HAS
 * WON OR LOST, the plugin's figure (`Profit`); null: nothing of the loan has traded yet. (Absent, in a row a test
 * makes by hand: nothing is drawn for either.)
 */
export type Owes = {
    token: TokenId; amount: Quantity; collateral_token: TokenId; collateral: Quantity; rate_ppm: Ppm; interest_day: Quantity;
    at: Pair | null; in_a_day: Pair | null; due_at: Time | null; holds: boolean; borrowed: Quantity; cost: Quantity; entry: Ratio | null; as_of: Time;
    level: Ppm; near?: boolean; profit?: Profit | null;
}; // prettier-ignore
/**
 * WHAT A LOAN HAS WON OR LOST at the pool's price now, as the plugin says it: `amount`, atoms of the market's quote
 * token, a loss where `loss`; `ppm`: the same in millionths of the quote side of what traded, cut. It is of what was
 * borrowed and has traded: what the borrowed funds bought at the price now less the loan, or what they were sold for
 * less what buying the loan back costs now. THE INTEREST SO FAR IS COUNTED IN (`interest`, atoms of the token owed);
 * THE FEE OF CLOSING IS NOT. What of the loan still waits in an order has won or lost nothing and is left out.
 */
export type Profit = { amount: Quantity; loss: boolean; ppm: Ppm; interest: Quantity };
/**
 * The person's margin account of one market. `held`: its two balances, AS THE WALLET SAYS THEM (live; never a figure
 * kept by the page). `in_orders`, `claimable`: what the person's margin orders of the market hold and can collect.
 * `owes`: null, nothing is owed.
 */
export type Position = { market: MarketId; held: Pair; in_orders: Pair; claimable: Pair; owes: Owes | null };
/**
 * What moving funds into or out of a margin account would do now. `repays`: what of the loan it pays back (funds of
 * the token owed that come in pay it first). After it: `held_after`, `owes_after`, `holds_after`. `most`: the most of
 * this token this move can move now; null: not known. `refused`: null, it would be accepted; else the exchange's text,
 * and `refusal` its kind and figures. `level_after` (`Features.margin_level`): as `Owes.level`.
 */
export type MoveQuote = { repays: Quantity; held_after: Pair; owes_after: Quantity; holds_after: boolean; most: Quantity | null; refused: string | null; refusal: Refusal | null; level_after: Ppm | null };

export interface MarginQueries {
    margin_market(market: MarketId): Live<MarginMarket | null>;
    /** `market` null: every market in which the person owes or holds. Nobody signed in: none. `Unread`: a signed-in person's accounts could not be read. */
    positions(market: MarketId | null): Live<Position[] | Unread>;
    /**
     * What a move between two of the person's places would do, one of them the market's margin account (`from`, `to`).
     * FROM THE WALLET the amount is taken to arrive: what the wallet holds is the wallet's to say, and `most` is null.
     * Any other pair of places is refused. Null: no answer (nobody signed in, the market is not known).
     */
    margin_move(market: MarketId, token: TokenId, amount: Quantity, from: MoveTo, to: MoveTo): Live<MoveQuote | null>;
    /**
     * THE MOST AN ORDER OF THIS SIDE CAN BE NOW AT THIS PRICE (`Features.order_most`); `taking`: a market order, the
     * price its worst. ASKED AT A PRESS of Max or of a part of it, NEVER KEPT OPEN: the page opens the question, takes
     * its first answer and closes it. Absent: the page offers no Max.
     */
    order_most?(market: MarketId, side: Side, limit: RatioInput, taking: boolean): Live<OrderMost>;
}
/** The most of an order (`order_most`), base atoms; nought: nothing can be had, and why. */
export interface OrderMost {
    most: Quantity;
    /** Why nothing can be had, in the exchange's own words; null where something can. */
    refused: string | null;
}

// =============================================================== PART 4
// THE MOCK-UP'S OWN (the dummy hooks; on no network, and the live hooks answer nothing for them): lending, and the
// pool's exit over time that goes with it (`Features.stage2`, `Features.lending`). Kept behind their flags.

export type PpmPair = { base: Ppm; quote: Ppm };
/** A market's lending side. */
export type LendingMarket = {
    id: MarketId;
    borrowed: Pair;
    utilisation: PpmPair;
    rate: PpmPair;
    /** The earning threshold on each side: lendable orders inside it earn. */
    edge: { bid: Price | null; ask: Price | null };
    notice: number;
};
/** What the mock-up adds to an open order (lending: what it earns, and its notice). */
export type OrderExtra = { id: OrderId; mode: Mode; earning: boolean; interest: Quantity; notice_ends: Time | null; after_notice: { price: Price; amount: Quantity } | null };
/** Shares on their way out of a pool that lends. */
export type Exit = { market: MarketId; shares: Quantity; paid: Pair; ends: Time | null };
/** What a Lend order would add to its `Quote`. `earning`: where it would rest it is inside the earning threshold; null: it would not rest, or is no Lend order. */
export type LendQuote = { earning: boolean | null };

export interface Stage2Hooks {
    lending_market(id: MarketId): Live<LendingMarket | null>;
    order_extras: Live<OrderExtra[]>;
    exit(market: MarketId): Live<Exit | null>;
    lend_quote(order: OrderInput): Live<LendQuote>;
    cancel_exit(market: MarketId): Promise<Receipt>;
    move_lending_order(order: OrderId, limit: RatioInput, amount: Quantity): Promise<Receipt>;
    give_notice(order: OrderId): Promise<Receipt>;
}

export interface ExHooks extends PluginQueries, PluginIntents, PageHooks, MarginQueries, Stage2Hooks {}

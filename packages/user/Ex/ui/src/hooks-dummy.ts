// THE DUMMY HOOKS: a market simulation in memory, deterministic from its
// seed, so that every view has data: books, the pool's curve, trades,
// candles, pool size and fees over time, balances, orders, history. Ported
// from the confirmed mock (mocks/trade/trade.html), with the amounts as
// whole atoms, the arithmetic of src/lib, and the answers in the shapes of
// build/plugin.schema. No node, no plugin, nothing signed: an intent ends
// here and is applied a moment later, as an applied transaction's rows
// would arrive. The refusal texts are those of build/actions.md.
//
// `stage2` (off unless asked for): margin, lending and stops. Their views
// are built against the data here; with it off every stage-2 intent answers
// `margin not open` and every stage-2 query answers nothing.
import type {
    Balance, Candle, Entry, ExHooks, Exit, Features, HistoryState, HomeHooks, LendingMarket, Level, Live, MarginBalance, MarginMarket, Market, MarketId, MarketStat, Mode, MoveQuote, MoveTo, Order, OrderExtra,
    OrderInput, Owes, Pair, ParsedPrice, Permission, Pool, PoolEntry, PoolPoint, Position, Ppm, Price, Quantity, Quote, Ratio, Receipt, Refusal, Scheme, Stage2Position, Stage2Quote,
    Session, Settings, ShortNames, Side, Stamp, Stop, Time, TokenId, TokenInfo, Trade, What,
    Undecided, Unread,
} from "./hooks"; // prettier-ignore
import {
    type Acct, type Rules, collateral as collateralOf, costPerDay, free as freeNow, level as levelOf, liqPrice, maxMarket, maxWaiting, moved as movedBy, owed as owedOf, plan as marginPlan,
    profit as profitOf, standing, step as stepOf,
} from "./lib/margin"; // prettier-ignore
import { unreadEntry, unreadQuote } from "./lib/failure";
import { isShortName } from "./lib/names";
import { priceDecimals } from "./lib/num";
import { buyRoom, enter, fee as feeOf, poolEntry, sellRoom } from "./lib/pool";
import { baseCeil, baseFloor, compare, gridRatio, leastTake, minimumBase, parsePrice, quoteCeil, quoteFloor, rank, reach, restsAt, samePrice, step, stopReached, tooSmall } from "./lib/price";
import { type TakenOf, take } from "./lib/take";

export type Show = "" | "empty" | "signedout" | "busy" | "position" | "risk" | "expiring" | "unread" | "nowallet" | "waiting" | "norows";
/** What the node says where the history cannot be read (`show=unread`): shown behind Details, read by nothing. */
export const UNREAD_WORDS = "the node refused the query (500)";
/** What the plugin says where the wallet could not say the person's rows (`show=norows`): shown behind Details, read by nothing. */
export const NO_ROWS_WORDS = "the node could not be asked for what ex holds";
/**
 * THE MARGIN SCREENS of 2026-12-20 (components/margin.tsx), and the state of the person's margin account in BTC/USD:
 * "none": 1,000 USD and nothing owed. "empty": nothing in it. "small": 20 USD and nothing owed, where the least loan
 * is 100 USD: no order on loan passes until collateral is added (the smallest order's loan is under the least loan,
 * and a loan of the least is more than 20 USD carries). "long": 0.1 BTC bought with 4,000 USD borrowed (1.60x).
 * "edge": the same owing 5,250 (1.22x: under 1.25x, nothing can be taken out). "risk": owing 5,900 (1.08x: near where
 * a forced cover starts). "short": 0.1 BTC borrowed and sold, 9,600 USD held (1.50x). "waiting": 0.05 BTC held and a
 * buy order of 2,500 borrowed USD waiting. "stops": the long, with a stop loss and a take profit set. "covered": a
 * long of which SOME was sold by a forced cover to repay some of its loan (one line of the history), as it now is.
 * "both": the long, its account holding BOTH tokens: 0.10004623 BTC, and 0.4623 USD that a purchase left over.
 */
export type MarginShow = "none" | "empty" | "small" | "long" | "edge" | "risk" | "short" | "waiting" | "stops" | "covered" | "both";
export const MARGIN_SHOWS: MarginShow[] = ["none", "empty", "small", "long", "edge", "risk", "short", "waiting", "stops", "covered", "both"];
export type DummyOptions = {
    show?: Show;
    /** With `show: "norows"`: the wallet cannot say its own list of the person's tokens either (`Dummy.rows`). */
    wallet?: "unread";
    /** Turns `stage2` on with it. */
    margin?: MarginShow;
    /**
     * "long": the margin market's two tokens go by names at their limit, so that no width, column or line of the page
     * is seen to depend on a name of three letters: the base token by a short name of 8 characters (the most a
     * market's maker may give), the quote token by a long label of the person's own (cut with "…" where it is too
     * long for its place).
     */
    tokens?: "long";
    /**
     * "none": a network on which no market has been made yet (the person has tokens in the wallet, nothing at the exchange).
     * "alike": one market more, which reads as the first does (BTC/USD) and is not it: its dollar is the look-alike.
     * "twin": one market more of the first market's two tokens, at another fee (0.30%); the person has an order in it,
     * shares of its pool and a trade.
     * "many": a network that looks like a live exchange, for the landing page's cards and the list of all markets
     * (`MANY` below): the six markets and 21 more.
     */
    markets?: "none" | "alike" | "twin" | "many";
    stage2?: boolean;
    /**
     * THE FLAGS A NETWORK HAS: `features` answers what the live hooks answer (hooks-live.ts: `margin` and its level,
     * nothing of stage 2), whatever else is asked for here. The page is then drawn as a network draws it, over the
     * mock-up's figures: with `margin`, the first market's margin is open and no other's.
     */
    network?: boolean;
    scheme?: Scheme;
    /** Milliseconds between an intent and its being applied; 0: the next microtask. */
    delay?: number;
    /** Milliseconds between trades by others; 0: the market stands still. */
    tick?: number;
    /** The clock stands still at the start (tests). */
    frozen?: boolean;
    /** How many candles of history each sample market has (absent: 120). A young market has two or three. */
    candles?: number;
    /** The least a market order hands over, in atoms of the token paid with (held to one whole token). The service's default: 10,000. */
    minTake?: bigint;
    /**
     * The person's own trades and payouts are not said until the picture is read again (Refresh). "behind": the
     * exchange has not said them yet. "failed": the read of them did not come.
     */
    index?: "behind" | "failed";
    /** Every intent fails so (`Dummy.fail`, with no end). */
    fail?: { refused: string; undecided?: Undecided };
    /** What an order would do cannot be read (`Dummy.unreadable`): what fails the read, as it would come. */
    unread?: string;
    /**
     * "late": THE ORDER IN WHICH A NODE SAYS ITS ANSWERS. At a press every open query is answered again as it stands
     * (the plugin says each anew while a press is on its way, and at every block), and what an applied press changed
     * is said a moment AFTER its receipt (an answer about a margin account waits for the wallet's rows). Absent:
     * what a press changed is said before its receipt, and nothing is said at the press.
     * "busy": ANOTHER'S TRANSACTION STANDS BEFORE THE PRESS IN ITS BLOCK (a market somebody trades in at every block).
     * A node says a block's events a transaction at a time, and the plugin says its answers again after each: UNDER
     * THE PRESS'S BLOCK every open query is first answered as it stood before the press (what the other did moves
     * nothing here), then the receipt comes, naming that block, and what the press changed is said a moment after,
     * under the same number. (A press that is refused leaves the block all the same: the other's transaction is in it.)
     */
    answers?: "late" | "busy";
    /**
     * THE BLOCK THAT FOLLOWS A PRESS: so many milliseconds after an applied press (and after what it changed was
     * said) the chain's next block is played: nothing is in it, and every open query is answered again as it stands,
     * under the new number (as the plugin says its answers at every block; nothing is said where the source is not
     * live). Absent: no block comes by itself (`tick_once` plays one, with somebody's trade in it).
     */
    next?: number;
    /**
     * "noblock": the receipts name no block (a host that says none). Absent: the receipt of an applied press names the
     * block it was applied in, the number the answers are stamped with (every answer here is stamped).
     */
    receipt?: "noblock";
};
export type Dummy = Omit<ExHooks, "markets"> & HomeHooks & {
    /** (The dummy's list is always read: what it answers is a list.) */
    markets(first: number, after: string | null): Live<Market[]>;
    /**
     * THE NEXT INTENT FAILS, whatever it is, and nothing reaches the exchange: it is answered with this refusal, as it
     * would come (`kind: text`), and with how the wallet's question ended where that is said. `times`: so many intents
     * (absent: one; 0: none any more).
     */
    fail(refused: string, undecided?: Undecided, times?: number): void;
    /**
     * WHAT AN ORDER WOULD DO CANNOT BE READ from now on: every reading asked for is answered as the live hooks answer
     * one whose read failed, with this as what failed it (`kind: text`, or a text that names no kind). Null: readings
     * are had again.
     */
    unreadable(why: string | null): void;
    /**
     * THE WALLET CANNOT SAY THE PERSON'S ROWS from now on (`show=norows` begins so): the balances, the margin accounts
     * and every reading that rests on them are answered as the plugin answers them then, failed with these words, and
     * no answer is "live". Null: the wallet says them again, and every open query is answered anew with the true rows
     * (as it is here at Refresh). `own` false: it cannot say its own list of the person's tokens either
     * (`wallet_tokens`: null), as the plugin answers on a network; else it still says that list.
     */
    rows(why: string | null, own?: boolean): void;
    /** How often a page of history older than the newest was asked for (tests and the walk). */
    asked: { history: string[] };
    /** One trade by somebody else, now. */
    tick_once(): void;
    /** The clock is moved on by so many seconds (tests). */
    advance(seconds: number): void;
    stop(): void;
};

type Part = "MARKETS" | "BOOK" | "TRADES" | "CANDLES" | "POOL" | "RATE" | "BALANCES" | "ORDERS" | "POSITIONS" | "STOPS" | "EXITS" | "HISTORY" | "STAMP" | "SESSION" | "FAVOURITES";

export const NOW = 1_797_517_800; // a fixed start (seconds), so every run is the same
export const INTERVALS = [60, 300, 900, 3600, 14400, 86400];
const MAX_ORDERS = 256;
/** How many orders one `cancel_all` cancels at the most. */
const CANCEL_ALL_MAX = 32;
const MAX_LEVELS = 32;
/** Collateral over debt that must hold after anything leaves a margin account. */
const NEEDED = 1.25;
const HOURS = 5800;
const RATE_RULE = { period: 3600, gain: 125_000, max_step: 50_000, floor: 5_000, ceiling: 5_000_000 };
const UTILISATION_TARGET = 105_573;
const NOTICE = 86_400;

const B = (v: number): bigint => BigInt(Math.max(0, Math.round(v)));
const N = (v: bigint): number => Number(v);
const min = (a: bigint, b: bigint): bigint => (a < b ? a : b);

type Lv = Level & { lendable: Quantity };
type Ord = Omit<Order, "auto" | "mode" | "cancel_repays" | "claim_repays"> & { /** This order's own permission for its one later cancel: given when it was placed or its time set, withdrawn by the person. */ autoOn: boolean; due: boolean } & { mode: Mode; earning: boolean; interest: Quantity; notice_ends: Time | null; after_notice: OrderExtra["after_notice"]; /** An order of the Margin account: what of `remaining` is a loan, taken when it was posted. */ loan: Quantity };
type Ent = Omit<Entry, "final">;
/**
 * `price`, `vol`, `size`: where a market's made-up past ends, how much it moves a minute, a usual trade. For the
 * markets of `MANY`: `drift`, how far it rose in a day (0.05: 5%; falling: under 0); `busy`, how much is traded of it
 * (1: as the four); `quiet`, the hours since its last trade; `fresh`, never traded; `like`, the market whose prices
 * it follows (the same pair at another fee).
 */
type Spec = { base: TokenId; quote: TokenId; price: number; vol: number; size: number; drift?: number; busy?: number; quiet?: number; fresh?: boolean; like?: MarketId };
/** A market as the service keeps it: reserves X, Y; the fee pot FX, FY beside them; shares T; the product K its pool keeps (X * Y when it was made and after each entry and exit). */
type M = {
    id: MarketId; base: TokenId; quote: TokenId; fee: Ppm; share: TokenId; X: bigint; Y: bigint; FX: bigint; FY: bigint; T: bigint; K: bigint;
    /** The short names its maker gave its two tokens; null: none. */ names: ShortNames | null;
    spec: Spec; bids: Lv[]; asks: Lv[]; trades: Trade[]; candles: Map<number, Candle[]>; points: Map<number, PoolPoint[]>;
    /** Fees taken since the pool's open points were last made. */ taken: Pair; borrowed: Pair; utilisation: { base: Ppm; quote: Ppm }; rate: { base: Ppm; quote: Ppm }; edge: LendingMarket["edge"];
}; // prettier-ignore

/** The trades of a market the node keeps: its ring (`ex_index::tape::TAPE`; actions.md list (16)). */
export const TAPE_KEPT = 240;

/**
 * THE PACE OF THE SAMPLE MARKET as the address says it (`?tick=`): milliseconds between two trades by others. Nothing
 * said: once a second. "off": 0, the market stands still. A number: that many, and never under 200.
 */
export const pace = (tick: string | null): number => {
    if (tick === "off") return 0;
    const ms = tick === null || tick.trim() === "" ? NaN : Number(tick);
    return Number.isFinite(ms) ? Math.max(200, Math.floor(ms)) : 1000;
};

const picture = (svg: string): string => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">${svg}</svg>`)}`;
/** A sample coin: a disc and a mark on it, as a picture's address. */
const coin = (fill: string, mark: string): string => picture(`<circle cx="16" cy="16" r="16" fill="${fill}"/>${mark}`);
/** A sample issuer's picture: a block and the issuer's letters on it. */
const issuer = (fill: string, letters: string): string =>
    picture(`<rect width="32" height="32" rx="7" fill="${fill}"/><text x="16" y="21.500" text-anchor="middle" font-family="system-ui,sans-serif" font-size="13" font-weight="700" fill="#fff">${letters}</text>`);
const DOLLAR = '<path d="M16 6v20M21 11.5c-1-2-3-2.800-5-2.800-2.800 0-5 1.500-5 3.800 0 5 10 2.500 10 7.500 0 2.300-2.200 3.800-5 3.800-2.200 0-4.200-1-5.200-3" fill="none" stroke="#fff" stroke-width="2.400" stroke-linecap="round"/>';
const COINS = {
    psi: coin("#2456d6", '<path d="M9 9v5a7 7 0 0 0 14 0V9M16 7v18" fill="none" stroke="#fff" stroke-width="2.600" stroke-linecap="round"/>'),
    usd: coin("#1f9d55", DOLLAR),
    // (the look-alike's: the same mark on a green a shade apart, with a ring)
    usd2: coin("#23a05b", DOLLAR + '<circle cx="16" cy="16" r="14" fill="none" stroke="#fff" stroke-width="1"/>'),
    btc: coin("#f7931a", '<path d="M12 8v16M12 9h6a3.500 3.500 0 0 1 0 7h-6M12 16h7a4 4 0 0 1 0 8h-7M15 6v3M19 6v3M15 23v3M19 23v3" fill="none" stroke="#fff" stroke-width="2.200" stroke-linecap="round" stroke-linejoin="round"/>'),
    sav: coin("#0f6e6e", '<path d="M8 22l5-7 4 4 7-10" fill="none" stroke="#fff" stroke-width="2.600" stroke-linecap="round" stroke-linejoin="round"/>'),
};
const ISSUERS = { mybank: issuer("#14532d", "MB"), mybanc: issuer("#7c2d12", "MC"), bridge: issuer("#1e3a8a", "BA"), ice: issuer("#334155", "IE") };

// ---------------------------------------------- `markets: "many"`
/**
 * THE TOKENS OF A NETWORK THAT LOOKS LIVE, beside the sample ones: id, handle, places, and what the wallet says of
 * each. How a token is named has every case: by the person's own label, by its issuer's name, by its handle alone;
 * with a coin and with none.
 */
const MANY_TOKENS: [TokenId, string, number, { issuer_name?: string; own_name?: string; coin?: string }][] = [
    [21, "eurobank.eur", 4, { issuer_name: "Euro" }],
    [22, "goldgram.gold", 4, { issuer_name: "Gold Gram", coin: coin("#b07d12", '<path d="M8.5 21.5l3-10h9l3 10z" fill="#fff"/>') }],
    [23, "kite", 4, { coin: coin("#2b83b8", '<path d="M16 5.5l6.5 8.5L16 26.5 9.5 14z" fill="#fff"/>') }],
    [24, "mesa-coffee.card", 2, { issuer_name: "Mesa Coffee", own_name: "Coffee card" }],
    [25, "nova.energy", 4, { issuer_name: "Nova Energy", coin: coin("#5b3fb5", '<path d="M16 5l2.7 8.3L27 16l-8.3 2.7L16 27l-2.7-8.3L5 16l8.3-2.7z" fill="#fff"/>') }],
    [26, "oak", 4, {}],
    [27, "wrenlabs.wren", 4, { issuer_name: "Wren Labs" }],
    [28, "tidewater.coop", 4, { issuer_name: "Tidewater Co-op", own_name: "Co-op shares", coin: coin("#0f8a7a", '<path d="M7 13.5c3-3 6 3 9 0s6 3 9 0M7 19.5c3-3 6 3 9 0s6 3 9 0" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>') }],
    [29, "luma.solar", 4, { issuer_name: "Luma Solar", coin: coin("#c2562b", '<circle cx="16" cy="16" r="5.2" fill="#fff"/><path d="M16 5.5v3M16 23.5v3M5.5 16h3M23.5 16h3M8.6 8.6l2.1 2.1M21.3 21.3l2.1 2.1M8.6 23.4l2.1-2.1M21.3 10.7l2.1-2.1" stroke="#fff" stroke-width="2.2" stroke-linecap="round"/>') }],
];
/**
 * ITS MARKETS, beside the six: a dozen assets priced in four tokens, rising, falling and flat; one pair at a second
 * fee (28, which follows market 1's prices); markets of pool shares (29, 30, as 4 is); one that has not traded for
 * days (22) and one never traded (31). Id, what it is, its fee, the short names its maker gave its two tokens.
 */
const MANY: [MarketId, Spec, Ppm, ShortNames][] = [
    [11, { base: 3, quote: 21, price: 59000, vol: 0.0014, size: 0.3, drift: 0.012, busy: 0.6 }, 1000, { base: "BTC", quote: "EUR" }],
    [12, { base: 4, quote: 3, price: 0.05, vol: 0.0012, size: 6, drift: -0.008, busy: 0.5 }, 1500, { base: "ETH", quote: "BTC" }],
    [13, { base: 1, quote: 3, price: 0.0000039, vol: 0.0025, size: 40000, drift: 0.021, busy: 0.4 }, 3000, { base: "PSI", quote: "BTC" }],
    [14, { base: 21, quote: 2, price: 1.085, vol: 0.00006, size: 9000, drift: 0.0004, busy: 1.2 }, 500, { base: "EUR", quote: "USD" }],
    [15, { base: 22, quote: 2, price: 84.2, vol: 0.0007, size: 40, drift: 0.031, busy: 0.7 }, 2000, { base: "GOLD", quote: "USD" }],
    [16, { base: 22, quote: 3, price: 0.001316, vol: 0.0009, size: 25, drift: 0.02, busy: 0.15 }, 2000, { base: "GOLD", quote: "BTC" }],
    [17, { base: 23, quote: 1, price: 12.4, vol: 0.004, size: 800, drift: 0.18, busy: 1.1 }, 3000, { base: "KITE", quote: "PSI" }],
    [18, { base: 23, quote: 2, price: 3.1, vol: 0.0035, size: 600, drift: 0.16, busy: 0.3 }, 3000, { base: "KITE", quote: "USD" }],
    [19, { base: 24, quote: 1, price: 0.82, vol: 0.0022, size: 5000, drift: -0.045, busy: 0.25 }, 5000, { base: "MESA", quote: "PSI" }],
    [20, { base: 25, quote: 2, price: 0.0462, vol: 0.0038, size: 150000, drift: -0.11, busy: 0.9 }, 2500, { base: "NOVA", quote: "USD" }],
    [21, { base: 25, quote: 1, price: 0.185, vol: 0.0036, size: 90000, drift: -0.1, busy: 0.3 }, 2500, { base: "NOVA", quote: "PSI" }],
    [22, { base: 26, quote: 2, price: 7.45, vol: 0.001, size: 300, busy: 0.2, quiet: 60 }, 3000, { base: "OAK", quote: "USD" }],
    [23, { base: 28, quote: 2, price: 1.92, vol: 0.0018, size: 2500, drift: 0.052, busy: 0.35 }, 3000, { base: "TIDE", quote: "USD" }],
    [24, { base: 28, quote: 3, price: 0.00003, vol: 0.002, size: 2000, drift: 0.04, busy: 0.08 }, 3000, { base: "TIDE", quote: "BTC" }],
    [25, { base: 29, quote: 2, price: 0.331, vol: 0.0026, size: 20000, drift: -0.027, busy: 0.45 }, 2500, { base: "LUMA", quote: "USD" }],
    [26, { base: 29, quote: 1, price: 1.324, vol: 0.0028, size: 12000, drift: -0.02, busy: 0.12 }, 2500, { base: "LUMA", quote: "PSI" }],
    [27, { base: 1, quote: 21, price: 0.2304, vol: 0.0028, size: 30000, drift: 0.01, busy: 0.2 }, 3000, { base: "PSI", quote: "EUR" }],
    [28, { base: 3, quote: 2, price: 64000, vol: 0.0016, size: 0.1, busy: 0.1, like: 1 }, 3000, { base: "BTC", quote: "USD" }],
    [29, { base: 6, quote: 2, price: 6400, vol: 0.0011, size: 3, drift: 0.004, busy: 0.06 }, 1500, { base: "ETHUSD", quote: "USD" }],
    [30, { base: 7, quote: 1, price: 2, vol: 0.0006, size: 20000, drift: 0.002, busy: 0.04 }, 3000, { base: "PSIUSD", quote: "PSI" }],
    [31, { base: 27, quote: 1, price: 0.5, vol: 0.002, size: 1000, fresh: true }, 10000, { base: "WREN", quote: "PSI" }],
];

export function makeDummy(options: DummyOptions = {}): Dummy {
    const many = options.markets === "many";
    const show = options.show ?? "";
    const marginShow = options.margin ?? null;
    const stage2 = !!options.stage2 || marginShow !== null;
    /**
     * A FORCED COVER starts where collateral is worth 1.055 x the debt (5.5% over break-even: the tested design's
     * figure, the market's own parameter) on the margin screens of 2026-12-20; the design before them had one figure for both.
     */
    const RULES: Rules = { needed: NEEDED, closes: marginShow ? 1.055 : NEEDED };
    /** What a forced cover charges, of what it sells (ppm). */
    const COVER_CHARGE = 1000;
    /**
     * `covered`: A TRADE BACK AFTER THE FORCED COVER PAYS OVER THE FEE. The exchange sold base into the pool; whoever
     * buys base there next is held to the price before that sale, and the pool keeps the difference: it is charged with
     * the fee and said apart (`Quote.surcharge`, inside `Quote.fee`), as the plugin says it. Of what the purchase
     * trades (ppm). The mock-up keeps that time open for as long as the state is shown.
     */
    const COVER_SURCHARGE = 9000;
    const delay = options.delay ?? 0;
    const minTake = options.minTake ?? 10_000n;
    const T0 = Date.now();
    let skew = 0;
    const now = (): Time => skew + (options.frozen ? NOW : NOW + Math.floor((Date.now() - T0) / 1000));

    let seed = 42;
    const rnd = () => {
        seed |= 0;
        seed = (seed + 0x6d2b79f5) | 0;
        let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };

    // ------------------------------------------------------------ tokens
    // THE SAMPLE TOKENS are as tokens are: a handle of an issuer and a name, no capitals, of any length the token
    // service allows (Tokens core/src/name.rs: an issuer's text of at most 28 characters, a dot, a name of at most 18:
    // 47 at the longest). This stands in for the WALLET, whose answer for a token says, each apart: the person's own
    // label, the name its issuer gave it, its coin and its issuer's picture.
    type Said = { issuer_name?: string; own_name?: string; coin?: string; issuer_coin?: string };
    const token = (id: TokenId, handle: string, precision: number, said: Said = {}): TokenInfo =>
        ({ id, name: handle, precision, listable: true, own_name: said.own_name ?? null, issuer_name: said.issuer_name ?? null, coin: said.coin ?? null, issuer_coin: said.issuer_coin ?? null }); // prettier-ignore
    /** A pool's shares are a token of their own, which the wallet knows by its issuer and its number: the page names it by its market. */
    const shareToken = (id: TokenId, precision: number): TokenInfo => ({ id, name: `ex.#${id}`, precision, listable: true });
    const tokens: TokenInfo[] = [
        token(1, "psi", 4, { coin: COINS.psi }), // the handle alone: no issuer, no name but the handle
        token(2, "mybank.usd", 4, { issuer_name: "US Dollar", coin: COINS.usd, issuer_coin: ISSUERS.mybank }),
        token(3, "bridge-a.btc-main", 8, { issuer_name: "Bitcoin", coin: COINS.btc, issuer_coin: ISSUERS.bridge }),
        token(4, "etherfund.eth", 8, { issuer_name: "Ether", own_name: "My ether" }), // the person's own label; no picture of either
        shareToken(5, 8),
        shareToken(6, 8),
        shareToken(7, 4),
        shareToken(8, 8),
        // A LOOK-ALIKE of token 2: another issuer's token of the same name and nearly the same coin.
        token(9, "mybanc.usd", 4, { issuer_name: "US Dollar", coin: COINS.usd2, issuer_coin: ISSUERS.mybanc }),
        // the longest handles there can be
        token(10, "intercontinentalexchange+255.usd-savings-2027-a", 4, { issuer_name: "Savings Dollar 2027", coin: COINS.sav, issuer_coin: ISSUERS.ice }),
        token(11, "bridge-a-custody-trust.btc-main-settled", 8),
        shareToken(12, 8),
        shareToken(13, 4),
        ...(options.markets === "alike" ? [shareToken(14, 8)] : []),
        ...(options.markets === "twin" ? [shareToken(15, 8)] : []),
    ];
    if (many) tokens.push(...MANY_TOKENS.map(([id, handle, precision, said]) => token(id, handle, precision, said)));
    const tok = (id: TokenId) => tokens.find((t) => t.id === id)!;
    // (`tokens: "long"`: the margin market's quote token by a long label of the person's own; its base token's short name is at the limit, below)
    if (options.tokens === "long") tok(2).own_name = "My dollar savings";
    const unit = (id: TokenId) => 10 ** tok(id).precision;
    const SPEC: Record<number, Spec> = {
        1: { base: 3, quote: 2, price: 64000, vol: 0.0016, size: 0.6 },
        2: { base: 4, quote: 2, price: 3200, vol: 0.0022, size: 9 },
        3: { base: 1, quote: 2, price: 0.25, vol: 0.003, size: 60000 },
        4: { base: 5, quote: 2, price: 128000, vol: 0.0012, size: 0.25 }, // a market whose base is the first market's pool's share token
        5: { base: 11, quote: 10, price: 64100, vol: 0.0014, size: 0.4 }, // between the two longest handles
        6: { base: 9, quote: 2, price: 1.0002, vol: 0.0004, size: 9000 }, // the look-alike against what it looks like
        7: { base: 3, quote: 9, price: 63950, vol: 0.0018, size: 0.3 }, // (`markets: "alike"`) the first market's coin against the look-alike dollar
        8: { base: 3, quote: 2, price: 64010, vol: 0.0016, size: 0.2 }, // (`markets: "twin"`) the first market's two tokens again, at another fee
    };
    // THE SHORT NAMES the maker of each sample market gave its two tokens. The look-alike's maker called both "USD":
    // what tells the two apart is their coins, and their handles where the page writes them whole.
    const NAMES: Record<number, ShortNames> = {
        1: { base: "BTC", quote: "USD" },
        2: { base: "ETH", quote: "USD" },
        3: { base: "PSI", quote: "USD" },
        4: { base: "BTCUSD", quote: "USD" },
        5: { base: "BTCS", quote: "USD27" },
        6: { base: "USD", quote: "USD" },
        7: { base: "BTC", quote: "USD" }, // its maker's names are the first market's: the two read alike in a list
        8: { base: "BTC", quote: "USD" },
    };
    if (options.tokens === "long") NAMES[1] = { base: "BTCONPSI", quote: "USD" };
    type Pr = { base: TokenId; quote: TokenId };
    const scale = (s: Pr) => unit(s.quote) / unit(s.base);
    /** A price in units, as an exact enough fraction of atoms. */
    const ratioOf = (price: number, s: Pr): Ratio => ({ quote: B(price * scale(s) * 2 ** 30) || 1n, base: 1n << 30n });
    const priceOf = (p: Price, s: Pr) => (p.m * 2 ** p.x) / scale(s);
    const gridOf = (price: number, s: Pr, side: Side = "BUY"): Price => restsAt(ratioOf(price, s), side) ?? { m: 512, x: 0 };

    // ------------------------------------------------------- generators
    function levels(id: MarketId, side: Side, n: number): Lv[] {
        const s = SPEC[id], d = side === "SELL" ? 1 : -1, out: Lv[] = []; // prettier-ignore
        let p = step(gridOf(s.price, s), side === "SELL" ? 1 : 0);
        if (side === "BUY" && priceOf(p, s) >= s.price) p = step(p, -1);
        for (let i = 0; i < n; i++) {
            const base = s.size * (0.25 + rnd() * 0.9) * (1 + Math.min(i, 16) * 0.12), px = priceOf(p, s); // prettier-ignore
            const atoms = side === "SELL" ? base * unit(s.base) : base * px * unit(s.quote);
            out.push({ side, price: p, remaining: B(atoms), lendable: B(atoms * (0.5 + rnd() * 0.4)) });
            p = step(p, d * (i < 14 ? 1 : i < 30 ? 3 : 8)); // further from the price, orders sit further apart
        }
        return out;
    }
    function makeCandles(id: MarketId, interval: number, n: number): Candle[] {
        const s = SPEC[id];
        if (!s || !n) return [];
        const ub = B(unit(s.base)), uq = unit(s.quote), rows: Candle[] = []; // prettier-ignore
        const save = seed;
        seed = (s.like ?? id) * 1000 + interval;
        const k = s.vol * Math.sqrt(interval / 60), t = now(), last = t - (t % interval); // prettier-ignore
        // (the markets of `MANY`: a price far under one atom's worth is said finely; a day's drift; how much is traded; the candles since the last trade are not there)
        // (a day's drift is the last day's: the days before it moved a quarter as much)
        const fine = id > 10 ? 1_000_000 : 1, drift = (((s.drift ?? 0) * interval) / 86400) * (interval < 86400 ? 1 : 0.25), busy = s.busy ?? 1, since = s.quiet ? Math.ceil((s.quiet * 3600) / interval) : 0; // prettier-ignore
        let c = s.price;
        const pr = (v: number): Ratio => ({ base: ub * BigInt(fine), quote: B(v * uq * fine) });
        for (let i = 0; i < n; i++) {
            // built newest first, walking back in time
            const o = c / (1 + (rnd() - 0.5) * 2 * k + drift), hi = Math.max(o, c) * (1 + rnd() * k * 0.6), lo = Math.min(o, c) * (1 - rnd() * k * 0.6); // prettier-ignore
            const vb = s.size * (0.3 + rnd() * 2.2) * Math.sqrt(interval / 60) * busy;
            // a time with no trade has no candle
            if (!(i > 3 && rnd() < 0.04)) rows.push({ start: last - (i + since) * interval, open: pr(o), high: pr(hi), low: pr(lo), close: pr(c), base: B(vb * unit(s.base)), quote: B(vb * c * uq) });
            c = o;
        }
        seed = save;
        return rows;
    }
    function makeTrades(id: MarketId, n: number): Trade[] {
        const s = SPEC[id], out: Trade[] = []; // prettier-ignore
        let p = s.price, t = NOW - 3 - (s.quiet ?? 0) * 3600; // prettier-ignore
        for (let i = 0; i < n; i++) {
            const side: Side = rnd() < 0.5 ? "BUY" : "SELL", base = s.size * (0.02 + rnd() * 0.5); // prettier-ignore
            out.push({ seq: (BigInt(48213 - i * 2) << 32n) | 1n, side, base: B(base * unit(s.base)), quote: B(base * p * unit(s.quote)), time: t, cover: false });
            p *= 1 + (rnd() - 0.5) * s.vol;
            t -= 2 + Math.floor(rnd() * 40);
            rnd(); // (the mock drew the pool's part here: kept, so the rows that follow are the mock's)
        }
        return out;
    }

    // -------------------------------------------------------- the state
    const markets = new Map<MarketId, M>();
    const newMarket = (id: MarketId, s: Spec, fee: Ppm, X: bigint, Y: bigint, share: TokenId, names: ShortNames | null): M => ({
        id, base: s.base, quote: s.quote, fee, share, names, X, Y, FX: 0n, FY: 0n, T: X, K: X * Y, spec: s, bids: [], asks: [], trades: [], candles: new Map(), points: new Map(),
        taken: { base: 0n, quote: 0n }, borrowed: { base: 0n, quote: 0n }, utilisation: { base: 0, quote: 0 }, rate: { base: 0, quote: 0 }, edge: { bid: null, ask: null },
    }); // prettier-ignore
    for (const id of options.markets === "alike" ? [1, 2, 3, 4, 5, 6, 7] : options.markets === "twin" ? [1, 2, 3, 4, 5, 6, 8] : [1, 2, 3, 4, 5, 6]) {
        const s = SPEC[id], pb = s.size * 70; // prettier-ignore
        const m = newMarket(id, s, id === 8 ? 3000 : [0, 1000, 1500, 3000][id] || 1000, B(pb * unit(s.base)), B(pb * s.price * unit(s.quote)), id <= 4 ? 4 + id : 7 + id, NAMES[id]);
        // (the two markets of the long and the look-alike handles draw from a seed of their own: what the others are is as it was)
        const save = seed;
        if (id > 4) seed = 7000 + id;
        m.bids = levels(id, "BUY", 48);
        m.asks = levels(id, "SELL", 48);
        m.trades = makeTrades(id, 30);
        if (id > 4) seed = save;
        markets.set(id, m);
    }
    /** The markets with a made-up past: candles, and so a pool's history. */
    const seeded = new Set<MarketId>([1, 2, 3, 4, 5, 6]);
    if (many) {
        // (each from a seed of its own: the six are the same markets with and without these)
        const save = seed;
        for (const [id, s, fee, names] of MANY) {
            seed = id * 7919;
            SPEC[id] = s;
            tokens.push(shareToken(100 + id, tok(s.base).precision));
            const pb = s.size * 70;
            const m = newMarket(id, s, fee, B(pb * unit(s.base)), B(pb * s.price * unit(s.quote)), 100 + id, names);
            if (!s.fresh) {
                m.bids = levels(id, "BUY", 32);
                m.asks = levels(id, "SELL", 32);
                m.trades = makeTrades(id, 30);
                seeded.add(id);
            }
            markets.set(id, m);
        }
        seed = save;
    }
    // (A network with no market yet: none of these is on it. One made there is.)
    const none = options.markets === "none";
    const absent = new Set<MarketId>(none ? markets.keys() : []);
    const listedMarkets = () => [...markets.values()].filter((m) => !absent.has(m.id));
    const M_ = (id: MarketId) => markets.get(id)!;
    const poolOf = (token: TokenId) => [...markets.values()].find((m) => m.share === token);

    let user: string | null = show === "signedout" ? null : "alice42";
    const spot = new Map<TokenId, bigint>([[2, 250_000_000n], [3, 75_000_000n], [4, 400_000_000n], [1, 120_000_000n], [5, 1_200_000_000n], [11, 30_000_000n]]); // prettier-ignore
    const wallet = new Map<TokenId, bigint>([[1, 500_000_000n], [2, 820_000_000n], [3, 25_000_000n], [9, 640_000_000n], [10, 90_000_000n]]); // prettier-ignore
    // (`many`: shares of a pool in a market where the person has no order, and three markets starred)
    if (many) spot.set(115, 1_400_000n);
    const stars = new Set<MarketId>(many && show !== "empty" && show !== "waiting" ? [3, 11, 17] : []);
    const margin = new Map<TokenId, bigint>(stage2 ? [[2, 80_000_000n]] : []);
    const borrowed = new Map<TokenId, bigint>();
    const MARGIN_MARKET = 1; // in this simulation the Margin account belongs to one market
    /**
     * THE PLUGIN'S OWN RECORD of the person's margin trades: how much base the position is (over 0: long; under: short)
     * and the average price it was opened at.
     */
    const record = { size: 0, entry: 0 };
    let orders: Ord[] = [];
    let stops: Stop[] = [];
    let exits: Exit[] = [];
    const entries: Ent[] = []; // newest first
    let block = 48213;
    let nextOrder = 9500n;
    let nextSeq = 1000n;
    let nextTx = 1;
    const live = show !== "busy"; // (whether the node follows the subscription: the node's to say)
    const asked = { history: [] as string[] };
    let reads = show !== "nowallet";
    /** Nothing at the exchange, no order, no history. */
    const bare = show === "empty" || show === "waiting" || none;

    const get = (map: Map<TokenId, bigint>, id: TokenId) => map.get(id) ?? 0n;
    const add = (map: Map<TokenId, bigint>, id: TokenId, v: bigint) => {
        const next = get(map, id) + v;
        if (next > 0n) map.set(id, next);
        else map.delete(id);
    };
    const offers = (o: { market: MarketId; side: Side }) => (o.side === "SELL" ? M_(o.market).base : M_(o.market).quote);
    const receives = (o: { market: MarketId; side: Side }) => (o.side === "SELL" ? M_(o.market).quote : M_(o.market).base);

    function makeOrder(id: bigint, mk: MarketId, side: Side, away: number, base: number, filled: number, lend: boolean, expires: Time | null): Ord {
        const s = SPEC[mk], sell = side === "SELL"; // prettier-ignore
        const p = step(gridOf(s.price, s), sell ? away + 1 : -away), px = priceOf(p, s), left = base * (1 - filled); // prettier-ignore
        return {
            id, market: mk, side, kind: lend && stage2 ? "LEND" : "STANDARD", price: p, remaining: sell ? B(left * unit(s.base)) : B(left * px * unit(s.quote)),
            claimable: sell ? B(base * filled * px * unit(s.quote)) : B(base * filled * unit(s.base)), expires, open: true, autoOn: true, due: false,
            mode: "SPOT", earning: false, interest: lend && stage2 ? B(left * (sell ? unit(s.base) : px * unit(s.quote)) * 0.0021) : 0n, notice_ends: null, after_notice: null, loan: 0n,
        }; // prettier-ignore
    }
    function addToLevel(mk: MarketId, side: Side, price: Price, amount: bigint, lendable: boolean) {
        const m = M_(mk), list = side === "SELL" ? m.asks : m.bids; // prettier-ignore
        let l = list.find((l) => samePrice(l.price, price));
        if (!l) {
            l = { side, price, remaining: 0n, lendable: 0n };
            list.push(l);
            list.sort((a, b) => (side === "SELL" ? rank(a.price) - rank(b.price) : rank(b.price) - rank(a.price)));
        }
        l.remaining += amount;
        if (lendable) l.lendable = l.lendable + amount > 0n ? l.lendable + amount : 0n;
        if (l.remaining <= 0n) list.splice(list.indexOf(l), 1);
    }
    const poolOf_ = (m: M): Pool => ({ base: m.X, quote: m.Y, fee_base: m.FX, fee_quote: m.FY, shares: m.T });
    const poolPrice = (m: M) => (m.X > 0n ? N(m.Y) / N(m.X) / scale(m) : m.spec.price);
    /** What `shares` of a pool are: their part of the reserves and of the fee pot, rounded down. */
    const worth = (m: M, shares: bigint): Pair => (m.T > 0n ? { base: ((m.X + m.FX) * shares) / m.T, quote: ((m.Y + m.FY) * shares) / m.T } : { base: 0n, quote: 0n });

    // ------------------------------------------------- history (entries)
    /**
     * ONE LINE AN ACTION OF THE PERSON'S: a trade they made as the taker (FILL, at the deal's average price), proceeds
     * of their orders paid to them (PAYOUT), a deposit or a withdrawal, a pool entry or exit. Nothing for an order that
     * only rests, for a cancel that pays no proceeds, or for a fill of their resting order (the order's own row says
     * what rests and what is ready to collect).
     */
    /** `index`: the lines of the person's actions that are not said yet, newest first (deposits and withdrawals are the wallet's: never among them). */
    let unsaid: Ent[] = [];
    let seeding = true;
    /**
     * THE LEAST LOAN of a token in the margin market (one action may not borrow less): a hundredth of a token; in
     * "small", 100 USD or 0.0016 BTC, which is more than that account's 20 USD carries.
     */
    const leastLoan = (token: TokenId): Quantity => (marginShow === "small" ? B((token === 2 ? 100 : 0.0016) * unit(token)) : B(unit(token) / 100));
    function log(what: What, row: Partial<Ent> & { token: TokenId; amount: Quantity; incoming: boolean }, at?: Time) {
        const avg = what === "FILL" && row.base && row.quote ? { quote: row.quote, base: row.base } : null;
        const e: Ent = { seq: nextSeq++, time: at ?? now(), what, market: null, side: null, order: null, base: null, quote: null, fee: null, fee_token: null, avg, memo: "", mode: null, borrowed: null, repaid: null, interest: null, loan_token: null, to: null, ...row };
        if (options.index && !seeding && what !== "DEPOSIT" && what !== "WITHDRAW") return void unsaid.unshift(e);
        entries.unshift(e);
    }
    /** A pool entered or left: one line. What was paid into it for the shares (out of the exchange balance) or out of it for them, of each token. */
    const pooled = (what: "ENTER" | "EXIT", market: MarketId, of: { base: TokenId; quote: TokenId }, base: Quantity, quote: Quantity, at?: Time) =>
        log(what, { market, token: base > 0n ? of.base : of.quote, amount: base > 0n ? base : quote, incoming: what === "EXIT", base: base > 0n ? base : null, quote: quote > 0n ? quote : null }, at); // prettier-ignore
    /** Proceeds of the person's orders paid to them by ONE action: one line, summed by token; of one order, or of several (`order` null). */
    function paidOut(paid: { o: Ord; amount: Quantity }[], order: bigint | null) {
        const got = paid.filter((p) => p.amount > 0n);
        if (!got.length) return;
        const m = M_(got[0].o.market), of = (token: TokenId) => got.reduce((sum, p) => sum + (receives(p.o) === token ? p.amount : 0n), 0n); // prettier-ignore
        const base = of(m.base), quote = of(m.quote); // prettier-ignore
        log("PAYOUT", { market: m.id, order, token: base > 0n ? m.base : m.quote, amount: base > 0n ? base : quote, incoming: true, base: base > 0n ? base : null, quote: quote > 0n ? quote : null });
    }
    /**
     * `covered`: A FORCED COVER THAT HAS HAPPENED. A long of 0.1 BTC came to where its collateral was worth 1.055 x what
     * it owed (the price fell to the low of the hour before this one: the chart shows it), and SOME of it was sold to
     * repay some of the loan: 0.021 BTC left the account, the cover's charge in it (counted in BTC, the token sold),
     * and the rest was sold at that price; all it brought paid the loan down. `owed`: what is still owed after it.
     */
    const cover = (() => {
        if (marginShow !== "covered") return null;
        const k = M_(MARGIN_MARKET), hour = series(k, 3600)[1], held = 0.1, sold = 0.021; // prettier-ignore
        const price = Math.round((N(hour.low.quote) / N(hour.low.base) / scale(k)) * 100) / 100;
        const charge = (sold * COVER_CHARGE) / 1e6, repaid = (sold - charge) * price; // prettier-ignore
        return { time: hour.start + 3360, price, sold, charge, repaid, left: held - sold, owed: (held * price) / RULES.closes - repaid };
    })();
    // (the cover on the market's tape, AS THE PLUGIN SAYS ONE: a marked row with a number of its own among the trades',
    // at the cover's own second: what was sold after its charge, for what that paid back, so the cover's own average
    // price. It is no trade: the last price, the day's figures and the candles are as they would be without it.)
    if (cover) {
        const k = M_(MARGIN_MARKET), older = k.trades.findIndex((t) => t.time < cover.time), i = older < 0 ? k.trades.length : older; // prettier-ignore
        k.trades.splice(i, 0, { seq: BigInt(48214 - i * 2) << 32n, side: "SELL", base: B((cover.sold - cover.charge) * unit(3)), quote: B(cover.repaid * unit(2)), time: cover.time, cover: true });
    }
    if (user && !bare) {
        // older rows first (keys rise with time): a long tail of fills, then the mock's rows
        const save = seed;
        seed = 9001;
        for (let i = 70; i > 0; i--) {
            const mk = 1 + (i % 3), s = SPEC[mk], side: Side = rnd() < 0.5 ? "BUY" : "SELL", base = s.size * (0.02 + rnd() * 0.2), px = s.price * (1 + (rnd() - 0.5) * 0.05); // prettier-ignore
            const b = B(base * unit(s.base)), q = B(base * px * unit(s.quote)); // prettier-ignore
            log("FILL", { market: mk, side, token: side === "BUY" ? s.base : s.quote, amount: side === "BUY" ? b : q, incoming: true, base: b, quote: q, fee: feeOf(side === "SELL" ? b : q, 1000) }, NOW - 90000 - i * 5400);
        }
        seed = save;
        log("DEPOSIT", { token: 3, amount: 100_000_000n, incoming: true }, NOW - 86460);
        log("DEPOSIT", { token: 2, amount: 300_000_000n, incoming: true }, NOW - 86400);
        pooled("ENTER", 1, SPEC[1], 1_200_000n, 768_000_000n, NOW - 40000);
        log("FILL", { market: 2, side: "SELL", token: 2, amount: 15_990_000n, incoming: true, base: 50_000_000n, quote: 15_990_000n, fee: 50_051n }, NOW - 9100);
        log("PAYOUT", { market: 1, order: 9098n, token: 3, amount: 4_000_000n, incoming: true, base: 4_000_000n }, NOW - 5400);
        log("FILL", { market: 1, side: "BUY", token: 3, amount: 10_000_000n, incoming: true, base: 10_000_000n, quote: 63_984_400n, fee: 64_049n }, NOW - 2600);
        // (the forced cover's one line, AS THE PLUGIN SAYS ONE: what was sold, the charge in it; what that paid back of
        // the loan, in the loan's token; the cover's own price; the charge, in atoms of the token sold)
        if (cover) {
            const base = B(cover.sold * unit(3)), quote = B(cover.repaid * unit(2)); // prettier-ignore
            log("FORCED_COVER", { market: MARGIN_MARKET, side: "SELL", token: 2, amount: quote, incoming: false, base, quote, fee: B(cover.charge * unit(3)), fee_token: 3, avg: { quote, base }, mode: "MARGIN", borrowed: 0n, repaid: quote, interest: null, loan_token: 2 }, cover.time);
        }
        if (options.markets === "twin") log("FILL", { market: 8, side: "BUY", token: 3, amount: 2_000_000n, incoming: true, base: 2_000_000n, quote: 12_802_000n, fee: 38_406n }, NOW - 2000);
    }
    seeding = false;
    /** A record is final when its time is not after that of the last final block: here, two seconds back. */
    const finalTime = () => now() - 2;

    // ------------------------------------------------------ the person's
    if (user && !bare) {
        orders = [
            makeOrder(9101n, 1, "BUY", 2, 0.05, 0, true, null),
            makeOrder(9102n, 1, "BUY", 15, 0.12, 0.35, true, NOW + 4 * 86400 + 3600),
            makeOrder(9107n, 1, "SELL", 3, 0.08, 0, false, NOW + 6 * 86400),
            makeOrder(9110n, 2, "SELL", 2, 1.5, 0, false, null),
        ];
        if (show === "expiring") {
            orders[2].expires = NOW + 2;
            // (this one the person asked to be asked about: its permission is withdrawn)
            Object.assign(orders[0], { expires: NOW + 3, autoOn: false });
        }
        if (options.markets === "twin") { orders.push(makeOrder(9115n, 8, "BUY", 4, 0.03, 0, false, null)); spot.set(15, 40_000_000n); } // prettier-ignore
        if (show === "busy") for (let i = orders.length; i < MAX_ORDERS; i++) orders.push(makeOrder(9200n + BigInt(i), 1, i % 2 ? "SELL" : "BUY", 6 + ((i >> 1) % 60), 0.002 + (i % 7) * 0.001, 0, false, NOW + (2 + (i % 5)) * 86400));
        if (stage2) stops = [{ id: "s311", market: 1, side: "SELL", trigger: ratioOf(61000, SPEC[1]), amount: 10_000_000n, worst_price: ratioOf(60500, SPEC[1]), at_least: 0n, state: "ARMED", made: NOW - 7200, device: "this", here: true, watching: true, tx: null, refused: null }];
        // the person's own orders are part of the book's levels
        for (const o of orders) addToLevel(o.market, o.side, o.price, o.remaining, o.kind === "LEND");
    }
    if (bare) { spot.clear(); margin.clear(); } // prettier-ignore
    if (stage2 && show === "position") { margin.clear(); margin.set(3, 50_000_000n); margin.set(2, 4_000_000n); borrowed.set(2, 208_330_000n); } // prettier-ignore
    if (stage2 && show === "risk") { margin.clear(); margin.set(3, 50_000_000n); borrowed.set(2, 250_000_000n); } // prettier-ignore
    // The margin screens of 2026-12-20: the person's margin account in BTC/USD (64,000), as the address asks (`MarginShow`).
    if (marginShow) {
        const usd = (v: number) => B(v * unit(2)), btc = (v: number) => B(v * unit(3)); // prettier-ignore
        margin.clear();
        borrowed.clear();
        stops = [];
        if (!user || marginShow === "empty") margin.clear();
        else if (marginShow === "none") margin.set(2, usd(1000));
        else if (marginShow === "small") margin.set(2, usd(20));
        else if (marginShow === "short") {
            margin.set(2, usd(9600));
            borrowed.set(3, btc(0.1));
            Object.assign(record, { size: -0.1, entry: 65200 });
        } else if (marginShow === "waiting") {
            // 0.05 BTC of the person's own is the collateral; the 2,500 USD of the order are a loan, taken when it was posted
            margin.set(3, btc(0.05));
            borrowed.set(2, usd(2500));
            const o: Ord = { ...makeOrder(9120n, MARGIN_MARKET, "BUY", 31, 0.04, 0, false, null), remaining: usd(2500), mode: "MARGIN", loan: usd(2500) };
            orders.push(o);
            addToLevel(o.market, o.side, o.price, o.remaining, false);
        } else if (cover) {
            // what the forced cover left: less held, less owed; the record's entry price is the position's still
            margin.set(3, btc(cover.left));
            borrowed.set(2, usd(cover.owed));
            Object.assign(record, { size: cover.left, entry: 66400 });
        } else {
            margin.set(3, btc(marginShow === "both" ? 0.10004623 : 0.1));
            if (marginShow === "both") margin.set(2, usd(0.4623));
            borrowed.set(2, usd(marginShow === "edge" ? 5250 : marginShow === "risk" ? 5900 : 4000));
            Object.assign(record, { size: 0.1, entry: marginShow === "edge" ? 66900 : marginShow === "risk" ? 68500 : 62500 });
            if (marginShow === "stops") {
                const stop = (id: string, kind: "STOP" | "TAKE_PROFIT", at: number, worst: number, made: Time): Stop => ({ id, market: MARGIN_MARKET, side: "SELL", trigger: ratioOf(at, SPEC[1]), amount: 9_980_000n, worst_price: ratioOf(worst, SPEC[1]), at_least: 0n, state: "ARMED", made, device: "this", here: true, watching: true, tx: null, refused: null, mode: "MARGIN", kind });
                stops = [stop("s402", "TAKE_PROFIT", 72000, 71640, NOW - 3500), stop("s401", "STOP", 58000, 57710, NOW - 3600)];
            }
        }
    }

    // ------------------------------------------ stage 2: rates and margin
    const simCache = new Map<string, { u: number[]; r: number[]; start: number }>();
    /** The rate's history, made BY THE RULE: an hourly utilisation that swings about its target, and a rate stepped from it once an hour. */
    function sim(id: MarketId, token: TokenId) {
        const k = id + ":" + token, have = simCache.get(k); // prettier-ignore
        if (have) return have;
        const d0 = UTILISATION_TARGET / 1e6, g = RATE_RULE.gain / 1e6, cap = RATE_RULE.max_step / 1e6, save = seed; // prettier-ignore
        seed = id * 131 + token * 17;
        const u: number[] = [], r: number[] = [], end = NOW - (NOW % 3600), ph = rnd() * 6; // prettier-ignore
        let d = d0, rate = 50000; // prettier-ignore
        for (let h = 0; h < HOURS; h++) {
            d += 0.2 * (d0 * (1 + 0.2 * Math.sin(h / 13 + ph) + 0.1 * Math.sin(h / 4 + ph)) - d) + d0 * 0.02 * (rnd() - 0.5);
            d = Math.max(0.01, d);
            if (h) rate = Math.min(RATE_RULE.ceiling, Math.max(RATE_RULE.floor, rate * (1 + Math.min(cap, Math.max(-cap, (g * (d - d0)) / d0)))));
            u.push(d);
            r.push(rate);
        }
        seed = save;
        const made = { u, r, start: end - (HOURS - 1) * 3600 };
        simCache.set(k, made);
        return made;
    }
    type RateRow = { time: Time; rate: Ppm; utilisation: Ppm };
    function rates(id: MarketId, token: TokenId, iv: number, n: number): RateRow[] {
        const S = sim(id, token), t = now(), last = t - (t % iv), rows: RateRow[] = []; // prettier-ignore
        for (let i = 0; i < n; i++) {
            const time = last - i * iv, f = Math.min(HOURS - 1, (time - S.start) / 3600), h = Math.floor(f); // prettier-ignore
            if (h < 0) break;
            const d = h + 1 < HOURS ? S.u[h] + (S.u[h + 1] - S.u[h]) * (f - h) : S.u[h];
            rows.push({ time, rate: Math.round(S.r[h]), utilisation: Math.round(d * 1e6) });
        }
        return rows;
    }
    if (stage2)
        for (const m of markets.values()) {
            const ub = rates(m.id, m.base, 3600, 1)[0], uq = rates(m.id, m.quote, 3600, 1)[0]; // prettier-ignore
            m.utilisation = { base: ub.utilisation, quote: uq.utilisation };
            m.borrowed = { base: B((N(m.X) * ub.utilisation) / 1e6), quote: B((N(m.Y) * uq.utilisation) / 1e6) };
            m.rate = { base: ub.rate, quote: uq.rate };
        }
    /** The earning threshold: counted from the price outward, where the lendable depth (and the pool's) equals what is borrowed. */
    function edgeOf(m: M, side: Side): number | null {
        const sell = side === "SELL", need = N(sell ? m.borrowed.base : m.borrowed.quote) / unit(sell ? m.base : m.quote); // prettier-ignore
        if (!need) return null;
        const x = N(m.X) / unit(m.base), y = N(m.Y) / unit(m.quote), kk = x * y; // prettier-ignore
        const poolPart = (p: number) => (!kk ? 0 : sell ? Math.max(0, x - Math.sqrt(kk / p)) : Math.max(0, y - Math.sqrt(kk * p)));
        let cum = 0;
        for (const l of sell ? m.asks : m.bids) {
            const p = priceOf(l.price, m);
            cum += N(l.lendable) / unit(sell ? m.base : m.quote);
            if (cum + poolPart(p) >= need) return p;
        }
        return sell ? Infinity : 0;
    }
    const withinEdge = (m: M, side: Side, p: number) => {
        const e = edgeOf(m, side);
        return e !== null && (side === "SELL" ? p <= e * (1 + 1e-9) : p >= e * (1 - 1e-9));
    };
    function edges(m: M) {
        if (!stage2) return;
        const b = edgeOf(m, "BUY"), a = edgeOf(m, "SELL"); // prettier-ignore
        m.edge = { bid: b !== null && b > 0 ? gridOf(b, m, "BUY") : null, ask: a !== null && isFinite(a) ? gridOf(a, m, "SELL") : null };
        for (const o of orders) if (o.market === m.id) o.earning = o.kind === "LEND" && withinEdge(m, o.side, priceOf(o.price, m));
    }
    for (const m of markets.values()) edges(m);

    /** The margin account as lib/margin.ts reads it: held and owed, base and quote, whole units. What its waiting orders hold is not in it. */
    function macct(): Acct {
        const k = M_(MARGIN_MARKET);
        return { base: N(get(margin, k.base)) / unit(k.base), quote: N(get(margin, k.quote)) / unit(k.quote), debtBase: N(get(borrowed, k.base)) / unit(k.base), debtQuote: N(get(borrowed, k.quote)) / unit(k.quote) };
    }
    /** A margin trade goes into the plugin's record (`record`): more the same way moves the average; less leaves it; none left forgets it. */
    function noteFill(side: Side, base: number, price: number) {
        const d = side === "BUY" ? base : -base, was = record.size; // prettier-ignore
        if (Math.abs(was) < 1e-12 || Math.sign(was) === Math.sign(d)) record.entry = (Math.abs(was) * record.entry + Math.abs(d) * price) / (Math.abs(was) + Math.abs(d));
        else if (Math.abs(d) > Math.abs(was)) record.entry = price;
        record.size = was + d;
        if (Math.abs(record.size) < 1e-9) Object.assign(record, { size: 0, entry: 0 });
    }
    /** The Margin account pays: what it does not hold is borrowed. What was borrowed. */
    const marginPays = (token: TokenId, amount: bigint): Quantity => {
        const held = get(margin, token), short = amount > held ? amount - held : 0n; // prettier-ignore
        add(margin, token, -(amount - short));
        if (short > 0n) add(borrowed, token, short);
        return short;
    };
    /** The Margin account receives: what is borrowed of it is paid back first. */
    const marginGets = (token: TokenId, amount: bigint) => {
        const back = min(get(borrowed, token), amount);
        add(borrowed, token, -back);
        add(margin, token, amount - back);
    };
    /** (What of it was borrowed: nothing, but on the Margin account.) */
    const pays = (mode: Mode, token: TokenId, amount: bigint): Quantity => {
        if (mode === "MARGIN") return marginPays(token, amount);
        add(spot, token, -amount);
        return 0n;
    };
    const gets = (mode: Mode, token: TokenId, amount: bigint) => (mode === "MARGIN" ? marginGets(token, amount) : add(spot, token, amount));
    /** Of a token in the Margin account, what may leave: what is over 1.25 x what is owed. */
    function movableOf(token: TokenId): Quantity {
        const k = M_(MARGIN_MARKET), P = poolPrice(k), a = macct(), has = get(margin, token); // prettier-ignore
        if (!isFinite(levelOf(a, P)) || (token !== k.base && token !== k.quote)) return has;
        return min(has, B(Math.floor((freeNow(a, P, RULES) / (token === k.base ? P : 1)) * unit(token))));
    }

    // ---------------------- the margin account as the plugin says it (hooks.ts PART 3): lib/margin.ts's figures, in its shapes
    /** A price as the two reserves of a pool standing at it. */
    const pairAt = (price: number, m: M): Pair => ratioOf(price, m);
    function owesOf(a: Acct, m: M): Owes | null {
        const P = poolPrice(m), short = a.debtBase * P > a.debtQuote, owed = short ? a.debtBase : a.debtQuote; // prettier-ignore
        if (!(owed > 1e-9)) return null;
        const token = short ? m.base : m.quote, other = short ? m.quote : m.base, rate = short ? m.rate.base : m.rate.quote; // prettier-ignore
        const lv = levelOf(a, P), liq = liqPrice(a, RULES); // prettier-ignore
        const then = liqPrice({ ...a, debtBase: a.debtBase + costPerDay(a.debtBase, m.rate.base), debtQuote: a.debtQuote + costPerDay(a.debtQuote, m.rate.quote) }, RULES);
        // (the position: what the record says was bought or sold; a short without one, what is owed less what waits to be sold)
        const waiting = N(orders.filter((o) => o.mode === "MARGIN" && o.side === "SELL").reduce((t, o) => t + o.remaining, 0n)) / unit(m.base);
        const size = short ? Math.max(0, a.debtBase - waiting) : a.base, entry = record.size && record.entry ? record.entry : 0; // prettier-ignore
        const pl = entry && size > 0 ? profitOf(short ? "SHORT" : "LONG", size, entry, P) : null;
        return {
            token, amount: get(borrowed, token), collateral_token: other, collateral: get(margin, other), rate_ppm: rate, interest_day: B(costPerDay(owed, rate) * unit(token)),
            at: liq ? pairAt(liq, m) : null, in_a_day: then ? pairAt(then, m) : null, due_at: null, holds: lv >= RULES.needed - 1e-9,
            borrowed: get(borrowed, token), cost: B(entry * size * unit(m.quote)), entry: entry ? ratioOf(entry, m) : null, as_of: now(),
            level: Math.round(lv * 1e6), near: standing(lv, RULES) === "near",
            profit: pl === null ? null : { amount: BigInt(Math.round(pl * unit(m.quote))), ppm: Math.round((pl / (entry * size)) * 1e6) },
        }; // prettier-ignore
    }
    const marginPositions = (market: MarketId | null): Position[] => {
        if (!user || !marginShow || (market !== null && market !== MARGIN_MARKET)) return [];
        const m = M_(MARGIN_MARKET), mine = orders.filter((o) => o.mode === "MARGIN" && o.market === m.id); // prettier-ignore
        const sum = (side: Side, of: (o: Ord) => bigint) => mine.filter((o) => o.side === side).reduce((t, o) => t + of(o), 0n);
        return [{
            market: m.id, held: { base: get(margin, m.base), quote: get(margin, m.quote) }, in_orders: { base: sum("SELL", (o) => o.remaining), quote: sum("BUY", (o) => o.remaining) },
            claimable: { base: sum("BUY", (o) => o.claimable), quote: sum("SELL", (o) => o.claimable) }, owes: owesOf(macct(), m),
        }]; // prettier-ignore
    };
    /** What a move would do now (`to` MARGIN: from the exchange balance). */
    const marginMove = (market: MarketId, token: TokenId, amount: Quantity, to: MoveTo): MoveQuote | null => {
        if (!user || !marginShow || market !== MARGIN_MARKET) return null;
        const m = M_(market), a = macct(), P = poolPrice(m), into = to === "MARGIN"; // prettier-ignore
        const said = (after: Acct, repays: number, most: Quantity | null, refused: string | null, refusal: Partial<Refusal> | null): MoveQuote => {
            const owes = owesOf(after, m), lv = levelOf(after, P); // prettier-ignore
            return {
                repays: B(repays * unit(token)), held_after: { base: B(after.base * unit(m.base)), quote: B(after.quote * unit(m.quote)) }, owes_after: owes ? B((owes.token === m.base ? after.debtBase : after.debtQuote) * unit(owes.token)) : 0n,
                holds_after: lv >= RULES.needed - 1e-9, most, refused, refusal: refusal && { kind: "", token, more: null, most: null, most_borrow: null, least: null, below: null, above: null, least_order: null, ...refusal },
                level_after: isFinite(lv) ? Math.round(lv * 1e6) : null,
            }; // prettier-ignore
        };
        if (token !== m.base && token !== m.quote) return said(a, 0, null, "not this market", { kind: "NOT_THIS_MARKET" });
        const has = into ? get(spot, token) : get(margin, token), most = into ? has : movableOf(token); // prettier-ignore
        // (as the plugin's: a refusal names the most this move can move, the quote's own `most`)
        if (amount > has) return said(a, 0, most, "insufficient funds", { kind: "INSUFFICIENT", most });
        if (amount > most) return said(a, 0, most, "collateral in use", { kind: "COLLATERAL_IN_USE", most });
        const does = movedBy(a, token === m.base ? "base" : "quote", N(amount) / unit(token), into, P, RULES);
        return said(does.after, does.repays, most, null, null);
    };
    /** Of a margin order where the person owes: what a cancel, and a claim, would pay back now. */
    const repaysOf = (o: Ord): { cancel_repays: Quantity | null; claim_repays: Quantity | null } => {
        const owes = marginShow && o.mode === "MARGIN" ? owesOf(macct(), M_(o.market)) : null;
        // (the wallet could not say the person's rows: the plugin then says neither figure, null, and no nought)
        if (!owes || lost() !== null) return { cancel_repays: null, claim_repays: null };
        return { cancel_repays: offers(o) === owes.token ? min(owes.amount, o.remaining) : 0n, claim_repays: receives(o) === owes.token ? min(owes.amount, o.claimable) : 0n };
    };
    /** (Mock-up only.) The most an order of this side can be now, base atoms. */
    const orderMost = (market: MarketId, side: Side, limit: Ratio, taking: boolean): Quantity => {
        if (!user || !marginShow || market !== MARGIN_MARKET) return 0n;
        const m = M_(market), a = macct(), P = poolPrice(m), fee = (2 * m.fee) / 1e6, buy = side === "BUY"; // prettier-ignore
        const g = restsAt(limit, side), price = g ? priceOf(g, m) : 0, top = (buy ? m.asks : m.bids)[0]; // prettier-ignore
        const best = top ? priceOf(top.price, m) : 0;
        const crosses = !taking && price > 0 && (buy ? price >= Math.min(best || Infinity, P) : price <= Math.max(best, P));
        const most = taking ? maxMarket(a, side, price, fee, P, RULES) : crosses ? Math.min(maxWaiting(a, side, price, P, RULES), maxMarket(a, side, price, fee, P, RULES)) : maxWaiting(a, side, price, P, RULES);
        const atoms = B(Math.floor(most * (1 - 2e-6) * unit(m.base)));
        // (AS A REFUSAL OFFERS ITS MOST: only an amount whose order would be accepted; under the smallest order, or with a
        // loan under the least loan, there is none)
        return atoms > 0n && !plan({ market, mode: "MARGIN", side, amount: atoms, limit, kind: "STANDARD", expires: null, auto: false }, taking ? 0n : null).q.refused ? atoms : 0n;
    };

    // -------------------------------------------------------- live queries
    const subs = new Set<{ parts: Part[]; run: () => void }>();
    // (EVERY ANSWER IS STAMPED, as the plugin's are: the block as it stands when the answer is said, and whether the node is followed)
    const open = <T,>(parts: Part[], compute: () => T): Live<T> => (handler) => {
        const sub = { parts, run: () => handler(compute(), { block, live: live && lost() === null }) };
        subs.add(sub);
        sub.run();
        return () => void subs.delete(sub);
    }; // prettier-ignore
    /** THE PUSH: every open query one of these parts feeds is answered again. Nothing asks; this is the only way an answer changes. */
    function changed(...parts: Part[]) {
        for (const sub of [...subs]) if (subs.has(sub) && sub.parts.some((p) => parts.includes(p))) sub.run();
    }
    /**
     * What somebody ELSE did. Live: pushed, as the service's events are. NOT LIVE (live.md R-F): held back; the picture is
     * read again only on the person's own applied action, a navigation (a query newly opened reads what is) or Refresh.
     */
    const held = new Set<Part>();
    function others(...parts: Part[]) {
        if (live) return changed(...parts);
        for (const p of parts) held.add(p);
    }
    const again = (): Part[] => { const parts = [...held]; held.clear(); return parts; }; // prettier-ignore
    const timers = new Set<ReturnType<typeof setTimeout>>();
    const later = (ms: number, run: () => void) => {
        if (ms <= 0) return void queueMicrotask(run);
        const t = setTimeout(() => { timers.delete(t); run(); }, ms); // prettier-ignore
        timers.add(t);
    };
    /** An intent: applied a moment later. `apply` returns the service's words of refusal, or nothing, or what its receipt says beside. */
    let failing: { refused: string; undecided?: Undecided; left: number } | null = options.fail ? { ...options.fail, left: Infinity } : null;
    let unread: string | null = options.unread ?? null;
    // (THE WALLET COULD NOT SAY THE PERSON'S ROWS: the words it failed with; null: it says them. Nobody signed in: no rows are asked of it.)
    let norows: string | null = show === "norows" ? NO_ROWS_WORDS : null;
    // (and its OWN list of the person's tokens with them, `wallet: "unread"`: as the plugin answers on a network. Else it says that list.)
    let noOwn = options.wallet === "unread";
    const lost = (): string | null => (user ? norows : null);
    // (`answers: "late"`, the order of a node: every open query again as it stands at a press; what the press changed, after its receipt)
    // (`answers: "busy"`: under the press's block, every open query first as it stood before the press; what the press changed, after its receipt)
    const late = options.answers === "late", busy = options.answers === "busy", LATE_MS = 20; // prettier-ignore
    const EVERY: Part[] = ["MARKETS", "BOOK", "TRADES", "CANDLES", "POOL", "RATE", "BALANCES", "ORDERS", "POSITIONS", "STOPS", "EXITS", "HISTORY", "STAMP"];
    /** THE BLOCK THAT FOLLOWS A PRESS (`next`): nothing in it; every open query again as it stands, under its number, where the source is live. */
    const follow = () => {
        if (options.next === undefined) return;
        later(options.next, () => {
            block++;
            if (live) changed(...EVERY);
        });
    };
    const send = (wait: number, apply: () => string | void | { more: boolean }, ...parts: Part[]): Promise<Receipt> =>
        new Promise((done) => {
            if (late) changed(...EVERY);
            later(wait, () => {
                if (failing) {
                    const { refused, undecided } = failing;
                    if (--failing.left <= 0) failing = null;
                    return done({ state: "REFUSED", id: null, refused, ...(undecided ? { undecided } : {}) });
                }
                // (`busy`: the press's block as far as another's transaction, which stands before the press in it: every answer as it stood, under that block)
                const shared = busy && !!user;
                if (shared) { block++; others(...EVERY); block--; } // prettier-ignore
                const said = user ? apply() || null : "not signed in";
                const refused = typeof said === "string" ? said : null;
                if (!refused || shared) block++;
                const applied = block;
                const moved: Part[] = [...parts, "STAMP", "HISTORY", ...(refused ? [] : again())];
                const after = late || busy;
                if (!after) changed(...moved);
                // (the person's own trade moves the pool as anybody's does: a stop is checked at every change of it)
                if (!refused) checkStops();
                // (the receipt names the block the press was applied in: what it changed is in no answer stamped before it)
                done(refused ? { state: "REFUSED", id: null, refused } : { state: "APPLIED", id: "tx" + nextTx++, refused: null, ...(options.receipt === "noblock" ? null : { block: applied }), ...(typeof said === "object" ? said : null) });
                if (after) later(LATE_MS, () => { changed(...moved); if (!refused) follow(); }); // prettier-ignore
                else if (!refused) follow();
            });
        });

    // ----------------------------------------------------- candles, pool
    function series(m: M, iv: number): Candle[] {
        let rows = m.candles.get(iv);
        if (!rows) m.candles.set(iv, (rows = makeCandles(m.id, iv, seeded.has(m.id) ? (options.candles ?? 120) : 0)));
        return rows;
    }
    /** A trade goes into the newest candle of each interval, as the plugin's picture folds a trade it is told of. */
    function fold(m: M, t: Trade) {
        for (const iv of INTERVALS) {
            const rows = series(m, iv), start = t.time - (t.time % iv), p: Ratio = { base: t.base, quote: t.quote }; // prettier-ignore
            let c = rows[0];
            if (!c || c.start !== start) rows.unshift((c = { start, open: p, high: p, low: p, close: p, base: 0n, quote: 0n }));
            if (compare(p, c.high) > 0) c.high = p;
            if (compare(p, c.low) < 0) c.low = p;
            c.close = p;
            c.base += t.base;
            c.quote += t.quote;
        }
    }
    /** The pool over time: its reserves follow the candles' closing prices; the newest point is the pool as it is now. */
    const point = (start: Time, base: bigint, quote: bigint, shares: bigint, fee_base: bigint, fee_quote: bigint): PoolPoint => ({
        start, base, quote, shares, fee_base, fee_quote, size_quote: 2n * quote, share_quote: { quote, base: shares }, share_base: { quote: base, base: shares },
    }); // prettier-ignore
    /**
     * The pool over time, newest first. Closed intervals are made once and never change; an interval in which the pool
     * did not change HAS NO POINT (here: about one in six of the made ones). The open interval's point is the pool as
     * it is now, with the fees of the trades of the interval so far.
     */
    function poolRows(m: M, iv: number): PoolPoint[] {
        const cs = series(m, iv), fr = m.fee / 1e6, sc = scale(m); // prettier-ignore
        let rows = m.points.get(iv);
        if (!rows) {
            rows = [];
            let L = Math.sqrt((N(m.X) / unit(m.base)) * (N(m.Y) / unit(m.quote))), sh = N(m.T); // prettier-ignore
            cs.forEach((c, i) => {
                const P = N(c.close.quote) / N(c.close.base) / sc, fees = N(c.quote) * fr; // prettier-ignore
                // (buys pay their fee in quote, sells in base: about half the volume each way)
                if (i === 0 || i % 6 !== 4) rows!.push(point(c.start, B((L / Math.sqrt(P)) * unit(m.base)), B(L * Math.sqrt(P) * unit(m.quote)), B(sh), B((fees / 2 / unit(m.quote) / P) * unit(m.base)), B(fees / 2)));
                else return; // the pool did not change in this one
                L -= fees / unit(m.quote) / (2 * Math.sqrt(P)); // back in time: before this interval's fees
                if (i === Math.floor(cs.length * 0.45)) { L *= 0.88; sh *= 0.88; } // and before somebody entered the pool
            });
            m.points.set(iv, rows);
        }
        const t = now(), start = t - (t % iv), had = rows[0]?.start === start ? rows[0] : null; // prettier-ignore
        const open = point(start, m.X + m.FX, m.Y + m.FY, m.T, (had?.fee_base ?? 0n) + m.taken.base, (had?.fee_quote ?? 0n) + m.taken.quote);
        m.taken = { base: 0n, quote: 0n };
        // (no trade and no entry since the last point: the pool did not change, and there is no new point)
        const same = !had && rows[0] && rows[0].base === open.base && rows[0].quote === open.quote && rows[0].shares === open.shares;
        if (had) rows[0] = open;
        else if (!same) rows.unshift(open);
        return rows;
    }
    const sidePoolOf = (m: M): MarketId | null => poolOf(m.base)?.id ?? poolOf(m.quote)?.id ?? null;
    function view(m: M): Market {
        // (the last price is the last TRADE's: a forced cover's row on the tape is no trade, and moves none of this)
        const days = series(m, 86400), t = m.trades.find((row) => !row.cover), today = now() - (now() % 86400); // prettier-ignore
        const last: Ratio | null = t ? { quote: t.quote, base: t.base } : null;
        // today's candle (from 00:00 UTC), and the last price before it
        let day: Candle | null = days[0]?.start === today ? days[0] : null, before: Candle | undefined = day ? days[1] : days[0]; // prettier-ignore
        if (many && seeded.has(m.id)) {
            // (`many`: the day is put together from its hours, so that a market's "Today" and the 24 hours of the home are one past)
            const hours = series(m, 3600), since = hours.filter((c) => c.start >= today), first = since[since.length - 1]; // prettier-ignore
            before = hours.find((c) => c.start < today);
            day = first
                ? since.reduce<Candle>((d, c) => ({ ...d, high: compare(c.high, d.high) > 0 ? c.high : d.high, low: compare(c.low, d.low) < 0 ? c.low : d.low, base: d.base + c.base, quote: d.quote + c.quote }), { ...first, start: today, close: since[0].close, base: 0n, quote: 0n })
                : null;
        }
        return {
            id: m.id, base: tok(m.base), quote: tok(m.quote), fee_ppm: m.fee, share_token: m.share, base_name: m.names?.base ?? "", quote_name: m.names?.quote ?? "", side_pool_of: sidePoolOf(m),
            pool: { base: m.X, quote: m.Y, fee_base: m.FX, fee_quote: m.FY, shares: m.T }, best_bid: m.bids[0]?.price ?? null, best_ask: m.asks[0]?.price ?? null,
            last, prev_close: before?.close ?? null, day: day ? { ...day } : null,
        }; // prettier-ignore
    }

    // ------------------------------------------------------ what an order does
    type Plan = { q: Quote; t: TakenOf<Lv> | null; g: Price | null; mq: Stage2Quote };
    function plan(order: OrderInput, atLeast: Quantity | null): Plan {
        const m = markets.get(order.market);
        const q: Quote = { base: 0n, quote: 0n, fee: 0n, at_most: 0n, levels: 0, rests_at: null, rests: 0n, returned: order.amount, minimum: 0n, least_take: 0n, reach: null, refused: null, surcharge: 0n, refusal: null, margin: null };
        const mq: Stage2Quote = { earning: null, borrowed: null, ratio_after: null, line: null, refused: null };
        if (!m) return { q: { ...q, refused: "no market" }, t: null, g: null, mq };
        const bp = tok(m.base).precision, buy = order.side === "BUY", book = buy ? m.asks : m.bids, mg = order.mode === "MARGIN"; // prettier-ignore
        const pool = { base: m.X, quote: m.Y, k: m.K };
        q.reach = reach(book, MAX_LEVELS);
        // (the least a market order hands over, the fee with it, in the token it pays with)
        q.least_take = leastTake(minTake, tok(buy ? m.quote : m.base).precision);
        let t: TakenOf<Lv> | null = null;
        const refuse = (text: string) => void (q.refused ??= text);
        /** (`covered`: a purchase in the covered market pays over the fee. The trade's fee then holds both, and the pool is paid both.) */
        const charged = (t: TakenOf<Lv>): TakenOf<Lv> => {
            q.surcharge = cover && m.id === MARGIN_MARKET && buy && t.base > 0n ? feeOf(t.quote, COVER_SURCHARGE) : 0n;
            return q.surcharge > 0n ? { ...t, fee: t.fee + q.surcharge } : t;
        };
        if (mg && !stage2) refuse("margin not open");
        if (order.kind === "LEND" && !stage2) refuse("bad kind");
        if (order.amount <= 0n) refuse("zero amount");
        const g = order.limit.quote > 0n && order.limit.base > 0n ? restsAt(order.limit, order.side) : null;
        if (!g) return { q: { ...q, refused: q.refused ?? "bad price" }, t: null, g, mq };
        q.minimum = minimumBase(g, bp);
        if (atLeast !== null) {
            // a market order: trades inside its worst price; nothing rests
            t = charged(take(pool, book, order.side, order.amount, order.limit, MAX_LEVELS, m.fee));
            Object.assign(q, { base: t.base, quote: t.quote, fee: t.fee, levels: t.levels, returned: t.left });
            if (order.amount > 0n && t.base < atLeast) refuse("filled too little");
            else if (order.amount > 0n && t.base === 0n) refuse("nothing done");
            else if (order.amount > 0n && (buy ? t.quote : t.base) + t.fee < q.least_take) refuse("order too small");
        } else {
            if (order.expires !== null && order.expires <= now()) refuse("expired");
            if (order.amount > 0n && tooSmall(order.amount, g, bp)) refuse("order too small");
            const at = gridRatio(g);
            if (order.kind === "POST_ONLY") {
                const top = book[0] ? gridRatio(book[0].price) : null;
                // (it crosses the pool where a pool leg of one atom would be made before it)
                const crosses = buy ? (!!top && compare(top, at) <= 0) || (m.X > 1n && buyRoom(m.X, m.K, at) > 0n) : (!!top && compare(top, at) >= 0) || sellRoom(m.X, m.Y, m.K, at) > 0n;
                if (crosses) refuse("would cross");
                else Object.assign(q, { rests_at: g, rests: order.amount, returned: 0n });
            } else {
                t = charged(take(pool, book, order.side, order.amount, order.limit, MAX_LEVELS, m.fee));
                const rest = t.left, waits = rest > 0n && t.ended !== "levels" && !tooSmall(rest, g, bp); // prettier-ignore
                Object.assign(q, { base: t.base, quote: t.quote, fee: t.fee, levels: t.levels, rests_at: waits ? g : null, rests: waits ? rest : 0n, returned: waits ? 0n : rest });
                if (order.amount > 0n && t.base === 0n && !waits) refuse("nothing done");
            }
            if (stage2 && order.kind === "LEND" && q.rests_at) mq.earning = withinEdge(m, order.side, priceOf(g, m));
        }
        const offered = q.rests > 0n && q.rests_at ? (buy ? quoteCeil(q.rests, q.rests_at) : q.rests) : 0n;
        // (what the order takes from the balance it pays from, as the plugin says it: the trade, the fee and what rests)
        q.at_most = (buy ? q.quote : q.base) + q.fee + offered;
        if (!mg && user && get(spot, buy ? m.quote : m.base) < (buy ? q.quote : q.base) + q.fee + offered) refuse("insufficient funds");
        if (atLeast === null && orders.length >= MAX_ORDERS && q.rests > 0n) refuse("too many orders");
        if (stage2 && mg) {
            if (m.id !== MARGIN_MARKET || poolOf(m.base)) refuse("margin not open");
            else {
                // (THE RULE is lib/margin.ts's: what trades now, then what waits, on the account alone)
                const ub = unit(m.base), uq = unit(m.quote); // prettier-ignore
                const traded = q.base > 0n ? { base: N(q.base) / ub, quote: N(q.quote) / uq, fee: N(q.fee) / (buy ? uq : ub) } : null;
                const waits = q.rests > 0n ? { base: N(q.rests) / ub, quote: N(quoteCeil(q.rests, g)) / uq } : null;
                const does = marginPlan(macct(), order.side, traded, waits, priceOf(g, m), poolPrice(m), RULES);
                mq.borrowed = B(does.step.borrows * (buy ? uq : ub));
                mq.ratio_after = isFinite(does.level) ? Math.round(1e6 / does.level) : 0;
                mq.line = does.liq ? gridOf(does.liq, m) : null;
                if (marginShow) {
                    // (THE MARGIN SCREENS read the plugin's shapes: the same plan, said as the plugin says it)
                    const a = macct(), after = does.step.after, P = poolPrice(m), price = priceOf(g, m), fee = (2 * m.fee) / 1e6; // prettier-ignore
                    const paid = buy ? m.quote : m.base, got = buy ? m.base : m.quote; // prettier-ignore
                    const no = (kind: string, text: string, figures: Partial<Refusal>) => { refuse(text); if (q.refused === text) q.refusal = { kind, token: null, more: null, most: null, most_borrow: null, least: null, below: null, above: null, least_order: null, ...figures }; }; // prettier-ignore
                    if (after.debtBase > 1e-9 && after.debtQuote > 1e-9) no("OWES_OTHER", "owes the other token", { token: a.debtBase > 0 ? m.base : m.quote });
                    else if (does.why) {
                        // (the largest amount that passes, and what that one borrows)
                        const top = atLeast !== null ? maxMarket(a, order.side, price, fee, P, RULES) : q.base > 0n ? Math.min(maxWaiting(a, order.side, price, P, RULES), maxMarket(a, order.side, price, fee, P, RULES)) : maxWaiting(a, order.side, price, P, RULES);
                        const most = Math.floor(top * (1 - 2e-6) * ub);
                        const at = atLeast !== null || q.base > 0n ? stepOf(a, order.side, { base: most / ub, quote: (most / ub) * price, fee: buy ? (most / ub) * price * fee : (most / ub) * fee }, null) : stepOf(a, order.side, null, { base: most / ub, quote: (most / ub) * price });
                        // (AS THE PLUGIN SAYS IT: a most under the smallest order of this kind at this price is not offered,
                        // and that smallest order is said, in the base token; a most whose loan would be under the least
                        // loan is not offered either, and then no smallest order is said)
                        const smallest = atLeast === null ? q.minimum : buy ? B(Math.ceil((N(q.least_take) / uq / price) * ub)) : q.least_take;
                        if (does.why.kind === "free") no("COLLATERAL_IN_USE", "collateral in use", { token: paid, ...(B(most) < smallest ? { least_order: smallest } : { most: B(most) }) });
                        else {
                            const lack = RULES.needed * owedOf(after, P) - collateralOf(after, P), held = after.debtBase > 1e-9 ? m.quote : m.base; // prettier-ignore
                            const loan = B(at.borrows * unit(paid));
                            const offer = B(most) < smallest ? { least_order: smallest } : loan < leastLoan(paid) ? {} : { most: B(most), most_borrow: loan };
                            no("UNDER_OPENING", "under the opening margin", { token: held, more: B(Math.ceil((held === m.quote ? lack : lack / P) * unit(held))), ...offer });
                        }
                    } else if (!q.refused && does.step.borrows > 1e-12 && B(does.step.borrows * unit(paid)) < leastLoan(paid)) {
                        // (a loan under the least one action may make)
                        no("BORROW_TOO_SMALL", "borrow too small", { token: paid, least: leastLoan(paid) });
                    } else if (!q.refused) {
                        const owes = after.debtBase > 1e-9 ? m.base : after.debtQuote > 1e-9 ? m.quote : null, lv = levelOf(after, P), liq = liqPrice(after, RULES); // prettier-ignore
                        const owed = owes === m.base ? after.debtBase : after.debtQuote;
                        q.margin = {
                            uses: B(does.step.uses * unit(paid)), borrows: B(does.step.borrows * unit(paid)), borrows_now: !!waits && does.step.borrows > stepOf(a, order.side, traded, null).borrows + 1e-12,
                            repays: B(does.step.repays * unit(got)), held_after: { base: B(after.base * ub), quote: B(after.quote * uq) }, owes_token: owes, owes_after: owes ? B(owed * unit(owes)) : 0n,
                            collateral_after: owes ? B((owes === m.base ? after.quote : after.base) * unit(owes === m.base ? m.quote : m.base)) : 0n,
                            interest_day_after: owes ? B(costPerDay(owed, owes === m.base ? m.rate.base : m.rate.quote) * unit(owes)) : 0n, holds_after: true,
                            at_after: liq ? pairAt(liq, m) : null, in_a_day_after: null, level_after: isFinite(lv) ? Math.round(lv * 1e6) : null,
                        }; // prettier-ignore
                    }
                } else if (does.why) refuse("over the margin limit");
            }
        }
        mq.refused = q.refused;
        return { q, t, g, mq };
    }
    /** What a trade does to the picture: the pool, the book, the tape, the candles; and the person's own orders at the levels it took from. */
    function applyTake(m: M, side: Side, t: TakenOf<Lv>) {
        const buy = side === "BUY", before = buy ? m.asks : m.bids; // prettier-ignore
        for (const o of orders) {
            if (o.market !== m.id || o.side === side) continue;
            const was = before.find((l) => samePrice(l.price, o.price));
            const is = t.book.find((l) => samePrice(l.price, o.price));
            if (!was || (is && is.remaining >= was.remaining)) continue;
            // the level is pooled: each of its orders is filled in proportion; the proceeds wait to be collected
            const filled = (o.remaining * (was.remaining - (is?.remaining ?? 0n))) / was.remaining;
            if (filled <= 0n) continue;
            o.remaining -= filled;
            // (what the order's own funds paid for is filled first: the loan is of what still waits)
            o.loan = min(o.loan, o.remaining);
            // (a bid taken whole is paid the base its whole quote buys, rounded up)
            const got = o.side === "SELL" ? quoteFloor(filled, o.price) : (is ? baseFloor : baseCeil)(filled, o.price);
            if (o.remaining <= 0n) o.open = false;
            if (o.mode !== "MARGIN") o.claimable += got;
            else {
                // (what an order of the Margin account brings in lands there as it fills: it repays first, the rest is collateral)
                marginGets(receives(o), got);
                noteFill(o.side, N(o.side === "SELL" ? filled : got) / unit(m.base), priceOf(o.price, m));
            }
        }
        orders = orders.filter((o) => o.mode !== "MARGIN" || o.remaining > 0n);
        m.X = t.pool.base;
        m.Y = t.pool.quote;
        if (buy) { m.FY += t.fee; m.taken.quote += t.fee; } // prettier-ignore
        else { m.FX += t.fee; m.taken.base += t.fee; } // prettier-ignore
        for (const l of t.book) l.lendable = min(l.lendable, l.remaining);
        if (buy) m.asks = t.book;
        else m.bids = t.book;
        onTape(m, side, t.base, t.quote);
        edges(m);
    }
    /** A trade goes on the market's tape, the newest row, and into the candles; one that traded nothing of the base is no row. */
    function onTape(m: M, side: Side, base: Quantity, quote: Quantity) {
        if (base <= 0n) return;
        const trade: Trade = { seq: (BigInt(block + 1) << 32n) | BigInt(m.trades.length & 0xffff), side, base, quote, time: now(), cover: false };
        m.trades.unshift(trade);
        if (m.trades.length > TAPE_KEPT) m.trades.length = TAPE_KEPT;
        fold(m, trade);
    }
    const ALL: Part[] = ["MARKETS", "BOOK", "TRADES", "CANDLES", "POOL", "BALANCES", "ORDERS", "POSITIONS"];

    function place(order: OrderInput, atLeast: Quantity | null): string | void {
        const { q, t, g } = plan(order, atLeast);
        if (q.refused) return q.refused;
        const m = M_(order.market), buy = order.side === "BUY"; // prettier-ignore
        const traded = !!t && t.base > 0n;
        if (t && traded) {
            pays(order.mode, buy ? m.quote : m.base, (buy ? q.quote : q.base) + q.fee);
            gets(order.mode, buy ? m.base : m.quote, buy ? q.base : q.quote);
            if (order.mode === "MARGIN") noteFill(order.side, N(q.base) / unit(m.base), N(q.quote) / unit(m.quote) / (N(q.base) / unit(m.base)));
            applyTake(m, order.side, t);
        }
        let rest: Ord | null = null;
        if (q.rests > 0n && g) {
            const offered = buy ? quoteCeil(q.rests, g) : q.rests;
            // (an order of the Margin account: what the account does not hold of it is a loan, TAKEN NOW)
            const loan = pays(order.mode, buy ? m.quote : m.base, offered);
            const o: Ord = { id: nextOrder++, market: m.id, side: order.side, kind: order.kind, price: g, remaining: offered, claimable: 0n, expires: order.expires, open: true, autoOn: order.auto, due: false, mode: order.mode, earning: false, interest: 0n, notice_ends: null, after_notice: null, loan };
            orders.push(o);
            addToLevel(m.id, order.side, g, offered, order.kind === "LEND");
            edges(m);
            rest = o;
        }
        // The trade and the rest placed are ONE action: one line, at the deal's average, with the order it left resting.
        // An order that only rests leaves no line.
        if (traded) log("FILL", { market: m.id, side: order.side, token: buy ? m.base : m.quote, amount: buy ? q.base : q.quote, incoming: true, base: q.base, quote: q.quote, fee: q.fee, order: rest?.id ?? null });
    }
    /** The order's proceeds are the person's: what was paid (nothing: none were waiting). */
    function collect(o: Ord): Quantity {
        const paid = o.claimable;
        if (paid > 0n) gets(o.mode, receives(o), paid);
        o.claimable = 0n;
        return paid;
    }
    /** The order is cancelled: its proceeds and what was left of it are the person's again. What it paid of proceeds. */
    function removeOrder(o: Ord): Quantity {
        const token = offers(o), back = o.remaining; // prettier-ignore
        orders = orders.filter((x) => x !== o);
        const paid = collect(o);
        if (back > 0n) {
            addToLevel(o.market, o.side, o.price, -back, o.kind === "LEND");
            // (an order of the Margin account: what comes back pays its loan back first)
            if (o.mode === "MARGIN") marginGets(token, back);
            else add(spot, token, back);
        }
        edges(M_(o.market));
        return paid;
    }
    /**
     * EXPIRATION IS THE CLIENT'S (plugin.schema, change 3): at the time the person chose the plugin sends the cancel, if it
     * holds the permission; without it the order is DUE and the view asks. (A lending order that earns gives notice instead.)
     * Called from `tick`, the page's one wake-up; nothing here runs on a timer of its own.
     */
    function expireDue(): boolean {
        let any = false, sent = false; // prettier-ignore
        for (const o of [...orders]) {
            if (o.expires === null || o.expires > now()) continue;
            if (!o.autoOn) { if (!o.due) { o.due = true; any = true; } continue; } // prettier-ignore
            if (o.kind === "LEND" && o.earning) { if (!o.notice_ends) { o.notice_ends = now() + NOTICE; any = true; } continue; } // prettier-ignore
            paidOut([{ o, amount: removeOrder(o) }], o.id);
            any = sent = true;
        }
        if (sent) block++;
        if (any) changed("BOOK", "BALANCES", "ORDERS", "HISTORY", "STAMP", "MARKETS");
        return any;
    }
    /** A STOP IS THE CLIENT'S TOO: checked when the pool changes; with the permission the one take is sent, without it the view asks. */
    function checkStops() {
        let any = false;
        for (const s of stops) {
            const m = markets.get(s.market);
            // (a take profit reads its trigger the other way about: a SELL at or over it, a BUY at or under)
            const reads: Side = s.kind === "TAKE_PROFIT" ? (s.side === "SELL" ? "BUY" : "SELL") : s.side;
            if (!m || s.state !== "ARMED" || !live || !stopReached({ base: m.X, quote: m.Y }, reads, s.trigger)) continue;
            const refused = place({ market: s.market, mode: s.mode ?? "SPOT", side: s.side, amount: s.amount, limit: s.worst_price, kind: "STANDARD", expires: null, auto: false }, s.at_least) || null;
            Object.assign(s, { state: refused ? "FAILED" : "DONE", tx: refused ? null : "tx" + nextTx++, refused });
            any = true;
        }
        if (any) { block++; changed(...ALL, "STOPS", "HISTORY", "STAMP"); } // prettier-ignore
    }

    /** `many`: a market is traded as often as it is busy (the six the most: theirs are the pages that are looked at). */
    function busiest(ids: MarketId[], draw: number): MarketId {
        const weight = (id: MarketId) => (id <= 6 ? 3 : (M_(id).spec.busy ?? 1));
        let left = draw * ids.reduce((sum, id) => sum + weight(id), 0);
        for (const id of ids) if ((left -= weight(id)) < 0) return id;
        return ids[ids.length - 1];
    }
    /**
     * A market's figures for a list (hooks.ts `MarketStat`): its 24 hours from its hourly candles, its 7 days from its
     * daily ones. (Newest first: the first candle that starts at or before a time closes at the price of that time.)
     */
    function stat(m: M): MarketStat {
        const hours = series(m, 3600), days = series(m, 86400), t = now(), hour = t - (t % 3600), day = t - (t % 86400); // prettier-ignore
        const at = (rows: Candle[], time: Time) => rows.find((c) => c.start <= time) ?? null;
        const made: MarketStat = { market: m.id, line: [], was_24h: at(hours, hour - 24 * 3600)?.close ?? null, was_7d: at(days, day - 7 * 86400)?.close ?? null, volume: { base: 0n, quote: 0n }, trades: 0 };
        const usual = m.spec.size * 0.27 * unit(m.base);
        for (let k = 23; k >= 0; k--) {
            const c = at(hours, hour - k * 3600);
            if (!c) continue;
            made.line.push(c.close);
            if (c.start !== hour - k * 3600) continue; // no trade in this hour: the price before it
            made.volume.base += c.base;
            made.volume.quote += c.quote;
            // (a candle of the dummy does not count its trades as the index's does: one for each usual trade's size of its volume)
            made.trades += Math.max(1, Math.round(N(c.base) / usual));
        }
        return made;
    }
    /** Somebody else trades: the market moves a little, toward where it started more often than away. */
    function tick_once() {
        // (a market never traded, and one nobody trades, stay so)
        const ids = [...markets.keys()].filter((id) => M_(id).X > 0n && !M_(id).spec.fresh && !M_(id).spec.quiet);
        const m = M_(many ? busiest(ids, rnd()) : ids[Math.floor(rnd() * ids.length)]), P = poolPrice(m); // prettier-ignore
        const side: Side = rnd() < (P > m.spec.price ? 0.35 : 0.65) ? "BUY" : "SELL";
        const want = B(m.spec.size * (0.02 + rnd() * 0.3) * unit(m.base));
        const t = take({ base: m.X, quote: m.Y, k: m.K }, side === "BUY" ? m.asks : m.bids, side, want, ratioOf(P * (side === "BUY" ? 1.0015 : 0.9985), m), MAX_LEVELS, m.fee);
        if (t.base <= 0n) return;
        applyTake(m, side, t);
        block++;
        others(...ALL, "HISTORY", "STAMP");
        checkStops();
    }
    let ticking: ReturnType<typeof setInterval> | null = null;
    if (options.tick) ticking = setInterval(tick_once, options.tick); // prettier-ignore

    const balanceRows = (asked: TokenId[] | null): Balance[] => {
        if (!user) return [];
        const inOrders = (id: TokenId) => orders.reduce((s, o) => s + (o.mode === "SPOT" && offers(o) === id ? o.remaining : 0n), 0n);
        const claimable = (id: TokenId) => orders.reduce((s, o) => s + (receives(o) === id ? o.claimable : 0n), 0n);
        // in the order the person got them (the mock's order): what is at the exchange first
        const order = [...spot.keys(), ...margin.keys(), ...wallet.keys()];
        // (Not asked by name: the markets' tokens and any held at the exchange. What only the wallet has is the wallet's list.)
        const traded = (id: TokenId) => listedMarkets().some((m) => m.base === id || m.quote === id);
        const ids = asked ?? tokens.map((t) => t.id).filter((id) => get(spot, id) > 0n || get(margin, id) > 0n || (get(wallet, id) > 0n && traded(id)) || inOrders(id) > 0n || claimable(id) > 0n).sort((a, b) => (order.indexOf(a) + 1 || 99) - (order.indexOf(b) + 1 || 99));
        return ids.filter((id) => tokens.some((t) => t.id === id)).map((id) => ({ token: tok(id), wallet: reads ? get(wallet, id) : null, spot: get(spot, id), in_orders: inOrders(id), claimable: claimable(id) }));
    };
    const positionRows = (): Stage2Position[] => {
        if (!user || !stage2) return [];
        const m = M_(MARGIN_MARKET), a = macct(), lv = levelOf(a, poolPrice(m)), line = liqPrice(a, RULES); // prettier-ignore
        if (!isFinite(lv)) return [];
        return [{
            market: m.id, borrowed: { base: get(borrowed, m.base), quote: get(borrowed, m.quote) }, ratio: Math.min(9_990_000, Math.round(1e6 / lv)), line: line ? gridOf(line, m) : null,
            free: { base: movableOf(m.base), quote: movableOf(m.quote) },
        }]; // prettier-ignore
    };
    const publicOrder = (o: Ord): Order => ({ id: o.id, market: o.market, side: o.side, kind: o.kind, price: o.price, remaining: o.remaining, claimable: o.claimable, open: o.open, expires: o.expires, auto: o.expires === null ? "NONE" : o.due ? "DUE" : o.autoOn ? "ARMED" : "ASK", mode: o.mode, ...repaysOf(o) });
    /** A page of markets by id: at most 100, after the cursor (the id of the last of the page before). */
    const page = (all: M[], first: number, after: string | null): M[] => all.sort((a, b) => a.id - b.id).filter((m) => after === null || m.id > Number(after)).slice(0, Math.max(0, Math.min(first, 100)));
    const marginNotOpen = (): Promise<Receipt> => Promise.resolve({ state: "REFUSED", id: null, refused: "margin not open" });
    const marginOf = (market: MarketId) => (stage2 && market === MARGIN_MARKET ? null : "margin not open");

    const deposit = (token: TokenId, amount: Quantity, target: "SPOT" | "MARGIN", market: MarketId | null) => send(delay, () => {
        if (amount <= 0n) return "zero amount";
        if (target === "MARGIN" && marginOf(market ?? 0)) return "margin not open";
        if (!tokens.some((t) => t.id === token)) return "no token";
        if (get(wallet, token) < amount) return "insufficient funds";
        add(wallet, token, -amount);
        if (target === "MARGIN") marginGets(token, amount);
        else add(spot, token, amount);
        log("DEPOSIT", { token, amount, incoming: true });
    }, "BALANCES", "POSITIONS"); // prettier-ignore

    const hooks: Dummy = {
        asked,
        tick_once,
        advance(seconds) {
            skew += seconds;
        },
        stop() {
            if (ticking) clearInterval(ticking);
            for (const t of timers) clearTimeout(t);
            subs.clear();
        },

        // ---------------------------------------------- plugin.schema: queries
        markets: (first, after) => open<Market[]>(["MARKETS", "POOL", "BOOK", "TRADES"], () => page(listedMarkets(), first, after).map(view)),
        market: (id) => open<Market | null>(["MARKETS", "POOL", "BOOK", "TRADES"], () => (markets.has(id) ? view(M_(id)) : null)),
        side_pools_of: (market, first, after) => open<Market[]>(["MARKETS", "POOL"], () => (markets.has(market) ? page([...markets.values()].filter((m) => m.base === M_(market).share || m.quote === M_(market).share), first, after).map(view) : [])),
        book: (market) => open<Level[]>(["BOOK"], () => {
            const m = markets.get(market);
            return m ? [...m.bids.slice(0, 100), ...m.asks.slice(0, 100)].map((l) => ({ side: l.side, price: l.price, remaining: l.remaining })) : [];
        }), // prettier-ignore
        trades: (market, last, before) => open<Trade[]>(["TRADES"], () => (markets.get(market)?.trades ?? []).filter((t) => before === null || t.seq < before).slice(0, Math.min(last, 100))),
        candles: (market, interval, last, before) => open<Candle[]>(["CANDLES"], () => (markets.has(market) && INTERVALS.includes(interval) ? series(M_(market), interval).filter((c) => before === null || c.start < before).slice(0, Math.min(last, 500)).map((c) => ({ ...c })) : [])),
        pool_history: (market, interval, last, before) => open<PoolPoint[]>(["POOL", "TRADES"], () => (markets.has(market) && INTERVALS.includes(interval) ? poolRows(M_(market), interval).filter((r) => before === null || r.start < before).slice(0, Math.min(last, 500)).map((r) => ({ ...r })) : [])),
        stamp: open<Stamp>(["STAMP"], () => ({ block, live: live && lost() === null })),
        orders: (market) => open<Order[]>(["ORDERS", "SESSION"], () => (user ? orders.filter((o) => market === null || o.market === market).map(publicOrder) : [])),
        stops: (market) => open<Stop[]>(["STOPS", "SESSION", "STAMP"], () => (user ? stops.filter((s) => market === null || s.market === market).map((s) => ({ ...s, watching: live && (s.state === "ARMED" || s.state === "ASK") })) : [])),
        auto_permission: open<boolean>([], () => true),
        balances: (asked) => open<Balance[] | Unread>(["BALANCES", "ORDERS", "SESSION"], () => { const why = lost(); return why !== null ? { unread: why } : balanceRows(asked); }), // prettier-ignore
        // (The wallet's own list: a line a token it has for the person, one that holds nothing included, by the token's number.)
        wallet_tokens: open<Balance[] | null>(["BALANCES", "ORDERS", "SESSION"], () => (user && reads && !(lost() !== null && noOwn) ? balanceRows([...wallet.keys()].sort((a, b) => a - b)) : null)),
        history(market, what, order, last, before) {
            if (before !== null) asked.history.push(`${market}:${before}:${last}`);
            if (show === "unread") return open<Entry[] | Unread>(["SESSION"], () => ({ unread: UNREAD_WORDS }));
            // (`show=waiting`: the first answer is still out. Nothing is said, and nothing ever comes.)
            if (show === "waiting") return () => () => undefined;
            return open<Entry[]>(["HISTORY", "SESSION"], () =>
                user ? entries.filter((e) => (market === null || e.market === market) && (!what || what.includes(e.what)) && (order === null || e.order === order) && (before === null || e.seq < before)).slice(0, Math.min(last, 100)).map((e) => ({ ...e, final: e.time <= finalTime() })) : [],
            ); // prettier-ignore
        },
        // (A line of the person's own action is not said yet. It is, and this is over, when the picture is read again.)
        history_state: open<HistoryState>(["HISTORY", "SESSION"], () => {
            const unsaidNow = !!user && unsaid.length > 0;
            return { behind: unsaidNow && options.index === "behind", failed: user && (show === "unread" || (unsaidNow && options.index === "failed")) ? UNREAD_WORDS : null };
        }),
        has_permission: () => open<Permission>(["SESSION"], () => ({ read: !!user, deposit: false })),
        quote: (order, atLeast) => open<Quote>(["POOL", "BOOK", "BALANCES", "ORDERS"], () => { const why = unread ?? lost(); return why !== null ? unreadQuote(why) : plan(order, atLeast).q; }), // prettier-ignore
        pool_entry: (market, base, quote) => open<PoolEntry>(["POOL", "BALANCES"], () => {
            const why = lost();
            if (why !== null) return unreadEntry(why);
            const m = markets.get(market), e = poolEntry(m ? poolOf_(m) : { base: 0n, quote: 0n, fee_base: 0n, fee_quote: 0n, shares: 0n }, base, quote, m?.fee ?? 0, m?.K ?? 0n); // prettier-ignore
            const refused = !m ? "no market" : base <= 0n && quote <= 0n ? "zero amount" : user && (get(spot, m.base) < base || get(spot, m.quote) < quote) ? "insufficient funds" : e.shares <= 0n ? "too few shares" : null;
            return { ...e, refused };
        }), // prettier-ignore
        parse_price: (market, side, text) => open<ParsedPrice | null>(["MARKETS"], () => {
            const m = markets.get(market);
            if (!m) return null;
            const b = tok(m.base), q = tok(m.quote), limit = parsePrice(text, b.precision, q.precision, side), g = limit && restsAt(limit, side); // prettier-ignore
            if (!limit || !g) return null;
            // (As the plugin writes it: plain decimal text, no grouping, no trailing zeros, as many places as say it.)
            const v = priceOf(g, m), places = Math.max(priceDecimals(v), q.precision); // prettier-ignore
            return { limit, rests_at: g, shown: v.toFixed(places).replace(/(\.\d*?)0+$/, "$1").replace(/\.$/, "") };
        }), // prettier-ignore

        // ---------------------------------------------- plugin.schema: intents
        // (`show=nowallet`: the wallet has not let this app read yet. No wallet to ask here: what is asked is taken as allowed.)
        fail: (refused, undecided, times = 1) => void (failing = times > 0 ? { refused, undecided, left: times } : null),
        unreadable: (why) => void (unread = why),
        rows: (why, own = true) => { norows = why; noOwn = !own; changed("SESSION", "STAMP", ...ALL); }, // prettier-ignore
        request_read: () => send(0, () => void (reads = true), "SESSION", "BALANCES"),
        deposit,
        withdraw: (token, amount) => send(delay, () => {
            if (amount <= 0n) return "zero amount";
            if (get(spot, token) < amount) return "insufficient funds";
            add(spot, token, -amount);
            add(wallet, token, amount);
            log("WITHDRAW", { token, amount, incoming: false });
        }, "BALANCES"), // prettier-ignore
        create_market: (base, quote, baseAmount, quoteAmount, fee, names) => send(delay, () => {
            if (base === quote) return "same token";
            if (names && !(isShortName(names.base) && isShortName(names.quote))) return "bad name";
            if (!tokens.some((t) => t.id === base) || !tokens.some((t) => t.id === quote)) return "no token";
            if (fee > 100_000) return "bad fee";
            if (listedMarkets().some((m) => m.fee === fee && ((m.base === base && m.quote === quote) || (m.base === quote && m.quote === base)))) return "market exists";
            if (baseAmount < 1n || quoteAmount < 1n) return "pool too small";
            // What the exchange balance lacks is paid in from the wallet first (the person's own transfers; no wallet to ask here).
            const lacks = (id: TokenId, amount: bigint) => (amount > get(spot, id) ? amount - get(spot, id) : 0n);
            const paid: [TokenId, bigint][] = [[base, lacks(base, baseAmount)], [quote, lacks(quote, quoteAmount)]];
            if (paid.some(([id, amount]) => get(wallet, id) < amount)) return "insufficient funds";
            for (const [id, amount] of paid) {
                if (amount <= 0n) continue;
                add(wallet, id, -amount);
                add(spot, id, amount);
                log("DEPOSIT", { token: id, amount, incoming: true });
            }
            const id = Math.max(...markets.keys()) + 1, share = Math.max(...tokens.map((t) => t.id)) + 1; // prettier-ignore
            tokens.push(shareToken(share, tok(base).precision));
            const spec: Spec = { base, quote, price: N(quoteAmount) / unit(quote) / (N(baseAmount) / unit(base)), vol: 0.002, size: N(baseAmount) / unit(base) / 400 };
            SPEC[id] = spec;
            markets.set(id, newMarket(id, spec, fee, baseAmount, quoteAmount, share, names ? { ...names } : null));
            add(spot, base, -baseAmount);
            add(spot, quote, -quoteAmount);
            add(spot, share, baseAmount);
            // (a market's creation is its pool's first entry: what was paid into the pool, of each token)
            pooled("ENTER", id, { base, quote }, baseAmount, quoteAmount);
        }, ...ALL), // prettier-ignore
        place_limit: (order) => send(delay ? 900 : 0, () => place(order, null), ...ALL),
        take: (market, side, amount, worst, atLeast, mode) => send(delay, () => place({ market, mode: mode ?? "SPOT", side, amount, limit: worst, kind: "STANDARD", expires: null, auto: false }, atLeast), ...ALL),
        cancel: (id) => send(delay ? 600 : 0, () => {
            const o = orders.find((o) => o.id === id);
            if (!o) return "no order";
            paidOut([{ o, amount: removeOrder(o) }], o.id);
        }, "MARKETS", "BOOK", "BALANCES", "ORDERS", "POSITIONS"), // prettier-ignore
        cancel_all: (market) => send(delay ? 600 : 0, () => {
            if (!markets.has(market)) return "no market";
            // (Rule 7b: of the person's orders of the market the 32 lowest ids go, and the receipt says whether more are still
            // open. `orders` is in the order of the ids.)
            const mineHere = orders.filter((o) => o.market === market);
            if (!mineHere.length) return "nothing done";
            // (ONE line for what the cancelled orders paid of proceeds, summed; none where they paid nothing.)
            paidOut(mineHere.slice(0, CANCEL_ALL_MAX).map((o) => ({ o, amount: removeOrder(o) })), null);
            return { more: mineHere.length > CANCEL_ALL_MAX };
        }, "MARKETS", "BOOK", "BALANCES", "ORDERS", "POSITIONS"), // prettier-ignore
        claim: (id) => send(delay, () => {
            const o = orders.find((o) => o.id === id);
            if (!o) return "no order";
            if (o.claimable <= 0n) return "nothing done";
            paidOut([{ o, amount: collect(o) }], o.id);
            if (o.remaining <= 0n) orders = orders.filter((x) => x !== o);
        }, "BALANCES", "ORDERS", "POSITIONS"), // prettier-ignore
        set_expiry: (id, time, auto) => send(0, () => {
            const o = orders.find((o) => o.id === id);
            if (!o) return "no order";
            if (time !== null && time <= now()) return "expired";
            Object.assign(o, { expires: time, autoOn: auto, due: false });
        }, "ORDERS"), // prettier-ignore
        place_stop: (stop) => send(0, () => {
            if (!markets.has(stop.market)) return "no market";
            if (stop.trigger.quote <= 0n || stop.trigger.base <= 0n || stop.worst_price.quote <= 0n || stop.worst_price.base <= 0n) return "bad price";
            if (stop.amount <= 0n) return "zero amount";
            stops = [{ id: "s" + nextOrder++, market: stop.market, side: stop.side, trigger: stop.trigger, amount: stop.amount, worst_price: stop.worst_price, at_least: stop.at_least, state: stop.auto ? "ARMED" : "ASK", made: now(), device: "this", here: true, watching: live, tx: null, refused: null, ...(stop.mode ? { mode: stop.mode } : null), ...(stop.kind ? { kind: stop.kind } : null) }, ...stops];
        }, "STOPS"), // prettier-ignore
        cancel_stop: (id) => send(0, () => {
            const s = stops.find((s) => s.id === id);
            if (!s || (s.state !== "ARMED" && s.state !== "ASK")) return "no order";
            s.state = "CANCELLED";
        }, "STOPS"), // prettier-ignore
        tick: () => Promise.resolve(expireDue()),
        enter_pool: (market, base, quote, atLeast) => send(delay, () => {
            const m = markets.get(market);
            if (!m) return "no market";
            if (base <= 0n && quote <= 0n) return "zero amount";
            if (get(spot, m.base) < base || get(spot, m.quote) < quote) return "insufficient funds";
            // (the conversion's fee, and the entrant's part of the fees already kept, go BESIDE the reserves: the fee pot)
            const { entry: e, after } = enter(poolOf_(m), base, quote, m.fee, m.K);
            if (e.shares <= 0n || e.shares < atLeast) return "too few shares";
            add(spot, m.base, -(base - e.returned.base));
            add(spot, m.quote, -(quote - e.returned.quote));
            add(spot, m.share, e.shares);
            Object.assign(m, { X: after.base, Y: after.quote, FX: after.fee_base, FY: after.fee_quote, T: after.shares, K: after.base * after.quote });
            if (e.sold.base > 0n) m.taken.base += e.fee;
            else m.taken.quote += e.fee;
            // (WHAT THE ENTRY CONVERTED IS A TRADE, and is on the tape as the service puts it there, rule 4: a purchase where
            // the entrant bought the base, a sale where they sold it, with what was traded of each token)
            onTape(m, e.bought.base > 0n ? "BUY" : "SELL", e.sold.base + e.bought.base, e.sold.quote + e.bought.quote);
            // (the line of an entry: what went into the pool for the shares, of each token; nothing of its conversion)
            pooled("ENTER", market, m, e.paid_in.base, e.paid_in.quote);
        }, "MARKETS", "POOL", "BALANCES", "TRADES", "CANDLES"), // prettier-ignore
        exit_pool: (market, shares, atLeastBase, atLeastQuote) => send(delay, () => {
            const m = markets.get(market);
            if (!m) return "no market";
            if (shares <= 0n || get(spot, m.share) < shares) return "insufficient shares";
            const w = worth(m, shares);
            if (stage2) {
                // where a pool lends, shares are paid out over time, not at once
                add(spot, m.share, -shares);
                const had = exits.find((e) => e.market === market);
                exits = [...exits.filter((e) => e !== had), { market, shares: shares + (had?.shares ?? 0n), paid: had?.paid ?? { base: 0n, quote: 0n }, ends: now() + 86400 }];
            } else {
                if (m.T - shares <= 0n) return "pool too small";
                if (w.base < atLeastBase || w.quote < atLeastQuote) return "too little";
                add(spot, m.share, -shares);
                const fx = (m.FX * shares) / m.T, fy = (m.FY * shares) / m.T; // prettier-ignore
                m.X -= w.base - fx;
                m.Y -= w.quote - fy;
                m.K = m.X * m.Y;
                m.FX -= fx;
                m.FY -= fy;
                m.T -= shares;
                add(spot, m.base, w.base);
                add(spot, m.quote, w.quote);
            }
            pooled("EXIT", market, m, w.base, w.quote);
        }, "MARKETS", "POOL", "BALANCES", "EXITS"), // prettier-ignore
        forget_history: () => Promise.resolve(true),
        to_margin: (market, token, amount) => marginOf(market) ? marginNotOpen() : send(delay, () => {
            if (amount <= 0n) return "zero amount";
            if (get(spot, token) < amount) return "insufficient funds";
            add(spot, token, -amount);
            marginGets(token, amount);
            log("MOVE", { market, token, amount, incoming: true, mode: "MARGIN", to: "MARGIN" });
        }, "BALANCES", "POSITIONS", "HISTORY"), // prettier-ignore
        to_spot: (market, token, amount) => marginOf(market) ? marginNotOpen() : send(delay, () => {
            if (amount <= 0n) return "zero amount";
            if (amount > movableOf(token)) return "would breach maintenance margin";
            add(margin, token, -amount);
            add(spot, token, amount);
            log("MOVE", { market, token, amount, incoming: false, mode: "MARGIN", to: "SPOT" });
        }, "BALANCES", "POSITIONS", "HISTORY"), // prettier-ignore
        withdraw_margin: (market, token, amount) => marginOf(market) ? marginNotOpen() : send(delay, () => {
            if (amount <= 0n) return "zero amount";
            if (amount > movableOf(token)) return "would breach maintenance margin";
            add(margin, token, -amount);
            add(wallet, token, amount);
            log("MOVE", { market, token, amount, incoming: false, mode: "MARGIN", to: "WALLET" });
        }, "BALANCES", "POSITIONS", "HISTORY"), // prettier-ignore

        // ------------------------------------------------- the markets home
        market_stats: (first, after) => open<MarketStat[]>(["MARKETS", "TRADES", "CANDLES"], () => page(listedMarkets(), first, after).map(stat)),
        favourites: open<MarketId[]>(["FAVOURITES", "SESSION", "MARKETS"], () => (user ? [...stars].filter((id) => markets.has(id) && !absent.has(id)) : [])),
        // (a setting: kept, and nothing is signed. No block is made of it.)
        set_favourite: (market, on) => new Promise((done) => later(0, () => {
            const refused = !user ? "not signed in" : !markets.has(market) ? "no market" : null;
            if (!refused && on) stars.add(market);
            if (!refused && !on) stars.delete(market);
            if (!refused) changed("FAVOURITES");
            done(refused ? { state: "REFUSED", id: null, refused } : { state: "APPLIED", id: null, refused: null });
        })), // prettier-ignore

        // ------------------------------------------------------- the page's own
        session: open<Session>(["SESSION"], () => ({ user })),
        settings: open<Settings>([], () => ({ scheme: options.scheme ?? "auto", default_expiry: null, tolerance: 5000 })),
        // (the mock-up shows what no network has yet: every flag of what it draws is on; `network`: a network's flags alone)
        features: open<Features>([], () => (options.network ? { stage2: false, margin: true, margin_level: true } : {
            stage2, lending: stage2, pay_back: stage2,
            ...(marginShow ? { margin: true, order_loan: true, margin_stops: true, profit: true, order_most: true, margin_level: true } : null),
        })), // prettier-ignore
        now,
        sign_in() {
            // Home signs somebody in; here, the sample person.
            if (user) return;
            user = "alice42";
            changed("SESSION", "BALANCES", "ORDERS", "HISTORY", "POSITIONS", "STOPS", "EXITS");
        },
        refresh() {
            // (whether the picture is live is the node's to say; a press reads it again, once)
            // (The lines not said until now take their own places among those said meanwhile: newest first, by seq.)
            entries.unshift(...unsaid);
            entries.sort((a, b) => (a.seq < b.seq ? 1 : a.seq > b.seq ? -1 : 0));
            unsaid = [];
            // (the wallet is asked again, and here it then says the person's rows)
            norows = null;
            changed("STAMP", "HISTORY", "SESSION", ...ALL, ...again());
        },

        // ------------------------------------------------- margin, in the plugin's shapes
        margin_market: (id) => open<MarginMarket | null>(["MARKETS", "POOL", "BOOK", "RATE"], () => {
            const m = markets.get(id);
            if (!m || !marginShow) return null;
            // (a market without a margin side: margin is not open there, and the page offers none)
            if (id !== MARGIN_MARKET) return { market: id, open: false, open_margin_ppm: Math.round(NEEDED * 1e6), base: null, quote: null, as_of: now() };
            const side = (token: TokenId, borrowed: Quantity, rate: Ppm) => ({ token, borrowed, rate_ppm: rate, min_borrow: leastLoan(token) });
            return { market: id, open: true, open_margin_ppm: Math.round(NEEDED * 1e6), base: side(m.base, m.borrowed.base, m.rate.base), quote: side(m.quote, m.borrowed.quote, m.rate.quote), as_of: now() };
        }), // prettier-ignore
        positions: (market) => open<Position[] | Unread>(["POSITIONS", "BALANCES", "POOL", "ORDERS", "SESSION", "RATE"], () => { const why = lost(); return why !== null ? { unread: why } : marginPositions(market); }), // prettier-ignore
        margin_move: (market, token, amount, to) => open<MoveQuote | null>(["POSITIONS", "BALANCES", "POOL", "ORDERS", "SESSION"], () => (lost() !== null ? null : marginMove(market, token, amount, to))),
        order_most: (market, side, limit, taking) => open<Quantity>(["POSITIONS", "BALANCES", "POOL", "BOOK", "ORDERS", "SESSION"], () => orderMost(market, side, limit, taking)),

        // ------------------------------------------------------------- stage 2 (the mock-up's alone)
        lending_market: (id) => open<LendingMarket | null>(["MARKETS", "POOL", "BOOK", "RATE"], () => {
            const m = markets.get(id);
            // (the margin screens of 2026-12-20: a market without a margin side has none, and the page offers none there)
            if (marginShow && id !== MARGIN_MARKET) return null;
            return stage2 && m ? { id, creation_margin: NEEDED * 1000, maintenance_margin: Math.round(RULES.closes * 1000), borrowed: m.borrowed, utilisation: m.utilisation, rate: m.rate, edge: m.edge, notice: NOTICE } : null;
        }), // prettier-ignore
        order_extras: open<OrderExtra[]>(["ORDERS", "BOOK", "SESSION"], () => (user && stage2 ? orders.map((o) => ({ id: o.id, mode: o.mode, earning: o.earning, interest: o.interest, notice_ends: o.notice_ends, after_notice: o.after_notice, ...(marginShow && o.loan > 0n ? { borrowed: o.loan } : null) })) : [])),
        margin_balances: (market) => open<MarginBalance[]>(["BALANCES", "POSITIONS", "POOL", "ORDERS", "SESSION"], () => (user && stage2 && market === MARGIN_MARKET ? [...margin.keys()].map((id) => ({ token: tok(id), amount: get(margin, id), movable: movableOf(id) })) : [])),
        open_positions: open<Stage2Position[]>(["POSITIONS", "BALANCES", "POOL", "ORDERS", "SESSION"], positionRows),
        exit: (market) => open<Exit | null>(["EXITS", "SESSION"], () => (user ? (exits.find((e) => e.market === market) ?? null) : null)),
        margin_quote: (order, atLeast) => open<Stage2Quote>(["POOL", "BOOK", "BALANCES", "ORDERS", "POSITIONS"], () => plan(order, atLeast).mq),
        cancel_exit: (market) => send(delay, () => {
            const e = exits.find((e) => e.market === market);
            if (!e) return "nothing done";
            exits = exits.filter((x) => x !== e);
            add(spot, M_(market).share, e.shares);
        }, "BALANCES", "EXITS"), // prettier-ignore
        move_lending_order: (id, limit, amount) => send(delay, () => {
            const o = orders.find((o) => o.id === id);
            if (!stage2 || !o) return "no order";
            const m = M_(o.market), g = restsAt(limit, o.side), token = offers(o); // prettier-ignore
            if (!g) return "bad price";
            const offered = o.side === "SELL" ? amount : quoteCeil(amount, g);
            const away = o.side === "SELL" ? rank(g) > rank(o.price) : rank(g) < rank(o.price);
            if ((away || offered < o.remaining) && o.earning) {
                // while it is lent: by notice
                o.notice_ends = now() + NOTICE;
                o.after_notice = { price: g, amount: offered };
                return;
            }
            if (offered > o.remaining + get(spot, token)) return "insufficient funds";
            addToLevel(o.market, o.side, o.price, -o.remaining, true);
            add(spot, token, o.remaining - offered);
            Object.assign(o, { price: g, remaining: offered });
            addToLevel(o.market, o.side, g, offered, true);
            edges(m);
        }, "MARKETS", "BOOK", "BALANCES", "ORDERS"), // prettier-ignore
        give_notice: (id) => send(delay, () => {
            const o = orders.find((o) => o.id === id);
            if (!stage2 || !o) return "no order";
            o.notice_ends = now() + NOTICE;
        }, "ORDERS"), // prettier-ignore
        pay_back: (market) => send(delay, () => {
            if (marginOf(market)) return "margin not open";
            const m = M_(market);
            // what is held pays back first; then just enough is traded
            for (const token of [m.quote, m.base]) {
                const back = min(get(borrowed, token), get(margin, token));
                add(borrowed, token, -back);
                add(margin, token, -back);
            }
            const bq = get(borrowed, m.quote), bb = get(borrowed, m.base); // prettier-ignore
            if (bq > 0n) {
                const want = min((get(margin, m.base) * BigInt(1_000_000 - m.fee)) / 1_000_000n, B((N(bq) / unit(m.quote) / poolPrice(m)) * 1.004 * unit(m.base)));
                const t = take({ base: m.X, quote: m.Y, k: m.K }, m.bids, "SELL", want, null, MAX_LEVELS, m.fee);
                if (t.base > 0n) { marginPays(m.base, t.base + t.fee); marginGets(m.quote, t.quote); applyTake(m, "SELL", t); } // prettier-ignore
            }
            if (bb > 0n) {
                const t = take({ base: m.X, quote: m.Y, k: m.K }, m.asks, "BUY", bb, null, MAX_LEVELS, m.fee);
                if (t.base > 0n) { marginPays(m.quote, t.quote + t.fee); marginGets(m.base, t.base); applyTake(m, "BUY", t); } // prettier-ignore
            }
            for (const token of [m.quote, m.base]) if (get(borrowed, token) < 100n) borrowed.delete(token);
        }, ...ALL), // prettier-ignore
    };
    return hooks;
}

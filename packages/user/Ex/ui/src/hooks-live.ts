// THE LIVE HOOKS: the client plugin of the app on `ex`, under Home's frame.
//
// Every query of the contract (hooks.ts) is ONE LIVE QUERY on the exchange's own plugin, prepared when the page
// was built (plugin-live.ts, queries/*.graphql): opened when a view asks, answered now and again at every change
// the plugin folds into its picture, withdrawn when the view stops it. Every intent is one call of the plugin,
// which signs through Home's frame as it does for any app. Nothing here reads once, keeps a copy, or starts a
// timer; `now()` is the device's clock, for "in 3 d" beside an order, and refreshes nothing.
//
// STAGE 2 (margin, lending, the exit queue) is on no network: `market_margin` answers null (every part closed),
// the other queries what an account without margin has, and the intents are refused in the service's words
// (`margin not open`), as the plugin's own stage 2 intents are. The plugin's schema (client-plugin/api) has none
// of plugin-2.schema yet: when it does, each line below becomes a prepared query like the ones above.
import { account, preferences } from "@psibase/common-lib";

import type * as H from "./hooks";
import { type Methods, flag, intent, plugin, shape, watch } from "./plugin-live";
import autoPermissionQuery from "./queries/auto-permission.graphql";
import balancesQuery from "./queries/balances.graphql";
import bookQuery from "./queries/book.graphql";
import candlesQuery from "./queries/candles.graphql";
import hasPermissionQuery from "./queries/has-permission.graphql";
import historyQuery from "./queries/history.graphql";
import marketQuery from "./queries/market.graphql";
import marketsQuery from "./queries/markets.graphql";
import ordersQuery from "./queries/orders.graphql";
import parsePriceQuery from "./queries/parse-price.graphql";
import poolEntryQuery from "./queries/pool-entry.graphql";
import poolHistoryQuery from "./queries/pool-history.graphql";
import quoteQuery from "./queries/quote.graphql";
import rateHistoryQuery from "./queries/rate-history.graphql";
import sidePoolsOfQuery from "./queries/side-pools-of.graphql";
import stampQuery from "./queries/stamp.graphql";
import stopsQuery from "./queries/stops.graphql";
import tradesQuery from "./queries/trades.graphql";
import walletTokensQuery from "./queries/wallet-tokens.graphql";

type Artifact = typeof bookQuery;
const u64 = (v: bigint): string => v.toString();
const ratio = (r: H.Ratio) => ({ quote: u64(r.quote), base: u64(r.base) });

/**
 * One field of the plugin's schema as a hook's live query. `field`: the answer's key; `nobody`: what is shown
 * where the field cannot be answered (nobody signed in); `ids`: the rows' `id` is a 64-bit key.
 */
const live =
    <T>(artifact: Artifact, variables: object, field: string, nobody?: T, ids = false): H.Live<T> =>
    (handler) =>
        watch<object, Record<string, unknown>, T>(
            artifact,
            variables,
            (data) => (data[field] === undefined || (data[field] === null && nobody !== undefined) ? undefined : (shape(data[field], ids) as T)),
            handler,
            nobody,
        );

const orderArg = (o: H.OrderInput): Methods["place_limit"]["args"]["order"] => ({
    market: o.market, mode: o.mode, side: o.side, amount: u64(o.amount), limit: ratio(o.limit), kind: o.kind, expires: o.expires, auto: o.auto,
}); // prettier-ignore

const NOT_OPEN = "margin not open";
const NO_QUOTE: H.Quote = { base: 0n, quote: 0n, fee: 0n, at_most: 0n, levels: 0, rests_at: null, rests: 0n, returned: 0n, minimum: 0n, reach: null, refused: null };
const notOpen = (): Promise<H.Receipt> => Promise.resolve({ state: "REFUSED", id: null, refused: NOT_OPEN });
/** A stage 2 query on a network without stage 2: answered once, with what an account without margin has. */
const fixed =
    <T>(value: T): H.Live<T> =>
    (handler) => {
        handler(value);
        return () => undefined;
    };

const scheme = (): H.Scheme => {
    const chosen = preferences.current.appearance;
    return chosen === "dark" || chosen === "light" ? chosen : "auto";
};

export const hooks: H.ExHooks = {
    // ---- the public picture
    markets: (first, after) => live<H.Market[]>(marketsQuery, { first, after }, "markets"),
    market: (id) => live<H.Market | null>(marketQuery, { id }, "market"),
    side_pools_of: (market, first, after) => live<H.Market[]>(sidePoolsOfQuery, { market, first, after }, "sidePoolsOf"),
    book: (market) => live<H.Level[]>(bookQuery, { market }, "book"),
    trades: (market, last, before) => live<H.Trade[]>(tradesQuery, { market, last, before: before === null ? null : u64(before) }, "trades"),
    candles: (market, interval, last, before) => live<H.Candle[]>(candlesQuery, { market, interval, last, before }, "candles"),
    pool_history: (market, interval, last, before) => live<H.PoolPoint[]>(poolHistoryQuery, { market, interval, last, before }, "poolHistory"),
    rate_history: (market, token, interval, last, before) => live<H.RatePoint[]>(rateHistoryQuery, { market, token, interval, last, before }, "rateHistory"),
    // (NOT LIVE is no field of the plugin's schema: it is `followed` of the answer, the library's word.)
    stamp: (handler) =>
        watch<object, { stamp?: { block: number } }, H.Stamp>(stampQuery, {}, (data, followed) => (data.stamp ? { block: data.stamp.block, live: followed } : undefined), handler),
    // ---- the person's picture (nobody signed in: nothing)
    orders: (market) => live<H.Order[]>(ordersQuery, { market }, "orders", [], true),
    stops: (market) => live<H.Stop[]>(stopsQuery, { market }, "stops", []),
    auto_permission: live<boolean>(autoPermissionQuery, {}, "autoPermission"),
    balances: (tokens) => live<H.Balance[]>(balancesQuery, { tokens }, "balances", []),
    // (Null is an answer here: the wallet has not let this app read. A list that could not be had is handed on the same.)
    wallet_tokens: (handler) =>
        watch<object, { walletTokens?: unknown }, H.Balance[] | null>(
            walletTokensQuery,
            {},
            (data) => (data.walletTokens === undefined || data.walletTokens === null ? undefined : (shape(data.walletTokens) as H.Balance[])),
            handler,
            undefined,
            () => null,
        ),
    // (A history that could not be read is not an empty one: whatever failed the read, it is handed on as unread.)
    history: (market, what, order, last, before) => (handler) =>
        watch<object, { history?: unknown }, H.Entry[] | H.Unread>(
            historyQuery,
            { market, what, order: order === null ? null : u64(order), last, before: before === null ? null : u64(before) },
            (data) => (data.history === undefined || data.history === null ? undefined : (shape(data.history) as H.Entry[])),
            handler,
            undefined,
            (unread) => ({ unread }),
        ),
    has_permission: (token) => live<H.Permission>(hasPermissionQuery, { token }, "hasPermission", { read: false, deposit: false }),
    // ---- previews
    // (A press of the form's button waits for these two, so each ALWAYS answers: where the plugin could not, the
    // quote is a refusal in the words of whoever failed it, and the price is not one.)
    quote: (order, at_least) => (handler) =>
        watch<object, { quote?: unknown }, H.Quote>(
            quoteQuery,
            {
                market: order.market, mode: order.mode, side: order.side, amount: u64(order.amount), limitQuote: u64(order.limit.quote), limitBase: u64(order.limit.base),
                kind: order.kind, atLeast: at_least === null ? null : u64(at_least),
            }, // prettier-ignore
            (data) => (data.quote === undefined || data.quote === null ? undefined : (shape(data.quote) as H.Quote)),
            handler,
            undefined,
            (why) => ({ ...NO_QUOTE, refused: why || "no answer" }),
        ),
    pool_entry: (market, base, quote) => live<H.PoolEntry>(poolEntryQuery, { market, base: u64(base), quote: u64(quote) }, "poolEntry"),
    parse_price: (market, side, text) => (handler) =>
        watch<object, { parsePrice?: unknown }, H.ParsedPrice | null>(
            parsePriceQuery,
            { market, side, text },
            (data) => (data.parsePrice === undefined ? undefined : (shape(data.parsePrice) as H.ParsedPrice | null)),
            handler,
            undefined,
            () => null,
        ),

    // ---- intents
    request_read: () => intent("request_read", {}),
    deposit: (token, amount, target, market, standing) => intent("deposit", { token, amount: u64(amount), target, market, standing }),
    withdraw: (token, amount) => intent("withdraw", { token, amount: u64(amount) }),
    create_market: (base, quote, base_amount, quote_amount, fee_ppm) => intent("create_market", { base, quote, base_amount: u64(base_amount), quote_amount: u64(quote_amount), fee_ppm }),
    place_limit: (order) => intent("place_limit", { order: orderArg(order) }),
    // (the plugin's `take` has no mode yet: a take on the Margin account is refused here, in the service's words)
    take: (market, side, amount, worst_price, at_least, mode) =>
        mode === "MARGIN" ? notOpen() : intent("take", { market, side, amount: u64(amount), worst_price: ratio(worst_price), at_least: u64(at_least) }),
    cancel: (order) => intent("cancel", { order: u64(order) }),
    cancel_all: (market) => intent("cancel_all", { market }),
    claim: (order) => intent("claim", { order: u64(order) }),
    set_expiry: (order, expires, auto) => intent("set_expiry", { order: u64(order), expires, auto }),
    place_stop: (stop) =>
        intent("place_stop", { stop: { market: stop.market, side: stop.side, trigger: ratio(stop.trigger), amount: u64(stop.amount), worst_price: ratio(stop.worst_price), at_least: u64(stop.at_least), auto: stop.auto } }),
    cancel_stop: (id) => intent("cancel_stop", { id }),
    tick: () => flag("tick"),
    enter_pool: (market, base, quote, at_least) => intent("enter_pool", { market, base: u64(base), quote: u64(quote), at_least: u64(at_least) }),
    exit_pool: (market, shares, at_least_base, at_least_quote) => intent("exit_pool", { market, shares: u64(shares), at_least_base: u64(at_least_base), at_least_quote: u64(at_least_quote) }),
    forget_history: () => flag("forget_history"),
    to_margin: (market, token, amount) => intent("to_margin", { market, token, amount: u64(amount) }),
    to_spot: (market, token, amount) => intent("to_spot", { market, token, amount: u64(amount) }),
    withdraw_margin: (market, token, amount) => intent("withdraw_margin", { market, token, amount: u64(amount) }),

    // ---- the page
    session: (handler) => plugin().onState((state) => handler({ user: state.status === "starting" || !state.user ? null : state.user })),
    settings: (handler) => {
        const say = () => handler({ scheme: scheme(), default_expiry: null, tolerance: 5000 });
        say();
        return preferences.subscribe(say);
    },
    features: fixed<H.Features>({ stage2: false }),
    now: () => Math.floor(Date.now() / 1000),
    sign_in: () => void account.signIn(),
    refresh: () => void flag("refresh"),

    // ---- stage 2 (hooks.ts PART 3): on no network. Every part is closed, so the page draws none of its views.
    market_margin: () => fixed<H.MarketMargin | null>(null),
    depth: () => fixed<H.Depth>({ bids: [], asks: [], threshold_bid: null, threshold_ask: null, mine: [] }),
    position: () => fixed<H.Position | null>(null),
    positions: fixed<H.Position[]>([]),
    lending: () => fixed<H.LendOrder[]>([]),
    exit: () => fixed<H.Exit | null>(null),
    exits: fixed<H.Exit[]>([]),
    margin_quote: () => fixed<H.MarginQuote>({ base: 0n, quote: 0n, fee: 0n, avg: null, at_most: 0n, borrow: 0n, repay: 0n, ratio_after_ppm: null, line_after: null, covers: 0, stopped: 0, returned: 0n, refused: NOT_OPEN }),
    pay_back_quote: () => fixed<H.PayBackQuote>({ base: 0n, quote: 0n, fee: 0n, avg: null, repay: 0n, ratio_after_ppm: null, line_after: null, refused: NOT_OPEN }),
    move_preview: () => fixed<H.MovePreview>({ max: 0n, ratio_after_ppm: null, line_after: null, refused: NOT_OPEN }),
    lend_preview: () => fixed<H.LendPreview>({ earning: false, threshold: null, free: true, notice_ends: null, refused: NOT_OPEN }),
    // (the plugin's own three moves, which it refuses in the service's words until margin is open)
    transfer: (market, token, amount, from, to) =>
        from === "SPOT" && to === "MARGIN" ? intent("to_margin", { market, token, amount: u64(amount) })
        : from === "MARGIN" && to === "SPOT" ? intent("to_spot", { market, token, amount: u64(amount) })
        : from === "MARGIN" && to === "WALLET" ? intent("withdraw_margin", { market, token, amount: u64(amount) })
        : notOpen(), // prettier-ignore
    pay_back: notOpen,
    refresh_margin: notOpen,
    move_lending_order: notOpen,
    give_notice: notOpen,
    set_notice_plan: notOpen,
    claim_exit: notOpen,
    cancel_exit: notOpen,
    cover: notOpen,
};

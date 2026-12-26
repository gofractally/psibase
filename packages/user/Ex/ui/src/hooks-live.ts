// THE LIVE HOOKS: the client plugin of the app on `ex`, under Home's frame.
//
// Every query of the contract (hooks.ts) is ONE LIVE QUERY on the exchange's own plugin, prepared when the page
// was built (plugin-live.ts, queries/*.graphql): opened when a view asks, answered now and again at every change
// the plugin folds into its picture, withdrawn when the view stops it. Every intent is one call of the plugin,
// which signs through Home's frame as it does for any app. Nothing here reads once, keeps a copy, or starts a
// timer; `now()` is the device's clock, for "in 3 d" beside an order, and refreshes nothing.
//
// MARGIN is the plugin's own (CONTRACT-NOTES 18): the market's margin side, the person's margin account, what an
// order or a move would do, each a live query; nothing of it is worked out here. WHAT THE PLUGIN HAS NO ANSWER FOR
// (lending, the pool's exit over time, "pay back") is the mock-up's alone: its queries answer nothing here and its
// intents are refused in the service's words (`margin not open`).
import { account, dock, preferences } from "@psibase/common-lib";

import type * as H from "./hooks";
import { unreadEntry, unreadQuote } from "./lib/failure";
import { type Methods, flag, intent, plugin, shape, watch } from "./plugin-live";
import autoPermissionQuery from "./queries/auto-permission.graphql";
import balancesQuery from "./queries/balances.graphql";
import bookQuery from "./queries/book.graphql";
import candlesQuery from "./queries/candles.graphql";
import hasPermissionQuery from "./queries/has-permission.graphql";
import historyStateQuery from "./queries/history-state.graphql";
import historyQuery from "./queries/history.graphql";
import marginMarketQuery from "./queries/margin-market.graphql";
import marginMoveQuery from "./queries/margin-move.graphql";
import marketQuery from "./queries/market.graphql";
import marketsQuery from "./queries/markets.graphql";
import orderMostQuery from "./queries/order-most.graphql";
import ordersQuery from "./queries/orders.graphql";
import parsePriceQuery from "./queries/parse-price.graphql";
import poolEntryQuery from "./queries/pool-entry.graphql";
import poolHistoryQuery from "./queries/pool-history.graphql";
import positionsQuery from "./queries/positions.graphql";
import quoteQuery from "./queries/quote.graphql";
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

/**
 * ONE LIST OF THE PERSON'S ROWS (balances, margin accounts). Nobody signed in: none, as the plugin's state says who
 * is. A SIGNED-IN PERSON'S ROWS THAT COULD NOT BE HAD ARE NOT "NONE": whatever failed the read (the wallet could not
 * say them: the field fails in the wallet's words), it is handed on as unread with those words, and an empty list is
 * handed on only where the plugin answered one.
 */
const rows =
    <T>(artifact: Artifact, variables: object, field: string): H.Live<T[] | H.Unread> =>
    (handler) =>
        watch<object, Record<string, unknown>, T[] | H.Unread>(
            artifact,
            variables,
            (data) => (data[field] === undefined || data[field] === null ? undefined : (shape(data[field]) as T[])),
            handler,
            undefined,
            (unread) => (signedIn() ? { unread } : []),
        );
const signedIn = (): boolean => !!plugin().state().user;

const orderArg = (o: H.OrderInput): Methods["place_limit"]["args"]["order"] => ({
    market: o.market, mode: o.mode, side: o.side, amount: u64(o.amount), limit: ratio(o.limit), kind: o.kind, expires: o.expires, auto: o.auto,
}); // prettier-ignore

const NOT_OPEN = "margin not open";
const notOpen = (): Promise<H.Receipt> => Promise.resolve({ state: "REFUSED", id: null, refused: NOT_OPEN });
/** A query of the mock-up's alone: answered once, with nothing. */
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
    // NOT LIVE is no field of the plugin's schema. It is two words together, both the library's: `followed` of the
    // answer (the plugin's: the node sends it its events), and THE HOST'S STATE of this page. A host that is not
    // "live" says so of everything the page shows, whatever the last answer said, and says why ("not live": the node
    // is at its limit, or the host holds this app's subscriptions until the person's next action here; "stale": the
    // connection dropped). The stamp is said again when the host's word changes, with no new answer, and is live
    // again when the host says so and the last answer was followed.
    stamp: (handler) => {
        let answered: { block: number; followed: boolean } | undefined;
        let host: { status: string; reason: string } = plugin().state();
        const say = () => {
            if (!answered) return;
            const why = host.status === "live" || host.status === "starting" ? "" : host.reason;
            handler({ block: answered.block, live: host.status === "live" && answered.followed, ...(why ? { reason: why } : {}) });
        };
        const stops = [
            watch<object, { stamp?: { block: number } }, { block: number; followed: boolean }>(
                stampQuery,
                {},
                (data, followed) => (data.stamp ? { block: data.stamp.block, followed } : undefined),
                (value) => {
                    answered = value;
                    say();
                },
            ),
            plugin().onState((state) => {
                const same = state.status === host.status && state.reason === host.reason;
                host = state;
                if (!same) say();
            }),
        ];
        return () => {
            for (const stop of stops) stop();
        };
    },
    // ---- the person's picture (nobody signed in: nothing)
    orders: (market) => live<H.Order[]>(ordersQuery, { market }, "orders", [], true),
    stops: (market) => live<H.Stop[]>(stopsQuery, { market }, "stops", []),
    auto_permission: live<boolean>(autoPermissionQuery, {}, "autoPermission"),
    balances: (tokens) => rows<H.Balance>(balancesQuery, { tokens }, "balances"),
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
    // (Where the history itself could not be read, `history` says so: this then claims nothing.)
    history_state: live<H.HistoryState>(historyStateQuery, {}, "historyState", { behind: false, failed: null }),
    has_permission: (token) => live<H.Permission>(hasPermissionQuery, { token }, "hasPermission", { read: false, deposit: false }),
    // ---- previews
    // (A press of the form's button waits for these two, so each ALWAYS answers: where the plugin could not, the
    // quote is a refusal that says only that it was not read, with what failed the read beside it (`unread`), and the
    // price is not one. The words of whoever failed the read are written for a log: the page says such a reading by
    // its kind and keeps them behind "Details".)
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
            unreadQuote,
        ),
    // (A press of the sheet's button waits for this one, so it ALWAYS answers: as `quote` does.)
    pool_entry: (market, base, quote) => (handler) =>
        watch<object, { poolEntry?: unknown }, H.PoolEntry>(
            poolEntryQuery,
            { market, base: u64(base), quote: u64(quote) },
            (data) => (data.poolEntry === undefined || data.poolEntry === null ? undefined : (shape(data.poolEntry) as H.PoolEntry)),
            handler,
            undefined,
            unreadEntry,
        ),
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
    // (the two short names are plain texts; none given: the five older arguments alone)
    create_market: (base, quote, base_amount, quote_amount, fee_ppm, names) =>
        intent("create_market", { base, quote, base_amount: u64(base_amount), quote_amount: u64(quote_amount), fee_ppm, ...(names ? { base_name: names.base, quote_name: names.quote } : {}) }),
    place_limit: (order) => intent("place_limit", { order: orderArg(order) }),
    // (`mode`: the account the order pays from and is paid into; none said: the exchange balance)
    take: (market, side, amount, worst_price, at_least, mode) => intent("take", { market, side, amount: u64(amount), worst_price: ratio(worst_price), at_least: u64(at_least), mode: mode ?? "SPOT" }),
    cancel: (order) => intent("cancel", { order: u64(order) }),
    cancel_all: (market) => intent("cancel_all", { market }),
    claim: (order) => intent("claim", { order: u64(order) }),
    set_expiry: (order, expires, auto) => intent("set_expiry", { order: u64(order), expires, auto }),
    place_stop: (stop) =>
        intent("place_stop", { stop: { market: stop.market, side: stop.side, trigger: ratio(stop.trigger), amount: u64(stop.amount), worst_price: ratio(stop.worst_price), at_least: u64(stop.at_least), auto: stop.auto } }),
    cancel_stop: (id) => intent("cancel_stop", { id }),
    send_stop: (id) => intent("send_stop", { id }),
    dismiss_stop: (id) => intent("dismiss_stop", { id }),
    tick: () => flag("tick"),
    // (the one question: the host puts it at this call, which the page makes at the person's press alone; no answer is not a yes)
    allow_auto: () => flag("allow_auto"),
    enter_pool: (market, base, quote, at_least) => intent("enter_pool", { market, base: u64(base), quote: u64(quote), at_least: u64(at_least) }),
    exit_pool: (market, shares, at_least_base, at_least_quote) => intent("exit_pool", { market, shares: u64(shares), at_least_base: u64(at_least_base), at_least_quote: u64(at_least_quote) }),
    forget_history: () => flag("forget_history"),
    to_margin: (market, token, amount) => intent("to_margin", { market, token, amount: u64(amount) }),
    to_spot: (market, token, amount) => intent("to_spot", { market, token, amount: u64(amount) }),
    withdraw_margin: (market, token, amount) => intent("withdraw_margin", { market, token, amount: u64(amount) }),

    // ---- the page
    session: (handler) => plugin().onState((state) => handler({ user: state.status === "starting" || !state.user ? null : state.user })),
    // (the dock's word, which knows which app is in front; on a page of its own it is the document's)
    shown: (handler) => {
        handler(dock.visible());
        return dock.onVisibility((visible) => handler(visible));
    },
    settings: (handler) => {
        const say = () => handler({ scheme: scheme(), default_expiry: null, tolerance: 5000 });
        say();
        return preferences.subscribe(say);
    },
    features: fixed<H.Features>({ stage2: false, margin: true, margin_level: true, order_most: true, profit: true }),
    now: () => Math.floor(Date.now() / 1000),
    sign_in: () => void account.signIn(),
    refresh: () => void flag("refresh"),

    // ---- margin: the plugin's own
    margin_market: (market) => live<H.MarginMarket | null>(marginMarketQuery, { market }, "marginMarket", null),
    positions: (market) => rows<H.Position>(positionsQuery, { market }, "positions"),
    margin_move: (market, token, amount, from, to) => (handler) =>
        watch<object, { marginMove?: unknown }, H.MoveQuote | null>(
            marginMoveQuery,
            { market, token, amount: u64(amount), from, to },
            (data) => (data.marginMove === undefined || data.marginMove === null ? undefined : (shape(data.marginMove) as H.MoveQuote)),
            handler,
            undefined,
            () => null,
        ),
    // (The most of an order is a figure of the plugin's own working, with the exchange's own reason where nothing can
    // be had. The page asks at a press and closes the question at its first answer. Where it is not said (the account
    // not held yet, the wallet could not say it) the page is handed nought with no reason.)
    order_most: (market, side, limit, taking) => (handler) =>
        watch<object, { orderMost?: { most: string | number; refused?: string | null } | null }, H.OrderMost>(
            orderMostQuery,
            { market, side, limitQuote: u64(limit.quote), limitBase: u64(limit.base), taking },
            (data) => (data.orderMost ? { most: BigInt(data.orderMost.most), refused: data.orderMost.refused ?? null } : undefined),
            handler,
            { most: 0n, refused: null },
        ),

    // ---- the mock-up's alone: on no network
    lending_market: () => fixed<H.LendingMarket | null>(null),
    order_extras: fixed<H.OrderExtra[]>([]),
    exit: () => fixed<H.Exit | null>(null),
    lend_quote: () => fixed<H.LendQuote>({ earning: null }),
    cancel_exit: notOpen,
    move_lending_order: notOpen,
    give_notice: notOpen,
};

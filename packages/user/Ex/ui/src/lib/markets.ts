// THE MARKETS HOME, worked out: how a token is named, a market's figures for a card or a row, what "top" means,
// the tabs, the search, and which markets are a person's favourites. Nothing here draws.
//
// ONLY WHAT THE EXCHANGE HAS. Of a market it knows the last price, its trades (so a change, a volume, a count and a
// line of prices), its pool and its fee. It knows no market cap, no supply and no sentiment, and none is worked out.
//
// WHAT "TOP" IS. The volumes of two markets priced in different tokens cannot be compared (1,000 USD against 3 BTC),
// so: AMONG THE MARKETS OF ONE QUOTE TOKEN the top is the most traded BY VOLUME, in that token; ACROSS TOKENS it is
// the most TRADES in 24 hours, a count with no unit. (Not done: every volume brought to one token through the
// markets' own prices. That needs one token chosen for all, a path of markets to it for every token, and one trade
// in a thin market on the path would move a rank.)
import { hooks } from "#hooks";

import type { Balance, ExHooks, HomeHooks, Market, MarketId, MarketStat, Order, Position, TokenInfo } from "../hooks";
import { tokenLabel } from "../view";
import { about, ratioNumber, trim, units } from "./num";

/** The hooks, with what the home asks beside them where a build answers it (hooks.ts, part 4). */
export const home: ExHooks & Partial<HomeHooks> = hooks;

// ------------------------------------------------------------------ names
/** A token's name for a person and, where the name is not it, its handle. */
export type Named = { name: string; handle: string | null };
/** The market whose pool's shares this token is. */
export const poolOf = (token: TokenInfo, markets: Market[]): Market | null => markets.find((m) => m.share_token === token.id) ?? null;
/**
 * HOW A TOKEN IS NAMED: the person's own name for it where they have one, else its issuer's display name, else its
 * handle; the handle is the true identifier and goes with every name that is not it. A pool's shares have no handle:
 * they are named by their market.
 */
export function named(token: TokenInfo, markets: Market[]): Named {
    const name = token.own || token.display || tokenLabel(token, markets);
    return { name, handle: token.name && token.name !== name ? token.name : null };
}
/** The short word for a token beside a figure: its handle (a pool's shares: their market). */
export const unitOf = (token: TokenInfo, markets: Market[]): string => tokenLabel(token, markets);
/** A market's two names, and under them its two handles where a name is not the handle. */
export function pairNamed(m: Market, markets: Market[]): { title: string; handles: string | null } {
    const b = named(m.base, markets), q = named(m.quote, markets); // prettier-ignore
    const handles = `${m.base.name ?? "Pool shares"}/${m.quote.name ?? "Pool shares"}`;
    return { title: `${b.name}/${q.name}`, handles: b.handle || q.handle || !m.base.name || !m.quote.name ? handles : null };
}

// ---------------------------------------------------------------- figures
export type Trend = "up" | "down" | "flat" | "none";
/** A market as a card or a row has it. Prices and amounts are numbers of whole tokens here: they are drawn, not sent. */
export type Row = {
    market: Market;
    title: string;
    handles: string | null;
    /** Another market trades the same two tokens: the two differ by their fee, which is then said with the name. */
    twin: boolean;
    /** The last price; of a market never traded, its pool's. */
    price: number;
    traded: boolean;
    /** The change in 24 hours and in 7 days, in hundredths of a percent. Null: no price that old (or nothing answers it). */
    change: number | null;
    week: number | null;
    trend: Trend;
    /** The 24 hours' prices, oldest first. */
    line: number[];
    /** Traded in 24 hours, in the quote token; null: nothing answers it. */
    volume: number | null;
    trades: number | null;
    /** The pool: twice what it holds of the quote token. */
    pool: number;
};
const hundredths = (now: number, was: number | null): number | null => (was && now ? Math.round((now / was - 1) * 1e4) : null);
export const trendOf = (change: number | null): Trend => (change === null ? "none" : change > 0 ? "up" : change < 0 ? "down" : "flat");

export function rowsOf(markets: Market[], stats: MarketStat[] | undefined): Row[] {
    const by = new Map((stats ?? []).map((s) => [s.market, s]));
    return markets.map((m) => {
        const bp = m.base.precision, qp = m.quote.precision, s = by.get(m.id); // prettier-ignore
        const num = (r: { quote: bigint; base: bigint } | null | undefined) => (r ? ratioNumber(r, bp, qp) : null);
        const pool = ratioNumber(m.pool, bp, qp), price = num(m.last) ?? pool; // prettier-ignore
        const change = m.last && s ? hundredths(price, num(s.was_24h)) : null;
        return {
            market: m, ...pairNamed(m, markets), twin: markets.some((o) => o.id !== m.id && o.base.id === m.base.id && o.quote.id === m.quote.id), price, traded: !!m.last, change, week: m.last && s ? hundredths(price, num(s.was_7d)) : null, trend: trendOf(change),
            line: s ? s.line.map((r) => ratioNumber(r, bp, qp)) : [], volume: s ? units(s.volume.quote, qp) : null, trades: s ? s.trades : null, pool: 2 * units(m.pool.quote, qp),
        }; // prettier-ignore
    });
}

/** A change, as it is read: +2.31%, −0.40%, 0.00%. */
export const changeText = (hundredths: number): string => (hundredths > 0 ? "+" : hundredths < 0 ? "−" : "") + (Math.abs(hundredths) / 100).toFixed(2) + "%";
/** A worked-out amount, short: 5.38M, 471.2K, 21.84. */
export const short = (v: number, places: number): string =>
    v >= 1e9 ? trim(v / 1e9, 2) + "B" : v >= 1e6 ? trim(v / 1e6, 2) + "M" : v >= 1e4 ? trim(v / 1e3, 1) + "K" : about(v, places, 0);

// ------------------------------------------------------------ tabs, search
/** "fav", "all", "pools", or a token's id: the markets priced in that token. */
export type Tab = string;
/** The tokens markets are priced in, the one of the most markets first. */
export function quoteTokens(markets: Market[]): TokenInfo[] {
    const count = new Map<number, { token: TokenInfo; n: number }>();
    for (const m of markets) count.set(m.quote.id, { token: m.quote, n: (count.get(m.quote.id)?.n ?? 0) + 1 });
    return [...count.values()].sort((a, b) => b.n - a.n || a.token.id - b.token.id).map((c) => c.token);
}
/** Whether the tab is one quote token's (its figures can then be compared). */
export const oneQuote = (tab: Tab): boolean => /^\d+$/.test(tab);
export function inTab(row: Row, tab: Tab, favs: Favs): boolean {
    if (tab === "fav") return isFav(favs, row.market.id);
    if (tab === "pools") return row.market.side_pool_of !== null;
    return tab === "all" || String(row.market.quote.id) === tab;
}
/** What a person may type to find a market: a name, a handle, a pair with or without its stroke. */
export function matches(row: Row, typed: string): boolean {
    const words = typed.toLowerCase().split(/[\s/]+/).filter(Boolean);
    const m = row.market, text = [row.title, row.handles ?? "", m.base.name ?? "", m.quote.name ?? "", m.base.display ?? "", m.quote.display ?? ""].join(" ").toLowerCase(); // prettier-ignore
    return words.every((w) => text.includes(w));
}

// -------------------------------------------------------------------- top
const desc = (a: number | null, b: number | null) => (b ?? -1) - (a ?? -1);
/** The top first (the note at the head of this file). */
export const top = (rows: Row[], byVolume: boolean): Row[] => [...rows].sort((a, b) => (byVolume ? desc(a.volume, b.volume) : 0) || desc(a.trades, b.trades) || a.market.id - b.market.id);

export type SortKey = "top" | "name" | "price" | "change" | "week" | "volume" | "trades" | "pool" | "fee";
/**
 * A list by one of its columns. A price, a volume and a pool are amounts of the market's quote token: where the rows
 * are of several, they are put together token by token (the token of the most trades first) and ordered inside each.
 */
export function sorted(rows: Row[], key: SortKey, down: boolean, byVolume: boolean): Row[] {
    if (key === "top") return top(rows, byVolume);
    const dir = down ? -1 : 1;
    const value = (r: Row): number | string | null =>
        key === "name" ? r.title.toLowerCase() : key === "price" ? r.price : key === "change" ? r.change : key === "week" ? r.week : key === "volume" ? r.volume : key === "trades" ? r.trades : key === "pool" ? r.pool : r.market.fee_ppm;
    const weight = new Map<number, number>();
    if (key === "price" || key === "volume" || key === "pool") for (const r of rows) weight.set(r.market.quote.id, (weight.get(r.market.quote.id) ?? 0) + (r.trades ?? 0));
    return [...rows].sort((a, b) => {
        const token = (weight.get(b.market.quote.id) ?? 0) - (weight.get(a.market.quote.id) ?? 0) || (weight.size ? a.market.quote.id - b.market.quote.id : 0);
        if (token) return token;
        const x = value(a), y = value(b); // prettier-ignore
        // (what has no figure is last, whichever way the column runs)
        if (x === null || y === null) return x === y ? a.market.id - b.market.id : x === null ? 1 : -1;
        return (typeof x === "string" ? x.localeCompare(y as string) : x - (y as number)) * dir || a.market.id - b.market.id;
    });
}

/** The markets of one asset (the token traded), the top one first. */
export type Group = { token: TokenInfo; rows: Row[] };
/** By asset; the asset whose markets are the most traded first. */
export function groups(rows: Row[], byVolume: boolean): Group[] {
    const made = new Map<number, Group>();
    for (const r of top(rows, byVolume)) {
        const g = made.get(r.market.base.id) ?? { token: r.market.base, rows: [] };
        g.rows.push(r);
        made.set(g.token.id, g);
    }
    const sum = (g: Group) => g.rows.reduce((t, r) => t + ((byVolume ? r.volume : r.trades) ?? 0), 0);
    return [...made.values()].sort((a, b) => sum(b) - sum(a) || a.token.id - b.token.id);
}

/** The tiles above the home. Movers: the largest change in 24 hours, either way, of the markets traded in them. New: the markets made last (their ids rise as they are made). */
export function tiles(rows: Row[], each = 3): { movers: Row[]; traded: Row[]; fresh: Row[] } {
    const active = rows.filter((r) => (r.trades ?? 0) > 0);
    return {
        movers: active.filter((r) => r.change !== null).sort((a, b) => Math.abs(b.change!) - Math.abs(a.change!) || a.market.id - b.market.id).slice(0, each),
        traded: top(active, false).slice(0, each),
        fresh: [...rows].sort((a, b) => b.market.id - a.market.id).slice(0, each),
    }; // prettier-ignore
}

// ------------------------------------------------------------- favourites
/**
 * A person's favourites: the markets they starred, and BY THEMSELVES the markets in which they have something (`auto`:
 * the market and why, in words: "2 orders"). A market that is there by itself keeps its star while that lasts.
 */
export type Favs = { stars: MarketId[]; auto: Map<MarketId, string>; signedIn: boolean; toggle(market: MarketId): void };
export const isFav = (favs: Favs, market: MarketId): boolean => favs.auto.has(market) || favs.stars.includes(market);

/**
 * The markets in which the person has open orders, (stage 2) a margin position, or shares of the pool, and the words
 * for it. ONE reason a market, the first of these that holds: a mark is read at a glance, and it is true as long as
 * the star is kept (when the orders are gone the shares are the reason).
 */
export function autoFavourites(markets: Market[], orders: Order[], balances: Balance[], positions: Position[]): Map<MarketId, string> {
    const why = new Map<MarketId, string>();
    const add = (market: MarketId, text: string) => void (why.has(market) || !markets.some((m) => m.id === market) || why.set(market, text));
    const counts = new Map<MarketId, number>();
    for (const o of orders) counts.set(o.market, (counts.get(o.market) ?? 0) + 1);
    for (const [market, n] of counts) add(market, n === 1 ? "1 order" : `${n} orders`);
    for (const p of positions) add(p.market, "Position");
    for (const b of balances) {
        const of = b.spot + b.in_orders > 0n ? markets.find((m) => m.share_token === b.token.id) : undefined;
        if (of) add(of.id, "Pool shares");
    }
    return why;
}

/** What the market menu lists: the favourites; where there is none (nobody signed in, or nothing starred yet), the few most traded. */
export function menuOf(rows: Row[], favs: Favs, few = 5): { heading: string; rows: Row[] } {
    const mine = top(rows.filter((r) => isFav(favs, r.market.id)), false); // prettier-ignore
    return mine.length ? { heading: "Favourites", rows: mine } : { heading: "Top markets", rows: top(rows, false).slice(0, few) };
}

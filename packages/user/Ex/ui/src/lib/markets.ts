// THE MARKETS' CARDS AND LIST, worked out: a market's figures for a card or a row, what "top" means, the tabs, the
// search, and which markets are a person's favourites. Nothing here draws, and nothing here names a token: what a
// token and a market are called is the page's one rule (`view.ts` `tokenShown`, `pairName`).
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
import { type Day, dayOf, pairName, tokenShown } from "../view";
import { about, ratioNumber, trim, units } from "./num";

/** The hooks, with what the home asks beside them where a build answers it (hooks.ts, part 5). */
export const home: ExHooks & Partial<HomeHooks> = hooks;
/**
 * WHETHER THIS BUILD ANSWERS A MARKET'S 24 HOURS (the line, the change, the volume, the trades, the 7 days). Where it
 * does not, a card and a row say the market's DAY, which the list of markets itself answers (view.ts `dayOf`, as the
 * market's strip says it), and nothing of the 24 hours is drawn: no line, no column, no dash in its place.
 */
export const has24h = (): boolean => !!home.market_stats;

// ---------------------------------------------------------------- figures
export type Trend = "up" | "down" | "flat" | "none";
/** A market as a card or a row has it. Prices and amounts are numbers of whole tokens here: they are drawn, not sent. */
export type Row = {
    market: Market;
    /** The market in words, its two tokens' short names: what a list is ordered by and searched for. */
    name: string;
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
    /** The market's day, as its strip says it. */
    day: Day;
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
            market: m, name: pairName(m, markets), price, traded: !!m.last, change, week: m.last && s ? hundredths(price, num(s.was_7d)) : null, trend: trendOf(change),
            line: s ? s.line.map((r) => ratioNumber(r, bp, qp)) : [], volume: s ? units(s.volume.quote, qp) : null, trades: s ? s.trades : null, pool: 2 * units(m.pool.quote, qp),
            day: dayOf(m),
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
export function matches(row: Row, typed: string, markets: Market[]): boolean {
    const words = typed.toLowerCase().split(/[\s/]+/).filter(Boolean);
    const m = row.market, said = (t: TokenInfo) => { const s = tokenShown(t, markets); return `${s.name} ${s.handle}`; }; // prettier-ignore
    const text = [row.name, said(m.base), said(m.quote)].join(" ").toLowerCase();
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
 * `day`: the change and the volume are the day's (`Row.day`), and the day's volume is of the token traded.
 */
export function sorted(rows: Row[], key: SortKey, down: boolean, byVolume: boolean, day = false): Row[] {
    if (key === "top") return top(rows, byVolume);
    const dir = down ? -1 : 1;
    const value = (r: Row): number | string | null =>
        key === "name" ? r.name.toLowerCase() : key === "price" ? r.price : key === "change" ? (day ? r.day.change : r.change) : key === "week" ? r.week
        : key === "volume" ? (day ? r.day.volume : r.volume) : key === "trades" ? r.trades : key === "pool" ? r.pool : r.market.fee_ppm; // prettier-ignore
    const of = (r: Row): number => (key === "volume" && day ? r.market.base.id : r.market.quote.id);
    const weight = new Map<number, number>();
    if (key === "price" || key === "volume" || key === "pool") for (const r of rows) weight.set(of(r), (weight.get(of(r)) ?? 0) + (r.trades ?? 0));
    return [...rows].sort((a, b) => {
        const token = (weight.get(of(b)) ?? 0) - (weight.get(of(a)) ?? 0) || (weight.size ? of(a) - of(b) : 0);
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

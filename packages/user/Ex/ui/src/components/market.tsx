// THE MARKET'S OWN PANELS: the strip with the market's name, its star and
// the menu of the person's favourites under it, the chart panel, the order
// book, the trades, and Details (the one place where the plumbing is said).
import { type ReactNode, useLayoutEffect, useMemo, useRef, useState } from "react";

import type { LendingMarket, Level, MarginMarket, Market, Order, OrderExtra, Quantity, Stamp } from "../hooks";
import { type Favs, isFav } from "../lib/markets";
import { about, clock, fixed, pct, trim, units } from "../lib/num";
import { levelBase } from "../lib/pool";
import { useLive, useNarrow, useSize } from "../lib/use";
import { DAY, FORCED_COVER, dayChange, dayOf, daySince, dayVolume, marketsAlike, prices, tokenLabel, usePage } from "../view";
import { Star } from "./star";
import { Pair, Tok } from "./token";
import { Brand } from "./top";
import { DepthChart, PoolChart, PriceChart, ZOOMS, zoomName, zoomStep } from "./charts";

export const INTERVALS: [number, string][] = [[60, "1m"], [300, "5m"], [900, "15m"], [3600, "1h"], [14400, "4h"], [86400, "1d"]]; // prettier-ignore
export type ChartMode = "price" | "depth" | "pool";

// ------------------------------------------------------------------ strip
/**
 * THE MENU UNDER THE MARKET'S NAME IS THE PERSON'S FAVOURITES, and only those (lib/markets.ts `Favs`): the markets
 * they starred, and by themselves the markets in which they have orders, a margin account or shares of the pool,
 * each of those with why. Every other market is in the list of all markets, which the menu leads to; the star by
 * the name puts the market shown into the menu and takes it out. (Where the build keeps no stars none is drawn,
 * and the menu is the markets the person has something in.)
 */
export function Strip({ market, stamp, punit, favs }: { market: Market; stamp: Stamp | undefined; punit: number; favs: Favs }) {
    const page = usePage(), px = prices(market); // prettier-ignore
    const [picking, setPicking] = useState(false);
    // (a market that reads as another of the network does is written with its handles: the page's one rule, `marketsAlike`)
    const alike = marketsAlike(page.markets);
    // THE MARKET'S DAY (view.ts `dayOf`: the one source of it, which the markets' cards and list say it from as well)
    // (which way the day goes is worn by the price and by the change: up, down, or neither where it has not moved or no change is said)
    const day = dayOf(market), way = day.way === "up" || day.way === "down" ? day.way : undefined; // prettier-ignore
    const size = 2 * (punit ? units(market.pool.base, px.bp) : units(market.pool.quote, px.qp));
    // (the strip's height is told to the page's rows: ex.css `--strip`. Long names make it two lines high, and the
    // panes under it are sized so that they end at the window's edge)
    const strip = useRef<HTMLElement>(null);
    useLayoutEffect(() => {
        const el = strip.current;
        if (!el) return;
        const tell = () => document.documentElement.style.setProperty("--strip", `${el.offsetHeight}px`);
        tell();
        const sized = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(tell);
        sized?.observe(el);
        return () => {
            sized?.disconnect();
            document.documentElement.style.removeProperty("--strip");
        };
    }, []);
    return (
        <section className="panel" id="strip" ref={strip}>
            <Brand />
            <button id="pick" aria-haspopup="listbox" aria-expanded={picking} onClick={() => setPicking(!picking)}>
                <span id="pair"><Pair m={market} full plain /></span>
                <span className="car" />
            </button>
            <Star market={market.id} favs={favs} />
            <div id="last" className={way}>{px.shown}</div>
            <div className="stat" id="today" title={daySince(day, page.hooks.now())}><small>{DAY.change}</small><b id="chg" className={way}>{dayChange(day) || "—"}</b></div>
            <div className="stat wideonly"><small>{DAY.high}</small><b id="hi">{day.high === null ? "—" : px.text(day.high)}</b></div>
            <div className="stat wideonly"><small>{DAY.low}</small><b id="lo">{day.low === null ? "—" : px.text(day.low)}</b></div>
            <div className="stat wideonly"><small>{DAY.volume}</small><b id="vol">{dayVolume(day, market)} <Tok t={market.base} m={market} /></b></div>
            <div className="stat wideonly"><small>Pool</small><b id="poolstat">{about(size, punit ? px.bp : px.qp, punit ? 2 : 0)} <Tok t={punit ? market.base : market.quote} m={market} /></b></div>
            <div className="stat"><small>Fee</small><b id="feestat">{pct(market.fee_ppm)}</b></div>
            <div id="live">
                {stamp && !stamp.live ? (
                    <>
                        <span className="badge off"><i />Not live</span>
                        <button className="ghost" id="refresh" onClick={() => page.hooks.refresh()}>Refresh</button>
                    </>
                ) : (
                    <span className="badge"><i />Live</span>
                )}
            </div>
            {picking && (
                <div id="picker" role="listbox">
                    {page.markets.filter((m) => isFav(favs, m.id)).map((m) => {
                        const p = prices(m), of = m.side_pool_of !== null ? page.markets.find((x) => x.id === m.side_pool_of) : undefined, why = favs.auto.get(m.id); // prettier-ignore
                        return (
                            <button key={m.id} className="row" role="option" aria-selected={m.id === market.id} aria-current={m.id === market.id} data-mk={m.id} onClick={() => { setPicking(false); page.go(m.id); }}>
                                <b>
                                    <Pair m={m} full={alike.has(m.id)} plain />
                                    {of && <span className="sidetag">Side pool of <Pair m={of} /></span>}
                                    {why && <small><span className="tag mine">{why}</span></small>}
                                </b>
                                <span>{p.text(p.last)}</span>
                                {/* (every row says its market's fee: two markets of the same two tokens are told apart by it here) */}
                                <span className="dim fee">{pct(m.fee_ppm)}</span>
                            </button>
                        ); // prettier-ignore
                    })}
                    <button className="all" id="allmk" onClick={() => { setPicking(false); page.to({ at: "markets" }); }}>All markets</button>
                    <button className="new" id="newmk" onClick={() => { setPicking(false); if (page.user) page.open({ kind: "new" }); else page.hooks.sign_in(); }}>+ New market</button>
                </div>
            )}
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------------ chart
export function ChartPanel(props: {
    market: Market; book: Level[]; mode: ChartMode; setMode: (m: ChartMode) => void; interval: number; setInterval: (iv: number) => void;
    punit: number; setPunit: (u: number) => void; zoom: number; setZoom: (z: number) => void; margin: LendingMarket | null;
    /** The market's margin side (the plugin's): its two borrow rates now stand among the Pool tab's figures. Null, or not open: none. */
    rates: MarginMarket | null;
    marked: { order: Order; lend: boolean } | null; preview: number | null;
}) {
    const { market, mode, interval, punit, zoom, margin, rates } = props; // prettier-ignore
    const page = usePage(), { hooks } = page; // prettier-ignore
    const [read, setRead] = useState<HTMLElement | null>(null);
    const candles = useLive(`candles:${market.id}:${interval}`, mode === "price" ? () => hooks.candles(market.id, interval, 300, null) : null);
    const points = useLive(`pool:${market.id}:${interval}`, mode === "pool" ? () => hooks.pool_history(market.id, interval, 300, null) : null);
    const seg = (id: string, items: [string | number, ReactNode][], value: string | number, set: (v: never) => void) => (
        <div className="seg" id={id}>
            {items.map(([v, text]) => <button key={v} aria-pressed={v === value} onClick={() => set(v as never)}>{text}</button>)}
        </div>
    ); // prettier-ignore
    const modes: [string, string][] = [["price", "Price"], ["depth", "Depth"], ["pool", "Pool"]]; // prettier-ignore
    return (
        <section className="panel" id="chart">
            <div className="phead">
                {seg("mode", modes, mode, props.setMode)}
                {mode !== "depth" && seg("ivals", INTERVALS, interval, props.setInterval)}
                {mode === "pool" && seg("punit", [[0, <Tok t={market.quote} m={market} />], [1, <Tok t={market.base} m={market} />]], punit, props.setPunit)}
                {mode === "depth" && seg("zooms", ZOOMS.map((z, i): [number, string] => [i, zoomName(z)]), zoom, props.setZoom)}
            </div>
            <div id="ohlc" className={mode === "depth" ? "wrap" : ""} ref={setRead} />
            {/* (what borrowing costs now, of each token: the rate a year, by the page's one word for a rate; said here, where the pool that lends is drawn) */}
            {mode === "pool" && rates?.open && (rates.base || rates.quote) && (
                <div id="brates">
                    <span>Borrow APR</span>
                    {rates.quote && <b data-rate="quote">{pct(rates.quote.rate_ppm)} <Tok t={market.quote} m={market} /></b>}
                    {rates.base && <b data-rate="base">{pct(rates.base.rate_ppm)} <Tok t={market.base} m={market} /></b>}
                </div>
            )}
            <div id="plot">
                {mode === "price" && candles && <PriceChart market={market} candles={candles} interval={interval} now={hooks.now()} readInto={read} />}
                {mode === "depth" && (
                    <DepthChart market={market} book={props.book} zoom={zoom} onZoom={(d) => props.setZoom(zoomStep(zoom, d))} edge={margin?.edge} marked={props.marked} preview={props.preview} readInto={read} />
                )}
                {mode === "pool" && points && <PoolChart market={market} points={points} interval={interval} now={hooks.now()} inBase={!!punit} readInto={read} />}
            </div>
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------------- book
/** The height of one level of the book (ex.css `.lv`). */
const LEVEL_HIGH = 22;
export function Book({ market, book, mine, onPick }: { market: Market; book: Level[]; mine: Order[]; onPick: (level: Level) => void }) {
    // THE BOOK SHOWS THE LEVELS THAT FIT, each whole: where its panel is shorter (a short window), fewer on each side,
    // never one cut through at the panel's edge. (Narrow: the panel is as high as its levels; six on each side.)
    const asks = useRef<HTMLDivElement>(null), room = useSize(asks).h, narrow = useNarrow(); // prettier-ignore
    const px = prices(market), n = narrow ? 6 : room > 0 ? Math.max(1, Math.min(7, Math.floor(room / LEVEL_HIGH))) : 7; // prettier-ignore
    const own = useMemo(() => new Set(mine.filter((o) => o.market === market.id && o.remaining > 0n).map((o) => `${o.side}:${o.price.m}:${o.price.x}`)), [mine, market.id]);
    const rows = (side: "BUY" | "SELL") => {
        let cum = 0;
        const a = book.filter((l) => l.side === side).slice(0, n).map((l) => {
            const amt = units(levelBase(l), px.bp);
            cum += amt;
            return { l, amt, cum };
        }); // prettier-ignore
        const max = a.length ? a[a.length - 1].cum : 1;
        const out = a.map((r) => (
            <button key={r.l.price.m + ":" + r.l.price.x} className={`lv ${side === "SELL" ? "ask" : "bid"}${own.has(`${side}:${r.l.price.m}:${r.l.price.x}`) ? " mine" : ""}`} onClick={() => onPick(r.l)}>
                <i style={{ width: ((r.cum / max) * 100).toFixed(1) + "%" }} />
                <span className={side === "SELL" ? "down" : "up"}>{px.grid(r.l.price)}</span>
                <span>{trim(r.amt, 4)}</span>
                <span className="dim">{trim(r.cum, 3)}</span>
            </button>
        )); // prettier-ignore
        return side === "SELL" ? out.reverse() : out;
    };
    // (the best prices are read from the book held open here: a market's own are live only for the market whose book is open)
    const b = book.find((l) => l.side === "BUY")?.price ?? null, a = book.find((l) => l.side === "SELL")?.price ?? null, sp = a && b ? px.num(a) - px.num(b) : 0; // prettier-ignore
    return (
        <section className="panel" id="book">
            <div className="phead"><h2>Order book</h2></div>
            <div className="cols"><span id="bk-p">Price <Tok t={market.quote} m={market} /></span><span id="bk-a">Amount <Tok t={market.base} m={market} /></span><span>Total</span></div>
            <div id="bookrows">
                <div className="side asks" id="asks" ref={asks}>{rows("SELL")}</div>
                <div id="spread"><b>{px.text(px.last)}</b>{a && b && <small>Spread {px.text(sp)} · {((sp / px.last) * 100).toFixed(2)}%</small>}</div>
                <div className="side bids" id="bids">{rows("BUY")}</div>
            </div>
        </section>
    ); // prettier-ignore
}

// ----------------------------------------------------------------- trades
/**
 * A trade's amount in the list: four places. A REAL AMOUNT IS NEVER WRITTEN AS 0: one too small for four places (the
 * little an entry to the pool converted is a trade, and is on the tape) is written with the places it needs.
 */
const traded = (atoms: Quantity, places: number) => {
    const size = units(atoms, places), four = trim(size, 4); // prettier-ignore
    return atoms > 0n && Number(four) === 0 ? about(size, places) : four;
};
/**
 * THE PAST TRADES, as the plugin's tape says them, newest first: every row it says, in its order (a row's number is
 * its key and nothing else: the numbers have gaps). A FORCED COVER's row is marked in History's words; its colour is
 * its side's, as the plugin says it (a sale where the quote token was owed, a purchase where the base was); its
 * price is its own average. NOTHING ELSE ON THE PAGE IS WORKED OUT OF THESE ROWS: the last price, the day's figures
 * and the candles are the plugin's own answers, which a cover is in none of.
 */
export function Trades({ market }: { market: Market }) {
    const { hooks } = usePage(), px = prices(market); // prettier-ignore
    const trades = useLive(`trades:${market.id}`, () => hooks.trades(market.id, 40, null)) ?? [];
    return (
        <section className="panel" id="trades">
            <div className="phead"><h2>Trades</h2></div>
            <div className="cols"><span>Price</span><span>Amount</span><span>Time</span></div>
            <div id="traderows">
                {trades.length ? trades.map((t) => (
                    <div className={t.cover ? "tr cover" : "tr"} key={String(t.seq)} data-seq={String(t.seq)}>
                        <span className={t.side === "SELL" ? "down" : "up"}>{t.side === "SELL" ? "▼" : "▲"} {px.text(px.ratio(t))}</span>
                        <span>{traded(t.base, px.bp)}</span>
                        <span className="dim">{clock(t.time)}</span>
                        {t.cover && <span className="tag" data-cover>{FORCED_COVER}</span>}
                    </div>
                )) : <div className="empty">No trades yet</div>}
            </div>
        </section>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- details
/** The one place where the plumbing is said: ids, the grid's numbers, blocks, what is asked and sent. */
export function Details({ market, book, stamp, margin, orders, extras, unread, failed }: { market: Market; book: Level[]; stamp: Stamp | undefined; margin: LendingMarket | null; orders: Order[]; extras: OrderExtra[]; unread: string | null; failed: string | null }) {
    const page = usePage();
    const b = book.find((l) => l.side === "BUY")?.price ?? null, a = book.find((l) => l.side === "SELL")?.price ?? null, timed = orders.filter((o) => o.expires !== null).length; // prettier-ignore
    const lines = [
        `market ${market.id}   base token ${market.base.id} (precision ${market.base.precision})   quote token ${market.quote.id} (precision ${market.quote.precision})   as of block ${stamp?.block ?? "?"}`,
        `best bid (m, x) = (${b ? b.m : 0}, ${b ? b.x : 0})   best ask (m, x) = (${a ? a.m : 0}, ${a ? a.x : 0})   price = m * 2^x quote units per base unit, 512 <= m <= 1023`,
        `pool reserves ${market.pool.base} base atoms, ${market.pool.quote} quote atoms; fees kept beside them ${market.pool.fee_base}, ${market.pool.fee_quote}; ${market.pool.shares} shares of token ${market.share_token}`,
        `fee ${market.fee_ppm} ppm, set when the market was made, paid on top in the token paid`,
        `a price may be typed freely: an order rests at the grid price back from it (a buy below, a sell above); the smallest order is one grid position, ${fixed(100 / (a?.m ?? 1023), 4)}% of one ${tokenLabel(market.base, page.markets, market)} at the best ask`,
        `a market order fills what fits inside its worst price and one order's reach, and the rest is returned; ticked "All or nothing" it is refused unless it fills whole`,
        `an order with a time is cancelled by this app at that time, while this app is open on one of your devices; the exchange itself keeps an order until it is cancelled${timed ? ` (${timed} of your orders have a time)` : ""}`,
        `this page reads the client plugin: markets, book, trades, candles, pool_history, orders, stops, balances, history, quote, pool_entry, parse_price`,
        `every figure is kept current by the exchange's events (poolChanged, levelChanged, traded, orderChanged) and, for your balances, by the wallet's own live rows of what the exchange holds for you; nothing is asked for on a timer${stamp && !stamp.live ? "; this view is NOT live: it is read again when you act, change market or press Refresh" : ""}`,
        `change, high, low and volume are since 00:00 UTC`,
        `and sends: place_limit · take · cancel · cancel_all · claim · set_expiry · deposit · withdraw · enter_pool · exit_pool · create_market`,
        `your trades and payouts are the exchange's own lines of you; deposits and withdrawals are kept on this device once final, and only newer ones are asked for`,
        // (The words of whoever failed the read, as they came. Nothing reads them.)
        ...(unread !== null ? [`history could not be read: ${unread || "no reason was given"}`] : []),
        ...(page.unread.balances !== null ? [`balances could not be read: ${page.unread.balances || "no reason was given"}`] : []),
        ...(page.unread.positions !== null ? [`margin accounts could not be read: ${page.unread.positions || "no reason was given"}`] : []),
        // (What the last press that did not do its work was answered with, as it came. Nothing reads it.)
        ...(failed !== null ? [`the last press that failed was answered: ${failed}`] : []),
        ...(margin
            ? [
                  `Margin (stage 2, sample data): margin ${margin.maintenance_margin / 1000}; borrowed ${margin.borrowed.base} base atoms, ${margin.borrowed.quote} quote atoms; the earning threshold is where the lendable depth and the pool's, counted from the price outward, equal it`,
                  `a stop is watched by this app, as an order's time is: while this app is open on one of your devices${extras.length ? "" : ""}`,
              ]
            : []),
    ];
    return (
        <details className="panel" id="details">
            <summary>Details</summary>
            <pre id="detailtext">{lines.join("\n")}</pre>
        </details>
    );
}

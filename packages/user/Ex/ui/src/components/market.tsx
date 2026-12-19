// THE MARKET'S OWN PANELS: the strip with the market picker, the chart
// panel, the order book, the trades, and Details (the one place where the
// plumbing is said).
import { useMemo, useState } from "react";

import type { Level, Market, MarketMargin, Mode, Order, Stamp } from "../hooks";
import { about, clock, fixed, pct, shortStamp, trim, units } from "../lib/num";
import { levelBase } from "../lib/pool";
import { useLive, useNarrow } from "../lib/use";
import { pairName, prices, tokenLabel, usePage } from "../view";
import { DepthChart, PoolChart, PriceChart, RateChart, SPANS } from "./charts";

export const INTERVALS: [number, string][] = [[60, "1m"], [300, "5m"], [900, "15m"], [3600, "1h"], [14400, "4h"], [86400, "1d"]]; // prettier-ignore
export type ChartMode = "price" | "depth" | "rate" | "pool";

// ------------------------------------------------------------------ strip
/** `marketMargin`, `mode`: where borrowing is open and Margin is chosen the strip says the margin for new borrowing and what borrowing costs. */
export function Strip({ market, stamp, punit, marketMargin: mm, mode }: { market: Market; stamp: Stamp | undefined; punit: number; marketMargin: MarketMargin | null; mode: Mode }) {
    const page = usePage(), px = prices(market); // prettier-ignore
    const [picking, setPicking] = useState(false);
    // since the service's day began (00:00 UTC, said in the device's time): the last price against the last one before it, and the day's candle
    const day = market.day, was = market.prev_close ? px.ratio(market.prev_close) : 0, clockNow = page.hooks.now(); // prettier-ignore
    const since = day?.start ?? clockNow - (clockNow % 86400);
    const change = market.last && was ? Math.round((px.last / was - 1) * 1e6) : 0, up = change >= 0; // prettier-ignore
    const high = day ? px.ratio(day.high) : null, low = day ? px.ratio(day.low) : null, volume = day ? units(day.base, px.bp) : 0; // prettier-ignore
    const base = tokenLabel(market.base, page.markets), quote = tokenLabel(market.quote, page.markets); // prettier-ignore
    const size = 2 * (punit ? units(market.pool.base, px.bp) : units(market.pool.quote, px.qp));
    return (
        <section className="panel" id="strip">
            <button id="pick" aria-haspopup="listbox" aria-expanded={picking} onClick={() => setPicking(!picking)}>
                <span id="pair">{pairName(market, page.markets)}</span>
                <span className="car" />
            </button>
            <div id="last" className={up ? "up" : "down"}>{px.text(px.last)}</div>
            <div className="stat" id="today" title={"Since " + shortStamp(since)}><small>Today</small><b id="chg" className={up ? "up" : "down"}>{(up ? "▲ +" : "▼ ") + (change / 1e4).toFixed(2) + "%"}</b></div>
            <div className="stat wideonly"><small>High</small><b id="hi">{high === null ? "—" : px.text(high)}</b></div>
            <div className="stat wideonly"><small>Low</small><b id="lo">{low === null ? "—" : px.text(low)}</b></div>
            <div className="stat wideonly"><small>Volume</small><b id="vol">{about(volume, px.bp, 2)} {base}</b></div>
            <div className="stat wideonly"><small>Pool</small><b id="poolstat">{about(size, punit ? px.bp : px.qp, punit ? 2 : 0)} {punit ? base : quote}</b></div>
            <div className="stat"><small>Fee</small><b id="feestat">{pct(market.fee_ppm)}</b></div>
            {mm?.open.borrow && mode === "MARGIN" && (
                <>
                    <div className="stat wideonly" id="marginbox"><small>Margin</small><b id="marginstat">{(mm.params.creation_margin_ppm / 1e6).toFixed(2)}</b></div>
                    <div className="stat" id="ratebox"><small>Borrow rate</small><b id="ratestat">{pct(mm.debt[1].rate_ppm)} {quote} · {pct(mm.debt[0].rate_ppm)} {base}</b></div>
                </>
            )}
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
                    {page.markets.map((m) => {
                        const p = prices(m), of = m.side_pool_of !== null ? page.markets.find((x) => x.id === m.side_pool_of) : undefined; // prettier-ignore
                        return (
                            <button key={m.id} className="row" role="option" aria-selected={m.id === market.id} aria-current={m.id === market.id} data-mk={m.id} onClick={() => { setPicking(false); page.go(m.id); }}>
                                <b>{pairName(m, page.markets)}{of && <span className="sidetag">Side pool of {pairName(of, page.markets)}</span>}</b>
                                <span>{p.text(p.last)}</span>
                                <span className="dim">{pct(m.fee_ppm)}</span>
                            </button>
                        ); // prettier-ignore
                    })}
                    <button className="new" id="newmk" onClick={() => { setPicking(false); if (page.user) page.open({ kind: "new" }); else page.hooks.sign_in(); }}>+ New market</button>
                </div>
            )}
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------------ chart
export function ChartPanel(props: {
    market: Market; book: Level[]; mode: ChartMode; setMode: (m: ChartMode) => void; interval: number; setInterval: (iv: number) => void;
    punit: number; setPunit: (u: number) => void; zoom: number; setZoom: (z: number) => void;
    marked: { order: Order; lend: boolean } | null;
    /** The market's stage 2 side: the Rate chart is offered where borrowing is open. */
    marketMargin: MarketMargin | null;
    /** STAGE 2, LENDING: the price of a lend order being typed (null: none). */
    lendAt: number | null;
}) {
    const { market, interval, punit, zoom } = props, mm = props.marketMargin, rated = !!mm?.open.borrow; // prettier-ignore
    const mode: ChartMode = props.mode === "rate" && !rated ? "price" : props.mode;
    const [rtok, setRtok] = useState(0);
    const page = usePage(), { hooks } = page; // prettier-ignore
    const [read, setRead] = useState<HTMLElement | null>(null);
    const base = tokenLabel(market.base, page.markets), quote = tokenLabel(market.quote, page.markets); // prettier-ignore
    const candles = useLive(`candles:${market.id}:${interval}`, mode === "price" ? () => hooks.candles(market.id, interval, 300, null) : null);
    const points = useLive(`pool:${market.id}:${interval}`, mode === "pool" ? () => hooks.pool_history(market.id, interval, 300, null) : null);
    const seg = (id: string, items: [string | number, string][], value: string | number, set: (v: never) => void) => (
        <div className="seg" id={id}>
            {items.map(([v, text]) => <button key={v} aria-pressed={v === value} onClick={() => set(v as never)}>{text}</button>)}
        </div>
    ); // prettier-ignore
    const token = rtok ? market.base.id : market.quote.id;
    // STAGE 2, where lending is open: the depth chart is the plugin's picture at one of its four spans, with the earning threshold
    const lent = !!mm?.open.lend, levels = lent ? SPANS.length : 6, z = Math.min(zoom, levels - 1), span = SPANS[Math.min(zoom, SPANS.length - 1)]; // prettier-ignore
    const depth = useLive(`depth:${market.id}:${span}`, mode === "depth" && lent ? () => hooks.depth(market.id, span) : null);
    const rates = useLive(`rate:${market.id}:${token}:${interval}`, mode === "rate" ? () => hooks.rate_history(market.id, token, interval, 300, null) : null);
    const modes: [string, string][] = [["price", "Price"], ["depth", "Depth"], ...(rated ? ([["rate", "Rate"]] as [string, string][]) : []), ["pool", "Pool"]]; // prettier-ignore
    return (
        <section className="panel" id="chart">
            <div className="phead">
                {seg("mode", modes, mode, props.setMode)}
                {mode !== "depth" && seg("ivals", INTERVALS, interval, props.setInterval)}
                {mode === "rate" && seg("rtok", [[0, quote], [1, base]], rtok, setRtok)}
                {mode === "pool" && seg("punit", [[0, quote], [1, base]], punit, props.setPunit)}
                {mode === "depth" && seg("zooms", lent ? [[0, "2%"], [1, "10%"], [2, "50%"], [3, "200%"]] : [[0, "0.5%"], [1, "1%"], [2, "2%"], [3, "5%"], [4, "10%"], [5, "All"]], z, props.setZoom)}
            </div>
            <div id="ohlc" className={mode === "depth" ? "wrap" : ""} ref={setRead} />
            <div id="plot">
                {mode === "price" && candles && <PriceChart market={market} candles={candles} interval={interval} now={hooks.now()} readInto={read} />}
                {mode === "depth" && (!lent || depth) && (
                    <DepthChart market={market} book={props.book} zoom={z} onZoom={(d) => props.setZoom(Math.min(levels - 1, Math.max(0, z + d)))} depth={lent && depth ? { data: depth, span } : null} marked={props.marked} preview={lent ? props.lendAt : null} readInto={read} />
                )}
                {mode === "rate" && mm && rates && <RateChart points={rates} rule={{ floor: mm.params.rate_floor_ppm, ceiling: mm.params.rate_ceiling_ppm }} target={mm.params.util_target_ppm} interval={interval} readInto={read} />}
                {mode === "pool" && points && <PoolChart market={market} points={points} interval={interval} now={hooks.now()} inBase={!!punit} readInto={read} />}
            </div>
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------------- book
export function Book({ market, book, mine, onPick }: { market: Market; book: Level[]; mine: Order[]; onPick: (level: Level) => void }) {
    const page = usePage(), px = prices(market), n = useNarrow() ? 6 : 7; // prettier-ignore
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
            <div className="cols"><span id="bk-p">Price {tokenLabel(market.quote, page.markets)}</span><span id="bk-a">Amount {tokenLabel(market.base, page.markets)}</span><span>Total</span></div>
            <div id="bookrows">
                <div className="side asks" id="asks">{rows("SELL")}</div>
                <div id="spread"><b>{px.text(px.last)}</b>{a && b && <small>Spread {px.text(sp)} · {((sp / px.last) * 100).toFixed(2)}%</small>}</div>
                <div className="side bids" id="bids">{rows("BUY")}</div>
            </div>
        </section>
    ); // prettier-ignore
}

// ----------------------------------------------------------------- trades
export function Trades({ market }: { market: Market }) {
    const { hooks } = usePage(), px = prices(market); // prettier-ignore
    const trades = useLive(`trades:${market.id}`, () => hooks.trades(market.id, 40, null)) ?? [];
    return (
        <section className="panel" id="trades">
            <div className="phead"><h2>Trades</h2></div>
            <div className="cols"><span>Price</span><span>Amount</span><span>Time</span></div>
            <div id="traderows">
                {trades.length ? trades.map((t) => (
                    <div className="tr" key={String(t.seq)}>
                        <span className={t.side === "SELL" ? "down" : "up"}>{t.side === "SELL" ? "▼" : "▲"} {px.text(px.ratio(t))}</span>
                        <span>{trim(units(t.base, px.bp), 4)}</span>
                        <span className="dim">{clock(t.time)}</span>
                    </div>
                )) : <div className="empty">No trades yet</div>}
            </div>
        </section>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- details
/** The one place where the plumbing is said: ids, the grid's numbers, blocks, what is asked and sent. */
export function Details({ market, book, stamp, orders, marketMargin, unread }: { market: Market; book: Level[]; stamp: Stamp | undefined; orders: Order[]; marketMargin: MarketMargin | null; unread: string | null }) {
    const mm = marketMargin, parts = mm ? (Object.keys(mm.open) as (keyof MarketMargin["open"])[]).filter((k) => mm.open[k]) : []; // prettier-ignore
    const b = book.find((l) => l.side === "BUY")?.price ?? null, a = book.find((l) => l.side === "SELL")?.price ?? null, timed = orders.filter((o) => o.expires !== null).length; // prettier-ignore
    const lines = [
        `market ${market.id}   base token ${market.base.id} (precision ${market.base.precision})   quote token ${market.quote.id} (precision ${market.quote.precision})   as of block ${stamp?.block ?? "?"}`,
        `best bid (m, x) = (${b ? b.m : 0}, ${b ? b.x : 0})   best ask (m, x) = (${a ? a.m : 0}, ${a ? a.x : 0})   price = m * 2^x quote units per base unit, 512 <= m <= 1023`,
        `pool reserves ${market.pool.base} base atoms, ${market.pool.quote} quote atoms; fees kept beside them ${market.pool.fee_base}, ${market.pool.fee_quote}; ${market.pool.shares} shares of token ${market.share_token}`,
        `fee ${market.fee_ppm} ppm, set when the market was made, paid on top in the token paid`,
        `a price may be typed freely: an order rests at the grid price back from it (a buy below, a sell above); the smallest order is one grid position, ${fixed(100 / (a?.m ?? 1023), 4)}% of one ${market.base.name ?? "share"} at the best ask`,
        `a market order fills what fits inside its worst price and one order's reach, and the rest is returned; ticked "All or nothing" it is refused unless it fills whole`,
        `an order with a time is cancelled by this app at that time, while this app is open on one of your devices; the exchange itself keeps an order until it is cancelled${timed ? ` (${timed} of your orders have a time)` : ""}`,
        `this page reads the client plugin: markets, book, trades, candles, pool_history, orders, stops, balances, history, quote, pool_entry, parse_price`,
        `every figure is kept current by the exchange's events (poolChanged, levelChanged, traded, orderChanged) and, for your balances, by the wallet's own live rows of what the exchange holds for you; nothing is asked for on a timer${stamp && !stamp.live ? "; this view is NOT live: it is read again when you act, change market or press Refresh" : ""}`,
        `change, high, low and volume are since 00:00 UTC`,
        `and sends: place_limit · take · cancel · cancel_all · claim · set_expiry · deposit · withdraw · enter_pool · exit_pool · create_market`,
        `history rows are kept on this device once final; only newer ones are asked for`,
        // (The words of whoever failed the read, as they came. Nothing reads them.)
        ...(unread !== null ? [`history could not be read: ${unread || "no reason was given"}`] : []),
        // stage 2 (build2/plugin-2.schema): said only where a part of it is open in this market
        ...(mm && parts.length
            ? [
                  `stage 2 parts open in this market: ${parts.join(", ")}; the Margin account is this market's own (one account per market and person)`,
                  `reference price ${mm.clock.reference.quote} / ${mm.clock.reference.base} quote atoms per base atom; the pool does not trade beyond ${mm.params.speed_ppm} ppm either side of it`,
                  `a Margin order does not wait: its limit is the worst price of a take (place_limit with mode MARGIN), and what does not trade is returned`,
                  `stage 2 reads: market_margin, position, margin_quote, move_preview; and sends: transfer (to_margin, to_spot, withdraw_margin), deposit with target MARGIN, refresh_margin (credit)`,
                  ...(mm.open.exit_queue ? [`exit queue: ${mm.leaving} shares wait to leave the pool, ${mm.leaving_per_day} can leave a day, a slice at each clock step, pro rata; reads exit; exit_pool joins it (its "at least" is not read), claim_exit, cancel_exit`] : []),
                  ...(mm.open.lend ? [`lending: the earning threshold of a side is the price at which the lendable part of the orders and what the pool would trade along its curve, counted from the price outward, equal what is borrowed (base: ${mm.debt[0].earning_threshold ? `${mm.debt[0].earning_threshold.quote}/${mm.debt[0].earning_threshold.base}` : "none"}; quote: ${mm.debt[1].earning_threshold ? `${mm.debt[1].earning_threshold.quote}/${mm.debt[1].earning_threshold.base}` : "none"}); a lend order is at least ${mm.debt[0].minimum_lend} or ${mm.debt[1].minimum_lend} atoms; notice ${mm.params.notice_secs} s; reads lending, lend_preview, depth(market, span_ppm); sends place_limit with kind LEND, move_lending_order, give_notice with a plan (kept by the plugin), cancel, claim; at a notice's end a plan to leave sends the cancel, a plan to move asks`] : []),
                  ...(mm.open.borrow ? [`borrowing: ${mm.debt.map((d) => `${d.borrowed} of ${d.pool} atoms of token ${d.token.id} borrowed (${d.utilisation_ppm} ppm, target ${d.target_ppm}, at most ${d.limit}), rate ${d.rate_ppm} ppm a year, next step at ${d.next_step}`).join("; ")}; a position is inside its line while collateral * 1,000,000 >= debt * (maintenance + fee + penalty); reads position, margin_quote, pay_back_quote, rate_history; sends pay_back; cover(market, max) is a keeper's tool and has no button here`] : []),
                  `parameters: creation margin ${mm.params.creation_margin_ppm} ppm, maintenance ${mm.params.maintenance_margin_ppm} ppm, debt limit ${mm.params.debt_limit_ppm} ppm of the pool, notice ${mm.params.notice_secs} s, exit ${mm.params.exit_rate_ppm} ppm of the shares per ${mm.params.exit_day} s; ${mm.params.all}`,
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

// THE MARKETS, AS CARDS AND AS A LIST. A card a market, on the shelf of the asset it trades: the landing page shows
// the top ones (`TopMarkets`), and "All markets" every one (`MarketsHome`: tiles of the movers, the most traded and
// the new; tabs, a search, stars; the cards or one sortable list).
//
// WHERE NOTHING ANSWERS A MARKET'S 24 HOURS OR KEEPS A STAR (lib/markets.ts `has24h`, `home.favourites`: a network
// today; the mock's ?flags=network) a card and a row say the market's DAY, the change and the volume, from the
// source and in the words of the market's strip (view.ts `dayOf`, `DAY`), which the list of markets itself answers.
// Nothing of the 24 hours, of the 7 days, of a count of trades or of a star is drawn there, and nothing in its place.
//
// Every figure is one the exchange has (lib/markets.ts says which, and what "top" is). Up and down are said by an
// arrow and a sign as well as by colour. Nothing here asks again on a clock: the list and its figures are live
// queries, answered again when a trade moves them. A token and a market are named as everywhere on the page
// (components/token.tsx): the coin and the short name, and the handle written whole where two rows read alike.
import { type CSSProperties, type ReactNode, useEffect, useMemo, useRef, useState } from "react";

import type { MarketId, Side, Stamp } from "../hooks";
import { type Favs, type Group, type Row, type SortKey, type Trend, changeText, groups, has24h, home, inTab, matches, oneQuote, quoteTokens, rowsOf, short, sorted, tiles, top, trendOf } from "../lib/markets"; // prettier-ignore
import { pct } from "../lib/num";
import { type HomeView, readHome, writeHome } from "../lib/place";
import { useLive, useSize } from "../lib/use";
import "../markets.css";
import { DAY, type Day, dayChange, daySince, dayVolume, marketsAlike, prices, tokenLabel, usePage } from "../view";
import { Pair, Tok } from "./token";

// ------------------------------------------------------------ small parts
const STAR = "M12 3.4l2.65 5.45 6 .82-4.37 4.2 1.07 5.93L12 16.98 6.65 19.8l1.07-5.93-4.37-4.2 6-.82z";
const Arrow = ({ trend }: { trend: Trend }) => (
    <svg className="arr" viewBox="0 0 10 10" aria-hidden="true">
        {trend === "up" ? <path d="M5 1.2 9.2 8.6H.8z" /> : trend === "down" ? <path d="M5 8.8.8 1.4h8.4z" /> : trend === "flat" ? <rect x="1" y="4" width="8" height="2" rx="1" /> : null}
    </svg>
);
/** A change: an arrow, a sign and a colour. */
export const Chg = ({ value }: { value: number | null }) =>
    value === null ? <span className="chg none">—</span> : <span className={"chg " + trendOf(value)}><Arrow trend={trendOf(value)} />{changeText(value)}</span>; // prettier-ignore

/** 24 hours of a market's price, low in detail, in its trend's colour. The dotted line is the price 24 hours ago. */
export function Spark({ line, trend }: { line: number[]; trend: Trend }) {
    const W = 100, H = 32, PAD = 3; // prettier-ignore
    if (line.length < 2) return <svg className="spark none" viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true"><line className="base" x1="0" x2={W} y1={H / 2} y2={H / 2} /></svg>; // prettier-ignore
    // (a market that hardly moved is drawn flat: the box is never less than 1% of the price high)
    const lo = Math.min(...line), hi = Math.max(...line), mid = (lo + hi) / 2, span = Math.max(hi - lo, mid * 0.01) || 1; // prettier-ignore
    const x = (i: number) => (i / (line.length - 1)) * W, y = (v: number) => PAD + (0.5 - (v - mid) / span) * (H - 2 * PAD); // prettier-ignore
    const d = line.map((v, i) => `${i ? "L" : "M"}${x(i).toFixed(1)} ${y(v).toFixed(1)}`).join("");
    return (
        <svg className={"spark " + trend} viewBox={`0 0 ${W} ${H}`} preserveAspectRatio="none" aria-hidden="true">
            <path className="area" d={`${d}L${W} ${H}L0 ${H}Z`} />
            <line className="base" x1="0" x2={W} y1={y(line[0])} y2={y(line[0])} />
            <path className="ln" d={d} />
        </svg>
    );
}

/**
 * A market's star. One that is a favourite by itself (the person has orders, shares or a position there) keeps it:
 * the reason is beside it. Drawn only where the build keeps favourites (`home.favourites`): a star that could not be
 * kept is not offered.
 */
export function Star({ market, favs }: { market: MarketId; favs: Favs }) {
    const why = favs.auto.get(market), on = !!why || favs.stars.includes(market); // prettier-ignore
    if (!home.favourites) return null;
    return (
        <button className="star" aria-pressed={on} aria-label={on ? "Favourite" : "Add to favourites"} disabled={!!why} title={why} onClick={(e) => { e.stopPropagation(); favs.toggle(market); }}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d={STAR} /></svg>
            {why && <svg className="lock" viewBox="0 0 12 12" aria-hidden="true"><path className="bow" d="M3.9 5.6V4.1a2.1 2.1 0 014.2 0v1.5" /><rect x="2.4" y="5.4" width="7.2" height="5.2" rx="1.3" /></svg>}
        </button>
    ); // prettier-ignore
}

const Icon = ({ d }: { d: ReactNode }) => <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{d}</svg>; // prettier-ignore
const SearchIcon = () => <Icon d={<><circle cx="11" cy="11" r="6.5" /><path d="M16 16l4.5 4.5" /></>} />; // prettier-ignore
const CardsIcon = () => <Icon d={<><rect x="4" y="4" width="7" height="7" rx="1.5" /><rect x="13" y="4" width="7" height="7" rx="1.5" /><rect x="4" y="13" width="7" height="7" rx="1.5" /><rect x="13" y="13" width="7" height="7" rx="1.5" /></>} />; // prettier-ignore
const ListIcon = () => <Icon d={<path d="M4 6.5h16M4 12h16M4 17.5h16" />} />;

export type Go = (market: MarketId, side: Side | null) => void;

// ------------------------------------------------------------------ cards
/** A market's name on a card or a row: its two tokens (their handles whole where another market reads as it does), and why it is a favourite by itself. */
function Name({ row, alike, why }: { row: Row; alike: Set<MarketId>; why?: string }) {
    return <span className="ttl"><b><Pair m={row.market} full={alike.has(row.market.id)} /></b>{why && <small><span className="tag mine">{why}</span></small>}</span>; // prettier-ignore
}
/**
 * The day's change, in the words and the figure of the market's strip (view.ts `dayOf`), in the colour of its way.
 * Where no change is said (the market has no price from before today) its place is kept and holds nothing.
 */
const DayChange = ({ day }: { day: Day }) => <b className={day.way === "up" || day.way === "down" ? day.way : undefined}>{dayChange(day)}</b>;
/**
 * The day's volume, the strip's figure (view.ts `dayOf`) WRITTEN SHORT as a card and a row write an amount (9.63M
 * where the strip has 9,631,388.48): the strip's own writing of it is under the pointer.
 */
function DayVolume({ row, as: As }: { row: Row; as: "b" | "td" }) {
    const { markets } = usePage(), m = row.market, token = tokenLabel(m.base, markets, m); // prettier-ignore
    const said = <>{short(row.day.volume, m.base.precision)} {As === "td" ? <em>{token}</em> : token}</>; // prettier-ignore
    return As === "td" ? <td className="hide-n" data-day="volume" title={`${dayVolume(row.day, m)} ${token}`}>{said}</td> : <b title={`${dayVolume(row.day, m)} ${token}`}>{said}</b>;
}
/**
 * What a card says of a market under its name: the price, the change, the line, what was traded, the pool, the fee.
 * WHERE NOTHING ANSWERS THE 24 HOURS (`has24h`), the change and the volume are the market's day, as its strip says
 * it, and no line is drawn: the card has no place for one.
 */
function Figures({ row }: { row: Row }) {
    const { markets, hooks } = usePage(), m = row.market, unit = tokenLabel(m.quote, markets, m), qp = m.quote.precision, all = has24h(); // prettier-ignore
    return (
        <>
            <span className="px">
                <b>{prices(m).text(row.price)}</b>
                <em>{unit}</em>
                {all ? <span className="day"><Chg value={row.change} /><small>24h</small></span>
                    : row.day.change !== null && <span className="day" title={daySince(row.day, hooks.now())}><DayChange day={row.day} /><small>{DAY.change}</small></span>}
            </span>
            {all && <span className="sparkbox"><Spark line={row.line} trend={row.trend} />{!row.traded && <i>No trades yet</i>}</span>}
            <span className="stats">
                {all ? <span className="stat"><small>Volume 24h</small><b>{row.volume === null || !row.traded ? "—" : `${short(row.volume, qp)} ${unit}`}</b></span>
                    : <span className="stat" data-day="volume"><small>{DAY.volume}</small><DayVolume row={row} as="b" /></span>}
                <span className="stat"><small>Pool</small><b>{short(row.pool, qp)} {unit}</b></span>
                <span className="stat"><small>Fee</small><b>{pct(m.fee_ppm)}</b></span>
            </span>
        </>
    ); // prettier-ignore
}
const Trade = ({ market, trade }: { market: MarketId; trade: Go }) => (
    <div className="acts">
        <button className="buy" data-buy={market} onClick={() => trade(market, "BUY")}>Buy</button>
        <button className="sell" data-sell={market} onClick={() => trade(market, "SELL")}>Sell</button>
    </div>
); // prettier-ignore

/** One market. A press on it opens the market; Buy and Sell open it with the order form on that side. */
function Card({ row, alike, favs, go, trade }: { row: Row; alike: Set<MarketId>; favs: Favs; go: Go; trade: Go }) {
    const m = row.market, why = favs.auto.get(m.id); // prettier-ignore
    return (
        <article className="card" data-mk={m.id}>
            <button className="open" onClick={() => go(m.id, null)}>
                <span className="head"><Name row={row} alike={alike} why={why} /></span>
                <Figures row={row} />
            </button>
            <Star market={m.id} favs={favs} />
            <Trade market={m.id} trade={trade} />
        </article>
    ); // prettier-ignore
}
/** An asset's shelf. It is as wide as its markets are many, as far as the window has columns. The asset is named in full here, once: its coin, its name, its handle. */
function Shelf({ group, cols, alike, favs, go, trade }: { group: Group; cols: number; alike: Set<MarketId>; favs: Favs; go: Go; trade: Go }) {
    const wide = Math.min(group.rows.length, cols);
    return (
        <section className="group" style={{ gridColumn: "span " + wide }} data-asset={group.token.id}>
            <h3><Tok t={group.token} full /><span className="n">{group.rows.length === 1 ? "1 market" : `${group.rows.length} markets`}</span></h3>
            <div className="cards" style={{ gridTemplateColumns: `repeat(${wide}, minmax(0, 1fr))` }}>
                {group.rows.map((r) => <Card key={r.market.id} row={r} alike={alike} favs={favs} go={go} trade={trade} />)}
            </div>
        </section>
    ); // prettier-ignore
}
/** The shelves of some markets, in as many columns as their box has room for (300 px a card, four at the most). */
function Shelves({ rows, byVolume, favs, go, trade }: { rows: Row[]; byVolume: boolean; favs: Favs; go: Go; trade: Go }) {
    const { markets } = usePage(), alike = useMemo(() => marketsAlike(markets), [markets]); // prettier-ignore
    // (Before the box has been measured, the first time it is drawn, its width is taken to be the page's: the shelves
    // are not drawn in one column for a moment and then moved.)
    const box = useRef<HTMLDivElement>(null), { w } = useSize(box), room = w || (typeof innerWidth === "number" ? Math.min(innerWidth, 1600) - 16 : 0); // prettier-ignore
    const cols = Math.max(1, Math.min(4, Math.floor((room + 8) / 300)));
    return (
        <div id="groups" ref={box} style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
            {groups(rows, byVolume).map((g) => <Shelf key={g.token.id} group={g} cols={cols} alike={alike} favs={favs} go={go} trade={trade} />)}
        </div>
    ); // prettier-ignore
}
/**
 * WHERE THE CARDS WILL BE, while what they are drawn of has not come: the outlines of a row of cards, as high as
 * one. It says nothing: "no market" is not what it shows.
 */
export const Coming = () => <div id="groups" aria-busy="true">{[0, 1, 2, 3].map((n) => <i key={n} />)}</div>; // prettier-ignore

/** Buy and Sell open the market with the order form on that side. Nobody signed in: Home is asked to sign somebody in, and the market is the place to come back to. */
function useTrade(go: Go): Go {
    const page = usePage();
    return (market, side) => {
        if (!page.user) page.hooks.sign_in();
        go(market, side);
    };
}

/**
 * THE TOP MARKETS, for the landing page: the `most` most traded (lib/markets.ts, "WHAT TOP IS": across tokens, by the
 * number of trades in 24 hours; where no build counts them, the markets made first), as cards on their assets' shelves.
 */
export function TopMarkets({ favs, go, most = 8 }: { favs: Favs; go: Go; most?: number }) {
    const { markets } = usePage();
    const stats = useLive("stats", home.market_stats ? () => home.market_stats!(100, null) : null);
    const rows = useMemo(() => top(rowsOf(markets, stats), false).slice(0, most), [markets, stats, most]);
    const trade = useTrade(go);
    // (Where the build counts the trades, the cards wait for the count that orders them: they are not drawn in one
    // order and moved to another a moment later.)
    if (home.market_stats && stats === undefined) return <Coming />;
    return <Shelves rows={rows} byVolume={false} favs={favs} go={go} trade={trade} />;
}

// ------------------------------------------------------------------- list
const COLS: [SortKey, string, string][] = [["name", "Market", "nm"], ["price", "Price", "pr"], ["change", "24h", "hide-n"], ["week", "7d", "hide-n"], ["volume", "Volume 24h", "hide-n"], ["trades", "Trades", "hide-n"], ["pool", "Pool", "hide-n"], ["fee", "Fee", "hide-n"]]; // prettier-ignore
/** The columns where nothing answers the 24 hours: the change and the volume are the day's, in the strip's words; none of the 7 days or of the trades. */
const DAY_COLS: [SortKey, string, string][] = COLS.filter(([key]) => key !== "week" && key !== "trades").map(([key, text, cls]) => [key, key === "change" ? DAY.change : key === "volume" ? DAY.volume : text, cls]);
export type Sort = { key: SortKey; down: boolean };
function List({ rows, favs, go, trade, sort, setSort }: { rows: Row[]; favs: Favs; go: Go; trade: Go; sort: Sort; setSort: (s: Sort) => void }) {
    const { markets } = usePage(), alike = useMemo(() => marketsAlike(markets), [markets]), all = has24h(); // prettier-ignore
    const press = (key: SortKey) => setSort(sort.key === key ? { key, down: !sort.down } : { key, down: key !== "name" });
    return (
        <section className="panel" id="mklist">
            <table className="mk">
                <thead>
                    <tr>
                        {home.favourites && <th className="st" />}
                        <th className="rk hide-n" aria-sort={sort.key === "top" ? "descending" : "none"}><button onClick={() => setSort({ key: "top", down: true })} aria-label="Top first">#</button></th>
                        {(all ? COLS : DAY_COLS).map(([key, text, cls]) => (
                            <th key={key} className={cls} aria-sort={sort.key === key ? (sort.down ? "descending" : "ascending") : "none"}>
                                <button data-sort={key} onClick={() => press(key)}>{text}<Arrow trend={sort.key !== key ? "none" : sort.down ? "down" : "up"} /></button>
                            </th>
                        ))}
                        {all && <th className="sp">Last 24h</th>}
                        <th className="hide-n" />
                    </tr>
                </thead>
                <tbody>
                    {rows.map((r, i) => {
                        const m = r.market, unit = tokenLabel(m.quote, markets, m), qp = m.quote.precision, why = favs.auto.get(m.id); // prettier-ignore
                        return (
                            <tr key={m.id} data-mk={m.id} onClick={() => go(m.id, null)}>
                                {home.favourites && <td className="st"><Star market={m.id} favs={favs} /></td>}
                                <td className="rk hide-n">{i + 1}</td>
                                <td className="nm">
                                    <button className="mkname" onClick={(e) => { e.stopPropagation(); go(m.id, null); }}><Name row={r} alike={alike} why={why} /></button>
                                </td>
                                <td className="pr"><span>{prices(m).text(r.price)} <em>{unit}</em></span><span className="show-n">{all ? <Chg value={r.change} /> : <DayChange day={r.day} />}</span></td>
                                {all ? <td className="hide-n"><Chg value={r.change} /></td> : <td className="hide-n" data-day="change"><DayChange day={r.day} /></td>}
                                {all && <td className="hide-n"><Chg value={r.week} /></td>}
                                {all ? <td className="hide-n">{r.volume === null || !r.traded ? "—" : <>{short(r.volume, qp)} <em>{unit}</em></>}</td>
                                    : <DayVolume row={r} as="td" />}
                                {all && <td className="hide-n">{r.trades === null || !r.traded ? "—" : r.trades.toLocaleString("en-US")}</td>}
                                <td className="hide-n">{short(r.pool, qp)} <em>{unit}</em></td>
                                <td className="hide-n">{pct(m.fee_ppm)}</td>
                                {all && <td className="sp"><Spark line={r.line} trend={r.trend} /></td>}
                                <td className="hide-n go"><button className="buy" data-buy={m.id} onClick={(e) => { e.stopPropagation(); trade(m.id, "BUY"); }}>Buy</button></td>
                            </tr>
                        );
                    })}
                </tbody>
            </table>
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------------ tiles
type TileKey = "movers" | "traded" | "fresh";
/**
 * The strip above the list of all markets: the largest moves of the 24 hours, the most trades in them, the markets made
 * last. On a narrow window one of the three at a time. Where nothing answers the 24 hours there are no moves and no
 * count of trades to rank by: the new markets alone, each with its day's change.
 */
function Tiles({ rows, go }: { rows: Row[]; go: Go }) {
    const { markets } = usePage(), alike = useMemo(() => marketsAlike(markets), [markets]), h24 = has24h(); // prettier-ignore
    const t = useMemo(() => tiles(rows), [rows]);
    const all = ([["movers", "Top movers", t.movers], ["traded", "Most traded", t.traded], ["fresh", "New", t.fresh]] as [TileKey, string, Row[]][]).filter(([, , list]) => list.length); // prettier-ignore
    const [picked, setPicked] = useState<TileKey>("movers");
    const shown = all.some(([key]) => key === picked) ? picked : all[0]?.[0];
    if (!all.length) return null;
    return (
        <section id="tiles" style={{ "--tiles": all.length } as CSSProperties}>
            {all.length > 1 && (
                <div className="seg" id="tilepick">
                    {all.map(([key, text]) => <button key={key} aria-pressed={key === shown} onClick={() => setPicked(key)}>{text}</button>)}
                </div>
            )}
            {all.map(([key, text, list]) => (
                <div className="panel tile" key={key} data-tile={key} data-shown={key === shown}>
                    <div className="phead"><h2>{text}</h2>{key !== "fresh" && <small>24h</small>}</div>
                    {list.map((r) => (
                        <button className="trow" key={r.market.id} data-mk={r.market.id} onClick={() => go(r.market.id, null)}>
                            <Name row={r} alike={alike} />
                            <span className="val">{!r.traded && h24 ? <em>No trades yet</em> : key === "traded" ? `${(r.trades ?? 0).toLocaleString("en-US")} trades` : <>{prices(r.market).text(r.price)} <em>{tokenLabel(r.market.quote, markets, r.market)}</em></>}</span>
                            {h24 ? <Chg value={r.traded ? r.change : null} /> : <DayChange day={r.day} />}
                        </button>
                    ))}
                </div>
            ))}
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------ all markets
export function MarketsHome({ favs, stamp, go }: { favs: Favs; stamp: Stamp | undefined; go: Go }) {
    const page = usePage(), { markets } = page; // prettier-ignore
    const stats = useLive("stats", home.market_stats ? () => home.market_stats!(100, null) : null);
    const [view, setView] = useState<HomeView>(readHome);
    const [typed, setTyped] = useState("");
    const [sort, setSort] = useState<Sort>({ key: "top", down: true });
    const show = (next: HomeView) => { setView(next); writeHome(next); }; // prettier-ignore
    // (Back to the list from a market, or forward to it: the address says how it was shown.)
    useEffect(() => {
        const read = () => setView(readHome());
        addEventListener("popstate", read);
        return () => removeEventListener("popstate", read);
    }, []);

    const rows = useMemo(() => rowsOf(markets, stats), [markets, stats]);
    const quotes = useMemo(() => quoteTokens(markets), [markets]);
    const tabs: [string, ReactNode][] = [
        ...(home.favourites ? ([["fav", <><svg className="s" viewBox="0 0 24 24" aria-hidden="true"><path d={STAR} /></svg>Favourites</>]] as [string, ReactNode][]) : []),
        ["all", "All"],
        ...quotes.map((t): [string, ReactNode] => [String(t.id), tokenLabel(t, markets)]),
        ...(markets.some((m) => m.side_pool_of !== null) ? ([["pools", "Pool shares"]] as [string, ReactNode][]) : []),
    ]; // prettier-ignore
    const tab = tabs.some(([key]) => key === view.tab) ? view.tab : "all", byVolume = oneQuote(tab); // prettier-ignore
    const inThis = rows.filter((r) => inTab(r, tab, favs)), found = typed.trim() ? inThis.filter((r) => matches(r, typed, markets)) : inThis; // prettier-ignore
    const trade = useTrade(go);
    return (
        <div id="allmarkets" className="mkts">
            <header className="panel" id="hometop">
                <h1>Markets</h1>
                <span className="count">{markets.length}</span>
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
                <button className="ghost" id="newmk" onClick={() => (page.user ? page.open({ kind: "new" }) : page.hooks.sign_in())}>+ New market</button>
            </header>
            <Tiles rows={rows} go={go} />
            <section className="panel" id="hometools">
                <div className="pills" id="hometabs">
                    {tabs.map(([key, text]) => <button key={key} data-tab={key} aria-pressed={key === tab} onClick={() => show({ ...view, tab: key })}>{text}</button>)}
                </div>
                <label className="search">
                    <SearchIcon />
                    <input id="mksearch" type="search" placeholder="Search" aria-label="Search markets" autoComplete="off" spellCheck={false} value={typed} onChange={(e) => setTyped(e.target.value)} />
                </label>
                <div className="seg" id="homeview">
                    <button aria-pressed={!view.list} data-view="cards" onClick={() => show({ ...view, list: false })}><CardsIcon />Cards</button>
                    <button aria-pressed={view.list} data-view="list" onClick={() => show({ ...view, list: true })}><ListIcon />List</button>
                </div>
            </section>
            <div id="homebody">
                {!found.length ? (
                    <section className="panel">
                        <div className="empty">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round"><path d={STAR} /></svg>
                            {typed.trim() ? "No markets found" : tab === "fav" ? "No favourites yet" : "No markets"}
                            {typed.trim() ? (
                                <button className="ghost" id="clearsearch" onClick={() => setTyped("")}>Clear search</button>
                            ) : tab === "fav" && !page.user ? (
                                <button className="first" id="favsignin" onClick={() => page.hooks.sign_in()}>Sign in</button>
                            ) : (
                                tab !== "all" && <button className="ghost" id="showall" onClick={() => show({ ...view, tab: "all" })}>All markets</button>
                            )}
                        </div>
                    </section>
                ) : view.list ? (
                    <List rows={sorted(found, sort.key, sort.down, byVolume, !has24h())} favs={favs} go={go} trade={trade} sort={sort} setSort={setSort} />
                ) : (
                    <Shelves rows={found} byVolume={byVolume} favs={favs} go={go} trade={trade} />
                )}
            </div>
        </div>
    ); // prettier-ignore
}

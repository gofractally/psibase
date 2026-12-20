// THE MARKETS HOME: what the exchange opens at. The markets as cards under the asset each trades, or as one list;
// a strip of tiles above them (the movers, the most traded, the new); tabs, a search, stars. And the market menu of
// a market's own page, which lists the person's favourites.
//
// Every figure is one the exchange has (lib/markets.ts says which, and what "top" is). Up and down are said by an
// arrow and a sign as well as by colour. Nothing here asks again on a clock: the list and its figures are live
// queries, answered again when a trade moves them.
//
// TWO LAYOUTS of the cards, for the owner to choose between (`?home=a`, the default, and `?home=b`):
//   a  a shelf an asset, and on it ONE CARD A MARKET (BTC priced in USD, in EUR, ...).
//   b  ONE CARD AN ASSET; the tokens it is priced in are switches inside the card.
import { type CSSProperties, type ReactNode, useEffect, useMemo, useRef, useState } from "react";

import type { Market, MarketId, Side, Stamp, TokenInfo } from "../hooks";
import {
    type Favs, type Group, type Row, type SortKey, type Trend, changeText, groups, home, inTab, matches, menuOf, named, oneQuote, poolOf, quoteTokens, rowsOf, short, sorted,
    tiles, trendOf, unitOf,
} from "../lib/markets"; // prettier-ignore
import { pct } from "../lib/num";
import { type HomeView, readHome, writeHome } from "../lib/place";
import { useLive, useSize } from "../lib/use";
import "../markets.css";
import { prices, usePage } from "../view";

const asked = new URLSearchParams(typeof location === "undefined" ? "" : location.search);

// ------------------------------------------------------------ small parts
const HUES = ["#2f5fd0", "#7a4fd0", "#b8459a", "#c2562b", "#9a7400", "#3a8f3a", "#0f8a7a", "#2b83b8", "#5a6478", "#a8493f"];
/** A token's picture: its issuer's; none: a disc with its letter. A pool's shares: the discs of its two tokens. */
export function Disc({ token, size = 28 }: { token: TokenInfo; size?: number }) {
    const { markets } = usePage();
    const pool = token.name ? null : poolOf(token, markets), d = { "--d": size + "px" } as CSSProperties; // prettier-ignore
    if (pool) return <span className="disc pool" style={d}><Disc token={pool.base} size={Math.round(size * 0.64)} /><Disc token={pool.quote} size={Math.round(size * 0.64)} /></span>; // prettier-ignore
    if (token.icon) return <img className="disc" style={d} src={token.icon} alt="" />;
    return <span className="disc" style={{ ...d, background: HUES[token.id % HUES.length] }} aria-hidden="true">{named(token, markets).name.charAt(0).toUpperCase()}</span>; // prettier-ignore
}
const Discs = ({ market, size = 28 }: { market: Market; size?: number }) => (
    <span className="discs"><Disc token={market.base} size={size} /><Disc token={market.quote} size={size} /></span>
); // prettier-ignore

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

/** A market's star. One that is a favourite by itself (the person has orders, shares or a position there) keeps it: the reason is beside it. */
export function Star({ market, favs }: { market: MarketId; favs: Favs }) {
    const why = favs.auto.get(market), on = !!why || favs.stars.includes(market); // prettier-ignore
    return (
        <button className="star" aria-pressed={on} aria-label={on ? "Favourite" : "Add to favourites"} disabled={!!why} title={why} onClick={(e) => { e.stopPropagation(); favs.toggle(market); }}>
            <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3.4l2.65 5.45 6 .82-4.37 4.2 1.07 5.93L12 16.98 6.65 19.8l1.07-5.93-4.37-4.2 6-.82z" /></svg>
            {why && <svg className="lock" viewBox="0 0 12 12" aria-hidden="true"><path className="bow" d="M3.9 5.6V4.1a2.1 2.1 0 014.2 0v1.5" /><rect x="2.4" y="5.4" width="7.2" height="5.2" rx="1.3" /></svg>}
        </button>
    ); // prettier-ignore
}
/** Under a market's name: its handles where a name is not one, its fee where another market trades the same two tokens, and why it is a favourite by itself. */
function Sub({ row, why }: { row: Row; why?: string }) {
    if (!row.handles && !row.twin && !why) return null;
    return <small>{row.handles && <span>{row.handles}</span>}{row.twin && <span className="tag mine">{pct(row.market.fee_ppm)}</span>}{why && <span className="tag mine">{why}</span>}</small>; // prettier-ignore
}

const Icon = ({ d }: { d: ReactNode }) => <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{d}</svg>; // prettier-ignore
const SearchIcon = () => <Icon d={<><circle cx="11" cy="11" r="6.5" /><path d="M16 16l4.5 4.5" /></>} />; // prettier-ignore
const CardsIcon = () => <Icon d={<><rect x="4" y="4" width="7" height="7" rx="1.5" /><rect x="13" y="4" width="7" height="7" rx="1.5" /><rect x="4" y="13" width="7" height="7" rx="1.5" /><rect x="13" y="13" width="7" height="7" rx="1.5" /></>} />; // prettier-ignore
const ListIcon = () => <Icon d={<path d="M4 6.5h16M4 12h16M4 17.5h16" />} />;

type Go = (market: MarketId, side: Side | null) => void;

// ------------------------------------------------------------------ cards
/** What a card says of a market under its name: the price, the change, the line, what was traded, the pool, the fee. */
function Figures({ row }: { row: Row }) {
    const { markets } = usePage(), m = row.market, unit = unitOf(m.quote, markets), qp = m.quote.precision; // prettier-ignore
    return (
        <>
            <span className="px">
                <b>{prices(m).text(row.price)}</b>
                <em>{unit}</em>
                <span className="day"><Chg value={row.change} /><small>24h</small></span>
            </span>
            <span className="sparkbox"><Spark line={row.line} trend={row.trend} />{!row.traded && <i>No trades yet</i>}</span>
            <span className="stats">
                <span className="stat"><small>Volume 24h</small><b>{row.volume === null || !row.traded ? "—" : `${short(row.volume, qp)} ${unit}`}</b></span>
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

/** Layout a: one market. */
function Card({ row, favs, go, trade }: { row: Row; favs: Favs; go: Go; trade: Go }) {
    const m = row.market, why = favs.auto.get(m.id); // prettier-ignore
    return (
        <article className="card" data-mk={m.id}>
            <button className="open" onClick={() => go(m.id, null)}>
                <span className="head">
                    <Discs market={m} />
                    <span className="ttl"><b>{row.title}</b><Sub row={row} why={why} /></span>
                </span>
                <Figures row={row} />
            </button>
            <Star market={m.id} favs={favs} />
            <Trade market={m.id} trade={trade} />
        </article>
    ); // prettier-ignore
}
/** Layout a: an asset's shelf. It is as wide as its markets are many, as far as the window has columns. */
function Shelf({ group, cols, favs, go, trade }: { group: Group; cols: number; favs: Favs; go: Go; trade: Go }) {
    const { markets } = usePage(), n = named(group.token, markets), wide = Math.min(group.rows.length, cols); // prettier-ignore
    return (
        <section className="group" style={{ gridColumn: "span " + wide }} data-asset={group.token.id}>
            <h3><Disc token={group.token} size={24} /><b>{n.name}</b>{n.handle && <small>{n.handle}</small>}<span className="n">{group.rows.length === 1 ? "1 market" : `${group.rows.length} markets`}</span></h3>
            <div className="cards" style={{ gridTemplateColumns: `repeat(${wide}, minmax(0, 1fr))` }}>
                {group.rows.map((r) => <Card key={r.market.id} row={r} favs={favs} go={go} trade={trade} />)}
            </div>
        </section>
    ); // prettier-ignore
}
/** Layout b: one asset, and inside it the tokens it is priced in. */
function AssetCard({ group, favs, go, trade }: { group: Group; favs: Favs; go: Go; trade: Go }) {
    const { markets } = usePage(), n = named(group.token, markets); // prettier-ignore
    const [picked, setPicked] = useState<MarketId | null>(null);
    const row = group.rows.find((r) => r.market.id === picked) ?? group.rows[0], m = row.market, why = favs.auto.get(m.id); // prettier-ignore
    // (two of its markets priced in one token differ by their fee: the switch says it)
    const twice = (r: Row) => group.rows.some((o) => o !== r && o.market.quote.id === r.market.quote.id);
    return (
        <article className="card asset" data-mk={m.id} data-asset={group.token.id}>
            <button className="open top" onClick={() => go(m.id, null)}>
                <span className="head">
                    <Disc token={group.token} size={32} />
                    <span className="ttl"><b>{n.name}</b>{(n.handle || why) && <small>{n.handle && <span>{n.handle}</span>}{why && <span className="tag mine">{why}</span>}</small>}</span>
                </span>
            </button>
            <Star market={m.id} favs={favs} />
            <div className="quotes">
                {group.rows.map((r) => (
                    <button key={r.market.id} className={r.trend} aria-pressed={r === row} data-quote={r.market.id} onClick={() => setPicked(r.market.id)}>
                        {unitOf(r.market.quote, markets)}{twice(r) && <small>{pct(r.market.fee_ppm)}</small>}<Arrow trend={r.trend === "none" ? "flat" : r.trend} />
                    </button>
                ))}
            </div>
            <button className="open" onClick={() => go(m.id, null)}><Figures row={row} /></button>
            <Trade market={m.id} trade={trade} />
        </article>
    ); // prettier-ignore
}

// ------------------------------------------------------------------- list
const COLS: [SortKey, string, string][] = [["name", "Market", "nm"], ["price", "Price", ""], ["change", "24h", "hide-n"], ["week", "7d", "hide-n"], ["volume", "Volume 24h", "hide-n"], ["trades", "Trades", "hide-n"], ["pool", "Pool", "hide-n"], ["fee", "Fee", "hide-n"]]; // prettier-ignore
export type Sort = { key: SortKey; down: boolean };
function List({ rows, favs, go, trade, sort, setSort }: { rows: Row[]; favs: Favs; go: Go; trade: Go; sort: Sort; setSort: (s: Sort) => void }) {
    const { markets } = usePage();
    const press = (key: SortKey) => setSort(sort.key === key ? { key, down: !sort.down } : { key, down: key !== "name" });
    return (
        <section className="panel" id="mklist">
            <table className="mk">
                <thead>
                    <tr>
                        <th className="st" />
                        <th className="rk hide-n" aria-sort={sort.key === "top" ? "descending" : "none"}><button onClick={() => setSort({ key: "top", down: true })} aria-label="Top first">#</button></th>
                        {COLS.map(([key, text, cls]) => (
                            <th key={key} className={cls} aria-sort={sort.key === key ? (sort.down ? "descending" : "ascending") : "none"}>
                                <button data-sort={key} onClick={() => press(key)}>{text}<Arrow trend={sort.key !== key ? "none" : sort.down ? "down" : "up"} /></button>
                            </th>
                        ))}
                        <th className="sp">Last 24h</th>
                        <th className="hide-n" />
                    </tr>
                </thead>
                <tbody>
                    {rows.map((r, i) => {
                        const m = r.market, unit = unitOf(m.quote, markets), qp = m.quote.precision, why = favs.auto.get(m.id); // prettier-ignore
                        return (
                            <tr key={m.id} data-mk={m.id} onClick={() => go(m.id, null)}>
                                <td className="st"><Star market={m.id} favs={favs} /></td>
                                <td className="rk hide-n">{i + 1}</td>
                                <td className="nm">
                                    <button className="mkname" onClick={(e) => { e.stopPropagation(); go(m.id, null); }}>
                                        <Discs market={m} size={24} />
                                        <span className="ttl"><b>{r.title}</b><Sub row={r} why={why} /></span>
                                    </button>
                                </td>
                                <td className="pr"><span>{prices(m).text(r.price)} <em>{unit}</em></span><span className="show-n"><Chg value={r.change} /></span></td>
                                <td className="hide-n"><Chg value={r.change} /></td>
                                <td className="hide-n"><Chg value={r.week} /></td>
                                <td className="hide-n">{r.volume === null || !r.traded ? "—" : <>{short(r.volume, qp)} <em>{unit}</em></>}</td>
                                <td className="hide-n">{r.trades === null || !r.traded ? "—" : r.trades.toLocaleString("en-US")}</td>
                                <td className="hide-n">{short(r.pool, qp)} <em>{unit}</em></td>
                                <td className="hide-n">{pct(m.fee_ppm)}</td>
                                <td className="sp"><Spark line={r.line} trend={r.trend} /></td>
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
/** The strip above the home: the largest moves of the 24 hours, the most trades in them, the markets made last. On a narrow window one of the three at a time. */
function Tiles({ rows, go }: { rows: Row[]; go: Go }) {
    const { markets } = usePage();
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
                            <Discs market={r.market} size={24} />
                            <span className="ttl"><b>{r.title}</b><Sub row={r} /></span>
                            <span className="val">{!r.traded ? <em>No trades yet</em> : key === "traded" ? `${(r.trades ?? 0).toLocaleString("en-US")} trades` : <>{prices(r.market).text(r.price)} <em>{unitOf(r.market.quote, markets)}</em></>}</span>
                            <Chg value={r.traded ? r.change : null} />
                        </button>
                    ))}
                </div>
            ))}
        </section>
    ); // prettier-ignore
}

// --------------------------------------------------------------- the home
export function MarketsHome({ favs, stamp, go }: { favs: Favs; stamp: Stamp | undefined; go: Go }) {
    const page = usePage(), { markets } = page; // prettier-ignore
    const stats = useLive("stats", home.market_stats ? () => home.market_stats!(100, null) : null);
    const layout = asked.get("home") === "b" ? "b" : "a";
    const [view, setView] = useState<HomeView>(readHome);
    const [typed, setTyped] = useState("");
    const [sort, setSort] = useState<Sort>({ key: "top", down: true });
    const show = (next: HomeView) => { setView(next); writeHome(next); }; // prettier-ignore
    // (Back to the home from a market, or forward to it: the address says how it was shown.)
    useEffect(() => {
        const read = () => setView(readHome());
        addEventListener("popstate", read);
        return () => removeEventListener("popstate", read);
    }, []);

    const rows = useMemo(() => rowsOf(markets, stats), [markets, stats]);
    const quotes = useMemo(() => quoteTokens(markets), [markets]);
    const tabs: [string, string][] = [["fav", "Favourites"], ["all", "All"], ...quotes.map((t): [string, string] => [String(t.id), unitOf(t, markets)]), ...(markets.some((m) => m.side_pool_of !== null) ? ([["pools", "Pool shares"]] as [string, string][]) : [])]; // prettier-ignore
    const tab = tabs.some(([key]) => key === view.tab) ? view.tab : "all", byVolume = oneQuote(tab); // prettier-ignore
    const inThis = rows.filter((r) => inTab(r, tab, favs)), found = typed.trim() ? inThis.filter((r) => matches(r, typed)) : inThis; // prettier-ignore
    const body = useRef<HTMLDivElement>(null), { w } = useSize(body), cols = Math.max(1, Math.min(4, Math.floor((w + 8) / 300))); // prettier-ignore

    // Buy and Sell open the market with the order form on that side. Nobody signed in: Home is asked to sign somebody in, and the place is the one to come back to.
    const trade: Go = (market, side) => {
        if (!page.user) page.hooks.sign_in();
        go(market, side);
    };
    const shelves = groups(found, byVolume);
    return (
        <main id="app" data-at="home" data-home={layout}>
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
                    {tabs.map(([key, text]) => (
                        <button key={key} data-tab={key} aria-pressed={key === tab} onClick={() => show({ ...view, tab: key })}>
                            {key === "fav" && <svg className="s" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3.4l2.65 5.45 6 .82-4.37 4.2 1.07 5.93L12 16.98 6.65 19.8l1.07-5.93-4.37-4.2 6-.82z" /></svg>}
                            {text}
                        </button>
                    ))}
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
            <div id="homebody" ref={body}>
                {!found.length ? (
                    <section className="panel">
                        <div className="empty">
                            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round"><path d="M12 3.4l2.65 5.45 6 .82-4.37 4.2 1.07 5.93L12 16.98 6.65 19.8l1.07-5.93-4.37-4.2 6-.82z" /></svg>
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
                    <List rows={sorted(found, sort.key, sort.down, byVolume)} favs={favs} go={go} trade={trade} sort={sort} setSort={setSort} />
                ) : layout === "a" ? (
                    <div id="groups" style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
                        {shelves.map((g) => <Shelf key={g.token.id} group={g} cols={cols} favs={favs} go={go} trade={trade} />)}
                    </div>
                ) : (
                    <div id="assets">
                        {shelves.map((g) => <AssetCard key={g.token.id} group={g} favs={favs} go={go} trade={trade} />)}
                    </div>
                )}
            </div>
        </main>
    ); // prettier-ignore
}

// --------------------------------------------------------- the market menu
/**
 * What the menu at the top left of a market lists: the person's favourites (the markets they starred, and by
 * themselves those in which they have orders, shares or a position), the way to the home, and a new market. Nobody
 * signed in, or no favourite yet: the few most traded markets, under their own heading.
 */
export function MarketMenu({ current, favs, pick, toHome, newMarket }: { current: MarketId; favs: Favs; pick: (market: MarketId) => void; toHome: () => void; newMarket: () => void }) {
    const { markets } = usePage();
    const stats = useLive("stats", home.market_stats ? () => home.market_stats!(100, null) : null);
    const menu = useMemo(() => menuOf(rowsOf(markets, stats), favs), [markets, stats, favs]);
    return (
        <>
            <button className="all" id="allmk" onClick={toHome}><CardsIcon />All markets<span className="chev" /></button>
            <h4 id="menuhead">{menu.heading}</h4>
            {menu.rows.map((r) => {
                const m = r.market, why = favs.auto.get(m.id); // prettier-ignore
                return (
                    <div className="frow" key={m.id}>
                        <Star market={m.id} favs={favs} />
                        <button className="row" role="option" aria-selected={m.id === current} aria-current={m.id === current} data-mk={m.id} onClick={() => pick(m.id)}>
                            <Discs market={m} size={24} />
                            <span className="ttl"><b>{r.title}</b><Sub row={r} why={why} /></span>
                            <span className="num"><span>{prices(m).text(r.price)}</span>{r.traded ? <Chg value={r.change} /> : <span className="chg none">No trades yet</span>}</span>
                        </button>
                    </div>
                );
            })}
            <button className="new" id="newmk" onClick={newMarket}>+ New market</button>
        </>
    ); // prettier-ignore
}

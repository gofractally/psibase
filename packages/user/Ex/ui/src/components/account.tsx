// THE PERSON'S OWN PANEL: open orders (and stops), positions, balances,
// lending, history, and their part of the pool.
import { type CSSProperties, Fragment, type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import type { Balance, Entry, HistoryState, MarginMarket, Market, Order, OrderExtra, OrderId, Position, Quantity, Seq, Stop, TokenInfo } from "../hooks";
import type { HistoryPage, HistoryPages } from "../lib/history";
import { about, amount, dayText, pct, shortStamp, stamp, timeText, units } from "../lib/num";
import { carried, interestADay, lentOut, lentPart, poolSize, sharesWorth } from "../lib/pool";
import { baseFloor, stopReached } from "../lib/price";
import { useLive, useSize } from "../lib/use";
import { CANCEL_ON_ITS_DEVICE, FORCED_COVER, NOT_AVAILABLE, type Pending, coverCharge, coverSold, expiryWords, loanLines, marginLine, namedIn, prices, repaidAlone, stopReachedWords, stopSentWords, stopStateWord, stopWords, tokensAlike, usePage } from "../view";
import { Allow, Mark } from "./answer";
import { Of, Pair, Tok } from "./token";
import { PoolChart } from "./charts";
import { MarginPositions, type MarginSheet, OrderLoanRow, cancelRepays, marginOf, openPositions } from "./margin";

export type AccountTab = "orders" | "positions" | "balances" | "lending" | "history" | "pool";
const MAX_ORDERS = 256;
/** The rows of one page of the history, and of its live tail. */
export const HISTORY_PAGE = 25;
const PAGE = HISTORY_PAGE;

const Icon = ({ d }: { d: ReactNode }) => (
    <svg viewBox="0 0 48 48" fill="none" stroke="currentColor" strokeWidth="2">{d}</svg>
); // prettier-ignore
const BoxIcon = () => <Icon d={<><rect x="8" y="12" width="32" height="26" rx="3" /><path d="M8 20h32M19 27h10" /></>} />; // prettier-ignore
const UserIcon = () => <Icon d={<><circle cx="24" cy="18" r="8" /><path d="M8 42c2-9 9-13 16-13s14 4 16 13" /></>} />; // prettier-ignore
const CoinIcon = () => <Icon d={<><circle cx="24" cy="24" r="15" /><path d="M24 15v18M19 20h8a3 3 0 010 6h-6a3 3 0 000 6h8" /></>} />; // prettier-ignore
const Empty = ({ icon, children }: { icon: ReactNode; children?: ReactNode }) => <div className="empty">{icon}{children}</div>; // prettier-ignore

export function Account(props: {
    market: Market; orders: Order[]; extras: OrderExtra[]; stops: Stop[]; balances: Balance[]; positions: Position[];
    /** Margin is open in the market shown. */
    marginOpen: boolean;
    /** The market's margin side (the plugin's): what is owed of each token and at what rate, which the Pool tab says to whoever lends. Null: not known, or no margin. */
    rates: MarginMarket | null;
    pending: Pending[]; tab: AccountTab; setTab: (t: AccountTab) => void;
    marked: OrderId | null; setMarked: (id: OrderId | null) => void; punit: number; setPunit: (u: number) => void; pages: HistoryPages;
    /** The history's newest rows as the page holds them open; null: no answer yet, or it could not be read (`unread`). */
    tail: Entry[] | null; unread: boolean; kept: HistoryState;
    /** A sheet of the margin account is opened (components/margin.tsx). */
    openMargin: (sheet: MarginSheet) => void;
}) {
    const page = usePage(), { features } = page; // prettier-ignore
    const n = props.orders.length, cap = n >= MAX_ORDERS - 16; // prettier-ignore
    // (the Positions tab's count is of what its pane lists: components/margin.tsx; a pane that could not be read lists nothing, and has no count)
    const positions = page.unread.positions !== null ? 0 : openPositions(props.positions).length;
    const tabs: [AccountTab, string][] = [
        ["orders", "Open orders"],
        ...(features.margin ? ([["positions", "Positions"]] as [AccountTab, string][]) : []),
        ["balances", "Balances"],
        ...(features.lending ? ([["lending", "Lending"]] as [AccountTab, string][]) : []),
        ["history", "History"],
        ["pool", "Pool"],
    ];
    const tab = tabs.some(([t]) => t === props.tab) ? props.tab : "orders";
    // What the live tail of the history said is kept as it passes (the page holds the tail open, whichever tab shows).
    const { tail } = props;
    const seen = useRef(new Map<Seq, Entry>());
    for (const e of tail ?? []) seen.current.set(e.seq, e);
    // how far back the person has asked to see: so many pages older than `anchor`
    const [back, setBack] = useState<Back>({ depth: 0, anchor: null });
    const pool = !!page.user && tab === "pool";
    // THE SELECTED TAB IS IN VIEW: where the row of tabs is wider than its pane (a narrow screen) the row is moved along
    // itself, and nothing else moves, until the selected tab is whole within it: at a load, at a change of tab, when a
    // count widens a tab before it, when the pane is another width.
    const row = useRef<HTMLDivElement>(null), rowWide = useSize(row).w; // prettier-ignore
    useLayoutEffect(() => {
        const at = row.current, on = at?.querySelector<HTMLElement>('[aria-pressed="true"]'); // prettier-ignore
        if (!at || !on) return;
        const a = at.getBoundingClientRect(), b = on.getBoundingClientRect(); // prettier-ignore
        if (b.left < a.left) at.scrollLeft -= a.left - b.left;
        else if (b.right > a.right) at.scrollLeft += b.right - a.right;
    }, [tab, tabs.length, n, props.positions.length, rowWide]);
    return (
        <section className="panel" id="account">
            <div className="phead" style={{ padding: "0 4px" }}>
                <div className="tabs" id="atabs" ref={row}>
                    {tabs.map(([t, text]) => (
                        <button key={t} data-atab={t} aria-pressed={t === tab} onClick={() => props.setTab(t)}>
                            {text}
                            {t === "orders" && n > 0 && <span className={"n" + (cap ? " cap" : "")} id="n-orders">{cap ? `${n} / ${MAX_ORDERS}` : n}</span>}
                            {t === "positions" && positions > 0 && <span className="n" id="n-pos">{positions}</span>}
                        </button>
                    ))}
                </div>
                {/* (the Pool tab's figures and charts are said in one of the market's two tokens: which, is chosen beside the tabs, as over the chart) */}
                {pool && (
                    <div className="seg" id="aunit">
                        <button aria-pressed={!props.punit} onClick={() => props.setPunit(0)}><Tok t={props.market.quote} m={props.market} /></button>
                        <button aria-pressed={!!props.punit} onClick={() => props.setPunit(1)}><Tok t={props.market.base} m={props.market} /></button>
                    </div>
                )}
            </div>
            {/* (The lists scroll inside this pane. The Pool tab never does: `poolpane`. A TAB OPENS AT ITS TOP, wherever
                the one before it was scrolled to: the pane is each tab's own.) */}
            <div id="acct" key={tab} className={pool ? "poolpane" : undefined}>
                {!page.user ? <Empty icon={<UserIcon />} />
                    : tab === "orders" ? <Orders {...props} />
                    : tab === "positions" ? <MarginPositions positions={props.positions} orders={props.orders} stops={props.stops} open={props.openMargin} />
                    : tab === "balances" ? <Balances {...props} />
                    : tab === "lending" ? <Lending {...props} />
                    : tab === "history" ? <History market={props.market} tail={tail ?? []} known={tail !== null} unread={props.unread} kept={props.kept} orders={props.orders} seen={seen.current} back={back} setBack={setBack} pages={props.pages} />
                    : <PoolTab {...props} />}
            </div>
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------ open orders
function Orders(props: { market: Market; orders: Order[]; stops: Stop[]; positions: Position[]; pending: Pending[]; marked: OrderId | null; setMarked: (id: OrderId | null) => void }) {
    const page = usePage(), { hooks, features } = page; // prettier-ignore
    const [leaving, setLeaving] = useState<Set<OrderId>>(new Set());
    // One "Cancel all" cancels 32 orders at the most. Where its receipt says that more of the person's are still open in
    // that market: the market, and the newest order they had there at the press. The note stands while one of those is open.
    const [more, setMore] = useState<{ market: number; upTo: OrderId } | null>(null);
    const M = (id: number) => page.markets.find((m) => m.id === id);
    // (a stop the person cancelled, and one they put away, are not listed)
    const stops = features.stops ? props.stops.filter((s) => s.state !== "CANCELLED" && s.state !== "DISMISSED") : [];
    const mine = props.orders.filter((o) => o.market === props.market.id), here = mine.length; // prettier-ignore
    const again = more !== null && more.market === props.market.id && mine.some((o) => o.id <= more.upTo);
    // A ROW ASKS BECAUSE THE PERSON'S SWITCH IS OFF (an order with a time; a waiting stop of this device): the one
    // question's button stands over the list, and nowhere here otherwise: with no such row it would do nothing a
    // person can see.
    const asks = page.sends === false && (props.orders.some((o) => o.auto === "ASK" || o.auto === "DUE") || stops.some((s) => s.state === "ASK" && s.here));
    if (!props.orders.length && !stops.length && !props.pending.length) return <Empty icon={<BoxIcon />}>No open orders</Empty>;
    const cancelAll = async () => {
        const market = props.market.id, upTo = mine.reduce((newest, o) => (o.id > newest ? o.id : newest), 0n); // prettier-ignore
        let left = false;
        await page.act(
            hooks.cancel_all(market),
            (applied) => {
                left = applied.more === true;
                return left ? "Orders cancelled, more are still open" : "Orders cancelled";
            },
            undefined,
            "CANCEL",
        );
        setMore(left ? { market, upTo } : null);
    };
    const cancel = async (o: Order, repays: string | null) => {
        setLeaving((s) => new Set(s).add(o.id));
        await page.act(hooks.cancel(o.id), repays ? `Order cancelled: ${repays} repaid` : "Order cancelled", undefined, "CANCEL");
        setLeaving((s) => { const next = new Set(s); next.delete(o.id); return next; }); // prettier-ignore
    };
    const sideTag = (sell: boolean, stop = false, named?: string) => <span className={"tag " + (sell ? "s" : "b")}>{named ?? (stop ? (sell ? "Stop sell" : "Stop buy") : sell ? "Sell" : "Buy")}</span>;
    return (
        <>
            {(here > 1 || again || asks) && (
                <div className="toolbar">
                    {asks && <Allow />}
                    {again && <span className="more" id="cancelmore" role="status">More orders are still open. Press Cancel all again.</span>}
                    {(here > 1 || again) && <button className="mini" id="cancelall" onClick={() => void cancelAll()}>Cancel all <Pair m={props.market} /></button>}
                </div>
            )}
            {/* (`ords`: what gives way to a market's names in these rows, and in which order: ex.css) */}
            <table className="ords">
                <thead>
                    <tr><th>Market</th><th className="hide-n">Side</th><th>Price</th><th>Amount left</th><th className="hide-n">To collect</th><th className="hide-n">Expires</th><th /></tr>
                </thead>
                <tbody>
                    {props.pending.map((p) => {
                        const m = M(p.market);
                        if (!m) return null;
                        const px = prices(m);
                        return (
                            <tr key={"p" + p.key} data-pending>
                                <td className="tk"><Pair m={m} /><span className="show-n l2">{sideTag(p.side === "SELL")}<span className="tag wait">Pending</span></span></td>
                                <td className="hide-n">{sideTag(p.side === "SELL")}</td>
                                <td>{px.grid(p.price)}</td>
                                <td>{px.base(p.base)} <Tok t={m.base} m={m} /></td>
                                <td className="hide-n"><span className="tag wait">Pending</span></td>
                                <td className="dim hide-n">—</td>
                                <td className="act" />
                            </tr>
                        ); // prettier-ignore
                    })}
                    {stops.map((s) => {
                        const m = M(s.market);
                        if (!m) return null;
                        const px = prices(m), sell = s.side === "SELL"; // prettier-ignore
                        const waits = s.state === "ARMED" || s.state === "ASK";
                        // ONLY THE STOP'S OWN DEVICE SENDS ITS ORDER AND SAYS WHAT BECAME OF IT (`Stop.here`): on another device the row has
                        // neither the press that sends it nor the one that puts it away, and a sent one says where it was sent from.
                        const reached = s.state === "ASK" && s.here && stopReached(m.pool, s.side, s.trigger);
                        const state = stopStateWord(s);
                        // THE STATE OF A STOP ON ANOTHER DEVICE IS THREE WORDS, AND GIVES WAY TO THE MARKET'S NAME: where the row is short of
                        // room it is two lines, breaking before its last word and nowhere else ("On another" over "device"; ex.css `.nb`).
                        const last = s.here ? -1 : state.lastIndexOf(" ");
                        // (an order that was sent for it and is not known to be done is said on the row, in a receipt's words)
                        const sent = stopSentWords(s, reached);
                        const does = sent !== null ? { says: sent, whileOpen: null } : stopWords(sell, s.state, s.here, px.text(px.ratio(s.trigger)));
                        // (a stop of the Margin account goes by its familiar name)
                        const named = s.kind === "TAKE_PROFIT" ? "Take profit" : s.mode === "MARGIN" ? "Stop loss" : undefined;
                        // THE PRESS IS ONE INTENT: the plugin sends the stop's order and keeps the stop by what the exchange answered.
                        // The page cancels nothing and keeps no book of it: "applied" alone ends no stop.
                        const fire = () => page.act(hooks.send_stop(s.id), sell ? "Sold" : "Bought", undefined, "ORDER");
                        return (
                            <Fragment key={s.id}>
                            <tr data-stop={s.id}>
                                <td className="tk">
                                    <Pair m={m} />{s.mode === "MARGIN" && <span className="l2"><span className="tag">Margin</span></span>}<span className="show-n l2">{sideTag(sell, true, named)}</span>
                                    {does && <span className="show-n l2 does" data-does-n={s.id}>{does.says}{does.whileOpen && <span className="l2">{does.whileOpen}</span>}</span>}
                                </td>
                                <td className="hide-n">{sideTag(sell, true, named)}</td>
                                <td>{px.text(px.ratio(s.trigger))}</td>
                                <td>{px.base(s.amount)} <Tok t={m.base} m={m} /></td>
                                <td className="hide-n"><span className={"tag" + (waits && !s.watching ? " wait" : "") + (last < 0 ? "" : " long")}>{last < 0 ? state : <><span className="nb">{state.slice(0, last)}</span>{state.slice(last)}</>}</span></td>
                                <td className="hide-n wrap does" data-does={s.id}>{does ? <>{does.says}{does.whileOpen && <span className="l2">{does.whileOpen}</span>}</> : <span className="dim">—</span>}</td>
                                <td className="act">
                                    {reached && <button className="mini" data-fire={s.id} onClick={() => void fire()}>{stopReachedWords(sell)}</button>}
                                    {/* ONE THAT WAITS ON ANOTHER DEVICE IS CANCELLED THERE (`CANCEL_ON_ITS_DEVICE`): the press is drawn off, with where under it (the line under the row). */}
                                    {waits && <button className="mini" data-cstop={s.id} disabled={!s.here} onClick={() => void page.act(hooks.cancel_stop(s.id), "Stop cancelled")}>Cancel</button>}
                                    {/* SENT, and what became of its order is not known (the plugin says so, and never while the order is out): nothing sends it again, and the person puts the row away. */}
                                    {s.unknown && s.here && <button className="mini" data-dstop={s.id} onClick={() => void page.act(hooks.dismiss_stop(s.id), "Dismissed")}>Dismiss</button>}
                                </td>
                            </tr>
                            {/* WHERE IT IS CANCELLED IS A LINE OF ITS OWN UNDER THE ROW, ending where the row's Cancel ends (ex.css `tr.under`): as
                                a sentence in the row's last cell it made that column, and so the list, wider than the pane, or broke at every word. */}
                            {waits && !s.here && <tr className="under"><td colSpan={7}><span data-cstop-where={s.id}>{CANCEL_ON_ITS_DEVICE}</span></td></tr>}
                            </Fragment>
                        ); // prettier-ignore
                    })}
                    {props.orders.slice().reverse().map((o) => {
                        const m = M(o.market);
                        if (!m) return null;
                        const px = prices(m), sell = o.side === "SELL", gone = leaving.has(o.id); // prettier-ignore
                        const left = sell ? o.remaining : baseFloor(o.remaining, o.price);
                        const gets = sell ? m.quote : m.base;
                        const due = o.auto === "DUE";
                        // (the time stays whole on its line: where the row is narrow the line breaks before it, not in it)
                        const ends = expiryWords(o.auto, o.expires === null ? "" : shortStamp(o.expires).replace(/ /g, "\u00a0"));
                        const when = <>{due ? <span className="tag wait">{ends.says}</span> : ends.says}{ends.whileOpen && <span className="l2">{ends.whileOpen}</span>}</>; // prettier-ignore
                        const mark = () => props.setMarked(props.marked === o.id ? null : o.id);
                        // (an order of the Margin account: what its cancel pays back of the loan, said under it)
                        const repays = features.margin ? cancelRepays(o, m, props.positions, page.markets) : null;
                        return (
                            <Fragment key={String(o.id)}>
                            <tr data-mark={String(o.id)} tabIndex={0} aria-pressed={props.marked === o.id} onClick={mark} onKeyDown={(e) => { if (e.key === "Enter" && e.target === e.currentTarget) mark(); }}>
                                <td className="tk">
                                    {/* (the name is never broken; where the row is tight its tag goes under it: ex.css) */}
                                    <span className="pairname"><Pair m={m} /></span>
                                    {o.mode === "MARGIN" ? <> <span className="tag">Margin</span></> : o.kind === "LEND" ? <> <span className="tag">Lend</span></> : o.kind === "POST_ONLY" ? <> <span className="tag">Post only</span></> : null}
                                    <span className="show-n l2">{sideTag(sell)}</span>
                                    {/* narrow: the order's time is under the market's name, and is pressed there to change it */}
                                    <button className={"mini when-n show-n" + (o.expires === null ? " dim" : "")} data-expires-n={String(o.id)} onClick={(e) => { e.stopPropagation(); page.open({ kind: "expiry", order: o.id }); }}>
                                        {when}
                                    </button>
                                </td>
                                <td className="hide-n">{sideTag(sell)}</td>
                                <td>{px.grid(o.price)}</td>
                                <td>{px.base(left)} <Tok t={m.base} m={m} /></td>
                                <td className="hide-n">
                                    {gone ? <span className="tag wait">Cancelling</span>
                                        : o.claimable > 0n ? <button className="mini when" data-collect={String(o.id)} onClick={(e) => { e.stopPropagation(); void page.act(hooks.claim(o.id), "Collected"); }}>Collect <Of>{amount(o.claimable, gets.precision, 6)} <Tok t={gets} m={m} /></Of></button>
                                        : <span className="dim">—</span>}
                                </td>
                                <td className="hide-n">
                                    <button className={"mini when" + (o.expires === null ? " dim" : "")} data-expires={String(o.id)} title={o.expires === null ? undefined : stamp(o.expires)} onClick={(e) => { e.stopPropagation(); page.open({ kind: "expiry", order: o.id }); }}>
                                        {when}
                                    </button>
                                </td>
                                <td className="act">
                                    {o.claimable > 0n && <button className="mini show-n" data-collect-n={String(o.id)} onClick={(e) => { e.stopPropagation(); void page.act(hooks.claim(o.id), "Collected"); }}>Collect</button>}
                                    <button className="mini" data-cancel={String(o.id)} disabled={gone} onClick={(e) => { e.stopPropagation(); void cancel(o, repays?.words ?? null); }}>Cancel</button>
                                </td>
                            </tr>
                            {features.margin && <OrderLoanRow order={o} repays={repays} span={7} />}
                            </Fragment>
                        ); // prettier-ignore
                    })}
                </tbody>
            </table>
        </>
    ); // prettier-ignore
}

// --------------------------------------------------------------- balances
function Balances(props: { market: Market; balances: Balance[]; positions: Position[]; marginOpen: boolean; openMargin: (sheet: MarginSheet) => void }) {
    const page = usePage(), { features } = page; // prettier-ignore
    /**
     * THE MARGIN COLUMN: what the margin account of the market shown holds. It stands only where that market's margin is
     * open, and the first figure is headed by what stands beside it: "Spot" beside a Margin column, "Available" where
     * there is none.
     */
    const column = props.marginOpen;
    const unread = props.balances.some((b) => b.wallet === null);
    // (a row names its token as the page names it: `namedIn`; two tokens of this list that then read alike are each
    // written with its handle: the page's one rule, `tokensAlike`)
    const alike = tokensAlike(props.balances.map((b) => b.token), page.markets, props.market); // prettier-ignore
    // (balances that could not be read are not "none": the pane's mark and its one button; no Deposit is offered as to an empty account)
    if (page.unread.balances !== null) return <Empty icon={<CoinIcon />}><Mark id="unread-balances" text={NOT_AVAILABLE} again={() => page.hooks.refresh()} /></Empty>;
    if (!props.balances.length) {
        return (
            <Empty icon={<CoinIcon />}>
                <button className="ghost" id="firstdeposit" onClick={() => page.open({ kind: "fund", what: "deposit", token: page.markets[0]?.quote.id ?? 0 })}>Deposit</button>
            </Empty>
        );
    }
    return (
        <>
            {unread && (
                <div className="toolbar">
                    <button className="mini" id="readwallet" onClick={() => void page.read()}>Show wallet</button>
                </div>
            )}
            {/* (ON A PHONE a row is two lines: the token and its figures, and under them what can be done with it, in ONE
                row: ex.css `.bals`. `--figs`: how many columns of figures stand beside the token there.) */}
            <table className="bals" style={{ "--figs": column ? 2 : 1 } as CSSProperties}>
                <thead>
                    <tr><th>Token</th><th id="th-spot">{column ? "Spot" : "Available"}</th>{column && <th id="th-margin">Margin<small><Pair m={props.market} /></small></th>}<th className="hide-n">In orders</th><th className="hide-n">In wallet</th><th /></tr>
                </thead>
                <tbody>
                    {props.balances.map((b) => {
                        const t = b.token, has = b.spot > 0n; // prettier-ignore
                        const of = page.markets.find((m) => m.share_token === t.id), on = of && page.markets.find((m) => m.base.id === t.id); // prettier-ignore
                        // (the margin account is the open market's: of a token that is not one of its two there is none; an account that could not be read says no figure)
                        const inMargin = column && page.unread.positions === null ? marginOf(props.market, props.positions, t) : null;
                        const mg = inMargin ?? 0n;
                        const worth = of && of.pool.shares > 0n ? units((poolSize(of.pool, false) * b.spot) / of.pool.shares, of.quote.precision) : 0;
                        return (
                            <tr key={t.id} data-token={t.id} {...(of ? { "data-share": t.id } : {})}>
                                <td className="tk most"><b className="held"><Tok t={t} m={namedIn(t, props.market, page.markets)} full={alike.has(t.id)} /></b>{of && <span className="dim hide-n" data-share-worth style={{ display: "block", fontSize: 12 }}>≈ {about(worth, of.quote.precision)} <Tok t={of.quote} m={of} /></span>}</td>
                                <td data-available>{amount(b.spot, t.precision)}</td>
                                {column && <td data-margin>{inMargin === null ? <span className="dim">—</span> : amount(inMargin, t.precision)}</td>}
                                <td className="hide-n dim">{amount(b.in_orders, t.precision)}</td>
                                <td className="hide-n dim">{b.wallet === null ? "—" : amount(b.wallet, t.precision)}</td>
                                <td className="act">
                                    <button className="mini" data-fund="deposit" onClick={() => page.open({ kind: "fund", what: "deposit", token: t.id })}>Deposit</button>
                                    {/* (to the wallet: from Spot where there is some; from the margin account of the market shown where what there is of the token is there alone) */}
                                    {(has || (features.margin && mg > 0n)) && <button className="mini" data-fund="withdraw" onClick={() => page.open({ kind: "fund", what: "withdraw", token: t.id, ...(has ? {} : { place: "MARGIN" as const }) })}>Withdraw</button>}
                                    {on && <button className="mini" data-mk={on.id} onClick={() => page.go(on.id)}>Trade</button>}
                                    {features.margin && inMargin !== null && (has || mg > 0n) && <button className="mini" data-move={t.id} onClick={() => props.openMargin({ kind: "move", market: props.market.id, dir: has ? "in" : "out", token: t.id })}>Transfer</button>}
                                </td>
                            </tr>
                        ); // prettier-ignore
                    })}
                </tbody>
            </table>
        </>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- lending
function Lending(props: { orders: Order[]; extras: OrderExtra[]; marked: OrderId | null; setMarked: (id: OrderId | null) => void }) {
    const page = usePage(), now = page.hooks.now(); // prettier-ignore
    const rows = props.orders.filter((o) => o.kind === "LEND");
    if (!rows.length) return <Empty icon={<CoinIcon />}>No lending orders</Empty>;
    return (
        <table>
            <thead>
                <tr><th>Market</th><th>Price</th><th className="hide-n">Amount</th><th className="hide-n">Earned</th><th /></tr>
            </thead>
            <tbody>
                {rows.map((o) => {
                    const m = page.markets.find((x) => x.id === o.market);
                    if (!m) return null;
                    const px = prices(m), sell = o.side === "SELL", t = sell ? m.base : m.quote, label = <Tok t={t} m={m} />, x = props.extras.find((e) => e.id === o.id); // prettier-ignore
                    const left = x?.notice_ends ? Math.max(0, x.notice_ends - now) : 0, two = (v: number) => String(Math.floor(v)).padStart(2, "0"); // prettier-ignore
                    const earned = <>{amount(x?.interest ?? 0n, t.precision)} {label}</>;
                    const mark = () => props.setMarked(props.marked === o.id ? null : o.id);
                    return (
                        <tr key={String(o.id)} data-mark={String(o.id)} tabIndex={0} aria-pressed={props.marked === o.id} onClick={mark} onKeyDown={(e) => { if (e.key === "Enter" && e.target === e.currentTarget) mark(); }}>
                            <td className="tk most">
                                <Pair m={m} /> <span className={"tag " + (sell ? "s" : "b")}>{sell ? "Sell" : "Buy"}</span>
                                <span className="l2"><span className={"tag " + (x?.earning ? "b" : "")} data-earning={String(!!x?.earning)}>{x?.earning ? "● Earning" : "○ Not earning"}</span></span>
                            </td>
                            <td>{px.grid(o.price)}<span className="show-n l2 dim">+{earned}</span></td>
                            <td className="hide-n">{amount(o.remaining, t.precision)} {label}</td>
                            <td className="hide-n">{earned}</td>
                            <td className="act">
                                {x?.notice_ends ? (
                                    <span className="tag wait">{x.after_notice ? "Moves" : "Leaves"} in {two(left / 3600)}:{two((left % 3600) / 60)}</span>
                                ) : (
                                    <>
                                        <button className="mini" data-edit={String(o.id)} onClick={(e) => { e.stopPropagation(); page.open({ kind: "edit", order: o.id }); }}>Edit</button>
                                        <button className="mini" data-notice={String(o.id)} onClick={(e) => { e.stopPropagation(); void page.act(page.hooks.give_notice(o.id), "Notice given"); }}>Give notice</button>
                                    </>
                                )}
                            </td>
                        </tr>
                    ); // prettier-ignore
                })}
            </tbody>
        </table>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- history
const WHAT: Record<string, string> = { DEPOSIT: "Deposit", WITHDRAW: "Withdraw", ENTER: "Enter pool", EXIT: "Exit pool", FORCED_COVER };

/**
 * FIRST the person's orders that rest: of each, what still rests and what is ready to collect, and nothing else (the
 * order's own row; what an order paid before is in its "Order paid out" lines, which name it by its number). BELOW the
 * lines kept: the person's trades as the taker, the payouts of their orders, deposits and withdrawals, newest first.
 * The newest rows come from the live tail; older ones are asked for a page at a time ("More"), and a page whose rows
 * are final is asked for once and kept (lib/history.ts): shown again, it is not asked for again.
 */
type Back = { depth: number; anchor: Seq | null };

function History(props: { /** The market the page shows. */ market: Market; tail: Entry[]; /** The newest rows were answered. */ known: boolean; unread: boolean; kept: HistoryState; orders: Order[]; seen: Map<Seq, Entry>; back: Back; setBack: (b: Back) => void; pages: HistoryPages }) {
    const { tail, seen, back, setBack, pages, kept } = props;
    const page = usePage(), { depth, anchor } = back; // prettier-ignore
    const [older, setOlder] = useState<Entry[]>([]);
    const [end, setEnd] = useState(false);
    const [busy, setBusy] = useState(false);
    // (An older page that could not be read: said as the newest rows are, and asked for again with them.)
    const [lost, setLost] = useState(false);
    const [again, setAgain] = useState(0);
    const unread = props.unread || lost;
    useEffect(() => {
        if (!depth || anchor === null) return;
        let off = false;
        setBusy(true);
        void (async () => {
            const rows: Entry[] = [];
            let before: Seq | null = anchor;
            let failed = false;
            for (let i = 0; i < depth && before !== null && !failed; i++) {
                const p: HistoryPage | null = await pages.page(null, before, PAGE).catch(() => null);
                if (!p) failed = true;
                else {
                    rows.push(...p.rows);
                    before = p.older;
                }
            }
            if (off) return;
            setOlder(rows);
            setEnd(!failed && before === null);
            setLost(failed);
            setBusy(false);
        })();
        return () => { off = true; }; // prettier-ignore
    }, [depth, anchor, pages, again]);
    const rows = useMemo(() => {
        const newest = [...seen.values()].filter((e) => anchor === null || e.seq >= anchor).sort((a, b) => (a.seq < b.seq ? 1 : -1));
        return [...newest, ...older];
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [tail, older, anchor]);
    const resting = props.orders;
    const reread = () => {
        page.hooks.refresh();
        if (lost) setAgain((n) => n + 1);
    };
    // What is shown is not what the exchange holds now: it could not be read, the person's last action may not be in it
    // yet, or the last read of it did not come.
    const mark = unread ? <Mark id="unread" text={NOT_AVAILABLE} again={reread} /> : kept.behind || kept.failed !== null ? <Mark id="notlive" text="Not live" again={reread} /> : null;
    // NEVER "none" FOR WHAT IS NOT KNOWN: "No history yet" is said of an answer that had no rows and was current, and of
    // nothing else (not of a list that is still being asked for, not of one that could not be read or is not live).
    if (!rows.length && !resting.length) return <Empty icon={<BoxIcon />}>{mark ?? (props.known ? "No history yet" : null)}</Empty>;
    const more = () => setBack({ depth: depth + 1, anchor: anchor ?? rows[rows.length - 1].seq });
    const M = (id: number | null) => (id !== null ? page.markets.find((x) => x.id === id) : undefined);
    const whole = end || rows.length < PAGE;
    return (
        <>
            {mark && <div className="toolbar">{mark}</div>}
            {resting.length > 0 && (
                <table id="hresting">
                    <thead>
                        <tr><th>Open order</th><th className="hide-n">Side</th><th className="hide-n">Price</th><th>Amount left</th><th>To collect</th></tr>
                    </thead>
                    <tbody>
                        {resting.slice().reverse().map((o) => {
                            const m = M(o.market);
                            if (!m) return null;
                            const px = prices(m), sell = o.side === "SELL", gets = sell ? m.quote : m.base; // prettier-ignore
                            const left = sell ? o.remaining : baseFloor(o.remaining, o.price);
                            const side = <span className={"tag " + (sell ? "s" : "b")}>{sell ? "Sell" : "Buy"}</span>;
                            return (
                                <tr key={String(o.id)} data-resting={String(o.id)}>
                                    <td className="tk most"><Pair m={m} /> <span className="dim">#{String(o.id)}</span><span className="show-n l2">{side}</span></td>
                                    <td className="hide-n">{side}</td>
                                    <td className="hide-n">{px.grid(o.price)}</td>
                                    <td className="wrap"><Of>{px.base(left)} <Tok t={m.base} m={m} /></Of></td>
                                    <td className="wrap">{o.claimable > 0n ? <Of>{amount(o.claimable, gets.precision, 6)} <Tok t={gets} m={m} /></Of> : "—"}</td>
                                </tr>
                            ); // prettier-ignore
                        })}
                    </tbody>
                </table>
            )}
            {rows.length > 0 && (
                <table id="hlines">
                    <thead>
                        <tr><th>Time</th><th>What</th><th className="hide-n">Market</th><th>Amount</th><th className="hide-n">Price</th><th className="hide-n">Fee</th></tr>
                    </thead>
                    <tbody>
                        {rows.map((e) => {
                            const m = M(e.market), known = page.markets.flatMap((x) => [x.base, x.quote]); // prettier-ignore
                            const t = known.find((x) => x.id === e.token), loan = e.loan_token !== null ? known.find((x) => x.id === e.loan_token) : undefined; // prettier-ignore
                            // (A FIGURE AND ITS TOKEN ARE ONE: `Of` keeps them on one line, whatever room the table has)
                            // (a line that names no market, a deposit or a withdrawal, names its token as her balances do: `namedIn`)
                            const own: ReactNode = t ? <Of>{amount(e.amount, t.precision)} <Tok t={t} m={m ?? namedIn(t, props.market, page.markets)} /></Of> : String(e.amount);
                            let amt: ReactNode = own, price = "—", fee: ReactNode = "—", what = WHAT[e.what] ?? e.what, cls = ""; // prettier-ignore
                            if (m) {
                                const px = prices(m), b = <Tok t={m.base} m={m} />, q = <Tok t={m.quote} m={m} />; // prettier-ignore
                                const both = e.base || e.quote ? <>{e.base ? <Of>{px.base(e.base)} {b}</Of> : null}{e.base && e.quote ? " + " : null}{e.quote ? <Of>{px.quote(e.quote)} {q}</Of> : null}</> : null;
                                if (e.what === "FILL" && e.base && e.quote) {
                                    const sell = e.side === "SELL";
                                    [what, cls] = sell ? ["Sold", "s"] : ["Bought", "b"];
                                    amt = <Of>{px.base(e.base)} {b}</Of>;
                                    if (e.fee) fee = sell ? <Of>{px.base(e.fee)} {b}</Of> : <Of>{px.quote(e.fee)} {q}</Of>;
                                } else if (e.what === "PAYOUT") {
                                    // (Of one order; or of the orders one "Cancel all" cancelled, summed: the longer
                                    // words may take two lines where the table is short of room.)
                                    [what, cls] = e.order !== null ? ["Order paid out", ""] : ["Cancelled orders paid out", "long"];
                                    amt = both ?? own;
                                } else if (e.what === "ENTER" || e.what === "EXIT") amt = both ?? own;
                                else if (e.what === "FORCED_COVER") {
                                    // (margin: the exchange sold some of the collateral and paid the loan down with
                                    // it: the line's amount is what was sold, and its price the cover's own)
                                    const [sold, of] = coverSold(e, m);
                                    cls = "warn";
                                    amt = <Of>{amount(sold, of.precision)} <Tok t={of} m={m} /></Of>;
                                }
                                // THE PERSON'S PRICE is the average of the trade, by the one text function: never the tape's.
                                if (e.avg) price = px.text(px.ratio(e.avg));
                            }
                            // A LINE ONLY A MARGIN ACCOUNT HAS (a move, a loan made at an order's posting, a payment of the loan
                            // alone): the terminal's words; a payment alone has what was paid back as its amount.
                            const line = marginLine(e);
                            if (line) [what, cls] = [line.word, line.word.length > 16 ? "long" : ""];
                            if (repaidAlone(e) && loan) amt = <Of>{amount(e.repaid ?? 0n, loan.precision)} <Tok t={loan} m={m} /></Of>;
                            const charge = coverCharge(e), charged = charge ? known.find((x) => x.id === charge[1]) : undefined; // prettier-ignore
                            const under: [string, Quantity, TokenInfo][] = [...(loan ? loanLines(e).map(([word, atoms]): [string, Quantity, TokenInfo] => [word, atoms, loan]) : []), ...(charge && charged ? [["Charge", charge[0], charged] as [string, Quantity, TokenInfo]] : [])];
                            return (
                                <Fragment key={String(e.seq)}>
                                <tr data-seq={String(e.seq)} data-final={String(e.final)} data-what={e.what}>
                                    {/* (the day and the time of day are each one, and stand on two lines where the table is short of room) */}
                                    <td className="dim wrap" data-time><Of>{dayText(e.time)},</Of> <Of>{timeText(e.time)}</Of></td>
                                    <td className="wrap" style={{ textAlign: "left" }}><span className={"tag " + cls}>{what}</span>{(e.what === "PAYOUT" || line?.order) && e.order !== null && <> <span className="dim" data-order>#{String(e.order)}</span></>}</td>
                                    {/* (the market's column gives way: two long names are cut in it, and the table is never wider than its pane) */}
                                    <td className="hide-n wrap tk">{m ? <Pair m={m} /> : "—"}</td>
                                    <td className="wrap">{amt}</td>
                                    <td className="hide-n" data-price>{price}</td>
                                    <td className="hide-n dim wrap">{fee}</td>
                                </tr>
                                {/* (margin: under the line, what it borrowed and paid back of the loan, and the interest in that;
                                    under a forced cover, its charge too, in the token it is counted in: nothing is converted) */}
                                {under.map(([word, atoms, of]) => (
                                    <tr key={word} className="hloan" data-loan-line={word}>
                                        <td />
                                        <td className="wrap dim" style={{ textAlign: "left" }}>{word}</td>
                                        <td className="hide-n" />
                                        <td className="wrap"><Of>{amount(atoms, of.precision)} <Tok t={of} m={m} /></Of></td>
                                        <td className="hide-n" />
                                        <td className="hide-n" />
                                    </tr>
                                ))}
                                </Fragment>
                            ); // prettier-ignore
                        })}
                    </tbody>
                </table>
            )}
            {!whole && <button className="more" id="morehistory" disabled={busy} onClick={more}>More</button>}
        </>
    ); // prettier-ignore
}

// ------------------------------------------------------------------- pool
/** The least height the pool's three charts are drawn at (the plot's own least). In less room they are left out. */
const POOL_CHARTS_LEAST = 160;
/**
 * THE POOL TAB NEVER SCROLLS INSIDE ITS PANE. The figures and the buttons are always in view; the charts take the
 * height that is left over and shrink to it, and where less than their least is left they are not drawn. A pool with
 * no history says so in one line. (A narrow page scrolls as a whole: there the charts have a height of their own.)
 */
function PoolTab(props: { market: Market; balances: Balance[]; punit: number; setPunit: (u: number) => void; rates: MarginMarket | null }) {
    const page = usePage(), { hooks, features } = page, m = props.market, px = prices(m); // prettier-ignore
    const [read, setRead] = useState<HTMLElement | null>(null);
    const box = useRef<HTMLDivElement>(null), room = useSize(box).h; // prettier-ignore
    const inBase = !!props.punit, unit = <Tok t={inBase ? m.base : m.quote} m={m} />; // prettier-ignore
    const points = useLive(`poolh:${m.id}`, () => hooks.pool_history(m.id, 3600, 300, null));
    const exit = useLive(`exit:${m.id}`, features.stage2 ? () => hooks.exit(m.id) : null);
    const share = props.balances.find((x) => x.token.id === m.share_token), mine = share?.spot ?? 0n; // prettier-ignore
    // (balances that could not be read: the person's shares are not "none": that is said where their figure would stand, and what follows from it is "—")
    const lost = page.unread.balances !== null;
    const part = m.pool.shares > 0n ? Number(mine) / Number(m.pool.shares) : 0;
    const size = units(poolSize(m.pool, inBase), inBase ? px.bp : px.qp);
    const mineWorth = sharesWorth(m.pool, mine);
    const now = hooks.now();
    // (a chart is of two intervals at least: with fewer there is no history to draw)
    const none = !!points && carried(points, 3600, now, 2).length < 2;
    // fees are taken in both tokens: the last 24 h of them, said in one at the pool's price now
    const day = (points ?? []).filter((r) => r.start > now - 86400).reduce((t, r) => t + (inBase ? units(r.fee_base, px.bp) + units(r.fee_quote, px.qp) / (px.pool || 1) : units(r.fee_quote, px.qp) + units(r.fee_base, px.bp) * px.pool), 0);
    // (Worked-out figures: in the places of the token they are counted in, and as many of them as say something.)
    const fd = inBase ? 6 : 2, most = inBase ? px.bp : px.qp; // prettier-ignore
    const on = page.markets.find((x) => x.base.id === m.share_token);
    // WHAT THE POOL LENDS NOW (lib/pool.ts `lentOut`), and what borrowers pay a day at the rates now: of both tokens,
    // said in one at the pool's price now, as the fees are. It is added to the pool: the person's part is by their shares.
    const lent = lentOut(m.pool, { base: m.base.id, quote: m.quote.id }, props.rates);
    const interest = lent.reduce((t, l) => { const base = l.token === m.base.id, v = units(interestADay(l), base ? px.bp : px.qp); return t + (base === inBase ? v : base ? v * px.pool : v / (px.pool || 1)); }, 0); // prettier-ignore
    return (
        <>
            {/* (the charts' line of figures: one line of a height of its own, so that what it says moves nothing) */}
            {!none && <div id="poolread" ref={setRead} />}
            {/* (A POOL WITH NO HISTORY YET HAS NO CHARTS: nothing is drawn for them and nothing is said in their place. Words
                there read as the tab's own, over figures that are all there.) */}
            <div id="poolchart" ref={box} className={none ? "none" : undefined}>
                {!none && points && room >= POOL_CHARTS_LEAST && <PoolChart market={m} points={points} interval={3600} now={now} inBase={inBase} readInto={read} />}
            </div>
            <div className="pool">
                <div className="stat"><small>Pool size</small><b id="poolsize">{about(size, most, inBase ? 2 : 0)} {unit}</b></div>
                <div className="stat"><small>Your shares</small><b id="myshares" className={lost ? "dim" : undefined}>{lost ? NOT_AVAILABLE : <>{amount(mine, m.base.precision)} · {(part * 100).toFixed(2)}%</>}</b></div>
                <div className="stat"><small>Worth</small><b id="myworth">{lost ? "—" : <>{about(2 * (inBase ? units(mineWorth.base, px.bp) : units(mineWorth.quote, px.qp)), most, inBase ? 4 : 2)} {unit}</>}</b></div>
                <div className="stat"><small>Fees 24h</small><b id="fees24">{about(day, most, fd)} {unit}</b></div>
                <div className="stat"><small>Your part</small><b id="mypart">{lost ? "—" : <>{about(day * part, most, fd)} {unit}</>}</b></div>
                {/* (TO WHOEVER LENDS: the pool is the lender. A line a token: how much of it is owed now, which part of what the pool has of it that
                    is (`lentPart`: cut, never more than is lent), and the rate borrowers pay on it; then what that pays a day, and the person's
                    part of it. Each figure has its tip.) */}
                {lent.length > 0 && (
                    <>
                        <div className="stat lent" id="lent">
                            <small>Lent out</small>
                            {lent.map((l) => {
                                const t = l.token === m.base.id ? m.base : m.quote;
                                return (
                                    <b key={l.token} data-lent={l.token === m.base.id ? "base" : "quote"}>
                                        <span data-part="amount" title="Borrowed from this pool now, with the interest so far">{about(units(l.amount, t.precision), t.precision)} <Tok t={t} m={m} /></span>
                                        {l.part_ppm !== null && <>{" · "}<span data-part="part" title="The part of the pool's holding of this token that is lent out">{lentPart(l)}</span></>}
                                        {" "}<span data-part="rate" className="apr" title="Borrowers pay this a year. It is added to the pool: every pool share earns its part">@ {pct(l.rate_ppm)} APR</span>
                                    </b>
                                );
                            })}
                        </div>
                        <div className="stat"><small>Interest a day</small><b id="interestday" title="What borrowers pay the pool a day at the rates now">≈ {about(interest, most, fd)} {unit}</b></div>
                        <div className="stat"><small>Your part</small><b id="myinterest">{lost ? "—" : <>≈ {about(interest * part, most, fd)} {unit}</>}</b></div>
                    </>
                )}
                <div className="acts">
                    <button className="ghost" data-pool="join" onClick={() => page.open({ kind: "enter", market: m.id })}>Enter pool</button>
                    {mine > 0n && <button className="ghost" data-pool="leave" onClick={() => page.open({ kind: "exit", market: m.id })}>Exit pool</button>}
                    {mine > 0n && (on
                        ? <button className="ghost" data-pool="sell" onClick={() => page.open({ kind: "sell", market: on.id })}>Sell shares now</button>
                        : <button className="ghost" data-pool="market" onClick={() => page.open({ kind: "new", shares: { token: m.share_token, of: m.id } })}>Create a market for these shares</button>)}
                </div>
            </div>
            {exit && (
                <table>
                    <tbody>
                        <tr>
                            <td><span className="tag wait">Exiting{exit.ends ? ` · ends ${shortStamp(exit.ends)}` : ""}</span></td>
                            <td>{amount(exit.shares, m.base.precision)} <Tok t={{ ...m.base, id: m.share_token }} /></td>
                            <td className="act"><button className="mini" data-unredeem onClick={() => void page.act(hooks.cancel_exit(m.id), "Exit cancelled")}>Cancel</button></td>
                        </tr>
                    </tbody>
                </table>
            )}
        </>
    ); // prettier-ignore
}

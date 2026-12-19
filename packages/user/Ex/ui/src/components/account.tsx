// THE PERSON'S OWN PANEL: open orders (and stops), balances (with the Margin
// accounts where margin is open), history, and their part of the pool.
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";

import type { Balance, Entry, Exit, LendOrder, Market, Mode, Open, Order, OrderId, Pair, Position, Seq, Stop, Time } from "../hooks";
import type { HistoryPage, HistoryPages } from "../lib/history";
import { about, amount, pct, shortStamp, stamp, units } from "../lib/num";
import { poolSize, sharesWorth } from "../lib/pool";
import { baseFloor, stopReached } from "../lib/price";
import { useLive } from "../lib/use";
import { wakeAt } from "../lib/wake";
import { type Pending, WHILE_ANY_DEVICE, expiryWords, pairName, prices, stopWords, tokenLabel, usePage } from "../view";
import { PoolChart } from "./charts";
import { RatioBar } from "./form";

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
    market: Market; orders: Order[]; stops: Stop[]; balances: Balance[];
    /** The parts of stage 2 open in the market shown, the person's Margin account in it, and which of Spot and Margin the form shows. */
    open: Open; position: Position | null; mode: Mode;
    /** The person's request to leave the pool of the market shown. Null where its exit queue is closed: the page does not ask then. */
    exit: Exit | null;
    /** The person's lend orders, where lending is open in the market shown (else none: the page does not ask). */
    lending: LendOrder[];
    pending: Pending[]; tab: AccountTab; setTab: (t: AccountTab) => void;
    marked: OrderId | null; setMarked: (id: OrderId | null) => void; punit: number; setPunit: (u: number) => void; pages: HistoryPages;
    /** The history's newest rows as the page holds them open; null: no answer yet, or it could not be read (`unread`). */
    tail: Entry[] | null; unread: boolean;
}) {
    const page = usePage();
    const n = props.orders.length, cap = n >= MAX_ORDERS - 16; // prettier-ignore
    // (Positions: where borrowing is open in the market shown)
    const tabs: [AccountTab, string][] = [["orders", "Open orders"], ...(props.open.borrow ? ([["positions", "Positions"]] as [AccountTab, string][]) : []), ["balances", "Balances"], ...(props.open.lend ? ([["lending", "Lending"]] as [AccountTab, string][]) : []), ["history", "History"], ["pool", "Pool"]]; // prettier-ignore
    const tab = tabs.some(([t]) => t === props.tab) ? props.tab : "orders";
    // What the live tail of the history said is kept as it passes (the page holds the tail open, whichever tab shows).
    const { tail } = props;
    const seen = useRef(new Map<Seq, Entry>());
    for (const e of tail ?? []) seen.current.set(e.seq, e);
    // how far back the person has asked to see: so many pages older than `anchor`
    const [back, setBack] = useState<Back>({ depth: 0, anchor: null });
    return (
        <section className="panel" id="account">
            <div className="phead" style={{ padding: "0 4px" }}>
                <div className="tabs" id="atabs">
                    {tabs.map(([t, text]) => (
                        <button key={t} data-atab={t} aria-pressed={t === tab} onClick={() => props.setTab(t)}>
                            {text}
                            {t === "orders" && n > 0 && <span className={"n" + (cap ? " cap" : "")} id="n-orders">{cap ? `${n} / ${MAX_ORDERS}` : n}</span>}
                        </button>
                    ))}
                </div>
            </div>
            <div id="acct">
                {!page.user ? <Empty icon={<UserIcon />} />
                    : tab === "orders" ? <Orders {...props} />
                    : tab === "positions" ? <Positions market={props.market} position={props.position} />
                    : tab === "balances" ? <Balances {...props} />
                    : tab === "lending" ? <Lending lending={props.lending} marked={props.marked} setMarked={props.setMarked} />
                    : tab === "history" ? <History tail={tail ?? []} unread={props.unread} seen={seen.current} back={back} setBack={setBack} pages={props.pages} />
                    : <PoolTab {...props} />}
            </div>
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------ open orders
function Orders(props: { market: Market; orders: Order[]; stops: Stop[]; pending: Pending[]; marked: OrderId | null; setMarked: (id: OrderId | null) => void }) {
    const page = usePage(), { hooks, features } = page; // prettier-ignore
    const [leaving, setLeaving] = useState<Set<OrderId>>(new Set());
    const M = (id: number) => page.markets.find((m) => m.id === id);
    const stops = features.stage2 ? props.stops.filter((s) => s.state !== "CANCELLED") : [];
    const here = props.orders.filter((o) => o.market === props.market.id).length;
    if (!props.orders.length && !stops.length && !props.pending.length) return <Empty icon={<BoxIcon />}>No open orders</Empty>;
    const cancel = async (o: Order) => {
        setLeaving((s) => new Set(s).add(o.id));
        await page.act(hooks.cancel(o.id), "Order cancelled");
        setLeaving((s) => { const next = new Set(s); next.delete(o.id); return next; }); // prettier-ignore
    };
    const sideTag = (sell: boolean, stop = false) => <span className={"tag " + (sell ? "s" : "b")}>{stop ? (sell ? "Stop sell" : "Stop buy") : sell ? "Sell" : "Buy"}</span>;
    return (
        <>
            {here > 1 && (
                <div className="toolbar">
                    <button className="mini" id="cancelall" onClick={() => void page.act(hooks.cancel_all(props.market.id), "Orders cancelled")}>Cancel all {pairName(props.market, page.markets)}</button>
                </div>
            )}
            <table>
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
                                <td>{pairName(m, page.markets)}<span className="show-n l2">{sideTag(p.side === "SELL")}<span className="tag wait">Pending</span></span></td>
                                <td className="hide-n">{sideTag(p.side === "SELL")}</td>
                                <td>{px.grid(p.price)}</td>
                                <td>{px.base(p.base)} {tokenLabel(m.base, page.markets)}</td>
                                <td className="hide-n"><span className="tag wait">Pending</span></td>
                                <td className="dim hide-n">—</td>
                                <td className="act" />
                            </tr>
                        ); // prettier-ignore
                    })}
                    {stops.map((s) => {
                        const m = M(s.market);
                        if (!m) return null;
                        const px = prices(m), sell = s.side === "SELL", base = tokenLabel(m.base, page.markets); // prettier-ignore
                        const waits = s.state === "ARMED" || s.state === "ASK";
                        const reached = s.state === "ASK" && stopReached(m.pool, s.side, s.trigger);
                        const state = s.state === "DONE" ? "Done" : s.state === "FAILED" ? "Failed" : s.state === "SENT" ? "Sent" : !s.here ? "On another device" : s.watching ? "Armed" : "Not watching";
                        const does = stopWords(sell, s.state, s.here, px.text(px.ratio(s.trigger)));
                        const fire = async () => {
                            if (!(await page.act(hooks.take(s.market, s.side, s.amount, s.worst_price, s.at_least), sell ? "Sold" : "Bought"))) void hooks.cancel_stop(s.id);
                        };
                        return (
                            <tr key={s.id} data-stop={s.id}>
                                <td>
                                    {pairName(m, page.markets)}<span className="show-n l2">{sideTag(sell, true)}</span>
                                    {does && <span className="show-n l2 does" data-does-n={s.id}>{does.says}{does.whileOpen && <span className="l2">{does.whileOpen}</span>}</span>}
                                </td>
                                <td className="hide-n">{sideTag(sell, true)}</td>
                                <td>{px.text(px.ratio(s.trigger))}</td>
                                <td>{px.base(s.amount)} {base}</td>
                                <td className="hide-n"><span className={"tag" + (waits && !s.watching ? " wait" : "")}>{state}</span></td>
                                <td className="hide-n wrap does" data-does={s.id}>{does ? <>{does.says}{does.whileOpen && <span className="l2">{does.whileOpen}</span>}</> : <span className="dim">—</span>}</td>
                                <td className="act">
                                    {reached && <button className="mini" data-fire={s.id} onClick={() => void fire()}>Stop reached: {sell ? "sell" : "buy"}?</button>}
                                    {waits && <button className="mini" data-cstop={s.id} onClick={() => void page.act(hooks.cancel_stop(s.id), "Stop cancelled")}>Cancel</button>}
                                </td>
                            </tr>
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
                        return (
                            <tr key={String(o.id)} data-mark={String(o.id)} tabIndex={0} aria-pressed={props.marked === o.id} onClick={mark} onKeyDown={(e) => { if (e.key === "Enter" && e.target === e.currentTarget) mark(); }}>
                                <td>
                                    {pairName(m, page.markets)}
                                    {o.kind === "LEND" ? <> <span className="tag">Lend</span></> : o.kind === "POST_ONLY" ? <> <span className="tag">Post only</span></> : null}
                                    <span className="show-n l2">{sideTag(sell)}</span>
                                    {/* narrow: the order's time is under the market's name, and is pressed there to change it */}
                                    {o.kind !== "LEND" && (
                                        <button className={"mini when-n show-n" + (o.expires === null ? " dim" : "")} data-expires-n={String(o.id)} onClick={(e) => { e.stopPropagation(); page.open({ kind: "expiry", order: o.id }); }}>
                                            {when}
                                        </button>
                                    )}
                                </td>
                                <td className="hide-n">{sideTag(sell)}</td>
                                <td>{px.grid(o.price)}</td>
                                <td>{px.base(left)} {tokenLabel(m.base, page.markets)}</td>
                                <td className="hide-n">
                                    {gone ? <span className="tag wait">Cancelling</span>
                                        : o.claimable > 0n ? <button className="mini when" data-collect={String(o.id)} onClick={(e) => { e.stopPropagation(); void page.act(hooks.claim(o.id), "Collected"); }}>Collect {amount(o.claimable, gets.precision, 6)} {tokenLabel(gets, page.markets)}</button>
                                        : <span className="dim">—</span>}
                                </td>
                                <td className="hide-n">
                                    {/* (a lend order leaves by notice: it has no time of its own) */}
                                    {o.kind === "LEND" ? <span className="dim">—</span> : (
                                        <button className={"mini when" + (o.expires === null ? " dim" : "")} data-expires={String(o.id)} title={o.expires === null ? undefined : stamp(o.expires)} onClick={(e) => { e.stopPropagation(); page.open({ kind: "expiry", order: o.id }); }}>
                                            {when}
                                        </button>
                                    )}
                                </td>
                                <td className="act">
                                    {o.claimable > 0n && <button className="mini show-n" data-collect-n={String(o.id)} onClick={(e) => { e.stopPropagation(); void page.act(hooks.claim(o.id), "Collected"); }}>Collect</button>}
                                    <button className="mini" data-cancel={String(o.id)} disabled={gone} onClick={(e) => { e.stopPropagation(); void cancel(o); }}>Cancel</button>
                                </td>
                            </tr>
                        ); // prettier-ignore
                    })}
                </tbody>
            </table>
        </>
    ); // prettier-ignore
}

// -------------------------------------------------------------- positions
/** STAGE 2, BORROWING: the Margin account of the market shown, while it owes something. Every figure is the plugin's. */
function Positions({ market: m, position: pos }: { market: Market; position: Position | null }) {
    const page = usePage();
    if (!pos || pos.side === "NONE") return <Empty icon={<BoxIcon />}>No open position</Empty>;
    const px = prices(m), b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets); // prettier-ignore
    const two = (p: Pair) => [p.base > 0n ? px.base(p.base) + " " + b : "", p.quote > 0n ? px.quote(p.quote) + " " + q : ""].filter(Boolean).join(" · ") || "0";
    const ratio = pos.ratio_ppm ?? 0, used = pos.to_limit_ppm ?? 0; // prettier-ignore
    // the ratio at which the position is liquidated, and how far the position is from it
    const lineAt = used > 0 ? (ratio / used) * 100 : 0, left = Math.max(0, lineAt - ratio / 1e4); // prettier-ignore
    return (
        <>
            <div className="poshead">
                <b>{pairName(m, page.markets)}</b>
                <span className="dim">Margin ratio</span>
                <RatioBar id="posbar" ratio={pos.ratio_ppm} limit={pos.limit_ppm} risk={pos.at_risk} />
                {pos.at_risk && <span className="tag risk" id="atrisk">▲ At risk</span>}
                <span className="sp" />
                <button className="close" id="closepos" onClick={() => page.open({ kind: "payback" })}>Pay back</button>
            </div>
            <div className="posgrid">
                <div className="stat"><small>Holding</small><b id="pos-holding">{two(pos.holding)}</b></div>
                <div className="stat"><small>Borrowed</small><b id="pos-borrowed">{two(pos.borrowed)}</b></div>
                <div className="stat"><small>Collateral</small><b id="pos-collateral">{about(units(pos.collateral_value, px.qp), px.qp, 2)} {q}</b></div>
                <div className="stat"><small>Margin ratio</small><b id="posratio">{(ratio / 1e4).toFixed(1)}%</b></div>
                <div className="stat"><small>Mark</small><b>{px.text(px.last)}</b></div>
                <div className="stat"><small>Liq. price</small><b id="pos-line" className={pos.at_risk ? "down" : ""}>{pos.line ? px.text(px.ratio(pos.line)) : "—"}</b></div>
                <div className="stat"><small>Rate now</small><b id="pos-rate">{pos.rate_ppm === null ? "—" : pct(pos.rate_ppm)}</b></div>
                <div className="stat"><small>To limit {lineAt.toFixed(0)}%</small><b id="tolimit">{left.toFixed(1)}%</b></div>
            </div>
        </>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- lending
/**
 * "Leaves in hh:mm": what is left of a notice, from its end (the hook's) and the device's clock. It is drawn again when
 * the minutes change, by the page's one kind of wake-up (lib/wake.ts); nothing is read for it.
 */
function Countdown({ ends, moves, armed }: { ends: Time; moves: boolean; armed: boolean }) {
    const { hooks } = usePage();
    const [, again] = useState(0);
    const left = Math.max(0, ends - hooks.now()), mins = Math.floor(left / 60); // prettier-ignore
    useEffect(() => {
        if (left <= 0) return;
        // (one second into the next minute: what is shown is then one less)
        return wakeAt(ends - mins * 60 + 1, () => hooks.now(), () => again((n) => n + 1));
    }, [ends, left, mins, hooks]);
    return (
        <span className="tag wait" data-leaves={String(ends)}>
            {moves ? "Moves" : "Leaves"} in {String(Math.floor(mins / 60)).padStart(2, "0")}:{String(mins % 60).padStart(2, "0")}
            {armed && <span className="l2">{WHILE_ANY_DEVICE}</span>}
        </span>
    );
}
/** STAGE 2, LENDING: the person's lend orders. Whether one earns, whether it is free to leave, and what its notice is, are the plugin's. */
function Lending(props: { lending: LendOrder[]; marked: OrderId | null; setMarked: (id: OrderId | null) => void }) {
    const page = usePage(), { hooks } = page; // prettier-ignore
    if (!props.lending.length) return <Empty icon={<CoinIcon />}>No lending orders</Empty>;
    return (
        <table className="lending">
            <thead>
                <tr><th>Market</th><th>Price</th><th className="hide-n">Amount</th><th className="hide-n">Earned</th><th></th></tr>
            </thead>
            <tbody>
                {props.lending.map((o) => {
                    const m = page.markets.find((x) => x.id === o.market);
                    if (!m) return null;
                    const px = prices(m), sell = o.side === "SELL", t = sell ? m.base : m.quote, label = tokenLabel(t, page.markets); // prettier-ignore
                    const earned = `${amount(o.interest + o.interest_paid, t.precision, 4)} ${label}`;
                    const mark = () => props.setMarked(props.marked === o.id ? null : o.id);
                    const press = (f: () => void) => (e: { stopPropagation(): void }) => { e.stopPropagation(); f(); }; // prettier-ignore
                    const collect = press(() => void page.act(hooks.claim(o.id), "Collected"));
                    const id = String(o.id);
                    return (
                        <tr key={id} data-mark={id} data-lend={id} tabIndex={0} aria-pressed={props.marked === o.id} onClick={mark} onKeyDown={(e) => { if (e.key === "Enter" && e.target === e.currentTarget) mark(); }}>
                            <td>
                                {pairName(m, page.markets)} <span className={"tag " + (sell ? "s" : "b")}>{sell ? "Sell" : "Buy"}</span>
                                <span className="l2"><span className={"tag" + (o.earning ? " b" : "")} data-earning={String(o.earning)}>{o.earning ? "● Earning" : "○ Not earning"}</span></span>
                            </td>
                            <td>{px.grid(o.price)}<span className="show-n l2 dim">+{earned}</span></td>
                            <td className="hide-n">{amount(o.remaining, t.precision, 4)} {label}</td>
                            <td className="hide-n" data-earned={id}>
                                {o.interest > 0n ? <button className="mini when" data-lcollect={id} onClick={collect}>Collect {amount(o.interest, t.precision, 4)} {label}</button> : earned}
                            </td>
                            <td className="act">
                                {o.interest > 0n && <button className="mini show-n" data-lcollect-n={id} onClick={collect}>Collect</button>}
                                {o.plan_auto === "DUE" ? (
                                    // the notice is over and nothing was sent: the person is asked
                                    o.plan === "MOVE" && o.plan_limit && o.plan_amount !== null ? (
                                        <>
                                            <button className="mini" data-movenow={id} onClick={press(() => void page.act(hooks.move_lending_order(o.id, o.plan_limit!, o.plan_amount!), "Moved"))}>Notice over: move now?</button>
                                            <button className="mini" data-edit={id} onClick={press(() => page.open({ kind: "lend", order: o.id }))}>Edit</button>
                                        </>
                                    ) : <button className="mini" data-takeback={id} onClick={press(() => void page.act(hooks.cancel(o.id), "Order cancelled"))}>Notice over: take the order back?</button>
                                ) : o.notice_ends !== null ? <Countdown ends={o.notice_ends} moves={o.plan === "MOVE"} armed={o.plan_auto === "ARMED"} />
                                : (
                                    <>
                                        <button className="mini" data-edit={id} onClick={press(() => page.open({ kind: "lend", order: o.id }))}>Edit</button>
                                        {o.free
                                            ? <button className="mini" data-lcancel={id} onClick={press(() => void page.act(hooks.cancel(o.id), "Order cancelled"))}>Cancel</button>
                                            : <button className="mini" data-notice={id} onClick={press(() => void page.act(hooks.give_notice(o.id, { kind: "LEAVE", limit: null, amount: null, auto: true }), "Notice given"))}>Give notice</button>}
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

// --------------------------------------------------------------- balances
/**
 * STAGE 2: the Margin column is the token's amount in the person's Margin accounts (every market's), drawn where the
 * market shown has margin open or something is held there. Transfer, and a withdrawal from Margin, are for the two
 * tokens of the market shown: its Margin account is its own.
 */
function Balances(props: { market: Market; balances: Balance[]; open: Open; position: Position | null; mode: Mode }) {
    const page = usePage(), { hooks } = page, { market } = props; // prettier-ignore
    const unread = props.balances.some((b) => b.wallet === null);
    const margin = props.open.margin || props.balances.some((b) => (b.margin ?? 0n) > 0n);
    // With Margin chosen a row's one action is Transfer; with Spot chosen it is stage 1's, and Transfer beside them.
    const inMargin = props.open.margin && props.mode === "MARGIN";
    // paid into the Margin account from outside this app, and not counted yet
    const un = props.open.margin ? props.position?.uncounted : undefined;
    const uncounted = un ? [un.base > 0n ? `${amount(un.base, market.base.precision, 6)} ${tokenLabel(market.base, page.markets)}` : "", un.quote > 0n ? `${amount(un.quote, market.quote.precision, 6)} ${tokenLabel(market.quote, page.markets)}` : ""].filter(Boolean).join(" + ") : "";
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
            {uncounted && (
                <div className="toolbar">
                    <span className="dim" id="uncounted">Margin +{uncounted}</span>
                    <button className="mini" id="refreshmargin" onClick={() => void page.act(hooks.refresh_margin(market.id), "Counted")}>Refresh</button>
                </div>
            )}
            <table className={margin ? "withmargin" : undefined}>
                <thead>
                    <tr><th>Token</th><th>{margin ? "Spot" : "Available"}</th>{margin && <th>Margin</th>}<th className="hide-n">In orders</th><th className="hide-n">In wallet</th><th /></tr>
                </thead>
                <tbody>
                    {props.balances.map((b) => {
                        const t = b.token, label = tokenLabel(t, page.markets), has = b.spot > 0n; // prettier-ignore
                        const of = page.markets.find((m) => m.share_token === t.id), on = of && page.markets.find((m) => m.base.id === t.id); // prettier-ignore
                        const mg = b.margin ?? 0n, here = props.open.margin && (t.id === market.base.id || t.id === market.quote.id); // prettier-ignore
                        const worth = of && of.pool.shares > 0n ? units((poolSize(of.pool, false) * b.spot) / of.pool.shares, of.quote.precision) : 0;
                        return (
                            <tr key={t.id} data-token={t.id} {...(of ? { "data-share": t.id } : {})}>
                                <td><b>{label}</b>{of && <span className="dim hide-n" data-share-worth style={{ display: "block", fontSize: 12 }}>≈ {about(worth, of.quote.precision)} {tokenLabel(of.quote, page.markets)}</span>}</td>
                                <td data-available>{amount(b.spot, t.precision)}</td>
                                {margin && <td data-margin>{amount(mg, t.precision)}</td>}
                                <td className="hide-n dim">{amount(b.in_orders, t.precision)}</td>
                                <td className="hide-n dim">{b.wallet === null ? "—" : amount(b.wallet, t.precision)}</td>
                                <td className="act">
                                    {!inMargin && <button className="mini" data-fund="deposit" onClick={() => page.open({ kind: "fund", what: "deposit", token: t.id })}>Deposit</button>}
                                    {!inMargin && (has || (here && mg > 0n)) && <button className="mini" data-fund="withdraw" onClick={() => page.open({ kind: "fund", what: "withdraw", token: t.id })}>Withdraw</button>}
                                    {!inMargin && on && <button className="mini" data-mk={on.id} onClick={() => page.go(on.id)}>Trade</button>}
                                    {here && (has || mg > 0n) && <button className="mini" data-transfer={t.id} onClick={() => page.open({ kind: "transfer", token: t.id })}>Transfer</button>}
                                </td>
                            </tr>
                        ); // prettier-ignore
                    })}
                </tbody>
            </table>
        </>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- history
const WHAT: Record<string, string> = {
    DEPOSIT: "Deposit", WITHDRAW: "Withdraw", PLACE: "Order placed", PAY: "Paid", FEE: "Fee", CLAIM: "Collected", CANCEL: "Order cancelled", ENTER: "Enter pool", EXIT: "Exit pool", OTHER: "Other",
    // stage 2
    MOVE: "Transfer", BORROW: "Borrowed", REPAY: "Paid back", COVER: "Liquidation", REWARD: "Reward", INTEREST: "Interest",
}; // prettier-ignore

/**
 * The newest rows come from the live tail; older ones are asked for a page at a time ("More"), and a page whose rows are
 * final is asked for once and kept (lib/history.ts): shown again, it is not asked for again.
 */
type Back = { depth: number; anchor: Seq | null };
/** NOT AVAILABLE: it could not be read just now. The mark of "Not live", and its one button; why is behind Details. */
const Unavailable = ({ again }: { again: () => void }) => (
    <div className="unread" id="unread">
        <span className="badge off"><i />Not available</span>
        <button className="ghost" id="reread" onClick={again}>Refresh</button>
    </div>
); // prettier-ignore

function History(props: { tail: Entry[]; unread: boolean; seen: Map<Seq, Entry>; back: Back; setBack: (b: Back) => void; pages: HistoryPages }) {
    const { tail, seen, back, setBack, pages } = props;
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
    const reread = () => {
        page.hooks.refresh();
        if (lost) setAgain((n) => n + 1);
    };
    // NEVER "none" FOR WHAT COULD NOT BE READ: "No history" is said of an answer that had no rows, and of nothing else.
    if (!rows.length) return unread ? <Empty icon={<BoxIcon />}><Unavailable again={reread} /></Empty> : <Empty icon={<BoxIcon />}>No history</Empty>; // prettier-ignore
    const more = () => setBack({ depth: depth + 1, anchor: anchor ?? rows[rows.length - 1].seq });
    return (
        <>
            {unread && <div className="toolbar"><Unavailable again={reread} /></div>}
            <table>
                <thead>
                    <tr><th>Time</th><th>What</th><th className="hide-n">Market</th><th>Amount</th><th className="hide-n">Price</th><th className="hide-n">Fee</th></tr>
                </thead>
                <tbody>
                    {rows.map((e) => {
                        const m = e.market !== null ? page.markets.find((x) => x.id === e.market) : undefined;
                        const t = page.markets.flatMap((x) => [x.base, x.quote]).find((x) => x.id === e.token);
                        const own = t ? `${amount(e.amount, t.precision)} ${tokenLabel(t, page.markets)}` : String(e.amount);
                        let amt = own, price = "—", fee = "—", what = WHAT[e.what] ?? e.what, cls = "", detail: string | undefined; // prettier-ignore
                        if (m) {
                            const px = prices(m), b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets); // prettier-ignore
                            if (e.what === "FILL" && e.base && e.quote) {
                                const sell = e.side === "SELL";
                                [what, cls] = sell ? ["Sold", "s"] : ["Bought", "b"];
                                amt = `${px.base(e.base)} ${b}`;
                                if (e.fee) fee = sell ? `${px.base(e.fee)} ${b}` : `${px.quote(e.fee)} ${q}`;
                            } else if ((e.what === "REPAY" || e.what === "COVER") && e.base) {
                                // (stage 2: collateral sold for what was owed, by the person or by a liquidation: the base amount of the sale, at its price)
                                amt = `${px.base(e.base)} ${b}`;
                                if (e.fee) fee = e.side === "SELL" ? `${px.base(e.fee)} ${b}` : `${px.quote(e.fee)} ${q}`;
                            } else if (e.what === "ENTER" || e.what === "EXIT") {
                                // (stage 2, the exit queue: a line of shares alone is a request to leave, or the shares that came back when it was cancelled)
                                amt = [e.base ? `${px.base(e.base)} ${b}` : "", e.quote ? `${px.quote(e.quote)} ${q}` : ""].filter(Boolean).join(" + ") || (e.token === m.share_token ? `${amount(e.amount, m.base.precision)} shares` : own);
                                if (e.what === "EXIT" && e.incoming && !e.base && !e.quote) what = "Exit cancelled";
                            }
                            // THE PERSON'S PRICE is the average of the match, by the one text function. An order's own
                            // price is a detail of the line, never its price; the tape's price is not the person's.
                            if (e.avg) price = px.text(px.ratio(e.avg));
                            if (e.price) detail = `Order price ${px.grid(e.price)}`;
                        }
                        return (
                            <tr key={String(e.seq)} data-seq={String(e.seq)} data-final={String(e.final)}>
                                <td className="dim">{shortStamp(e.time)}</td>
                                <td style={{ textAlign: "left" }}><span className={"tag " + cls}>{what}</span></td>
                                <td className="hide-n wrap">{m ? pairName(m, page.markets) : "—"}</td>
                                <td className="wrap">{amt}</td>
                                <td className="hide-n" data-price title={detail}>{price}</td>
                                <td className="hide-n dim">{fee}</td>
                            </tr>
                        ); // prettier-ignore
                    })}
                </tbody>
            </table>
            {!end && rows.length >= PAGE && <button className="more" id="morehistory" disabled={busy} onClick={more}>More</button>}
        </>
    ); // prettier-ignore
}

// ------------------------------------------------------------------- pool
/**
 * STAGE 2, THE EXIT QUEUE: the person's request to leave the pool. Shares asked and still waiting, what was paid out,
 * what waits to be claimed. It says "Paid out" only when no share waits any more.
 */
function ExitQueue({ market: m, exit: x }: { market: Market; exit: Exit }) {
    const page = usePage(), { hooks } = page, px = prices(m); // prettier-ignore
    const b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets); // prettier-ignore
    const shares = (v: bigint) => `${amount(v, m.base.precision, 4)} shares`;
    const both = (p: Pair) => [p.base > 0n ? `${px.base(p.base, 6)} ${b}` : "", p.quote > 0n ? `${px.quote(p.quote, 2)} ${q}` : ""].filter(Boolean);
    const waits = x.waiting > 0n, paid = both(x.paid), claim = both(x.claimable); // prettier-ignore
    return (
        <div className="pool exitq" id="exitq">
            <div className="state">
                <span className={"tag " + (waits ? "wait" : "b")} id="x-state">{waits ? "Exiting" + (x.done_by !== null ? " · ends " + shortStamp(x.done_by) : "") : "Paid out"}</span>
            </div>
            <div className="stat"><small>Asked</small><b id="x-asked">{shares(x.asked)}</b></div>
            <div className="stat"><small>Waiting</small><b id="x-waiting">{shares(x.waiting)}</b></div>
            <div className="stat"><small>Paid</small><b id="x-paid">{paid.length ? paid.map((t) => <span key={t} className="l">{t}</span>) : "—"}</b></div>
            <div className="acts">
                {claim.length > 0 && <button className="ghost" id="x-claim" onClick={() => void page.act(hooks.claim_exit(m.id), "Claimed")}>Claim {claim.join(" + ")}</button>}
                {waits && <button className="ghost" id="x-cancel" onClick={() => void page.act(hooks.cancel_exit(m.id), "Exit cancelled")}>Cancel</button>}
            </div>
        </div>
    ); // prettier-ignore
}

function PoolTab(props: { market: Market; balances: Balance[]; exit: Exit | null; punit: number; setPunit: (u: number) => void }) {
    const page = usePage(), { hooks } = page, m = props.market, px = prices(m); // prettier-ignore
    const [read, setRead] = useState<HTMLElement | null>(null);
    const b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets), inBase = !!props.punit, unit = inBase ? b : q; // prettier-ignore
    const points = useLive(`poolh:${m.id}`, () => hooks.pool_history(m.id, 3600, 300, null));
    const share = props.balances.find((x) => x.token.id === m.share_token), mine = share?.spot ?? 0n; // prettier-ignore
    const part = m.pool.shares > 0n ? Number(mine) / Number(m.pool.shares) : 0;
    const size = units(poolSize(m.pool, inBase), inBase ? px.bp : px.qp);
    const mineWorth = sharesWorth(m.pool, mine);
    const now = hooks.now();
    // fees are taken in both tokens: the last 24 h of them, said in one at the pool's price now
    const day = (points ?? []).filter((r) => r.start > now - 86400).reduce((t, r) => t + (inBase ? units(r.fee_base, px.bp) + units(r.fee_quote, px.qp) / (px.pool || 1) : units(r.fee_quote, px.qp) + units(r.fee_base, px.bp) * px.pool), 0);
    // (Worked-out figures: in the places of the token they are counted in, and as many of them as say something.)
    const fd = inBase ? 6 : 2, most = inBase ? px.bp : px.qp; // prettier-ignore
    const on = page.markets.find((x) => x.base.id === m.share_token);
    return (
        <>
            <div className="pooltools">
                <div className="seg">
                    <button aria-pressed={!inBase} onClick={() => props.setPunit(0)}>{q}</button>
                    <button aria-pressed={inBase} onClick={() => props.setPunit(1)}>{b}</button>
                </div>
                <div id="poolread" ref={setRead} />
            </div>
            <div id="poolchart">{points && <PoolChart market={m} points={points} interval={3600} now={now} inBase={inBase} readInto={read} />}</div>
            <div className="pool">
                <div className="stat"><small>Pool size</small><b id="poolsize">{about(size, most, inBase ? 2 : 0)} {unit}</b></div>
                <div className="stat"><small>Your shares</small><b id="myshares">{amount(mine, m.base.precision)} · {(part * 100).toFixed(2)}%</b></div>
                <div className="stat"><small>Worth</small><b id="myworth">{about(2 * (inBase ? units(mineWorth.base, px.bp) : units(mineWorth.quote, px.qp)), most, inBase ? 4 : 2)} {unit}</b></div>
                <div className="stat"><small>Fees 24h</small><b id="fees24">{about(day, most, fd)} {unit}</b></div>
                <div className="stat"><small>Your part</small><b>{about(day * part, most, fd)} {unit}</b></div>
                <div className="acts">
                    <button className="ghost" data-pool="join" onClick={() => page.open({ kind: "enter", market: m.id })}>Enter pool</button>
                    {mine > 0n && <button className="ghost" data-pool="leave" onClick={() => page.open({ kind: "exit", market: m.id })}>Exit pool</button>}
                    {mine > 0n && (on
                        ? <button className="ghost" data-pool="sell" onClick={() => page.open({ kind: "sell", market: on.id })}>Sell shares now</button>
                        : <button className="ghost" data-pool="market" onClick={() => page.open({ kind: "new", shares: { token: m.share_token, of: m.id } })}>Create a market for these shares</button>)}
                </div>
            </div>
            {props.exit && <ExitQueue market={m} exit={props.exit} />}
        </>
    ); // prettier-ignore
}

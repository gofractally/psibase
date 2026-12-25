// THE SHEETS over the page: deposit and withdraw, transfer, entering and
// leaving the pool, a sale of pool shares, a new market, an order's time,
// and (stage 2) a lending order's move.
import { type ReactNode, createContext, useContext, useEffect, useRef, useState } from "react";

import type { Balance, MarginBalance, Market, Order, OrderExtra, Quantity, Ratio, Receipt, Target, TokenInfo } from "../hooks";
import { amount as show, clean, fieldText, parseAmount, pct, typedStamp } from "../lib/num";
import { sharesWorth } from "../lib/pool";
import { baseFloor, fit, rank } from "../lib/price";
import { useLive } from "../lib/use";
import { type Sheet, WHILE_ANY_DEVICE, pairName, prices, tokenLabel, usePage, words } from "../view";
import { EXPIRIES, dateTyped, expiryTime } from "./form";

/** `listed`: the person's tokens as the wallet lists them; null: the wallet has not let this app read; undefined: not said yet. */
type Common = { close: () => void; market: Market; balances: Balance[]; listed: Balance[] | null | undefined; marginBalances: MarginBalance[]; orders: Order[]; extras: OrderExtra[] };

export function Sheets({ sheet, ...common }: { sheet: Sheet | null } & Common) {
    if (!sheet) return null;
    const key = JSON.stringify(sheet, (_k, v) => (typeof v === "bigint" ? String(v) : v));
    if (sheet.kind === "fund") return <Fund key={key} {...common} what={sheet.what} token={sheet.token} />;
    if (sheet.kind === "transfer") return <Transfer key={key} {...common} token={sheet.token} />;
    if (sheet.kind === "enter") return <EnterPool key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "exit") return <ExitPool key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "sell") return <SellShares key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "new") return <NewMarket key={key} {...common} shares={sheet.shares} />;
    if (sheet.kind === "expiry") return <Expiry key={key} {...common} order={sheet.order} />;
    if (sheet.kind === "edit") return <EditLending key={key} {...common} order={sheet.order} />;
    return null;
}

/**
 * An intent sent from INSIDE a sheet other than by its own button (the deposit's "Show"): what it answers is said in
 * the sheet, where the person is. A sheet is modal: the word at the foot of the page is under it and takes no press.
 */
const SheetSend = createContext<(answer: Promise<string | null>) => void>(() => undefined);

/**
 * The frame of a sheet. `send` gives the intent, or the words of why not; on an applied receipt the sheet closes
 * (`stay`: it does not; what was done was a step on the way, and the sheet goes on).
 */
function Frame(props: { title: string; ok: string; done: string; disabled?: boolean; stay?: boolean; close: () => void; send: () => Promise<Receipt> | string | null; children: ReactNode; after?: () => void }) {
    const page = usePage();
    const ref = useRef<HTMLDialogElement>(null);
    const [msg, setMsg] = useState("");
    const [busy, setBusy] = useState(false);
    useEffect(() => {
        const d = ref.current;
        if (d && !d.open) d.showModal?.();
    }, []);
    const go = async () => {
        const intent = props.send();
        if (intent === null) return;
        if (typeof intent === "string") return setMsg(intent);
        setBusy(true);
        const refused = await page.act(intent, props.done);
        setBusy(false);
        if (refused) return setMsg(refused);
        if (props.stay) return;
        props.after?.();
        props.close();
    };
    const tell = (answer: Promise<string | null>) => void answer.then((refused) => setMsg(refused ?? ""));
    return (
        <SheetSend.Provider value={tell}>
        <dialog id="dlg" ref={ref} onClose={props.close} onCancel={props.close}>
            <form method="dialog" onSubmit={(e) => { e.preventDefault(); void go(); }} onChange={() => setMsg("")}>
                <h3>{props.title}</h3>
                <div className="body">{props.children}</div>
                <div id="dmsg" role="status">{msg}</div>
                <div className="foot">
                    <button type="button" className="ghost" value="no" onClick={props.close}>Cancel</button>
                    <button type="submit" className="primary" id="ok" disabled={busy || props.disabled}>{props.ok}</button>
                </div>
            </form>
        </dialog>
        </SheetSend.Provider>
    ); // prettier-ignore
}

/** "Show" in a sheet: the wallet is asked to let this app read the balances, and what it answers is said in the sheet. */
function Show() {
    const page = usePage(), tell = useContext(SheetSend); // prettier-ignore
    return <button type="button" className="mini" id="d-read" onClick={() => tell(page.read())}>Show</button>;
}

function AmountField(props: { id: string; label: string; unit: string; dec: number; value: string; set: (v: string) => void }) {
    return (
        <label className="fld">
            <span>{props.label}</span>
            <div className="inp">
                <input id={props.id} inputMode="decimal" autoComplete="off" placeholder="0" value={props.value} onChange={(e) => props.set(clean(e.target.value, props.dec))} />
                <em>{props.unit}</em>
            </div>
        </label>
    );
}
/** A line that says how much there is; pressed, it fills the field with all of it. */
const Max = ({ id, label, atoms, token, unit, set }: { id: string; label: string; atoms: Quantity; token: TokenInfo; unit: string; set: (v: string) => void }) => (
    <div><span>{label}</span><button type="button" className="mini" id={id} onClick={() => set(fieldText(atoms, token.precision))}>{show(atoms, token.precision, token.precision)} {unit}</button></div>
); // prettier-ignore
const Choice = <T extends string>({ id, items, value, set }: { id: string; items: [T, string][]; value: T; set: (v: T) => void }) => (
    <div className="seg modes" id={id} style={{ marginBottom: 2 }}>
        {items.map(([v, text]) => <button type="button" key={v} data-v={v} aria-pressed={v === value} onClick={() => set(v)}>{text}</button>)}
    </div>
); // prettier-ignore
const least = (v: Quantity, tolerance: number): Quantity => (v * BigInt(1_000_000 - tolerance)) / 1_000_000n;

// ---------------------------------------------------- deposit and withdraw
function Fund({ what, token, close, market, balances, marginBalances }: Common & { what: "deposit" | "withdraw"; token: number }) {
    const page = usePage(), { hooks, features } = page; // prettier-ignore
    const [text, setText] = useState("");
    const [side, setSide] = useState<Target>("SPOT");
    const row = balances.find((b) => b.token.id === token);
    const t = row?.token ?? [market.base, market.quote].find((x) => x.id === token);
    if (!t) return null;
    const label = tokenLabel(t, page.markets), deposit = what === "deposit", mg = side === "MARGIN"; // prettier-ignore
    const movable = marginBalances.find((b) => b.token.id === token)?.movable ?? 0n;
    const max = deposit ? (row?.wallet ?? null) : mg ? movable : (row?.spot ?? 0n);
    const v = parseAmount(text, t.precision);
    const send = () => {
        if (!v) return "Enter an amount";
        if (max !== null && v > max) return deposit ? "More than in your wallet" : mg ? "Over the margin limit" : "Not enough balance";
        if (deposit) return hooks.deposit(token, v, side, mg ? market.id : null, false);
        return mg ? hooks.withdraw_margin(market.id, token, v) : hooks.withdraw(token, v);
    };
    return (
        <Frame title={(deposit ? "Deposit " : "Withdraw ") + label} ok={deposit ? "Deposit" : "Withdraw"} done={deposit ? "Deposited" : "Withdrawn"} close={close} send={send}>
            {features.stage2 && <Choice id="d-side" items={deposit ? [["SPOT", "To Spot"], ["MARGIN", "To Margin"]] : [["SPOT", "From Spot"], ["MARGIN", "From Margin"]]} value={side} set={setSide} />}
            <AmountField id="d-amt" label="Amount" unit={label} dec={t.precision} value={text} set={setText} />
            <div className="sum">
                {max === null
                    ? <div><span>In wallet</span><Show /></div>
                    : <Max id="d-max" label={deposit ? "In wallet" : mg ? "Can leave Margin" : "Available"} atoms={max} token={t} unit={label} set={setText} />}
            </div>
        </Frame>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- transfer
function Transfer({ token, close, market, balances, marginBalances }: Common & { token: number }) {
    const page = usePage(), { hooks } = page; // prettier-ignore
    const [text, setText] = useState("");
    const [dir, setDir] = useState<"in" | "out">("in");
    const row = balances.find((b) => b.token.id === token), mrow = marginBalances.find((b) => b.token.id === token); // prettier-ignore
    const t = row?.token ?? mrow?.token ?? [market.base, market.quote].find((x) => x.id === token);
    if (!t) return null;
    const label = tokenLabel(t, page.markets), max = dir === "in" ? (row?.spot ?? 0n) : (mrow?.movable ?? 0n), v = parseAmount(text, t.precision); // prettier-ignore
    const send = () => {
        if (!v) return "Enter an amount";
        if (v > max) return dir === "in" ? "Not enough balance" : "Over the margin limit";
        return dir === "in" ? hooks.to_margin(market.id, token, v) : hooks.to_spot(market.id, token, v);
    };
    return (
        <Frame title={"Transfer " + label} ok="Transfer" done="Transferred" close={close} send={send}>
            <Choice id="t-dir" items={[["in", "Spot → Margin"], ["out", "Margin → Spot"]]} value={dir} set={setDir} />
            <AmountField id="t-amt" label="Amount" unit={label} dec={t.precision} value={text} set={setText} />
            <div className="sum"><Max id="t-max" label={dir === "in" ? "Max" : "Can move"} atoms={max} token={t} unit={label} set={setText} /></div>
        </Frame>
    ); // prettier-ignore
}

// -------------------------------------------------------------- enter pool
/** With one token or with both: what is not in the pool's proportion is converted in the pool on the way in. */
function EnterPool({ id, close, balances }: Common & { id: number }) {
    const page = usePage(), { hooks, settings } = page, m = page.markets.find((x) => x.id === id); // prettier-ignore
    const [bt, setB] = useState("");
    const [qt, setQ] = useState("");
    const px = m ? prices(m) : null;
    const base = m ? parseAmount(bt, m.base.precision) : 0n, quote = m ? parseAmount(qt, m.quote.precision) : 0n; // prettier-ignore
    const e = useLive(`pe:${id}:${base}:${quote}`, m && (base > 0n || quote > 0n) ? () => hooks.pool_entry(id, base, quote) : null);
    if (!m || !px) return null;
    const b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets); // prettier-ignore
    const spot = (tid: number) => balances.find((x) => x.token.id === tid)?.spot ?? 0n;
    const converts = e ? (e.sold.base > 0n ? `about ${px.base(e.sold.base)} ${b}` : e.sold.quote > 0n ? `about ${px.quote(e.sold.quote)} ${q}` : null) : null;
    const back = e ? [e.returned.base > 0n ? `${px.base(e.returned.base, px.bp)} ${b}` : "", e.returned.quote > 0n ? `${px.quote(e.returned.quote, px.qp)} ${q}` : ""].filter(Boolean).join(" + ") : "";
    const send = () => {
        if (!base && !quote) return "Enter an amount";
        if (!e) return null;
        if (e.refused) return words(e.refused);
        return hooks.enter_pool(id, base, quote, least(e.shares, settings.tolerance));
    };
    return (
        <Frame title="Enter pool" ok="Enter" done="Entered pool" close={close} send={send}>
            <AmountField id="p-base" label={b} unit={b} dec={m.base.precision} value={bt} set={setB} />
            <div className="sum"><Max id="p-bmax" label="Available" atoms={spot(m.base.id)} token={m.base} unit={b} set={setB} /></div>
            <AmountField id="p-quote" label={q} unit={q} dec={m.quote.precision} value={qt} set={setQ} />
            <div className="sum">
                <Max id="p-qmax" label="Available" atoms={spot(m.quote.id)} token={m.quote} unit={q} set={setQ} />
                {converts && <div id="p-r-conv"><span>Converts</span><b id="p-conv">{converts}</b></div>}
                <div><span>You receive</span><b id="p-shares">{e && e.shares > 0n ? `${show(e.shares, m.base.precision, 6)} shares` : "—"}</b></div>
                {e && e.shares > 0n && <div><span>At least</span><b id="p-least">{show(least(e.shares, settings.tolerance), m.base.precision, 6)} shares</b></div>}
                {back && <div><span>Returned</span><b id="p-back">{back}</b></div>}
                {e && e.fee > 0n && <div><span>Fee {pct(m.fee_ppm)}</span><b id="p-fee">{e.sold.base > 0n ? `${px.base(e.fee)} ${b}` : `${px.quote(e.fee)} ${q}`}</b></div>}
            </div>
        </Frame>
    ); // prettier-ignore
}

// --------------------------------------------------------------- exit pool
function ExitPool({ id, close, balances }: Common & { id: number }) {
    const page = usePage(), { hooks, settings, features } = page, m = page.markets.find((x) => x.id === id); // prettier-ignore
    const [text, setText] = useState("");
    if (!m) return null;
    const px = prices(m), b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets); // prettier-ignore
    const row = balances.find((x) => x.token.id === m.share_token), mine = row?.spot ?? 0n, shares = parseAmount(text, m.base.precision); // prettier-ignore
    // its part of the reserves, and of the fees kept beside them
    const w = sharesWorth(m.pool, shares), pot = sharesWorth({ base: m.pool.fee_base, quote: m.pool.fee_quote, shares: m.pool.shares }, shares); // prettier-ignore
    const out = { base: w.base + pot.base, quote: w.quote + pot.quote };
    const send = () => {
        if (!shares) return "Enter an amount";
        if (shares > mine) return "More than your shares";
        return hooks.exit_pool(id, shares, least(out.base, settings.tolerance), least(out.quote, settings.tolerance));
    };
    return (
        <Frame title="Exit pool" ok="Exit" done={features.stage2 ? "Exiting" : "Exited pool"} close={close} send={send}>
            <AmountField id="x-amt" label="Shares" unit="shares" dec={m.base.precision} value={text} set={setText} />
            <div className="sum">
                <Max id="x-max" label="Your shares" atoms={mine} token={{ ...m.base, id: m.share_token }} unit="shares" set={setText} />
                <div><span>You receive</span><b id="x-out">{shares > 0n ? `${px.base(out.base)} ${b} + ${px.quote(out.quote)} ${q}` : "—"}</b></div>
                {features.stage2 && <div><span>Paid out</span><b>over 24 h</b></div>}
            </div>
        </Frame>
    ); // prettier-ignore
}

// ------------------------------------------------------------- sell shares
/** Pool shares sold now on the market that trades them: a market order, fill what fits. */
function SellShares({ id, close, balances }: Common & { id: number }) {
    const page = usePage(), { hooks, settings } = page, m = page.markets.find((x) => x.id === id); // prettier-ignore
    const [text, setText] = useState("");
    const amt = m ? parseAmount(text, m.base.precision) : 0n;
    const worst: Ratio | null = m ? fit({ quote: m.pool.quote * BigInt(1_000_000 - 4 * settings.tolerance), base: m.pool.base * 1_000_000n }, "SELL") : null;
    const q = useLive(`sq:${id}:${amt}`, m && worst && amt > 0n ? () => hooks.quote({ market: id, mode: "SPOT", side: "SELL", amount: amt, limit: worst, kind: "STANDARD", expires: null, auto: false }, 0n) : null);
    if (!m || !worst) return null;
    const px = prices(m), b = tokenLabel(m.base, page.markets), qn = tokenLabel(m.quote, page.markets); // prettier-ignore
    const mine = balances.find((x) => x.token.id === m.base.id)?.spot ?? 0n;
    const send = () => {
        if (!amt) return "Enter an amount";
        if (amt > mine) return "More than your shares";
        if (!q) return null;
        if (q.refused) return words(q.refused);
        return hooks.take(id, "SELL", amt, worst, 0n);
    };
    return (
        <Frame title={"Sell " + b} ok="Sell" done="Sold" close={close} send={send} after={() => page.go(id)}>
            <AmountField id="s-amt" label="Shares" unit="shares" dec={m.base.precision} value={text} set={setText} />
            <div className="sum">
                <Max id="s-max" label="Your shares" atoms={mine} token={m.base} unit="shares" set={setText} />
                <div><span>You get</span><b id="s-get">{q && q.quote > 0n ? `≈ ${px.quote(q.quote, px.qp)} ${qn}` : "—"}</b></div>
                {q && q.fee > 0n && <div><span>Fee {pct(m.fee_ppm)}</span><b>{px.base(q.fee)} shares</b></div>}
                {q && q.returned > 0n && <div><span>Returned</span><b id="s-back">{px.base(q.returned)} shares</b></div>}
            </div>
        </Frame>
    ); // prettier-ignore
}

// -------------------------------------------------------------- new market
/**
 * Anybody may make a market: two tokens, a fee, and the first of its pool. (Also the one sheet of a network with no
 * market yet: it needs none.) THE TOKENS ARE THE PERSON'S: what the wallet lists for them and what the exchange holds
 * for them. The first of the pool is taken from the exchange balance, and what that lacks is paid in from the wallet
 * in the same transaction (the wallet asks the person).
 */
export function NewMarket({ shares, close, balances, listed }: Pick<Common, "close" | "balances" | "listed"> & { shares?: { token: number; of: number } }) {
    const page = usePage(), { hooks } = page; // prettier-ignore
    // (What the exchange holds first, in its order; then what only the wallet has.)
    const rows = [...balances.map((b) => listed?.find((l) => l.token.id === b.token.id) ?? b), ...(listed ?? []).filter((l) => !balances.some((b) => b.token.id === l.token.id))];
    const has = (b: Balance | undefined) => (b ? (b.wallet ?? 0n) + b.spot : 0n);
    const tokens = rows.filter((b) => b.token.listable && has(b) > 0n).map((b) => b.token);
    // (A token is the person's choice once they chose; until then the first two there are.)
    const [chosenBase, setBase] = useState<number | null>(null);
    const [chosenQuote, setQuote] = useState<number | null>(null);
    const base = chosenBase ?? shares?.token ?? tokens[0]?.id ?? 0;
    const quote = chosenQuote ?? (tokens.find((t) => t.id !== base && t.name) ?? tokens.find((t) => t.id !== base))?.id ?? 0;
    const [bt, setB] = useState("");
    const [qt, setQ] = useState("");
    const [fee, setFee] = useState("0.10");
    const T = (id: number) => tokens.find((t) => t.id === id);
    const tb = T(base), tq = T(quote); // prettier-ignore
    const available = (id: number) => has(rows.find((b) => b.token.id === id));
    const feePpm = Math.round((fee === "" ? 0.1 : Number(fee)) * 1e4);
    // the fee is at most 10%: more than that is set back as it is typed
    const typeFee = (v: string) => setFee(Number(v) > 10 ? "10.00" : v);
    const options = tokens.map((t) => <option key={t.id} value={t.id}>{tokenLabel(t, page.markets)}</option>);
    // THE WALLET HAS NOT LET THIS APP READ, and there are no two tokens without it: the one thing to do is to show it.
    const unread = listed === null, show = unread && tokens.length < 2; // prettier-ignore
    // (Until the wallet has answered, a sheet with no two tokens has nothing to fill in.)
    const asking = listed === undefined && tokens.length < 2;
    const send = () => {
        if (show) return hooks.request_read();
        if (!tb || !tq) return "Two tokens needed";
        if (base === quote) return "Pick two different tokens";
        const x = parseAmount(bt, tb.precision), y = parseAmount(qt, tq.precision); // prettier-ignore
        if (!x || !y) return "Enter both amounts";
        if (x > available(base) || y > available(quote)) return "Not enough balance";
        return hooks.create_market(base, quote, x, y, feePpm);
    };
    return (
        <Frame title="New market" ok={show ? "Show wallet" : "Create"} done={show ? "Wallet shown" : "Market created"} stay={show} disabled={asking} close={close} send={send} after={() => page.goWhenListed(base, quote, feePpm)}>
            <div className="two">
                <label className="fld"><span>Token</span><select id="m-base" value={base} disabled={!!shares || show} onChange={(e) => setBase(Number(e.target.value))}>{options}</select></label>
                <label className="fld"><span>Priced in</span><select id="m-quote" value={quote} disabled={show} onChange={(e) => setQuote(Number(e.target.value))}>{options}</select></label>
            </div>
            {!show && !asking && (
                <>
                    <div className="two">
                        <AmountField id="m-b" label="Token amount" unit="" dec={tb?.precision ?? 8} value={bt} set={setB} />
                        <AmountField id="m-q" label="Priced-in amount" unit="" dec={tq?.precision ?? 4} value={qt} set={setQ} />
                    </div>
                    <div className="sum">
                        {tb && <Max id="m-bmax" label="Available" atoms={available(base)} token={tb} unit={tokenLabel(tb, page.markets)} set={setB} />}
                        {tq && <Max id="m-qmax" label="Available" atoms={available(quote)} token={tq} unit={tokenLabel(tq, page.markets)} set={setQ} />}
                        {unread && <div><span>In wallet</span><Show /></div>}
                    </div>
                    <AmountField id="m-fee" label="Fee" unit="%" dec={2} value={fee} set={typeFee} />
                </>
            )}
            <div style={{ height: 4 }} />
        </Frame>
    ); // prettier-ignore
}

// ------------------------------------------------------------ order's time
function Expiry({ order, close, orders }: Common & { order: bigint }) {
    const page = usePage(), { hooks } = page, o = orders.find((x) => x.id === order); // prettier-ignore
    const [expires, setExpires] = useState(o?.expires == null ? "none" : "custom");
    const [at, setAt] = useState(o?.expires == null ? "" : typedStamp(o.expires));
    // The person's permission for the one cancel at that time: theirs to give with the time, and to withdraw here.
    const [then, setThen] = useState(o?.auto === "ASK" ? "ask" : "cancel");
    if (!o) return null;
    const m = page.markets.find((x) => x.id === o.market);
    return (
        <Frame title={"Expires" + (m ? " · " + pairName(m, page.markets) : "")} ok="Set" done={expires === "none" ? "Until cancelled" : then === "ask" ? "Asks at that time" : "Time set"} close={close} send={() => hooks.set_expiry(order, expiryTime(expires, at, hooks.now()), then === "cancel")}>
            <div className="fld">
                <span>Expires</span>
                <div className="kind">
                    <select id="e-expires" aria-label="Expires" value={expires} onChange={(e) => { setExpires(e.target.value); if (e.target.value === "custom" && !at) setAt(typedStamp(hooks.now() + 86400)); }}>
                        {EXPIRIES.map(([v, text]) => <option key={v} value={v}>{text}</option>)}
                    </select>
                </div>
                {expires === "custom" && (
                    <div className="inp" style={{ marginTop: 8 }}>
                        <input id="e-expat" inputMode="numeric" autoComplete="off" placeholder="YYYY-MM-DD HH:MM" aria-label="Expires at" value={at} onChange={(e) => setAt(dateTyped(e.target.value))} />
                    </div>
                )}
            </div>
            {expires !== "none" && (
                <div className="fld">
                    <span>At that time</span>
                    <div className="kind">
                        <select id="e-then" aria-label="At that time" value={then} onChange={(e) => setThen(e.target.value)}>
                            <option value="cancel">Cancel the order</option>
                            <option value="ask">Ask me</option>
                        </select>
                    </div>
                    {then === "cancel" && <div className="note" id="e-while">{WHILE_ANY_DEVICE}</div>}
                </div>
            )}
            <div style={{ height: 4 }} />
        </Frame>
    ); // prettier-ignore
}

// ----------------------------------------------------- lending order's move
/** Toward the market: at once. Away from it, or smaller, while it is lent: by notice. */
function EditLending({ order, close, orders, extras, balances }: Common & { order: bigint }) {
    const page = usePage(), { hooks } = page, o = orders.find((x) => x.id === order), m = o && page.markets.find((x) => x.id === o.market); // prettier-ignore
    const px = m ? prices(m) : null, sell = o?.side === "SELL", t = m && (sell ? m.base : m.quote); // prettier-ignore
    const [price, setPrice] = useState(o && px ? String(+px.num(o.price).toFixed(px.qp)) : "");
    const [text, setText] = useState(o && t ? fieldText(o.remaining, t.precision) : "");
    const parsed = useLive(`ep:${o?.market}:${o?.side}:${price}`, o && price ? () => hooks.parse_price(o.market, o.side, price) : null);
    if (!o || !m || !px || !t) return null;
    const label = tokenLabel(t, page.markets), offered = parseAmount(text, t.precision), g = parsed?.rests_at ?? null; // prettier-ignore
    const max = o.remaining + (balances.find((b) => b.token.id === t.id)?.spot ?? 0n);
    const away = !!g && (sell ? rank(g) > rank(o.price) : rank(g) < rank(o.price));
    const same = !!g && rank(g) === rank(o.price) && offered === o.remaining;
    const cross = !!g && (sell ? !!m.best_bid && rank(g) <= rank(m.best_bid) : !!m.best_ask && rank(g) >= rank(m.best_ask));
    const notice = (away || offered < o.remaining) && !!extras.find((x) => x.id === o.id)?.earning;
    const send = () => {
        if (!parsed || !g) return "Enter a price";
        if (!offered) return "Enter an amount";
        if (cross) return "This price would trade now";
        if (offered > max) return "Not enough balance";
        return hooks.move_lending_order(o.id, parsed.limit, sell ? offered : baseFloor(offered, g));
    };
    return (
        <Frame title={"Edit " + pairName(m, page.markets)} ok={notice ? "Give notice" : "Move"} done={notice ? "Notice given" : "Moved"} disabled={same} close={close} send={send}>
            <AmountField id="e-price" label="Price" unit={tokenLabel(m.quote, page.markets)} dec={px.qp} value={price} set={setPrice} />
            <AmountField id="e-amt" label="Amount" unit={label} dec={t.precision} value={text} set={setText} />
            <div className="sum">
                {parsed && <div><span>Rests at</span><b id="e-rests">{parsed.shown}</b></div>}
                <Max id="e-max" label="Max" atoms={max} token={t} unit={label} set={setText} />
            </div>
        </Frame>
    ); // prettier-ignore
}

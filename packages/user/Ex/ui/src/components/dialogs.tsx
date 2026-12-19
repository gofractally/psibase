// THE SHEETS over the page: deposit and withdraw, transfer, entering and
// leaving the pool, a sale of pool shares, a new market, an order's time.
// (Stage 2: a deposit or a withdrawal names Spot or the Margin account of the
// market shown, and Transfer moves between the two, where margin is open.)
import { type ReactNode, createContext, useContext, useEffect, useRef, useState } from "react";

import type { Balance, Market, MarketMargin, Open, Order, OrderId, Pocket, Quantity, Ratio, Receipt, Target, TokenInfo } from "../hooks";
import { amount as show, clean, fieldText, parseAmount, pct, shortStamp, typedStamp } from "../lib/num";
import { exitEnds, sharesWorth } from "../lib/pool";
import { baseFloor, fit, samePrice } from "../lib/price";
import { useLive } from "../lib/use";
import { type Sheet, WHILE_ANY_DEVICE, pairName, prices, tokenLabel, usePage, words } from "../view";
import { EXPIRIES, RatioBar, dateTyped, expiryTime } from "./form";

/**
 * `listed`: the person's tokens as the wallet lists them; null: the wallet has not let this app read; undefined: not said yet.
 * `open`, `marketMargin`: the parts of stage 2 open in the market shown, and that market's stage 2 side.
 */
type Common = { close: () => void; market: Market; balances: Balance[]; listed: Balance[] | null | undefined; open: Open; marketMargin: MarketMargin | null; orders: Order[] };

export function Sheets({ sheet, ...common }: { sheet: Sheet | null } & Common) {
    if (!sheet) return null;
    const key = JSON.stringify(sheet, (_k, v) => (typeof v === "bigint" ? String(v) : v));
    if (sheet.kind === "fund") return <Fund key={key} {...common} what={sheet.what} token={sheet.token} />;
    if (sheet.kind === "transfer") return <Transfer key={key} {...common} token={sheet.token} />;
    if (sheet.kind === "payback") return <PayBack key={key} {...common} />;
    if (sheet.kind === "lend") return <EditLend key={key} {...common} order={sheet.order} />;
    if (sheet.kind === "enter") return <EnterPool key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "exit") return <ExitPool key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "sell") return <SellShares key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "new") return <NewMarket key={key} {...common} shares={sheet.shares} />;
    if (sheet.kind === "expiry") return <Expiry key={key} {...common} order={sheet.order} />;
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
function Fund({ what, token, close, market, balances, open }: Common & { what: "deposit" | "withdraw"; token: number }) {
    const page = usePage(), { hooks } = page; // prettier-ignore
    const [text, setText] = useState("");
    const [side, setSide] = useState<Target>("SPOT");
    const row = balances.find((b) => b.token.id === token);
    const t = row?.token ?? [market.base, market.quote].find((x) => x.id === token);
    // The Margin account is the shown market's own: offered for its two tokens, where its margin is open.
    const here = open.margin && (token === market.base.id || token === market.quote.id);
    const deposit = what === "deposit", mg = here && side === "MARGIN"; // prettier-ignore
    const v = t ? parseAmount(text, t.precision) : 0n;
    // Out of Margin: what can leave, and why an amount cannot, is the plugin's preview.
    const out = useLive(`mvw:${market.id}:${token}:${v}`, mg && !deposit ? () => hooks.move_preview(market.id, token, "MARGIN", "WALLET", v > 0n ? v : null) : null);
    if (!t) return null;
    const label = tokenLabel(t, page.markets);
    const max = deposit ? (row?.wallet ?? null) : mg ? (out?.max ?? 0n) : (row?.spot ?? 0n);
    const send = () => {
        if (!v) return "Enter an amount";
        if (deposit) return max !== null && v > max ? "More than in your wallet" : hooks.deposit(token, v, mg ? "MARGIN" : "SPOT", mg ? market.id : null, false);
        if (!mg) return v > (max ?? 0n) ? "Not enough balance" : hooks.withdraw(token, v);
        if (!out) return null;
        return out.refused ? words(out.refused) : hooks.transfer(market.id, token, v, "MARGIN", "WALLET");
    };
    return (
        <Frame title={(deposit ? "Deposit " : "Withdraw ") + label + (mg ? " · " + pairName(market, page.markets) : "")} ok={deposit ? "Deposit" : "Withdraw"} done={deposit ? "Deposited" : "Withdrawn"} close={close} send={send}>
            {here && <Choice id="d-side" items={deposit ? [["SPOT", "To Spot"], ["MARGIN", "To Margin"]] : [["SPOT", "From Spot"], ["MARGIN", "From Margin"]]} value={side} set={setSide} />}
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
/** Between Spot and the Margin account of the market shown. What can move, and why not, is the plugin's preview. */
function Transfer({ token, close, market, balances, open, marketMargin }: Common & { token: number }) {
    const page = usePage(), { hooks } = page, px = prices(market); // prettier-ignore
    const limit = Number(1_000_000_000_000n / BigInt(marketMargin?.params.creation_margin_ppm ?? 1_250_000));
    const [text, setText] = useState("");
    const [dir, setDir] = useState<"in" | "out">("in");
    const t = balances.find((b) => b.token.id === token)?.token ?? [market.base, market.quote].find((x) => x.id === token);
    const from: Pocket = dir === "in" ? "SPOT" : "MARGIN", to: Pocket = dir === "in" ? "MARGIN" : "SPOT"; // prettier-ignore
    const v = t ? parseAmount(text, t.precision) : 0n;
    const pv = useLive(`mv:${market.id}:${token}:${from}:${v}`, () => hooks.move_preview(market.id, token, from, to, v > 0n ? v : null));
    if (!t) return null;
    const label = tokenLabel(t, page.markets);
    const send = () => {
        if (!v) return "Enter an amount";
        if (!pv) return null;
        if (pv.refused) return words(pv.refused);
        return hooks.transfer(market.id, token, v, from, to);
    };
    return (
        <Frame title={`Transfer ${label} · ${pairName(market, page.markets)}`} ok="Transfer" done="Transferred" close={close} send={send}>
            <Choice id="t-dir" items={[["in", "Spot → Margin"], ["out", "Margin → Spot"]]} value={dir} set={setDir} />
            <AmountField id="t-amt" label="Amount" unit={label} dec={t.precision} value={text} set={setText} />
            <div className="sum">
                <Max id="t-max" label="Max" atoms={pv?.max ?? 0n} token={t} unit={label} set={setText} />
                {/* (where the account owes something: what the move leaves) */}
                {open.borrow && pv && pv.ratio_after_ppm !== null && (
                    <>
                        <div id="t-r-ratio"><span>Margin ratio</span><RatioBar id="t-ratio" ratio={pv.ratio_after_ppm} limit={limit} risk={false} /></div>
                        <div><span>Liq. price</span><b id="t-line">{pv.line_after ? px.text(px.ratio(pv.line_after)) : "—"}</b></div>
                    </>
                )}
            </div>
        </Frame>
    ); // prettier-ignore
}

// ------------------------------------------------------------ edit lending
/**
 * STAGE 2, LENDING: a lend order moved or resized. Toward the market it is done at once; away from it, or smaller,
 * while it is lent, by notice: which, is the plugin's preview. The amount is in the token the order offers.
 */
function EditLend({ close, order }: Common & { order: OrderId }) {
    const page = usePage(), { hooks } = page; // prettier-ignore
    const o = (useLive(`lending:${page.user}`, () => hooks.lending(null)) ?? []).find((x) => x.id === order);
    const m = o && page.markets.find((x) => x.id === o.market);
    const [price, setPrice] = useState<string | null>(null);
    const [amt, setAmt] = useState<string | null>(null);
    const sell = o?.side === "SELL", t = m ? (sell ? m.base : m.quote) : null, px = m ? prices(m) : null; // prettier-ignore
    const priceText = price ?? (o && px && m ? String(+px.num(o.price).toFixed(Math.min(m.quote.precision, Math.max(px.decimals, 2)))) : ""), amtText = amt ?? (o && t ? fieldText(o.remaining, t.precision) : ""); // prettier-ignore
    const parsed = useLive(`pp:${o?.market}:${o?.side}:${priceText}`, o && priceText ? () => hooks.parse_price(o.market, o.side, priceText) : null) ?? null;
    // (a buy order offers the quote token: its amount in base is what that buys at the new price)
    const offered = t ? parseAmount(amtText, t.precision) : 0n, base = sell || !parsed ? offered : baseFloor(offered, parsed.rests_at); // prettier-ignore
    const same = !!o && !!parsed && samePrice(parsed.rests_at, o.price) && offered === o.remaining;
    const lp = useLive(`lpe:${order}:${parsed?.limit.quote}:${parsed?.limit.base}:${base}`, o && parsed && base > 0n && !same ? () => hooks.lend_preview(o.market, o.side, parsed.limit, base, o.id) : null);
    if (!o || !m || !t || !px) return null;
    const notice = !!lp && !lp.free, label = tokenLabel(t, page.markets); // prettier-ignore
    const send = () => {
        if (!parsed) return "Enter a price";
        if (!base) return "Enter an amount";
        if (!lp) return null;
        if (lp.refused) return words(lp.refused);
        return notice ? hooks.give_notice(o.id, { kind: "MOVE", limit: parsed.limit, amount: base, auto: false }) : hooks.move_lending_order(o.id, parsed.limit, base);
    };
    return (
        <Frame title={`Edit ${pairName(m, page.markets)}`} ok={notice ? "Give notice" : "Move"} done={notice ? "Notice given" : "Moved"} disabled={same} close={close} send={send}>
            <AmountField id="e-price" label="Price" unit={tokenLabel(m.quote, page.markets)} dec={m.quote.precision} value={priceText} set={setPrice} />
            <AmountField id="e-amt" label="Amount" unit={label} dec={t.precision} value={amtText} set={setAmt} />
            <div className="sum">
                {lp && lp.refused !== "would cross" && (
                    <div id="e-chip">
                        <span />
                        {lp.earning ? <span className="tag b" data-earning="true">● Earning</span> : <span className="tag warn" data-earning="false">▲ Not earning at this price</span>}
                    </div>
                )}
                {notice && lp.notice_ends !== null && <div id="e-r-ends"><span>Notice ends</span><b id="e-ends">{shortStamp(lp.notice_ends)}</b></div>}
            </div>
        </Frame>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- pay back
/** STAGE 2, BORROWING: collateral is sold now for what is owed, or for a part of it. The plugin's preview says what is sold and what the account is after. */
function PayBack({ close, market: m, marketMargin }: Common) {
    const page = usePage(), { hooks, settings } = page, px = prices(m); // prettier-ignore
    const [text, setText] = useState("");
    const pos = useLive(`pos:${page.user}:${m.id}`, () => hooks.position(m.id)) ?? null;
    const long = pos?.side !== "SHORT", t = long ? m.quote : m.base, owes = pos ? (long ? pos.borrowed.quote : pos.borrowed.base) : 0n; // prettier-ignore
    const v = parseAmount(text, t.precision), all = v >= owes; // prettier-ignore
    // the worst price of the sale: the pool's price, moved against the person by four times their tolerance (as a sale of shares is)
    const worst: Ratio | null = fit({ quote: m.pool.quote * BigInt(1_000_000 + (long ? -4 : 4) * settings.tolerance), base: m.pool.base * 1_000_000n }, long ? "SELL" : "BUY");
    const q = useLive(`pb:${m.id}:${all ? "all" : v}`, worst && owes > 0n && v > 0n ? () => hooks.pay_back_quote(m.id, all ? null : v, worst) : null);
    if (!worst) return null;
    const b = tokenLabel(m.base, page.markets), qn = tokenLabel(m.quote, page.markets), label = long ? qn : b, limit = Number(1_000_000_000_000n / BigInt(marketMargin?.params.creation_margin_ppm ?? 1_250_000)); // prettier-ignore
    const send = () => {
        if (!v) return "Enter an amount";
        if (!q) return owes > 0n ? null : words("nothing owed");
        if (q.refused) return words(q.refused);
        return hooks.pay_back(m.id, all ? null : v, worst);
    };
    return (
        <Frame title={`Pay back ${label} · ${pairName(m, page.markets)}`} ok="Pay back" done="Paid back" close={close} send={send}>
            <AmountField id="pb-amt" label="Amount" unit={label} dec={t.precision} value={text} set={setText} />
            <div className="sum">
                <Max id="pb-max" label="Borrowed" atoms={owes} token={t} unit={label} set={setText} />
                <div><span>{long ? "You sell" : "You pay"}</span><b id="pb-sell">{q && q.base > 0n ? (long ? `≈ ${px.base(q.base + q.fee, 6)} ${b}` : `≈ ${px.quote(q.quote + q.fee, 2)} ${qn}`) : "—"}</b></div>
                <div><span>Avg. price</span><b id="pb-avg">{q?.avg ? px.text(px.ratio(q.avg)) : "—"}</b></div>
                <div id="pb-r-ratio"><span>Margin ratio</span><RatioBar id="pb-ratio" ratio={q && !q.refused ? q.ratio_after_ppm : (pos?.ratio_ppm ?? null)} limit={limit} risk={(!q || !!q.refused) && !!pos?.at_risk} /></div>
                <div><span>Liq. price</span><b id="pb-line">{q && !q.refused ? (q.line_after ? px.text(px.ratio(q.line_after)) : "—") : pos?.line ? px.text(px.ratio(pos.line)) : "—"}</b></div>
            </div>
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
function ExitPool({ id, close, balances, market, open, marketMargin }: Common & { id: number }) {
    const page = usePage(), { hooks, settings } = page, m = page.markets.find((x) => x.id === id); // prettier-ignore
    const [text, setText] = useState("");
    if (!m) return null;
    const px = prices(m), b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets); // prettier-ignore
    const row = balances.find((x) => x.token.id === m.share_token), mine = row?.spot ?? 0n, shares = parseAmount(text, m.base.precision); // prettier-ignore
    // its part of the reserves, and of the fees kept beside them
    const w = sharesWorth(m.pool, shares), pot = sharesWorth({ base: m.pool.fee_base, quote: m.pool.fee_quote, shares: m.pool.shares }, shares); // prettier-ignore
    const out = { base: w.base + pot.base, quote: w.quote + pot.quote };
    // STAGE 2: where the exit queue is open the shares wait in it and are paid over time, at the pool's figures then:
    // what is received is about this, there is no "at least", and when it ends is an estimate from the queue as it stands.
    const queued = open.exit_queue && id === market.id;
    const ends = queued && marketMargin ? exitEnds(hooks.now(), shares, marketMargin.leaving, marketMargin.leaving_per_day) : null;
    const send = () => {
        if (!shares) return "Enter an amount";
        if (shares > mine) return "More than your shares";
        if (queued) return hooks.exit_pool(id, shares, 0n, 0n);
        return hooks.exit_pool(id, shares, least(out.base, settings.tolerance), least(out.quote, settings.tolerance));
    };
    return (
        <Frame title="Exit pool" ok="Exit" done={queued ? "Exiting" : "Exited pool"} close={close} send={send}>
            <AmountField id="x-amt" label="Shares" unit="shares" dec={m.base.precision} value={text} set={setText} />
            <div className="sum">
                <Max id="x-max" label="Your shares" atoms={mine} token={{ ...m.base, id: m.share_token }} unit="shares" set={setText} />
                <div><span>You receive</span><b id="x-out">{shares > 0n ? `${queued ? "≈ " : ""}${px.base(out.base)} ${b} + ${px.quote(out.quote)} ${q}` : "—"}</b></div>
                {queued && <div id="x-r-ends"><span>Ends</span><b id="x-ends">{ends !== null ? "≈ " + shortStamp(ends) : "—"}</b></div>}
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

// THE SHEETS over the page: deposit and withdraw, transfer, entering and
// leaving the pool, a sale of pool shares, a new market, an order's time,
// and (stage 2) a lending order's move.
import { type KeyboardEvent, type ReactNode, createContext, useContext, useEffect, useRef, useState } from "react";

import type { Balance, MarginBalance, Market, Order, OrderExtra, PoolEntry, Quantity, Ratio, Receipt, Target, TokenInfo } from "../hooks";
import { first } from "../lib/history";
import { isShortName, shortFromHandle, shortName } from "../lib/names";
import { amount as show, fieldText, marketPrice, parseAmount, pct, pow10, trim, typedStamp } from "../lib/num";
import { pairFill, sharesWorth } from "../lib/pool";
import { baseFloor, fit, rank } from "../lib/price";
import { useKept, useLive } from "../lib/use";
import { type Sheet, WHILE_ANY_DEVICE, type Within, noBalances, prices, tokenLabel, tokenShown, usePage, words } from "../view";
import { Answer, type Answered, calmly, useUnread } from "./answer";
import { Figure } from "./figure";
import { EXPIRIES, dateTyped, expiryTime } from "./form";
import { Coin, Of, Pair, Tok } from "./token";

/** `listed`: the person's tokens as the wallet lists them; null: the wallet has not let this app read; undefined: not said yet. */
type Common = { close: () => void; market: Market; balances: Balance[]; listed: Balance[] | null | undefined; marginBalances: MarginBalance[]; orders: Order[]; extras: OrderExtra[] };

export function Sheets({ sheet, ...common }: { sheet: Sheet | null } & Common) {
    if (!sheet) return null;
    const key = JSON.stringify(sheet, (_k, v) => (typeof v === "bigint" ? String(v) : v));
    if (sheet.kind === "fund") return <Fund key={key} {...common} what={sheet.what} token={sheet.token} within={sheet.within} />;
    if (sheet.kind === "transfer") return <Transfer key={key} {...common} token={sheet.token} />;
    if (sheet.kind === "enter") return <EnterPool key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "exit") return <ExitPool key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "sell") return <SellShares key={key} {...common} id={sheet.market} />;
    if (sheet.kind === "new") return <NewMarket key={key} {...common} shares={sheet.shares} amount={sheet.amount} />;
    if (sheet.kind === "expiry") return <Expiry key={key} {...common} order={sheet.order} />;
    if (sheet.kind === "edit") return <EditLending key={key} {...common} order={sheet.order} />;
    return null;
}

/**
 * An intent sent from INSIDE a sheet other than by its own button (the deposit's "Show"): what it answers is said in
 * the sheet, where the person is. A sheet is modal: the word at the foot of the page is under it and takes no press.
 */
const SheetSend = createContext<(answer: Promise<Answered | null>) => void>(() => undefined);

/**
 * The frame of a sheet. `send` gives the intent; on an applied receipt the sheet closes (`stay`: it does not; what
 * was done was a step on the way, and the sheet goes on).
 *
 * THE BUTTON IS OFF WHILE THE SHEET KNOWS IT WOULD BE REFUSED, AND THE REASON STANDS IN THE SHEET'S MESSAGE LINE
 * (`why`): nobody presses to be told. Null: the sheet knows nothing against it, and a press sends. A FIELD THAT MUST
 * BE FILLED AND IS EMPTY IS NO REFUSAL TO TELL OF: the button is off (`disabled`) and the line says nothing. What a press was
 * answered with (a refusal the sheet could not know; the wallet's answer to an ask made inside the sheet) stands in
 * the same line, before the reason, until something in the sheet is changed: in the page's own words for it, with
 * the text as it came behind "Details" (`answer.tsx`). THE SHEET STAYS OPEN with what was typed, and its button can
 * be pressed again.
 * A reason that is a reading that could not be had is the page's words for what failed the read, with that text
 * behind "Details" as a failed press has it. It stands before what a press was answered with: a press that waited
 * for that reading was answered with no more than it.
 * THE PERSON'S BALANCES COULD NOT BE READ (`NO_BALANCES`, view.ts): a sheet whose figures or whose refusals rest on
 * them has that as its reason (`useLost`), its button off, and "—" where a balance would stand (`Max`): never a
 * nought, never "Show", never a press that waits. A DEPOSIT rests on the wallet's own figure alone (`Fund`): it is
 * off only where that is not known.
 * `escape`: something inside the sheet is open that Escape closes first (true: it did, and the sheet stays).
 */
function Frame(props: {
    title: ReactNode; ok: ReactNode; done: string; why?: Answered | null; disabled?: boolean; stay?: boolean; wide?: boolean; close: () => void;
    send: () => Promise<Receipt> | string | null; children: ReactNode; after?: () => void; escape?: () => boolean;
}) {
    const page = usePage();
    const ref = useRef<HTMLDialogElement>(null);
    const [msg, setMsg] = useState<Answered>("");
    const [busy, setBusy] = useState(false);
    useEffect(() => {
        const d = ref.current;
        if (d && !d.open) d.showModal?.();
    }, []);
    const why = props.why ?? null, unread = why !== null && typeof why !== "string"; // prettier-ignore
    /** What a press was answered with, where it is what the line says. */
    const answer = msg && !unread ? msg : null;
    // (A reading that could not be had takes the place of what a press was answered with: a press answered while it
    // cannot be had was answered with no more than that (the wallet's own sentence, where the read failed between the
    // sheet's drawing and the press), and that does not come back as the line when the reading is had again.)
    useEffect(() => {
        if (unread && msg) setMsg("");
    }, [unread, msg]);
    const go = async () => {
        if (why !== null) return;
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
    const tell = (answer: Promise<Answered | null>) => void answer.then((refused) => setMsg(refused ?? ""));
    return (
        <SheetSend.Provider value={tell}>
        <dialog id="dlg" ref={ref} className={props.wide ? "wide" : undefined} onClose={props.close} onCancel={(e) => { if (props.escape?.()) e.preventDefault(); else props.close(); }}>
            <form method="dialog" onSubmit={(e) => { e.preventDefault(); void go(); }} onChange={() => setMsg("")}>
                <h3>{props.title}</h3>
                <div className="body">{props.children}</div>
                <div id="dmsg" role="status" className={answer ? (calmly(answer) ? "calm" : undefined) : why !== null ? "why" : undefined}>{answer ? <Answer answer={answer} /> : why !== null && <Answer answer={why} />}</div>
                <div className="foot">
                    <button type="button" className="ghost" value="no" onClick={props.close}>Cancel</button>
                    <button type="submit" className="primary" id="ok" disabled={busy || props.disabled || why !== null}>{props.ok}</button>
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

function AmountField(props: { id: string; label: string; unit: ReactNode; dec: number; value: string; set: (v: string) => void }) {
    return (
        <label className="fld">
            <span>{props.label}</span>
            <div className="inp">
                <Figure id={props.id} placeholder="0" value={props.value} set={props.set} places={props.dec} />
                <em>{props.unit}</em>
            </div>
        </label>
    );
}
/** A line that says how much there is; pressed, it fills the field with all of it. `atoms` null: it could not be read, and the line says no figure and takes no press. */
const Max = ({ id, label, atoms, token, unit, set }: { id: string; label: string; atoms: Quantity | null; token: TokenInfo; unit: ReactNode; set: (v: string) => void }) => (
    <div><span>{label}</span>{atoms === null ? <b id={id}>—</b> : <button type="button" className="mini" id={id} onClick={() => set(fieldText(atoms, token.precision))}>{show(atoms, token.precision, token.precision)}{unit ? <> {unit}</> : null}</button>}</div>
); // prettier-ignore
/** The sheet's reason where the person's balances could not be read (null: they were read). */
const useLost = () => noBalances(usePage().unread.balances);
const Choice = <T extends string>({ id, items, value, set }: { id: string; items: [T, string][]; value: T; set: (v: T) => void }) => (
    <div className="seg modes" id={id} style={{ marginBottom: 2 }}>
        {items.map(([v, text]) => <button type="button" key={v} data-v={v} aria-pressed={v === value} onClick={() => set(v)}>{text}</button>)}
    </div>
); // prettier-ignore
const least = (v: Quantity, tolerance: number): Quantity => (v * BigInt(1_000_000 - tolerance)) / 1_000_000n;
const min = (a: Quantity, b: Quantity): Quantity => (a < b ? a : b);

// ---------------------------------------------------- deposit and withdraw
function Fund({ what, token, within, close, market, balances, marginBalances }: Common & { what: "deposit" | "withdraw"; token: number; within?: number }) {
    const page = usePage(), { hooks, features } = page, deposit = what === "deposit"; // prettier-ignore
    const [text, setText] = useState("");
    const [side, setSide] = useState<Target>("SPOT");
    const lost = useLost();
    // A DEPOSIT RESTS ON WHAT THE WALLET HAS, not on what the exchange holds. Where the balances could not be read the
    // wallet's own list is asked for its figure, and where that says it the deposit is as on any day. Where the
    // wallet's own figure cannot be had either, it is not known: "—", and the button off with that reason. A
    // withdrawal rests on the balances themselves.
    const own = useLive(`fund-own:${page.user}`, lost && deposit ? () => hooks.wallet_tokens : null);
    const row = lost ? (deposit ? own?.find((b) => b.token.id === token) : undefined) : balances.find((b) => b.token.id === token);
    // (the token the sheet was opened for is its token for as long as it is open, whatever is read of it since)
    const opened = useRef<TokenInfo | undefined>(undefined);
    const t = row?.token ?? opened.current ?? [market.base, market.quote].find((x) => x.id === token);
    if (!t) return null;
    opened.current = t;
    // (Opened from a market's form, the token is called as that market calls it; from Balances, as Balances calls it.)
    const label = <Tok t={t} m={within === undefined ? null : page.markets.find((m) => m.id === within)} />, mg = side === "MARGIN"; // prettier-ignore
    const movable = marginBalances.find((b) => b.token.id === token)?.movable ?? 0n;
    // (what the sheet rests on could not be read; `asking`: the wallet's own list has not answered yet)
    const unknown = lost && (!deposit || own === null) ? lost : null, asking = !!lost && deposit && own === undefined; // prettier-ignore
    const max = deposit ? (row?.wallet ?? null) : mg ? movable : (row?.spot ?? 0n);
    const v = parseAmount(text, t.precision);
    // (What is in the wallet is known only where the wallet lets this app read: without it the deposit goes, and the wallet answers.)
    const why = unknown ?? (!v ? null : max !== null && v > max ? (deposit ? "More than in your wallet" : mg ? "Over the margin limit" : "Not enough balance") : null);
    const send = () => (deposit ? hooks.deposit(token, v, side, mg ? market.id : null, false) : mg ? hooks.withdraw_margin(market.id, token, v) : hooks.withdraw(token, v));
    return (
        <Frame title={<>{deposit ? "Deposit " : "Withdraw "}{label}</>} ok={deposit ? "Deposit" : "Withdraw"} done={deposit ? "Deposited" : "Withdrawn"} why={why} disabled={!v || asking} close={close} send={send}>
            {features.stage2 && <Choice id="d-side" items={deposit ? [["SPOT", "To Spot"], ["MARGIN", "To Margin"]] : [["SPOT", "From Spot"], ["MARGIN", "From Margin"]]} value={side} set={setSide} />}
            <AmountField id="d-amt" label="Amount" unit={label} dec={t.precision} value={text} set={setText} />
            <div className="sum">
                {max === null && !unknown && !asking
                    ? <div><span>In wallet</span><Show /></div>
                    : <Max id="d-max" label={deposit ? "In wallet" : mg ? "Can leave Margin" : "Available"} atoms={unknown || asking ? null : max} token={t} unit={label} set={setText} />}
            </div>
        </Frame>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- transfer
function Transfer({ token, close, market, balances, marginBalances }: Common & { token: number }) {
    const page = usePage(), { hooks } = page; // prettier-ignore
    const [text, setText] = useState("");
    const [dir, setDir] = useState<"in" | "out">("in");
    const lost = useLost();
    const row = balances.find((b) => b.token.id === token), mrow = marginBalances.find((b) => b.token.id === token); // prettier-ignore
    const t = row?.token ?? mrow?.token ?? [market.base, market.quote].find((x) => x.id === token);
    if (!t) return null;
    const label = <Tok t={t} m={market} />, max = dir === "in" ? (row?.spot ?? 0n) : (mrow?.movable ?? 0n), v = parseAmount(text, t.precision); // prettier-ignore
    const why = lost ?? (!v ? null : v > max ? (dir === "in" ? "Not enough balance" : "Over the margin limit") : null);
    const send = () => (dir === "in" ? hooks.to_margin(market.id, token, v) : hooks.to_spot(market.id, token, v));
    return (
        <Frame title={<>Transfer {label}</>} ok="Transfer" done="Transferred" why={why} disabled={!v} close={close} send={send}>
            <Choice id="t-dir" items={[["in", "Spot → Margin"], ["out", "Margin → Spot"]]} value={dir} set={setDir} />
            <AmountField id="t-amt" label="Amount" unit={label} dec={t.precision} value={text} set={setText} />
            <div className="sum"><Max id="t-max" label={dir === "in" ? "Max" : "Can move"} atoms={lost ? null : max} token={t} unit={label} set={setText} /></div>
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
    // (Between two keys the reading of what is typed now is still out: what the last one said stands until it says.)
    const nothing = !base && !quote, verdict = useKept(`pe:${id}:${nothing}`, e ? (e.refused ? words(e.refused) : "") : undefined); // prettier-ignore
    // (a reading that could not be had, as a failure is said, with what failed it behind Details; and the balances, before it)
    const unread = useUnread(`pe:${id}:${nothing}`, e);
    const lost = useLost();
    if (!m || !px) return null;
    const b = <Tok t={m.base} m={m} />, q = <Tok t={m.quote} m={m} />; // prettier-ignore
    const spot = (tid: number) => balances.find((x) => x.token.id === tid)?.spot ?? 0n;
    const converts = e ? (e.sold.base > 0n ? <>about {px.base(e.sold.base)} {b}</> : e.sold.quote > 0n ? <>about {px.quote(e.sold.quote)} {q}</> : null) : null;
    const back = e && (e.returned.base > 0n || e.returned.quote > 0n) ? <>{e.returned.base > 0n && <Of>{px.base(e.returned.base, px.bp)} {b}</Of>}{e.returned.base > 0n && e.returned.quote > 0n && " + "}{e.returned.quote > 0n && <Of>{px.quote(e.returned.quote, px.qp)} {q}</Of>}</> : null;
    const why = lost ?? (nothing ? null : (unread ?? (verdict || null)));
    // (A press between two keys waits for the reading of what is typed: it is never nothing, and it always comes: `unreadEntry`.)
    const enter = (r: PoolEntry): Promise<Receipt> => (r.refused ? Promise.resolve({ state: "REFUSED", id: null, refused: r.refused }) : hooks.enter_pool(id, base, quote, least(r.shares, settings.tolerance)));
    const send = () => (e ? enter(e) : first(hooks.pool_entry(id, base, quote)).then(enter));
    return (
        <Frame title="Enter pool" ok="Enter" done="Entered pool" why={why} disabled={nothing} close={close} send={send}>
            <AmountField id="p-base" label={tokenLabel(m.base, page.markets, m)} unit={b} dec={m.base.precision} value={bt} set={setB} />
            <div className="sum"><Max id="p-bmax" label="Available" atoms={lost ? null : spot(m.base.id)} token={m.base} unit={b} set={setB} /></div>
            <AmountField id="p-quote" label={tokenLabel(m.quote, page.markets, m)} unit={q} dec={m.quote.precision} value={qt} set={setQ} />
            <div className="sum">
                <Max id="p-qmax" label="Available" atoms={lost ? null : spot(m.quote.id)} token={m.quote} unit={q} set={setQ} />
                {converts && <div id="p-r-conv"><span>Converts</span><b id="p-conv">{converts}</b></div>}
                <div><span>You receive</span><b id="p-shares">{e && e.shares > 0n ? `${show(e.shares, m.base.precision, 6)} shares` : "—"}</b></div>
                {e && e.shares > 0n && <div><span>At least</span><b id="p-least">{show(least(e.shares, settings.tolerance), m.base.precision, 6)} shares</b></div>}
                {back && <div><span>Returned</span><b id="p-back">{back}</b></div>}
                {e && e.fee > 0n && <div><span>Fee {pct(m.fee_ppm)}</span><b id="p-fee">{e.sold.base > 0n ? <>{px.base(e.fee)} {b}</> : <>{px.quote(e.fee)} {q}</>}</b></div>}
            </div>
        </Frame>
    ); // prettier-ignore
}

// --------------------------------------------------------------- exit pool
function ExitPool({ id, close, balances }: Common & { id: number }) {
    const page = usePage(), { hooks, settings, features } = page, m = page.markets.find((x) => x.id === id); // prettier-ignore
    const [text, setText] = useState("");
    const lost = useLost();
    if (!m) return null;
    const px = prices(m), b = <Tok t={m.base} m={m} />, q = <Tok t={m.quote} m={m} />; // prettier-ignore
    const row = balances.find((x) => x.token.id === m.share_token), mine = row?.spot ?? 0n, shares = parseAmount(text, m.base.precision); // prettier-ignore
    // its part of the reserves, and of the fees kept beside them
    const w = sharesWorth(m.pool, shares), pot = sharesWorth({ base: m.pool.fee_base, quote: m.pool.fee_quote, shares: m.pool.shares }, shares); // prettier-ignore
    const out = { base: w.base + pot.base, quote: w.quote + pot.quote };
    const why = lost ?? (!shares ? null : shares > mine ? "More than your shares" : null);
    const send = () => hooks.exit_pool(id, shares, least(out.base, settings.tolerance), least(out.quote, settings.tolerance));
    return (
        <Frame title="Exit pool" ok="Exit" done={features.stage2 ? "Exiting" : "Exited pool"} why={why} disabled={!shares} close={close} send={send}>
            <AmountField id="x-amt" label="Shares" unit="shares" dec={m.base.precision} value={text} set={setText} />
            <div className="sum">
                <Max id="x-max" label="Your shares" atoms={lost ? null : mine} token={{ ...m.base, id: m.share_token }} unit="shares" set={setText} />
                <div><span>You receive</span><b id="x-out">{shares > 0n ? <><Of>{px.base(out.base)} {b}</Of> + <Of>{px.quote(out.quote)} {q}</Of></> : "—"}</b></div>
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
    // (what the reading refuses, in a person's words; a reading that could not be had, as a failure is said, with what failed it behind Details)
    const unread = useUnread(`sq:${id}:${amt === 0n}`, q);
    const verdict = useKept(`sq:${id}:${amt === 0n}`, q ? (q.refused ? words(q.refused) : "") : undefined);
    const lost = useLost();
    if (!m || !worst) return null;
    const px = prices(m), b = <Tok t={m.base} m={m} />, qn = <Tok t={m.quote} m={m} />; // prettier-ignore
    const mine = balances.find((x) => x.token.id === m.base.id)?.spot ?? 0n;
    const why = lost ?? (!amt ? null : amt > mine ? "More than your shares" : (unread ?? (verdict || null)));
    // (A press between two keys waits for the reading of what is typed.)
    const sell = (r: { refused: string | null }): Promise<Receipt> => (r.refused ? Promise.resolve({ state: "REFUSED", id: null, refused: r.refused }) : hooks.take(id, "SELL", amt, worst, 0n));
    const send = () => (q ? sell(q) : first(hooks.quote({ market: id, mode: "SPOT", side: "SELL", amount: amt, limit: worst, kind: "STANDARD", expires: null, auto: false }, 0n)).then(sell));
    return (
        <Frame title={<>Sell {b}</>} ok="Sell" done="Sold" why={why} disabled={!amt} close={close} send={send} after={() => page.go(id)}>
            <AmountField id="s-amt" label="Shares" unit="shares" dec={m.base.precision} value={text} set={setText} />
            <div className="sum">
                <Max id="s-max" label="Your shares" atoms={lost ? null : mine} token={m.base} unit="shares" set={setText} />
                <div><span>You get</span><b id="s-get">{q && q.quote > 0n ? <>≈ {px.quote(q.quote, px.qp)} {qn}</> : "—"}</b></div>
                {q && q.fee > 0n && <div><span>Fee {pct(m.fee_ppm)}</span><b>{px.base(q.fee)} shares</b></div>}
                {q && q.returned > 0n && <div><span>Returned</span><b id="s-back">{px.base(q.returned)} shares</b></div>}
            </div>
        </Frame>
    ); // prettier-ignore
}

// -------------------------------------------------------------- new market
/**
 * THE TOKEN OF A ROW of the new market's sheet, shown in full: its coin, its name, its handle written whole under it.
 * Pressed, the person's tokens are listed under it the same way, each with what there is of it, so that two tokens
 * of the same name are told apart before one is chosen. (A list of the
 * platform's own draws words only: no coin and no second line.) The entries are buttons: Tab and the arrow keys walk
 * them, Enter chooses, Escape closes the list and leaves the sheet. `other`: the wallet has not let this app read,
 * and the list ends with "Other…", which asks it.
 */
function Chooser(props: {
    id: string; label: string; tokens: TokenInfo[]; value: TokenInfo | undefined; has: (id: number) => Quantity; open: boolean; setOpen: (open: boolean) => void;
    set: (id: number) => void; fixed?: boolean; other: boolean;
}) {
    const page = usePage(), tell = useContext(SheetSend), ref = useRef<HTMLButtonElement>(null); // prettier-ignore
    const choose = (id: number) => {
        props.set(id);
        props.setOpen(false);
        ref.current?.focus();
    };
    const keys = (e: KeyboardEvent<HTMLDivElement>) => {
        const d = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
        if (!d) return;
        e.preventDefault();
        const all = [...e.currentTarget.querySelectorAll("button")], at = all.indexOf(document.activeElement as HTMLButtonElement); // prettier-ignore
        all[Math.min(all.length - 1, Math.max(0, at + d))]?.focus();
    };
    return (
        <>
            <button type="button" ref={ref} id={props.id} className="chosen" data-v={props.value?.id} aria-haspopup="listbox" aria-expanded={props.open} aria-labelledby={`${props.id}-l ${props.id}`} disabled={props.fixed} onClick={() => props.setOpen(!props.open)}>
                {props.value ? <Tok t={props.value} full /> : <span className="dim">Choose</span>}
                {!props.fixed && <span className="car" />}
            </button>
            {props.open && (
                <div className="tokens" role="listbox" id={`${props.id}-list`} aria-labelledby={`${props.id}-l`} onKeyDown={keys}>
                    {props.tokens.map((t) => (
                        <button type="button" role="option" key={t.id} data-v={t.id} aria-selected={t.id === props.value?.id} onClick={() => choose(t.id)}>
                            <Tok t={t} full /><span className="has">{show(props.has(t.id), t.precision, t.precision)}</span>
                        </button>
                    ))}
                    {props.other && <button type="button" role="option" aria-selected={false} data-v="other" onClick={() => tell(page.read())}>Other…</button>}
                </div>
            )}
        </>
    ); // prettier-ignore
}
/** The press that opened a sheet with no two tokens to list is the person's ask: the wallet is asked at once, and once. */
function AskAtOnce({ when }: { when: boolean }) {
    const page = usePage(), tell = useContext(SheetSend), asked = useRef(false); // prettier-ignore
    useEffect(() => {
        if (!when || asked.current) return;
        asked.current = true;
        tell(page.read());
    }, [when, page, tell]);
    return null;
}

/**
 * Anybody may make a market: two tokens, a fee, and the first of its pool. (Also the one sheet of a network with no
 * market yet: it needs none.) THE TOKENS ARE THE PERSON'S: what the wallet lists for them and what the exchange holds
 * for them. The first of the pool is taken from the exchange balance, and what that lacks is paid in from the wallet
 * in the same transaction (the wallet asks the person). A MARKET IS NAMED BY ITS TWO TOKENS, and its maker says what
 * each is called in it for short (`lib/names.ts`): the
 * box is filled in from the handle's own name, and what is typed in it is shaped as it is typed. The amounts of the
 * sheet are written with those names, as the market's will be. Under the two rows stands what funds it, as figures: the two amounts, the price that follows
 * from them both ways round, the fee, and the shares its maker receives (as many as the amount of the Token: the
 * exchange's rule for a pool's first shares).
 *
 * WHERE A POOL ALREADY PRICES THE PAIR (lib/pool.ts `pairFill`) the one amount follows from the other, live. Shares
 * against a token of their own pool: the amount typed last stays as typed, and the other is what the pool says it is
 * worth now. The two tokens of a market there is: the other amount is PROPOSED at that market's price while nothing
 * was typed in its field; typed over, both are the person's, and a line says how far the price they make is from
 * that market's.
 */
export function NewMarket({ shares, amount, close, balances, listed }: Pick<Common, "close" | "balances" | "listed"> & { shares?: { token: number; of: number }; amount?: string }) {
    const page = usePage(), { hooks } = page; // prettier-ignore
    // (the exchange's balances could not be read: that is not a wallet that has not let this app read, and nothing is asked of it)
    const lost = useLost();
    // (What the exchange holds first, in its order; then what only the wallet has.)
    const rows = [...balances.map((b) => listed?.find((l) => l.token.id === b.token.id) ?? b), ...(listed ?? []).filter((l) => !balances.some((b) => b.token.id === l.token.id))];
    const has = (b: Balance | undefined) => (b ? (b.wallet ?? 0n) + b.spot : 0n);
    const tokens = rows.filter((b) => b.token.listable && has(b) > 0n).map((b) => b.token);
    const pooled = (id: number) => page.markets.find((m) => m.share_token === id);
    // (A token is the person's choice once they chose. Until then: the first there is, against the first that makes a
    // market there is not yet: of shares, a token of their pool before any other; a pool's shares last.)
    const [chosenBase, setBase] = useState<number | null>(null);
    const [chosenQuote, setQuote] = useState<number | null>(null);
    // ONCE THE SHEET HAS SHOWN TWO TOKENS THEY STAY until the person changes one. What the exchange holds is known
    // before the wallet's list is: the list, when it comes, adds to what can be chosen and moves neither token,
    // typed against or not. (Met on a node, 2026-12-21: "Priced in" went to a token the list had brought, under an
    // amount typed.) A row's token is chosen anew only where the person makes the other row's token of it.
    const stood = useRef<{ base: number; quote: number } | null>(null);
    const base = chosenBase ?? shares?.token ?? stood.current?.base ?? tokens[0]?.id ?? 0;
    const of = pooled(base), others = tokens.filter((t) => t.id !== base); // prettier-ignore
    const paired = (a: number, b: number) => page.markets.some((m) => (m.base.id === a && m.quote.id === b) || (m.base.id === b && m.quote.id === a));
    const liked = [...others.filter((t) => t.id === of?.quote.id), ...others.filter((t) => t.id === of?.base.id), ...others.filter((t) => !pooled(t.id)), ...others];
    const standing = stood.current && stood.current.quote !== base ? stood.current.quote : null;
    const quote = chosenQuote ?? standing ?? (liked.find((t) => !paired(base, t.id)) ?? liked[0])?.id ?? 0;
    const [bt, setB] = useState(amount ?? "");
    const [qt, setQ] = useState("");
    const [last, setLast] = useState<"b" | "q">("b");
    // (Which of the two amounts the person typed: one that was emptied is theirs until they type in the other.)
    const [own, setOwn] = useState({ b: true, q: false });
    const [fee, setFee] = useState("0.10");
    const [open, setOpen] = useState<"b" | "q" | null>(null);
    const T = (id: number) => tokens.find((t) => t.id === id);
    const tb = T(base), tq = T(quote); // prettier-ignore
    if (tb && tq && base !== quote) stood.current = { base, quote };
    // THE SHORT NAMES: what the person typed; until they type, what the token's handle offers (a pool's shares: the two names of its pool's market).
    const [typedNames, setNames] = useState<{ b: string | null; q: string | null }>({ b: null, q: null });
    // (Never from the person's own label for a token: a market's short names are for everybody.)
    const fromHandle = (t: TokenInfo) => shortFromHandle(tokenShown(t, page.markets).handle);
    const offered = (t: TokenInfo | undefined) => {
        const of = t && pooled(t.id);
        return !t ? "" : of ? shortName((of.base_name || fromHandle(of.base)) + (of.quote_name || fromHandle(of.quote))) : fromHandle(t);
    };
    const nb = typedNames.b ?? offered(tb), nq = typedNames.q ?? offered(tq); // prettier-ignore
    /** The market to be, as far as its names go: the amounts of the sheet are written as the market will write them. */
    const within: Within | null = tb && tq ? { base: tb, quote: tq, base_name: nb, quote_name: nq } : null;
    const available = (id: number) => has(rows.find((b) => b.token.id === id));
    const feePpm = Math.round((fee === "" ? 0.1 : Number(fee)) * 1e4);
    // the fee is at most 10%: more than that is set back as it is typed
    const typeFee = (v: string) => setFee(Number(v) > 10 ? "10.00" : v);
    // THE WALLET HAS NOT LET THIS APP READ, and there are no two tokens without it: the one thing to do is to show it.
    const unread = listed === null, showWallet = unread && tokens.length < 2 && !lost; // prettier-ignore
    // (Until the wallet has answered, a sheet with no two tokens has nothing to fill in.)
    const asking = listed === undefined && tokens.length < 2;
    // (The state the sheet OPENED in: the first the wallet's list said.)
    const opened = useRef<boolean | null>(null);
    if (opened.current === null && listed !== undefined) opened.current = showWallet;

    const fill = tb && tq && base !== quote ? pairFill(base, quote, page.markets) : null;
    const typedX = tb ? parseAmount(bt, tb.precision) : 0n, typedY = tq ? parseAmount(qt, tq.precision) : 0n; // prettier-ignore
    // THE PERSON'S OWN of the two amounts: of a locked pair one, the one typed last; else each they typed. The other
    // is filled from it.
    const lock = !!fill?.lock, mineB = lock ? last === "b" : own.b, mineQ = lock ? last === "q" : own.q; // prettier-ignore
    const fillsB = !!fill && !mineB && mineQ, fillsQ = !!fill && !mineQ && mineB; // prettier-ignore
    const x = fill && fillsB ? fill.toBase(typedY) : typedX, y = fill && fillsQ ? fill.toQuote(typedX) : typedY; // prettier-ignore
    // (nothing typed in the one is nothing in the other: `fieldText` writes no figure for none)
    const btShown = fillsB && tb ? fieldText(x, tb.precision) : bt;
    const qtShown = fillsQ && tq ? fieldText(y, tq.precision) : qt;
    const typeB = (v: string) => { setB(v); setLast("b"); setOwn((o) => ({ b: true, q: o.q && qt !== "" })); }; // prettier-ignore
    const typeQ = (v: string) => { setQ(v); setLast("q"); setOwn((o) => ({ b: o.b && bt !== "", q: true })); }; // prettier-ignore
    // (All of the one, where the pair is locked to a pool: as much of it as what there is of the other covers.)
    const allB = tb ? (v: string) => typeB(fill?.lock ? fieldText(min(available(base), fill.toBase(available(quote))), tb.precision) : v) : typeB;
    const allQ = tq ? (v: string) => typeQ(fill?.lock ? fieldText(min(available(quote), fill.toQuote(available(base))), tq.precision) : v) : typeQ;
    // (Another token chosen: what the fields show is what was typed in them.)
    // (and the short name of the row is again the one its token offers)
    const pick = (k: "b" | "q", set: (id: number) => void) => (id: number) => { setB(btShown); setQ(qtShown); setNames((n) => ({ ...n, [k]: null })); set(id); }; // prettier-ignore
    // HOW FAR THE PRICE THE PERSON MAKES IS FROM THE MARKET'S THERE IS (a proposal typed over), in parts per million of that market's.
    const there = fill && !fill.lock && x > 0n && y > 0n ? fill.toQuote(x) : 0n;
    const off = there > 0n ? Number(((y - there) * 1_000_000n) / there) : null;

    const exists = page.markets.some((m) => m.fee_ppm === feePpm && ((m.base.id === base && m.quote.id === quote) || (m.base.id === quote && m.quote.id === base)));
    // (a short name or an amount not yet given: the button is off, and nothing is said of it)
    const empty = !(isShortName(nb) && isShortName(nq)) || !x || !y;
    const why = lost ? lost
        : showWallet || asking ? null
        : !tb || !tq ? "Two tokens needed"
        : base === quote ? "Pick two different tokens"
        : empty ? null
        : exists ? words("market exists")
        : x > available(base) ? `Not enough ${tokenLabel(tb, page.markets, within)}`
        : y > available(quote) ? `Not enough ${tokenLabel(tq, page.markets, within)}` : null; // prettier-ignore
    const send = () => (showWallet ? hooks.request_read() : hooks.create_market(base, quote, x, y, feePpm, { base: nb, quote: nq }));
    // (the price the two amounts make, written as a market's price line writes a price: `marketPrice`, the one function for a price's places and rounding)
    const price = (a: Quantity, b: Quantity, ta: TokenInfo, tb_: TokenInfo) => marketPrice({ pool: { base: a, quote: b }, last: null, base: ta, quote: tb_ }).text;
    const one = fill && tb && tq ? (fill.one === "base" ? { t: tb, in: tq, worth: fill.toQuote(pow10(tb.precision)) } : { t: tq, in: tb, worth: fill.toBase(pow10(tq.precision)) }) : null;
    const row = (k: "b" | "q", id: string, label: string, t: TokenInfo | undefined, value: string, type: (v: string) => void, all: (v: string) => void, set: (id: number) => void, fixedToken: boolean) => {
        const filling = !showWallet && !asking && t && open !== k;
        return (
            <div className={filling ? "mkrow named" : "mkrow"} id={`${id}-row`}>
                <span className="lbl" id={`${id}-l`}>{label}</span>
                {filling && <label className="lbl" htmlFor={`${id}-name`}>Short name</label>}
                <Chooser id={id} label={label} tokens={tokens} value={t} has={available} open={open === k} setOpen={(o) => setOpen(o ? k : null)} set={pick(k, set)} fixed={fixedToken || showWallet || asking} other={unread && !showWallet} />
                {filling && (
                    <div className="inp short"><input id={`${id}-name`} autoComplete="off" autoCapitalize="characters" spellCheck={false} value={k === "b" ? nb : nq} onChange={(e) => setNames((n) => ({ ...n, [k]: shortName(e.target.value) }))} /></div>
                )}
                {filling && (
                    <div className="fill">
                        <div className="inp amt"><Figure id={k === "b" ? "m-b" : "m-q"} aria-label={`${label} amount`} placeholder="0" value={value} set={type} places={t.precision} /><em><Tok t={t} m={within} /></em></div>
                        <div className="avail"><Max id={k === "b" ? "m-bmax" : "m-qmax"} label="Available" atoms={lost ? null : available(t.id)} token={t} unit={<Tok t={t} m={within} />} set={all} /></div>
                    </div>
                )}
            </div>
        );
    }; // prettier-ignore
    return (
        <Frame wide title="New market" ok={showWallet ? "Show wallet" : "Create"} done={showWallet ? "Wallet shown" : "Market created"} stay={showWallet} disabled={asking || (!showWallet && empty)} why={why} close={close} send={send}
            after={() => page.goWhenListed(base, quote, feePpm)} escape={() => (open ? (setOpen(null), true) : false)}>
            <AskAtOnce when={opened.current === true} />
            {row("b", "m-base", "Token", tb, btShown, typeB, allB, setBase, !!shares)}
            {row("q", "m-quote", "Priced in", tq, qtShown, typeQ, allQ, setQuote, false)}
            {!showWallet && !asking && !open && (
                <>
                    <AmountField id="m-fee" label="Fee" unit="%" dec={2} value={fee} set={typeFee} />
                    {tb && tq && base !== quote && (
                        <div className="sum" id="m-funds">
                            <div><span>Into the pool</span><b id="m-in">{show(x, tb.precision, tb.precision)} <Tok t={tb} m={within} /></b></div>
                            <div><span /><b id="m-in2">{show(y, tq.precision, tq.precision)} <Tok t={tq} m={within} /></b></div>
                            {one && <div id="m-r-now"><span>Price now</span><b id="m-now">1 <Tok t={one.t} m={within} /> = {show(one.worth, one.in.precision, one.in.precision)} <Tok t={one.in} m={within} /></b></div>}
                            <div><span>Starting price</span><b id="m-price">{x > 0n && y > 0n ? <>1 <Tok t={tb} m={within} /> = {price(x, y, tb, tq)} <Tok t={tq} m={within} /></> : "—"}</b></div>
                            {x > 0n && y > 0n && <div><span /><b id="m-price2">1 <Tok t={tq} m={within} /> = {price(y, x, tq, tb)} <Tok t={tb} m={within} /></b></div>}
                            {fill && off !== null && <div><span /><b id="m-off">{Math.abs(off) < 50 ? "Same as" : `${trim(Math.abs(off) / 1e4, 2)}% ${off > 0 ? "above" : "below"}`} <Pair m={fill.market} /></b></div>}
                            <div><span>You receive</span><b id="m-shares">{x > 0n ? <>{show(x, tb.precision, tb.precision)} <span className="tok"><i className="coin two" aria-hidden="true"><Coin t={tb} depth={1} /><Coin t={tq} depth={1} /></i><span className="nm">{tokenLabel(tb, page.markets, within)}/{tokenLabel(tq, page.markets, within)} Pool</span></span></> : "—"}</b></div>
                        </div>
                    )}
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
        <Frame title={<>Expires{m && <> · <Pair m={m} /></>}</>} ok="Set" done={expires === "none" ? "Until cancelled" : then === "ask" ? "Asks at that time" : "Time set"} close={close} send={() => hooks.set_expiry(order, expiryTime(expires, at, hooks.now()), then === "cancel")}>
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
    const g = parsed?.rests_at ?? null;
    const cross = !!g && !!m && (sell ? !!m.best_bid && rank(g) <= rank(m.best_bid) : !!m.best_ask && rank(g) >= rank(m.best_ask));
    // (A price being read between two keys: what the last reading said of it stands until this one says.)
    const priced = useKept(`ep:${order}:${!price}`, !price || parsed === null ? "" : parsed === undefined ? undefined : cross ? "This price would trade now" : "");
    const lost = useLost();
    if (!o || !m || !px || !t) return null;
    const label = <Tok t={t} m={m} />, offered = parseAmount(text, t.precision); // prettier-ignore
    const max = o.remaining + (balances.find((b) => b.token.id === t.id)?.spot ?? 0n);
    const away = !!g && (sell ? rank(g) > rank(o.price) : rank(g) < rank(o.price));
    const same = !!g && rank(g) === rank(o.price) && offered === o.remaining;
    const notice = (away || offered < o.remaining) && !!extras.find((x) => x.id === o.id)?.earning;
    // (no price, or none that is one, or no amount: the button is off, and nothing is said of it)
    const empty = !price || parsed === null || !offered;
    const why = lost ?? (empty ? null : priced || (offered > max ? "Not enough balance" : null));
    const move = (p: typeof parsed): Promise<Receipt> => (p ? hooks.move_lending_order(o.id, p.limit, sell ? offered : baseFloor(offered, p.rests_at)) : Promise.resolve({ state: "REFUSED", id: null, refused: "bad price" }));
    const send = () => (parsed !== undefined ? move(parsed) : first(hooks.parse_price(o.market, o.side, price)).then(move));
    return (
        <Frame title={<>Edit <Pair m={m} /></>} ok={notice ? "Give notice" : "Move"} done={notice ? "Notice given" : "Moved"} disabled={same || empty} why={why} close={close} send={send}>
            <AmountField id="e-price" label="Price" unit={<Tok t={m.quote} m={m} />} dec={px.qp} value={price} set={setPrice} />
            <AmountField id="e-amt" label="Amount" unit={label} dec={t.precision} value={text} set={setText} />
            <div className="sum">
                {parsed && <div><span>Rests at</span><b id="e-rests">{px.rests(parsed.shown)}</b></div>}
                <Max id="e-max" label="Max" atoms={lost ? null : max} token={t} unit={label} set={setText} />
            </div>
        </Frame>
    ); // prettier-ignore
}

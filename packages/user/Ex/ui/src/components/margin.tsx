// MARGIN: the order form of a market's margin account, the Positions tab, and their sheets (close, move, stop and
// take profit). PHASE 1 (2026-12-20): a mock-up over the dummy hooks, shown where `features.margin` is on.
//
// Every figure drawn here is lib/margin.ts's (the margin level, the free part, the liq. price, the most an order can
// be, why one would be refused). Borrowing is never a button: a buy borrows the quote token it lacks, a sell the
// base token; a trade the other way repays first. No leverage picker, no Borrow, no Lend.
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";

import type { Balance, Level, MarginBalance, MarginMarket, Market, MarketId, Mode, Order, OrderExtra, OrderInput, OrderKind, Position, Price, Ratio, Receipt, Side, Stop, StopKind, TokenId, TokenInfo } from "../hooks";
import { first } from "../lib/history";
import { type Rules, type Why, accountOf, level, liqPrice, maxMarket, maxWaiting, moved, perDay, plan, positionOf, profit, rulesOf, standing, stopKind } from "../lib/margin";
import { about, amount as shown, clean, fieldText, parseAmount, pct, stamp, typedStamp, units } from "../lib/num";
import { quoteCeil } from "../lib/price";
import { useKept, useLive } from "../lib/use";
import { type Pending, WHILE_ANY_DEVICE, WHILE_THIS_DEVICE, expiryWords, pairName, prices, stopWords, tokenLabel, usePage, words } from "../view";
import { EXPIRIES, dateTyped, expiryTime } from "./form";

import "../margin.css";

/** The sheets of the margin account of one market. */
export type MarginSheet = { kind: "close"; market: MarketId } | { kind: "stops"; market: MarketId } | { kind: "move"; market: MarketId; dir: "in" | "out"; token?: TokenId };

type OrderType = "limit" | "market" | "stop";
const MAX_ORDERS = 256;
const asked = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
/** (`?v=2`: the other of the two ways a limit that cannot wait is answered; the owner chooses.) */
const VARIANT = asked.get("v") === "2" ? 2 : 1;
const key = (v: unknown) => JSON.stringify(v, (_k, x) => (typeof x === "bigint" ? x.toString() + "n" : x));

// ------------------------------------------------------------ words, figures
/** A margin level for reading, never rounded up: 1.249 is not 1.25. */
const times = (lv: number) => (isFinite(lv) ? (Math.floor(lv * 100 + 1e-6) / 100).toFixed(2) + "x" : "—");
/** A worked-out amount for reading, cut and never rounded up (a most that is said is one that can be typed). */
const upTo = (v: number, most: number) => {
    const size = Math.abs(v), d = Math.max(0, Math.min(most, size > 0 && isFinite(size) ? 3 - Math.floor(Math.log10(size)) : 0)), k = 10 ** d; // prettier-ignore
    return about(Math.floor(v * k * (1 + 1e-12)) / k, d);
};
/** Why an order would be refused, in a trader's words: the button's own while it is off. */
const whyWords = (why: Why, r: Rules, token: string, places: number): string =>
    why.kind === "level" ? `Margin level would be ${times(why.after)}: ${times(r.needed)} needed`
    : why.kind === "borrow" ? `A waiting order can borrow up to ${upTo(why.most, places)} ${token}`
    : why.most > 0 ? `A waiting order can use up to ${upTo(why.most, places)} ${token}`
    : `No free ${token} for a waiting order`; // prettier-ignore
const STOP_SET: Record<StopKind, string> = { STOP: "Stop loss set", TAKE_PROFIT: "Take profit set" };

/** THE MARGIN LEVEL as a small bar, from 1x to 2x and over, with a mark at what is needed (1.25x). */
export function LevelBar({ level: lv, rules, id }: { level: number; rules: Rules; id?: string }) {
    const at = (v: number) => Math.max(0, Math.min(100, (v - 1) * 100)), st = standing(lv, rules); // prettier-ignore
    return (
        <span className={"lvl " + st} id={id} data-standing={st}>
            <span className="lb" aria-hidden="true"><i style={{ width: (isFinite(lv) ? at(lv) : 0) + "%" }} /><u style={{ left: at(rules.needed) + "%" }} /></span>
            <b>{times(lv)}</b>
        </span>
    ); // prettier-ignore
}
/** How the account stands, where it is not well: marked calmly, with a shape beside the colour. */
const StandingTag = ({ lv, rules }: { lv: number; rules: Rules }) => {
    const st = standing(lv, rules);
    return st === "near" ? <span className="tag warn" data-near>▲ Near liq. price</span> : st === "under" ? <span className="tag wait" data-under>Under {times(rules.needed)}</span> : null;
};
const Rate = ({ ppm }: { ppm: number }) => <>{pct(ppm)} a year</>;

/** What the margin account of a market is, from the queries the page holds open. */
function useAccount(id: MarketId) {
    const page = usePage(), { hooks } = page, who = page.user ?? "", m = page.markets.find((x) => x.id === id); // prettier-ignore
    const held = useLive(`mg-held:${who}:${id}`, page.user ? () => hooks.margin_balances(id) : null) ?? [];
    const positions = useLive(`mg-pos:${who}`, page.user ? () => hooks.open_positions : null) ?? [];
    const mm = useLive(`mg-mkt:${id}`, () => hooks.margin_market(id)) ?? null;
    const position = positions.find((p) => p.market === id);
    return { m, held, position, mm, rules: rulesOf(mm), acct: m ? accountOf(m, held, position) : null };
}

// ------------------------------------------------------------------ the form
export function MarginForm(props: {
    market: Market; book: Level[]; marginBalances: MarginBalance[]; positions: Position[]; margin: MarginMarket | null; orders: Order[]; extras: OrderExtra[];
    setMode: (m: Mode) => void;
    /** A price picked in the book. */
    picked: { price: Price; n: number } | null;
    onPending: (p: Pending | null, key: number) => void;
    onPlaced: (rested: boolean) => void;
    open: (sheet: MarginSheet) => void;
}) {
    const { market, book } = props;
    const page = usePage(), { hooks, settings } = page, px = prices(market); // prettier-ignore
    const base = tokenLabel(market.base, page.markets), quote = tokenLabel(market.quote, page.markets); // prettier-ignore
    const [side, setSide] = useState<Side>(asked.get("side") === "sell" ? "SELL" : "BUY");
    const [type, setType] = useState<OrderType>(() => (["limit", "market", "stop"] as const).find((t) => t === asked.get("type")) ?? "limit");
    const [price, setPrice] = useState(() => clean(asked.get("price") ?? "", px.typed));
    const [amountText, setAmount] = useState(() => clean(asked.get("amount") ?? "", px.bp));
    const [total, setTotal] = useState("");
    const [worst, setWorst] = useState("");
    const [worstTyped, setWorstTyped] = useState(false);
    const [whole, setWhole] = useState(false);
    const [kind, setKind] = useState<OrderKind>("STANDARD");
    const [info, setInfo] = useState(false);
    /** (An amount the address gave has its total once the price is known.) */
    const given = useRef(amountText !== "");
    const [expires, setExpires] = useState(settings.default_expiry === null ? "none" : String(settings.default_expiry));
    const [expAt, setExpAt] = useState("");
    const [msg, setMsg] = useState("");
    const [busy, setBusy] = useState(false);
    const nextKey = useRef(1);
    const buy = side === "BUY", tol = settings.tolerance / 1e6, fee = (2 * market.fee_ppm) / 1e6; // prettier-ignore

    // ---- the account, by lib/margin.ts
    const rules = rulesOf(props.margin), P = px.pool || px.last; // prettier-ignore
    const position = props.positions.find((p) => p.market === market.id);
    const acct = accountOf(market, props.marginBalances, position);
    const lv = level(acct, P), liq = liqPrice(acct, rules), st = standing(lv, rules); // prettier-ignore
    const mine = (s: Side) => props.orders.filter((o) => o.market === market.id && o.side === s && props.extras.find((e) => e.id === o.id)?.mode === "MARGIN");
    const pos = positionOf(acct, units(mine("SELL").reduce((t, o) => t + o.remaining, 0n), px.bp), P);
    const nothing = acct.base + acct.quote + acct.debtBase + acct.debtQuote <= 0;

    const bestOf = (s: Side) => book.find((l) => l.side === s)?.price ?? null;
    const bestNumber = (s: Side) => { const p = bestOf(s); return p ? px.num(p) : 0; }; // prettier-ignore
    const priceField = (v: number) => (v ? String(+v.toFixed(Math.max(px.decimals, 2))) : "");
    const totalField = (v: number) => (v ? String(+v.toFixed(Math.min(px.qp, Math.max(px.decimals, 2)))) : "");
    /** The person has typed a price (or the address gave one): it is theirs, and is not replaced. */
    const typed = useRef(price !== "");

    const known = book.length > 0;
    const shown1 = useRef(market.id);
    useEffect(() => {
        if (shown1.current === market.id) return;
        shown1.current = market.id;
        typed.current = false;
        setAmount(""); setTotal(""); setMsg(""); setWorstTyped(false); // prettier-ignore
    }, [market.id]);
    useEffect(() => {
        if (typed.current || type === "stop") return;
        const p = bestOf(buy ? "BUY" : "SELL");
        setPrice(p ? priceField(px.num(p)) : priceField(px.last));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [market.id, known, buy, type === "stop"]);
    useEffect(() => {
        if (!props.picked) return;
        const v = px.num(props.picked.price);
        if (type === "market") setType("limit");
        typed.current = true;
        setPrice(priceField(v));
        const a = Number(amountText) || 0;
        if (a) setTotal(totalField(a * v));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [props.picked?.n]);

    // ---- what was typed, as the plugin reads it
    const amount = parseAmount(amountText, px.bp);
    const parsed = useLive(`mg-pp:${market.id}:${side}:${price}`, type !== "market" && price ? () => hooks.parse_price(market.id, side, price) : null);
    const trigger = type === "stop" ? Number(price) || 0 : 0;
    // a market order's worst price: from what is offered now; a stop's: from its trigger. Unless the person typed one.
    const autoWorst = useMemo(() => {
        const ref = type === "stop" ? trigger : bestNumber(buy ? "SELL" : "BUY") || px.last;
        return priceField(ref * (buy ? 1 + tol : 1 - tol));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [book, buy, px.last, tol, type, trigger]);
    const worstShown = worstTyped ? worst : autoWorst, worstText = worstShown || autoWorst; // prettier-ignore
    const worstParsed = useLive(`mg-pw:${market.id}:${side}:${worstText}`, type !== "limit" && worstText ? () => hooks.parse_price(market.id, side, worstText) : null);

    const limit: Ratio | null = type === "limit" ? (parsed?.limit ?? null) : (worstParsed?.limit ?? null);
    const expiry = () => expiryTime(expires, expAt, hooks.now());
    const order: OrderInput | null = limit && type !== "stop" ? { market: market.id, mode: "MARGIN", side, amount, limit, kind: type === "market" ? "STANDARD" : kind, expires: null, auto: true } : null;
    const atLeast = type === "market" ? (whole ? amount : 0n) : null;
    const q = useLive(`mg-q:${key(order)}:${atLeast}`, order ? () => hooks.quote(order, atLeast) : null);

    // ---- what the order would do to the account
    const reading = (does: NonNullable<typeof q>) => {
        const traded = does.base > 0n ? { base: units(does.base, px.bp), quote: units(does.quote, px.qp), fee: units(does.fee, buy ? px.qp : px.bp) } : null;
        const waits = does.rests > 0n && does.rests_at ? { base: units(does.rests, px.bp), quote: units(quoteCeil(does.rests, does.rests_at), px.qp) } : null;
        return plan(acct, side, traded, waits, does.rests_at ? px.num(does.rests_at) : 0, P, rules);
    };
    const does = q && amount > 0n ? reading(q) : null;

    // ---- the fields
    const refPrice = () => (type === "market" ? bestNumber(buy ? "SELL" : "BUY") || px.last : Number(price) || 0);
    const typePrice = (text: string) => {
        const v = clean(text, px.typed);
        typed.current = true;
        setPrice(v); setMsg(""); // prettier-ignore
        const a = Number(amountText) || 0;
        if (a && type !== "stop") setTotal(totalField(a * (Number(v) || 0)));
    };
    const typeAmount = (text: string) => {
        const v = clean(text, px.bp);
        setAmount(v); setMsg(""); // prettier-ignore
        setTotal(totalField((Number(v) || 0) * refPrice()));
    };
    const typeTotal = (text: string) => {
        const v = clean(text, px.qp), p = refPrice(); // prettier-ignore
        setTotal(v); setMsg(""); // prettier-ignore
        setAmount(p ? fieldText(parseAmount(String(((Number(v) || 0) / p).toFixed(Math.min(px.bp, 8))), px.bp), px.bp) : "");
    };

    /**
     * THE MOST OF THE TAB. Market: up to the level needed AFTER the trade, at the worst price. A limit that waits: what
     * the account backs alone (one that would trade now: no more than either). Stop: the position, or what the
     * account holds to sell.
     */
    const typedPrice = Number(price) || 0;
    const crosses = type === "limit" && typedPrice > 0 && (buy ? typedPrice >= Math.min(bestNumber("SELL") || Infinity, P) : typedPrice <= Math.max(bestNumber("BUY"), P));
    const most =
        type === "stop" ? (buy ? (pos?.side === "SHORT" ? pos.size : 0) : acct.base / (1 + fee))
        : type === "market" ? maxMarket(acct, side, Number(worstText) || refPrice(), fee, P, rules)
        : crosses ? Math.min(maxWaiting(acct, side, typedPrice, P, rules), maxMarket(acct, side, typedPrice, fee, P, rules))
        : maxWaiting(acct, side, typedPrice, P, rules); // prettier-ignore
    const places = Math.min(px.bp, 8);
    const part = (of: number) => Math.floor(most * (of / 100) * (1 - 2e-6) * 10 ** places) / 10 ** places;
    const fill = (of: number) => {
        if (!page.user) return;
        const v = part(of);
        setAmount(v ? v.toFixed(places).replace(/\.?0+$/, "") : "");
        setTotal(totalField(v * refPrice()));
        setMsg("");
    };
    useEffect(() => {
        if (!given.current || !known || type === "stop") return;
        given.current = false;
        setTotal(totalField((Number(amountText) || 0) * refPrice()));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [known, price]);
    // (`?amount=max`: the address presses Max once the account and the book are known)
    const wantMax = useRef(asked.get("amount") === "max");
    useEffect(() => {
        if (!wantMax.current || !known || nothing || !(most > 0)) return;
        wantMax.current = false;
        fill(100);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [known, nothing, most > 0]);

    /** (Back from the Stop tab the price is the market's again, not the trigger typed there.) */
    const leaveStop = (to: "limit" | "market") => {
        if (type === "stop") typed.current = false;
        setType(to);
        setMsg("");
        setWorstTyped(false);
    };
    /** A limit that cannot wait because it would take the collateral itself: sent when the price is reached instead, as a take profit. */
    const toTakeProfit = () => {
        setType("stop");
        setWorstTyped(false);
        setMsg("");
        // (a price on the other side of the market would be a stop loss: the person types the take profit's own)
        if (typedPrice && stopKind(side, typedPrice, P) !== "TAKE_PROFIT") setPrice("");
    };

    // ---- the button, and why not
    const paid = buy ? market.quote : market.base, paidName = buy ? quote : base; // prettier-ignore
    const priceText = type === "market" ? worstText : price, noPrice = type === "market" ? "Enter a worst price" : "Enter a price"; // prettier-ignore
    const read = type === "market" ? worstParsed : parsed;
    const whyNot = (does: NonNullable<typeof q>): string | null => {
        if (type === "limit" && amount > 0n && does.minimum > 0n && amount < does.minimum) return `Minimum ${px.base(does.minimum)} ${base} at this price`;
        if (type === "market" && does.refused === "order too small") return `Minimum ${buy ? px.quote(does.least_take) + " " + quote : px.base(does.least_take) + " " + base}`;
        const why = amount > 0n ? reading(does).why : null;
        if (why) return whyWords(why, rules, paidName, paid.precision);
        return does.refused && does.refused !== "over the margin limit" ? words(does.refused === "filled too little" ? "nothing done" : does.refused) : null;
    };
    const says = read === undefined ? undefined : read === null ? noPrice : type === "stop" ? (worstParsed === null ? "Enter a worst price" : null) : !q ? undefined : whyNot(q);
    const verdict = useKept(`${page.user}:${market.id}:${side}:${type}:${kind}:${amount === 0n}`, says);
    const empty = amount === 0n || !priceText;
    const full = type === "limit" && props.orders.length >= MAX_ORDERS;
    const cannotWait = type === "limit" && !!does?.why && does.why.kind === "free" && does.step.borrows <= 0;
    const stopIs = type === "stop" && trigger > 0 ? stopKind(side, trigger, P) : null;
    let goText = (buy ? "Buy " : "Sell ") + base, goClass = buy ? "" : "s", action: "trade" | "signin" | "add" | "offer" = "trade"; // prettier-ignore
    if (!page.user) [goText, goClass, action] = ["Sign in", "n", "signin"];
    else if (nothing) [goText, goClass, action] = ["Add collateral", "n", "add"];
    else if (type === "stop") [goText, goClass] = [stopIs === "STOP" ? "Set stop loss" : stopIs === "TAKE_PROFIT" ? "Set take profit" : "Set stop", "n"];
    else if (full) goText = "Order limit reached";
    else if (VARIANT === 1 && cannotWait && !empty) [goText, goClass, action] = [`Send when the price reaches ${px.text(typedPrice)}`, "n offer", "offer"];
    const trade = action === "trade";
    const why = trade && !empty ? (verdict ?? null) : null;
    if (why) [goText, goClass] = [why, goClass + " why"];

    const place = async (): Promise<string | null> => {
        const priced = read ?? (await first(hooks.parse_price(market.id, side, priceText)));
        if (!priced) return noPrice;
        if (type === "stop") {
            const worstPrice = worstParsed ?? (await first(hooks.parse_price(market.id, side, worstText)));
            if (!worstPrice) return "Enter a worst price";
            const is = stopKind(side, trigger, P);
            const refused = await page.act(hooks.place_stop({ market: market.id, side, trigger: priced.limit, amount, worst_price: worstPrice.limit, at_least: 0n, auto: true, mode: "MARGIN", kind: is }), STOP_SET[is]);
            if (refused) return refused;
            setAmount(""); setTotal(""); props.onPlaced(true); // prettier-ignore
            return null;
        }
        const sent: OrderInput = order ?? { market: market.id, mode: "MARGIN", side, amount, limit: priced.limit, kind: type === "market" ? "STANDARD" : kind, expires: null, auto: true };
        const reads = (order && q) || (await first(hooks.quote(sent, atLeast)));
        const no = whyNot(reads);
        if (no) return no;
        const rests = reads.rests > 0n && reads.rests_at ? { price: reads.rests_at, base: reads.rests } : null;
        const pendingKey = nextKey.current++;
        if (rests) props.onPending({ key: pendingKey, market: market.id, side, ...rests }, pendingKey);
        const done = reads.base > 0n ? `${buy ? "Bought" : "Sold"} ${px.base(reads.base)} ${base}` : "Order placed";
        // (Market: what fits is filled and the rest returned; nothing of it waits.)
        const refused = await page.act(type === "market" ? hooks.take(market.id, side, amount, sent.limit, atLeast ?? 0n, "MARGIN") : hooks.place_limit({ ...sent, expires: expiry() }), done);
        if (rests) props.onPending(null, pendingKey);
        if (refused) return refused;
        setAmount(""); setTotal(""); setWorstTyped(false); // prettier-ignore
        props.onPlaced(!!rests);
        return null;
    };
    const submit = async () => {
        if (action === "signin") return hooks.sign_in();
        if (action === "add") return props.open({ kind: "move", market: market.id, dir: "in", token: market.quote.id });
        if (action === "offer") return toTakeProfit();
        if (empty) return;
        setMsg("");
        setBusy(true);
        const refused = await place();
        setBusy(false);
        if (refused) setMsg(refused);
    };

    // ---- the lines under the fields
    const rate = buy ? props.margin?.rate.quote : props.margin?.rate.base;
    const got = buy ? market.base : market.quote, gotName = buy ? base : quote; // prettier-ignore
    const coin = (v: number, t: TokenInfo, name: string) => `${about(v, t.precision)} ${name}`;
    const collateralText = [acct.base > 0 ? coin(acct.base, market.base, base) : "", acct.quote > 0 ? coin(acct.quote, market.quote, quote) : ""].filter(Boolean).join(" · ") || "—";
    const restsQuote = q?.rests_at && q.rests > 0n ? quoteCeil(q.rests, q.rests_at) : 0n;
    const sum = q ? (buy ? q.quote + q.fee + restsQuote : q.quote + restsQuote) : 0n;
    const feeText = q && q.fee > 0n ? (buy ? px.quote(q.fee, px.qp) + " " + quote : px.base(q.fee, px.bp) + " " + base) : null;
    // (v2: the account holds more of what the order pays with than can wait; the rest is sold at a price by a take profit)
    const moreAtAPrice = VARIANT === 2 && type === "limit" && !crosses && isFinite(lv) && acct[buy ? "quote" : "base"] > most * (buy ? typedPrice : 1) * 1.001;
    return (
        <section className="panel" id="form" data-mode="margin">
            <div className="seg modes" id="modes">
                <button aria-pressed={false} onClick={() => props.setMode("SPOT")}>Spot</button>
                <button aria-pressed={true}>Margin</button>
            </div>
            <div className="mhead" id="mhead" data-standing={st}>
                {(st === "near" || st === "under") && <div className="mwarn"><StandingTag lv={lv} rules={rules} /></div>}
                {st !== "none" && <div><span>Margin level</span><LevelBar level={lv} rules={rules} id="mlevel" /></div>}
                {liq !== null && <div><span>Liq. price</span><b id="mliqnow" className={st === "near" ? "warnink" : ""}>≈ {px.text(liq)}</b></div>}
                <div><span>Collateral</span><span className="mcoll"><b id="mcoll">{page.user ? collateralText : "—"}</b>{page.user && <button className="mini" id="mmove" onClick={() => props.open({ kind: "move", market: market.id, dir: "in" })}>Move</button>}</span></div>
            </div>
            <div className="sides">
                <button className="b" aria-pressed={buy} onClick={() => { setSide("BUY"); setMsg(""); setWorstTyped(false); }}>Buy</button>
                <button className="s" aria-pressed={!buy} onClick={() => { setSide("SELL"); setMsg(""); setWorstTyped(false); }}>Sell</button>
            </div>
            <div className="types">
                <button aria-pressed={type === "limit"} onClick={() => leaveStop("limit")}>Limit</button>
                <button aria-pressed={type === "market"} onClick={() => leaveStop("market")}>Market</button>
                <button aria-pressed={type === "stop"} onClick={() => { setType("stop"); setMsg(""); setWorstTyped(false); typed.current = true; setPrice(""); }}>Stop</button>
            </div>
            {type !== "market" && (
                <label className="fld" id="f-price">
                    <span id="l-price">{type === "stop" ? "When the price reaches" : "Price"}</span>
                    <div className="inp"><input id="price" inputMode="decimal" autoComplete="off" placeholder="0" value={price} onChange={(e) => typePrice(e.target.value)} /><em>{quote}</em></div>
                </label>
            )}
            <label className="fld">
                {/* (the most of the tab stands by the field it is typed in: what Max fills in) */}
                <span className="lrow"><span>Amount</span><span>{type === "stop" ? (buy ? "Position" : "To sell") : "Max"} <b id="mmax">{page.user && most > 0 ? coin(part(100), market.base, base) : "—"}</b></span></span>
                <div className="inp"><input id="amount" inputMode="decimal" autoComplete="off" placeholder="0" value={amountText} onChange={(e) => typeAmount(e.target.value)} /><em>{base}</em></div>
            </label>
            <div className="pct">
                {[25, 50, 75, 100].map((p) => <button key={p} data-pct={p} onClick={() => fill(p)}>{p === 100 ? "Max" : p + "%"}</button>)}
            </div>
            {moreAtAPrice && (
                <div className="tpline" id="tpline"><span>{buy ? "Buy" : "Sell"} the rest at a price</span><button className="mini" id="totp" onClick={toTakeProfit}>Take profit</button></div>
            )}
            {type !== "stop" && (
                <label className="fld" id="f-total">
                    <span>Total</span>
                    <div className="inp"><input id="total" inputMode="decimal" autoComplete="off" placeholder="0" value={total} onChange={(e) => typeTotal(e.target.value)} /><em>{quote}</em></div>
                </label>
            )}
            {/* THE ADVANCED CONTROLS of the margin form (order kind without Lend, Expires; worst price, all or nothing): they go inside the form's advanced fold when it lands. */}
            {type === "limit" && (
                <div className="fld" id="f-kind">
                    <span>Order</span>
                    <div className="kind">
                        <select id="kind" aria-label="Order" value={kind} onChange={(e) => { setKind(e.target.value as OrderKind); setMsg(""); }}>
                            <option value="STANDARD">Standard</option>
                            <option value="POST_ONLY">Post only</option>
                        </select>
                        <button className="info" id="kindinfo" aria-label="About these" aria-expanded={info} onClick={() => setInfo(!info)} onBlur={() => setInfo(false)}>i</button>
                        {info && (
                            <div id="kindpop" role="note">
                                <div><b>Standard</b><span>Trades what it can now; the rest waits.</span></div>
                                <div><b>Post only</b><span>Only waits. Not placed if it would trade now.</span></div>
                            </div>
                        )}
                    </div>
                </div>
            )}
            {type !== "limit" && (
                <label className="fld" id="f-worst">
                    <span>Worst price</span>
                    <div className="inp"><input id="worst" inputMode="decimal" autoComplete="off" placeholder="0" value={worstShown} onChange={(e) => { setWorst(clean(e.target.value, px.typed)); setWorstTyped(true); setMsg(""); }} /><em>{quote}</em></div>
                </label>
            )}
            {type === "market" && (
                <label className="check" id="f-whole">
                    <input id="whole" type="checkbox" checked={whole} onChange={(e) => { setWhole(e.target.checked); setMsg(""); }} />
                    <span>All or nothing</span>
                </label>
            )}
            {type === "limit" && (
                <div className="fld" id="f-exp">
                    <span>Expires</span>
                    <div className="kind">
                        <select id="expires" aria-label="Expires" value={expires} onChange={(e) => { setExpires(e.target.value); if (e.target.value === "custom" && !expAt) setExpAt(typedStamp(hooks.now() + 86400)); }}>
                            {EXPIRIES.map(([v, text]) => <option key={v} value={v}>{text}</option>)}
                        </select>
                    </div>
                    {expires === "custom" && (
                        <div className="inp" id="f-expat" style={{ marginTop: 8 }}>
                            <input id="expat" inputMode="numeric" autoComplete="off" placeholder="YYYY-MM-DD HH:MM" aria-label="Expires at" value={expAt} onChange={(e) => setExpAt(dateTyped(e.target.value))} onBlur={() => setExpAt(typedStamp(expiry() ?? hooks.now() + 86400))} />
                        </div>
                    )}
                </div>
            )}
            <div className="sum" id="mlines">
                {type === "limit" && expires !== "none" && expiry() !== null && <div className="note" id="exp-does">{expiryWords("ARMED", stamp(expiry() ?? 0)).says} {WHILE_ANY_DEVICE}</div>}
                {type === "stop" && parsed && <div className="note" id="stop-does">{stopWords(!buy, "ARMED", true, px.text(px.ratio(parsed.limit)))?.says} {WHILE_THIS_DEVICE}</div>}
                {type !== "stop" && (
                    <>
                        {does && does.step.repays > 0 && <div id="r-repay"><span>Repays</span><b id="repays">{coin(does.step.repays, got, gotName)} of your loan</b></div>}
                        {(!does || does.step.borrows > 0 || does.step.repays <= 0) && (
                            <div id="r-borrow"><span>Borrows</span><b id="borrows">{does ? <>{coin(does.step.borrows, paid, paidName)}{does.step.borrows > 0 && rate !== undefined && <> · <Rate ppm={rate} /></>}</> : "—"}</b></div>
                        )}
                        {/* (an order that is offered another way leaves the account as it is; one that would be refused has no liq. price to say) */}
                        <div id="r-after"><span>Margin level after</span>{does && action !== "offer" ? <LevelBar level={does.level} rules={rules} id="mafter" /> : <b>—</b>}</div>
                        <div id="r-liq"><span>Liq. price</span><b id="mliq">{does?.liq && !does.why ? "≈ " + px.text(does.liq) : "—"}</b></div>
                        {type === "limit" && q && q.base > 0n && <div id="r-fills"><span>Fills to</span><b id="fills">{px.text(typedPrice)}</b></div>}
                        {type === "limit" && parsed && (!q || q.rests > 0n || amount === 0n) && <div id="r-rests"><span>Rests at</span><b id="rests" className="rest">{parsed.shown}</b></div>}
                        {type === "market" && <div id="r-avg"><span>Avg. price</span><b id="avg">{q && q.base > 0n ? px.text(px.ratio(q)) : "—"}</b></div>}
                        <div id="r-est"><span id="l-est">{buy ? "You pay" : "You get"}</span><b id="est">{amount && q && sum > 0n ? (type === "market" ? "≈ " : "") + px.quote(sum, px.qp) + " " + quote : "—"}</b></div>
                        {feeText && <div id="r-fee"><span id="l-fee">Fee {pct(market.fee_ppm)}</span><b id="fee">{feeText}</b></div>}
                    </>
                )}
            </div>
            <button id="go" className={goClass} disabled={busy || (action === "trade" && (full || empty || why !== null))} onClick={() => void submit()}>{goText}</button>
            <div id="msg" role="status">{msg}</div>
        </section>
    ); // prettier-ignore
}

// ------------------------------------------------------------- positions
const BoxIcon = () => <svg viewBox="0 0 48 48" fill="none" stroke="currentColor" strokeWidth="2"><rect x="8" y="12" width="32" height="26" rx="3" /><path d="M8 20h32M19 27h10" /></svg>; // prettier-ignore

/** A row for each market in which the person owes: what the position is, how it stands, and what can be done about it. */
export function MarginPositions(props: { positions: Position[]; orders: Order[]; extras: OrderExtra[]; stops: Stop[]; open: (sheet: MarginSheet) => void }) {
    if (!props.positions.length) return <div className="empty" id="nopos"><BoxIcon />No open position</div>;
    return <div id="positions">{props.positions.map((p) => <PositionRow key={p.market} {...props} position={p} />)}</div>; // prettier-ignore
}
const armed = (stops: Stop[], market: MarketId) => stops.filter((s) => s.market === market && s.mode === "MARGIN" && (s.state === "ARMED" || s.state === "ASK"));

function PositionRow({ position, orders, extras, stops, open }: { position: Position; orders: Order[]; extras: OrderExtra[]; stops: Stop[]; open: (sheet: MarginSheet) => void }) {
    const page = usePage(), id = position.market, { m, mm, rules, acct } = useAccount(id); // prettier-ignore
    if (!m || !acct) return null;
    const px = prices(m), b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets), P = px.pool || px.last; // prettier-ignore
    const waiting = orders.filter((o) => o.market === id && extras.find((e) => e.id === o.id)?.mode === "MARGIN");
    const pos = positionOf(acct, units(waiting.filter((o) => o.side === "SELL").reduce((t, o) => t + o.remaining, 0n), px.bp), P);
    if (!pos) return null;
    const long = pos.side === "LONG", lv = level(acct, P), liq = liqPrice(acct, rules), st = standing(lv, rules); // prettier-ignore
    const entry = position.entry ? px.ratio(position.entry) : null;
    const pl = entry && pos.size > 0 ? profit(pos.side, pos.size, entry, P) : null;
    const rate = mm ? (long ? mm.rate.quote : mm.rate.base) : null;
    const set = armed(stops, id), sl = set.find((s) => s.kind !== "TAKE_PROFIT"), tp = set.find((s) => s.kind === "TAKE_PROFIT"); // prettier-ignore
    // (what is over 1.25x by less than can be said is not offered)
    const canTake = lv > rules.needed + 0.0005;
    const signed = (v: number) => (v < 0 ? "−" : "+") + about(Math.abs(v), m.quote.precision, 2);
    return (
        <article className="pos" data-pos={id} data-standing={st} data-side={pos.side}>
            <header>
                <b className="pm">{pairName(m, page.markets)}</b>
                <span className={"tag " + (long ? "b" : "s")} data-dir>{long ? "Long" : "Short"}</span>
                <span className="psize" data-size>{about(pos.size, m.base.precision)} {b}</span>
                {waiting.length > 0 && <span className="tag wait" data-waiting>{waiting.length === 1 ? "1 waiting order" : waiting.length + " waiting orders"}</span>}
                <span className="sp" />
                <span className="ppl"><small>Profit / loss</small><b data-pl className={pl === null ? "" : pl < 0 ? "down" : "up"}>{pl === null || !entry ? "—" : <>{pl < 0 ? "▼ " : "▲ "}{signed(pl)} {q} <i>{pl < 0 ? "−" : "+"}{Math.abs((pl / (entry * pos.size)) * 100).toFixed(2)}%</i></>}</b></span>
            </header>
            <div className="plevel"><span>Margin level</span><LevelBar level={lv} rules={rules} /><StandingTag lv={lv} rules={rules} /></div>
            <div className="pgrid">
                <div className="stat"><small>Entry price</small><b data-entry>{entry ? px.text(entry) : "—"}</b></div>
                <div className="stat"><small>Price</small><b>{px.text(P)}</b></div>
                <div className="stat"><small>Liq. price</small><b data-liq className={st === "near" ? "warnink" : ""}>{liq ? "≈ " + px.text(liq) : "—"}</b></div>
                <div className="stat"><small>Collateral</small><b data-coll>{[acct.base > 0 ? about(acct.base, m.base.precision) + " " + b : "", acct.quote > 0 ? about(acct.quote, m.quote.precision) + " " + q : ""].filter(Boolean).join(" · ") || "—"}</b></div>
                <div className="stat wide"><small>Borrowed</small><b data-borrowed>{long ? about(acct.debtQuote, m.quote.precision) + " " + q : about(acct.debtBase, m.base.precision) + " " + b}{rate !== null && <span className="rate"> · <Rate ppm={rate} /> · {(perDay(rate) / 1e4).toFixed(3)}% a day</span>}</b></div>
                <div className="stat"><small>Stop loss</small><b data-sl>{sl ? px.text(px.ratio(sl.trigger)) : "—"}</b></div>
                <div className="stat"><small>Take profit</small><b data-tp>{tp ? px.text(px.ratio(tp.trigger)) : "—"}</b></div>
            </div>
            <div className="pacts">
                <button className="close" data-close={id} onClick={() => open({ kind: "close", market: id })}>Close</button>
                <button className="ghost" data-add={id} onClick={() => open({ kind: "move", market: id, dir: "in" })}>Add collateral</button>
                <button className="ghost" data-out={id} disabled={!canTake} aria-describedby={canTake ? undefined : "pwhy" + id} onClick={() => open({ kind: "move", market: id, dir: "out" })}>Take out</button>
                <button className="ghost" data-stops={id} onClick={() => open({ kind: "stops", market: id })}>Stop / take profit</button>
                {!canTake && <span className="pwhy" id={"pwhy" + id}>Take out: {times(rules.needed)} needed</span>}
            </div>
        </article>
    ); // prettier-ignore
}

// ---------------------------------------------------------------- the sheets
export function MarginSheets({ sheet, close, balances }: { sheet: MarginSheet | null; close: () => void; balances: Balance[] }) {
    if (!sheet) return null;
    const k = JSON.stringify(sheet);
    if (sheet.kind === "close") return <CloseSheet key={k} market={sheet.market} close={close} />;
    if (sheet.kind === "stops") return <StopsSheet key={k} market={sheet.market} close={close} />;
    return <MoveSheet key={k} market={sheet.market} dir={sheet.dir} token={sheet.token} close={close} balances={balances} />;
}

/** The frame of a sheet. While what it would send would be refused its button is off and says why. */
function Frame(props: { title: string; ok: string; done: string; why?: string | null; disabled?: boolean; close: () => void; send: () => Promise<Receipt> | null; children: ReactNode }) {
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
        setBusy(true);
        const refused = await page.act(intent, props.done);
        setBusy(false);
        if (refused) return setMsg(refused);
        props.close();
    };
    return (
        <dialog id="dlg" className="mdlg" ref={ref} onClose={props.close} onCancel={props.close}>
            <form method="dialog" onSubmit={(e) => { e.preventDefault(); void go(); }} onChange={() => setMsg("")}>
                <h3>{props.title}</h3>
                <div className="body">{props.children}</div>
                <div id="dmsg" role="status">{msg}</div>
                <div className="foot">
                    <button type="button" className="ghost" value="no" onClick={props.close}>Cancel</button>
                    <button type="submit" className={"primary" + (props.why ? " why" : "")} id="ok" disabled={busy || props.disabled || !!props.why}>{props.why || props.ok}</button>
                </div>
            </form>
        </dialog>
    ); // prettier-ignore
}
const Seg = <T extends string | number>({ id, items, value, set }: { id: string; items: [T, string][]; value: T; set: (v: T) => void }) => (
    <div className="seg modes" id={id}>
        {items.map(([v, text]) => <button type="button" key={v} data-v={v} aria-pressed={v === value} onClick={() => set(v)}>{text}</button>)}
    </div>
); // prettier-ignore

/** CLOSE: the position is sold (a long) or bought back (a short) at market; what of it repays the loan, and what comes back. */
function CloseSheet({ market: id, close }: { market: MarketId; close: () => void }) {
    const page = usePage(), { hooks, settings } = page, { m, held, position, rules, acct } = useAccount(id); // prettier-ignore
    const book = useLive(`mg-cbook:${id}`, () => hooks.book(id)) ?? [];
    const [of, setOf] = useState(100);
    const px = m ? prices(m) : null, P = px ? px.pool || px.last : 0; // prettier-ignore
    const pos = acct ? positionOf(acct, 0, P) : null, long = pos?.side !== "SHORT", side: Side = long ? "SELL" : "BUY"; // prettier-ignore
    const fee = m ? (2 * m.fee_ppm) / 1e6 : 0;
    // a long sells what the account holds of the base token (its fee is paid in it too); a short buys back what it owes
    const all = !m ? 0n : long ? (held.find((x) => x.token.id === m.base.id)?.amount ?? 0n) : (position?.borrowed.base ?? 0n);
    const amount = long ? BigInt(Math.floor((Number(all) * of) / 100 / (1 + fee))) : (all * BigInt(of) + 99n) / 100n;
    const best = book.find((l) => l.side === (long ? "BUY" : "SELL"))?.price, ref = px ? (best ? px.num(best) : px.last) : 0; // prettier-ignore
    const worstText = px && ref ? String(+(ref * (long ? 1 - settings.tolerance / 1e6 : 1 + settings.tolerance / 1e6)).toFixed(Math.max(px.decimals, 2))) : "";
    const worst = useLive(`mg-cw:${id}:${side}:${worstText}`, worstText ? () => hooks.parse_price(id, side, worstText) : null);
    const order: OrderInput | null = worst && amount > 0n ? { market: id, mode: "MARGIN", side, amount, limit: worst.limit, kind: "STANDARD", expires: null, auto: false } : null;
    const q = useLive(`mg-cq:${key(order)}`, order ? () => hooks.quote(order, 0n) : null);
    if (!m || !px || !acct || !pos) return null;
    const b = tokenLabel(m.base, page.markets), qn = tokenLabel(m.quote, page.markets); // prettier-ignore
    const does = q && q.base > 0n ? plan(acct, side, { base: units(q.base, px.bp), quote: units(q.quote, px.qp), fee: units(q.fee, long ? px.bp : px.qp) }, null, 0, P, rules) : null;
    const clear = !!does && !isFinite(does.level);
    const why = q && q.base === 0n ? words(q.refused ?? "nothing done") : null;
    return (
        <Frame title={`Close ${pairName(m, page.markets)} ${long ? "long" : "short"}`} ok={of === 100 ? "Close position" : `Close ${of}%`} done={of === 100 ? "Position closed" : "Position reduced"} why={why} disabled={!does} close={close}
            send={() => (order ? hooks.take(id, side, order.amount, order.limit, 0n, "MARGIN") : null)}>
            <Seg id="c-part" items={[[25, "25%"], [50, "50%"], [75, "75%"], [100, "All"]]} value={of} set={setOf} />
            <div className="sum">
                <div><span>{long ? "Sells" : "Buys"}</span><b id="c-amount">{q && q.base > 0n ? px.base(q.base) : px.base(amount)} {b}</b></div>
                <div><span>{long ? "For" : "Pays"}</span><b id="c-for">{q && q.base > 0n ? "≈ " + px.quote(long ? q.quote : q.quote + q.fee, 2) + " " + qn : "—"}</b></div>
                <div><span>Avg. price</span><b id="c-avg">{q && q.base > 0n ? px.text(px.ratio(q)) : "—"}</b></div>
                <div><span>Fee {pct(m.fee_ppm)}</span><b id="c-fee">{q && q.fee > 0n ? (long ? px.base(q.fee) + " " + b : px.quote(q.fee) + " " + qn) : "—"}</b></div>
                <div><span>Repays</span><b id="c-repays">{does ? about(does.step.repays, long ? px.qp : px.bp, long ? 2 : 0) + " " + (long ? qn : b) : "—"}</b></div>
                {clear
                    ? <div><span>Comes back</span><b id="c-back">≈ {about(does.step.after.quote, px.qp, 2)} {qn}</b></div>
                    : <div><span>Margin level after</span>{does ? <LevelBar level={does.level} rules={rules} id="c-after" /> : <b>—</b>}</div>}
            </div>
        </Frame>
    ); // prettier-ignore
}

/** MOVE: between the exchange balance and the margin account of a market. Out of it: only what is over 1.25 x the debt. */
function MoveSheet({ market: id, dir: dir0, token: token0, close, balances }: { market: MarketId; dir: "in" | "out"; token?: TokenId; close: () => void; balances: Balance[] }) {
    const page = usePage(), { hooks } = page, { m, held, rules, acct } = useAccount(id); // prettier-ignore
    const [dir, setDir] = useState(dir0);
    const [chosen, setToken] = useState<TokenId | null>(token0 ?? null);
    const [text, setText] = useState("");
    if (!m || !acct) return null;
    const px = prices(m), P = px.pool || px.last, into = dir === "in"; // prettier-ignore
    // (nothing chosen: taking out, the token the account holds; adding, the quote token)
    const token = chosen !== null && (chosen === m.base.id || chosen === m.quote.id) ? chosen : !into && acct.base > 0 ? m.base.id : m.quote.id;
    const t = token === m.base.id ? m.base : m.quote, which = token === m.base.id ? "base" : "quote", name = tokenLabel(t, page.markets); // prettier-ignore
    const row = held.find((x) => x.token.id === token);
    const max = into ? (balances.find((x) => x.token.id === token)?.spot ?? 0n) : (row?.movable ?? 0n), has = row?.amount ?? 0n; // prettier-ignore
    const v = parseAmount(text, t.precision), lv = level(acct, P); // prettier-ignore
    const does = v > 0n ? moved(acct, which, units(v, t.precision), into, P, rules) : null;
    const after = does ? level(does.after, P) : lv, liq = liqPrice(does?.after ?? acct, rules); // prettier-ignore
    // (taking out: off while nothing of what the account holds is free, and for an amount over what is)
    const why =
        !into && has > 0n && max === 0n ? `Margin level ${times(lv)}: ${times(rules.needed)} needed`
        : v > max ? (into ? "Not enough balance" : v <= has ? `Margin level would be ${times(after)}: ${times(rules.needed)} needed` : `Only ${shown(has, t.precision)} ${name} in margin`)
        : null; // prettier-ignore
    return (
        <Frame title={`${pairName(m, page.markets)} margin`} ok={into ? "Add collateral" : "Take out"} done={into ? "Collateral added" : "Taken out"} why={why} disabled={v === 0n} close={close}
            send={() => (v > 0n ? (into ? hooks.to_margin(id, token, v) : hooks.to_spot(id, token, v)) : null)}>
            <Seg id="mv-dir" items={[["in", "Spot → Margin"], ["out", "Margin → Spot"]]} value={dir} set={(d) => { setDir(d); setText(""); }} />
            <Seg id="mv-token" items={[[m.quote.id, tokenLabel(m.quote, page.markets)], [m.base.id, tokenLabel(m.base, page.markets)]]} value={token} set={(x) => { setToken(x); setText(""); }} />
            <label className="fld">
                <span>Amount</span>
                <div className="inp"><input id="mv-amt" inputMode="decimal" autoComplete="off" placeholder="0" value={text} onChange={(e) => setText(clean(e.target.value, t.precision))} /><em>{name}</em></div>
            </label>
            <div className="sum">
                <div><span>{into ? "Available" : "Can take out"}</span><button type="button" className="mini" id="mv-max" disabled={max === 0n} onClick={() => setText(fieldText(max, t.precision))}>{shown(max, t.precision)} {name}</button></div>
                {does && does.repays > 0 && <div><span>Repays</span><b id="mv-repays">{about(does.repays, t.precision)} {name} of your loan</b></div>}
                <div><span>{v > 0n ? "Margin level after" : "Margin level"}</span><LevelBar level={after} rules={rules} id="mv-after" /></div>
                <div><span>Liq. price</span><b id="mv-liq">{liq ? "≈ " + px.text(liq) : "—"}</b></div>
            </div>
        </Frame>
    ); // prettier-ignore
}

/** STOP LOSS and TAKE PROFIT of a position: each a price at which the app sends the closing order, fill or return. */
function StopsSheet({ market: id, close }: { market: MarketId; close: () => void }) {
    const page = usePage(), { hooks, settings } = page, { m, held, position, acct } = useAccount(id); // prettier-ignore
    const stops = useLive(`mg-stops:${page.user}:${id}`, () => hooks.stops(id)) ?? [];
    const px = m ? prices(m) : null, P = px ? px.pool || px.last : 0; // prettier-ignore
    const pos = acct ? positionOf(acct, 0, P) : null, long = pos?.side !== "SHORT", side: Side = long ? "SELL" : "BUY"; // prettier-ignore
    const set = armed(stops, id), had = { STOP: set.find((s) => s.kind !== "TAKE_PROFIT"), TAKE_PROFIT: set.find((s) => s.kind === "TAKE_PROFIT") }; // prettier-ignore
    const field = (s: Stop | undefined) => (s && px ? String(+px.ratio(s.trigger).toFixed(Math.max(px.decimals, 2))) : "");
    // (null: not touched; what is set already stands in the field)
    const [typed, setTyped] = useState<{ STOP: string | null; TAKE_PROFIT: string | null }>({ STOP: null, TAKE_PROFIT: null });
    const text = { STOP: typed.STOP ?? field(had.STOP), TAKE_PROFIT: typed.TAKE_PROFIT ?? field(had.TAKE_PROFIT) };
    const slRead = useLive(`mg-sl:${id}:${side}:${text.STOP}`, text.STOP ? () => hooks.parse_price(id, side, text.STOP) : null);
    const tpRead = useLive(`mg-tp:${id}:${side}:${text.TAKE_PROFIT}`, text.TAKE_PROFIT ? () => hooks.parse_price(id, side, text.TAKE_PROFIT) : null);
    if (!m || !px || !acct || !pos) return null;
    const b = tokenLabel(m.base, page.markets), q = tokenLabel(m.quote, page.markets), fee = (2 * m.fee_ppm) / 1e6; // prettier-ignore
    const entry = position?.entry ? px.ratio(position.entry) : null;
    // the closing order: a long sells what the account holds of the base token (its fee with it), a short buys back what it owes
    const amount = long ? BigInt(Math.floor(Number(held.find((x) => x.token.id === m.base.id)?.amount ?? 0n) / (1 + fee))) : (position?.borrowed.base ?? 0n);
    const kinds: StopKind[] = ["STOP", "TAKE_PROFIT"], read = { STOP: slRead, TAKE_PROFIT: tpRead }; // prettier-ignore
    const changed = kinds.filter((k) => typed[k] !== null && typed[k] !== field(had[k]));
    // a stop loss is on the losing side of the price, a take profit on the winning side: else it would be sent at once
    const wrong = kinds.find((k) => text[k] && Number(text[k]) > 0 && stopKind(side, Number(text[k]), P) !== k);
    const why = wrong ? `${wrong === "STOP" ? "Stop loss" : "Take profit"}: ${(wrong === "STOP") === long ? "under" : "over"} ${px.text(P)}` : kinds.some((k) => text[k] && read[k] === null) ? "Enter a price" : null;
    const send = () => {
        if (!changed.length || kinds.some((k) => text[k] && !read[k])) return null;
        return (async (): Promise<Receipt> => {
            let last: Receipt = { state: "APPLIED", id: null, refused: null };
            for (const k of changed) {
                const old = had[k], price = read[k]; // prettier-ignore
                if (old) last = await hooks.cancel_stop(old.id);
                if (last.state !== "APPLIED") return last;
                if (!text[k] || !price) continue;
                const t = price.limit, by = BigInt(side === "BUY" ? 1_000_000 + settings.tolerance : 1_000_000 - settings.tolerance); // prettier-ignore
                last = await hooks.place_stop({ market: id, side, trigger: t, amount, worst_price: { quote: t.quote * by, base: t.base * 1_000_000n }, at_least: 0n, auto: true, mode: "MARGIN", kind: k });
                if (last.state !== "APPLIED") return last;
            }
            return last;
        })();
    };
    const at = (k: StopKind) => {
        const v = Number(text[k]) || 0, pl = entry && v ? profit(pos.side, pos.size, entry, v) : null; // prettier-ignore
        return (
            <label className="fld" key={k}>
                <span>{k === "STOP" ? "Stop loss" : "Take profit"}{pl !== null && <i className={pl < 0 ? "down" : "up"} data-at={k}> {pl < 0 ? "▼ −" : "▲ +"}{about(Math.abs(pl), px.qp, 2)} {q}</i>}</span>
                <div className="inp"><input id={k === "STOP" ? "st-sl" : "st-tp"} inputMode="decimal" autoComplete="off" placeholder="—" value={text[k]} onChange={(e) => setTyped({ ...typed, [k]: clean(e.target.value, px.typed) })} /><em>{q}</em></div>
            </label>
        ); // prettier-ignore
    };
    return (
        <Frame title={`Stop / take profit · ${pairName(m, page.markets)}`} ok="Set" done="Set" why={why} disabled={!changed.length} close={close} send={send}>
            {at("STOP")}
            {at("TAKE_PROFIT")}
            <div className="sum">
                <div><span>{long ? "Sells" : "Buys"}</span><b id="st-amount">{px.base(amount)} {b}</b></div>
                <div><span>Price</span><b>{px.text(P)}</b></div>
                <div className="note" id="st-while">{long ? "sells" : "buys"} when the price is reached, {WHILE_THIS_DEVICE}</div>
            </div>
        </Frame>
    ); // prettier-ignore
}

/** For the Balances tab: what the open market's margin account holds of a token, or nothing where it is not one of its two. */
export const marginOf = (market: Market, held: MarginBalance[], token: TokenInfo): bigint | null => (token.id === market.base.id || token.id === market.quote.id ? (held.find((x) => x.token.id === token.id)?.amount ?? 0n) : null);

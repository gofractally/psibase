// THE ORDER FORM. A person types any price and any amount; nothing typed is
// ever sent back to be fixed. The preview under the fields says what the
// order would do now: what fills, where the rest rests (the grid price back
// from what was typed), what is returned. Refusals are the service's own,
// shown in a person's words.
//
// IN MARGIN (stage 2, where the market's margin is open) nothing waits: the
// price typed is the WORST PRICE of an order that trades now from the Margin
// account of this market, and what does not trade is returned.
import { useEffect, useMemo, useRef, useState } from "react";

import type { Balance, Level, Market, Mode, Open, OrderInput, OrderKind, Position, Ppm, Price, Quote, Ratio, Side } from "../hooks";
import { clean, fieldText, parseAmount, pct, stamp, typedStamp, typedTime } from "../lib/num";
import { quoteCeil, quoteFloor, withinReach } from "../lib/price";
import { first } from "../lib/history";
import { useLive } from "../lib/use";
import { type Pending, WHILE_ANY_DEVICE, WHILE_THIS_DEVICE, expiryWords, prices, stopWords, tokenLabel, usePage, words } from "../view";

type OrderType = "limit" | "market" | "stop";
const MAX_ORDERS = 256;
export const EXPIRIES: [string, string][] = [["none", "Until cancelled"], ["3600", "1 hour"], ["86400", "1 day"], ["604800", "1 week"], ["2592000", "30 days"], ["custom", "A date"]]; // prettier-ignore
const key = (v: unknown) => JSON.stringify(v, (_k, x) => (typeof x === "bigint" ? x.toString() + "n" : x));
/** Digits only; the marks of YYYY-MM-DD HH:MM are put in as it is typed. */
export const dateTyped = (text: string) => {
    const d = text.replace(/\D/g, "").slice(0, 12), cut = [4, 6, 8, 10], sep = ["-", "-", " ", ":"]; // prettier-ignore
    let o = "";
    for (let i = 0; i < d.length; i++) o += (cut.includes(i) ? sep[cut.indexOf(i)] : "") + d[i];
    return o;
};
/** The time an order is cancelled at, from the choice: null for "Until cancelled"; a typed date (the device's time) is brought to at least a minute from now. */
export const expiryTime = (choice: string, typed: string, now: number): number | null => {
    if (choice === "none") return null;
    if (choice !== "custom") return now + Number(choice);
    const t = typedTime(typed);
    return Math.max(now + 60, t === null ? now + 86400 : t);
};

export function OrderForm(props: {
    market: Market; book: Level[]; balances: Balance[]; orderCount: number;
    /** The parts of stage 2 open in this market, and the person's Margin account in it. */
    open: Open; position: Position | null;
    mode: Mode; setMode: (m: Mode) => void;
    /** A price picked in the book. */
    picked: { price: Price; n: number } | null;
    /** STAGE 2, LENDING: the notice a lend order can need, in seconds; and the price of a lend order being typed, for the depth chart (null: none). */
    noticeSecs: number; onLendAt: (price: number | null) => void;
    onPending: (p: Pending | null, key: number) => void;
    onPlaced: (rested: boolean) => void;
}) {
    const { market, book, mode } = props; // prettier-ignore
    const page = usePage(), { hooks, features, settings } = page, px = prices(market); // prettier-ignore
    const base = tokenLabel(market.base, page.markets), quote = tokenLabel(market.quote, page.markets); // prettier-ignore
    const [side, setSide] = useState<Side>("BUY");
    const [type, setType] = useState<OrderType>("limit");
    const [price, setPrice] = useState("");
    const [amountText, setAmount] = useState("");
    const [total, setTotal] = useState("");
    const [worst, setWorst] = useState("");
    const [worstTyped, setWorstTyped] = useState(false);
    const [whole, setWhole] = useState(false);
    const [kind, setKind] = useState<OrderKind>("STANDARD");
    const [info, setInfo] = useState(false);
    const [expires, setExpires] = useState(settings.default_expiry === null ? "none" : String(settings.default_expiry));
    const [expAt, setExpAt] = useState("");
    const [msg, setMsg] = useState("");
    const [busy, setBusy] = useState(false);
    const nextKey = useRef(1);
    const buy = side === "BUY", mg = mode === "MARGIN"; // prettier-ignore

    const bestOf = (s: "BUY" | "SELL") => book.find((l) => l.side === s)?.price ?? null;
    const bestNumber = (s: "BUY" | "SELL") => { const p = bestOf(s); return p ? px.num(p) : 0; }; // prettier-ignore
    // (A price has the places that say something at its size, whatever the quote token's own; a total is an amount of the quote token.)
    const priceField = (v: number) => (v ? String(+v.toFixed(Math.max(px.decimals, 2))) : "");
    const totalField = (v: number) => (v ? String(+v.toFixed(Math.min(px.qp, Math.max(px.decimals, 2)))) : "");
    /** The person has typed a price: it is theirs, and is not replaced. */
    const typed = useRef(false);

    // A new market: the form starts from the best price of the side, once the book is known.
    const known = book.length > 0;
    useEffect(() => {
        typed.current = false;
        setAmount(""); setTotal(""); setMsg(""); setWorstTyped(false); // prettier-ignore
    }, [market.id]);
    useEffect(() => {
        if (typed.current) return;
        const p = bestOf(buy ? "BUY" : "SELL");
        setPrice(p ? priceField(px.num(p)) : priceField(px.last));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [market.id, known, buy]);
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
    // A stop is the Spot account's.
    useEffect(() => {
        if (mg && type === "stop") setType("limit");
    }, [mg, type]);

    // ---- what was typed, as the plugin reads it
    const amount = parseAmount(amountText, px.bp);
    const parsed = useLive(`pp:${market.id}:${side}:${price}`, type !== "market" && price ? () => hooks.parse_price(market.id, side, price) : null) ?? null;
    // a market order's worst price: from what is offered now, unless the person typed one
    const autoWorst = useMemo(() => {
        const ref = bestNumber(buy ? "SELL" : "BUY") || px.last;
        return priceField(ref * (buy ? 1 + settings.tolerance / 1e6 : 1 - settings.tolerance / 1e6));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [book, buy, px.last, settings.tolerance]);
    // (a field the person has emptied stays empty for them to type in; until they have, the order goes by the price worked out)
    const worstShown = worstTyped ? worst : autoWorst, worstText = worstShown || autoWorst; // prettier-ignore
    const worstParsed = useLive(`pw:${market.id}:${side}:${worstText}`, type === "market" && worstText ? () => hooks.parse_price(market.id, side, worstText) : null) ?? null;

    const limit: Ratio | null = type === "market" ? (worstParsed?.limit ?? null) : (parsed?.limit ?? null);
    const expiry = () => expiryTime(expires, expAt, hooks.now());
    // STAGE 2, LENDING: Lend is a kind of limit order in Spot, where lending is open in the market shown
    const kindNow: OrderKind = type !== "limit" || mg || (kind === "LEND" && !props.open.lend) ? "STANDARD" : kind, lending = kindNow === "LEND"; // prettier-ignore
    const order: OrderInput | null = limit && type !== "stop" ? { market: market.id, mode, side, amount, limit, kind: kindNow, expires: null, auto: true } : null;
    const atLeast = type === "market" ? (whole ? amount : 0n) : null;
    const sq = useLive(`q:${key(order)}:${atLeast}`, order && !mg ? () => hooks.quote(order, atLeast) : null);
    // In Margin the preview is the Margin account's: nothing of it rests.
    const mq = useLive(`mq:${key(order)}:${atLeast}`, order && mg ? () => hooks.margin_quote(order, atLeast) : null);
    const q: Quote | undefined = mg ? mq && { ...mq, levels: 0, rests_at: null, rests: 0n, minimum: 0n, reach: null } : sq;

    // A worst price typed past what one order reaches is set back to it.
    const reachText = q?.reach ? px.grid(q.reach) : null;
    useEffect(() => {
        if (type !== "market" || !q?.reach || !worstParsed) return;
        if (withinReach(worstParsed.limit, q.reach, side).setBack) {
            setWorst(priceField(px.num(q.reach)));
            setWorstTyped(true);
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [type, q?.reach?.m, q?.reach?.x, worstParsed?.limit.quote, worstParsed?.limit.base, side]);

    // ---- the fields
    const refPrice = () => (type === "market" ? bestNumber(buy ? "SELL" : "BUY") || px.last : Number(price) || 0);
    const typePrice = (text: string) => {
        const v = clean(text, px.typed);
        typed.current = true;
        setPrice(v); setMsg(""); // prettier-ignore
        const a = Number(amountText) || 0;
        if (a) setTotal(totalField(a * (Number(v) || 0)));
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

    // ---- what the person has
    const inMargin = props.position?.holding ?? { base: 0n, quote: 0n };
    const held = (id: number) => (mg ? (id === market.base.id ? inMargin.base : inMargin.quote) : (props.balances.find((b) => b.token.id === id)?.spot ?? 0n));
    const have = buy ? held(market.quote.id) : held(market.base.id);
    const nothingHeld = mg ? inMargin.base === 0n && inMargin.quote === 0n : !props.balances.some((b) => b.spot > 0n || b.in_orders > 0n);
    const fill = (part: number) => {
        if (!page.user) return;
        // (an order that trades now pays its fee on top: a Margin order always does)
        const p = refPrice(), fee = type === "market" || mg ? 1 + (2 * market.fee_ppm) / 1e6 : 1; // prettier-ignore
        const a = buy ? (p ? Number(have) / 10 ** px.qp / p / fee : 0) : Number(have) / 10 ** px.bp / fee;
        const v = Math.floor(a * (part / 100) * 1e6) / 1e6;
        setAmount(v ? String(v) : "");
        setTotal(totalField(v * p));
        setMsg("");
    };

    // STAGE 2, LENDING: a Lend order being typed: whether it would earn at its price is the plugin's to say
    const lp = useLive(`lp:${market.id}:${side}:${limit?.quote}:${limit?.base}:${amount}`, lending && limit ? () => hooks.lend_preview(market.id, side, limit, amount, null) : null);
    const lendAt = lending && lp && limit && lp.refused !== "would cross" ? px.ratio(limit) : null;
    const { onLendAt } = props;
    useEffect(() => onLendAt(lendAt), [lendAt, onLendAt]);

    // ---- the preview
    // STAGE 2, where borrowing is open: what the order would borrow, and the account after it (as it is, until an amount is typed)
    const borrows = mg && props.open.borrow && type !== "stop", previewed = !!mq && amount > 0n && mq.base > 0n; // prettier-ignore
    const lineNow = previewed ? mq.line_after : (props.position?.line ?? null);
    const feeText = q && q.fee > 0n ? (buy ? px.quote(q.fee, px.qp) + " " + quote : px.base(q.fee, px.bp) + " " + base) : null;
    const restsQuote = q?.rests_at && q.rests > 0n ? (buy ? quoteCeil(q.rests, q.rests_at) : quoteFloor(q.rests, q.rests_at)) : 0n;
    const sum = q ? (buy ? q.quote + q.fee + restsQuote : q.quote + restsQuote) : 0n;
    const under = !!q && amount > 0n && q.minimum > 0n && amount < q.minimum;
    const minimumText = under && q ? `Minimum ${px.base(q.minimum)} ${base} at this price` : "";

    const full = type === "limit" && props.orderCount >= MAX_ORDERS;
    let goText = (buy ? "Buy " : "Sell ") + base, goClass = buy ? "" : "s", action: "trade" | "signin" | "deposit" | "transfer" = "trade"; // prettier-ignore
    if (!page.user) [goText, goClass, action] = ["Sign in", "n", "signin"];
    else if (nothingHeld && !mg) [goText, goClass, action] = ["Deposit", "n", "deposit"];
    else if (nothingHeld && mg) [goText, goClass, action] = ["Transfer " + quote, "n", "transfer"];
    else if (full) goText = "Order limit reached";

    /** A previewed refusal in a person's words. (Until borrowing is open, a Margin order the account cannot pay is short of the token paid.) */
    const refusal = (v: Quote): string =>
        v.refused === "insufficient funds" ? `Not enough ${buy ? quote : base}`
        : v.refused === "borrowing not open" ? `Not enough ${buy ? quote : base} in Margin`
        : v.refused === "debt too small" ? `Too little to borrow: transfer ${buy ? quote : base} or buy more`
        : v.refused === "filled too little" ? `Not filled: ${px.base(v.base)} ${base} available at that price`
        : words(v.refused ?? ""); // prettier-ignore
    /**
     * THE PRESS GOES BY WHAT IS TYPED. What the form shows of it is the plugin's reading (the price as the fraction it
     * is; what the order would do now). Where a reading has not arrived when the button is pressed, the press asks
     * for it and waits for the answer: an order leaves, or the word under the button says why not. Never nothing.
     * Resolves to the words of why not, or null.
     */
    const place = async (text: string, noPrice: string): Promise<string | null> => {
        const read = (type === "market" ? worstParsed : parsed) ?? (await first(hooks.parse_price(market.id, side, text)));
        if (!read) return noPrice;
        const limit = read.limit;
        if (type === "stop") {
            // a stop sells or buys once the price passes its trigger; its worst price is the trigger moved by the person's tolerance
            const worstPrice: Ratio = buy ? { quote: limit.quote * BigInt(1_000_000 + settings.tolerance), base: limit.base * 1_000_000n } : { quote: limit.quote * BigInt(1_000_000 - settings.tolerance), base: limit.base * 1_000_000n };
            const refused = await page.act(hooks.place_stop({ market: market.id, side, trigger: limit, amount, worst_price: worstPrice, at_least: 0n, auto: true }), "Stop placed");
            if (refused) return refused;
            setAmount(""); setTotal(""); props.onPlaced(true); // prettier-ignore
            return null;
        }
        // (the order shown is this same one whenever its price had been read: then what it would do is on the form already)
        const sent: OrderInput = order ?? { market: market.id, mode, side, amount, limit, kind: kindNow, expires: null, auto: true };
        // (In Margin the preview is the Margin account's: nothing of it rests.)
        const does: Quote = (order && q) || (mg ? { ...(await first(hooks.margin_quote(sent, atLeast))), levels: 0, rests_at: null, rests: 0n, minimum: 0n, reach: null } : await first(hooks.quote(sent, atLeast)));
        if (does.minimum > 0n && amount < does.minimum) return `Minimum ${px.base(does.minimum)} ${base} at this price`;
        if (does.refused) return refusal(does);
        const rests = does.rests > 0n && does.rests_at ? { price: does.rests_at, base: does.rests } : null;
        const pendingKey = nextKey.current++;
        if (rests) props.onPending({ key: pendingKey, market: market.id, side, ...rests }, pendingKey);
        const done = does.base > 0n ? `${buy ? "Bought" : "Sold"} ${px.base(does.base)} ${base}` : "Order placed";
        // (In Margin a limit order is sent as it is typed: the plugin sends the take whose worst price is the limit.)
        const intent =
            type !== "market" ? hooks.place_limit({ ...sent, expires: type === "limit" && !mg && !lending ? expiry() : null })
            : mg ? hooks.take(market.id, side, amount, limit, atLeast ?? 0n, "MARGIN")
            : hooks.take(market.id, side, amount, limit, atLeast ?? 0n); // prettier-ignore
        const refused = await page.act(intent, done);
        if (rests) props.onPending(null, pendingKey);
        if (refused) return refused;
        setAmount(""); setTotal(""); setWorstTyped(false); // prettier-ignore
        props.onPlaced(!!rests);
        return null;
    };
    const submit = async () => {
        if (action === "signin") return hooks.sign_in();
        if (action === "deposit") return page.open({ kind: "fund", what: "deposit", token: market.quote.id });
        if (action === "transfer") return page.open({ kind: "transfer", token: market.quote.id });
        if (!amount) return setMsg("Enter an amount");
        const text = type === "market" ? worstText : price, noPrice = type === "market" ? "Enter a worst price" : "Enter a price"; // prettier-ignore
        if (!text) return setMsg(noPrice);
        setMsg("");
        setBusy(true);
        const refused = await place(text, noPrice);
        setBusy(false);
        if (refused) setMsg(refused);
    };

    return (
        <section className="panel" id="form">
            {props.open.margin && (
                <div className="seg modes" id="modes">
                    <button aria-pressed={!mg} onClick={() => { props.setMode("SPOT"); setMsg(""); }}>Spot</button>
                    <button aria-pressed={mg} onClick={() => { props.setMode("MARGIN"); setMsg(""); }}>Margin</button>
                </div>
            )}
            <div className="sides">
                <button className="b" aria-pressed={buy} onClick={() => { setSide("BUY"); setMsg(""); setWorstTyped(false); }}>Buy</button>
                <button className="s" aria-pressed={!buy} onClick={() => { setSide("SELL"); setMsg(""); setWorstTyped(false); }}>Sell</button>
            </div>
            <div className="types">
                <button aria-pressed={type === "limit"} onClick={() => { setType("limit"); setMsg(""); }}>Limit</button>
                <button aria-pressed={type === "market"} onClick={() => { setType("market"); setMsg(""); }}>Market</button>
                {features.stage2 && <button aria-pressed={type === "stop"} disabled={mg} onClick={() => { setType("stop"); setMsg(""); }}>Stop</button>}
            </div>
            {type !== "market" && (
                <label className="fld" id="f-price">
                    <span id="l-price">{type === "stop" ? "Trigger price" : mg ? "Worst price" : "Price"}</span>
                    <div className="inp"><input id="price" inputMode="decimal" autoComplete="off" placeholder="0" value={price} onChange={(e) => typePrice(e.target.value)} /><em>{quote}</em></div>
                </label>
            )}
            <label className="fld">
                <span>Amount</span>
                <div className="inp"><input id="amount" inputMode="decimal" autoComplete="off" placeholder="0" value={amountText} onChange={(e) => typeAmount(e.target.value)} /><em>{base}</em></div>
            </label>
            <div className="pct">
                {[25, 50, 75, 100].map((p) => <button key={p} onClick={() => fill(p)}>{p === 100 ? "Max" : p + "%"}</button>)}
            </div>
            {type !== "stop" && (
                <label className="fld" id="f-total">
                    <span>Total</span>
                    <div className="inp"><input id="total" inputMode="decimal" autoComplete="off" placeholder="0" value={total} onChange={(e) => typeTotal(e.target.value)} /><em>{quote}</em></div>
                </label>
            )}
            {type === "limit" && !mg && (
                <div className="fld" id="f-kind">
                    <span>Order</span>
                    <div className="kind">
                        <select id="kind" aria-label="Order" value={kindNow} onChange={(e) => { setKind(e.target.value as OrderKind); setMsg(""); }}>
                            <option value="STANDARD">Standard</option>
                            <option value="POST_ONLY">Post only</option>
                            {props.open.lend && <option value="LEND">Lend</option>}
                        </select>
                        <button className="info" id="kindinfo" aria-label="About these" aria-expanded={info} onClick={() => setInfo(!info)} onBlur={() => setInfo(false)}>i</button>
                        {info && (
                            <div id="kindpop" role="note">
                                <div><b>Standard</b><span>Trades what it can now; the rest waits.</span></div>
                                <div><b>Post only</b><span>Only waits. Not placed if it would trade now.</span></div>
                                {props.open.lend && <div id="kindpop-lend"><b>Lend</b><span>What waits can be borrowed and earns interest while inside the earning threshold. Moving it away or taking it back can need {Math.round(props.noticeSecs / 3600)} h notice.</span></div>}
                            </div>
                        )}
                    </div>
                </div>
            )}
            {lending && lp && lp.refused !== "would cross" && (
                <div id="lendchip">
                    {lp.earning ? <span className="tag b" data-earning="true">● Earning</span> : <span className="tag warn" data-earning="false">▲ Not earning at this price</span>}
                </div>
            )}
            {type === "market" && (
                <>
                    <label className="fld" id="f-worst">
                        <span>Worst price</span>
                        <div className="inp"><input id="worst" inputMode="decimal" autoComplete="off" placeholder="0" value={worstShown} onChange={(e) => { setWorst(clean(e.target.value, px.typed)); setWorstTyped(true); setMsg(""); }} /><em>{quote}</em></div>
                    </label>
                    <label className="check" id="f-whole">
                        <input id="whole" type="checkbox" checked={whole} onChange={(e) => { setWhole(e.target.checked); setMsg(""); }} />
                        <span>All or nothing</span>
                    </label>
                </>
            )}
            {type === "limit" && !mg && !lending && (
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
            <div className="sum">
                {/* what the app does later with no press: the person's permission is this choice in this form */}
                {mg && type !== "stop" && <div className="note" id="mg-returns">What does not trade now is returned</div>}
                {type === "limit" && !mg && !lending && expires !== "none" && expiry() !== null && <div className="note" id="exp-does">{expiryWords("ARMED", stamp(expiry() ?? 0)).says} {WHILE_ANY_DEVICE}</div>}
                {type === "stop" && limit && <div className="note" id="stop-does">{stopWords(!buy, "ARMED", true, px.text(px.ratio(limit)))?.says} {WHILE_THIS_DEVICE}</div>}
                <div><span>Available</span><b id="avail">{page.user ? (buy ? px.quote(have, px.qp) + " " + quote : px.base(have, px.bp) + " " + base) : "—"}</b></div>
                {borrows && (
                    <>
                        <div id="r-borrow"><span>Borrow</span><b id="borrow">{mq && amount > 0n ? `${buy ? px.quote(mq.borrow, px.qp) : px.base(mq.borrow, px.bp)} ${buy ? quote : base}` : "—"}</b></div>
                        <div id="r-ratio"><span>Margin ratio</span><RatioBar id="ratio" ratio={previewed ? mq.ratio_after_ppm : (props.position?.ratio_ppm ?? null)} limit={props.position?.limit_ppm ?? 800_000} risk={!previewed && !!props.position?.at_risk} /></div>
                        <div id="r-line"><span>Liq. price</span><b id="line">{lineNow ? px.text(px.ratio(lineNow)) : "—"}</b></div>
                    </>
                )}
                {type === "limit" && !mg && q && q.base > 0n && <div id="r-fills"><span>Fills to</span><b id="fills">{px.text(Number(price) || 0)}</b></div>}
                {type === "limit" && !mg && parsed && (!q || q.rests > 0n || amount === 0n) && (
                    <div id="r-rests"><span>Rests at</span><b id="rests" className="rest">{parsed.shown}</b></div>
                )}
                {(type === "market" || (mg && type === "limit")) && <div id="r-avg"><span>Avg. price</span><b id="avg">{q && q.base > 0n ? px.text(px.ratio(q)) : "—"}</b></div>}
                {type === "market" && reachText && <div id="r-reach"><span>One order reaches to</span><b id="reach">{reachText} now</b></div>}
                {type !== "stop" && (
                    <div id="r-est"><span id="l-est">{buy ? "You pay" : "You get"}</span><b id="est">{amount && q && sum > 0n ? (type === "market" || mg ? "≈ " : "") + px.quote(sum, px.qp) + " " + quote : "—"}</b></div>
                )}
                {type !== "stop" && feeText && <div id="r-fee"><span id="l-fee">Fee {pct(market.fee_ppm)}</span><b id="fee">{feeText}</b></div>}
                {type !== "stop" && q && q.returned > 0n && amount > 0n && !under && <div id="r-returned"><span>Returned</span><b id="returned">{px.base(q.returned)} {base}</b></div>}
            </div>
            <button id="go" className={goClass} disabled={busy || (action === "trade" && full)} onClick={() => void submit()}>{goText}</button>
            <div id="msg" role="status">{msg || minimumText}</div>
        </section>
    ); // prettier-ignore
}

/**
 * THE MARGIN RATIO: borrowed over collateral, on a bar from 0 to 100%, with a tick at the limit for new borrowing.
 * Filled up to the ratio: left of the tick it is inside the limit; past the tick it is amber; red when the position is at risk.
 */
export function RatioBar({ id, ratio, limit, risk }: { id: string; ratio: Ppm | null; limit: Ppm; risk: boolean }) {
    const r = ratio ?? 0, cls = risk ? "low" : r > limit ? "mid" : ""; // prettier-ignore
    return (
        <span className={"health " + cls} id={id}>
            <span className="hb">
                <i style={{ width: Math.min(100, r / 1e4).toFixed(1) + "%" }} />
                <u style={{ left: Math.min(100, limit / 1e4).toFixed(1) + "%" }} />
            </span>
            <b>{(r / 1e4).toFixed(1)}%</b>
        </span>
    ); // prettier-ignore
}

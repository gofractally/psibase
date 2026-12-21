// MARGIN: the order form of a market's margin account, the Positions tab, and their sheets (close, move, stop and
// take profit). PHASE 1 (2026-12-20): a mock-up over the dummy hooks, shown where `features.margin` is on.
//
// Every figure drawn here is lib/margin.ts's (the margin level, the free part, what the loan costs a day, the liq.
// price and how interest moves it, the most an order can be, why one would be refused). Borrowing is never a button:
// a buy borrows the quote token it lacks, a sell the base token; a trade the other way repays first. No leverage
// picker, no Borrow, no Lend.
//
// A TOKEN IS SHOWN ONE WAY, the page's (components/token.tsx): `Tok` wherever one is drawn, by the short name it has
// in this market, and `Pair` for the market; in a sentence (the button's reason, a notice) the same short name in
// words (`tokenLabel`). Nothing here names a token another way, and no handle is written here: the strip writes it.
//
// WHAT A MARGIN TRADER KNOWS AND WATCHES (the owner, 2026-12-20), and where it stands: what I owe (Borrowed), what I
// have as collateral (Collateral), what I am paying now (the money a day beside every loan, the rate after it), where
// some of the collateral would be sold for the loan (Liq. price, and how a day's interest moves it), and that under
// 1.25x nothing leaves the account but a market sell (Margin level; the buttons that are off, with their reason).
// THE ONE DIFFERENCE FROM OTHER EXCHANGES, shown by figures alone: a limit order's loan is taken WHEN IT IS POSTED
// ("Borrows now"; "Borrowed for this order" on its row), and interest runs while it waits.
import { Fragment, type ReactNode, useEffect, useMemo, useRef, useState } from "react";

import type { Balance, Entry, Level, MarginBalance, MarginMarket, Market, MarketId, Mode, Order, OrderExtra, OrderInput, OrderKind, Position, Price, Ratio, Receipt, Side, Stop, StopKind, TokenId, TokenInfo } from "../hooks";
import { first } from "../lib/history";
import { type Rules, type Why, accountOf, costPerDay, level, liqDrift, liqPrice, maxMarket, maxWaiting, moved, plan, positionOf, profit, rulesOf, standing, stopKind } from "../lib/margin";
import { about, amount as shown, clean, fieldText, fixed, parseAmount, pct, shortStamp, stamp, typedStamp, units } from "../lib/num";
import { baseFloor, quoteCeil } from "../lib/price";
import { useKept, useLive } from "../lib/use";
import { type Pending, WHILE_ANY_DEVICE, WHILE_THIS_DEVICE, expiryWords, prices, stopWords, tokenLabel, usePage, words } from "../view";
import { EXPIRIES, dateTyped, expiryTime } from "./form";
import { Of, Pair, Tok } from "./token";

import "../margin.css";

/** The sheets of the margin account of one market. */
export type MarginSheet = { kind: "close"; market: MarketId } | { kind: "stops"; market: MarketId } | { kind: "move"; market: MarketId; dir: "in" | "out"; token?: TokenId };

type OrderType = "limit" | "market" | "stop";
const MAX_ORDERS = 256;
const asked = new URLSearchParams(typeof location === "undefined" ? "" : location.search);
/**
 * A limit that cannot wait because it would take the collateral itself: Max ends at the free part and a line names
 * Take profit. (`?v=1`: the other way it was drawn, the button itself offering the take profit; kept to compare.)
 */
const VARIANT = asked.get("v") === "1" ? 1 : 2;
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
const whyWords = (why: Why, r: Rules, token: string, places: number, now: number): string =>
    why.kind === "level" ? `Margin level would be ${times(why.after)}: ${times(r.needed)} needed`
    : why.kind === "borrow" ? `A waiting order can borrow up to ${upTo(why.most, places)} ${token}`
    : why.most > 0 ? `A waiting order can use up to ${upTo(why.most, places)} ${token}`
    // (under 1.25x nothing leaves the account for a waiting order: the level is the reason)
    : now < r.needed ? `Margin level ${times(now)}: ${times(r.needed)} needed`
    : `No free ${token} for a waiting order`; // prettier-ignore
/** What a loan costs a day, for reading: two digits that say something (0.24; 12.35; 0.0000063), in the token's places. */
const dayCost = (v: number, places: number): string => {
    if (!(v > 0)) return "0";
    const d = v >= 100 ? 0 : v >= 1 ? Math.min(places, 2) : Math.min(places, 1 - Math.floor(Math.log10(v))), k = 10 ** d; // prettier-ignore
    return Math.round(v * k) > 0 ? fixed(v, d) : "< " + fixed(1 / k, d);
};
const STOP_SET: Record<StopKind, string> = { STOP: "Stop loss set", TAKE_PROFIT: "Take profit set" };

/** THE MARGIN LEVEL as a small bar, from 1x to 2x and over, with a mark at what is needed (1.25x). `bar` false: the figure alone (where words say how it stands). */
export function LevelBar({ level: lv, rules, id, bar }: { level: number; rules: Rules; id?: string; bar?: boolean }) {
    const at = (v: number) => Math.max(0, Math.min(100, (v - 1) * 100)), st = standing(lv, rules); // prettier-ignore
    return (
        <span className={"lvl " + st} id={id} data-standing={st}>
            {bar !== false && <span className="lb" aria-hidden="true"><i style={{ width: (isFinite(lv) ? at(lv) : 0) + "%" }} /><u style={{ left: at(rules.needed) + "%" }} /></span>}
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
/** THE COLLATERAL: what the margin account of a market holds, of each of its two tokens. */
function Held({ acct, market: m }: { acct: { base: number; quote: number }; market: Market }) {
    const has = ([[acct.base, m.base], [acct.quote, m.quote]] as [number, TokenInfo][]).filter(([v]) => v > 0); // prettier-ignore
    return has.length ? <>{has.map(([v, t], i) => <Fragment key={t.id}>{i > 0 && " · "}<Of>{about(v, t.precision)} <Tok t={t} m={m} /></Of></Fragment>)}</> : <>—</>; // prettier-ignore
}
/**
 * A LOAN AND WHAT IT COSTS NOW. The money first: what is owed, and what a day of it costs in the token borrowed; the
 * rate after (`rate`). `m`: the market the loan is of (the token goes by its name there). `stack`: the cost on a line
 * of its own, where the row is narrow.
 */
function Loan({ owed, token, m, ppm, rate, stack, id, mark }: { owed: number; token: TokenInfo; m: Market; ppm: number | null | undefined; rate?: boolean; stack?: boolean; id?: string; mark?: Record<string, string> }) {
    const day = ppm != null && owed > 0 ? <>{dayCost(costPerDay(owed, ppm), token.precision)} <Tok t={token} m={m} /> a day</> : null;
    return (
        <b id={id} className={"loan" + (stack ? " stack" : "")} {...mark}>
            <span data-owed>{about(owed, token.precision)} <Tok t={token} m={m} /></span>
            {day && <span className="cost">{!stack && " · "}<span data-day>{day}</span>{rate && ppm != null && <> · <span data-yr><Rate ppm={ppm} /></span></>}</span>}
        </b>
    ); // prettier-ignore
}
/** THE LIQ. PRICE, an estimate; under it, small, how a day's interest moves it (toward the price: + for a long, − for a short). */
function Liq({ liq, drift, px, warn, id, mark }: { liq: number | null; drift: number | null; px: ReturnType<typeof prices>; warn?: boolean; id?: string; mark?: Record<string, string> }) {
    if (liq === null) return <b id={id} {...mark}>—</b>;
    const size = Math.abs(drift ?? 0), said = Number(px.text(size).replace(/,/g, "")) > 0 ? px.text(size) : about(size, 18);
    return (
        <span className="liq">
            <b id={id} className={warn ? "warnink" : ""} {...mark}>≈ {px.text(liq)}</b>
            {drift !== null && size > 0 && <small data-drift>{drift < 0 ? "−" : "+"}{said} a day</small>}
        </span>
    ); // prettier-ignore
}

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
    // (in a sentence: the two tokens' short names in this market, in words)
    const base = tokenLabel(market.base, page.markets, market), quote = tokenLabel(market.quote, page.markets, market); // prettier-ignore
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
    /** The Advanced fold is open: the person's choice for this visit to the market (kept nowhere). The page's own fold (form.tsx). */
    const [adv, setAdv] = useState(false);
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
    const rates = props.margin?.rate ?? null, drift = rates ? liqDrift(acct, rules, rates) : null; // prettier-ignore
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
        setAmount(""); setTotal(""); setMsg(""); setWorstTyped(false); setAdv(false); // prettier-ignore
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
        if (!given.current || !known || type === "stop" || !refPrice()) return;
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
    /**
     * WHY THE ORDER AS TYPED WOULD NOT GO NOW, in a trader's words (null: it would go), and whether what that comes of
     * is a control INSIDE THE ADVANCED FOLD: an order that only waits, at a price that would trade now; a market
     * order's worst price and its All or nothing.
     */
    const whyNot = (does: NonNullable<typeof q>): [string | null, boolean] => {
        if (type === "limit" && amount > 0n && does.minimum > 0n && amount < does.minimum) return [`Minimum ${px.base(does.minimum)} ${base} at this price`, false];
        if (type === "market" && does.refused === "order too small") return [`Minimum ${buy ? px.quote(does.least_take) + " " + quote : px.base(does.least_take) + " " + base}`, false];
        const why = amount > 0n ? reading(does).why : null;
        if (why) return [whyWords(why, rules, paidName, paid.precision, lv), false];
        if (!does.refused || does.refused === "over the margin limit") return [null, false];
        return [words(does.refused), type === "market" ? does.refused === "filled too little" || does.refused === "nothing done" : does.refused === "would cross"];
    };
    // (undefined: a reading has not come. A market order's price is its worst price, which is inside the fold; a stop has no fold.)
    const priceAsked: [string, boolean] = [noPrice, type === "market"];
    const says: [string | null, boolean] | undefined = read === undefined ? undefined : read === null ? priceAsked : type === "stop" ? [worstParsed === null ? "Enter a worst price" : null, false] : !q ? undefined : whyNot(q);
    const scope = `${page.user}:${market.id}:${side}:${type}:${kind}:${amount === 0n}`;
    const verdict = useKept(scope, says?.[0]), verdictFolded = useKept(scope, says?.[1]); // prettier-ignore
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
    /**
     * THE BUTTON IS OFF WHILE THE ORDER AS TYPED WOULD NOT GO, AND THE REASON IS ITS OWN WORDS (the page's rule,
     * form.tsx): no amount, "Enter an amount"; no price, "Enter a price"; otherwise what the reading says.
     */
    const trade = action === "trade";
    const [off, offFolded]: [string | null, boolean] = !trade ? [null, false] : full ? ["Order limit reached", false] : amount === 0n ? ["Enter an amount", false] : !priceText ? priceAsked : [verdict ?? null, !!verdict && !!verdictFolded];
    if (off) [goText, goClass] = [off, goClass + " why"];

    /**
     * THE ADVANCED FOLD, as the page's order form has it (form.tsx): a limit order's kind (no Lend here) and its
     * time, a market order's worst price and All or nothing. Closed at every load and market; closed, its line says
     * what is set inside it; it opens by itself when the button goes off for a reason whose cause is inside it. A
     * stop has no fold.
     */
    const setInside: string[] =
        type === "limit" ? [kind === "POST_ONLY" ? "Post only" : "", expires === "none" ? "" : expires === "custom" ? `expires ${shortStamp(expiry() ?? 0)}` : `expires in ${(EXPIRIES.find(([v]) => v === expires)?.[1] ?? "").toLowerCase()}`]
        : type === "market" ? [worstTyped && worst && worst !== autoWorst ? `worst price ${px.text(Number(worst))}` : "", whole ? "all or nothing" : ""]
        : []; // prettier-ignore
    const advSays = ["Advanced", ...(adv ? [] : setInside.filter((x) => x))];
    useEffect(() => {
        if (offFolded) setAdv(true);
    }, [offFolded]);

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
        const [no] = whyNot(reads);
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
        // (The button is off while it has a reason: no press comes here with one.)
        if (off !== null) return;
        setMsg("");
        setBusy(true);
        const refused = await place();
        setBusy(false);
        if (refused) setMsg(refused);
    };

    // ---- the lines under the fields
    const rate = buy ? props.margin?.rate.quote : props.margin?.rate.base;
    const got = buy ? market.base : market.quote;
    const coin = (v: number, t: TokenInfo) => <>{about(v, t.precision)} <Tok t={t} m={market} /></>; // prettier-ignore
    const collateral = <Held acct={acct} market={market} />;
    const restsQuote = q?.rests_at && q.rests > 0n ? quoteCeil(q.rests, q.rests_at) : 0n;
    const waitsNow = type === "limit" && !!q && q.rests > 0n;
    const sum = q ? (buy ? q.quote + q.fee + restsQuote : q.quote + restsQuote) : 0n;
    const feeText = q && q.fee > 0n ? (buy ? <>{px.quote(q.fee, px.qp)} <Tok t={market.quote} m={market} /></> : <>{px.base(q.fee, px.bp)} <Tok t={market.base} m={market} /></>) : null; // prettier-ignore
    // (v2: the account holds more of what the order pays with than can wait; the rest is sold at a price by a take profit)
    // (the line stands once the amount is at the most that can wait, or nothing can: until then it has nothing to answer)
    const moreAtAPrice = VARIANT === 2 && type === "limit" && !crosses && isFinite(lv) && acct[buy ? "quote" : "base"] > most * (buy ? typedPrice : 1) * 1.001 && (!(most > 0) || (Number(amountText) || 0) >= part(100) * 0.999);
    return (
        <section className="panel" id="form" data-mode="margin">
            <div className="seg modes" id="modes">
                <button aria-pressed={false} onClick={() => props.setMode("SPOT")}>Spot</button>
                <button aria-pressed={true}>Margin</button>
            </div>
            <div className="mhead" id="mhead" data-standing={st}>
                {acct.debtQuote > 0 && <div><span>Borrowed</span><Loan id="mowed" stack owed={acct.debtQuote} token={market.quote} m={market} ppm={rates?.quote} /></div>}
                {acct.debtBase > 0 && <div><span>Borrowed</span><Loan id={acct.debtQuote > 0 ? "mowed2" : "mowed"} stack owed={acct.debtBase} token={market.base} m={market} ppm={rates?.base} /></div>}
                <div><span>Collateral</span><span className="mcoll"><b id="mcoll">{page.user ? collateral : "—"}</b>{page.user && <button className="mini" id="mmove" onClick={() => props.open({ kind: "move", market: market.id, dir: "in" })}>Move</button>}</span></div>
                {/* (not well: the words stand where the bar would, and say what the bar showed) */}
                {st !== "none" && <div><span>Margin level</span><span className="mlv"><StandingTag lv={lv} rules={rules} /><LevelBar level={lv} rules={rules} id="mlevel" bar={st === "ok"} /></span></div>}
                {liq !== null && <div><span>Liq. price</span><Liq liq={liq} drift={drift} px={px} warn={st === "near"} id="mliqnow" /></div>}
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
                    <div className="inp"><input id="price" inputMode="decimal" autoComplete="off" placeholder="0" value={price} onChange={(e) => typePrice(e.target.value)} /><em><Tok t={market.quote} m={market} /></em></div>
                </label>
            )}
            <label className="fld">
                {/* (the most of the tab stands by the field it is typed in: what Max fills in) */}
                <span className="lrow"><span>Amount</span><span>{type === "stop" ? (buy ? "Position" : "To sell") : "Max"} <b id="mmax">{page.user && most > 0 ? coin(part(100), market.base) : "—"}</b></span></span>
                <div className="inp"><input id="amount" inputMode="decimal" autoComplete="off" placeholder="0" value={amountText} onChange={(e) => typeAmount(e.target.value)} /><em><Tok t={market.base} m={market} /></em></div>
            </label>
            <div className="pct">
                {[25, 50, 75, 100].map((p) => <button key={p} data-pct={p} onClick={() => fill(p)}>{p === 100 ? "Max" : p + "%"}</button>)}
            </div>
            {moreAtAPrice && (
                <div className="tpline" id="tpline"><span>{buy ? "Buy" : "Sell"} {most > 0 ? "the rest " : ""}at a price</span><button className="mini" id="totp" onClick={toTakeProfit}>Take profit</button></div>
            )}
            {type !== "stop" && (
                <label className="fld" id="f-total">
                    <span>Total</span>
                    <div className="inp"><input id="total" inputMode="decimal" autoComplete="off" placeholder="0" value={total} onChange={(e) => typeTotal(e.target.value)} /><em><Tok t={market.quote} m={market} /></em></div>
                </label>
            )}
            {/* THE ADVANCED FOLD (the page's own: form.tsx, ex.css): what an order seldom needs. A stop has none: its worst price is part of it. */}
            {type === "stop" && (
                <label className="fld" id="f-worst">
                    <span>Worst price</span>
                    <div className="inp"><input id="worst" inputMode="decimal" autoComplete="off" placeholder="0" value={worstShown} onChange={(e) => { setWorst(clean(e.target.value, px.typed)); setWorstTyped(true); setMsg(""); }} /><em><Tok t={market.quote} m={market} /></em></div>
                </label>
            )}
            {type !== "stop" && (
                <>
                    <button className="fold" id="adv" aria-expanded={adv} aria-controls="advbox" onClick={() => setAdv(!adv)}>{advSays.map((x, i) => <Fragment key={x}>{i > 0 && " "}<span className={i ? "set" : undefined}>{x}{i < advSays.length - 1 && " ·"}</span></Fragment>)}</button>
                    <div id="advbox" hidden={!adv}>
                        {adv && type === "limit" && (
                            <>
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
                            </>
                        )}
                        {adv && type === "market" && (
                            <>
                                <label className="fld" id="f-worst">
                                    <span>Worst price</span>
                                    <div className="inp"><input id="worst" inputMode="decimal" autoComplete="off" placeholder="0" value={worstShown} onChange={(e) => { setWorst(clean(e.target.value, px.typed)); setWorstTyped(true); setMsg(""); }} /><em><Tok t={market.quote} m={market} /></em></div>
                                </label>
                                <label className="check" id="f-whole">
                                    <input id="whole" type="checkbox" checked={whole} onChange={(e) => { setWhole(e.target.checked); setMsg(""); }} />
                                    <span>All or nothing</span>
                                </label>
                            </>
                        )}
                    </div>
                </>
            )}
            <div className="sum" id="mlines">
                {type === "limit" && expires !== "none" && expiry() !== null && <div className="note" id="exp-does">{expiryWords("ARMED", stamp(expiry() ?? 0)).says} {WHILE_ANY_DEVICE}</div>}
                {type === "stop" && parsed && <div className="note" id="stop-does">{stopWords(!buy, "ARMED", true, px.text(px.ratio(parsed.limit)))?.says} {WHILE_THIS_DEVICE}</div>}
                {type !== "stop" && (
                    <>
                        {does && does.step.repays > 0 && <div id="r-repay"><span>Repays</span><b id="repays">{coin(does.step.repays, got)} of your loan</b></div>}
                        {/* (a limit order's loan is taken when it is posted, not when it fills: "now") */}
                        {(!does || does.step.borrows > 0 || does.step.repays <= 0) && (
                            <div id="r-borrow"><span id="l-borrow">{does && does.step.borrows > 0 && waitsNow ? "Borrows now" : "Borrows"}</span>{does ? <Loan id="borrows" stack rate owed={does.step.borrows} token={paid} m={market} ppm={rate} /> : <b id="borrows">—</b>}</div>
                        )}
                        {/* (an order that is offered another way leaves the account as it is; one that would be refused has no liq. price to say, and
                            only where the level it would leave is the reason, a level) */}
                        <div id="r-after"><span>Margin level after</span>{does && action !== "offer" && (!does.why || does.why.kind === "level") ? <LevelBar level={does.level} rules={rules} id="mafter" /> : <b>—</b>}</div>
                        <div id="r-liq"><span>Liq. price</span><b id="mliq">{does?.liq && !does.why ? "≈ " + px.text(does.liq) : "—"}</b></div>
                        {type === "limit" && q && q.base > 0n && <div id="r-fills"><span>Fills to</span><b id="fills">{px.text(typedPrice)}</b></div>}
                        {type === "limit" && parsed && (!q || q.rests > 0n || amount === 0n) && <div id="r-rests"><span>Rests at</span><b id="rests" className="rest">{px.rests(parsed.shown)}</b></div>}
                        {type === "market" && <div id="r-avg"><span>Avg. price</span><b id="avg">{q && q.base > 0n ? px.text(px.ratio(q)) : "—"}</b></div>}
                        <div id="r-est"><span id="l-est">{buy ? "You pay" : "You get"}</span><b id="est">{amount && q && sum > 0n ? <>{type === "market" ? "≈ " : ""}{px.quote(sum, px.qp)} <Tok t={market.quote} m={market} /></> : "—"}</b></div>
                        {feeText && <div id="r-fee"><span id="l-fee">Fee {pct(market.fee_ppm)}</span><b id="fee">{feeText}</b></div>}
                    </>
                )}
            </div>
            <button id="go" className={goClass} disabled={busy || off !== null} onClick={() => void submit()}>{off === null && trade && type !== "stop" ? <>{buy ? "Buy " : "Sell "}<Tok t={market.base} m={market} /></> : goText}</button>
            {/* (what a press was answered with; not what the button says itself by now) */}
            <div id="msg" role="status">{msg === off ? "" : msg}</div>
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
    const id = position.market, { m, mm, rules, acct } = useAccount(id); // prettier-ignore
    if (!m || !acct) return null;
    const px = prices(m), P = px.pool || px.last; // prettier-ignore
    const waiting = orders.filter((o) => o.market === id && extras.find((e) => e.id === o.id)?.mode === "MARGIN");
    const pos = positionOf(acct, units(waiting.filter((o) => o.side === "SELL").reduce((t, o) => t + o.remaining, 0n), px.bp), P);
    if (!pos) return null;
    const long = pos.side === "LONG", lv = level(acct, P), liq = liqPrice(acct, rules), st = standing(lv, rules); // prettier-ignore
    const drift = mm ? liqDrift(acct, rules, mm.rate) : null;
    // what is owed, of each token: the position's own first
    const debts = [
        { owed: acct.debtQuote, token: m.quote, m, ppm: mm?.rate.quote },
        { owed: acct.debtBase, token: m.base, m, ppm: mm?.rate.base },
    ].filter((d) => d.owed > 0); // prettier-ignore
    if (!long) debts.reverse();
    const entry = position.entry ? px.ratio(position.entry) : null;
    const pl = entry && pos.size > 0 ? profit(pos.side, pos.size, entry, P) : null;
    const set = armed(stops, id), sl = set.find((s) => s.kind !== "TAKE_PROFIT"), tp = set.find((s) => s.kind === "TAKE_PROFIT"); // prettier-ignore
    // (what is over 1.25x by less than can be said is not offered)
    const canTake = lv > rules.needed + 0.0005;
    const signed = (v: number) => (v < 0 ? "−" : "+") + about(Math.abs(v), m.quote.precision, 2);
    return (
        <article className="pos" data-pos={id} data-standing={st} data-side={pos.side}>
            <header>
                <b className="pm"><Pair m={m} /></b>
                <span className={"tag " + (long ? "b" : "s")} data-dir>{long ? "Long" : "Short"}</span>
                <span className="psize" data-size>{about(pos.size, m.base.precision)} <Tok t={m.base} m={m} /></span>
                {waiting.length > 0 && <span className="tag wait" data-waiting>{waiting.length === 1 ? "1 waiting order" : waiting.length + " waiting orders"}</span>}
                <span className="sp" />
                <span className="ppl"><small>Profit / loss</small><b data-pl className={pl === null ? "" : pl < 0 ? "down" : "up"}>{pl === null || !entry ? "—" : <>{pl < 0 ? "▼ " : "▲ "}{signed(pl)} <Tok t={m.quote} m={m} /> <i>{pl < 0 ? "−" : "+"}{Math.abs((pl / (entry * pos.size)) * 100).toFixed(2)}%</i></>}</b></span>
            </header>
            <div className="plevel"><span>Margin level</span><LevelBar level={lv} rules={rules} /><StandingTag lv={lv} rules={rules} /></div>
            <div className="pgrid">
                <div className="stat"><small>Entry price</small><b data-entry>{entry ? px.text(entry) : "—"}</b></div>
                <div className="stat"><small>Price</small><b>{px.text(P)}</b></div>
                <div className="stat"><small>Liq. price</small><Liq liq={liq} drift={drift} px={px} warn={st === "near"} mark={{ "data-liq": "" }} /></div>
                <div className="stat"><small>Collateral</small><b data-coll><Held acct={acct} market={m} /></b></div>
                {debts.map((d, i) => <div className="stat wide" key={d.token.id}><small>Borrowed</small><Loan {...d} rate stack mark={i === 0 ? { "data-borrowed": "" } : undefined} /></div>)}
                <div className="stat"><small>Stop loss</small><b data-sl>{sl ? px.text(px.ratio(sl.trigger)) : "—"}</b></div>
                <div className="stat"><small>Take profit</small><b data-tp>{tp ? px.text(px.ratio(tp.trigger)) : "—"}</b></div>
            </div>
            {/* a waiting order that carries a loan: the loan was taken when it was posted, and costs while it waits */}
            {waiting.map((o) => {
                const lent = extras.find((e) => e.id === o.id)?.borrowed ?? 0n, sell = o.side === "SELL", t = sell ? m.base : m.quote; // prettier-ignore
                if (lent <= 0n) return null;
                return (
                    <div className="pwait" key={String(o.id)} data-wait={String(o.id)}>
                        <span className="pwo"><span className={"tag " + (sell ? "s" : "b")}>{sell ? "Sell" : "Buy"}</span> <Of>{px.base(sell ? o.remaining : baseFloor(o.remaining, o.price))} <Tok t={m.base} m={m} /></Of> at {px.grid(o.price)}</span>
                        <span className="stat"><small>Borrowed for this order</small><Loan owed={units(lent, t.precision)} token={t} m={m} ppm={sell ? mm?.rate.base : mm?.rate.quote} /></span>
                    </div>
                ); // prettier-ignore
            })}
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

/**
 * The frame of a sheet, as the page's own (dialogs.tsx): while the sheet knows what it would send would be refused
 * its button is off and the reason stands in the sheet's message line (`why`); what a press was answered with stands
 * there before it, until something in the sheet is changed.
 */
function Frame(props: { title: ReactNode; ok: string; done: string; why?: string | null; disabled?: boolean; close: () => void; send: () => Promise<Receipt> | null; children: ReactNode }) {
    const page = usePage();
    const ref = useRef<HTMLDialogElement>(null);
    const [msg, setMsg] = useState("");
    const [busy, setBusy] = useState(false);
    useEffect(() => {
        const d = ref.current;
        if (d && !d.open) d.showModal?.();
    }, []);
    const why = props.why ?? null;
    const go = async () => {
        if (why !== null) return;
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
                <div id="dmsg" role="status" className={!msg && why !== null ? "why" : undefined}>{msg || why}</div>
                <div className="foot">
                    <button type="button" className="ghost" value="no" onClick={props.close}>Cancel</button>
                    <button type="submit" className="primary" id="ok" disabled={busy || props.disabled || why !== null}>{props.ok}</button>
                </div>
            </form>
        </dialog>
    ); // prettier-ignore
}
const Seg = <T extends string | number>({ id, items, value, set }: { id: string; items: [T, ReactNode][]; value: T; set: (v: T) => void }) => (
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
    const b = <Tok t={m.base} m={m} />, qn = <Tok t={m.quote} m={m} />; // prettier-ignore
    const does = q && q.base > 0n ? plan(acct, side, { base: units(q.base, px.bp), quote: units(q.quote, px.qp), fee: units(q.fee, long ? px.bp : px.qp) }, null, 0, P, rules) : null;
    const clear = !!does && !isFinite(does.level);
    const why = q && q.base === 0n ? words(q.refused ?? "nothing done") : null;
    return (
        <Frame title={<>Close <Pair m={m} /> {long ? "long" : "short"}</>} ok={of === 100 ? "Close position" : `Close ${of}%`} done={of === 100 ? "Position closed" : "Position reduced"} why={why} disabled={!does} close={close}
            send={() => (order ? hooks.take(id, side, order.amount, order.limit, 0n, "MARGIN") : null)}>
            <Seg id="c-part" items={[[25, "25%"], [50, "50%"], [75, "75%"], [100, "All"]]} value={of} set={setOf} />
            <div className="sum">
                <div><span>{long ? "Sells" : "Buys"}</span><b id="c-amount">{q && q.base > 0n ? px.base(q.base) : px.base(amount)} {b}</b></div>
                <div><span>{long ? "For" : "Pays"}</span><b id="c-for">{q && q.base > 0n ? <>≈ {px.quote(long ? q.quote : q.quote + q.fee, 2)} {qn}</> : "—"}</b></div>
                <div><span>Avg. price</span><b id="c-avg">{q && q.base > 0n ? px.text(px.ratio(q)) : "—"}</b></div>
                <div><span>Fee {pct(m.fee_ppm)}</span><b id="c-fee">{q && q.fee > 0n ? <>{long ? px.base(q.fee) : px.quote(q.fee)} {long ? b : qn}</> : "—"}</b></div>
                <div><span>Repays</span><b id="c-repays">{does ? <>{about(does.step.repays, long ? px.qp : px.bp, long ? 2 : 0)} {long ? qn : b}</> : "—"}</b></div>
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
    const t = token === m.base.id ? m.base : m.quote, which = token === m.base.id ? "base" : "quote", name = <Tok t={t} m={m} />; // prettier-ignore
    const row = held.find((x) => x.token.id === token);
    const max = into ? (balances.find((x) => x.token.id === token)?.spot ?? 0n) : (row?.movable ?? 0n), has = row?.amount ?? 0n; // prettier-ignore
    const v = parseAmount(text, t.precision), lv = level(acct, P); // prettier-ignore
    const does = v > 0n ? moved(acct, which, units(v, t.precision), into, P, rules) : null;
    const after = does ? level(does.after, P) : lv, liq = liqPrice(does?.after ?? acct, rules); // prettier-ignore
    // (taking out: off while nothing of what the account holds is free, and for an amount over what is)
    const why =
        !into && has > 0n && max === 0n ? `Margin level ${times(lv)}: ${times(rules.needed)} needed`
        : v > max ? (into ? "Not enough balance" : v <= has ? `Margin level would be ${times(after)}: ${times(rules.needed)} needed` : `Only ${shown(has, t.precision)} ${tokenLabel(t, page.markets, m)} in margin`)
        : null; // prettier-ignore
    return (
        <Frame title={<><Pair m={m} /> margin</>} ok={into ? "Add collateral" : "Take out"} done={into ? "Collateral added" : "Taken out"} why={why} disabled={v === 0n} close={close}
            send={() => (v > 0n ? (into ? hooks.to_margin(id, token, v) : hooks.to_spot(id, token, v)) : null)}>
            <Seg id="mv-dir" items={[["in", "Spot → Margin"], ["out", "Margin → Spot"]]} value={dir} set={(d) => { setDir(d); setText(""); }} />
            <Seg id="mv-token" items={[[m.quote.id, <Tok key="q" t={m.quote} m={m} />], [m.base.id, <Tok key="b" t={m.base} m={m} />]]} value={token} set={(x) => { setToken(x); setText(""); }} />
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
    const b = <Tok t={m.base} m={m} />, q = <Tok t={m.quote} m={m} />, fee = (2 * m.fee_ppm) / 1e6; // prettier-ignore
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
        <Frame title={<>Stop / take profit · <Pair m={m} /></>} ok="Set" done="Set" why={why} disabled={!changed.length} close={close} send={send}>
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

/**
 * OPEN ORDERS: under a waiting order of the Margin account, the loan it carries (taken when it was posted) with what
 * that costs a day, and what its cancel pays back (`repays`: `cancelRepays`). Nothing where there is neither.
 */
export function OrderLoanRow({ order, extra, market, repays, span }: { order: Order; extra: OrderExtra | undefined; market: Market; repays: Repays | null; span: number }) {
    const page = usePage(), lent = extra?.mode === "MARGIN" ? (extra.borrowed ?? 0n) : 0n; // prettier-ignore
    const mm = useLive(`mg-mkt:${market.id}`, lent > 0n ? () => page.hooks.margin_market(market.id) : null) ?? null;
    if (lent <= 0n && !repays) return null;
    const sell = order.side === "SELL", t = sell ? market.base : market.quote; // prettier-ignore
    return (
        <tr className="oloan" data-loan={String(order.id)}>
            <td colSpan={span}>
                <div className="oline">
                    <span>{lent > 0n && <>Borrowed for this order <Loan owed={units(lent, t.precision)} token={t} m={market} ppm={sell ? mm?.rate.base : mm?.rate.quote} /></>}</span>
                    {repays && <span data-repays={String(order.id)}>Cancel repays <b>{repays.drawn}</b></span>}
                </div>
            </td>
        </tr>
    ); // prettier-ignore
}
/**
 * OPEN ORDERS: what cancelling a waiting order of the Margin account pays back of the loan: what comes back of its
 * token, up to what is owed of it. Null: nothing (not of the Margin account, or nothing is owed of that token).
 * `drawn`: for the order's row; `words`: for the notice of the cancel, the token by the same short name.
 */
export type Repays = { words: string; drawn: ReactNode };
export function cancelRepays(order: Order, extra: OrderExtra | undefined, market: Market, positions: Position[], markets: Market[]): Repays | null {
    if (extra?.mode !== "MARGIN") return null;
    const sell = order.side === "SELL", t = sell ? market.base : market.quote; // prettier-ignore
    const owed = positions.find((p) => p.market === market.id)?.borrowed[sell ? "base" : "quote"] ?? 0n;
    const back = owed < order.remaining ? owed : order.remaining;
    if (back <= 0n) return null;
    const amount = about(units(back, t.precision), t.precision);
    return { words: `${amount} ${tokenLabel(t, markets, market)}`, drawn: <Of>{amount} <Tok t={t} m={market} /></Of> };
}
/**
 * HISTORY: a forced cover. For its row's cells Amount and Fee (`coverCells`): how much was sold (or bought back), and
 * its charge as its own figure, with its rate. Under its row (`CoverRow`), as wide as the table, so that no column is
 * wider for it: that it was sold (or bought), and what of the loan that repaid; where the row is narrow and has no
 * Price and no Fee, those too.
 */
const coverCharge = (e: Entry, m: Market): ReactNode => (e.fee ? <>{dayCost(units(e.fee, m.quote.precision), m.quote.precision)} <Tok t={m.quote} m={m} /></> : null);
export function coverCells(e: Entry, m: Market): [ReactNode, ReactNode] {
    const px = prices(m), charge = coverCharge(e, m); // prettier-ignore
    // (written as the page writes a trade's cells: the table says where a cell may take a second line)
    return [
        <>{e.base ? px.base(e.base) : "—"} <Tok t={m.base} m={m} /></>,
        charge ? <>{charge}{e.quote ? <span className="l2" data-charge>{pct(Math.round((Number(e.fee) * 1e6) / Number(e.quote)))}</span> : null}</> : "—",
    ]; // prettier-ignore
}
export function CoverRow({ e, m, span }: { e: Entry; m: Market; span: number }) {
    const px = prices(m), t = e.token === m.base.id ? m.base : m.quote, charge = coverCharge(e, m); // prettier-ignore
    return (
        <tr className="oloan" data-cover={String(e.seq)}>
            <td colSpan={span}>
                <div className="oline">
                    <span data-repaid>{e.side === "SELL" ? "Sold" : "Bought"} to repay <b><Of>{about(units(e.amount, t.precision), t.precision)} <Tok t={t} m={m} /></Of></b></span>
                    <span className="show-n" data-cover-n>at {e.avg ? px.text(px.ratio(e.avg)) : "—"}{charge && <> · charge <Of>{charge}</Of></>}</span>
                </div>
            </td>
        </tr>
    ); // prettier-ignore
}

/** For the Balances tab: what the open market's margin account holds of a token, or nothing where it is not one of its two. */
export const marginOf = (market: Market, held: MarginBalance[], token: TokenInfo): bigint | null => (token.id === market.base.id || token.id === market.quote.id ? (held.find((x) => x.token.id === token.id)?.amount ?? 0n) : null);

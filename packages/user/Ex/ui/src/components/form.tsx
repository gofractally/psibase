// THE ORDER FORM. A person types any price and any amount; nothing typed is
// ever sent back to be fixed. The preview under the fields says what the
// order would do now: what fills, where the rest rests (the grid price back
// from what was typed), what is returned. Refusals are the service's own,
// shown in a person's words: while an order would be refused now the button
// is off and says why itself, before any press.
import { Fragment, type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import type { Balance, Level, MarginBalance, Market, Mode, OrderInput, OrderKind, Ppm, Price, Quantity, Quote, Ratio, Side } from "../hooks";
import { clean, fieldText, parseAmount, pct, shortStamp, stamp, typedStamp, typedTime, units } from "../lib/num";
import { quoteFloor, withinReach } from "../lib/price";
import { first } from "../lib/history";
import { unreadSaid } from "../lib/failure";
import { useKept, useLive } from "../lib/use";
import { type Pending, WHILE_ANY_DEVICE, WHILE_THIS_DEVICE, expiryWords, noBalances, prices, stopWords, tokenLabel, usePage, words } from "../view";
import { Answer, type Answered, calmly, useUnread } from "./answer";
import { Figure } from "./figure";
import { Tok } from "./token";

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

/**
 * THE FEE LINE OF AN ORDER (the spot form's, the margin form's, and the Close sheet's: `at` is put before its ids
 * there), from the plugin's quote. The quote's `fee` is all the trade is charged: "Fee" with the market's rate beside
 * it, and the figure. WHERE THE QUOTE SAYS A SURCHARGE (the pool charges over the fee; it is inside `fee`): the figure
 * is not that rate of the trade, so the label is "Fee" alone, and right under it "of which surcharge" with the quote's
 * own figure, in the same token, written the same way (`write`). Nothing is subtracted and nothing divided. No fee:
 * nothing is drawn (`dash`: the line with a dash, where the lines of a sheet stand before their figures come).
 */
export function FeeLines({ q, rate, write, at = "", dash = false }: { q: Pick<Quote, "fee" | "surcharge"> | null | undefined; rate: Ppm; write: (atoms: Quantity) => ReactNode; at?: string; dash?: boolean }) {
    const fee = q && q.fee > 0n ? q.fee : null, over = fee !== null && !!q && q.surcharge > 0n; // prettier-ignore
    if (fee === null && !dash) return null;
    return (
        <>
            <div id={at + "r-fee"}><span id={at + "l-fee"}>{over ? "Fee" : `Fee ${pct(rate)}`}</span><b id={at + "fee"}>{fee !== null ? write(fee) : "—"}</b></div>
            {over && <div id={at + "r-surcharge"} className="of"><span id={at + "l-surcharge"}>of which surcharge</span><b id={at + "surcharge"}>{write(q.surcharge)}</b></div>}
        </>
    ); // prettier-ignore
}

/**
 * THE KEPT BOX IS WHERE WHAT IS IN VIEW ENDS. The order button's box stays at the window's bottom edge and the form
 * scrolls under it (ex.css `.gobox`). So that no control is brought there, the window is told the box's real height
 * as its scroll padding (`--kept`: measured, and again whenever the box changes its size, as it does with what a
 * press was answered and with what a refusal offers; a few points more, for the ring of the field that has the
 * focus). A control that anything scrolls to then stands wholly above the box, never under it. Where the box is not
 * kept (ex.css), the padding is none.
 */
const keep = (box: HTMLElement | null) => {
    if (box) document.documentElement.style.setProperty("--kept", getComputedStyle(box).position === "sticky" ? `${box.offsetHeight + 4}px` : "0px");
};

/**
 * A MARKET ORDER'S TOTAL IS THE QUOTE'S: what the order would trade for, as the plugin says it. Never the amount at
 * the best offer's price: the pool may trade before the book, at another price, and the box would say a figure the
 * order does not have. THE AMOUNT TYPED: the box is the quote's figure, and follows it. THE TOTAL TYPED: the amount is
 * what that total trades for at the quote's own average price, worked out again from the quote of each amount (a few
 * times at the most) until it stands. `last`: which of the two the person gave last.
 */
export function useMarketTotal(on: boolean, q: Quote | null | undefined, form: { last: { current: "amount" | "total" | null }; amount: Quantity; total: string; bp: number; qp: number; write: (v: number) => string; setAmount: (text: string) => void; setTotal: (text: string) => void }) {
    const tries = useRef({ of: "", n: 0 });
    useEffect(() => {
        if (!on || !q) return;
        if (form.last.current === "amount") return form.setTotal(q.base > 0n ? form.write(units(q.quote, form.qp)) : "");
        if (form.last.current !== "total") return;
        if (tries.current.of !== form.total) tries.current = { of: form.total, n: 0 };
        const want = parseAmount(form.total, form.qp);
        if (want <= 0n || q.base <= 0n || q.quote <= 0n || q.returned > 0n || tries.current.n >= 4) return;
        const next = (want * q.base) / q.quote;
        if (next <= 0n || next === form.amount) return;
        tries.current.n++;
        form.setAmount(fieldText(next, form.bp));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [on, q]);
}

/**
 * The form's kept box: the ref the form gives to it (see `keep`). AND A CONTROL OF THE FORM THAT TAKES THE FOCUS IS
 * BROUGHT WHOLLY ABOVE THE BOX by the page itself (a browser brings what has the focus its own way: one of them only
 * the line that is typed in, leaving the field's edge under the box): at once where a key or the page gave the focus;
 * where a press did, a field that is typed in once the press is over, for nothing moves under a finger that is down.
 */
export function useKeptBox() {
    const box = useRef<HTMLDivElement>(null);
    useLayoutEffect(() => {
        const el = box.current, form = el?.parentElement; // prettier-ignore
        if (!el || !form) return;
        keep(el);
        const sized = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => keep(el));
        sized?.observe(el);
        let pressing = false;
        const bring = () => {
            const at = document.activeElement;
            if (!(at instanceof HTMLElement) || !form.contains(at) || el.contains(at)) return;
            keep(el);
            at.scrollIntoView?.({ block: "nearest" });
        };
        const focus = () => { if (!pressing) bring(); }; // prettier-ignore
        const down = () => { pressing = true; }; // prettier-ignore
        const up = () => { pressing = false; }; // prettier-ignore
        const click = (e: MouseEvent) => {
            pressing = false;
            if (e.target instanceof HTMLInputElement && e.target === document.activeElement && e.target.type !== "checkbox") bring();
        };
        form.addEventListener("focusin", focus);
        form.addEventListener("pointerdown", down, true);
        form.addEventListener("click", click);
        window.addEventListener("pointerup", up, true);
        window.addEventListener("pointercancel", up, true);
        return () => {
            sized?.disconnect();
            form.removeEventListener("focusin", focus);
            form.removeEventListener("pointerdown", down, true);
            form.removeEventListener("click", click);
            window.removeEventListener("pointerup", up, true);
            window.removeEventListener("pointercancel", up, true);
            document.documentElement.style.removeProperty("--kept");
        };
    }, []);
    return box;
}
/**
 * WHAT A PRESS OR A CHOICE HAS JUST OPENED IS BROUGHT INTO VIEW (the fields of Advanced, the date of "A date", the
 * fields an order type adds): no further than it needs, and wholly above the kept box (the window's scroll padding).
 * `shows`: what is open at that place now, "" for nothing. The place is scrolled to when that changes to something;
 * never when the page opens, and never by what the network brings.
 */
export function useShown(id: string, shows: string) {
    const was = useRef(shows);
    useLayoutEffect(() => {
        if (shows && shows !== was.current) {
            keep(document.getElementById("gobox"));
            document.getElementById(id)?.scrollIntoView?.({ block: "nearest" });
        }
        was.current = shows;
    }, [id, shows]);
}

export function OrderForm(props: {
    market: Market; book: Level[]; balances: Balance[]; marginBalances: MarginBalance[]; orderCount: number;
    mode: Mode; setMode: (m: Mode) => void;
    /**
     * THE MARKET'S MARGIN IS OPEN (the page says so from what the plugin says of the market): the form offers Spot /
     * Margin. Not open: the switch is not offered at all. No flag of the build is asked.
     */
    marginOpen?: boolean;
    /** A price picked in the book. */
    picked: { price: Price; n: number } | null;
    onPending: (p: Pending | null, key: number) => void;
    /** A lend order being typed: its price, for the depth chart. */
    onLendPreview: (price: number | null) => void;
    onPlaced: (rested: boolean) => void;
}) {
    const { market, book, mode } = props; // prettier-ignore
    const page = usePage(), { hooks, features, settings } = page, px = prices(market); // prettier-ignore
    const base = tokenLabel(market.base, page.markets, market), quote = tokenLabel(market.quote, page.markets, market); // prettier-ignore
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
    /** The Advanced fold is open: the person's choice for this visit to the market (kept nowhere). */
    const [adv, setAdv] = useState(false);
    const [expAt, setExpAt] = useState("");
    const [msg, setMsg] = useState<Answered>("");
    const [busy, setBusy] = useState(false);
    const nextKey = useRef(1);
    const kept = useKeptBox();
    useShown("adv", type === "stop" ? "" : "fold");
    useShown("advbox", adv && type !== "stop" ? type : "");
    useShown("f-expat", adv && type === "limit" && expires === "custom" ? "date" : "");
    const buy = side === "BUY", mg = mode === "MARGIN", sharesMarket = page.markets.some((m) => m.share_token === market.base.id); // prettier-ignore

    const bestOf = (s: "BUY" | "SELL") => book.find((l) => l.side === s)?.price ?? null;
    const bestNumber = (s: "BUY" | "SELL") => { const p = bestOf(s); return p ? px.num(p) : 0; }; // prettier-ignore
    // (A price has the places that say something at its size, whatever the quote token's own; a total is an amount of the quote token.)
    const priceField = (v: number) => (v ? String(+v.toFixed(Math.max(px.decimals, 2))) : "");
    const totalField = (v: number) => (v ? String(+v.toFixed(Math.min(px.qp, Math.max(px.decimals, 2)))) : "");
    /** The person has typed a price: it is theirs, and is not replaced. */
    const typed = useRef(false);
    /** Which of the amount and the total the person gave last: the other is worked out from it. */
    const last = useRef<"amount" | "total" | null>(null);

    // A new market: the form starts from the best price of the side, once the book is known.
    const known = book.length > 0;
    useEffect(() => {
        typed.current = false;
        setAmount(""); setTotal(""); setMsg(""); setWorstTyped(false); setAdv(false); // prettier-ignore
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
    // The (i)'s note is closed by a press anywhere else. (Not every browser gives a pressed button the focus: that the
    // (i) loses it is not enough, and the note would stay over the fold's line.)
    useEffect(() => {
        if (!info) return;
        const close = (e: Event) => {
            if (!(e.target instanceof Element && e.target.closest("#kindinfo"))) setInfo(false);
        };
        document.addEventListener("pointerdown", close);
        return () => document.removeEventListener("pointerdown", close);
    }, [info]);
    // Margin is not for a market on pool shares; a stop is the Spot account's.
    useEffect(() => {
        if (mg && type === "stop") setType("limit");
        if (mg && (sharesMarket || !features.stage2)) props.setMode("SPOT");
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [mg, sharesMarket, features.stage2, type]);

    // ---- what was typed, as the plugin reads it
    const amount = parseAmount(amountText, px.bp);
    // (A reading of a price: undefined while the plugin has not answered; null: it answered that this is no price.)
    const parsed = useLive(`pp:${market.id}:${side}:${price}`, type !== "market" && price ? () => hooks.parse_price(market.id, side, price) : null);
    // a market order's worst price: from what is offered now, unless the person typed one
    const autoWorst = useMemo(() => {
        const ref = bestNumber(buy ? "SELL" : "BUY") || px.last;
        return priceField(ref * (buy ? 1 + settings.tolerance / 1e6 : 1 - settings.tolerance / 1e6));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [book, buy, px.last, settings.tolerance]);
    // (a field the person has emptied stays empty for them to type in; until they have, the order goes by the price worked out)
    const worstShown = worstTyped ? worst : autoWorst, worstText = worstShown || autoWorst; // prettier-ignore
    const worstParsed = useLive(`pw:${market.id}:${side}:${worstText}`, type === "market" && worstText ? () => hooks.parse_price(market.id, side, worstText) : null);

    const limit: Ratio | null = type === "market" ? (worstParsed?.limit ?? null) : (parsed?.limit ?? null);
    const expiry = () => expiryTime(expires, expAt, hooks.now());
    const order: OrderInput | null = limit && type !== "stop" ? { market: market.id, mode, side, amount, limit, kind: type === "market" ? "STANDARD" : kind, expires: null, auto: true } : null;
    const atLeast = type === "market" ? (whole ? amount : 0n) : null;
    const q = useLive(`q:${key(order)}:${atLeast}`, order ? () => hooks.quote(order, atLeast) : null);
    // (A reading that refuses says why, and not what the order would have done. How much there is inside the worst price,
    // where the whole of the order is not there, is the reading of the same order filled as far as it goes.)
    const part = useLive(`qp:${key(order)}`, order && q?.refused === "filled too little" ? () => hooks.quote(order, 0n) : null);
    const mq = useLive(`mq:${key(order)}:${atLeast}`, order && features.stage2 && (mg || kind === "LEND") ? () => hooks.margin_quote(order, atLeast) : null);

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

    const lendPrice = features.stage2 && type === "limit" && kind === "LEND" && !mg && q?.rests_at && q.base === 0n ? px.num(q.rests_at) : null;
    useEffect(() => {
        props.onLendPreview(lendPrice);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [lendPrice]);

    // ---- the fields
    const refPrice = () => (type === "market" ? bestNumber(buy ? "SELL" : "BUY") || px.last : Number(price) || 0);
    const typePrice = (text: string) => {
        const v = clean(text, px.typed);
        typed.current = true;
        setPrice(v); setMsg(""); // prettier-ignore
        const a = Number(amountText) || 0;
        if (a) setTotal(totalField(a * (Number(v) || 0)));
    };
    // (a market order's total is its quote's, `useMarketTotal`: the page works none out at the best offer's price)
    /** The reading that has the order's figures: of an order that must fill whole and does not, the one of as far as it goes. */
    const said = q?.refused === "filled too little" && part ? part : q;
    const typeAmount = (text: string) => {
        const v = clean(text, px.bp);
        last.current = "amount";
        setAmount(v); setMsg(""); // prettier-ignore
        if (type !== "market") setTotal(totalField((Number(v) || 0) * refPrice()));
        else if (!(Number(v) > 0)) setTotal("");
    };
    const typeTotal = (text: string) => {
        const v = clean(text, px.qp), p = refPrice(), traded = type === "market" && said && said.base > 0n && said.quote > 0n ? said : null; // prettier-ignore
        last.current = "total";
        setTotal(v); setMsg(""); // prettier-ignore
        // (a market order: at the average price of the quote in hand, where there is one; the quote of that amount then says it better)
        const a = traded ? (parseAmount(v, px.qp) * traded.base) / traded.quote : p ? parseAmount(String(((Number(v) || 0) / p).toFixed(Math.min(px.bp, 8))), px.bp) : 0n;
        setAmount(traded ? (a > 0n ? fieldText(a, px.bp) : "") : p ? fieldText(a, px.bp) : "");
    };
    const typeWas = useRef(type);
    useEffect(() => {
        if (typeWas.current === type) return;
        typeWas.current = type;
        const a = Number(amountText) || 0;
        if (!a || type === "stop") return;
        last.current = "amount";
        if (type === "limit") setTotal(totalField(a * (Number(price) || 0)));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [type]);
    useMarketTotal(type === "market", said, { last, amount, total, bp: px.bp, qp: px.qp, write: totalField, setAmount, setTotal });

    // ---- what the person has
    const held = (id: number) => (mg ? (props.marginBalances.find((b) => b.token.id === id)?.amount ?? 0n) : (props.balances.find((b) => b.token.id === id)?.spot ?? 0n));
    const have = buy ? held(market.quote.id) : held(market.base.id);
    const nothingHeld = mg ? !props.marginBalances.some((b) => b.amount > 0n) : !props.balances.some((b) => b.spot > 0n || b.in_orders > 0n);
    // THE BALANCES COULD NOT BE READ (`NO_BALANCES`, view.ts): that is not "nothing held". No figure of them is drawn,
    // no Deposit is offered as to an empty account, Max fills nothing, and the button is off and says so.
    const lost = noBalances(page.unread.balances);
    /**
     * MAX, AND A PART OF IT. At the press, the page's own figure of the most: what is held, at the price the order
     * would go at, with room for a market order's fee. THE PLUGIN'S QUOTE IS THEN THE JUDGE OF IT (of a spot order the
     * plugin says no most of its own): where its reading of that order takes more than is held (what the exchange
     * charges over the fee after a forced cover, a fee rounded up at more than one price), the amount is cut in that
     * measure and read again, a few times at most. So Max is an amount the plugin's reading passes, and a part is
     * that part of it. A reading that comes after the person has typed or pressed anything in the form, or after the
     * order's market, side, type or price is another, changes nothing (`touched`).
     */
    const touched = useRef(0);
    useEffect(() => void touched.current++, [market.id, mode, side, type, price]);
    const fill = async (part: number) => {
        if (!page.user) return;
        const p = refPrice(), fee = type === "market" ? 1 + (2 * market.fee_ppm) / 1e6 : 1, turn = touched.current; // prettier-ignore
        const a = buy ? (p ? Number(have) / 10 ** px.qp / p / fee : 0) : Number(have) / 10 ** px.bp / fee;
        const write = (most: number) => {
            const v = Math.floor(most * (part / 100) * 1e6) / 1e6;
            last.current = "amount";
            setAmount(v ? String(v) : "");
            if (type !== "market" || !v) setTotal(totalField(v * p));
            setMsg("");
        };
        let most = Math.floor(a * 1e6) / 1e6;
        write(most);
        if (mg || !limit || type === "stop") return;
        for (let i = 0; i < 4 && most > 0; i++) {
            const reads = await first(hooks.quote({ market: market.id, mode, side, amount: parseAmount(String(most), px.bp), limit, kind: type === "market" ? "STANDARD" : kind, expires: null, auto: true }, type === "market" ? 0n : null));
            if (touched.current !== turn || reads.unread !== undefined || reads.at_most <= have) return;
            most = Math.max(0, Math.floor(((most * Number(have)) / Number(reads.at_most)) * 1e6 - i) / 1e6);
            write(most);
        }
    };

    // ---- the preview
    // (what the trade is charged, in the token handed over: a purchase the quote token, a sale the base)
    const charged = (atoms: Quantity) => (buy ? px.quote(atoms, px.qp) + " " + quote : px.base(atoms, px.bp) + " " + base);
    // YOU PAY IS THE QUOTE'S: what the order takes, as the plugin says it (the trade, the fee and what is charged over
    // it, what waits): no sum of the page's. YOU GET, of a sale, is in the other token, which the quote says no one
    // figure of: what it trades for, and what the part that waits would bring at its price.
    const sum = q ? (buy ? q.at_most : q.quote + (q.rests_at && q.rests > 0n ? quoteFloor(q.rests, q.rests_at) : 0n)) : 0n;
    // WHAT IS TOO SMALL. A limit order is held by the minimum of its price (one grid position). A market order (a take) is
    // held by the exchange's least ALONE: what it hands over, its fee with it, in the token it pays with. Either is said
    // with its figure while the amount is typed.
    const taking = type === "market" && !mg;
    const underMinimum = (does: Quote) => !taking && amount > 0n && does.minimum > 0n && amount < does.minimum;
    const under = !!q && underMinimum(q);
    const tooSmall = (does: Quote): string | null => {
        if (underMinimum(does)) return `Minimum ${px.base(does.minimum)} ${base}`;
        if (taking && amount > 0n && does.refused === "order too small") return `Minimum ${buy ? px.quote(does.least_take) + " " + quote : px.base(does.least_take) + " " + base}`;
        return null;
    };
    /**
     * WHY THE ORDER AS TYPED WOULD NOT GO NOW, in a person's words; null: it would go. `does`: the plugin's reading of
     * the order; `fits`: its reading of the same order filled as far as it goes, read where the whole of it is refused.
     * THE ONE PLACE THESE WORDS ARE MADE: they are the button's own words while they hold, and it is off; a press made
     * before the reading had come is answered with the same. They are short: the button says them on one line.
     */
    const whyNot = (does: Quote, fits: Quote | null): string | null => {
        // (a reading that could not be had says nothing of the order: the page's words for what failed the read)
        if (does.unread !== undefined) return unreadSaid(does.unread).text;
        const small = tooSmall(does);
        if (small || !does.refused) return small;
        if (does.refused === "insufficient funds") return `Not enough ${buy ? quote : base}`;
        if (does.refused !== "filled too little") return words(does.refused);
        // (what is there to take: nothing, where that reading is itself refused for anything but what the person has)
        const there = fits && (!fits.refused || fits.refused === "insufficient funds") ? fits.base : 0n;
        return there > 0n ? `Only ${px.base(there)} ${base} available` : words("nothing done");
    };
    /**
     * Whether what that reason comes of is a control INSIDE THE ADVANCED FOLD: an order's kind (one that only waits, at
     * a price that would trade now), a market order's worst price and its All or nothing (what is there inside that price).
     */
    const causeFolded = (does: Quote): boolean => !tooSmall(does) && (type === "market" ? does.refused === "filled too little" || does.refused === "nothing done" : does.refused === "would cross");

    const full = type === "limit" && props.orderCount >= MAX_ORDERS;
    let goText = (buy ? "Buy " : "Sell ") + base, goClass = buy ? "" : "s", action: "trade" | "signin" | "deposit" | "transfer" | "none" = "trade"; // prettier-ignore
    if (!page.user) [goText, goClass, action] = ["Sign in", "n", "signin"];
    else if (lost) [goText, goClass, action] = [lost.text, "n", "none"];
    else if (nothingHeld && !mg) [goText, goClass, action] = ["Deposit", "n", "deposit"];
    else if (nothingHeld && mg) [goText, goClass, action] = ["Transfer " + quote, "n", "transfer"];

    /**
     * THE BUTTON IS OFF WHILE THE ORDER AS TYPED WOULD NOT GO, AND THE REASON IS ITS OWN WORDS (`off`): nobody presses to
     * be told, and the reason is where the eye already is, in view wherever the button is. No amount: "Enter an amount".
     * No price, or one that is none: "Enter a price". Otherwise what the plugin's reading of the order says (`whyNot`).
     * It has its side's colour only while it can be pressed. Under it (`#msg`) stands only what a press was answered with.
     *
     * NO FLASH BETWEEN TWO KEYS. Each key typed asks a new reading, and for a moment there is none: through that moment
     * what the reading before it left stands, the grey and its words. It is dropped with the market, the side, the
     * order's type and kind, the account and the person, and when the amount is emptied. Where nothing is kept and no
     * reading has come the button can be pressed, and the press waits for the reading (`place`).
     */
    const priceText = type === "market" ? worstText : price, noPrice = type === "market" ? "Enter a worst price" : "Enter a price"; // prettier-ignore
    const read = type === "market" ? worstParsed : parsed;
    // (undefined: a reading has not come. A stop has a price to be read and no reading of what it would do.)
    // (With the words: whether their cause is inside the fold. A market order's price is its worst price, which is.)
    const priceAsked: [string, boolean] = [noPrice, type === "market"];
    const says: [string | null, boolean] | undefined = read === undefined ? undefined : read === null ? priceAsked : type === "stop" ? [null, false] : !q || (q.refused === "filled too little" && !part) ? undefined : [whyNot(q, part ?? null), causeFolded(q)];
    const scope = `${page.user}:${market.id}:${mode}:${side}:${type}:${kind}:${amount === 0n}`;
    const verdict = useKept(scope, says?.[0]), verdictFolded = useKept(scope, says?.[1]); // prettier-ignore
    // A READING THAT COULD NOT BE HAD: the button says so in the page's words for that kind of failure (`whyNot`), and
    // what failed the read stands under the button behind "Details" for as long as the button says it (kept between
    // two keys as the button's words are).
    const unread = useUnread(scope, q);
    const unreadDetails = useMemo(() => (unread?.raw ? { ...unread, text: "" } : null), [unread]);
    const trade = action === "trade";
    const [off, offFolded]: [string | null, boolean] = !trade ? [null, false] : full ? ["Order limit reached", false] : amount === 0n ? ["Enter an amount", false] : !priceText ? priceAsked : [verdict ?? null, !!verdict && !!verdictFolded];

    /**
     * THE ADVANCED FOLD holds what an order seldom needs: a limit order's kind and its time, a market order's worst
     * price and All or nothing. It is closed to begin with, at every market and every load. CLOSED, ITS LINE SAYS WHAT
     * IS SET INSIDE IT that a plain order does not have (a kind that is not Standard, a time, a worst price of the
     * person's own, All or nothing), so nothing a person chose is out of sight; with none of them it says "Advanced"
     * alone. IT OPENS ITSELF when the button goes off for a reason whose cause is inside it (once, as the reason comes:
     * closed again by the person it stays closed while that reason stands).
     */
    const setInside: string[] =
        type === "limit"
            ? [kind === "POST_ONLY" ? "Post only" : kind === "LEND" ? "Lend" : "", expires === "none" ? "" : expires === "custom" ? `expires ${shortStamp(expiry() ?? 0)}` : `expires in ${(EXPIRIES.find(([v]) => v === expires)?.[1] ?? "").toLowerCase()}`]
            : type === "market"
              ? [worstTyped && worst && worst !== autoWorst ? `worst price ${px.text(Number(worst))}` : "", whole ? "all or nothing" : ""]
              : [];
    // (the line's words: each a piece that is not broken in two, where the line is too short for all of them)
    const advSays = ["Advanced", ...(adv ? [] : setInside.filter((s) => s))];
    useEffect(() => {
        if (offFolded) setAdv(true);
    }, [offFolded]);

    /**
     * THE PRESS GOES BY WHAT IS TYPED. What the form shows of it is the plugin's reading (the price as the fraction it
     * is; what the order would do now). Where a reading has not arrived when the button is pressed, the press asks
     * for it and waits for the answer: an order leaves, or the word under the button says why not (`whyNot`: the words
     * the button says by itself once that reading is there). Never nothing. Resolves to the words of why not (the
     * form's own, or the page's for a failure of the sending), or null.
     */
    const place = async (text: string): Promise<Answered | null> => {
        const priced = read ?? (await first(hooks.parse_price(market.id, side, text)));
        if (!priced) return noPrice;
        const limit = priced.limit;
        if (type === "stop") {
            // a stop sells or buys once the price passes its trigger; its worst price is the trigger moved by the person's tolerance
            const worstPrice: Ratio = buy ? { quote: limit.quote * BigInt(1_000_000 + settings.tolerance), base: limit.base * 1_000_000n } : { quote: limit.quote * BigInt(1_000_000 - settings.tolerance), base: limit.base * 1_000_000n };
            const refused = await page.act(hooks.place_stop({ market: market.id, side, trigger: limit, amount, worst_price: worstPrice, at_least: 0n, auto: true }), "Stop placed");
            if (refused) return refused;
            setAmount(""); setTotal(""); props.onPlaced(true); // prettier-ignore
            return null;
        }
        // (the order shown is this same one whenever its price had been read: then what it would do is on the form already)
        const sent: OrderInput = order ?? { market: market.id, mode, side, amount, limit, kind: type === "market" ? "STANDARD" : kind, expires: null, auto: true };
        const does = (order && q) || (await first(hooks.quote(sent, atLeast)));
        const fits = does.refused === "filled too little" ? (order && part) || (await first(hooks.quote(sent, 0n))) : null;
        const no = whyNot(does, fits);
        if (no) return no;
        const rests = does.rests > 0n && does.rests_at ? { price: does.rests_at, base: does.rests } : null;
        const pendingKey = nextKey.current++;
        if (rests) props.onPending({ key: pendingKey, market: market.id, side, ...rests }, pendingKey);
        const done = does.base > 0n ? `${buy ? "Bought" : "Sold"} ${px.base(does.base)} ${base}` : "Order placed";
        // (plugin.schema's `take` has no mode: on the Margin account a market order goes as a limit order at its worst price.)
        const refused = await page.act(type === "market" && !mg ? hooks.take(market.id, side, amount, limit, atLeast ?? 0n) : hooks.place_limit({ ...sent, expires: type === "limit" ? expiry() : null }), done);
        if (rests) props.onPending(null, pendingKey);
        if (refused) return refused;
        setAmount(""); setTotal(""); setWorstTyped(false); // prettier-ignore
        props.onPlaced(!!rests);
        return null;
    };
    const submit = async () => {
        if (action === "signin") return hooks.sign_in();
        if (action === "deposit") return page.open({ kind: "fund", what: "deposit", token: market.quote.id, within: market.id });
        if (action === "transfer") return page.open({ kind: "transfer", token: market.quote.id });
        // (The button is off while it has a reason: no press comes here with one.)
        if (off !== null) return;
        setMsg("");
        setBusy(true);
        const refused = await place(priceText);
        setBusy(false);
        if (refused) setMsg(refused);
    };

    const ratio = mq?.ratio_after ?? null, limitRatio = 1e6 / 1.25; // prettier-ignore
    // (balances that could not be read: under the button, behind "Details", what failed the read)
    const lostDetails = useMemo(() => (lost?.raw ? { ...lost, text: "" } : null), [lost?.raw]); // eslint-disable-line react-hooks/exhaustive-deps
    const answered: Answered = lost ? (lostDetails ?? "") : trade ? (msg === off || msg === "" ? (unread && unreadDetails && off === unread.text ? unreadDetails : "") : msg) : msg || (q && tooSmall(q)) || "";
    return (
        <section className="panel" id="form" onInputCapture={() => void touched.current++} onClickCapture={() => void touched.current++}>
            {props.marginOpen && (
                <div className="seg modes" id="modes">
                    <button aria-pressed={!mg} onClick={() => { props.setMode("SPOT"); setMsg(""); }}>Spot</button>
                    <button aria-pressed={mg} disabled={sharesMarket} onClick={() => { props.setMode("MARGIN"); setMsg(""); if (kind === "LEND") setKind("STANDARD"); }}>Margin</button>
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
                    <span id="l-price">{type === "stop" ? "Trigger price" : "Price"}</span>
                    <div className="inp"><Figure id="price" placeholder="0" value={price} set={typePrice} places={px.typed} /><em><Tok t={market.quote} m={market} /></em></div>
                </label>
            )}
            <label className="fld">
                <span>Amount</span>
                <div className="inp"><Figure id="amount" placeholder="0" value={amountText} set={typeAmount} places={px.bp} /><em><Tok t={market.base} m={market} /></em></div>
            </label>
            <div className="pct">
                {[25, 50, 75, 100].map((p) => <button key={p} data-pct={p} disabled={!!lost} onClick={() => void fill(p)}>{p === 100 ? "Max" : p + "%"}</button>)}
            </div>
            {type !== "stop" && (
                <label className="fld" id="f-total">
                    <span>Total</span>
                    <div className="inp"><Figure id="total" placeholder="0" value={total} set={typeTotal} places={px.qp} /><em><Tok t={market.quote} m={market} /></em></div>
                </label>
            )}
            {type !== "stop" && (
                <>
                    <button className="fold" id="adv" aria-expanded={adv} aria-controls="advbox" onClick={() => setAdv(!adv)}>{advSays.map((s, i) => <Fragment key={s}>{i > 0 && " "}<span className={i ? "set" : undefined}>{s}{i < advSays.length - 1 && " ·"}</span></Fragment>)}</button>
                    <div id="advbox" hidden={!adv}>
                        {adv && type === "limit" && (
                            <>
                                <div className="fld" id="f-kind">
                                    <span>Order</span>
                                    <div className="kind">
                                        <select id="kind" aria-label="Order" value={kind} onChange={(e) => { setKind(e.target.value as OrderKind); setMsg(""); }}>
                                            <option value="STANDARD">Standard</option>
                                            <option value="POST_ONLY">Post only</option>
                                            {features.lending && <option value="LEND" disabled={mg}>Lend</option>}
                                        </select>
                                        <button className="info" id="kindinfo" aria-label="About these" aria-expanded={info} onClick={() => setInfo(!info)} onBlur={() => setInfo(false)}>i</button>
                                        {info && (
                                            <div id="kindpop" role="note">
                                                <div><b>Standard</b><span>Trades what it can now; the rest waits.</span></div>
                                                <div><b>Post only</b><span>Only waits. Not placed if it would trade now.</span></div>
                                                {features.lending && <div><b>Lend</b><span>What waits can be borrowed and earns interest while inside the earning threshold. Moving it away or taking it back can need 24 h notice.</span></div>}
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
                                    <div className="inp"><Figure id="worst" placeholder="0" value={worstShown} set={(v) => { setWorst(v); setWorstTyped(true); setMsg(""); }} places={px.typed} /><em><Tok t={market.quote} m={market} /></em></div>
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
            {mq && mq.earning !== null && kind === "LEND" && type === "limit" && (
                <div id="lendchip">{mq.earning ? <span className="tag b" data-earning="true">● Earning</span> : <span className="tag warn" data-earning="false">▲ Not earning at this price</span>}</div>
            )}
            <div className="sum">
                {/* what the app does later with no press: the person's permission is this choice in this form */}
                {type === "limit" && expires !== "none" && expiry() !== null && <div className="note" id="exp-does">{expiryWords("ARMED", stamp(expiry() ?? 0)).says} {WHILE_ANY_DEVICE}</div>}
                {type === "stop" && limit && <div className="note" id="stop-does">{stopWords(!buy, "ARMED", true, px.text(px.ratio(limit)))?.says} {WHILE_THIS_DEVICE}</div>}
                <div><span>Available</span><b id="avail">{page.user && !lost ? <>{buy ? px.quote(have, px.qp) : px.base(have, px.bp)} <Tok t={buy ? market.quote : market.base} m={market} /></> : "—"}</b></div>
                {type === "limit" && q && q.base > 0n && <div id="r-fills"><span>Fills to</span><b id="fills">{px.text(Number(price) || 0)}</b></div>}
                {type === "limit" && parsed && (!q || q.rests > 0n || amount === 0n) && (
                    <div id="r-rests"><span>Rests at</span><b id="rests" className="rest">{px.rests(parsed.shown)}</b></div>
                )}
                {type === "market" && <div id="r-avg"><span>Avg. price</span><b id="avg">{q && q.base > 0n ? px.text(px.ratio(q)) : "—"}</b></div>}
                {type === "market" && reachText && <div id="r-reach"><span>One order reaches to</span><b id="reach">{reachText} now</b></div>}
                {type !== "stop" && (
                    <div id="r-est"><span id="l-est">{buy ? "You pay" : "You get"}</span><b id="est">{amount && q && sum > 0n ? (type === "market" ? "≈ " : "") + px.quote(sum, px.qp) + " " + quote : "—"}</b></div>
                )}
                {type !== "stop" && <FeeLines q={q} rate={market.fee_ppm} write={charged} />}
                {type !== "stop" && q && q.returned > 0n && amount > 0n && !under && <div id="r-returned"><span>Returned</span><b id="returned">{px.base(q.returned)} <Tok t={market.base} m={market} /></b></div>}
                {mg && type !== "stop" && mq && (
                    <>
                        <div id="r-borrow"><span>Borrow</span><b id="borrow">{mq.borrowed !== null ? (buy ? px.quote(mq.borrowed, px.qp) + " " + quote : px.base(mq.borrowed, px.bp) + " " + base) : "—"}</b></div>
                        <div id="r-ratio"><span>Margin ratio</span>{ratio !== null ? <RatioBar ratio={ratio} limit={limitRatio} /> : <b>—</b>}</div>
                        <div id="r-line"><span>Liq. price</span><b id="line">{mq.line ? px.grid(mq.line) : "—"}</b></div>
                    </>
                )}
            </div>
            {/* (the button and its line: always in view, ex.css `.gobox`; what is in view ends at it, `useKeptBox`) */}
            <div className="gobox" id="gobox" ref={kept}>
            <button id="go" className={goClass} disabled={busy || off !== null || action === "none"} onClick={() => void submit()}>{off ?? (action === "trade" ? <>{buy ? "Buy " : "Sell "}<Tok t={market.base} m={market} /></> : action === "transfer" ? <>Transfer <Tok t={market.quote} m={market} /></> : goText)}</button>
            {/* (What a press was answered with; not what the button says itself by now. To somebody the button does not trade for, signed out or with nothing held, the minimums are said here and nothing of what they have.) */}
            <div id="msg" role="status" className={calmly(answered) ? "calm" : undefined}><Answer answer={answered} /></div>
            </div>
        </section>
    ); // prettier-ignore
}

/** Borrowed over collateral, against the most it may be. */
export function RatioBar({ ratio, limit }: { ratio: number; limit: number }) {
    const room = 1 - ratio / limit, cls = room < 0.06 ? "low" : room < 0.2 ? "mid" : ""; // prettier-ignore
    return (
        <span className={"health " + cls} id="ratio">
            <span className="hb"><i style={{ width: Math.min(100, (ratio / limit) * 100).toFixed(0) + "%" }} /></span>
            <b>{(ratio / 1e4).toFixed(1)}%</b>
        </span>
    ); // prettier-ignore
}

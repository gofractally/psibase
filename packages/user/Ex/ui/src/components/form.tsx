// THE ORDER FORM. A person types any price and any amount; nothing typed is
// ever sent back to be fixed. The preview under the fields says what the
// order would do now: what fills, where the rest rests (the grid price back
// from what was typed), what is returned. Refusals are the service's own,
// shown in a person's words: while an order would be refused now the button
// is off and says why itself, before any press.
import { type FocusEvent, Fragment, type KeyboardEvent, type ReactNode, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";

import type { Balance, ExHooks, Level, Market, MarketId, Mode, OrderInput, OrderKind, ParsedPrice, Ppm, Price, Quantity, Quote, Ratio, Side } from "../hooks";
import { clean, fieldText, parseAmount, pct, shortStamp, stamp, totalOf, totalText, typedStamp, typedTime } from "../lib/num";
import { hold } from "../lib/held";
import { gridRatio, onGrid, outsideGrid, quoteFloor, stopReached, withinReach } from "../lib/price";
import { first } from "../lib/history";
import { unreadSaid } from "../lib/failure";
import { useKept, useLive, useNarrow } from "../lib/use";
import { CHECKING, type Pending, expiryWords, noBalances, prices, stopFormWords, tokenLabel, usePage, words } from "../view";
import { Allow, Answer, type Answered, calmly, useUnread } from "./answer";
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
 * own figure, in the same token, written the same way (`write`). Nothing is subtracted and nothing divided.
 * THE ORDER AS TYPED PAYS NO FEE (the quote says what the order does, it trades or it rests, and says a fee of
 * nothing: an order that only waits): "Fee" alone, no rate beside it, and 0 of the line's own token, written the same
 * way. A dash there would read as a figure that is missing; it is a figure, and it is nothing. A QUOTE THAT SAYS
 * NOTHING OF THE ORDER (none yet; one that was refused before it ran), and a form with no amount: nothing is drawn
 * (`dash`: the line with the rate and a dash, where the lines of a sheet stand before their figures come; `none`: the
 * dash as the place writes it). The surcharge's line is one more than the lines that always stand (`data-extra`).
 */
export function FeeLines({ q, rate, write, at = "", dash = false, none = "—", room = false }: { q: Pick<Quote, "fee" | "surcharge" | "base" | "rests"> | null | undefined; rate: Ppm; write: (atoms: Quantity) => ReactNode; at?: string; dash?: boolean; none?: ReactNode; room?: boolean }) {
    const fee = q && q.fee > 0n ? q.fee : null, over = fee !== null && !!q && q.surcharge > 0n; // prettier-ignore
    const free = fee === null && !!q && (q.base > 0n || q.rests > 0n);
    if (fee === null && !free && !dash) return null;
    return (
        <>
            <div id={at + "r-fee"}><span id={at + "l-fee"}>{over || free ? "Fee" : `Fee ${pct(rate)}`}</span><b id={at + "fee"}>{fee !== null ? write(fee) : free ? write(0n) : none}</b></div>
            {over && <div id={at + "r-surcharge"} className="of" data-extra={room ? undefined : ""}><span id={at + "l-surcharge"}>of which surcharge</span><b id={at + "surcharge"}>{write(q.surcharge)}</b></div>}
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
 * times at the most) until it stands. `last`: which of the two the person gave last. `write`: the quote's figure as
 * the box writes it, from the figure itself and through no number (`lib/num.ts` `totalText`: a total that is not
 * nought never reads 0, and is never rounded up).
 */
export function useMarketTotal(on: boolean, q: Quote | null | undefined, form: { last: { current: "amount" | "total" | null }; amount: Quantity; total: string; bp: number; qp: number; write: (atoms: Quantity) => string; setAmount: (text: string) => void; setTotal: (text: string) => void }) {
    const tries = useRef({ of: "", n: 0 });
    useEffect(() => {
        if (!on || !q) return;
        if (form.last.current === "amount") return form.setTotal(q.base > 0n ? form.write(q.quote) : "");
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
 * A price as a form reads it: the plugin's reading of the figure typed, or the form's own of a grid price it keeps.
 * `off`: the figure in the field is not the grid price an order with it rests at.
 */
export type PriceRead = ParsedPrice & { off: boolean };
/** What the button says of a limit order's figure that is outside the grid (the plugin reads no price of it). */
export const BELOW_GRID = "Price is below the lowest here";
export const ABOVE_GRID = "Price is above the highest here";
/** Those words for a figure typed, or null: the figure is inside the grid, or is none. */
export const outsideSays = (text: string, basePrecision: number, quotePrecision: number): string | null => {
    const where = outsideGrid(text, basePrecision, quotePrecision);
    return where === "below" ? BELOW_GRID : where === "above" ? ABOVE_GRID : null;
};
/**
 * THE PRICE FIELD OF A LIMIT ORDER SHOWS THE PRICE THE ORDER RESTS AT (both forms'). An order rests on the market's
 * grid of prices. A FIGURE THAT IS NOT ON THE GRID IS IN THE FIELD ONLY WHILE IT IS TYPED: when the field is left
 * (another control pressed or reached, the window left, Enter) the field itself takes the grid price of the order's
 * side, a sale the nearest at or above the figure, a purchase the nearest at or below it, as soon as the plugin has
 * read the figure. Nobody is asked to correct anything, and nothing is refused for it.
 * THE ORDER IS AT THAT GRID PRICE FROM THE FIRST KEY: what a form asks of an order, says of it and sends is the order
 * at the price it rests at (`parsedAsked.limit`). So leaving the field changes the field's text and nothing else: no
 * reading is asked anew, the button stays as it was, and the press that ends the typing is that press.
 * THE FORM KEEPS THE GRID PRICE ITSELF, BESIDE THE TEXT (`exact`). The field writes a price as the book writes it,
 * rounded to the places a price of the market is read with (`write`), and a grid price can need more places than
 * that: read again as a figure typed, the rounded text rests one grid position off for one of the two sides (a sale
 * above it where it was rounded up, a purchase below it where it was rounded down). While a price is kept the order
 * goes at THAT price, for either side, whatever places its text has, and the plugin is not asked to read the text.
 * KEPT: the grid price taken at leaving the field, and every price a form itself writes there, each of them a grid
 * price (`take`: one pressed in the book, the one the form begins with, one a refusal offers). DROPPED BY ANY CHANGE
 * OF THE TEXT BY THE PERSON (`typed`) and by nothing else: not by the side, the amount or the kind of order; another
 * market has none.
 * A FIGURE OUTSIDE THE GRID (`outside`: as typed it is below the grid's lowest price or above its highest) HAS NO
 * PRICE THERE, for either side: the reading is none at once, the field takes nothing and the figure stays as it was
 * typed. The plugin is not asked to read it: a figure too long for an order is brought back toward its side by what
 * reads it, and a purchase would be read at a price far under the one typed.
 * A STOP'S TRIGGER IS NO RESTING PRICE (`limit` false): it is read as it is typed and is never taken to the grid.
 * `asks`: the field is read at all (a market order has none). `name`: the live query's (each form its own).
 * `left`: as the form opens, the field holds a figure nobody is typing (the address gave it). `follow`: the field has
 * taken a price at being left; the form's Total follows it.
 */
export function useGridPrice(o: {
    hooks: Pick<ExHooks, "parse_price">; market: MarketId; side: Side; name: string; asks: boolean; limit: boolean; outside: boolean;
    price: string; setPrice: (text: string) => void; write: (at: Price) => string; follow: (at: Price) => void; left?: boolean;
}) {
    const [kept, setKept] = useState<{ market: MarketId; at: Price } | null>(null);
    /** The field was left (or its figure is not the person's) since its text last changed under their hand, and has not taken its grid price yet. */
    const [left, setLeft] = useState(o.left ?? false);
    const exact = o.limit && kept !== null && kept.market === o.market ? kept.at : null;
    const limit = o.limit, outside = limit && o.outside && !exact; // prettier-ignore
    const read = useLive(`${o.name}:${o.market}:${o.side}:${o.price}`, o.asks && o.price && !exact && !outside ? () => o.hooks.parse_price(o.market, o.side, o.price) : null);
    // (the same reading is the same object from one drawing to the next: the forms keep the reading in hand by it)
    const parsedAsked = useMemo((): PriceRead | null | undefined => {
        if (exact) return { limit: gridRatio(exact), rests_at: exact, shown: "", off: false };
        if (outside) return null;
        if (!read) return read;
        return limit ? { ...read, limit: gridRatio(read.rests_at), off: !onGrid(read.limit, read.rests_at) } : { ...read, off: false };
    }, [exact, outside, read, limit]);
    /** A grid price goes into the field and is kept: written as the field writes a price, or as `text`. */
    const take = (at: Price, text: string = o.write(at)) => {
        setKept({ market: o.market, at });
        o.setPrice(text);
    };
    // THE FIELD WAS LEFT WITH A FIGURE OF THE PERSON'S OWN, AND THE PLUGIN HAS READ IT: the field takes the grid price.
    // A figure that is on the grid stays as it was typed, and is kept like any grid price. ONCE: the leaving is done
    // with. (Set while drawing: React draws the form again at once, before anything of this pass is shown.)
    if (left && limit && !exact && read) {
        take(read.rests_at, onGrid(read.limit, read.rests_at) ? o.price : undefined);
        setLeft(false);
        o.follow(read.rests_at);
    }
    const leave = () => setLeft(true);
    // A PRESS ELSEWHERE LEAVES THE FIELD, whether or not the browser takes the focus from it: not every browser gives a
    // pressed button the focus, and one that does not may leave it in the field. (`box`: the field, from when it last
    // took the focus; a press on the field's own label is a press in the field.)
    const box = useRef<HTMLInputElement | null>(null);
    useEffect(() => {
        const down = (e: Event) => {
            const field = box.current;
            if (field && e.target instanceof Node && !(field.closest("label") ?? field).contains(e.target)) setLeft(true);
        };
        document.addEventListener("pointerdown", down);
        return () => document.removeEventListener("pointerdown", down);
    }, []);
    return {
        exact,
        parsedAsked,
        take,
        /** The person changed the field's text: the figure is theirs, and nothing is kept for it. */
        typed: () => { setKept(null); setLeft(false); }, // prettier-ignore
        /** The form wrote a figure that is no grid price (the last trade's, where the book has no order to begin from): nobody is typing it. */
        given: (text: string) => { setKept(null); o.setPrice(text); setLeft(true); }, // prettier-ignore
        /** For the field: it is left by losing the focus, by a press elsewhere (above), and by Enter (not the Enter that ends a word being composed). */
        field: {
            onFocus: (e: FocusEvent<HTMLInputElement>) => void (box.current = e.currentTarget),
            onBlur: leave,
            onKeyDown: (e: KeyboardEvent<HTMLInputElement>) => { if (e.key === "Enter" && !e.nativeEvent.isComposing) leave(); }, // prettier-ignore
        },
    };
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
 * THE LINES BETWEEN THE FIELDS AND THE BUTTON ARE HELD TO THEIR ROOM AND SCROLL INSIDE IT (the margin form's `#mlines`,
 * this form's `#lines`; margin.css `[data-held]`; the box can take the focus then, so that keys scroll it).
 * THE LINES GIVE WAY BEFORE THE FORM LEAVES THE WINDOW (`toWindow`, the margin form's: a layout choice of the page's,
 * changeable; lib/held.ts). Where the form, with the page not scrolled, would end under the window's bottom edge, the
 * lines are held to the room there is: the fields, Advanced and the button stay in view, none of them under
 * the button's box. TO WHOLE LINES: the box ends at the foot of a line, never across one, so that no line is cut by
 * its edge. WITH ROOM FOR NOT ONE WHOLE LINE nothing is held and the form is as it was, the button kept at the
 * window's edge and the page scrolling under it. WHERE THE FORM FITS nothing is held and nothing scrolls.
 * THE LINES THAT SAY WHAT THE ORDER COSTS ARE THE LAST TO LEAVE THE VIEW, AT EVERY WIDTH (`keeps`: their names, in
 * the order they are kept, each a unit of one line or of lines that stay or leave together; lib/held.ts `hold`).
 * WITH ROOM FOR ANOTHER LINE BESIDES THEM they stand at the list's foot and the others pass under them (`data-keeps`
 * "foot" on the list, `data-kept` and how far over the foot on each such line): what an order costs is in view with
 * the button whatever the lines are scrolled to. WHERE THEY ARE ALL THE ROOM HAS the list begins with them
 * (`data-keeps` "first") and every other line is a scroll away, under them. `--kept-top`: how far over the list's
 * foot the first kept line begins; `--kept-lines`: that with the gap over it; `--lgap`: the gap between two lines;
 * `--pad`: the box's own room over its first line (margin.css draws its signs by them).
 * MEASURED BY THE FORM ITSELF with nothing held (the hold and what it marks are taken off for the measure and put
 * back before anything is painted, and the lines stay scrolled to where they were): after every drawing of the form,
 * when the window changes its size, and when the strip over the form does. Where the lines are held and nothing has
 * changed, the box is left alone. No timer.
 * `toWindow` false (this form's): the window holds nothing, and the form scrolls under its button as it did; only a
 * line more than the places have room for is scrolled to (below: the room is never more than the places').
 * HOW MANY WHOLE LINES THE HELD BOX SHOWS is said on it (`data-room`).
 * A PLACE KEPT EMPTY at the list's foot (`.blank`) gives its room up before any line is held: see the measure.
 */
export function useHeldLines(keeps: readonly (readonly string[])[], toWindow = true) {
    const lines = useRef<HTMLDivElement>(null);
    // (what the lines are held to now, what they hold then, and which of the kept lines are on the list: null where nothing is held)
    const now = useRef<{ room: number; holds: number; of: string } | null>(null);
    const measure = useRef(() => {
        const el = lines.current, form = el?.parentElement; // prettier-ignore
        if (!el || !form) return;
        /** The room: the window's height under the form's top, the page not scrolled, less all of the form that is not the lines. */
        const room = () => { if (!toWindow) return Infinity; const all = form.getBoundingClientRect(); return window.innerHeight - (all.top + window.scrollY) - (all.height - el.getBoundingClientRect().height); }; // prettier-ignore
        const rows = [...el.children].filter((line): line is HTMLElement => line instanceof HTMLElement), of = keeps.map((unit) => unit.filter((id) => rows.some((line) => line.id === id)).join("+")).join(","); // prettier-ignore
        // HELD, AND NOTHING HAS CHANGED (the same room, the lines holding what they held, the same kept lines on the
        // list): the box is not touched. A drawing of the form that changes nothing (a price that moved) then breaks
        // off no scroll that is under way.
        if (now.current && Math.floor(room()) === now.current.room && el.scrollHeight === now.current.holds && of === now.current.of) return;
        const at = el.scrollTop;
        // (the hold is taken off, and with it what it said of the lines' places: the lines are measured as they stand in their own order)
        el.style.maxHeight = el.style.marginBottom = "";
        for (const mark of ["data-room", "data-keeps"]) el.removeAttribute(mark);
        for (const line of rows) {
            if (line.hasAttribute("data-kept")) line.style.bottom = "";
            if (line.hasAttribute("data-unit")) line.style.scrollMarginTop = line.style.scrollMarginBottom = "";
            for (const mark of ["data-kept", "data-unit"]) line.removeAttribute(mark);
        }
        // A PLACE KEPT EMPTY (`.blank`) IS ROOM, AND NO LINE TO SCROLL TO: where the window has not the room of the list
        // as it stands, the empty place gives its room up first, before any line is held (it is then not drawn, and is
        // none of the lines measured below). Tried anew at every measure, with the place drawn.
        const blanks = rows.filter((line) => line.classList.contains("blank"));
        for (const blank of blanks) blank.style.display = "";
        // (to the half pixel a browser rounds by, as the lines themselves are held: lib/held.ts)
        if (blanks.length && room() + 0.5 < el.getBoundingClientRect().height) for (const blank of blanks) blank.style.display = "none";
        const box = el.getBoundingClientRect(), style = getComputedStyle(el), under = (parseFloat(style.paddingBottom) || 0) + (parseFloat(style.borderBottomWidth) || 0), gap = parseFloat(style.rowGap) || 0; // prettier-ignore
        const drawn = rows.map((line) => ({ line, box: line.getBoundingClientRect() })).filter((line) => line.box.height > 0);
        // (each line: how high it is, and the gap over it AS IT STANDS under the line before it: a surcharge's line stands closer under its fee than a line of its own)
        const all = drawn.map((line, i) => ({ high: line.box.height, gap: i ? line.box.top - drawn[i - 1].box.bottom : gap }));
        const over = drawn.length ? drawn[0].box.top - box.top : 0;
        // THE ROOM IS NEVER MORE THAN THE PLACES': a line that is seldom there (`data-extra`) is a line more inside the
        // room of the lines that always stand, and takes none of its own: what it takes AS IT STANDS, its height and
        // the gap over it, so that no line of the places is lost to a gap that is not there.
        const more = drawn.reduce((sum, line, i) => sum + (line.line.hasAttribute("data-extra") ? all[i].high + all[i].gap : 0), 0);
        const units = keeps.map((unit) => unit.map((id) => drawn.findIndex((line) => line.line.id === id)).filter((i) => i >= 0));
        const places = box.height - more, left = room(), held = hold(all, units, Math.min(left, places) - over - under); // prettier-ignore
        el.toggleAttribute("data-held", held !== null);
        if (held === null) {
            for (const mark of ["--kept-top", "--kept-lines", "--lgap", "--pad"]) el.style.removeProperty(mark);
            return void (el.removeAttribute("tabindex"), (now.current = null));
        }
        const px = (v: number) => `${Math.round(v * 100) / 100}px`;
        el.style.maxHeight = px(over + held.high + under);
        // (WHERE THE PLACES ARE THE ROOM, what the whole lines leave of it stays under the list, so that the list takes
        // the room of its places to the pixel: nothing under the lines moves when a line that is seldom there comes or goes)
        if (places <= left && places - over - under - held.high > 0.05) el.style.marginBottom = px(places - over - under - held.high);
        el.setAttribute("data-room", String(held.shows));
        el.setAttribute("data-keeps", held.first ? "first" : "foot");
        // (the kept lines from the last up: how far over the list's foot each stands; under a line that is not the next on the list, the list's own gap)
        let foot = 0;
        for (let k = held.kept.length - 1; k >= 0; k--) {
            const i = held.kept[k], line = drawn[i].line; // prettier-ignore
            line.setAttribute("data-kept", "");
            if (!held.first) line.style.bottom = px(foot);
            foot += all[i].high + (k > 0 ? (held.kept[k - 1] === i - 1 ? all[i].gap : gap) : 0);
        }
        // A UNIT OF TWO LINES IS BROUGHT INTO VIEW WHOLE where the list begins with its kept lines and the rest scrolls (at
        // the list's foot a kept unit is always in view): a key or a reader that brings the fee brings the surcharge
        // under it, and the other way round. (A line brought to the box's foot stands on it: margin.css, the 4 px.)
        // WHERE THE ROOM IS LESS THAN THE UNIT (room for one line) nothing is asked: each line is brought alone, and
        // the page is not moved for what the box cannot show.
        if (held.first)
            for (const unit of units) {
                if (unit.length < 2 || !unit.every((i, n) => n === 0 || i === unit[n - 1] + 1)) continue;
                const [top, last] = [unit[0], unit[unit.length - 1]], span = (from: number, to: number) => all.slice(from, to).reduce((sum, line) => sum + line.high + line.gap, 0); // prettier-ignore
                if (span(top, last + 1) - all[top].gap > held.high + 0.5) continue;
                for (const i of unit) drawn[i].line.setAttribute("data-unit", "");
                drawn[top].line.style.scrollMarginBottom = px(span(top + 1, last + 1) - 4);
                drawn[last].line.style.scrollMarginTop = px(all.slice(top, last).reduce((sum, line, n) => sum + line.high + all[top + n + 1].gap, 0));
            }
        el.style.setProperty("--kept-top", px(held.first ? 0 : foot + under));
        el.style.setProperty("--kept-lines", px(held.first ? 0 : foot + under + gap));
        el.style.setProperty("--lgap", px(gap));
        el.style.setProperty("--pad", px(parseFloat(style.paddingTop) || 0));
        el.tabIndex = 0;
        el.scrollTop = at;
        now.current = { room: Math.floor(room()), holds: el.scrollHeight, of };
    }).current;
    useLayoutEffect(measure);
    useLayoutEffect(() => {
        // (what stands over the form and moves its top: the strip. Nothing whose size the lines' own height changes is
        // watched: the measure would then answer itself)
        const over = document.getElementById("strip");
        const sized = typeof ResizeObserver === "undefined" || !over ? null : new ResizeObserver(measure);
        if (over) sized?.observe(over);
        window.addEventListener("resize", measure);
        return () => {
            sized?.disconnect();
            window.removeEventListener("resize", measure);
        };
    }, [measure]);
    return lines;
}
/**
 * ON A PHONE "ADVANCED" IS A PRESS AT THE RIGHT END OF THE ROW OF THE KINDS OF ORDER (Limit, Market, ...): the same
 * word and chevron, and no line of its own; what it opens stands where it stood, under the fields. WHERE THE ROW
 * HOLDS IT: no press of the row is drawn smaller or cut for it. In a window too narrow for all of them on one row,
 * or with more kinds in the row than fit beside it, the fold keeps its own line, as in a wide window.
 * MEASURED BY THE FORM ITSELF: the kinds as they are drawn, and the press as it was last drawn in the row; after
 * every drawing of the form and when the window changes its size. No timer.
 * `has`: the kind of order chosen has a fold (a stop has none: no press then).
 * Answers the row's ref, and whether the press stands in the row.
 */
export function useFoldInRow(narrow: boolean, has: boolean) {
    const row = useRef<HTMLDivElement>(null), takes = useRef(0); // prettier-ignore
    const [fits, setFits] = useState(true);
    useLayoutEffect(() => {
        const measure = () => {
            const el = row.current;
            if (!el || !narrow) return;
            const style = getComputedStyle(el), room = el.clientWidth - (parseFloat(style.paddingLeft) || 0) - (parseFloat(style.paddingRight) || 0), between = parseFloat(style.columnGap) || 0; // prettier-ignore
            let kinds = 0, n = 0; // prettier-ignore
            for (const press of el.children) {
                const wide = press.getBoundingClientRect().width;
                if (press.id === "adv") takes.current = wide;
                else { kinds += wide; n++; } // prettier-ignore
            }
            // (never drawn in the row yet: it is tried there, and measured at that drawing, before anything is painted)
            setFits(room <= 0 || takes.current === 0 || kinds + n * between + takes.current <= room);
        };
        measure();
        window.addEventListener("resize", measure);
        return () => window.removeEventListener("resize", measure);
    });
    return [row, narrow && has && fits] as const;
}
/**
 * The Advanced fold's press (both forms'). `says`: its words, the first "Advanced", then what is set inside the fold
 * while it is closed (each a piece that is not broken in two).
 */
export function FoldPress({ open, says, set }: { open: boolean; says: string[]; set: (open: boolean) => void }) {
    return (
        <button className="fold" id="adv" aria-expanded={open} aria-controls="advbox" onClick={() => set(!open)}>
            {says.map((s, i) => <Fragment key={s}>{i > 0 && " "}<span className={i ? "set" : undefined}>{s}{i < says.length - 1 && " ·"}</span></Fragment>)}
        </button>
    );
}
/**
 * WHAT IS SET INSIDE THE FOLD, SAID WHERE THE FOLD'S LINE STOOD, while the fold is closed and its press stands in the
 * row of kinds (a phone): nothing a person chose is out of sight there either. A line of text, no press; with nothing
 * set inside there is no line. A LINE OF ITS OWN BEGINS WITH A CAPITAL ("All or nothing", "Post only · expires in
 * 1 day"); the same words after "Advanced ·" in the fold's own press stand as they are.
 */
export function FoldSet({ says }: { says: string[] }) {
    return says.length ? <div className="foldset" id="advset">{says.map((s, i) => <Fragment key={s}>{i > 0 && " "}<span>{i ? s : s.charAt(0).toUpperCase() + s.slice(1)}{i < says.length - 1 && " ·"}</span></Fragment>)}</div> : null;
}

/**
 * THE LABEL OF THE PRICE'S FIELD (both forms'). In a wide window it stands over the field's box, as every label of the
 * form. ON A PHONE IT STANDS INSIDE THE BOX, AT THE LEFT (the caller draws it there; ex.css `.inp>.lbl`): the figure
 * is written from the right as everywhere, its token after it at the right, and the label has no line of its own,
 * which the order's lines have of the window instead. The amount and the total keep their labels over their boxes
 * (each has its token beside it there). It is the field's label either way: a press on it is a press in the field.
 */
export const PriceLabel = ({ says }: { says: string }) => <span id="l-price" className="lbl">{says}</span>;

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

/**
 * THE SPOT FORM'S LINES THAT LEAVE LAST where its list is held: what is paid or got, then the fee with its surcharge
 * right under it, then where the order rests, which is on the list only while a figure off the grid is typed and is
 * then the line that says why what is paid or got is not the amount at the figure in the field (`useHeldLines`).
 */
const KEEPS = [["r-est"], ["r-fee", "r-surcharge"], ["r-rests"]];

export function OrderForm(props: {
    market: Market; book: Level[]; balances: Balance[]; orderCount: number;
    /** (This form's orders are the exchange balance's: Margin has a form of its own, components/margin.tsx, which the switch leads to.) */
    setMode: (m: Mode) => void;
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
    /** The page's picture is live (its stamp says so): only then is a stop said to be past its price already. Absent: not live. */
    live?: boolean;
}) {
    const { market, book } = props; // prettier-ignore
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
    const kept = useKeptBox(), lines = useHeldLines(KEEPS, false); // prettier-ignore
    // ON A PHONE THE AMOUNT AND THE TOTAL STAND SIDE BY SIDE, their boxes of one width (ex.css `.half`): each box holds
    // its figure alone, and the token stands on the label's line, beside the label. (A stop has no total: its amount
    // has the form's whole width, the token in the box as everywhere else.)
    const narrow = useNarrow(), halves = narrow && type !== "stop"; // prettier-ignore
    // (and Advanced is a press at the end of the row of kinds there, where the row holds it: `useFoldInRow`)
    const [kinds, foldInRow] = useFoldInRow(narrow, type !== "stop");
    useShown("adv", type === "stop" ? "" : "fold");
    useShown("advbox", adv && type !== "stop" ? type : "");
    useShown("f-expat", adv && type === "limit" && expires === "custom" ? "date" : "");
    const buy = side === "BUY", sharesMarket = page.markets.some((m) => m.share_token === market.base.id); // prettier-ignore

    const bestOf = (s: "BUY" | "SELL") => book.find((l) => l.side === s)?.price ?? null;
    const bestNumber = (s: "BUY" | "SELL") => { const p = bestOf(s); return p ? px.num(p) : 0; }; // prettier-ignore
    // (A price has the places that say something at its size, whatever the quote token's own; a total is an amount of the
    // quote token, written with the places it needs: at least a price's, and more where it would else read 0. `lib/num.ts`.)
    const priceField = (v: number) => (v ? String(+v.toFixed(Math.max(px.decimals, 2))) : "");
    const totalPlaces = Math.max(px.decimals, 2);
    const totalField = (amount: number, at: number) => totalOf(amount, at, px.qp, totalPlaces);
    /**
     * The amount at a grid price the form keeps: at THAT price exactly, cut at the token's unit as every total is.
     * Never the amount at the figure the field writes the price with, which is rounded: the Total would then say
     * another figure than what the order pays or gets.
     */
    const totalAt = (amountTyped: string, at: Price) => totalText(quoteFloor(parseAmount(amountTyped, px.bp), at), px.qp, totalPlaces);
    // (A LIMIT ORDER'S FIGURE OUTSIDE THE GRID: the button says what is true of it, that it is below the lowest or above
    // the highest price this market takes; it does not ask for a price that is there. Null: the figure is inside.)
    const outside = type === "limit" ? outsideSays(price, px.bp, px.qp) : null;
    // THE PRICE THE ORDER RESTS AT (`useGridPrice`): what the plugin reads of the figure typed, or the grid price the
    // form keeps beside the field's text (`exact`); and what the field does when it is left.
    const grid = useGridPrice({
        hooks, market: market.id, side, name: "pp", asks: type !== "market", limit: type === "limit", outside: outside !== null, price, setPrice,
        write: (at) => priceField(px.num(at)),
        follow: (at) => { if (Number(amountText)) setTotal(totalAt(amountText, at)); },
    }); // prettier-ignore
    const exact = grid.exact;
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
        // (a price of the book is a grid price, kept as it is; with no order to begin from, the last trade's price, which the field then takes to the grid)
        const p = bestOf(buy ? "BUY" : "SELL");
        if (p) grid.take(p);
        else grid.given(priceField(px.last));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [market.id, known, buy]);
    // A PRICE PRESSED IN THE BOOK IS THE ORDER'S PRICE, for either side: a sale at a pressed bid rests AT that bid, a
    // purchase at a pressed ask AT that ask (the form keeps the price itself, whatever places the field writes it with).
    useEffect(() => {
        if (!props.picked) return;
        if (type === "market") setType("limit");
        typed.current = true;
        grid.take(props.picked.price);
        if (Number(amountText)) setTotal(totalAt(amountText, props.picked.price));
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

    // ---- what was typed, as the plugin reads it
    const amount = parseAmount(amountText, px.bp);
    // (A reading of a price: undefined while the plugin has not answered; null: it answered that this is no price. A
    // limit order's is of the order AT THE GRID PRICE it rests at, from the first key; of a price the form keeps it is
    // the form's own, at once: `useGridPrice`.)
    const parsedAsked = grid.parsedAsked;
    // a market order's worst price: from what is offered now, unless the person typed one
    const autoWorst = useMemo(() => {
        const ref = bestNumber(buy ? "SELL" : "BUY") || px.last;
        return priceField(ref * (buy ? 1 + settings.tolerance / 1e6 : 1 - settings.tolerance / 1e6));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [book, buy, px.last, settings.tolerance]);
    // WHAT IS ASKED NOW: the worst price follows the market at once (unless the person typed one; a field they have
    // emptied stays empty for them to type in, and until they have, the order goes by the price worked out), and with
    // it the order whose reading is asked for. What is SHOWN, and sent, is the reading in hand (`reading`, below).
    const worstText = (worstTyped ? worst : "") || autoWorst;
    const worstParsedAsked = useLive(`pw:${market.id}:${side}:${worstText}`, type === "market" && worstText ? () => hooks.parse_price(market.id, side, worstText) : null);

    const limitAsked: Ratio | null = type === "market" ? (worstParsedAsked?.limit ?? null) : (parsedAsked?.limit ?? null);
    const expiry = () => expiryTime(expires, expAt, hooks.now());
    const orderAsked: OrderInput | null = limitAsked && type !== "stop" ? { market: market.id, mode: "SPOT", side, amount, limit: limitAsked, kind: type === "market" ? "STANDARD" : kind, expires: null, auto: true } : null;
    const atLeast = type === "market" ? (whole ? amount : 0n) : null;
    const quoteAsked = useLive(`q:${key(orderAsked)}:${atLeast}`, orderAsked ? () => hooks.quote(orderAsked, atLeast) : null);
    // (A reading that refuses says why, and not what the order would have done. How much there is inside the worst price,
    // where the whole of the order is not there, is the reading of the same order filled as far as it goes.)
    const partWanted = !!orderAsked && quoteAsked?.refused === "filled too little";
    const partAsked = useLive(`qp:${key(orderAsked)}`, orderAsked && partWanted ? () => hooks.quote(orderAsked, 0n) : null);
    // (a Lend order: whether it would earn where it rests)
    const lendWanted = !!orderAsked && features.stage2 && type === "limit" && kind === "LEND";
    const lendAsked = useLive(`lq:${key(orderAsked)}`, orderAsked && lendWanted ? () => hooks.lend_quote(orderAsked) : null);
    /**
     * THE READING IN HAND (as the margin form has it, components/margin.tsx): the newest order of which the plugin
     * has said everything (the price as it reads it; and of a price that is one, what the order would do, with what
     * is asked beside that: the same order filled as far as it goes, a Lend order's earning). EVERYTHING THE FORM
     * SAYS OF THE ORDER IS OF THIS ONE READING, AND A PRESS SENDS ITS ORDER: the lines, the button and its reason,
     * the worst price in the fold. The market moves, and a market order's worst price with it: the reading of the new
     * price is asked for, and UNTIL IT HAS COME THE ONE IN HAND STANDS (its figures, its worst price, the button as
     * it was). No line goes empty in between, and nothing is asked between a press and the sending.
     * `typed`: what the person gave (the side, the kind of order, the amount, the price or a worst price of their
     * own). A reading of what they gave BEFORE is not of the order as typed: its figures stand until the new ones
     * come (no line goes empty), and the button is off and says the page is asking (`CHECKING`). It is dropped where
     * the kind of order is another (the market, the side, Limit / Market / Stop, an amount or none).
     */
    const typedNow = `${page.user}:${market.id}:${side}:${type}:${kind}:${amount}:${whole}:${type !== "market" ? price : worstTyped ? `=${worst}` : "auto"}`;
    const priceCame = type === "market" ? worstParsedAsked : parsedAsked;
    const complete = (!(type === "market" ? worstText : price) || priceCame !== undefined) && (!priceCame || type === "stop" || (quoteAsked !== undefined && (!partWanted || partAsked !== undefined) && (!lendWanted || lendAsked !== undefined)));
    const readingAsked = useMemo(
        () => (complete ? { typed: typedNow, worst: worstText, parsed: parsedAsked, worstParsed: worstParsedAsked, order: orderAsked, atLeast, q: quoteAsked, part: partAsked, lq: lendAsked } : undefined),
        // (the order and its least are of what was typed and of the price as read: named by those)
        // eslint-disable-next-line react-hooks/exhaustive-deps
        [complete, typedNow, worstText, parsedAsked, worstParsedAsked, quoteAsked, partAsked, lendAsked],
    );
    const reading = useKept(`${page.user}:${market.id}:${side}:${type}:${amount === 0n}`, readingAsked);
    /** The page knows what the order AS TYPED does (of a worst price that may be a moment old). */
    const settled = reading !== undefined && reading.typed === typedNow;
    const parsed = reading?.parsed, worstParsed = reading?.worstParsed, q = reading?.q, part = reading?.part, lq = reading?.lq; // prettier-ignore
    // (the worst price shown is the one of the reading in hand: the one a press sends)
    const worstShown = worstTyped ? worst : (reading?.worst ?? autoWorst);
    const limit: Ratio | null = type === "market" ? (worstParsed?.limit ?? null) : (parsed?.limit ?? null);
    /**
     * WHAT THE EXCHANGE WILL DO LATER WITH NO PRESS, said in the form before the press, BY THE PERSON'S SWITCH
     * (`page.sends`; not said yet: as off, and no question is offered): on, a limit order's time cancels it and a
     * stop's order goes when its price is reached, while Exchange is open on this device; off, each asks then.
     * A STOP'S WORST PRICE is its trigger moved by the person's tolerance, to the side its order trades on (a sale
     * under it, a purchase over it): it is never on the wrong side of the trigger, and nothing of it is typed.
     * A STOP WHOSE PRICE IS ALREADY PAST ITS TRIGGER, by the pool as the page holds it and only while the page's
     * picture is live: said so, with what happens at once (`stopFormWords`).
     */
    const sendsItself = page.sends === true;
    const stopWorst = (trigger: Ratio): Ratio => ({ quote: trigger.quote * BigInt(buy ? 1_000_000 + settings.tolerance : 1_000_000 - settings.tolerance), base: trigger.base * 1_000_000n });
    const stopSays = type === "stop" && limit ? stopFormWords(!buy, sendsItself, !!props.live && stopReached(market.pool, side, limit), px.text(px.ratio(limit)), px.text(px.ratio(stopWorst(limit)))) : null;
    const timeSays = type === "limit" && expires !== "none" && expiry() !== null ? expiryWords(sendsItself ? "ARMED" : "ASK", stamp(expiry() ?? 0)) : null;

    // A worst price typed past what one order reaches is set back to it.
    // HOW FAR ONE ORDER REACHES is of the book, not of the order typed: what the plugin said of it last stands while no
    // reading is in hand (the first amount typed into an empty form among those moments), so that its line does not go
    // and come and the lines under it stand where they stood. (Null: the plugin said that the book has no such end.)
    const reach = useKept(`${page.user}:${market.id}:${side}:${type}`, q ? (q.reach ?? null) : undefined);
    const reachText = reach ? px.grid(reach) : null;
    useEffect(() => {
        if (type !== "market" || !q?.reach || !worstParsed) return;
        if (withinReach(worstParsed.limit, q.reach, side).setBack) {
            setWorst(priceField(px.num(q.reach)));
            setWorstTyped(true);
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [type, q?.reach?.m, q?.reach?.x, worstParsed?.limit.quote, worstParsed?.limit.base, side]);

    const lendPrice = features.stage2 && type === "limit" && kind === "LEND" && q?.rests_at && q.base === 0n ? px.num(q.rests_at) : null;
    useEffect(() => {
        props.onLendPreview(lendPrice);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [lendPrice]);

    // ---- the fields
    const refPrice = () => (type === "market" ? bestNumber(buy ? "SELL" : "BUY") || px.last : exact ? px.num(exact) : Number(price) || 0);
    /** A limit order's Total of an amount: at the grid price the form keeps, exactly; else the amount at the figure in the field. */
    const totalNow = (amountTyped: string) => (exact ? totalAt(amountTyped, exact) : totalField(Number(amountTyped) || 0, refPrice()));
    const typePrice = (text: string) => {
        const v = clean(text, px.typed);
        typed.current = true;
        setMsg("");
        // (a key that leaves the figure as it was changes nothing: not what the form keeps for it, and not the Total)
        if (v === price) return;
        // ANY CHANGE OF THE TEXT BY THE PERSON (a key, a paste, a cut, a drop) makes the figure theirs: the form keeps no price for it.
        grid.typed();
        setPrice(v);
        const a = Number(amountText) || 0;
        if (a) setTotal(totalField(a, Number(v) || 0));
    };
    // (a market order's total is its quote's, `useMarketTotal`: the page works none out at the best offer's price)
    /** The reading that has the order's figures: of an order that must fill whole and does not, the one of as far as it goes. */
    const said = q?.refused === "filled too little" && part ? part : q;
    const typeAmount = (text: string) => {
        const v = clean(text, px.bp);
        last.current = "amount";
        setAmount(v); setMsg(""); // prettier-ignore
        if (type !== "market") setTotal(totalNow(v));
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
        if (type === "limit") setTotal(totalNow(amountText));
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [type]);
    useMarketTotal(type === "market", said, { last, amount, total, bp: px.bp, qp: px.qp, write: (atoms) => totalText(atoms, px.qp, totalPlaces), setAmount, setTotal });

    // ---- what the person has
    const held = (id: number) => props.balances.find((b) => b.token.id === id)?.spot ?? 0n;
    const have = buy ? held(market.quote.id) : held(market.base.id);
    const nothingHeld = !props.balances.some((b) => b.spot > 0n || b.in_orders > 0n);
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
    useEffect(() => void touched.current++, [market.id, side, type, price]);
    const fill = async (part: number) => {
        if (!page.user) return;
        const p = refPrice(), fee = type === "market" ? 1 + (2 * market.fee_ppm) / 1e6 : 1, turn = touched.current; // prettier-ignore
        const a = buy ? (p ? Number(have) / 10 ** px.qp / p / fee : 0) : Number(have) / 10 ** px.bp / fee;
        const write = (most: number) => {
            const v = Math.floor(most * (part / 100) * 1e6) / 1e6;
            last.current = "amount";
            setAmount(v ? String(v) : "");
            // (at the grid price the form keeps, exactly; else at the figure in the field)
            if (type !== "market" || !v) setTotal(exact && v ? totalAt(String(v), exact) : totalField(v, p));
            setMsg("");
        };
        let most = Math.floor(a * 1e6) / 1e6;
        write(most);
        if (!limit || type === "stop") return;
        for (let i = 0; i < 4 && most > 0; i++) {
            const reads = await first(hooks.quote({ market: market.id, mode: "SPOT", side, amount: parseAmount(String(most), px.bp), limit, kind: type === "market" ? "STANDARD" : kind, expires: null, auto: true }, type === "market" ? 0n : null));
            if (touched.current !== turn || reads.unread !== undefined || reads.at_most <= have) return;
            most = Math.max(0, Math.floor(((most * Number(have)) / Number(reads.at_most)) * 1e6 - i) / 1e6);
            write(most);
        }
    };

    // ---- the preview
    // (what the trade is charged, in the token handed over: a purchase the quote token, a sale the base)
    // (A TOKEN IS ITS COIN AND ITS NAME, ONCE IN ITS CELL, in every line of the list alike: `Tok`.)
    const charged = (atoms: Quantity) => (buy ? <>{px.quote(atoms, px.qp)} <Tok t={market.quote} m={market} /></> : <>{px.base(atoms, px.bp)} <Tok t={market.base} m={market} /></>); // prettier-ignore
    // (a limit order: something of it trades now; something of it waits, or it is not known yet that nothing does)
    const fills = type === "limit" && amount > 0n && !!q && q.base > 0n, rests = type === "limit" && !!parsed && (!q || q.rests > 0n || amount === 0n); // prettier-ignore
    // "FILLS TO" SAYS THE PRICE THE ORDER IS AT, the grid price of the reading in hand: as far as the order takes the
    // market, and no further. WHILE A FIGURE THAT IS NO GRID PRICE IS TYPED IT IS NOT THAT FIGURE (a purchase typed at
    // 64,100 goes at 64,062.50 and takes nothing above it): the line then says the order's price as "Rests at" writes
    // the same price.
    const fillsSays = !parsed ? "—" : parsed.off ? px.rests(parsed.shown) : px.grid(parsed.rests_at);
    // "RESTS AT" IS SAID ONLY WHILE A FIGURE THAT IS NOT A GRID PRICE IS TYPED: it is then the line that says why what
    // is paid or got is not the amount at the figure in the field. With a grid price in the field (one the form keeps,
    // or one typed in full) the line would say the field's own figure a second time, and is not drawn; nor is it of
    // an empty field, or of a figure the plugin reads no price of. Until the plugin has read a figure just typed the
    // line stands, with what it said last or a dash.
    const restsSaid = type === "limit" && !exact && !!price && (parsedAsked === undefined || !!parsedAsked?.off);
    const restsDrawn = restsSaid && (!fills || rests), restsSays = parsed?.off && rests ? px.rests(parsed.shown) : null; // prettier-ignore
    // YOU PAY IS THE QUOTE'S: what the order takes, as the plugin says it (the trade, the fee and what is charged over
    // it, what waits): no sum of the page's. YOU GET, of a sale, is in the other token, which the quote says no one
    // figure of: what it trades for, and what the part that waits would bring at its price.
    const sum = q ? (buy ? q.at_most : q.quote + (q.rests_at && q.rests > 0n ? quoteFloor(q.rests, q.rests_at) : 0n)) : 0n;
    // WHAT IS TOO SMALL. A limit order is held by the minimum of its price (one grid position). A market order (a take) is
    // held by the exchange's least ALONE: what it hands over, its fee with it, in the token it pays with. Either is said
    // with its figure while the amount is typed.
    const taking = type === "market";
    const underMinimum = (does: Quote) => !taking && amount > 0n && does.minimum > 0n && amount < does.minimum;
    const under = !!q && underMinimum(q);
    // THE ROOM OF A LINE THAT IS NOT SAID (how far one order reaches, at a book with no such end for one order) IS TAKEN
    // BY THE FIRST LINE THAT IS SELDOM THERE: a surcharge within the fee, else what the order hands back.
    // (and so is the room of where a limit order goes, where neither "Fills to" nor "Rests at" is said: the list is
    // as high, and the button stands where it stood, when the field takes its grid price and "Rests at" goes)
    const spare = (type === "market" && !reachText) || (type === "limit" && !fills && !restsDrawn);
    const surcharged = amount > 0n && !!q && q.fee > 0n && q.surcharge > 0n;
    const handsBack = type !== "stop" && !!q && q.returned > 0n && amount > 0n && !under;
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
    let goText = (buy ? "Buy " : "Sell ") + base, goClass = buy ? "" : "s", action: "trade" | "signin" | "deposit" | "none" = "trade"; // prettier-ignore
    if (!page.user) [goText, goClass, action] = ["Sign in", "n", "signin"];
    else if (lost) [goText, goClass, action] = [lost.text, "n", "none"];
    else if (nothingHeld) [goText, goClass, action] = ["Deposit", "n", "deposit"];

    /**
     * THE BUTTON IS OFF WHILE THE ORDER AS TYPED WOULD NOT GO, AND THE REASON IS ITS OWN WORDS (`off`): nobody presses to
     * be told, and the reason is where the eye already is, in view wherever the button is. No amount: "Enter an amount".
     * No price, or one that is none: "Enter a price". Otherwise what the plugin's reading of the order says (`whyNot`).
     * It has its side's colour only while it can be pressed. Under it (`#msg`) stands only what a press was answered with.
     *
     * AND IT IS ON ONLY WHERE THE PAGE KNOWS WHAT THE ORDER AS TYPED DOES: over lines that say what a press sends
     * (`reading`). The market moves and the reading in hand stands, the button with it: it is not put off and on.
     *
     * NO FLASH BETWEEN TWO KEYS. Each key typed asks a new reading, and for a moment the one in hand is of what was
     * typed before: through that moment the grey and its words stand, where that reading left a reason. Where it left
     * none (the order would have gone), or nothing is kept, the button is off and says the page is asking
     * (`CHECKING`): nothing waits for a press, and no press is made over figures of another order. What is kept is
     * dropped with the market, the side, the order's type and kind, the account and the person, and when the amount
     * is emptied.
     */
    const priceText = type === "market" ? worstText : price, noPrice = type === "market" ? "Enter a worst price" : "Enter a price"; // prettier-ignore
    const read = type === "market" ? worstParsed : parsed;
    // (undefined: the page does not know what the order as typed does: no reading of it has come. A stop has a price to be read and no reading of what it would do.)
    // (With the words: whether their cause is inside the fold. A market order's price is its worst price, which is.)
    const priceAsked: [string, boolean] = [noPrice, type === "market"];
    // (no price read: of a limit order's figure outside the grid the words that say where it is, `outside`)
    const noRead: [string, boolean] = outside !== null ? [outside, false] : priceAsked;
    const says: [string | null, boolean] | undefined = !settled || read === undefined ? undefined : read === null ? noRead : type === "stop" ? [null, false] : !q || (q.refused === "filled too little" && !part) ? undefined : [whyNot(q, part ?? null), causeFolded(q)];
    const scope = `${page.user}:${market.id}:${side}:${type}:${kind}:${amount === 0n}`;
    const verdict = useKept(scope, says?.[0]), verdictFolded = useKept(scope, says?.[1]); // prettier-ignore
    // A READING THAT COULD NOT BE HAD: the button says so in the page's words for that kind of failure (`whyNot`), and
    // what failed the read stands under the button behind "Details" for as long as the button says it (kept between
    // two keys as the button's words are).
    const unread = useUnread(scope, q);
    const unreadDetails = useMemo(() => (unread?.raw ? { ...unread, text: "" } : null), [unread]);
    const trade = action === "trade";
    const [off, offFolded]: [string | null, boolean] =
        !trade ? [null, false] : full ? ["Order limit reached", false] : amount === 0n ? ["Enter an amount", false] : !priceText ? priceAsked : says ? [says[0], !!says[0] && says[1]] : [verdict || CHECKING, !!verdict && !!verdictFolded]; // prettier-ignore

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
    const setSays = adv ? [] : setInside.filter((s) => s);
    useEffect(() => {
        if (offFolded) setAdv(true);
    }, [offFolded]);

    /**
     * WHAT A PRESS SENDS IS WHAT THE FORM SAYS AT THE PRESS: the order of the reading in hand, whose figures the lines
     * show and whose worst price the fold shows. Nothing is asked anew between the press and the sending. (The button
     * is on only where there is such a reading, of the order as typed, that would go: the lines before the sending
     * say why not where a press comes without one, and send nothing.) Resolves to the words of why not (the form's
     * own, or the page's for a failure of the sending), or null.
     */
    const place = async (): Promise<Answered | null> => {
        if (!reading || !settled) return CHECKING;
        const priced = read;
        if (!priced) return noPrice;
        const limit = priced.limit;
        if (type === "stop") {
            // a stop sells or buys once the price passes its trigger, never worse than its worst price (`stopWorst`)
            const refused = await page.act(hooks.place_stop({ market: market.id, side, trigger: limit, amount, worst_price: stopWorst(limit), at_least: 0n, auto: true }), "Stop placed");
            if (refused) return refused;
            setAmount(""); setTotal(""); props.onPlaced(true); // prettier-ignore
            return null;
        }
        // (the order sent is the one whose figures the lines show)
        const sent = reading.order, does = reading.q; // prettier-ignore
        if (!sent || !does) return CHECKING;
        const no = whyNot(does, does.refused === "filled too little" ? (reading.part ?? null) : null);
        if (no) return no;
        const rests = does.rests > 0n && does.rests_at ? { price: does.rests_at, base: does.rests } : null;
        const pendingKey = nextKey.current++;
        if (rests) props.onPending({ key: pendingKey, market: market.id, side, ...rests }, pendingKey);
        const done = does.base > 0n ? `${buy ? "Bought" : "Sold"} ${px.base(does.base)} ${base}` : "Order placed";
        // (COLLECTED, NOT DONE is said as an order that was not placed; the form keeps what was typed: the same press sends it again.
        // A receipt that does not say what became of the order: "Order submitted", and the form is cleared as after any order sent.)
        const refused = await page.act(type === "market" ? hooks.take(market.id, side, sent.amount, sent.limit, reading.atLeast ?? 0n) : hooks.place_limit({ ...sent, expires: type === "limit" ? expiry() : null }), done, undefined, "ORDER");
        if (rests) props.onPending(null, pendingKey);
        if (refused) return refused;
        setAmount(""); setTotal(""); setWorstTyped(false); // prettier-ignore
        props.onPlaced(!!rests);
        return null;
    };
    const submit = async () => {
        if (action === "signin") return hooks.sign_in();
        if (action === "deposit") return page.open({ kind: "fund", what: "deposit", token: market.quote.id, within: market.id });
        // (The button is off while it has a reason, and the reason is its words: no press comes here with one.)
        if (off !== null) return;
        setMsg("");
        setBusy(true);
        const refused = await place();
        setBusy(false);
        if (refused) setMsg(refused);
    };

    // (balances that could not be read: under the button, behind "Details", what failed the read)
    const lostDetails = useMemo(() => (lost?.raw ? { ...lost, text: "" } : null), [lost?.raw]); // eslint-disable-line react-hooks/exhaustive-deps
    const answered: Answered = lost ? (lostDetails ?? "") : trade ? (msg === off || msg === "" ? (unread && unreadDetails && off === unread.text ? unreadDetails : "") : msg) : msg || (q && tooSmall(q)) || "";
    return (
        <section className="panel" id="form" onInputCapture={() => void touched.current++} onClickCapture={() => void touched.current++}>
            {props.marginOpen && (
                <div className="seg modes" id="modes">
                    <button aria-pressed={true} onClick={() => { props.setMode("SPOT"); setMsg(""); }}>Spot</button>
                    <button aria-pressed={false} disabled={sharesMarket} onClick={() => { props.setMode("MARGIN"); setMsg(""); }}>Margin</button>
                </div>
            )}
            <div className="sides">
                <button className="b" aria-pressed={buy} onClick={() => { setSide("BUY"); setMsg(""); setWorstTyped(false); }}>Buy</button>
                <button className="s" aria-pressed={!buy} onClick={() => { setSide("SELL"); setMsg(""); setWorstTyped(false); }}>Sell</button>
            </div>
            <div className="types" ref={kinds}>
                <button aria-pressed={type === "limit"} onClick={() => { setType("limit"); setMsg(""); }}>Limit</button>
                <button aria-pressed={type === "market"} onClick={() => { setType("market"); setMsg(""); }}>Market</button>
                {features.stops && <button aria-pressed={type === "stop"} onClick={() => { setType("stop"); setMsg(""); }}>Stop</button>}
                {foldInRow && <FoldPress open={adv} says={["Advanced"]} set={setAdv} />}
            </div>
            {/* (ON A PHONE THE PRICE'S LABEL STANDS INSIDE ITS BOX, at the left: `PriceLabel`) */}
            {type !== "market" && (
                <label className="fld" id="f-price">
                    {!narrow && <PriceLabel says={type === "stop" ? "Trigger price" : "Price"} />}
                    <div className="inp">{narrow && <PriceLabel says={type === "stop" ? "Trigger price" : "Price"} />}<Figure id="price" placeholder="0" value={price} set={typePrice} places={px.typed} {...grid.field} /><em><Tok t={market.quote} m={market} /></em></div>
                </label>
            )}
            <label className={halves ? "fld half" : "fld"} id="f-amount">
                <span>Amount{halves && <em><Tok t={market.base} m={market} /></em>}</span>
                <div className="inp"><Figure id="amount" placeholder="0" value={amountText} set={typeAmount} places={px.bp} />{!halves && <em><Tok t={market.base} m={market} /></em>}</div>
            </label>
            <div className="pct">
                {[25, 50, 75, 100].map((p) => <button key={p} data-pct={p} disabled={!!lost} onClick={() => void fill(p)}>{p === 100 ? "Max" : p + "%"}</button>)}
            </div>
            {type !== "stop" && (
                <label className={halves ? "fld half" : "fld"} id="f-total">
                    <span>Total{halves && <em><Tok t={market.quote} m={market} /></em>}</span>
                    <div className="inp"><Figure id="total" placeholder="0" value={total} set={typeTotal} places={px.qp} />{!halves && <em><Tok t={market.quote} m={market} /></em>}</div>
                </label>
            )}
            {type !== "stop" && (
                <>
                    {foldInRow ? <FoldSet says={setSays} /> : <FoldPress open={adv} says={["Advanced", ...setSays]} set={setAdv} />}
                    <div id="advbox" hidden={!adv}>
                        {adv && type === "limit" && (
                            <>
                                <div className="fld" id="f-kind">
                                    <span>Order</span>
                                    <div className="kind">
                                        <select id="kind" aria-label="Order" value={kind} onChange={(e) => { setKind(e.target.value as OrderKind); setMsg(""); }}>
                                            <option value="STANDARD">Standard</option>
                                            <option value="POST_ONLY">Post only</option>
                                            {features.lending && <option value="LEND">Lend</option>}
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
            {/* (a Lend order's chip has its room from the choice of Lend on, ex.css `#lendchip`: what the plugin then says of the order fills it, and moves nothing) */}
            {features.stage2 && kind === "LEND" && type === "limit" && (
                <div id="lendchip">{lq && lq.earning !== null && (lq.earning ? <span className="tag b" data-earning="true">● Earning</span> : <span className="tag warn" data-earning="false">▲ Not earning at this price</span>)}</div>
            )}
            {/* THE LINES HAVE THEIR PLACES, AND THE PLACES ARE THOSE OF THE KIND OF ORDER (Limit, Market or Stop), NOT OF ITS
                FIGURES (as the margin form's, components/margin.tsx). A limit order: what is available, where it fills to
                or where it rests (the one place of the two), what is paid or got, the fee. A market order: what is
                available, its average price, how far one order reaches, what is paid or got, the fee. A place with nothing
                to say says a dash; how far one order reaches, said only of a book deep enough to have an end for one order,
                keeps its room EMPTY AT THE FOOT of the lines where it is not said (`.blank`). Each is one line of text of
                one height (ex.css `#lines`). So figures that come, change or go move nothing under the lines: the button
                stands where it stood. WHAT IS SELDOM THERE has no place (`data-extra`: a limit order that fills in part and
                rests; a surcharge within the fee; what an order hands back): it is a line more INSIDE the same room, which
                then scrolls (`useHeldLines`). Where the room of how far one order reaches is empty, the first such line
                stands in it and is no line more (`spare`): nothing scrolls while every line has a room. */}
            <div className="sum" id="lines" ref={lines}>
                {/* what the app does later with no press, or that it asks then: by the person's switch (`timeSays`, `stopSays`) */}
                {timeSays && <div className="note" id="exp-does">{timeSays.says}{timeSays.whileOpen && <> {timeSays.whileOpen}</>}</div>}
                {stopSays && <div className="note" id="stop-does">{stopSays.says}{stopSays.whileOpen && <> {stopSays.whileOpen}</>}</div>}
                {/* THE ONE QUESTION, beside what the stop will do, while the switch is off: put at this button's press alone.
                    AND BESIDE AN ORDER'S TIME, where the form says the order will ask then: who sets a time expects the
                    order cancelled at it, and the one press that makes it so stands where they read that it is not. */}
                {timeSays && page.sends === false && <div className="note" id="exp-allow"><Allow /></div>}
                {type === "stop" && page.sends === false && <div className="note" id="stop-allow"><Allow /></div>}
                <div id="r-avail"><span>Available</span><b id="avail">{page.user && !lost ? <>{buy ? px.quote(have, px.qp) : px.base(have, px.bp)} <Tok t={buy ? market.quote : market.base} m={market} /></> : "—"}</b></div>
                {fills && <div id="r-fills"><span>Fills to</span><b id="fills">{fillsSays}</b></div>}
                {restsDrawn && <div id="r-rests" data-extra={fills ? "" : undefined}><span>Rests at</span><b id="rests" className={restsSays !== null ? "rest" : undefined}>{restsSays ?? "—"}</b></div>}
                {type === "market" && <div id="r-avg"><span>Avg. price</span><b id="avg">{q && q.base > 0n ? px.text(px.ratio(q)) : "—"}</b></div>}
                {type === "market" && reachText && <div id="r-reach"><span>One order reaches to</span><b id="reach">{reachText} now</b></div>}
                {type !== "stop" && (
                    <div id="r-est"><span id="l-est">{buy ? "You pay" : "You get"}</span><b id="est">{amount && q && sum > 0n ? <>{(type === "market" ? "≈ " : "") + px.quote(sum, px.qp)} <Tok t={market.quote} m={market} /></> : "—"}</b></div>
                )}
                {type !== "stop" && <FeeLines q={amount ? q : null} rate={market.fee_ppm} write={charged} dash room={spare} />}
                {handsBack && <div id="r-returned" data-extra={spare && !surcharged ? undefined : ""}><span>Returned</span><b id="returned">{px.base(q.returned)} <Tok t={market.base} m={market} /></b></div>}
                {spare && !surcharged && !handsBack && <div className="blank" aria-hidden="true" />}
            </div>
            {/* (the button and its line: always in view, ex.css `.gobox`; what is in view ends at it, `useKeptBox`) */}
            <div className="gobox" id="gobox" ref={kept}>
            {/* (the button is of one height whatever it says: words that are no short label, as the reason it is off,
                take two lines at the most, ex.css `#go .says`; all of them are its tip) */}
            <button id="go" className={goClass} disabled={busy || off !== null || action === "none"} title={off ?? undefined} onClick={() => void submit()}>{off !== null ? <span className="says">{off}</span> : action === "trade" ? <>{buy ? "Buy " : "Sell "}<Tok t={market.base} m={market} /></> : goText}</button>
            {/* (What a press was answered with; not what the button says itself by now. To somebody the button does not trade for, signed out or with nothing held, the minimums are said here and nothing of what they have.) */}
            <div id="msg" role="status" className={calmly(answered) ? "calm" : undefined}><Answer answer={answered} /></div>
            </div>
        </section>
    ); // prettier-ignore
}


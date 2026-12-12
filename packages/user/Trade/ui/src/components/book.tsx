// THE BOOK AS ONE LADDER (the old Exchange page's): the sellers above,
// the nearest to the market at the bottom of their part; then the
// market's own line (the pool's price, and the spread between the best
// buyer and the best seller); then the buyers, the nearest on top. Each
// row: price, amount (in the base token) and the running total from the
// market outwards, with a bar behind it as long as that total. A press
// on a row puts its price in the ticket.
//
// Drawn like the other lists: the rows are made once and, in the frame
// after an event, only the cells whose text differs are written (`put`).
// Nothing is asked: the levels are what the page holds (the first of
// each side; "More levels" reads the next).
import { useEffect, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";
import { amountWords, baseFor, priceNumber, priceWords } from "@/lib/num";
import type { Store } from "@/lib/store";
import { put } from "@/lib/vlist";

/** How many levels of a side the ladder shows at first, and how many more with each press. */
export const LADDER_STEP = 10;
/** The most levels of a side it draws (the nearest); the depth chart shows all that are held. */
export const LADDER_MOST = 50;

type Row = HTMLElement & { _level: number };

const makeRow = (side: 0 | 1): Row => {
    const row = document.createElement("div") as unknown as Row;
    row.className = `trade-row trade-row-ladder ${side === 0 ? "trade-bid" : "trade-ask"}`;
    row.setAttribute("role", "listitem");
    const bar = document.createElement("i");
    row.appendChild(bar);
    for (const name of ["trade-price", "trade-num", "trade-num trade-total"]) {
        const cell = document.createElement("span");
        cell.className = name;
        row.appendChild(cell);
    }
    return row;
};

/** A side's nearest `count` levels: each one's size in base atoms and the running total, best first. */
export const ladderSide = (store: Store, side: 0 | 1, count: number): { m: number; x: number; size: bigint; total: bigint }[] => {
    const s = store.sides[side];
    const out = [];
    let total = 0n;
    for (let i = 0; i < s.keys.length && i < count; i++) {
        const level = s.rows.get(s.keys[i]);
        if (!level) continue;
        // A bid offers quote: its size in base is what that buys at its price.
        const size = side === 0 ? baseFor(BigInt(level.remaining), level) : BigInt(level.remaining);
        total += size;
        out.push({ m: level.m, x: level.x, size, total });
    }
    return out;
};

/** The best buyer's and best seller's price of the open market, and the spread between them: in the tokens' own units; 0 where a side is empty. */
export const spreadOf = (store: Store): { bid: number; ask: number; spread: number; percent: number } => {
    const m = store.market();
    const [pb, pq] = m ? [store.tokens.get(m.base)?.precision ?? 0, store.tokens.get(m.quote)?.precision ?? 0] : [0, 0];
    const best = (side: 0 | 1) => {
        const s = store.sides[side];
        const level = s.keys.length ? s.rows.get(s.keys[0]) : undefined;
        return level ? priceNumber(level.m, level.x, pb, pq) : 0;
    };
    const [bid, ask] = [best(0), best(1)];
    const spread = bid > 0 && ask > 0 ? ask - bid : 0;
    return { bid, ask, spread, percent: spread > 0 ? (spread / ((ask + bid) / 2)) * 100 : 0 };
};

export const percentWords = (percent: number): string => (percent >= 10 ? percent.toFixed(1) : percent >= 0.1 ? percent.toFixed(2) : percent.toFixed(3)) + "%";

export const Ladder = ({ trade, onPick }: { trade: Trade; onPick: (m: number, x: number) => void }) => {
    const { store, plugin } = trade;
    const asks = useRef<HTMLDivElement>(null);
    const bids = useRef<HTMLDivElement>(null);
    const mid = useRef<HTMLDivElement>(null);
    const [count, setCount] = useState(LADDER_STEP);
    const [more, setMore] = useState(false);
    // (A side with no order: the pool alone quotes there, and the ladder says so.)
    const [none, setNone] = useState<[boolean, boolean]>([false, false]);
    const shown = useRef(count);
    shown.current = count;

    useEffect(() => {
        const hosts = [bids.current!, asks.current!] as const;
        const rows: [Row[], Row[]] = [[], []];
        const draw = () => {
            const m = store.market();
            const base = m ? store.tokens.get(m.base) : undefined;
            const quote = m ? store.tokens.get(m.quote) : undefined;
            const [pb, pq] = [base?.precision ?? 0, quote?.precision ?? 0];
            const sides = [ladderSide(store, 0, shown.current), ladderSide(store, 1, shown.current)] as const;
            const most = [sides[0].at(-1)?.total ?? 0n, sides[1].at(-1)?.total ?? 0n].reduce((a, b) => (a > b ? a : b), 0n);
            for (const side of [0, 1] as const) {
                const levels = sides[side];
                const host = hosts[side];
                const held = rows[side];
                while (held.length < levels.length) {
                    const row = makeRow(side);
                    held.push(row);
                    host.appendChild(row);
                }
                while (held.length > levels.length) held.pop()!.remove();
                for (let i = 0; i < levels.length; i++) {
                    // The sellers are drawn from the far end down to the nearest; the buyers from the nearest down.
                    const at = side === 1 ? levels.length - 1 - i : i;
                    const level = levels[at];
                    const row = held[i];
                    row._level = at;
                    put(row.children[1] as HTMLElement, priceWords(priceNumber(level.m, level.x, pb, pq)));
                    put(row.children[2] as HTMLElement, amountWords(`${level.size}`, pb));
                    put(row.children[3] as HTMLElement, amountWords(`${level.total}`, pb));
                    const width = most > 0n ? `${Number((level.total * 1000n) / most) / 10}%` : "0%";
                    const bar = row.children[0] as HTMLElement & { _w?: string };
                    if (bar._w !== width) {
                        bar._w = width;
                        bar.style.width = width;
                    }
                }
            }
            // The market's own line: the pool's price, and the spread of the orders.
            const price = m && Number(m.pool_base) > 0 ? (Number(m.pool_quote) / Number(m.pool_base)) * 10 ** (pb - pq) : 0;
            const { bid, ask, spread, percent } = spreadOf(store);
            const el = mid.current!;
            put(el.children[0] as HTMLElement, priceWords(price));
            put(el.children[1] as HTMLElement, `${quote?.label ?? ""} · pool price`);
            put(el.children[2] as HTMLElement, spread > 0 ? `Spread ${priceWords(spread)} (${percentWords(percent)})` : bid > 0 || ask > 0 ? "One side has no orders" : "No orders yet: the pool trades at every price");
            const next = store.sides[0].keys.length > shown.current || store.sides[1].keys.length > shown.current || store.sides[0].more || store.sides[1].more;
            setMore(next && shown.current < LADDER_MOST);
            const empty: [boolean, boolean] = [sides[0].length === 0, sides[1].length === 0];
            setNone((held) => (held[0] === empty[0] && held[1] === empty[1] ? held : empty));
        };
        draw();
        const press = (side: 0 | 1) => (e: Event) => {
            let el = e.target as HTMLElement | null;
            while (el && el.parentElement !== hosts[side]) el = el.parentElement;
            if (!el) return;
            const s = store.sides[side];
            const level = s.rows.get(s.keys[(el as Row)._level]);
            if (level) onPick(level.m, level.x);
        };
        const [pressBid, pressAsk] = [press(0), press(1)];
        hosts[0].addEventListener("click", pressBid);
        hosts[1].addEventListener("click", pressAsk);
        const off = store.onFlush((d) => {
            if (d.levelsMoved[0] || d.levelsMoved[1] || d.levels[0].length > 0 || d.levels[1].length > 0 || d.pool) draw();
        });
        return () => {
            off();
            hosts[0].removeEventListener("click", pressBid);
            hosts[1].removeEventListener("click", pressAsk);
            hosts[0].replaceChildren();
            hosts[1].replaceChildren();
        };
    }, [store, onPick, count]);

    // "More levels": ten more of each side; the next of a side are read where the page holds no more of it.
    const deeper = () => {
        const next = Math.min(LADDER_MOST, count + LADDER_STEP);
        for (const side of [0, 1] as const) {
            const s = store.sides[side];
            if (s.more && s.keys.length < next) void plugin.call("more_levels", { side }).then((page) => store.addLevels(side, page.levels, page.more));
        }
        setCount(next);
    };
    const m = store.market();
    return (
        <section className="trade-card trade-ladder" id="book" aria-label="The book">
            <div className="trade-row trade-row-ladder trade-head">
                <i />
                <span className="trade-price">Price {m ? (store.tokens.get(m.quote)?.label ?? "") : ""}</span>
                <span className="trade-num">Amount {m ? (store.tokens.get(m.base)?.label ?? "") : ""}</span>
                <span className="trade-num">Total</span>
            </div>
            {none[1] && (
                <p className="trade-line trade-ladder-none" id="asks-none">
                    No sell orders yet. The pool sells at every price from its own upward.
                </p>
            )}
            <div ref={asks} id="asks" className="trade-ladder-side" role="list" aria-label="Sellers" />
            <div ref={mid} className="trade-ladder-mid" id="book-mid">
                <strong id="book-mid-price" />
                <span />
                <span id="book-spread" />
            </div>
            <div ref={bids} id="bids" className="trade-ladder-side" role="list" aria-label="Buyers" />
            {none[0] && (
                <p className="trade-line trade-ladder-none" id="bids-none">
                    No buy orders yet. The pool buys at every price from its own downward.
                </p>
            )}
            <div className="trade-ladder-foot">
                <span className="trade-legend">
                    <i className="buy" /> Buyers <i className="sell" /> Sellers
                </span>
                <span className="trade-grow" />
                {more && (
                    <button type="button" className="trade-link" id="ladder-more" onClick={deeper}>
                        More levels
                    </button>
                )}
            </div>
        </section>
    );
};

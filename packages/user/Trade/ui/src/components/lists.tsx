// The three lists that events change: the book's two sides, the trades,
// the user's orders. Each is a virtual list (lib/vlist.ts) patched from
// the store's note of what changed, once a frame: React draws their
// frames once and is not involved in an event.
import { useEffect, useRef } from "react";

import { amountWords, baseFor, priceNumber, priceWords } from "@/lib/num";
import type { Order } from "@/lib/plugin";
import type { Store } from "@/lib/store";
import { VList, put } from "@/lib/vlist";

export const ROW = 28;

const precisions = (store: Store): [number, number, string, string] => {
    const m = store.market();
    const base = m ? store.tokens.get(m.base) : undefined;
    const quote = m ? store.tokens.get(m.quote) : undefined;
    return [base?.precision ?? 0, quote?.precision ?? 0, base?.label ?? "", quote?.label ?? ""];
};

const cells = (className: string, count: number, classes: string[] = []) => () => {
    const row = document.createElement("div");
    row.className = className;
    for (let i = 0; i < count; i++) {
        const cell = document.createElement("span");
        cell.className = classes[i] ?? "";
        row.appendChild(cell);
    }
    return row;
};

/** One side of the book: price and size (in the base token), best first. A press on a row gives its price. */
export const BookSideList = ({ store, side, onPick }: { store: Store; side: 0 | 1; onPick: (m: number, x: number) => void }) => {
    const host = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const el = host.current!;
        const fill = (row: HTMLElement, index: number) => {
            const s = store.sides[side];
            const level = s.rows.get(s.keys[index]);
            if (!level) return;
            const [pb, pq] = precisions(store);
            put(row.children[0] as HTMLElement, priceWords(priceNumber(level.m, level.x, pb, pq)));
            // A bid offers quote: its size in base is what that buys at its price.
            const size = side === 0 ? baseFor(BigInt(level.remaining), level).toString() : level.remaining;
            put(row.children[1] as HTMLElement, amountWords(size, pb));
        };
        const list = new VList(el, ROW, cells(`trade-row trade-row-2 ${side === 0 ? "trade-bid" : "trade-ask"}`, 2, ["trade-price", "trade-num"]), fill);
        list.setCount(store.sides[side].keys.length);
        const press = (e: Event) => {
            const index = list.indexOf(e.target);
            const level = index < 0 ? undefined : store.sides[side].rows.get(store.sides[side].keys[index]);
            if (level) onPick(level.m, level.x);
        };
        el.addEventListener("click", press);
        const off = store.onFlush((dirty) => {
            const s = store.sides[side];
            if (dirty.levelsMoved[side] || dirty.pool) {
                list.setCount(s.keys.length);
                return;
            }
            const keys = dirty.levels[side];
            list.begin();
            for (let i = 0; i < keys.length; i++) {
                const at = s.find(keys[i]);
                if (at >= 0) list.patch(at);
            }
        });
        return () => {
            off();
            el.removeEventListener("click", press);
            el.replaceChildren();
        };
    }, [store, side, onPick]);
    return <div ref={host} id={side === 0 ? "bids" : "asks"} className="trade-list" role="list" aria-label={side === 0 ? "Buyers" : "Sellers"} />;
};

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const two = (n: number) => (n < 10 ? `0${n}` : String(n));

/**
 * A moment (ms since 1970) in this device's local time: the time of day, and the date in front of it when it is
 * not today's (`now`: this moment, ms).
 */
export const momentWords = (ms: number, now: number): string => {
    const d = new Date(ms);
    const t = new Date(now);
    const time = `${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
    const today = d.getFullYear() === t.getFullYear() && d.getMonth() === t.getMonth() && d.getDate() === t.getDate();
    if (today) return time;
    return `${d.getDate()} ${MONTHS[d.getMonth()]}${d.getFullYear() === t.getFullYear() ? "" : ` ${d.getFullYear()}`} ${time}`;
};

/**
 * When a trade or a history entry happened: its block's time where the service or the host said it (Amendment 12,
 * D1 and D3). A trade that came by its event a moment ago and whose block's time is not said yet: when it arrived
 * (`at`, this device's clock, set right by `skew` where a block's time showed how far it is off). Neither: a list
 * of a build from before the amendment, which gives no time.
 */
export const timeWords = (row: { time?: number; at?: number }, now: number, skew = 0): string => {
    if (row.time) return momentWords(row.time * 1000, now);
    if (row.at !== undefined) return momentWords(row.at + skew, now + skew);
    return "earlier";
};

/** The newest trades: bought or sold, the price paid, the size, the time. */
export const TradesList = ({ store }: { store: Store }) => {
    const host = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const el = host.current!;
        const fill = (row: HTMLElement, index: number) => {
            const t = store.trades[index];
            if (!t) return;
            const [pb, pq] = precisions(store);
            const price = Number(t.base) > 0 ? (Number(t.quote) / Number(t.base)) * 10 ** (pb - pq) : 0;
            row.className = `trade-row trade-row-4 ${t.side === 0 ? "trade-bid" : "trade-ask"}`;
            put(row.children[0] as HTMLElement, t.side === 0 ? "Bought" : "Sold");
            put(row.children[1] as HTMLElement, priceWords(price));
            put(row.children[2] as HTMLElement, amountWords(t.base, pb));
            put(row.children[3] as HTMLElement, timeWords(t, store.clock(), store.skew));
        };
        const list = new VList(el, ROW, cells("trade-row trade-row-4", 4, ["", "trade-price", "trade-num", "trade-time"]), fill);
        list.setCount(store.trades.length);
        const off = store.onFlush((dirty) => {
            if (dirty.trades || dirty.pool) list.setCount(store.trades.length);
        });
        return () => {
            off();
            el.replaceChildren();
        };
    }, [store]);
    return <div ref={host} id="trades" className="trade-list" role="list" aria-label="Recent trades" />;
};

/** Whether a claim would do something (A6): something to pay, or a closed level to clear. */
export const canClaim = (o: Order): boolean => o.claimable !== "0" || o.closed;

/** The user's orders, newest first: what is left, what can be claimed, and the two presses. */
export const OrdersList = ({ store, onAct, busy }: { store: Store; onAct: (what: "cancel" | "claim", order: Order) => void; busy: React.RefObject<number> }) => {
    const host = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const el = host.current!;
        // At phone width a row is two lines: the figures under the side and price.
        const tall = matchMedia("(max-width: 480px)").matches;
        const make = () => {
            const row = cells(`trade-row trade-row-order${tall ? " tall" : ""}`, 4, ["", "trade-price", "trade-num", "trade-num"])();
            for (const [what, label] of [
                ["claim", "Claim"],
                ["cancel", "Cancel"],
            ]) {
                const button = document.createElement("button");
                button.type = "button";
                button.dataset.what = what;
                button.textContent = label;
                button.className = "trade-row-button";
                row.appendChild(button);
            }
            return row;
        };
        const orderAt = (index: number) => store.orders.get(store.orderIds[store.orderIds.length - 1 - index]);
        const fill = (row: HTMLElement, index: number) => {
            const o = orderAt(index);
            if (!o) return;
            const [pb, pq, bl, ql] = precisions(store);
            const bid = o.side === 0;
            row.dataset.order = String(o.id);
            put(row.children[0] as HTMLElement, bid ? "Buy" : "Sell");
            (row.children[0] as HTMLElement).className = bid ? "trade-bid" : "trade-ask";
            put(row.children[1] as HTMLElement, priceWords(priceNumber(o.m, o.x, pb, pq)));
            // A bid offers quote and earns base; an ask the other way.
            put(row.children[2] as HTMLElement, `${tall ? "Left " : ""}${amountWords(o.remaining, bid ? pq : pb)} ${bid ? ql : bl}${o.closed ? " (closed)" : ""}`);
            put(row.children[3] as HTMLElement, `${tall ? "To claim " : ""}${amountWords(o.claimable, bid ? pb : pq)} ${bid ? bl : ql}`);
            const claim = row.children[4] as HTMLButtonElement;
            const off = !canClaim(o) || busy.current === o.id;
            if (claim.disabled !== off) claim.disabled = off;
            const cancel = row.children[5] as HTMLButtonElement;
            if (cancel.disabled !== (busy.current === o.id)) cancel.disabled = busy.current === o.id;
        };
        const list = new VList(el, tall ? 56 : 34, make, fill);
        list.setCount(store.orderIds.length);
        const press = (e: Event) => {
            const what = (e.target as HTMLElement).dataset?.what as "cancel" | "claim" | undefined;
            const order = what ? orderAt(list.indexOf(e.target)) : undefined;
            if (what && order) onAct(what, order);
        };
        el.addEventListener("click", press);
        const index = (id: number): number => {
            // `orderIds` ascends; the list shows it from the end.
            const ids = store.orderIds;
            let low = 0;
            let high = ids.length - 1;
            while (low <= high) {
                const mid = (low + high) >> 1;
                if (ids[mid] === id) return ids.length - 1 - mid;
                if (ids[mid] < id) low = mid + 1;
                else high = mid - 1;
            }
            return -1;
        };
        const off = store.onFlush((dirty) => {
            if (dirty.ordersMoved || dirty.pool) {
                list.setCount(store.orderIds.length);
                return;
            }
            list.begin();
            for (let i = 0; i < dirty.orders.length; i++) {
                const at = index(dirty.orders[i]);
                if (at >= 0) list.patch(at);
            }
        });
        return () => {
            off();
            el.removeEventListener("click", press);
            el.replaceChildren();
        };
    }, [store, onAct, busy]);
    return <div ref={host} id="orders" className="trade-list trade-list-orders" role="list" aria-label="Your orders" />;
};

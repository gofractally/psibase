// The lists that events change beside the book's ladder (book.tsx): the
// trades and the user's orders. Each is a virtual list (lib/vlist.ts) patched from
// the store's note of what changed, once a frame: React draws their
// frames once and is not involved in an event.
import { useEffect, useRef } from "react";

import { amountWords, priceNumber, priceWords } from "@/lib/num";
import { orderWords } from "@/lib/funds";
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

/**
 * The user's orders, newest first: how much was filled and what is left, where it stands, and Cancel. Nothing
 * here asks the person to collect anything: what an order earned is in their balance as shown (lib/funds.ts).
 */
export const OrdersList = ({ store, onCancel, busy }: { store: Store; onCancel: (order: Order) => void; busy: React.RefObject<number> }) => {
    const host = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const el = host.current!;
        // At phone width a row is two lines: the figures under the side and price.
        const tall = matchMedia("(max-width: 480px)").matches;
        const make = () => {
            const row = cells(`trade-row trade-row-order${tall ? " tall" : ""}`, 4, ["", "trade-price", "trade-num", "trade-status"])();
            const button = document.createElement("button");
            button.type = "button";
            button.dataset.what = "cancel";
            button.textContent = "Cancel";
            button.className = "trade-row-button";
            row.appendChild(button);
            return row;
        };
        const orderAt = (index: number) => store.orders.get(store.orderIds[store.orderIds.length - 1 - index]);
        const fill = (row: HTMLElement, index: number) => {
            const o = orderAt(index);
            if (!o) return;
            const [pb, pq, bl, ql] = precisions(store);
            const bid = o.side === 0;
            const { filled, left, status } = orderWords(o);
            row.dataset.order = String(o.id);
            row.dataset.status = status;
            put(row.children[0] as HTMLElement, bid ? "Buy" : "Sell");
            (row.children[0] as HTMLElement).className = bid ? "trade-bid" : "trade-ask";
            put(row.children[1] as HTMLElement, priceWords(priceNumber(o.m, o.x, pb, pq)));
            // A bid offers quote and receives base; an ask the other way. What is left of an order whose price level
            // has ended comes back to the balance: "returned".
            put(row.children[2] as HTMLElement, `Filled ${amountWords(`${filled}`, bid ? pb : pq)} ${bid ? bl : ql}, ${amountWords(`${left}`, bid ? pq : pb)} ${bid ? ql : bl} ${status === "ended" ? "returned" : "left"}`);
            put(row.children[3] as HTMLElement, status === "ended" ? "Ended" : status === "filled" ? "Filled" : status === "partly filled" ? "Partly filled" : "Open");
            const cancel = row.children[4] as HTMLButtonElement;
            if (cancel.disabled !== (busy.current !== 0)) cancel.disabled = busy.current !== 0;
        };
        const list = new VList(el, tall ? 56 : 34, make, fill);
        list.setCount(store.orderIds.length);
        const press = (e: Event) => {
            const what = (e.target as HTMLElement).dataset?.what;
            const order = what === "cancel" ? orderAt(list.indexOf(e.target)) : undefined;
            if (order) onCancel(order);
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
    }, [store, onCancel, busy]);
    return <div ref={host} id="orders" className="trade-list trade-list-orders" role="list" aria-label="Your orders" />;
};

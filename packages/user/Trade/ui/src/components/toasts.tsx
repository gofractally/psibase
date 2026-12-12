// Passing lines for the account's own news (an order of theirs was
// filled by somebody else's trade, an order was cancelled, a deposit
// arrived, a withdrawal left), and the page's last line: whether it is
// live, the block it stands at, and what it talks to.
//
// A toast goes by itself: its CSS animation ends and the element is
// taken out (no timer of the page's own).
import { useEffect, useRef, useState } from "react";

import type { Trade } from "@/hooks/use-trade";
import { useStorePart } from "@/hooks/use-trade";
import { amountWords, priceNumber, priceWords } from "@/lib/num";
import type { Note, Store } from "@/lib/store";

import { momentWords } from "./lists";

const token = (store: Store, id: number) => store.tokens.get(id) ?? { precision: 0, label: `Token ${id}` };

/** A note in a person's words. */
export const noteWords = (store: Store, note: Note): string => {
    if (note.what === "filled") {
        const o = note.order;
        const m = store.markets.get(o.market);
        if (!m) return "One of your orders was filled.";
        const [base, quote] = [token(store, m.base), token(store, m.quote)];
        const earns = o.side === 0 ? base : quote;
        const price = priceWords(priceNumber(o.m, o.x, base.precision, quote.precision));
        return `Your ${o.side === 0 ? "buy" : "sell"} order at ${price} was ${note.done ? "filled" : "partly filled"}: +${amountWords(`${note.gained}`, earns.precision)} ${earns.label} in your balance.`;
    }
    const a = note.entry;
    if (note.what === "cancelled") {
        const m = store.markets.get(a.market);
        const parts: string[] = [];
        if (m && a.base !== "0") parts.push(`${amountWords(a.base, token(store, m.base).precision)} ${token(store, m.base).label}`);
        if (m && a.quote !== "0") parts.push(`${amountWords(a.quote, token(store, m.quote).precision)} ${token(store, m.quote).label}`);
        return parts.length ? `Order cancelled: ${parts.join(" and ")} back in your balance.` : "Order cancelled.";
    }
    const t = token(store, a.token);
    const amount = `${amountWords(a.amount, t.precision)} ${t.label}`;
    return note.what === "deposit" ? `Deposit arrived: ${amount} to trade with.` : `Withdrawn to your wallet: ${amount}.`;
};

/** The tokens a note names. */
const tokensOf = (store: Store, note: Note): number[] => {
    const m = store.markets.get(note.what === "filled" ? note.order.market : note.entry.market);
    return [...(m ? [m.base, m.quote] : []), ...(note.what === "filled" ? [] : [note.entry.token])];
};

export const Toasts = ({ trade }: { trade: Trade }) => {
    const { store, learn } = trade;
    const [shown, setShown] = useState<{ id: number; text: string; what: string }[]>([]);
    const next = useRef(1);
    useEffect(() => {
        let live = true;
        const off = store.onFlush((d) => {
            if (!d.notes || store.notes.length === 0) return;
            const notes = store.notes.splice(0);
            const say = () => {
                if (!live) return;
                const fresh = notes.map((note) => ({ id: next.current++, text: noteWords(store, note), what: note.what }));
                // (The newest four: a burst of fills does not cover the page.)
                setShown((held) => [...held, ...fresh].slice(-4));
            };
            // (A token the page was not told how to write yet is asked first: a line never names a token by a wrong unit.)
            const ids = notes.flatMap((note) => tokensOf(store, note));
            if (ids.every((id) => !id || store.tokens.get(id)?.known)) say();
            else void learn(ids).then(say);
        });
        return () => {
            live = false;
            off();
        };
    }, [store, learn]);
    return (
        <div className="trade-toasts" id="toasts" role="status" aria-live="polite">
            {shown.map((t) => (
                <p key={t.id} className="trade-toast" data-what={t.what} onAnimationEnd={() => setShown((held) => held.filter((h) => h.id !== t.id))} onClick={() => setShown((held) => held.filter((h) => h.id !== t.id))}>
                    {t.text}
                </p>
            ))}
        </div>
    );
};

/**
 * The page's last line. Whether what is shown is live; the block it stands at (with the block's time where the
 * network says it); and what the page talks to: the exchange's service, and which of the standard's rules its
 * build is known to have, from its answers (a visitor's page asks nothing personal, so it knows less).
 */
export const Footer = ({ trade }: { trade: Trade }) => {
    useStorePart(trade.store, (d) => d.head || d.pool || d.trades || d.funds || d.markets);
    const { store } = trade;
    const live = !!trade.user && trade.status === "live";
    const state = !trade.user ? "As of when it was read" : live ? "Live" : trade.status === "starting" ? "Starting" : "Not live";
    const rules = !store.build.known ? "" : store.build.allMarkets ? "rules through Amendment 16" : store.build.collects ? "rules through Amendment 15" : "rules from before Amendment 15";
    return (
        <footer className="trade-footer" id="footer">
            <span id="footer-state" data-state={live ? "live" : trade.user ? trade.status : "visitor"}>
                <i className={live ? "on" : ""} /> {state}
            </span>
            <span id="footer-block" data-block={store.block}>
                Block {store.block.toLocaleString("en-US")}
                {store.timed && store.time ? ` · ${momentWords(store.time * 1000, store.clock())}` : ""}
            </span>
            <span className="trade-grow" />
            <span id="footer-build">
                Exchange service: trade
                {rules ? ` · ${rules}` : ""}
            </span>
        </footer>
    );
};

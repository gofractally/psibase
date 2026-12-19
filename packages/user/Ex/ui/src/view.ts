// What the views share: the page's context, and how a market, a token, a
// price and a refusal are put into a person's words.
import { createContext, useContext } from "react";

import type { AutoState, ExHooks, Features, Market, MarketId, Open, OrderId, Price, Quantity, Ratio, Receipt, Settings, Side, StopState, TokenId, TokenInfo } from "./hooks";
import { amount, fixed, gridNumber, priceDecimals, ratioNumber } from "./lib/num";

/** A limit order sent and not yet answered: shown in Open orders as pending. */
export type Pending = { key: number; market: MarketId; side: Side; price: Price; base: Quantity };

export type Page = {
    hooks: ExHooks;
    features: Features;
    settings: Settings;
    user: string | null;
    markets: Market[];
    /** A word at the foot of the page. */
    toast(text: string): void;
    /** Sends an intent; says `done` when it is applied, or the refusal's words. Resolves to the words of refusal, or null. */
    act(intent: Promise<Receipt>, done: string): Promise<string | null>;
    /** The wallet is asked to let this app read the balances: `act`, which says "Wallet shown". */
    read(): Promise<string | null>;
    /** The market shown is changed. */
    go(market: MarketId): void;
    /** The market of these two tokens and this fee is shown as soon as the markets list has it (a market just made). */
    goWhenListed(base: TokenId, quote: TokenId, fee: number): void;
    /** A sheet is opened over the page. */
    open(sheet: Sheet): void;
};
/** The sheets: deposit and withdraw, transfer (Spot and the Margin account of the market shown), the pool, a sale of shares, a new market, an order's time. */
export type Sheet =
    | { kind: "fund"; what: "deposit" | "withdraw"; token: TokenId }
    | { kind: "transfer"; token: TokenId }
    | { kind: "payback" }
    | { kind: "lend"; order: OrderId }
    | { kind: "enter" | "exit" | "sell"; market: MarketId }
    | { kind: "new"; shares?: { token: TokenId; of: MarketId } }
    | { kind: "expiry"; order: OrderId };
export const PageContext = createContext<Page | null>(null);
export const usePage = (): Page => {
    const page = useContext(PageContext);
    if (!page) throw new Error("no page");
    return page;
};

/** What a person calls a token. A pool's share token has no name of its own: it is named by its market. */
export function tokenLabel(token: TokenInfo, markets: Market[], depth = 0): string {
    if (token.name) return token.name;
    const of = depth < 4 ? markets.find((m) => m.share_token === token.id) : undefined;
    return of ? `${tokenLabel(of.base, markets, depth + 1)}/${tokenLabel(of.quote, markets, depth + 1)} Pool` : `Token ${token.id}`;
}
export const pairName = (m: Market, markets: Market[]): string => `${tokenLabel(m.base, markets)}/${tokenLabel(m.quote, markets)}`;

/**
 * A market's prices and amounts, for reading. AN AMOUNT IS WRITTEN WITH ITS OWN TOKEN'S PLACES (the two tokens of a
 * market need not have the same, nor be worth alike: 0.0003 of the one may pay for 30 of the other), and a price
 * with as many as say something at its size (`priceDecimals`). A price is typed with as many as either gives.
 */
export function prices(m: Market) {
    const bp = m.base.precision, qp = m.quote.precision; // prettier-ignore
    const pool = ratioNumber(m.pool, bp, qp);
    const last = m.last ? ratioNumber(m.last, bp, qp) : pool;
    const d = priceDecimals(last || pool);
    return {
        bp, qp, pool, last, decimals: d, typed: Math.max(qp, d),
        num: (p: Price) => gridNumber(p, bp, qp),
        ratio: (r: Ratio) => ratioNumber(r, bp, qp),
        text: (v: number) => fixed(v, d),
        grid: (p: Price) => fixed(gridNumber(p, bp, qp), d),
        base: (q: Quantity, places = bp) => amount(q, bp, places),
        quote: (q: Quantity, places = qp) => amount(q, qp, places),
    }; // prettier-ignore
}

/** No part of stage 2 open: what a market is until its plugin says otherwise. */
export const CLOSED: Open = { margin: false, borrow: false, lend: false, exit_queue: false };

/** The service's words of refusal (build/actions.md, build2/actions-2.md), in a person's. */
const WORDS: Record<string, string> = {
    "not signed in": "Sign in",
    "no market": "No such market",
    "no token": "No such token",
    "no order": "This order is gone",
    "same token": "Pick two different tokens",
    "token not listable": "This token cannot be listed",
    "bad fee": "Fee too high",
    "market exists": "This market exists already",
    "pool too small": "Amounts too small for a pool",
    "margin not open": "Margin is not open yet",
    "bad kind": "Lending is not open yet",
    "bad price": "Enter a price",
    "zero amount": "Enter an amount",
    expired: "That time has passed",
    "order too small": "Amount too small",
    "would cross": "This price would trade now",
    "insufficient funds": "Not enough balance",
    "insufficient shares": "More than your shares",
    "too few shares": "Fewer shares than expected",
    "too little": "Less than expected",
    "filled too little": "Not filled whole at that price",
    "nothing done": "Nothing to trade at this price",
    "too many orders": "Order limit reached",
    "over the margin limit": "Over the margin limit",
    // stage 2 (build2/actions-2.md)
    "borrowing not open": "Borrowing is not open yet",
    "lending not open": "Lending is not open yet",
    "not open": "Not open yet",
    "margin cannot rest": "A Margin order does not wait",
    "not this market's token": "Not a token of this market",
    "over the debt limit": "The pool cannot lend that much",
    "debt too small": "Too little to borrow",
    "nothing owed": "Nothing to pay back",
    "lender cannot borrow": "An account that lends here cannot borrow here",
    "borrower cannot lend": "An account that borrows here cannot lend here",
    "lend too small": "Too little to lend",
    "notice needed": "Give notice first",
    "not needed": "No notice needed",
    "notice given": "Notice already given",
    "not lendable": "Not a lend order",
    "no exit": "Nothing is leaving the pool",
    "nothing to claim": "Nothing to claim yet",
    "exit queue busy": "Too many are leaving the pool. Try again later",
    "pool is lent out": "The pool is lent out. Try again later",
};
// What this app does later with no press, in the contract's words (plugin.schema, LIMIT (i)).
export const WHILE_ANY_DEVICE = "while this app is open on one of your devices";
export const WHILE_THIS_DEVICE = "while this app is open on this device";
/** An order's time on its row: the app cancels it then (the person's permission, given with the time), or asks then. */
export function expiryWords(auto: AutoState, at: string): { says: string; whileOpen: string | null } {
    if (auto === "NONE") return { says: "Until cancelled", whileOpen: null };
    if (auto === "DUE") return { says: "Expired: cancel?", whileOpen: null };
    return auto === "ARMED" ? { says: "cancels at " + at, whileOpen: WHILE_ANY_DEVICE } : { says: "asks at " + at, whileOpen: null };
}
/** A waiting stop on its row: the app sends it when its price is reached (the person's permission, given when it was placed), or asks then. */
export function stopWords(sell: boolean, state: StopState, here: boolean, price: string): { says: string; whileOpen: string | null } | null {
    if (state === "ARMED") return { says: `${sell ? "sells" : "buys"} when the price reaches ${price}`, whileOpen: here ? WHILE_THIS_DEVICE : null };
    return state === "ASK" ? { says: `asks when the price reaches ${price}`, whileOpen: null } : null;
}

export const words = (refused: string): string => WORDS[refused] ?? refused.charAt(0).toUpperCase() + refused.slice(1);

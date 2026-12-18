// What the views share: the page's context, and how a market, a token, a
// price and a refusal are put into a person's words.
import { createContext, useContext } from "react";

import type { AutoState, ExHooks, Features, Market, MarketId, OrderId, Price, Quantity, Ratio, Receipt, Settings, Side, StopState, TokenId, TokenInfo } from "./hooks";
import { amount, fixed, gridNumber, priceDecimals, ratioNumber } from "./lib/num";

/** A limit order sent and not yet answered: shown in Open orders as pending. */
export type Pending = { key: number; market: MarketId; side: Side; price: Price; base: Quantity };

export type Page = {
    hooks: ExHooks;
    features: Features;
    settings: Settings;
    user: string | null;
    markets: Market[];
    /** A word at the foot of the page; with `href`, a link beside it (the wallet's page an intent needs). */
    toast(text: string, href?: string): void;
    /** Sends an intent; says `done` when it is applied, or the refusal's words. Resolves to the words of refusal, or null. */
    act(intent: Promise<Receipt>, done: string): Promise<string | null>;
    /** The same, and with the words the wallet's page to open when the wallet must ask first (`ask`); the intent is then sent again. */
    send(intent: Promise<Receipt>, done: string): Promise<{ refused: string | null; ask: string | null }>;
    /** The wallet is asked to let this app read the balances: `send`, which says "Wallet shown". */
    read(): Promise<{ refused: string | null; ask: string | null }>;
    /** The person pressed "Open wallet": `ask` is what the receipt carried. A read is asked again when the page is loaded again. */
    wallet(ask: string): void;
    /** The market shown is changed. */
    go(market: MarketId): void;
    /** The market of these two tokens and this fee is shown as soon as the markets list has it (a market just made). */
    goWhenListed(base: TokenId, quote: TokenId, fee: number): void;
    /** A sheet is opened over the page. */
    open(sheet: Sheet): void;
};
/** The sheets: deposit and withdraw, transfer, the pool, a sale of shares, a new market, a lending order's edit. */
export type Sheet =
    | { kind: "fund"; what: "deposit" | "withdraw"; token: TokenId; amount?: string }
    | { kind: "transfer"; token: TokenId }
    | { kind: "enter" | "exit" | "sell"; market: MarketId }
    | { kind: "new"; shares?: { token: TokenId; of: MarketId } }
    | { kind: "edit" | "expiry"; order: OrderId };
/**
 * A SHEET KEPT ACROSS A VISIT TO THE WALLET'S PAGE (Supervisor/DOCK-APPS.md 5: keep the person's draft). At the app's
 * own address the wallet's page is another address, and this page is loaded anew when the person comes back: the
 * sheet they were in is opened again as it stood. Kept for this tab only, taken once, and nothing else is kept.
 */
const DRAFT = "ex.sheet";
export const keepDraft = (sheet: Sheet): void => {
    try {
        sessionStorage.setItem(DRAFT, JSON.stringify(sheet));
    } catch {
        // (no storage: the sheet is not kept)
    }
};
export const takeDraft = (): Sheet | null => {
    try {
        const kept = sessionStorage.getItem(DRAFT);
        sessionStorage.removeItem(DRAFT);
        const sheet = kept ? (JSON.parse(kept) as Sheet) : null;
        return sheet && sheet.kind === "fund" && (sheet.what === "deposit" || sheet.what === "withdraw") && Number.isInteger(sheet.token) && (sheet.amount === undefined || typeof sheet.amount === "string") ? sheet : null;
    } catch {
        return null;
    }
};
/**
 * THE READ, ASKED AGAIN WHEN THE PAGE LOADS AGAIN (Supervisor/DOCK-APPS.md 5). At the app's own address the person
 * goes to the wallet's page to let this app read; back, this page is loaded anew and asks once more by itself.
 * Marked for this tab only, when they press "Open wallet" for the read, and taken once.
 */
const READ = "ex.read";
export const keepRead = (): void => {
    try {
        sessionStorage.setItem(READ, "1");
    } catch {
        // (no storage: the person presses "Show wallet" again)
    }
};
export const takeRead = (): boolean => {
    try {
        const kept = sessionStorage.getItem(READ) !== null;
        sessionStorage.removeItem(READ);
        return kept;
    } catch {
        return false;
    }
};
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

/** A market's prices, for reading. */
export function prices(m: Market) {
    const bp = m.base.precision, qp = m.quote.precision; // prettier-ignore
    const pool = ratioNumber(m.pool, bp, qp);
    const last = m.last ? ratioNumber(m.last, bp, qp) : pool;
    const d = priceDecimals(last || pool);
    return {
        bp, qp, pool, last, decimals: d,
        num: (p: Price) => gridNumber(p, bp, qp),
        ratio: (r: Ratio) => ratioNumber(r, bp, qp),
        text: (v: number) => fixed(v, d),
        grid: (p: Price) => fixed(gridNumber(p, bp, qp), d),
        base: (q: Quantity, places = 4) => amount(q, bp, places),
        quote: (q: Quantity, places = 4) => amount(q, qp, places),
    }; // prettier-ignore
}

/** The service's words of refusal (build/actions.md), in a person's. */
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
    "would breach maintenance margin": "Over the margin limit",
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

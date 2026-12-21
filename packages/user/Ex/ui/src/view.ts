// What the views share: the page's context, and how a market, a token, a
// price and a refusal are put into a person's words.
import { createContext, useContext } from "react";

import type { AutoState, ExHooks, Features, Market, MarketId, OrderId, Price, Quantity, Ratio, Receipt, Settings, Side, StopState, TokenId, TokenInfo } from "./hooks";
import { NOT_READ, type Said, failureSaid, unreadSaid } from "./lib/failure";
import { amount, gridNumber, marketPrice, pct, priceText, ratioNumber } from "./lib/num";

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
    /**
     * Sends an intent; says `done` when it is applied (the words, or the words for that receipt), or the page's words
     * for the failure (`said`). Resolves to what was said of the failure, or null.
     */
    act(intent: Promise<Receipt>, done: string | ((applied: Receipt) => string)): Promise<Said | null>;
    /** The wallet is asked to let this app read the balances: `act`, which says "Wallet shown". */
    read(): Promise<Said | null>;
    /** The market shown is changed. */
    go(market: MarketId): void;
    /** The market of these two tokens and this fee is shown as soon as the markets list has it (a market just made). */
    goWhenListed(base: TokenId, quote: TokenId, fee: number): void;
    /** A sheet is opened over the page. */
    open(sheet: Sheet): void;
};
/** The sheets: deposit and withdraw, transfer, the pool, a sale of shares, a new market, a lending order's edit. */
export type Sheet =
    | { kind: "fund"; what: "deposit" | "withdraw"; token: TokenId; /** The market it was opened from: the token is called as that market calls it. Absent: as outside any market. */ within?: MarketId }
    | { kind: "transfer"; token: TokenId }
    | { kind: "enter" | "exit" | "sell"; market: MarketId }
    | { kind: "new"; shares?: { token: TokenId; of: MarketId }; /** The Token amount the sheet opens with. */ amount?: string }
    | { kind: "edit" | "expiry"; order: OrderId };
export const PageContext = createContext<Page | null>(null);
export const usePage = (): Page => {
    const page = useContext(PageContext);
    if (!page) throw new Error("no page");
    return page;
};

/**
 * WHAT THE PAGE CALLS A TOKEN, the one rule of the page. `name`: THE SHORT NAME, which stands nearly everywhere: the
 * person's own label if they gave one; else, in a market (`within`), the short name that market's maker gave the token
 * there; else (a token outside any market) the name its issuer gave it; else its handle. `handle`: its true
 * identifier as the wallet writes it, which the page writes whole only where it shows a token in full (the market's
 * strip, a list a token is picked from). `coin`: its picture; null: a lettered disc (`letter`, `hue`). `back`,
 * `backLetter`: its issuer's picture, the coin's other side, or the issuer's letter for a disc; both null: nothing is
 * known of an issuer (the handle names none), and the coin has one side.
 *
 * A POOL'S SHARES are drawn as the two tokens of their pool, half a coin each (`halves`), and where no market's maker
 * named them they are called by their pool: the wallet's own word for such a token (an issuer and a number) says
 * nothing to a person and is written nowhere. `mark`: where another pool is of the same two tokens, the pool's fee
 * (`feeMark`), written after the name the pool gave them ("BTC/USD Pool 0.30%") and never cut off with it; null: no
 * other such pool, or somebody named the shares. (Their handle, which is the pool's too, ends with it as well.)
 */
export type Shown = { name: string; mark: string | null; handle: string; coin: string | null; letter: string; hue: number; back: string | null; backLetter: string | null; halves: [TokenInfo, TokenInfo] | null };
/**
 * TWO MARKETS OF THE SAME TWO TOKENS, the same way round, ARE TOLD APART BY THEIR FEE: it is what differs between
 * them (the exchange makes one market of two tokens at a fee). The fee as it is written beside such a market's name
 * ("0.30%"), wherever a row could otherwise read as the other market's: a market's cell in a table, the name of its
 * pool's shares. Null: of the markets the page knows no other is of these two tokens, and the market keeps its plain
 * name. THE ONE RULE, which every such place asks here. A market is never told apart by a number of its own or of a
 * token's.
 */
export const feeMark = (m: Pick<Market, "id" | "base" | "quote" | "fee_ppm">, markets: readonly Market[]): string | null =>
    markets.some((x) => x.id !== m.id && x.base.id === m.base.id && x.quote.id === m.quote.id) ? pct(m.fee_ppm) : null;
/** A name with the mark that tells it from another of the same name. */
const marked = (name: string, mark: string | null): string => (mark ? `${name} ${mark}` : name);
/** A market as far as its names go: its two tokens and the short names its maker gave them. */
export type Within = Pick<Market, "base" | "quote" | "base_short" | "quote_short">;
const letterOf = (text: string): string | null => (/[a-z0-9]/i.exec(text) ?? [null])[0];
export function tokenShown(token: TokenInfo, markets: Market[], within?: Within | null, depth = 0): Shown {
    const of = depth < 4 ? markets.find((m) => m.share_token === token.id) : undefined;
    const given = !within ? null : within.base.id === token.id ? within.base_short : within.quote.id === token.id ? within.quote_short : null;
    const pool = (how: (t: TokenInfo, m: Market) => string, m: Market) => `${how(m.base, m)}/${how(m.quote, m)} Pool`;
    const fee = of ? feeMark(of, markets) : null, called = token.own_name || given; // prettier-ignore
    const handle = of ? marked(pool((t) => tokenShown(t, markets, null, depth + 1).handle, of), fee) : (token.name ?? `Token ${token.id}`); // prettier-ignore
    const name = called || (of ? pool((t, m) => tokenLabel(t, markets, m, depth + 1), of) : token.issuer_name || handle);
    // (a handle is its issuer's, a dot, the token's own name: the disc's letter is the first of the token's own, the other side's the issuer's)
    const dot = handle.lastIndexOf(".");
    return {
        name, mark: called ? null : fee, handle, coin: (!of && token.coin) || null, letter: letterOf(handle.slice(dot + 1)) ?? "#", hue: (token.id * 137) % 360,
        back: (!of && token.issuer_coin) || null, backLetter: of || dot < 0 ? null : letterOf(handle.slice(0, dot)), halves: of ? [of.base, of.quote] : null,
    }; // prettier-ignore
}
/** A token's short name with its mark, in words alone. */
export const labelOf = (shown: Pick<Shown, "name" | "mark">): string => marked(shown.name, shown.mark);
/** A token in words alone (a line of text, a title): its short name (a pool's shares that are one of two such: with the pool's fee). */
export function tokenLabel(token: TokenInfo, markets: Market[], within?: Within | null, depth = 0): string {
    return labelOf(tokenShown(token, markets, within, depth));
}
/** A market in words alone: its two tokens' short names. */
export const pairName = (m: Market, markets: Market[]): string => `${tokenLabel(m.base, markets, m)}/${tokenLabel(m.quote, markets, m)}`;

/**
 * OF THE ROWS OF ONE LIST, THOSE THAT READ ALIKE: a row whose words (`reads`) are the words of another row of that
 * list which is something else (`what`: what the row stands for). Those rows, and only those, are written with
 * their handles small under their names, as the market's strip writes its two tokens: THE ONE RULE, which every list
 * of tokens or of markets asks here and none answers for itself. (Two rows of the same thing are not told apart by a
 * handle, which is the same for both: two markets of the same two tokens differ by their fee, which their rows say:
 * `feeMark`.)
 */
export function readAlike<T>(rows: readonly T[], reads: (row: T) => string, what: (row: T) => string | number): Set<T> {
    const things = new Map<string, Set<string | number>>();
    for (const row of rows) things.set(reads(row), (things.get(reads(row)) ?? new Set<string | number>()).add(what(row)));
    return new Set(rows.filter((row) => things.get(reads(row))!.size > 1));
}
/** Of one list of tokens (named outside any market, as a list of balances names them), the ids of those that read alike. */
export const tokensAlike = (tokens: TokenInfo[], markets: Market[]): Set<TokenId> =>
    new Set([...readAlike(tokens, (t) => tokenLabel(t, markets), (t) => t.id)].map((t) => t.id));
/** Of the list of the markets, the ids of those that read alike: a market reads as BOTH its tokens' names, and is its two tokens. */
export const marketsAlike = (markets: Market[]): Set<MarketId> =>
    new Set([...readAlike(markets, (m) => pairName(m, markets), (m) => `${m.base.id}/${m.quote.id}`)].map((m) => m.id));

/**
 * A market's prices and amounts, for reading. AN AMOUNT IS WRITTEN WITH ITS OWN TOKEN'S PLACES (the two tokens of a
 * market need not have the same, nor be worth alike: 0.0003 of the one may pay for 30 of the other), and a price
 * with as many as say something at its size (`priceDecimals`). A price is typed with as many as either gives.
 */
export function prices(m: Market) {
    const bp = m.base.precision, qp = m.quote.precision; // prettier-ignore
    const { pool, last, decimals: d, text: shown, write } = marketPrice(m);
    return {
        /** `shown`: the market's price as its price line writes it (`marketPrice`). */
        bp, qp, pool, last, shown, decimals: d, typed: Math.max(qp, d),
        num: (p: Price) => gridNumber(p, bp, qp),
        ratio: (r: Ratio) => ratioNumber(r, bp, qp),
        text: write,
        /** Where an order rests, from the plugin's own text of it: written as every price of the page is. */
        rests: (shown: string) => priceText(shown, d),
        grid: (p: Price) => write(gridNumber(p, bp, qp)),
        base: (q: Quantity, places = bp) => amount(q, bp, places),
        quote: (q: Quantity, places = qp) => amount(q, qp, places),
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
    "pool too small": "A pool cannot be left empty",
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
    // (the page's own: what an order would do could not be read, where no more is known of it than that; `lib/failure.ts`)
    [NOT_READ]: unreadSaid("").text,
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
/**
 * WHAT THE PAGE SAYS OF A RECEIPT THAT IS A REFUSAL (`lib/failure.ts`): by its kind, never the text as it came. The
 * exchange's own refusals (the service's sentence, the plugin's) are said by the table above.
 */
export const said = (receipt: Pick<Receipt, "refused" | "undecided">): Said => failureSaid(receipt.refused ?? "refused", receipt.undecided, words);

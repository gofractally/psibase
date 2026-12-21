// What the views share: the page's context, and how a market, a token, a
// price and a refusal are put into a person's words.
import { createContext, useContext } from "react";

import type { AutoState, Entry, ExHooks, Features, Market, MarketId, OrderId, Price, Quantity, Ratio, Receipt, Refusal, Settings, Side, StopState, TokenId, TokenInfo } from "./hooks";
import { type Said, failureSaid } from "./lib/failure";
import { amount, fixed, gridNumber, priceDecimals, priceText, ratioNumber } from "./lib/num";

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
 * nothing to a person and is written nowhere.
 */
export type Shown = { name: string; handle: string; coin: string | null; letter: string; hue: number; back: string | null; backLetter: string | null; halves: [TokenInfo, TokenInfo] | null };
/** A market as far as its names go: its two tokens and the short names its maker gave them. */
export type Within = Pick<Market, "base" | "quote" | "base_name" | "quote_name">;
const letterOf = (text: string): string | null => (/[a-z0-9]/i.exec(text) ?? [null])[0];
export function tokenShown(token: TokenInfo, markets: Market[], within?: Within | null, depth = 0): Shown {
    const of = depth < 4 ? markets.find((m) => m.share_token === token.id) : undefined;
    const given = !within ? null : within.base.id === token.id ? within.base_name : within.quote.id === token.id ? within.quote_name : null;
    const pool = (how: (t: TokenInfo, m: Market) => string, m: Market) => `${how(m.base, m)}/${how(m.quote, m)} Pool`;
    const handle = of ? pool((t) => tokenShown(t, markets, null, depth + 1).handle, of) : (token.name ?? `Token ${token.id}`);
    const name = token.own_name || given || (of ? pool((t, m) => tokenShown(t, markets, m, depth + 1).name, of) : token.issuer_name || handle);
    // (a handle is its issuer's, a dot, the token's own name: the disc's letter is the first of the token's own, the other side's the issuer's)
    const dot = handle.lastIndexOf(".");
    return {
        name, handle, coin: (!of && token.coin) || null, letter: letterOf(handle.slice(dot + 1)) ?? "#", hue: (token.id * 137) % 360,
        back: (!of && token.issuer_coin) || null, backLetter: of || dot < 0 ? null : letterOf(handle.slice(0, dot)), halves: of ? [of.base, of.quote] : null,
    }; // prettier-ignore
}
/** A token in words alone (a line of text, a title): its short name. */
export const tokenLabel = (token: TokenInfo, markets: Market[], within?: Within | null): string => tokenShown(token, markets, within).name;
/** A market in words alone: its two tokens' short names. */
export const pairName = (m: Market, markets: Market[]): string => `${tokenLabel(m.base, markets, m)}/${tokenLabel(m.quote, markets, m)}`;

/**
 * OF THE ROWS OF ONE LIST, THOSE THAT READ ALIKE: a row whose words (`reads`) are the words of another row of that
 * list which is something else (`what`: what the row stands for). Those rows, and only those, are written with
 * their handles small under their names, as the market's strip writes its two tokens: THE ONE RULE, which every list
 * of tokens or of markets asks here and none answers for itself. (Two rows of the same thing are not told apart by a
 * handle, which is the same for both: two markets of the same two tokens differ by their fee, which their rows say.)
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
    const pool = ratioNumber(m.pool, bp, qp);
    const last = m.last ? ratioNumber(m.last, bp, qp) : pool;
    const d = priceDecimals(last || pool);
    return {
        bp, qp, pool, last, decimals: d, typed: Math.max(qp, d),
        num: (p: Price) => gridNumber(p, bp, qp),
        ratio: (r: Ratio) => ratioNumber(r, bp, qp),
        text: (v: number) => fixed(v, d),
        /** Where an order rests, from the plugin's own text of it: written as every price of the page is. */
        rests: (shown: string) => priceText(shown, d),
        grid: (p: Price) => fixed(gridNumber(p, bp, qp), d),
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
    "bad name": "Short name: A to Z and 0 to 9, 8 at most",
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
    // (the page's own: what an order would do could not be read, `hooks-live.ts`)
    "not read": "Not available now",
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

/**
 * A REFUSAL IS A KIND WITH FIGURES (hooks.ts `Refusal`; the plugin's kinds): THE ONE TABLE from a kind to the sentence
 * that stands beside the button, which is off while the plugin says the action would be refused. A sentence speaks of
 * what is owed or borrowed, the collateral, the pool, a price; of nothing else. `coin`: an amount of a token for
 * reading (null token: the one the action is counted in).
 */
/** An amount with its token, for a sentence. `whole`: written to its last digit (a least: what is typed as it reads must pass). */
type Coin = (amount: Quantity, token: TokenId | null, whole?: boolean) => string;
const cannotNow = (r: Refusal, coin: Coin) => "This loan cannot be taken at this collateral now" + (r.more !== null ? `: ${coin(r.more, r.token)} more needed` : "");
export const REFUSALS: Record<string, (r: Refusal, coin: Coin, name: (token: TokenId | null) => string) => string> = {
    NOT_OPEN: () => "Margin is not open yet",
    NOT_THIS_MARKET: () => "This token is not one of this market's",
    INSUFFICIENT: (r, coin) => (r.most !== null ? `Only ${coin(r.most, r.token)} available` : "Not enough balance"),
    OWES_OTHER: (r, _coin, name) => `You owe ${name(r.token)} in this market: repay it first`,
    BORROW_TOO_SMALL: (r, coin) => (r.least !== null ? `The least loan is ${coin(r.least, r.token, true)}` : "This loan is too small"),
    UNDER_OPENING: (r, coin) => (r.more !== null ? `${coin(r.more, r.token)} more collateral needed` : "More collateral needed"),
    COLLATERAL_IN_USE: () => "Your collateral is backing your loan",
    DEBT_LIMIT: () => "The pool lends no more of this now",
    RISK_GROUPS_IN_USE: cannotNow,
    RISK_GROUP_FULL: cannotNow,
    UNDER_MAINTENANCE: () => "Your collateral does not cover this loan",
    POOL_LENT_OUT: () => "The pool cannot pay this out now",
    COVER_DUE: () => "Your loan is at its forced-cover price",
    OFF_GRID: () => "This price has too many digits here",
};
/**
 * What a refusal says, and the presses it offers: `most`, the largest amount that passes (it fills the amount), with
 * `borrows`, the most that can be borrowed, said beside it; `below`, `above`: the nearest prices that can be placed
 * (each fills the price). A kind the table does not have is said in the plugin's own text, never nothing.
 */
export type Refused = { says: string; most: Quantity | null; borrows: Quantity | null; below: Price | null; above: Price | null };
export function refusalSays(refused: string | null, refusal: Refusal | null, coin: Coin, name: (token: TokenId | null) => string): Refused | null {
    if (refused === null) return null;
    const none = { most: null, borrows: null, below: null, above: null };
    const sentence = refusal ? REFUSALS[refusal.kind] : undefined;
    if (!refusal || !sentence) return { says: words(refused), ...none };
    // NO AMOUNT PASSES, FOR THE SMALLEST ORDER IS TOO LARGE (the plugin's `least_order`, of whatever kind): the sentence
    // is that one, and nothing is offered. (`coin` of no token: the token the screen counts an order's amount in, the
    // market's base token.)
    if (refusal.least_order !== null) return { says: `Too little collateral for the smallest order (${coin(refusal.least_order, null, true)})`, ...none };
    // (INSUFFICIENT says its `most` in the sentence: what there is)
    return { says: sentence(refusal, coin, name), most: refusal.kind !== "INSUFFICIENT" && refusal.most !== null && refusal.most > 0n ? refusal.most : null, borrows: refusal.most_borrow, below: refusal.below, above: refusal.above };
}

// ------------------------------------------------------------------ the history's lines of the margin account
// THE WORDS ARE THE TERMINAL'S (cli-view: the same lines, said the same way).

/**
 * A payout that paid the person nothing and paid a loan back (a margin order cancelled before it earned anything:
 * what it gave back went to the loan). Such a line is worded as the payment it was; none of it is a payout.
 */
export const repaidAlone = (e: Pick<Entry, "what" | "amount" | "repaid" | "loan_token">): boolean => e.what === "PAYOUT" && e.amount === 0n && e.repaid !== null && e.loan_token !== null;
/**
 * The word of a line that only a margin account has: a move into it, back to the exchange balance or out to the
 * wallet; a loan made when an order was posted; a payment of the loan alone. `order`: the line names its order after
 * the word. Null: the line is not one of these.
 */
export function marginLine(e: Pick<Entry, "what" | "amount" | "repaid" | "loan_token" | "order" | "to">): { word: string; order: boolean } | null {
    if (repaidAlone(e)) return e.order !== null ? { word: "Repaid from order", order: true } : { word: "Repaid from cancelled orders", order: false };
    if (e.what === "BORROW") return e.order !== null ? { word: "Borrowed for order", order: true } : { word: "Borrowed", order: false };
    const moved = e.what === "MOVE" ? (e.to === "MARGIN" ? "Moved to margin" : e.to === "SPOT" ? "Moved to spot" : e.to === "WALLET" ? "Moved to wallet" : null) : null;
    return moved ? { word: moved, order: false } : null;
}
/**
 * UNDER A LINE OF THE MARGIN ACCOUNT, each on a line of its own: what the action borrowed, what it paid back of the
 * loan, and how much of what it paid was interest, in the loan's token. A figure of 0 has no line. (A loan's own line
 * has what was borrowed as its amount, and the line of a payment alone what was paid back: neither says it twice.)
 */
export function loanLines(e: Pick<Entry, "what" | "amount" | "repaid" | "loan_token" | "borrowed" | "interest">): [string, Quantity][] {
    if (e.loan_token === null) return [];
    const lines: [string, Quantity | null][] = [["Borrowed", e.what === "BORROW" ? null : e.borrowed], ["Repaid", repaidAlone(e) ? null : e.repaid], ["of which interest", e.interest]]; // prettier-ignore
    return lines.filter((line): line is [string, Quantity] => line[1] !== null && line[1] > 0n);
}

export const words = (refused: string): string => WORDS[refused] ?? refused.charAt(0).toUpperCase() + refused.slice(1);
/**
 * WHAT THE PAGE SAYS OF A RECEIPT THAT IS A REFUSAL (`lib/failure.ts`): by its kind, never the text as it came. The
 * exchange's own refusals (the service's sentence, the plugin's) are said by the table above; one the plugin knows by
 * a kind of its own (`KIND_WORDS`) is said in that kind's words.
 */
const KIND_WORDS: Record<string, string> = { BAD_NAME: WORDS["bad name"] };
export const said = (receipt: Pick<Receipt, "refused" | "undecided" | "kind">): Said => {
    const known = receipt.kind ? KIND_WORDS[receipt.kind] : undefined;
    return known ? { text: known, calm: false, raw: null } : failureSaid(receipt.refused ?? "refused", receipt.undecided, words);
};

// What the views share: the page's context, and how a market, a token, a
// price and a refusal are put into a person's words.
import { createContext, useContext } from "react";

import type { AutoState, Entry, ExHooks, Features, Market, MarketId, OrderId, Price, Quantity, Ratio, Receipt, Refusal, Settings, Side, Stop, StopState, TokenId, TokenInfo } from "./hooks";
import { NOT_READ, SETTINGS_APPS, type Said, failureSaid, unreadSaid } from "./lib/failure";
import { amount, gridNumber, marketPrice, pct, priceText, ratioNumber } from "./lib/num";

/** A limit order sent and not yet answered: shown in Open orders as pending. */
export type Pending = { key: number; market: MarketId; side: Side; price: Price; base: Quantity };

export type Page = {
    hooks: ExHooks;
    features: Features;
    settings: Settings;
    user: string | null;
    markets: Market[];
    /**
     * THE PERSON'S ROWS THAT COULD NOT BE READ (the wallet could not say them): of the balances, and of the margin
     * accounts, the words of whoever failed the read (for "Details" alone; they may be empty); null: read, and an
     * empty list then means none. What a view does with it: `NO_BALANCES`.
     */
    unread: { balances: string | null; positions: string | null };
    /**
     * THE PERSON'S SWITCH for what the exchange sends by itself on this device (an order's cancel at its time, a
     * stop's order), as the plugin says it (`auto_permission`): on, off; undefined: not said yet (nobody is signed
     * in, or no answer has come), and then nothing is said to go by itself and the one question is not offered.
     */
    sends: boolean | undefined;
    /** The one question was put at the person's press and the answer was not a yes: from then on `CHANGE_IN_SETTINGS` stands under its button. */
    askedNo: boolean;
    /** THE PRESS ON "Send without asking": the one question (`allow_auto`). Called by that button alone. */
    allow(): Promise<void>;
    /** A word at the foot of the page. */
    toast(text: string): void;
    /**
     * Sends an intent; says `done` when it is applied (the words, or the words for that receipt; null: nothing is
     * said now, the caller says its word later by `toast`), or the page's words for the failure (`said`). Resolves to
     * what was said of the failure, or null. `collateral`: an amount of the collateral of the loan the intent is about,
     * for reading (a refusal of the exchange's that names such an amount is said with it).
     * A RECEIPT THAT IS IN A BLOCK AND NOT DONE is said as a failure is, and resolves to what was said: a collection
     * only (`collectedOnly`, worded by what was asked: `notDoneOf`), and one whose action's answer could not be read
     * (`RESULT_UNREAD`). `done` is said of neither.
     * `done` IS SAID ONLY OF A RECEIPT THAT SAYS DONE (`Receipt.outcome`). One that is in a block and says nothing of
     * what became of its action is said as submitted and no more (`SUBMITTED`, by what was asked), `done` is not
     * asked for its word, and the call resolves to null as of any applied receipt: what the action did is what the
     * page's own rows show.
     * `asked`: what kind of thing the press asked of the exchange; absent: `OTHER`.
     */
    act(intent: Promise<Receipt>, done: string | ((applied: Receipt) => string | null), collateral?: (atoms: Quantity) => string, asked?: Asked): Promise<Said | null>;
    /** The wallet is asked to let this app read the balances: `act`, which says "Wallet shown". */
    read(): Promise<Said | null>;
    /** The market shown is changed. */
    go(market: MarketId): void;
    /** The market of these two tokens and this fee is shown as soon as the markets list has it (a market just made). */
    goWhenListed(base: TokenId, quote: TokenId, fee: number): void;
    /** A sheet is opened over the page. */
    open(sheet: Sheet): void;
};
/** The sheets: deposit and withdraw, the pool, a sale of shares, a new market, a lending order's edit. */
export type Sheet =
    /** Deposit and Withdraw: the page's one Transfer dialog, set from the wallet (`deposit`) or to it, the other place Spot (`place`: or the margin account of the market shown). */
    | { kind: "fund"; what: "deposit" | "withdraw"; token: TokenId; /** The market it was opened from: the token is called as that market calls it. Absent: as outside any market. */ within?: MarketId; place?: "SPOT" | "MARGIN" }
    | { kind: "enter" | "exit" | "sell"; market: MarketId }
    | { kind: "new"; shares?: { token: TokenId; of: MarketId }; /** The Token amount the sheet opens with. */ amount?: string }
    | { kind: "edit" | "expiry"; order: OrderId };
/**
 * THE PERSON'S ROWS COULD NOT BE READ: NEVER DRAWN AS "NOTHING THERE". A figure that would rest on them is "—" and
 * never a nought; nothing is offered that an empty account is offered (Deposit, Add funds); the screen says it once
 * (a pane, under its own tab: the mark `NOT_AVAILABLE`, with Refresh, as the history's; a form: its button; a sheet:
 * its reason line); and every button that would act on them is off with that as its reason. The words of whoever
 * failed the read stand behind "Details" and nowhere else. When the rows come, every view is drawn from them:
 * nothing here is kept.
 */
export const NO_BALANCES = "Balances not available";
/** A pane's mark for a list of its own that could not be read (History, Balances, Positions). */
export const NOT_AVAILABLE = "Not available";
/**
 * The order button's words while the page does not yet know what the order as typed does: its reading has been asked
 * for and has not come. The button is off for as long (a moment on a node that answers; as long as it takes on one
 * that does not).
 */
export const CHECKING = "Checking the order";
/** The reason, for a sheet's line or under a form's button: the words, and what failed the read behind Details. Null: the rows were read. */
export const noBalances = (why: string | null): Said | null => (why === null ? null : { text: NO_BALANCES, calm: false, raw: why || null });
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
export type Within = Pick<Market, "base" | "quote" | "base_name" | "quote_name">;
const letterOf = (text: string): string | null => (/[a-z0-9]/i.exec(text) ?? [null])[0];
export function tokenShown(token: TokenInfo, markets: Market[], within?: Within | null, depth = 0): Shown {
    const of = depth < 4 ? markets.find((m) => m.share_token === token.id) : undefined;
    const given = !within ? null : within.base.id === token.id ? within.base_name : within.quote.id === token.id ? within.quote_name : null;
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
/**
 * THE MARKET A LIST OF BALANCES NAMES A TOKEN IN (`shown`: the market the page shows). One of that market's two tokens
 * reads as the rest of the page reads it there, the strip first of all. Any other token reads by the first of the
 * page's markets whose maker named it. None: a pool's shares, which a list of balances calls by their pool; and a
 * token no market names, which is called by its issuer's name and, failing that, by its handle: all that is known of
 * it. A HANDLE IS NEVER A ROW'S NAME WHERE THE PAGE KNOWS A NAME; rows that then read alike are told apart by
 * `tokensAlike`.
 */
export const namedIn = (token: TokenInfo, shown: Within | null | undefined, markets: readonly Market[]): Within | null =>
    markets.some((m) => m.share_token === token.id) ? null
    : shown && (shown.base.id === token.id || shown.quote.id === token.id) ? shown
    : (markets.find((m) => (m.base.id === token.id ? m.base_name : m.quote.id === token.id ? m.quote_name : "")) ?? null); // prettier-ignore
/** Of one list of tokens, named as a list of balances names them (`namedIn`), the ids of those that read alike. */
export const tokensAlike = (tokens: TokenInfo[], markets: Market[], shown?: Within | null): Set<TokenId> =>
    new Set([...readAlike(tokens, (t) => tokenLabel(t, markets, namedIn(t, shown, markets)), (t) => t.id)].map((t) => t.id));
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
    // (the page's own: what an order would do could not be read, where no more is known of it than that; `lib/failure.ts`)
    [NOT_READ]: unreadSaid("").text,
};
/**
 * WHAT THE EXCHANGE DOES LATER WITH NO PRESS (an order cancelled at its time, a stop's order sent when its price is
 * reached), AND ITS LIMIT, which stands wherever one of the two is said: a stop on a familiar exchange fires with the
 * app closed, and this one does not. It is the device's: the record is kept on it, and only it acts.
 */
export const WHILE_THIS_DEVICE = "while Exchange is open on this device";
/** A stop of another device of the person's: the state of one that waits there, and all that is said of one sent from there. */
export const ON_ANOTHER_DEVICE = "On another device";
/**
 * A STOP THAT WAITS ON ANOTHER DEVICE IS CANCELLED THERE AND NOWHERE ELSE: that device holds it in memory and would
 * send its order whatever this one wrote, so "Stop cancelled" would not be true here (the plugin refuses the cancel).
 * Its "Cancel" is drawn off, with this under it.
 */
export const CANCEL_ON_ITS_DEVICE = "Cancel it on the device that placed it";
/**
 * THE ONE QUESTION'S BUTTON, which stands only while the person's switch is off (`Page.sends` false), where a form or
 * a row says that something asks because of it. Pressed, the host puts its own question (`Page.allow`). After a
 * question answered no the button stays, and under it stands where the switch is changed, in the page's one name for
 * the place (`SETTINGS_APPS`): plain words, for this page has no address of the host's to open. `SWITCH_ON_FOR_IT`:
 * the switch by its own name and that place, as Details says the limit of what the app does by itself.
 */
export const SEND_WITHOUT_ASKING = "Send without asking";
export const CHANGE_IN_SETTINGS = `Change in ${SETTINGS_APPS}`;
export const SWITCH_ON_FOR_IT = `"Background transactions" is on for it in ${SETTINGS_APPS}`;
/** An order's time, on its row and in the form before it is placed: the app cancels it then, or asks then. Which, is the person's switch's to say. */
export function expiryWords(auto: AutoState, at: string): { says: string; whileOpen: string | null } {
    if (auto === "NONE") return { says: "Until cancelled", whileOpen: null };
    if (auto === "DUE") return { says: "Expired: cancel?", whileOpen: null };
    return auto === "ARMED" ? { says: "cancels at " + at, whileOpen: WHILE_THIS_DEVICE } : { says: "asks at " + at, whileOpen: null };
}
/** A waiting stop on its row: the app sends it when its price is reached, or asks then. Which, is the person's switch's to say (the plugin says the state by it). */
export function stopWords(sell: boolean, state: StopState, here: boolean, price: string): { says: string; whileOpen: string | null } | null {
    if (state === "ARMED") return { says: `${sell ? "sells" : "buys"} when the price reaches ${price}`, whileOpen: here ? WHILE_THIS_DEVICE : null };
    return state === "ASK" ? { says: `asks when the price reaches ${price}`, whileOpen: null } : null;
}
/** The press on a stop's row that asks and whose price is reached: its own words. */
export const stopReachedWords = (sell: boolean): string => `Stop reached: ${sell ? "sell" : "buy"}?`;
/**
 * A STOP'S STATE IN ONE WORD, on its row. "Armed" ONLY WHERE ITS ORDER GOES BY ITSELF: this device watches it and the
 * person's switch is on. Where it will ask (the switch is off, or its record carries no permission): "Waiting"; the
 * line beside it says "asks when the price reaches ...". A waiting stop this device does not watch now (its market's
 * picture is not live): "Not watching". One of another device: that, whatever its record says of waiting.
 */
export const stopStateWord = (s: Pick<Stop, "state" | "here" | "watching">): string =>
    s.state === "DONE" ? "Done" : s.state === "FAILED" ? "Failed" : s.state === "SENT" ? "Sent" : !s.here ? ON_ANOTHER_DEVICE : !s.watching ? "Not watching" : s.state === "ASK" ? "Waiting" : "Armed";
/**
 * WHAT THE STOP IN THE FORM WILL DO, before the press: the line its row will say (`stopWords`), by the person's switch
 * (`on`).
 * THE PRICE IS ALREADY PAST THE TRIGGER (`reached`: by the pool as the page holds it, in a market whose picture is
 * live): the stop is looked at as soon as it is placed, so the form says what happens AT ONCE. Switch on: its order
 * goes at once, never worse than its worst price (`worst`, for reading). Switch off: its row asks at once, and the
 * form names that row's own press.
 */
export function stopFormWords(sell: boolean, on: boolean, reached: boolean, price: string, worst: string): { says: string; whileOpen: string | null } {
    const does = sell ? "sells" : "buys";
    if (reached) return { says: on ? `Already reached: ${does} at once, at ${worst} or better` : `Already reached: ${does} when you press "${stopReachedWords(sell)}"`, whileOpen: null };
    return stopWords(sell, on ? "ARMED" : "ASK", true, price) ?? { says: "", whileOpen: null };
}

/**
 * A REFUSAL IS A KIND WITH FIGURES (hooks.ts `Refusal`; the plugin's kinds): THE ONE TABLE from a kind to the sentence
 * that stands beside the button, which is off while the plugin says the action would be refused. A sentence speaks of
 * what is owed or borrowed, the collateral, the pool, a price; of nothing else. `coin`: an amount of a token for
 * reading (null token: the one the action is counted in).
 */
/**
 * An amount with its token, for a sentence. `whole`: written to its last digit (a least, and what there is: what is
 * typed as it reads must pass, and a figure rounded for reading could say more than there is).
 */
type Coin = (amount: Quantity, token: TokenId | null, whole?: boolean) => string;
const MORE_NEEDED = "More collateral needed";
const cannotNow = (r: Refusal, coin: Coin) => "This loan cannot be taken at this collateral now" + (r.more !== null ? `: ${coin(r.more, r.token)} more needed` : "");
export const REFUSALS: Record<string, (r: Refusal, coin: Coin, name: (token: TokenId | null) => string) => string> = {
    NOT_OPEN: () => "Margin is not open yet",
    NOT_THIS_MARKET: () => "This token is not one of this market's",
    INSUFFICIENT: (r, coin) => (r.most !== null ? `Only ${coin(r.most, r.token, true)} available` : "Not enough balance"),
    OWES_OTHER: (r, _coin, name) => `You owe ${name(r.token)} in this market: repay it first`,
    BORROW_TOO_SMALL: (r, coin) => (r.least !== null ? `The least loan is ${coin(r.least, r.token, true)}` : "This loan is too small"),
    UNDER_OPENING: (r, coin) => (r.more !== null ? `${coin(r.more, r.token)} more collateral needed` : MORE_NEEDED),
    COLLATERAL_IN_USE: () => "Your collateral is backing your loan",
    DEBT_LIMIT: () => "The pool lends no more of this now",
    RISK_GROUPS_IN_USE: cannotNow,
    RISK_GROUP_FULL: cannotNow,
    UNDER_MAINTENANCE: () => "Your collateral does not cover this loan",
    POOL_LENT_OUT: () => "The pool cannot pay this out now",
    OFF_GRID: () => "This price has too many digits here",
};
/**
 * What a refusal says, and the presses it offers: `most`, the largest amount that passes (it fills the amount), with
 * `borrows`, the most that can be borrowed, said beside it; `below`, `above`: the nearest prices that can be placed
 * (each fills the price). `none_passes`: NO AMOUNT PASSES at this price (the plugin says the smallest order, which is
 * too large; or it says how much more collateral is needed and offers no most): whatever fills an amount is off while
 * that stands. A kind the table does not have is said in the plugin's own text, never nothing.
 */
export type Refused = { says: string; most: Quantity | null; borrows: Quantity | null; below: Price | null; above: Price | null; none_passes: boolean };
export function refusalSays(refused: string | null, refusal: Refusal | null, coin: Coin, name: (token: TokenId | null) => string): Refused | null {
    if (refused === null) return null;
    const none = { most: null, borrows: null, below: null, above: null, none_passes: false };
    const sentence = refusal ? REFUSALS[refusal.kind] : undefined;
    if (!refusal || !sentence) return { says: words(refused), ...none };
    // NO AMOUNT PASSES, FOR THE SMALLEST ORDER IS TOO LARGE (the plugin's `least_order`, of whatever kind): the sentence
    // is that one, and nothing is offered. (`coin` of no token: the token the screen counts an order's amount in, the
    // market's base token.)
    if (refusal.least_order !== null) return { says: `Too little in margin for the smallest order (${coin(refusal.least_order, null, true)})`, ...none, none_passes: true };
    // (INSUFFICIENT says its `most` in the sentence: what there is)
    const most = refusal.kind !== "INSUFFICIENT" && refusal.most !== null && refusal.most > 0n ? refusal.most : null;
    return { says: sentence(refusal, coin, name), most, borrows: refusal.most_borrow, below: refusal.below, above: refusal.above, none_passes: refusal.more !== null && most === null };
}

// ------------------------------------------------------------------ the history's lines of the margin account
// THE WORDS ARE THE TERMINAL'S (cli-view: the same lines, said the same way).

/**
 * A payout that paid the person nothing and paid a loan back (a margin order cancelled before it earned anything:
 * what it gave back went to the loan). Such a line is worded as the payment it was; none of it is a payout.
 */
export const repaidAlone = (e: Pick<Entry, "what" | "amount" | "repaid" | "loan_token">): boolean => e.what === "PAYOUT" && e.amount === 0n && e.repaid !== null && e.loan_token !== null;
/**
 * The word of a line that only a margin account has: a move into it or back to the exchange balance; a loan made
 * when an order was posted; a payment of the loan alone. `order`: the line names its order after the word. Null: the
 * line is not one of these (a move that names no place the page knows among them).
 */
export function marginLine(e: Pick<Entry, "what" | "amount" | "repaid" | "loan_token" | "order" | "to">): { word: string; order: boolean } | null {
    if (repaidAlone(e)) return e.order !== null ? { word: "Repaid from order", order: true } : { word: "Repaid from cancelled orders", order: false };
    if (e.what === "BORROW") return e.order !== null ? { word: "Borrowed for order", order: true } : { word: "Borrowed", order: false };
    const moved = e.what === "MOVE" ? (e.to === "MARGIN" ? "Moved to margin" : e.to === "SPOT" ? "Moved to spot" : null) : null;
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
/** A forced cover, in the page's words: its line in History and its row among the past trades say the same. */
export const FORCED_COVER = "Forced cover";
/**
 * A FORCED COVER'S LINE, as the plugin says it. `coverSold`: what the exchange sold of the collateral, the line's
 * amount: base where base was sold (`side` SELL), quote where base was bought back. `coverCharge`: its charge and the
 * token it is counted in (the one sold), for a line of its own under it: said wherever a line names the token of its
 * charge, converted to nothing. Null: the line has none.
 */
export const coverSold = (e: Pick<Entry, "side" | "base" | "quote">, m: Pick<Market, "base" | "quote">): [Quantity, TokenInfo] => (e.side === "SELL" ? [e.base ?? 0n, m.base] : [e.quote ?? 0n, m.quote]);
export const coverCharge = (e: Pick<Entry, "fee" | "fee_token">): [Quantity, TokenId] | null => (e.fee !== null && e.fee_token !== null ? [e.fee, e.fee_token] : null);

/**
 * THE EXCHANGE'S OWN REFUSAL AT A PRESS THAT NAMES AN AMOUNT: the loan as it would stand needs so many atoms more of
 * its collateral (`needs more collateral: N`, the service's sentence). Its figure; null: another sentence. (Nothing
 * says it before the press: it depends on other people's loans, which no device is told.)
 */
export const needsMore = (refused: string): Quantity | null => {
    const figure = /^needs more collateral: (\d+)$/.exec(refused);
    return figure ? BigInt(figure[1]) : null;
};
export const words = (refused: string): string => WORDS[refused] ?? (needsMore(refused) !== null ? MORE_NEEDED : refused.charAt(0).toUpperCase() + refused.slice(1));
/**
 * WHAT THE PAGE SAYS OF A RECEIPT THAT IS A REFUSAL (`lib/failure.ts`): by its kind, never the text as it came. The
 * exchange's own refusals (the service's sentence, the plugin's) are said by the table above; one the plugin knows by
 * a kind of its own (`KIND_WORDS`) is said in that kind's words.
 */
const KIND_WORDS: Record<string, string> = { BAD_NAME: WORDS["bad name"] };
/** `collateral`: an amount of the loan's collateral, for reading: a refusal that names one is said with it, as the form says it before a press. */
export const said = (receipt: Pick<Receipt, "refused" | "undecided" | "kind">, collateral?: (atoms: Quantity) => string): Said => {
    const known = receipt.kind ? KIND_WORDS[receipt.kind] : undefined;
    const sentence = (text: string) => {
        const more = collateral ? needsMore(text) : null;
        return more !== null && collateral ? `${collateral(more)} more collateral needed` : words(text);
    };
    return known ? { text: known, calm: false, raw: null } : failureSaid(receipt.refused ?? "refused", receipt.undecided, sentence);
};
/**
 * COLLECTED, NOT DONE (`Receipt.state` COLLECTED; the terminal's words too, cli-view): the exchange took the action
 * as a collection from `count` covered borrowers and did nothing else of what was asked. It says from how many, and
 * that what was asked did not happen (`notDone`: of an order, `NOT_PLACED`; of anything else, `NOT_THROUGH`), and
 * never a price: the same thing sent again is done, or collects on.
 */
export const NOT_PLACED = "Your order was not placed";
export const NOT_THROUGH = "Your request did not go through";
export const collectedOnly = (count: number, notDone: string = NOT_THROUGH): string => `Collected from ${count} covered ${count === 1 ? "borrower" : "borrowers"}. ${notDone}: send it again.`;
/** A receipt that is in a block whose action's own answer could not be read (`Receipt.outcome` UNREAD): what became of it is not said, either way. */
export const RESULT_UNREAD = "Sent. The result could not be read: check your orders and balances.";
/** A stop's order was sent and NO ANSWER CAME (no reply to it; or the app closed while it was out): it may have gone through, or not. */
export const RESULT_NOT_KNOWN = "Sent. No answer came: check your orders and balances.";
/**
 * WHAT THE PAGE SAYS OF A RECEIPT THAT IS IN A BLOCK AND NOT KNOWN TO BE DONE; null: nothing stands against saying
 * the caller's word for it (it is applied, and its action's answer says done or was not handed).
 */
export const notDoneSaid = (receipt: Pick<Receipt, "state" | "collected" | "outcome">, notDone?: string): Said | null =>
    receipt.state === "COLLECTED" ? { text: collectedOnly(receipt.collected ?? 0, notDone), calm: false, raw: null } : receipt.state === "APPLIED" && receipt.outcome === "UNREAD" ? { text: RESULT_UNREAD, calm: false, raw: null } : null;
/** WHAT KIND OF THING A PRESS ASKED OF THE EXCHANGE (`Page.act`): it words what is said where the exchange did not say the thing was done. */
export type Asked = "ORDER" | "CANCEL" | "TRANSFER" | "POOL_ENTRY" | "POOL_EXIT" | "OTHER";
/** What is said of the thing asked where its action only collected (`collectedOnly`): an order's sentence, and every other's. */
export const notDoneOf = (asked: Asked): string => (asked === "ORDER" ? NOT_PLACED : NOT_THROUGH);
/**
 * IN A BLOCK, AND NOTHING SAYS WHAT BECAME OF THE ACTION (`Receipt.outcome` absent: the exchange's answer was not
 * handed on). The page knows that the transaction went through and no more, and says that and no more: ONE PATTERN,
 * by what was asked; never a word of what the action did ("placed", "cancelled"), never a price or an amount. What
 * the action did is then what the page's own rows show: the order among the open orders, the line in History.
 */
export const SUBMITTED: Record<Asked, string> = {
    ORDER: "Order submitted",
    CANCEL: "Cancel submitted",
    TRANSFER: "Transfer submitted",
    POOL_ENTRY: "Pool entry submitted",
    POOL_EXIT: "Pool exit submitted",
    OTHER: "Submitted",
};
/**
 * WHAT A STOP'S ROW SAYS OF AN ORDER THAT WAS SENT FOR IT AND IS NOT KNOWN TO BE DONE, in the words a receipt of the
 * same thing is said with; null: nothing (it waits, or its state says it all: done, failed, cancelled).
 * - It ASKS and the exchange took its order AS A COLLECTION ONLY (`collected`, also after the app sent it by itself as
 *   often as it does): from how many, and that the order was not placed. The row's button sends it again, so it is
 *   said only while that button shows (`reached`: the price is at the stop's).
 * - It is SENT with a transaction: in a block, and no more is known of it: submitted; or the result could not be read.
 *   Never a word of a thing sold or bought.
 * - It is SENT with no transaction and its result is not known (`unknown`: no answer came to it, or the app closed
 *   while it was out): it may have gone through, and the row says so. Nothing while its order is still out.
 * - It is SENT FROM ANOTHER DEVICE (`here` false): that it was, and nothing of its result, which only the device that
 *   sent it can say (its order may be out there).
 */
export const stopSentWords = (s: Pick<Stop, "state" | "tx" | "collected" | "unread" | "unknown" | "here">, reached: boolean): string | null =>
    s.state === "ASK" && s.collected !== null && reached ? collectedOnly(s.collected, NOT_PLACED) : s.state !== "SENT" ? null : !s.here ? ON_ANOTHER_DEVICE : s.tx !== null ? (s.unread ? RESULT_UNREAD : SUBMITTED.ORDER) : s.unknown ? RESULT_NOT_KNOWN : null;

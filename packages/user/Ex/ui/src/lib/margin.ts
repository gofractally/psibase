// MARGIN, THE FIGURES. One pure module: what a margin account is worth against what it owes (the margin level), what
// of it is free, what its loan costs a day, where a forced cover would start (an estimate) and how interest moves
// that price, what an order would do to it, the most an order can be, and why one would be refused. The page draws these and the dummy refuses by them; the exchange has the last word.
//
// THE RULES (the exchange's; the owner, 2026-12-20):
//  - COLLATERAL is what the margin account OF THAT MARKET holds, of its two tokens, at the price now. Nothing else.
//  - DEBT is one figure for each token of the market.
//  - After anything leaves the account, collateral must be at least `needed` (1.25) x debt. Below it nothing leaves.
//  - Borrowing is implicit. A trade pays with what the account holds and BORROWS what it lacks; what it brings in
//    REPAYS what is owed of that token first, and the rest is collateral.
//  - A MARKET order (fill what fits now, return the rest) is allowed while the level after it is at least `needed`.
//    One that borrows nothing (it only sells down and repays) is allowed whatever the level: under 1.25x that is
//    the one way out of the account (the owner, 2026-12-20).
//  - A WAITING limit order takes its token out of the account: the account's own first, a loan TAKEN WHEN IT IS
//    POSTED for the rest (other exchanges borrow when the order fills; this one cannot: its limit orders are pooled
//    on the grid). After it the account ALONE, not the order, must back all debt at `needed`. So collateral in the
//    token the order pays with gains nothing from a loan (the most is the account's own free part), and only
//    collateral in the OTHER token lets a loan wait: about 1 / 1.25 of its worth.
//  - A FORCED COVER (some of the collateral sold to repay some of the loan) starts later, where collateral is
//    `closes` x debt: the market's own figure (1.055 in the tested design). The liq. price is the price at which
//    that is so: an estimate, said with "≈". Interest adds to the debt, so that price creeps toward the market.
//
// AMOUNTS HERE are whole units as numbers (the page turns atoms into them where it reads them): these are figures to
// draw and limits to stay under, not money moved.
import type { MarginBalance, MarginMarket, Market, Position, Side } from "../hooks";
import { units } from "./num";

/** One market's margin account: what it holds of each token and what it owes of each. */
export type Acct = { base: number; quote: number; debtBase: number; debtQuote: number };
/** `needed`: collateral over debt after anything leaves (1.25). `closes`: where a forced cover starts. */
export type Rules = { needed: number; closes: number };
export const NO_ACCT: Acct = { base: 0, quote: 0, debtBase: 0, debtQuote: 0 };
const EPS = 1e-9;

export const rulesOf = (m: MarginMarket | null): Rules => ({ needed: (m?.creation_margin ?? 1250) / 1000, closes: (m?.maintenance_margin ?? 1250) / 1000 });
/** The account as the hooks answer it: the balances of the market's margin account, and what its position owes. */
export function accountOf(market: Market, held: MarginBalance[], position: Position | undefined): Acct {
    const of = (id: number, precision: number) => units(held.find((b) => b.token.id === id)?.amount ?? 0n, precision);
    return {
        base: of(market.base.id, market.base.precision), quote: of(market.quote.id, market.quote.precision),
        debtBase: units(position?.borrowed.base ?? 0n, market.base.precision), debtQuote: units(position?.borrowed.quote ?? 0n, market.quote.precision),
    }; // prettier-ignore
}

/** In the quote token, at the price `P`. */
export const collateral = (a: Acct, P: number): number => a.quote + a.base * P;
export const owed = (a: Acct, P: number): number => a.debtQuote + a.debtBase * P;
/** THE MARGIN LEVEL: collateral over debt. Infinity: nothing is owed. */
export const level = (a: Acct, P: number): number => (owed(a, P) > EPS ? collateral(a, P) / owed(a, P) : Infinity);
/** What may leave the account now, in the quote token: what is above `needed` x debt. */
export const free = (a: Acct, P: number, r: Rules): number => Math.max(0, collateral(a, P) - r.needed * owed(a, P));
/** The same, of one of the two tokens: no more than the account holds of it. */
export const freeOf = (a: Acct, token: "base" | "quote", P: number, r: Rules): number => (owed(a, P) <= EPS ? a[token] : Math.min(a[token], free(a, P, r) / (token === "base" ? P || 1 : 1)));
/**
 * THE LIQ. PRICE, an estimate: the price at which collateral is `closes` x debt. Null: no price does that (nothing
 * owed; or what is held in the token owed covers it at any price). A long's is under the price, a short's over it.
 */
export function liqPrice(a: Acct, r: Rules): number | null {
    if (a.debtBase <= EPS && a.debtQuote <= EPS) return null;
    const den = a.base - r.closes * a.debtBase, num = r.closes * a.debtQuote - a.quote; // prettier-ignore
    if (Math.abs(den) <= EPS) return null;
    const p = num / den;
    return p > 0 && isFinite(p) ? p : null;
}
/** How an account stands: nothing owed; well; under `needed` (nothing can be taken out); near where a forced cover starts. */
export type Standing = "none" | "ok" | "under" | "near";
export const standing = (lv: number, r: Rules): Standing => (!isFinite(lv) ? "none" : lv < r.closes + (r.needed - r.closes) / 3 ? "near" : lv < r.needed - EPS ? "under" : "ok");

// --------------------------------------------------------------- an order
/** What trades now: `fee` in the token paid with (BUY: quote; SELL: base), on top of it. */
export type Traded = { base: number; quote: number; fee: number };
/** What waits: a BUY holds `quote`, a SELL holds `base`. */
export type Waits = { base: number; quote: number };
/**
 * What a step does to the account. Of the token PAID: `uses` from the account, `borrows` beyond it. Of the token
 * RECEIVED: `repays` of what is owed, the rest kept as collateral.
 */
export type Step = { after: Acct; uses: number; borrows: number; repays: number };

const pays = (a: Acct, token: "base" | "quote", v: number) => {
    const debt = token === "base" ? "debtBase" : "debtQuote", own = Math.min(a[token], v); // prettier-ignore
    a[token] -= own;
    a[debt] += v - own;
    return { uses: own, borrows: v - own };
};
const gets = (a: Acct, token: "base" | "quote", v: number) => {
    const debt = token === "base" ? "debtBase" : "debtQuote", back = Math.min(a[debt], v); // prettier-ignore
    a[debt] -= back;
    a[token] += v - back;
    return back;
};
/** An order on the account: what of it trades now, then what of it waits. */
export function step(a: Acct, side: Side, traded: Traded | null, waits: Waits | null): Step {
    const after = { ...a }, buy = side === "BUY", paid = buy ? "quote" : "base", got = buy ? "base" : "quote"; // prettier-ignore
    let uses = 0, borrows = 0, repays = 0; // prettier-ignore
    if (traded) {
        const p = pays(after, paid, traded[paid] + traded.fee);
        uses += p.uses;
        borrows += p.borrows;
        repays += gets(after, got, traded[got]);
    }
    if (waits) {
        const p = pays(after, paid, waits[paid]);
        uses += p.uses;
        borrows += p.borrows;
    }
    return { after, uses, borrows, repays };
}
/** Whether the exchange takes it. A waiting order: the account alone backs all debt at `needed`. A market order: that, or it borrows nothing. */
export const allowed = (s: Step, waits: boolean, P: number, r: Rules): boolean => level(s.after, P) >= r.needed - EPS || (!waits && s.borrows <= EPS);

const most = (ok: (x: number) => boolean, top: number): number => {
    if (!(top > 0) || !ok(0)) return 0;
    let lo = 0, hi = top; // prettier-ignore
    for (let i = 0; i < 8 && ok(hi); i++) hi *= 2;
    if (ok(hi)) return hi;
    for (let i = 0; i < 60; i++) {
        const mid = (lo + hi) / 2;
        if (ok(mid)) lo = mid;
        else hi = mid;
    }
    return lo;
};
/**
 * MARKET, the most: base that can be bought or sold now at `price` (the order's worst price: what it fills at is that
 * or better) with the taker fee `fee` (a rate), so that the level after is at least `needed`. 1,000 of one's own buys
 * up to 5,000.
 */
export function maxMarket(a: Acct, side: Side, price: number, fee: number, P: number, r: Rules): number {
    if (!(price > 0)) return 0;
    const at = (x: number): Traded => ({ base: x, quote: x * price, fee: side === "BUY" ? x * price * fee : x * fee });
    return most((x) => allowed(step(a, side, at(x), null), false, P, r), (collateral(a, P) * 8) / price + a.base + a.debtBase);
}
/** A WAITING LIMIT, the most: base that can wait at `price`: what the account backs alone. */
export function maxWaiting(a: Acct, side: Side, price: number, P: number, r: Rules): number {
    if (!(price > 0)) return 0;
    return most((x) => allowed(step(a, side, null, { base: x, quote: x * price }), true, P, r), (collateral(a, P) * 2) / Math.min(price, P || price) + a.base);
}

/**
 * WHY AN ORDER WOULD BE REFUSED. `level`: the level it would leave. `borrow`: a waiting order's loan is over what the
 * account backs alone; `most` of the token it pays with can be borrowed for it. `free`: a waiting order would take
 * collateral that backs the loan; `most` of the token is free for it.
 */
export type Why = { kind: "level"; after: number } | { kind: "borrow" | "free"; most: number };
export type Plan = { step: Step; level: number; liq: number | null; why: Why | null };
/** What an order would do to the account and whether the exchange would take it. `price`: where what waits would wait. */
export function plan(a: Acct, side: Side, traded: Traded | null, waits: Waits | null, price: number, P: number, r: Rules): Plan {
    const s = step(a, side, traded, waits), lv = level(s.after, P); // prettier-ignore
    let why: Why | null = null;
    if (!allowed(s, !!waits, P, r)) {
        if (!waits) why = { kind: "level", after: lv };
        else {
            // (what could wait, of the token it pays with, on the account as the part that trades now leaves it)
            const mid = step(a, side, traded, null).after, token = side === "BUY" ? "quote" : "base"; // prettier-ignore
            const can = maxWaiting(mid, side, price, P, r) * (side === "BUY" ? price : 1);
            why = can > mid[token] + EPS ? { kind: "borrow", most: can - mid[token] } : { kind: "free", most: can };
        }
    }
    return { step: s, level: lv, liq: liqPrice(s.after, r), why };
}

/**
 * A MOVE between the exchange balance and the margin account. Into it: what is owed of that token is paid back
 * first, the rest is collateral. Out of it: `ok` is whether the account holds it and still backs its debt at `needed`.
 */
export function moved(a: Acct, token: "base" | "quote", v: number, into: boolean, P: number, r: Rules): { after: Acct; repays: number; ok: boolean } {
    const after = { ...a };
    if (into) return { repays: gets(after, token, v), after, ok: true };
    after[token] -= v;
    return { after, repays: 0, ok: v <= a[token] + EPS && level(after, P) >= r.needed - EPS };
}

// ------------------------------------------------------------- a position
/**
 * THE POSITION of an account that owes: LONG owes the quote token and holds the base; SHORT owes the base. `size`,
 * in the base token: a long's is what the account holds of it; a short's what it owes less what of it still waits
 * unsold in its own orders (`waitingBase`).
 */
export function positionOf(a: Acct, waitingBase: number, P: number): { side: "LONG" | "SHORT"; size: number } | null {
    if (a.debtBase <= EPS && a.debtQuote <= EPS) return null;
    return a.debtBase * P > a.debtQuote ? { side: "SHORT", size: Math.max(0, a.debtBase - waitingBase) } : { side: "LONG", size: a.base };
}
/** Profit or loss in the quote token, from the entry price (the plugin's own record of the person's margin trades). */
export const profit = (side: "LONG" | "SHORT", size: number, entry: number, mark: number): number => (side === "LONG" ? mark - entry : entry - mark) * size;
/** WHAT A LOAN COSTS NOW, a day, in the token borrowed: `debt` at a rate a year (ppm). */
export const costPerDay = (debt: number, ppm: number): number => (debt * ppm) / 1e6 / 365;
/**
 * HOW INTEREST MOVES THE LIQ. PRICE, a day, at today's rates (ppm a year, of each token): the liq. price of the
 * account as a day's interest on what it owes would leave it, less the liq. price now. A long's creeps up toward the
 * price (over 0), a short's down (under 0). Null: there is no liq. price.
 */
export function liqDrift(a: Acct, r: Rules, rate: { base: number; quote: number }): number | null {
    const now = liqPrice(a, r);
    if (now === null) return null;
    const then = liqPrice({ ...a, debtBase: a.debtBase + costPerDay(a.debtBase, rate.base), debtQuote: a.debtQuote + costPerDay(a.debtQuote, rate.quote) }, r);
    return then === null ? null : then - now;
}

/**
 * A STOP'S FAMILIAR NAME, from its trigger against the price and its side: a SELL under the price or a BUY over it
 * stops a loss; a SELL over the price or a BUY under it takes a profit.
 */
export const stopKind = (side: Side, trigger: number, mark: number): "STOP" | "TAKE_PROFIT" => ((side === "SELL") === trigger < mark ? "STOP" : "TAKE_PROFIT");

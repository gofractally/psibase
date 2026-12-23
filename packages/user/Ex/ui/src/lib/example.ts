// THE EXAMPLE: one market and one story, in figures. EVERY FIGURE of a drawing or a worked example on the landing
// page and in the docs comes from here, and from nowhere else; `example.test.ts` holds each of them to the
// exchange's own test files (packages/user/Ex/vectors), which its model and its service are run against.
//
// THE MARKET: BTC against USD, a pool of 1,000 BTC and 54,000,000 USD (a price of 54,000), a fee of 0.1%: the market
// of the model's plays (`vectors/stage2/play-*.vec.json`). Amounts are in the tokens' smallest units (BTC has 8
// places, USD 4), as the exchange counts them; `btc` and `usd` make numbers of them for a drawing.
//
// THE SETTINGS of margin here are the ones the tests run at (`TESTED`). A network sets its own: where a page states
// one of them it says so.

export const YEAR = 31_536_000;
export const BTC = 100_000_000n, USD = 10_000n; // prettier-ignore
export const btc = (atoms: bigint): number => Number(atoms) / 1e8;
export const usd = (atoms: bigint): number => Number(atoms) / 1e4;

const ceilDiv = (a: bigint, b: bigint): bigint => (a + b - 1n) / b;

// ------------------------------------------------------------------ the pool
export type Pool = { base: bigint; quote: bigint };
export const POOL: Pool = { base: 1_000n * BTC, quote: 54_000_000n * USD };
export const FEE_PPM = 1_000n;
/** The pool's price: what it holds of USD over what it holds of BTC. */
export const price = (p: Pool): number => usd(p.quote) / btc(p.base);
/** The fee on a payment: the taker pays it on top, and it goes to the pool. */
export const feeOn = (pays: bigint, ppm: bigint = FEE_PPM): bigint => ceilDiv(pays * ppm, 1_000_000n - ppm);
/**
 * A purchase from the pool alone: what `out` of BTC costs. After it the pool's two amounts multiplied are what they
 * were (rounded up, in the pool's favour); the fee is on top.
 */
export function buyFromPool(p: Pool, out: bigint) {
    const pays = ceilDiv(p.quote * out, p.base - out), fee = feeOn(pays); // prettier-ignore
    return { out, pays, fee, total: pays + fee, after: { base: p.base - out, quote: p.quote + pays } as Pool };
}

// ------------------------------------------------------- orders at one price
/** What a purchase of `amount` from the orders resting at one price costs: the price is `quote` over `base`. */
export const costAt = (amount: bigint, at: { quote: bigint; base: bigint }): bigint => ceilDiv(amount * at.quote, at.base);
/** One order's part of what was paid to the orders at its price: by its size among them, rounded down. */
export const partOf = (paid: bigint, mine: bigint, all: bigint): bigint => (paid * mine) / all;
/**
 * Two sell orders at one price, and a buyer who takes less than both: the story of the docs' drawing. The price is
 * one the book offers near 54,000 (a price of the book has ten binary digits: 692 / 128 = 5.40625 of the smallest
 * unit of USD for one of BTC, 54,062.50 USD for 1 BTC).
 */
export const LEVEL = (() => {
    const at = { quote: 692n, base: 128n }, bea = 3_000_000n, dan = 7_000_000n, taken = 5_000_000n; // prettier-ignore
    const pays = costAt(taken, at), fee = feeOn(pays); // prettier-ignore
    return { at, price: 54_062.5, bea, dan, taken, pays, fee, toBea: partOf(pays, bea, bea + dan), toDan: partOf(pays, dan, bea + dan), soldBea: partOf(taken, bea, bea + dan), soldDan: partOf(taken, dan, bea + dan) };
})();

// ----------------------------------------------------------- a long on a loan
/** Ann buys 0.1 BTC from the pool and borrows 4,000 USD of what it costs (`play-long`). */
export const LONG = (() => {
    const t = buyFromPool(POOL, BTC / 10n), loan = 4_000n * USD; // prettier-ignore
    return { ...t, loan, own: t.total - loan, entry: usd(t.pays) / btc(t.out) };
})();
/**
 * The least of her own that opens the same purchase on a loan (`play-fast`: found to the dollar), and what is
 * borrowed then: the most the market lends against this purchase.
 */
export const LEAST = { own: 13_790_000n, loan: 40_269_461n };
/** What the account holds, at a price, over what it owes: the two figures side by side, no cost of a sale counted. */
export const cover = (holds: bigint, at: number, owes: bigint): number => (btc(holds) * at) / usd(owes);

/**
 * THE FALL, hour by hour: the pool's price at the end of each hour after Ann's purchase (another trader sells 5 BTC
 * an hour, about 1% in the price each time). `FALL[0]` is the price she left behind her; `FALL[27]` the price after
 * the hour of her first forced sale.
 */
export const FALL: number[] = [
    54010.8, 53474.66, 52946.47, 52426.06, 51913.29, 51408.01, 50910.06, 50419.32, 49935.64, 49458.88, 48988.92, 48525.63, 48068.88, 47618.54, 47174.51,
    46736.66, 46304.87, 45879.04, 45459.06, 45044.82, 44636.21, 44233.14, 43835.51, 43443.21, 43056.16, 42674.25, 42297.41, 41924.65, 41556.65, 41193.63,
    40835.48, 40482.1, 40133.38,
]; // prettier-ignore
/**
 * Her forced sales (`play-long`): the hour, the average price that brought it, what left her account of BTC (what
 * was sold, the charge with it), and what that paid back of the loan.
 */
export type Sale = { hour: number; average: number; sold: bigint; repaid: bigint };
export const SALES: Sale[] = [
    { hour: 27, average: 42_297.41, sold: 1_189_999n, repaid: 5_023_273n },
    { hour: 28, average: 41_924.65, sold: 1_410_080n, repaid: 5_899_824n },
    { hour: 29, average: 41_556.65, sold: 1_177_899n, repaid: 4_885_119n },
    { hour: 30, average: 41_193.63, sold: 984_656n, repaid: 4_048_014n },
    { hour: 31, average: 40_835.48, sold: 823_733n, repaid: 3_357_004n },
    { hour: 32, average: 40_482.1, sold: 689_631n, repaid: 2_786_172n },
];
/** What she owed just before the first of them (the loan and 26 hours' interest), and how she stands after the sixth. */
export const BEFORE_SALES = { owes: 40_003_363n };
export const AFTER_SALES = { holds: LONG.out - SALES.reduce((s, x) => s + x.sold, 0n), owes: 14_004_149n, price: 40_133.38 };
/** Her account after each sale: what it holds, what it owes (the loan less what the sales paid back; the interest of those hours is cents). */
export const standing = (after: number): { holds: bigint; owes: bigint } =>
    SALES.slice(0, after).reduce((s, x) => ({ holds: s.holds - x.sold, owes: s.owes - x.repaid }), { holds: LONG.out, owes: BEFORE_SALES.owes });

// ------------------------------------------------------------------ interest
/**
 * THE SETTINGS THE TESTS RUN AT. `open`: the margin level a new loan must leave.
 * The rate: where it begins, its floor and ceiling (a year), how often it takes a step (seconds), the most a step
 * changes it, the share of the pool's reserve lent at which it stands still, and how strongly it answers.
 */
export const TESTED = {
    open: 1.25,
    rate: { start: 50_000, floor: 5_000, ceiling: 5_000_000, period: 3_600, most: 50_000, target: 105_573, gain: 125_000 },
};
/** Interest on `owed` at a rate (millionths a year) over a time in seconds: what is owed times the rate times the part of a year. */
export const interest = (owed: number, ratePpm: number, seconds: number): number => (owed * ratePpm * seconds) / (1e6 * YEAR);
/** One step of the rate: up while more than the target share of the pool's reserve is lent, down while less; never more than `most` of itself. */
export function rateStep(ratePpm: number, lentPpm: number, r = TESTED.rate): number {
    const lean = Math.max(-r.most, Math.min(r.most, Math.trunc((r.gain * (lentPpm - r.target)) / r.target)));
    const next = Math.max(0, ratePpm + (ratePpm * lean) / 1e6);
    // (never under the floor; over the ceiling only where it stood there already and is on its way down)
    return Math.min(Math.max(next, r.floor), Math.max(r.ceiling, Math.min(ratePpm, next)));
}
/** The rate after each of `periods` steps with one share of the reserve lent throughout; the first is where it began. */
export function ratePath(lentPpm: number, periods: number, start = TESTED.rate.start): number[] {
    const path = [start];
    for (let i = 0; i < periods; i++) path.push(rateStep(path[i], lentPpm));
    return path;
}
/**
 * INTEREST ALONE (`play-interest`): 31% of the pool's USD is lent, far over the target, and the rate climbs a step
 * an hour to its ceiling. Ann opens on day 4 with the least of her own the market accepts for 0.1 BTC then; nothing
 * moves but the interest, and her first forced sale comes 8 days and 12 hours later.
 */
export const DEAR = {
    lentPpm: 313_000,
    owedAll: 169_042_736_910n,
    own: 35_030_000n,
    loan: 19_029_461n,
    firstSale: { after: 734_400, sold: 7_324n, repaid: 39_464n },
};

// ---------------------------------------------- the pool and the book in turn
/** A price as the exchange counts it: `quote` of the smallest unit of USD for `base` of the smallest unit of BTC. */
export type At = { quote: bigint; base: bigint };
/** That price in USD for 1 BTC. */
export const priceOf = (a: At): number => (Number(a.quote) / Number(a.base)) * 1e4;
/** A price in USD for 1 BTC, as the exchange counts it. */
export const at = (usdForOne: number): At => ({ quote: BigInt(Math.round(usdForOne * 1e4)), base: BTC });

/** The whole part of a square root. */
function root(n: bigint): bigint {
    if (n < 2n) return n;
    let x = 1n << BigInt((n.toString(2).length + 1) >> 1);
    for (;;) {
        const y = (x + n / x) >> 1n;
        if (y >= x) return x;
        x = y;
    }
}
/** Orders resting at one price: the price, and how much BTC they offer together. */
export type Resting = { at: At; base: bigint };
/** A part of a purchase: who sold it, how much, what it cost, the fee on it, and the pool as it stands after it. */
export type Part = { by: "pool" | "orders"; base: bigint; quote: bigint; fee: bigint; after: Pool };
/**
 * A PURCHASE AT THE MARKET, FILLED IN TURN (the service's rule 9). The pool sells while its price is under the price
 * of the next resting orders, and stops where it would pass it; those orders sell at their price; then the pool sells
 * again. `asks`: the orders resting, the cheapest first. `p`: a pool as it was made (what it keeps multiplied is its
 * two amounts multiplied). Each part pays its own fee, and every rounding is in the pool's or the orders' favour.
 */
export function buyInTurn(p: Pool, asks: Resting[], want: bigint, ppm: bigint = FEE_PPM): Part[] {
    const kept = p.base * p.quote, parts: Part[] = []; // prettier-ignore
    let { base, quote } = p, left = want; // prettier-ignore
    const least = (a: bigint, b: bigint) => (a < b ? a : b);
    /** The pool sells: all that is left, or up to the price `ahead`. */
    const fromPool = (ahead: At | null) => {
        // (the pool's last unit of BTC is not sold; before a price it sells until one more unit would take it there)
        let sells = least(left, base - 1n);
        if (ahead) sells = least(sells, base - (root((kept * ahead.base) / ahead.quote) + 1n));
        if (sells <= 0n) return;
        const cost = ceilDiv(kept, base - sells) - quote, pays = cost > 1n ? cost : 1n; // prettier-ignore
        base -= sells; quote += pays; left -= sells; // prettier-ignore
        parts.push({ by: "pool", base: sells, quote: pays, fee: feeOn(pays, ppm), after: { base, quote } });
    };
    for (const ask of asks) {
        fromPool(ask.at);
        if (left <= 0n) break;
        const sells = least(left, ask.base), pays = costAt(sells, ask.at); // prettier-ignore
        left -= sells;
        parts.push({ by: "orders", base: sells, quote: pays, fee: feeOn(pays, ppm), after: { base, quote } });
    }
    if (left > 0n) fromPool(null);
    return parts;
}
/**
 * WHAT SUCH A PURCHASE MOVES, as the transfers it makes: the BTC arrives from the pool (once) and from the resting
 * orders; the buyer pays the resting orders their price (it waits in the market's account) and pays the pool the
 * price of its parts and the fee of every part.
 */
export function movedBy(parts: Part[]) {
    const of = (by: Part["by"], what: (p: Part) => bigint) => parts.filter((p) => p.by === by).reduce((all, p) => all + what(p), 0n);
    const fee = parts.reduce((all, p) => all + p.fee, 0n);
    return { fromPool: of("pool", (p) => p.base), fromOrders: of("orders", (p) => p.base), toOrders: of("orders", (p) => p.quote), toPool: of("pool", (p) => p.quote) + fee };
}
/**
 * THE DOCS' ORDER: a purchase of 1 BTC at the market while the two orders of `LEVEL` rest (0.1 BTC together, at
 * 54,062.50). The pool sells until its price is theirs, they sell all they offer, the pool sells the rest. `alone`:
 * the same purchase had no order rested, and `dearer` how much more that costs with its fee. `moved`: its transfers.
 */
export const TURN = (() => {
    const want = BTC, rests: Resting = { at: LEVEL.at, base: LEVEL.bea + LEVEL.dan }; // prettier-ignore
    const parts = buyInTurn(POOL, [rests], want), sum = (of: (p: Part) => bigint) => parts.reduce((all, p) => all + of(p), 0n); // prettier-ignore
    const pays = sum((p) => p.quote), fee = sum((p) => p.fee), alone = buyFromPool(POOL, want); // prettier-ignore
    return { want, rests, parts, pays, fee, total: pays + fee, after: parts[parts.length - 1].after, alone, dearer: alone.total - (pays + fee), moved: movedBy(parts) };
})();
/** While that order fills, after `bought` of it: who sells the next bit, and its price in USD for 1 BTC. */
export function nextBit(bought: bigint): { by: "pool" | "orders"; price: number } {
    const [first, orders] = TURN.parts, done = bought > 0n ? buyInTurn(POOL, [TURN.rests], bought) : []; // prettier-ignore
    if (bought >= first.base && bought < first.base + orders.base) return { by: "orders", price: priceOf(TURN.rests.at) };
    return { by: "pool", price: price(done.length ? done[done.length - 1].after : POOL) };
}

// ------------------------------------------------------------ the book's prices
/**
 * WHERE AN ORDER RESTS: at the book's price BACK from the price typed, never past it. A buy: the highest price of the
 * book at or under it. A sell: the lowest at or over it. A price of the book is a whole number of ten binary digits
 * (512 to 1,023), multiplied or divided by two as often as needed, in the tokens' smallest units.
 */
export function restsBack(typed: At, side: "buy" | "sell"): At {
    let up = 1n, down = 1n; // prettier-ignore
    const digits = (rounded: "down" | "up") => (rounded === "up" ? ceilDiv(typed.quote * down, typed.base * up) : (typed.quote * down) / (typed.base * up));
    while (digits("down") < 512n) down *= 2n;
    while (digits("down") > 1_023n) up *= 2n;
    const m = digits(side === "sell" ? "up" : "down");
    // (rounded up past 1,023: the next price is 512, at the next doubling)
    if (m > 1_023n) return down > 1n ? { quote: 512n, base: down / 2n } : { quote: 1_024n * up, base: 1n };
    return { quote: m * up, base: down };
}
/** The ten digits of a price of the book. */
const digitsOf = (a: At): bigint => {
    let m = a.quote;
    while (m > 1_023n) m /= 2n;
    return m;
};
/**
 * The smallest order that may rest at a price of the book: one whole token (`whole` of its smallest units) over the
 * price's ten digits, rounded up. It is worth one step of the price.
 */
export const leastResting = (a: At, whole: bigint = BTC): bigint => ceilDiv(whole, digitsOf(a));
/**
 * THE BOOK'S PRICES round the pool's price of 54,000: the price under it and the price over it (where the orders of
 * `LEVEL` rest), the step between two, and two orders typed between the book's prices with where each rests. `least`:
 * the smallest order that may rest at the price over the pool's, and what it is worth there.
 */
export const BOOK = (() => {
    const pool = at(price(POOL)), under = restsBack(pool, "buy"), over = restsBack(pool, "sell"), least = leastResting(over); // prettier-ignore
    const typed = (usdForOne: number, side: "buy" | "sell") => ({ typed: usdForOne, rests: restsBack(at(usdForOne), side) });
    return { under, over, step: priceOf(over) - priceOf(under), buy: typed(53_950, "buy"), sell: typed(54_100, "sell"), least, leastWorth: costAt(least, over) };
})();

// ------------------------------------------------------------- pool shares
/** A pool with its shares, and the fees kept beside its two reserves. */
export type Shared = Pool & { shares: bigint; feeBase: bigint; feeQuote: bigint };
/**
 * ENTERING THE POOL WITH USD ALONE (the service's rule 4, against the pool; `p` a pool as it was made). The exchange
 * buys BTC from the pool with a part of the USD, the fee on top and into the pool's fees: the most BTC for which what
 * is left of the USD still goes with it in the pool's proportion. Then the most shares are made that the two pay
 * for, of the reserves and of the fees alike. Every rounding is in the pool's favour.
 */
export function enterWithUsd(p: Shared, brings: bigint, ppm: bigint = FEE_PPM) {
    const kept = p.base * p.quote, all = { base: p.base + p.feeBase, quote: p.quote + p.feeQuote }; // prettier-ignore
    const buy = (out: bigint) => {
        const cost = ceilDiv(kept, p.base - out) - p.quote, pays = cost > 1n ? cost : 1n; // prettier-ignore
        return { pays, fee: feeOn(pays, ppm) };
    };
    const inProportion = (out: bigint) => {
        const spent = buy(out).pays + buy(out).fee;
        return spent <= brings && (brings - spent) * (all.base - out) >= out * (all.quote + spent);
    };
    let bought = 0n, most = p.base - 1n; // prettier-ignore
    while (bought < most) {
        const half = (bought + most + 1n) / 2n;
        if (inProportion(half)) bought = half;
        else most = half - 1n;
    }
    const { pays, fee } = bought > 0n ? buy(bought) : { pays: 0n, fee: 0n };
    const then: Shared = { ...p, base: p.base - bought, quote: p.quote + pays, feeQuote: p.feeQuote + fee }, has = { base: bought, quote: brings - pays - fee }; // prettier-ignore
    const costs = (s: bigint) => ({ base: ceilDiv(then.base * s, p.shares) + ceilDiv(then.feeBase * s, p.shares), quote: ceilDiv(then.quote * s, p.shares) + ceilDiv(then.feeQuote * s, p.shares) });
    // (what is left of the USD goes with the BTC bought in the pool's proportion or better: the BTC bought is what the shares are counted from)
    let shares = (has.base * p.shares) / (then.base + then.feeBase);
    while (shares > 0n && (costs(shares).base > has.base || costs(shares).quote > has.quote)) shares--;
    const paidIn = costs(shares), part = (of: bigint) => ceilDiv(of * shares, p.shares); // prettier-ignore
    const after: Shared = { base: then.base + part(then.base), quote: then.quote + part(then.quote), feeBase: then.feeBase + part(then.feeBase), feeQuote: then.feeQuote + part(then.feeQuote), shares: p.shares + shares };
    return { brings, converted: pays, bought, fee, shares, paidIn, back: { base: has.base - paidIn.base, quote: has.quote - paidIn.quote }, after };
}
/**
 * LEAVING THE POOL (the service's rule 5): what `shares` are paid, their part of each reserve and of the fees kept
 * beside it, each rounded down; and the pool after.
 */
export function leave(p: Shared, shares: bigint) {
    const part = (of: bigint) => (of * shares) / p.shares;
    const after: Shared = { base: p.base - part(p.base), quote: p.quote - part(p.quote), feeBase: p.feeBase - part(p.feeBase), feeQuote: p.feeQuote - part(p.feeQuote), shares: p.shares - shares };
    return { base: part(p.base) + part(p.feeBase), quote: part(p.quote) + part(p.feeQuote), fees: { base: part(p.feeBase), quote: part(p.feeQuote) }, after };
}
/** The pool's two reserves when its price is `usdForOne`, by its own rule: the two multiplied are what they were. */
export function poolAt(p: Pool, usdForOne: number): Pool {
    const kept = p.base * p.quote, to = at(usdForOne), base = root((kept * to.base) / to.quote); // prettier-ignore
    return { base, quote: ceilDiv(kept, base) };
}
/**
 * THE DOCS' SHARES. `made`: the pool as it was made, its first shares as many as its BTC (1,000). `traded`: the same
 * pool after the docs' order of 1 BTC (`TURN`), that order's fee beside the reserve. `one`: what one share began as.
 * `mine`: 100 of the shares, and what they are of the pool before and after that order. `entry`: somebody enters the
 * pool as made with 108,000 USD and no BTC.
 */
export const SHARES = (() => {
    const made: Shared = { ...POOL, shares: POOL.base, feeBase: 0n, feeQuote: 0n };
    const traded: Shared = { ...TURN.after, shares: made.shares, feeBase: 0n, feeQuote: TURN.fee };
    const mine = 100n * BTC;
    return { made, traded, one: leave(made, BTC), mine, before: leave(made, mine), after: leave(traded, mine), entry: enterWithUsd(made, 108_000n * USD) };
})();
/**
 * THOSE 100 SHARES AGAINST SIMPLY HOLDING what they began as (100 BTC and 5,400,000 USD), when the pool's price is
 * `usdForOne` and nothing but trading has moved it: what the shares are of the pool then, what that is worth in USD,
 * what the two tokens held outside the pool would be worth, and how much less the shares are worth, as a part of it.
 * The fees the shares earned on the way are not counted.
 */
export function sharesAt(usdForOne: number) {
    const now = poolAt(POOL, usdForOne), mine = leave({ ...now, shares: SHARES.made.shares, feeBase: 0n, feeQuote: 0n }, SHARES.mine); // prettier-ignore
    const worth = btc(mine.base) * usdForOne + usd(mine.quote), held = btc(SHARES.before.base) * usdForOne + usd(SHARES.before.quote); // prettier-ignore
    return { base: mine.base, quote: mine.quote, worth, held, less: (held - worth) / held };
}

// -------------------------------------------------------------------- fees
/** The most a market's fee can be, in millionths: 10% (`create-refusals`: one more is refused). */
export const FEE_MOST_PPM = 100_000n;
/**
 * A sale to the pool alone: what `sold` of BTC brings. After it the pool's two amounts multiplied are what they were
 * (rounded up, in the pool's favour); the fee is on top of what is sold, in BTC.
 */
export function sellToPool(p: Pool, sold: bigint, ppm: bigint = FEE_PPM) {
    const gets = p.quote - ceilDiv(p.base * p.quote, p.base + sold), fee = feeOn(sold, ppm); // prettier-ignore
    return { sold, gets, fee, total: sold + fee, after: { base: p.base + sold, quote: p.quote - gets } as Pool };
}
/** 0.1 BTC sold to the pool as it was made (`play-short`: its borrower's sale). */
export const SHORT = sellToPool(POOL, BTC / 10n);
/**
 * WHERE THE PAYMENT OF THE DOCS' ORDER OF 1 BTC WENT (`TURN`): the price of what the pool sold into its reserve, the
 * resting orders' price to them, and the fee of all of it to the pool, beside its reserve.
 */
export const PAID = (() => {
    const [toPool, fromPool, toOrders, fromOrders] = [TURN.moved.toPool, TURN.moved.fromPool, TURN.moved.toOrders, TURN.moved.fromOrders];
    return { all: TURN.total, toReserve: toPool - TURN.fee, fromPool, toOrders, fromOrders, fee: TURN.fee };
})();

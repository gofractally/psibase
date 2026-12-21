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

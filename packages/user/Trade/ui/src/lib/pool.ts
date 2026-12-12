// A market's pool, in exact integers: what opening a market, adding to
// its pool and taking out of it move, and what a person's share is worth.
// Amounts are atoms (a token's smallest unit) as BigInt: nothing here is
// a floating-point number except a price made for showing.
//
// THE RULES (the standard's rules 3 to 5 with Amendment 1):
// - a new market: both first amounts at least the smallest pool; its
//   shares are the base amount; whoever opens it has all of them;
// - adding `s` shares pays ceil(X*s/T) base and ceil(Y*s/T) quote, and
//   the same part of the fees the pool has earned, each rounded up;
// - taking out `s` shares receives floor(X*s/T) and floor(Y*s/T), and
//   that part of the fees, each rounded down; it is refused if either
//   side of the pool would be left under the smallest pool.
import { ceilDiv } from "./num";
import type { Market } from "./plugin";

/** The least a pool holds of each token, in that token's smallest unit. */
export const SMALLEST_POOL = 1000000n;
const U64 = (1n << 64n) - 1n;

/** X, Y (the reserves), T (all shares), and the fees earned that belong to the shares. */
export type Pool = { x: bigint; y: bigint; t: bigint; fx: bigint; fy: bigint };
export const poolOf = (m: Pick<Market, "pool_base" | "pool_quote" | "shares" | "fee_base" | "fee_quote">): Pool => ({ x: BigInt(m.pool_base), y: BigInt(m.pool_quote), t: BigInt(m.shares), fx: BigInt(m.fee_base), fy: BigInt(m.fee_quote) });

export type Both = { base: bigint; quote: bigint };

/** What adding `shares` takes of the two tokens. */
export const joinCost = (p: Pool, shares: bigint): Both => (p.t === 0n ? { base: 0n, quote: 0n } : { base: ceilDiv(p.x * shares, p.t) + ceilDiv(p.fx * shares, p.t), quote: ceilDiv(p.y * shares, p.t) + ceilDiv(p.fy * shares, p.t) });

/** What taking out `shares` gives of the two tokens. */
export const leaveGets = (p: Pool, shares: bigint): Both => (p.t === 0n ? { base: 0n, quote: 0n } : { base: (p.x * shares) / p.t + (p.fx * shares) / p.t, quote: (p.y * shares) / p.t + (p.fy * shares) / p.t });

/** The largest v in [0, most] for which `ok(v)` holds (true up to some point, false after). */
const largest = (most: bigint, ok: (v: bigint) => boolean): bigint => {
    if (most <= 0n) return 0n;
    if (ok(most)) return most;
    let [low, high] = [0n, most];
    while (high - low > 1n) {
        const mid = (low + high) / 2n;
        if (ok(mid)) low = mid;
        else high = mid;
    }
    return low;
};

/**
 * Adding to the pool by an amount of ONE token: the most shares whose cost of that token is not more than the
 * amount (so the person never puts in more of it than typed), and what those shares cost of both.
 */
export const joinBy = (p: Pool, of: "base" | "quote", amount: bigint): { shares: bigint } & Both => {
    const side = of === "base" ? p.x + p.fx : p.y + p.fy;
    if (p.t === 0n || side === 0n || amount <= 0n) return { shares: 0n, base: 0n, quote: 0n };
    // (Never more than this: its cost is at least `amount`.)
    const most = (amount * p.t) / side + 1n;
    const shares = largest(most, (s) => joinCost(p, s)[of] <= amount);
    return { shares, ...joinCost(p, shares) };
};

/** Adding as much as both holdings allow: the most shares whose cost is within `have` of each token. */
export const joinWithin = (p: Pool, have: Both): { shares: bigint } & Both => {
    const [b, q] = [joinBy(p, "base", have.base), joinBy(p, "quote", have.quote)];
    const shares = b.shares < q.shares ? b.shares : q.shares;
    return { shares, ...joinCost(p, shares) };
};

/** The most shares of `mine` that can be taken out so that both sides of the pool keep the smallest pool. */
export const mostLeave = (p: Pool, mine: bigint): bigint => largest(mine, (s) => p.x - (p.x * s) / p.t >= SMALLEST_POOL && p.y - (p.y * s) / p.t >= SMALLEST_POOL);

/**
 * Taking out by an amount of ONE token: the most shares (of `mine`) that give no more of that token than the
 * amount. `over`: the amount is more than the whole share is worth.
 */
export const leaveBy = (p: Pool, mine: bigint, of: "base" | "quote", amount: bigint): { shares: bigint; over: boolean } & Both => {
    if (p.t === 0n || mine <= 0n || amount <= 0n) return { shares: 0n, over: false, base: 0n, quote: 0n };
    const over = amount > leaveGets(p, mine)[of];
    const shares = over ? mine : largest(mine, (s) => leaveGets(p, s)[of] <= amount);
    return { shares, over, ...leaveGets(p, shares) };
};

/** A share of the pool as a percentage with two decimal places, exactly rounded down ("100%", "12.34%", "less than 0.01%"). */
export const shareWords = (mine: bigint, all: bigint): string => {
    if (all <= 0n || mine <= 0n) return "0%";
    if (mine >= all) return "100%";
    const hundredths = (mine * 10000n) / all;
    if (hundredths === 0n) return "less than 0.01%";
    const part = `${hundredths % 100n}`.padStart(2, "0").replace(/0+$/, "");
    return `${hundredths / 100n}${part ? `.${part}` : ""}%`;
};

/** What is to be moved from the wallet for a need of a token: what the balance here does not cover. */
export const fromWallet = (need: bigint, here: bigint): bigint => (need > here ? need - here : 0n);

export type Holds = { here: bigint; wallet: bigint | null };

/**
 * Why a new market of these first amounts cannot be opened, in a person's words; "" where it can. `names` and
 * `smallest`: the two tokens' labels and the smallest pool written in each token's own units.
 */
export const createProblem = (base: number, quote: number, x0: bigint, y0: bigint, names: { base: string; quote: string }, smallest: { base: string; quote: string }, holds?: { base: Holds; quote: Holds }): string => {
    if (base !== 0 && base === quote) return "A market needs two different tokens.";
    const short: string[] = [];
    if (x0 < SMALLEST_POOL) short.push(names.base);
    if (y0 < SMALLEST_POOL) short.push(names.quote);
    if (short.length) return `A pool needs at least ${smallest.base} ${names.base} and ${smallest.quote} ${names.quote}. Put in more ${short.join(" and more ")}.`;
    if (x0 > U64 || y0 > U64) return "That amount is too large.";
    if (holds) {
        for (const [need, h, name] of [[x0, holds.base, names.base], [y0, holds.quote, names.quote]] as const) {
            // (Where the wallet's balance is not known the wallet decides.)
            if (h.wallet !== null && need > h.here + h.wallet) return `You do not hold that much ${name}: this needs more than your balance here and your wallet have together.`;
        }
    }
    return "";
};

/** The same for taking out of a pool. `most`: the most that can be taken out now, as a share in words. */
export const leaveProblem = (p: Pool, mine: bigint, shares: bigint, over: boolean, names: { base: string; quote: string }, smallest: { base: string; quote: string }): string => {
    if (mine <= 0n) return "You have no share of this pool.";
    if (over || shares > mine) return "That is more than your share.";
    if (shares > 0n && shares > mostLeave(p, mine)) {
        const most = mostLeave(p, mine);
        return `The pool must keep at least ${smallest.base} ${names.base} and ${smallest.quote} ${names.quote}: the most you can take out now is ${most === 0n ? "nothing" : shareWords(most, mine).replace("%", "% of your share")}.`;
    }
    return "";
};

/** The markets that trade the two tokens, in either orientation, lowest number first. */
export const marketsOfPair = <M extends Pick<Market, "id" | "base" | "quote">>(markets: Iterable<M>, a: number, b: number): M[] =>
    [...markets].filter((m) => a !== b && ((m.base === a && m.quote === b) || (m.base === b && m.quote === a))).sort((x, y) => x.id - y.id);

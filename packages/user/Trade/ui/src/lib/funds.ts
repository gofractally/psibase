// THE ONE BALANCE (the owner, 2026-12-12): a person sees ONE figure for a
// token: what the service holds for them plus what their orders have
// earned and not yet been paid (and, for an order whose price level has
// ended, what it still offered, which comes back with it). Exact
// integers. Nothing asks the person to collect anything: the plugin
// settles what an action needs, out of sight (client-plugin/src/fold.rs
// has the rule; `claimsFor` here is its twin, for the mock).
import type { Market, Order } from "./plugin";

type Tokens = Pick<Market, "base" | "quote">;

/** What settling an order now would pay: [the token it earns, its proceeds not yet paid] and [the token it offers, what comes back: only where its level has ended]. */
export const pays = (o: Order, m: Tokens): [[number, bigint], [number, bigint]] => {
    const [offered, earned] = o.side === 0 ? [m.quote, m.base] : [m.base, m.quote];
    return [
        [earned, BigInt(o.claimable)],
        [offered, o.closed ? BigInt(o.remaining) : 0n],
    ];
};

export type Usable = {
    /** What the service holds. */
    stored: bigint;
    /** What the account's orders have earned and not been paid, and what comes back from orders whose level ended. */
    fromOrders: bigint;
    /** What can be used: the two together. */
    total: bigint;
};

/** The one balance of `token`: from the stored balances and the orders held (the open market's). */
export const usable = (token: number, balances: ReadonlyMap<number, string>, orders: Iterable<Order>, markets: ReadonlyMap<number, Tokens>): Usable => {
    const stored = BigInt(balances.get(token) ?? "0");
    let fromOrders = 0n;
    for (const o of orders) {
        const m = markets.get(o.market);
        if (!m || o.gone) continue;
        for (const [t, amount] of pays(o, m)) if (t === token) fromOrders += amount;
    }
    return { stored, fromOrders, total: stored + fromOrders };
};

/** What a row of the orders list says of an order: how much was filled (in what it receives) and what is left (in what it offers). */
export const orderWords = (o: Order): { filled: bigint; left: bigint; status: "open" | "partly filled" | "filled" | "ended" } => {
    const filled = BigInt(o.taken) + BigInt(o.claimable);
    const left = BigInt(o.remaining);
    return { filled, left, status: left === 0n ? "filled" : o.closed ? "ended" : filled > 0n ? "partly filled" : "open" };
};

/** The most `claim` actions put in front of one action, and the most cancels of one "cancel all" transaction. */
export const MOST_CLAIMS = 16;
/** From how many open orders the page says how many there are of the most an account may have. */
export const NEAR_CAP = 240;
export const ORDER_CAP = 256;

/** How much of a token an action needs; null: the plugin cannot say (a buy with no limit): everything the orders would pay of it. */
export type Need = [token: number, amount: bigint | null];

/**
 * The orders to claim in front of an action that needs `needs` (the twin of `State::claims_for`): only where the
 * stored balance does not cover; only orders that would pay the token; the one that pays most first (the lower id
 * on a tie) until stored + chosen covers; at most MOST_CLAIMS over all the tokens.
 */
export const claimsFor = (needs: Need[], balances: ReadonlyMap<number, string>, orders: Iterable<Order>, markets: ReadonlyMap<number, Tokens>): number[] => {
    const all = [...orders].filter((o) => !o.gone && markets.has(o.market));
    const chosen: number[] = [];
    const coming = new Map<number, bigint>();
    for (const [token, need] of needs) {
        const have = BigInt(balances.get(token) ?? "0") + (coming.get(token) ?? 0n);
        if (need !== null && need <= have) continue;
        let short = need === null ? null : need - have;
        const paying = all
            .filter((o) => !chosen.includes(o.id))
            .map((o) => [pays(o, markets.get(o.market)!).reduce((sum, [t, amount]) => (t === token ? sum + amount : sum), 0n), o] as const)
            .filter(([amount]) => amount > 0n)
            .sort(([a, x], [b, y]) => (a === b ? x.id - y.id : a > b ? -1 : 1));
        for (const [amount, o] of paying) {
            if (chosen.length >= MOST_CLAIMS || short === 0n) break;
            chosen.push(o.id);
            for (const [t, paid] of pays(o, markets.get(o.market)!)) coming.set(t, (coming.get(t) ?? 0n) + paid);
            if (short !== null) short = short > amount ? short - amount : 0n;
        }
    }
    return chosen;
};

/** Whether a refusal may be of a claim or a cancel made from a view of the orders that was a moment old. */
export const staleRefusal = (text: string): boolean => text.includes("nothing done") || text.includes("no order");

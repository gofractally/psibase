// A TAKE, in whole numbers: what an order trades now against the pool and
// the levels, each where it is better (exchange-design.md 1G.3; the form of
// build/actions.md rule 9). The dummy hooks answer `quote` with it and apply
// it; the page itself never calls it.
//
// A buy alternates pool legs and ask levels upward. A pool leg is priced
// from the product the pool keeps and ends where the next level takes over
// (the hand-over, on that product) or at the limit (on the reserves as they
// then stand), whichever comes first. A level is taken
// only if its price is within the limit. After `maxLevels` levels the take
// stops and the rest is returned. Every part pays its own fee, in the token
// paid: the part `feePpm` of what is handed over for it. Roundings are in
// the pool's favour.
//
// A bid taken WHOLE is paid the base its whole quote buys: the seller hands
// over that quote at the level's price rounded UP and gets all of it. A
// seller with less gets his base's price rounded down.
import type { Level, Pair, Ppm, Quantity, Ratio, Side } from "../hooks";
import { buyCost, buyRoom, fee, largest, sellLastRoom, sellProceeds, sellRoom } from "./pool";
import { baseCeil, baseFloor, compare, gridRatio, quoteCeil, quoteFloor } from "./price";

export type Taken = {
    /** Base traded, and the quote paid (a buy) or received (a sell) for it, before the fee. */
    base: Quantity;
    quote: Quantity;
    /** In the token paid: quote for a buy, base for a sell. */
    fee: Quantity;
    /** Of `base`, what the pool traded. */
    pool_base: Quantity;
    levels: number;
    /** Base not traded. */
    left: Quantity;
    /** Why it ended: all traded; the limit; the level limit; nothing more is offered. */
    ended: "filled" | "limit" | "levels" | "empty";
    /** The pool's reserves and the levels of the side taken, afterwards. The fee is not in the reserves: it is kept beside them. */
    pool: Pair;
    book: Level[];
};
export type TakenOf<L extends Level> = Omit<Taken, "book"> & { book: L[] };
/** A pool as a take needs it: its reserves and the product it keeps (`k`: set when it was made and by each entry and exit, never by a trade). */
export type Kept = Pair & { k: Quantity };

const min = (a: bigint, b: bigint): bigint => (a < b ? a : b);

/** `side` is the taker's; `book` the levels it takes, best first (asks for a buy). `limit` null: no price bound. */
export function take<L extends Level>(pool: Kept, book: L[], side: Side, want: Quantity, limit: Ratio | null, maxLevels: number, feePpm: Ppm): TakenOf<L> {
    const buy = side === "BUY", K = pool.k; // prettier-ignore
    let X = pool.base, Y = pool.quote, left = want, base = 0n, quote = 0n, paid = 0n, poolBase = 0n, levels = 0; // prettier-ignore
    let ended: Taken["ended"] = "filled";
    const after = book.map((l) => ({ ...l }));
    let i = 0;
    /** `ahead`: the price of the level that takes over, if one is within the limit. */
    const poolLeg = (ahead: Ratio | null) => {
        if (X <= 0n || Y <= 0n || left <= 0n) return;
        // the pool's last atom of either token is not traded: a buy leaves one of the base, a sale ends at the last of the quote
        let top = buy ? min(left, X - 1n) : min(left, sellLastRoom(X, Y, K));
        if (ahead) top = min(top, buy ? buyRoom(X, K, ahead) : sellRoom(X, Y, K, ahead));
        const pays = (dx: bigint) => buyCost(X, Y, K, dx), gets = (dx: bigint) => sellProceeds(X, Y, K, dx); // prettier-ignore
        // the taker's own worst price holds the pool as its reserves then stand
        const ok = (dx: bigint): boolean =>
            !limit || dx === 0n || (buy ? (Y + pays(dx)) * limit.base <= (X - dx) * limit.quote : (Y - gets(dx)) * limit.base >= (X + dx) * limit.quote);
        const dx = largest(top, ok);
        if (dx <= 0n) return;
        const dy = buy ? pays(dx) : gets(dx);
        // (a leg that would pay nothing is not made)
        if (dy <= 0n) return;
        X += buy ? -dx : dx;
        Y += buy ? dy : -dy;
        left -= dx; base += dx; quote += dy; poolBase += dx; paid += fee(buy ? dy : dx, feePpm); // prettier-ignore
    };
    for (;;) {
        while (i < after.length && after[i].remaining <= 0n) i++;
        const level = i < after.length ? after[i] : null;
        const at = level ? gridRatio(level.price) : null;
        const levelWithin = !!at && (!limit || (buy ? compare(at, limit) <= 0 : compare(at, limit) >= 0));
        poolLeg(levelWithin ? at : null);
        if (left <= 0n) break;
        if (!level || !levelWithin) { ended = level || limit ? "limit" : "empty"; break; } // prettier-ignore
        if (levels >= maxLevels) { ended = "levels"; break; } // prettier-ignore
        // the level, at its own price
        // what takes it whole: all an ask offers; for a bid, the base that buys all its quote (rounded up)
        const all = buy ? level.remaining : baseCeil(level.remaining, level.price);
        const whole = left >= all;
        const d = whole ? all : left;
        if (d > 0n) {
            const q = buy ? quoteCeil(d, level.price) : whole ? level.remaining : quoteFloor(d, level.price);
            level.remaining -= buy ? d : q;
            left -= d; base += d; quote += q; paid += fee(buy ? q : d, feePpm); // prettier-ignore
        }
        // (a bid left unable to buy one atom is closed: what is left of it goes back to its makers)
        if (whole || (!buy && baseFloor(level.remaining, level.price) <= 0n)) level.remaining = 0n;
        levels++;
    }
    return { base, quote, fee: paid, pool_base: poolBase, levels, left, ended: left <= 0n ? "filled" : ended, pool: { base: X, quote: Y }, book: after.filter((l) => l.remaining > 0n) };
}

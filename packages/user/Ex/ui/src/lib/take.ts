// A TAKE, in whole numbers: what an order trades now against the pool and
// the levels, each where it is better (exchange-design.md 1G.3; the form of
// build/actions.md rule 9). The dummy hooks answer `quote` with it and apply
// it; the page itself never calls it.
//
// A buy alternates pool legs and ask levels upward. A pool leg ends at the
// next level's price or at the limit, whichever comes first: it is the
// largest whole amount after which the pool is not past that bound. A level
// is taken only if its price is within the limit. After `maxLevels` levels
// the take stops and the rest is returned. The fee is on top, in the token
// paid. Roundings are in the pool's favour.
import type { Level, Pair, Ppm, Quantity, Ratio, Side } from "../hooks";
import { fee, largest } from "./pool";
import { baseFloor, compare, gridRatio, quoteCeil, quoteFloor } from "./price";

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

const min = (a: bigint, b: bigint): bigint => (a < b ? a : b);
const ceilDiv = (a: bigint, b: bigint): bigint => (a + b - 1n) / b;

/** `side` is the taker's; `book` the levels it takes, best first (asks for a buy). `limit` null: no price bound. */
export function take<L extends Level>(pool: Pair, book: L[], side: Side, want: Quantity, limit: Ratio | null, maxLevels: number, feePpm: Ppm): TakenOf<L> {
    const buy = side === "BUY";
    let X = pool.base, Y = pool.quote, left = want, base = 0n, quote = 0n, poolBase = 0n, levels = 0; // prettier-ignore
    let ended: Taken["ended"] = "filled";
    const after = book.map((l) => ({ ...l }));
    let i = 0;
    const poolLeg = (bound: Ratio | null) => {
        if (X <= 0n || Y <= 0n || left <= 0n) return;
        const top = buy ? min(left, X - 1n) : left;
        const pays = (dx: bigint) => ceilDiv(Y * dx, X - dx), gets = (dx: bigint) => (Y * dx) / (X + dx); // prettier-ignore
        const ok = (dx: bigint): boolean =>
            !bound || dx === 0n || (buy ? (Y + pays(dx)) * bound.base <= (X - dx) * bound.quote : (Y - gets(dx)) * bound.base >= (X + dx) * bound.quote);
        const dx = largest(top, ok);
        if (dx <= 0n) return;
        const dy = buy ? pays(dx) : gets(dx);
        X += buy ? -dx : dx;
        Y += buy ? dy : -dy;
        left -= dx; base += dx; quote += dy; poolBase += dx; // prettier-ignore
    };
    for (;;) {
        while (i < after.length && after[i].remaining <= 0n) i++;
        const level = i < after.length ? after[i] : null;
        const at = level ? gridRatio(level.price) : null;
        const levelWithin = !!at && (!limit || (buy ? compare(at, limit) <= 0 : compare(at, limit) >= 0));
        poolLeg(levelWithin ? at : limit);
        if (left <= 0n) break;
        if (!level || !levelWithin) { ended = level || limit ? "limit" : "empty"; break; } // prettier-ignore
        if (levels >= maxLevels) { ended = "levels"; break; } // prettier-ignore
        // the level, at its own price
        const has = buy ? level.remaining : baseFloor(level.remaining, level.price);
        const d = min(left, has);
        if (d > 0n) {
            const q = buy ? quoteCeil(d, level.price) : quoteFloor(d, level.price);
            level.remaining -= buy ? d : min(q, level.remaining);
            left -= d; base += d; quote += q; // prettier-ignore
        }
        if (d >= has) level.remaining = 0n;
        levels++;
    }
    const paid = fee(buy ? quote : base, feePpm);
    return { base, quote, fee: paid, pool_base: poolBase, levels, left, ended: left <= 0n ? "filled" : ended, pool: { base: X, quote: Y }, book: after.filter((l) => l.remaining > 0n) };
}

// AN ANSWER OF THE PLUGIN'S IN THE PAGE'S SHAPES (hooks.ts): the schema's own names in snake_case, 64-bit amounts
// and keys as bigint, a printed price as the exact fraction it is. Nothing of the plugin is opened here.
import type { Ratio } from "../hooks";

const snake = (name: string) => name.replace(/[A-Z]/g, (c) => "_" + c.toLowerCase());

/** The fields that are 64-bit amounts or keys wherever they are numbers (hooks.ts: `Quantity`, `Seq`, `TradeSeq`, `OrderId`). */
const WIDE = new Set([
    "base", "quote", "fee_base", "fee_quote", "shares", "remaining", "claimable", "amount", "at_least", "wallet", "spot", "in_orders", "fee", "at_most",
    "rests", "returned", "minimum", "least_take", "seq", "order", "size_quote", "borrowed", "lendable",
    // (margin: what is owed, the collateral, the interest, a refusal's figures, what an order or a move would do)
    "collateral", "interest_day", "cost", "min_borrow", "cancel_repays", "claim_repays", "surcharge", "more", "most", "most_borrow", "least", "least_order",
    "uses", "borrows", "repays", "owes_after", "collateral_after", "interest_day_after", "repaid", "interest",
]); // prettier-ignore
/** The fields that are printed prices (lists 13, 14: `Px { m x }`), which the page's contract has as exact fractions. */
const PRINTED = new Set(["last", "prev_close", "open", "high", "low", "close"]);

/** A printed price, m * 2^x quote atoms per base atom, as the exact fraction it is. */
export const pxRatio = (px: { m: number; x: number }): Ratio =>
    px.x >= 0 ? { quote: BigInt(px.m) << BigInt(px.x), base: 1n } : { quote: BigInt(px.m), base: 1n << BigInt(-px.x) };

/** An answer's data in the page's shapes. `ids`: the object's `id` is a 64-bit key too (an order's). */
export const shape = (value: unknown, ids = false): unknown => {
    if (Array.isArray(value)) return value.map((item) => shape(item, ids));
    if (value === null || typeof value !== "object") return value;
    const out: Record<string, unknown> = {};
    for (const [name, field] of Object.entries(value)) {
        const key = snake(name);
        const number = typeof field === "number" || typeof field === "string";
        if (PRINTED.has(key) && field !== null && typeof field === "object" && "m" in field) out[key] = pxRatio(field as { m: number; x: number });
        else if (number && (WIDE.has(key) || (ids && key === "id"))) out[key] = BigInt(field as number | string);
        else out[key] = shape(field, false);
    }
    return out;
};

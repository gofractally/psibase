// A line of the account's history as a table shows it: what happened,
// at what price, what was paid and what was received. From the entry
// alone (A10 of the standard says what each kind carries):
// - deposit, withdraw: `token` and `amount`;
// - place: the amount in the field of its asset (a buy order offers the
//   quote token, a sell order the base);
// - cancel, and an order's proceeds paid: what was paid in base and in
//   quote for that order (note 3 to Amendment 15, point 67: what the
//   action paid for it; an order the exchange had already settled in the
//   same action is cancelled all the same);
// - take: base, quote (without the fee), fee (in the asset PAID, on top:
//   Amendment 16, R7), and the order that rests or 0;
// - create, join, leave: base and quote paid or received.
//
// A TAKE'S SIDE (Amendment 17, U1; SPEC-PROBLEMS P21, answered): the
// entry's KIND says it: 8 = a take that BOUGHT base, 9 = a take that
// SOLD base. A build from before the amendment writes 8 for every take,
// and nothing in its answers tells it from one with the amendment until
// it sends a 9. So: kind 9 is a sell, always. Kind 8 is a buy where the
// service is known to send 9 (`sendsNine`: this page has seen one from
// it). Otherwise kind 8 is read by the fee, which is a thousandth of what
// was PAID, rounded up leg by leg (of the quote for a buy, of the base for
// a sell); where the fee fits both, the line says "Traded" and names both
// amounts without a direction.
import type { Activity } from "./plugin";

/** The most legs of one take: each leg's fee is rounded up on its own. */
const LEGS = 32n;

const feeOf = (fee: bigint, paid: bigint): boolean => paid > 0n && fee * 1000000n >= paid * 1000n && fee <= (paid * 1000n + 999999n) / 1000000n + LEGS;

/** The two kinds of a take (Amendment 17, U1). */
export const TAKE_BOUGHT = 8;
export const TAKE_SOLD = 9;
export const isTake = (kind: number): boolean => kind === TAKE_BOUGHT || kind === TAKE_SOLD;

/** 0: a buy; 1: a sell; null: the entry does not tell (a kind 8 of a build that may be from before the amendment, with a fee that fits both). */
export const takeSide = (a: Pick<Activity, "base" | "quote" | "fee"> & { kind?: number }, sendsNine = false): 0 | 1 | null => {
    if (a.kind === TAKE_SOLD) return 1;
    if (a.kind === TAKE_BOUGHT && sendsNine) return 0;
    const [base, quote, fee] = [BigInt(a.base), BigInt(a.quote), BigInt(a.fee)];
    const [buy, sell] = [feeOf(fee, quote), feeOf(fee, base)];
    return buy === sell ? null : buy ? 0 : 1;
};

/** An amount of the base or the quote token of the entry's market, or of the entry's own token. */
export type Part = { atoms: string; of: "base" | "quote" | "token"; note?: string };

export type Line = {
    what: string;
    /** For a take: quote and base atoms, the price being their ratio; null: no price in the entry. */
    price: { quote: string; base: string } | null;
    paid: Part[];
    received: Part[];
};

const parts = (a: Activity, note?: (of: "base" | "quote") => string | undefined): Part[] => {
    const out: Part[] = [];
    if (a.base !== "0") out.push({ atoms: a.base, of: "base", note: note?.("base") });
    if (a.quote !== "0") out.push({ atoms: a.quote, of: "quote", note: note?.("quote") });
    return out;
};

export const lineOf = (a: Activity, sendsNine = false): Line => {
    switch (a.kind) {
        case 0:
            return { what: "Deposit", price: null, paid: [], received: [{ atoms: a.amount, of: "token" }] };
        case 1:
            return { what: "Withdrawal", price: null, paid: [{ atoms: a.amount, of: "token" }], received: [] };
        case 2:
            return { what: "Market opened", price: null, paid: parts(a), received: [] };
        case 3:
            return { what: "Joined the pool", price: null, paid: parts(a), received: [] };
        case 4:
            return { what: "Left the pool", price: null, paid: [], received: parts(a) };
        case 5:
            return { what: a.base !== "0" ? "Sell order placed" : "Buy order placed", price: null, paid: parts(a, () => "set aside"), received: [] };
        case 6:
            return { what: "Order cancelled", price: null, paid: [], received: parts(a) };
        case 7:
            return { what: "Paid from an order", price: null, paid: [], received: parts(a) };
        case TAKE_BOUGHT:
        case TAKE_SOLD: {
            // (A take that traded nothing and left an order: which order, where the kind says.)
            if (a.base === "0") return { what: a.kind === TAKE_SOLD ? "Sell order placed" : sendsNine ? "Buy order placed" : "Order placed", price: null, paid: [], received: [] };
            const side = takeSide(a, sendsNine);
            const price = { quote: a.quote, base: a.base };
            const fee = (of: "base" | "quote"): Part[] => (a.fee !== "0" ? [{ atoms: a.fee, of, note: "fee" }] : []);
            if (side === 0) return { what: a.order ? "Bought, the rest waits" : "Bought", price, paid: [{ atoms: a.quote, of: "quote" }, ...fee("quote")], received: [{ atoms: a.base, of: "base" }] };
            if (side === 1) return { what: a.order ? "Sold, the rest waits" : "Sold", price, paid: [{ atoms: a.base, of: "base" }, ...fee("base")], received: [{ atoms: a.quote, of: "quote" }] };
            return { what: "Traded", price, paid: [], received: parts(a) };
        }
    }
    return { what: "—", price: null, paid: [], received: [] };
};

/** Entries of several lists as one, newest first: by block where both have one, else by time; those with neither keep their place at the end. */
export const merged = (lists: Activity[][]): Activity[] => {
    const all = lists.flat().map((a, at) => ({ a, at }));
    const key = (a: Activity) => (a.block ? a.block : 0);
    all.sort((x, y) => (key(y.a) !== key(x.a) && key(x.a) !== 0 && key(y.a) !== 0 ? key(y.a) - key(x.a) : y.a.time !== x.a.time ? y.a.time - x.a.time : x.at - y.at));
    return all.map((x) => x.a);
};

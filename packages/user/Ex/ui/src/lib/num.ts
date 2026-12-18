// THE EDGE between amounts (whole numbers of a token's smallest unit) and
// what a person reads and types. Nothing else in the page turns an amount
// into text or text into an amount.
import type { Pair, Price, Quantity, Ratio } from "../hooks";

export const pow10 = (n: number): bigint => 10n ** BigInt(n);

/** What was typed becomes a number as it is typed: digits and one point, at most `decimals` after it. Nothing to fix by hand. */
export function clean(text: string, decimals: number): string {
    let s = text.replace(/,/g, "").replace(/[^0-9.]/g, "");
    const i = s.indexOf(".");
    if (i >= 0) s = s.slice(0, i + 1) + s.slice(i + 1).replace(/\./g, "").slice(0, decimals);
    if (s.startsWith(".")) s = "0" + s;
    s = s.replace(/^0+(?=\d)/, "");
    return decimals === 0 ? s.replace(".", "") : s;
}

/** Typed text (already clean) as atoms; digits past the token's precision are dropped. */
export function parseAmount(text: string, precision: number): Quantity {
    const s = clean(text, precision);
    if (!s) return 0n;
    const [whole, part = ""] = s.split(".");
    return BigInt(whole || "0") * pow10(precision) + BigInt(part.padEnd(precision, "0") || "0");
}

/** Atoms as plain text for a field: no grouping, no trailing zeros, at most `decimals` places (cut, never rounded up). */
export function fieldText(atoms: Quantity, precision: number, decimals = precision): string {
    if (atoms <= 0n) return "";
    const unit = pow10(precision);
    const part = (atoms % unit).toString().padStart(precision, "0").slice(0, decimals).replace(/0+$/, "");
    return (atoms / unit).toString() + (part ? "." + part : "");
}

export const units = (atoms: Quantity, precision: number): number => Number(atoms) / 10 ** precision;

/** A number with exactly `d` places, grouped. */
export const fixed = (v: number, d: number): string => v.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d });
/** A number with at most `d` places, grouped, trailing zeros dropped. */
export const trim = (v: number, d = 4): string => {
    const s = fixed(v, d);
    return s.includes(".") ? s.replace(/0+$/, "").replace(/\.$/, "") : s;
};
/**
 * An amount for reading: grouped, at most `d` places (rounded half up), trailing zeros dropped. EXACT, whatever its
 * size: whole-number arithmetic. (An amount is 64 bits; a number holds 53, and a balance read through one loses its
 * smallest units past 9,007,199,254,740,992 of them.)
 */
export const amount = (atoms: Quantity, precision: number, d = 4): string => {
    const places = Math.max(0, Math.min(d, precision)), cut = pow10(precision - places), unit = pow10(places); // prettier-ignore
    const size = atoms < 0n ? -atoms : atoms, v = (size + cut / 2n) / cut; // prettier-ignore
    const whole = (v / unit).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    const part = places ? (v % unit).toString().padStart(places, "0").replace(/0+$/, "") : "";
    return (atoms < 0n && v > 0n ? "-" : "") + whole + (part ? "." + part : "");
};

/** Quote atoms per base atom, as quote UNITS per base UNIT. */
export const priceScale = (basePrecision: number, quotePrecision: number): number => 10 ** quotePrecision / 10 ** basePrecision;
export const gridNumber = (p: Price, basePrecision: number, quotePrecision: number): number => (p.m * 2 ** p.x) / priceScale(basePrecision, quotePrecision);
export const ratioNumber = (r: Ratio | Pair, basePrecision: number, quotePrecision: number): number =>
    r.base > 0n ? Number(r.quote) / Number(r.base) / priceScale(basePrecision, quotePrecision) : 0;

/** Places a price is read with: fewer for a dear token. */
export const priceDecimals = (price: number): number => (price >= 100 ? 2 : price >= 1 ? 3 : 5);
export const pct = (ppm: number): string => (ppm / 1e4).toFixed(2) + "%";

export const clock = (t: number): string => new Date(t * 1000).toISOString().slice(11, 19);
export const stamp = (t: number): string => new Date(t * 1000).toISOString().slice(0, 16).replace("T", " ");
export const shortStamp = (t: number): string => stamp(t).slice(5);
export const inTime = (s: number): string =>
    s < 90 ? "in " + Math.max(0, Math.round(s)) + " s" : s < 5400 ? "in " + Math.round(s / 60) + " min" : s < 129600 ? "in " + Math.round(s / 3600) + " h" : "in " + Math.round(s / 86400) + " d";

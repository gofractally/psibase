// THE EDGE between amounts (whole numbers of a token's smallest unit) and
// what a person reads and types. Nothing else in the page turns an amount
// into text or text into an amount.
import type { Pair, Price, Quantity, Ratio } from "../hooks";

export const pow10 = (n: number): bigint => 10n ** BigInt(n);

/** What was typed becomes a number as it is typed: digits and one point, at most `decimals` after it. Nothing to fix by hand. */
export function clean(text: string, decimals: number): string {
    return cleanAt(text, decimals, 0)[0];
}
/**
 * `clean`, and where a caret that stood at `caret` in `text` stands in what it leaves: after as many of the figure's
 * own characters (digits, the point) as stood before it. What is taken out before the caret takes it along; the 0 put
 * before a leading point pushes it on.
 */
export function cleanAt(text: string, decimals: number, caret: number): [string, number] {
    const own = (t: string) => t.replace(/[^0-9.]/g, "");
    let s = own(text), at = own(text.slice(0, caret)).length; // prettier-ignore
    const i = s.indexOf(".");
    if (i >= 0) {
        // (one point: a later one goes; then the places past `decimals`)
        const later = (s.slice(i + 1, Math.max(at, i + 1)).match(/\./g) ?? []).length;
        s = s.slice(0, i + 1) + s.slice(i + 1).replace(/\./g, "").slice(0, decimals);
        at = Math.min(at - later, s.length);
    }
    if (s.startsWith(".")) { s = "0" + s; at++; } // prettier-ignore
    const zeros = (/^0+(?=\d)/.exec(s) ?? [""])[0].length;
    s = s.slice(zeros);
    at = Math.max(0, at - zeros);
    if (decimals === 0 && s.includes(".")) { if (s.indexOf(".") < at) at--; s = s.replace(".", ""); } // prettier-ignore
    return [s, at];
}
/** A figure as its field shows it while it is typed: the whole part grouped by three with ",", the point and the places as typed. */
export const grouped = (plain: string): string => {
    const dot = plain.indexOf("."), whole = dot < 0 ? plain : plain.slice(0, dot); // prettier-ignore
    return whole.replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (dot < 0 ? "" : plain.slice(dot));
};
/**
 * A KEY IN A FIGURE'S FIELD. `shown`: what the field showed, grouped; `raw` and `caret`: what it holds after the key
 * and where its caret then is; `deleted`: the key took something out, backward (Backspace) or forward (Delete).
 * Says the plain number the field now has (`clean`: to the unit's places), its grouped text, and where the caret
 * stands in that text: after the same digit as before, whatever commas came or went. A KEY THAT TOOK OUT ONLY A COMMA
 * TAKES THE DIGIT BESIDE IT: the one before it going backward, the one after it going forward. Wide digits (an input
 * method's, a paste's) are the digits they say.
 */
export function typedFigure(shown: string, raw: string, caret: number, decimals: number, deleted: "back" | "forward" | null): { plain: string; text: string; caret: number } {
    const own = (t: string) => t.replace(/[^0-9.]/g, "");
    let left = raw.slice(0, caret).normalize("NFKC"), right = raw.slice(caret).normalize("NFKC"); // prettier-ignore
    if (deleted && raw.length < shown.length && own(left + right) === own(shown)) {
        if (deleted === "back") left = left.replace(/[0-9.]([^0-9.]*)$/, "$1");
        else right = right.replace(/^([^0-9.]*)[0-9.]/, "$1");
    }
    const [plain, at] = cleanAt(left + right, decimals, left.length);
    const text = grouped(plain);
    // (the caret: after `at` of the figure's own characters, with the commas that stand before them)
    let seen = 0, to = 0; // prettier-ignore
    while (to < text.length && seen < at) if (text[to++] !== ",") seen++;
    return { plain, text, caret: to };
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

/**
 * AN ORDER'S TOTAL AS ITS FIELD WRITES IT (plain text, as `fieldText`): with the places it needs. At least `least`
 * (the places a total of this market is read with), and as many more as leave four digits that say something, never
 * more than the token has: A TOTAL THAT IS NOT NOUGHT NEVER READS 0 (0.0002 of a token of eight places, at a price
 * read with three, is "0.0002" and not "0"). CUT, NEVER ROUNDED UP: the field never says more than is there. EXACT:
 * whole-number arithmetic.
 */
export const totalText = (atoms: Quantity, precision: number, least: number): string => {
    if (atoms <= 0n) return "";
    // (its first digit is 10^(digits - 1) atoms: 10^(digits - 1 - precision) of the token, as `atMost` counts)
    const saying = 3 - (atoms.toString().length - 1 - precision);
    return fieldText(atoms, precision, Math.max(0, Math.min(precision, Math.max(least, saying))));
};
/** A number as the decimal a person typed, or the page wrote, for it: its fifteen digits as one whole number, and how many of them stand after the point. (A number holds fifteen digits of a decimal exactly.) */
const decimalOf = (value: number): [bigint, number] => {
    const [digits, power] = value.toExponential(14).split("e");
    return [BigInt(digits.replace(".", "")), 14 - Number(power)];
};
/**
 * The same of a total the page works out (a limit order's: the amount at its price): THE PRODUCT OF THE TWO FIGURES
 * AS THEY ARE WRITTEN, exact (each number is taken as the decimal it stands for, and the two are multiplied as whole
 * numbers: 0.57 at 100 is 57, and not the 56.99999999999999 a machine's product of them is), CUT at the token's
 * smallest unit, never brought up to the nearest, and then written as above. Nought, or no number: nothing.
 */
export const totalOf = (amount: number, price: number, precision: number, least: number): string => {
    if (!(amount > 0 && price > 0 && isFinite(amount) && isFinite(price))) return "";
    // (a product of figures with `ap` and `pp` places has `ap + pp`: all but the token's own are cut off)
    const [a, ap] = decimalOf(amount), [p, pp] = decimalOf(price), over = ap + pp - precision; // prettier-ignore
    return totalText(over >= 0 ? (a * p) / 10n ** BigInt(over) : a * p * 10n ** BigInt(-over), precision, least);
};

export const units = (atoms: Quantity, precision: number): number => Number(atoms) / 10 ** precision;

/** A number with exactly `d` places, grouped. */
export const fixed = (v: number, d: number): string => v.toLocaleString("en-US", { minimumFractionDigits: d, maximumFractionDigits: d });
/**
 * A PRICE THE PLUGIN WROTE (plain decimal text, exact: "100625", "63828.125", "0.00000749") as the page writes a
 * price: its whole part grouped, and at least `d` places. Its own places past `d` stay: where an order rests is said
 * exactly, never rounded by the page. Text that is no plain decimal is left as it is.
 */
export const priceText = (decimal: string, d: number): string => {
    const [whole, part = ""] = decimal.replace(/,/g, "").split(".");
    if (!/^\d+$/.test(whole) || !/^\d*$/.test(part)) return decimal;
    const places = part.padEnd(d, "0");
    return whole.replace(/\B(?=(\d{3})+$)/g, ",") + (places ? "." + places : "");
};
/** A number with at most `d` places, grouped, trailing zeros dropped. */
export const trim = (v: number, d = 4): string => {
    const s = fixed(v, d);
    return s.includes(".") ? s.replace(/0+$/, "").replace(/\.$/, "") : s;
};
/**
 * A figure that is WORKED OUT (a pool's size, what shares are worth, fees over a day), for reading: at least `least`
 * places and as many more as leave four digits that say something, never more than `most` (the places of the token
 * it is counted in). A fixed two places would make 0 of 0.0003 of a token that is worth much.
 */
export const about = (v: number, most: number, least = 0): string => {
    const size = Math.abs(v);
    return trim(v, Math.max(0, Math.min(most, Math.max(least, size > 0 && isFinite(size) ? 3 - Math.floor(Math.log10(size)) : 0))));
};
/**
 * THE MOST OF SOMETHING (the most an order can be, what there is to sell), for reading: the places `about` gives it
 * (four digits that say something, never more than its token has), CUT, NEVER ROUNDED UP. A person reads it as the
 * most and types what he reads: what he types is then not more than the most. EXACT: whole-number arithmetic.
 */
export const atMost = (atoms: Quantity, precision: number): string => {
    if (atoms <= 0n) return "0";
    // (its first digit is 10^(digits - 1) atoms: 10^(digits - 1 - precision) of the token)
    const places = Math.max(0, Math.min(precision, 3 - (atoms.toString().length - 1 - precision)));
    const unit = pow10(places), v = atoms / pow10(precision - places); // prettier-ignore
    const part = places ? (v % unit).toString().padStart(places, "0").replace(/0+$/, "") : "";
    return (v / unit).toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (part ? "." + part : "");
};
/**
 * An amount for reading: grouped, at most `d` places (rounded half up), trailing zeros dropped. EXACT, whatever its
 * size: whole-number arithmetic. (An amount is 64 bits; a number holds 53, and a balance read through one loses its
 * smallest units past 9,007,199,254,740,992 of them.)
 */
export const amount = (atoms: Quantity, precision: number, d = precision): string => {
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

/**
 * Places a price is read with: fewer for a dear token, and for a price far under 1 (a token of many places priced
 * in one that is worth much: 0.00001) as many as leave FOUR DIGITS THAT SAY SOMETHING: a grid price is told from the
 * next one by its fourth. Five places for every such price would make 0.00001 of them all.
 */
export const priceDecimals = (price: number): number => (price >= 100 ? 2 : price >= 1 ? 3 : price > 0 ? Math.min(18, Math.max(5, 3 - Math.floor(Math.log10(price)))) : 5);
/**
 * A MARKET'S PRICE AS ITS PRICE LINE WRITES IT: the price of its last trade (its pool's, where nothing traded yet),
 * with the places a price of that size is read with. THE ONE PLACE A PRICE OF A MARKET GETS ITS PLACES AND ITS
 * ROUNDING: `write` is how the market's line writes a price of it (`text`: the figure the strip shows), and whatever
 * is counted "at a price as written" (the amounts a second market of the same two tokens is proposed, at the pool's
 * price) is counted from `scale`: that same text as a whole number of its last place (`decimals`). `pool`, `last`:
 * the two prices as numbers; `pool` is 0 where the pool holds nothing.
 */
export function marketPrice(m: { pool: Pair; last: Ratio | null; base: { precision: number }; quote: { precision: number } }): {
    pool: number; last: number; decimals: number; text: string; write: (price: number) => string; scale: (price: number) => bigint;
} {
    const pool = ratioNumber(m.pool, m.base.precision, m.quote.precision);
    const last = m.last ? ratioNumber(m.last, m.base.precision, m.quote.precision) : pool;
    const decimals = priceDecimals(last || pool), write = (price: number) => fixed(price, decimals); // prettier-ignore
    return { pool, last, decimals, text: write(last), write, scale: (price) => BigInt(write(price).replace(/\D/g, "") || "0") };
} // prettier-ignore
export const pct = (ppm: number): string => (ppm / 1e4).toFixed(2) + "%";
/**
 * A SHARE OF WHAT A LOAN HAS WON OR LOST, for reading: the plugin's millionths (the size, and whether it is a loss) as
 * hundredths of a percent, ROUNDED TO THE NEAREST, a half away from nothing: 65,690 lost reads "−6.57%", 65,650 won
 * "+6.57%", 65,649 won "+6.56%", and 50 lost "−0.01%". A SHARE THAT ROUNDS TO NOTHING HAS NO SIGN ("0.00%", never
 * "−0.00%"), and `nothing` says so: its place then writes it in no colour of a gain or of a loss. EXACT: whole-number
 * arithmetic. (A margin level, and every figure with a safe side, is cut and not rounded: not this one.)
 */
export const share = (ppm: number, loss: boolean): { says: string; nothing: boolean } => {
    const hundredths = Math.floor((ppm + 50) / 100), nothing = hundredths === 0; // prettier-ignore
    return { says: `${nothing ? "" : loss ? "−" : "+"}${Math.floor(hundredths / 100)}.${String(hundredths % 100).padStart(2, "0")}%`, nothing };
};

// TIMES ARE THE PERSON'S OWN: every time shown is in the device's time zone and written the device's way (a day as
// "Dec 19", an hour as "2:03 PM" or "14:03", whichever the device says). No time on the page is in another zone, and
// none names a zone. (`t`: seconds since 1970, as everywhere in hooks.ts.)
const written = (options: Intl.DateTimeFormatOptions) => {
    let made: Intl.DateTimeFormat | null = null;
    return (t: number): string => (made ??= new Intl.DateTimeFormat(undefined, options)).format(new Date(t * 1000));
};
/** A time of day with its seconds (the tape). */
export const clock = written({ hour: "numeric", minute: "2-digit", second: "2-digit" });
/** A time of day (a chart's axis). */
export const timeText = written({ hour: "numeric", minute: "2-digit" });
/** A day (a chart's axis). */
export const dayText = written({ month: "short", day: "numeric" });
const dateText = written({ year: "numeric", month: "short", day: "numeric" });
/**
 * A day and a time of day (a row). The two are the device's; they are joined HERE, by a comma: a device that joins
 * them with a word of its own ("Dec 19 at 2:03 PM") would make "cancels at Dec 19 at 2:03 PM" of a row's words.
 */
export const shortStamp = (t: number): string => `${dayText(t)}, ${timeText(t)}`;
/** The same with its year. */
export const stamp = (t: number): string => `${dateText(t)}, ${timeText(t)}`;

// A TIME THAT IS TYPED is the device's time too, in the field's own form: YYYY-MM-DD HH:MM (digits; the marks are put
// in as they are typed, form.tsx `dateTyped`).
const two = (v: number) => String(v).padStart(2, "0");
/** A time as the field has it. */
export const typedStamp = (t: number): string => {
    const d = new Date(t * 1000);
    return `${String(d.getFullYear()).padStart(4, "0")}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}`;
};
/** The time a field's text names, in seconds; null: it is not a whole time (yet). */
export const typedTime = (text: string): number | null => {
    const m = /^(\d{4})-(\d\d)-(\d\d) (\d\d):(\d\d)$/.exec(text);
    if (!m) return null;
    const [y, mo, d, h, mi] = m.slice(1).map(Number);
    const t = new Date(y, mo - 1, d, h, mi).getTime();
    return isNaN(t) ? null : Math.floor(t / 1000);
};
export const inTime = (s: number): string =>
    s < 90 ? "in " + Math.max(0, Math.round(s)) + " s" : s < 5400 ? "in " + Math.round(s / 60) + " min" : s < 129600 ? "in " + Math.round(s / 3600) + " h" : "in " + Math.round(s / 86400) + " d";

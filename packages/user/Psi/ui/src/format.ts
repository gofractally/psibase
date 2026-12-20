// How the page says a figure and a time, and how it reads an amount a person
// typed. The same forms as psi's terminal view (../../cli-view/src/model.rs),
// so the two views read alike.

/**
 * An amount as its token writes it: every decimal place, the whole part in
 * groups of three. `units` is in the token's smallest unit.
 */
export const amount = (units: bigint, places: number): string => {
    const digits = units.toString().padStart(places + 1, "0");
    const whole = digits.slice(0, digits.length - places).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
    return places > 0 ? `${whole}.${digits.slice(digits.length - places)}` : whole;
};

/** The most a 64-bit amount can be. */
const U64_MAX = (1n << 64n) - 1n;

/**
 * What a person typed as an amount of a token with `places` decimal places,
 * in the token's smallest unit. Null: not an amount of it (nothing, no
 * digit, a second point, more places than the token has, nothing at all, or
 * more than can be counted).
 */
export const typedAmount = (text: string, places: number): bigint | null => {
    const [whole, part = "", ...rest] = text.split(".");
    if (rest.length > 0 || (whole === "" && part === "") || part.length > places || !/^\d*$/.test(whole + part)) return null;
    const units = BigInt((whole || "0") + part.padEnd(places, "0"));
    return units > 0n && units <= U64_MAX ? units : null;
};

/**
 * A part's share of a whole, to a tenth of a percent, rounded down: `98.5%`.
 * A part that is something and under a tenth says so; "none" where the whole
 * is nothing.
 */
export const share = (part: bigint, whole: bigint): string => {
    if (whole <= 0n) return "none";
    const tenths = (part * 1000n) / whole;
    return part > 0n && tenths === 0n ? "<0.1%" : `${amount(tenths, 1)}%`;
};

/** A large amount in a few characters, for a figure read at a glance: `1.00B`, `987.4M`, else the whole part in threes. */
export const short = (units: bigint, places: number): string => {
    const whole = units / 10n ** BigInt(places);
    if (whole >= 1_000_000_000n) return `${amount(whole / 10_000_000n, 2)}B`;
    if (whole >= 1_000_000n) return `${amount(whole / 100_000n, 1)}M`;
    return amount(whole, 0);
};

const two = (n: number) => String(n).padStart(2, "0");

/** A yield in hundredths of a percent, as a percentage: `13.23%`. */
export const percent = (hundredths: bigint): string => `${amount(hundredths, 2)}%`;

/**
 * A price as its token writes it. One the plugin says is something and under
 * the token's smallest unit (`tiny`) is said as less than that unit,
 * `<0.0001`: written as an amount it would read as nothing.
 */
export const priceOf = (units: bigint, places: number, tiny: boolean): string => (tiny ? `<${amount(1n, places)}` : amount(units, places));

/**
 * A yield a year. Where the plugin says its figure is the most it says
 * (`atLeast`), the bond earns at least that: `≥1,000,000.00%` beside other
 * figures, `at least 1,000,000.00%` in a sentence (`words`).
 */
export const yearlyOf = (hundredths: bigint, atLeast: boolean, words = false): string => `${atLeast ? (words ? "at least " : "≥") : ""}${percent(hundredths)}`;

/** A time as a date and the time of day, UTC: `2026-12-24 01:28`. */
export const when = (seconds: number | bigint): string => {
    const at = new Date(Number(seconds) * 1000);
    return `${at.getUTCFullYear()}-${two(at.getUTCMonth() + 1)}-${two(at.getUTCDate())} ${two(at.getUTCHours())}:${two(at.getUTCMinutes())}`;
};

/** A time as an axis says it: the day (`12-24`) where what it marks is a day or more apart, else the time of day (`01:28`). */
export const tickOf = (seconds: number | bigint, apart: number): string => (apart >= 86400 ? when(seconds).slice(5, 10) : when(seconds).slice(11));

/** The same along an axis that reaches further: the month (`2027-12`) where what it marks is four weeks or more apart. */
export const tickFar = (seconds: number | bigint, apart: number): string => (apart >= 28 * 86400 ? when(seconds).slice(0, 7) : tickOf(seconds, apart));

/** A value of an axis in a few characters: `500,000`, `1.5M`, `2B`. */
export const axisShort = (v: number): string => {
    const cut = (n: number) => Number(n.toPrecision(3));
    if (v >= 1e9) return `${cut(v / 1e9)}B`;
    if (v >= 1e6) return `${cut(v / 1e6)}M`;
    return cut(v).toLocaleString("en-US");
};

/** The same, the day alone: `2026-12-24`. */
export const dayOf = (seconds: number | bigint): string => when(seconds).slice(0, 10);
/** The day of a time; on a network whose period is shorter than a day, its minute. */
export const dayIn = (seconds: number | bigint, period: number): string => (period < 86400 ? `${when(seconds)} UTC` : dayOf(seconds));

/** How long it is from `now` until `then`, in its two largest parts. */
export const left = (now: number, then: number | bigint): string => {
    const s = Math.max(0, Number(then) - now);
    if (s === 0) return "now";
    if (s < 60) return `in ${s}s`;
    if (s < 3600) return `in ${Math.floor(s / 60)}m ${two(s % 60)}s`;
    if (s < 86400) return `in ${Math.floor(s / 3600)}h ${two(Math.floor((s % 3600) / 60))}m`;
    return `in ${Math.floor(s / 86400)}d ${Math.floor((s % 86400) / 3600)}h`;
};

/** A length of time in words, for the write-up: `10 minutes`, `29.53 days`. */
export const lengthOf = (seconds: number): string => {
    const said = (n: number, unit: string) => `${Number(n.toFixed(2))} ${unit}${Number(n.toFixed(2)) === 1 ? "" : "s"}`;
    if (seconds < 120) return said(seconds, "second");
    if (seconds < 7200) return said(seconds / 60, "minute");
    if (seconds < 172800) return said(seconds / 3600, "hour");
    return said(seconds / 86400, "day");
};

/** A term as it is said: `1 moon`, `12 moons`. */
export const moons = (term: number): string => (term === 1 ? "1 moon" : `${term} moons`);

/** A 64-bit amount as a call of the plugin carries it: a number where one holds it, its digits beyond. */
export const u64 = (units: bigint): number | string => (units <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(units) : units.toString());

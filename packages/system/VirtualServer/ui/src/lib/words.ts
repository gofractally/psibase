// The page's own words and figures: a day, disk on a chart's axis, a change
// over the range. Amounts and prices in sentences are the plugin's texts,
// shown as they are; what is here is only what a chart needs as numbers.
import { formatThousands } from "@shared/lib/format-number";

const MB = 1_000_000;

/** A figure the plugin wrote ("1,076.7300 PSI", "16.8200") as a number. */
export const num = (text: string | number): number => {
    const value = typeof text === "number" ? text : parseFloat(text.replace(/,/g, ""));
    return Number.isFinite(value) ? value : 0;
};

/** Disk in MB or GB, never bytes, as the plugin says it. */
export const diskText = (bytes: number): string => {
    if (bytes >= 1000 * MB) return `${formatThousands(bytes / (1000 * MB), 1, true)} GB`;
    if (bytes === 0 || bytes >= MB / 10) return `${(bytes / MB).toFixed(1)} MB`;
    // (Under a thousandth of a megabyte: to the last digit.)
    return `${(bytes / MB).toFixed(bytes < 1000 ? 6 : 3)} MB`;
};

/** A price with as many decimals as it needs to say something. */
export const priceText = (value: number): string => {
    const places = value === 0 || Math.abs(value) >= 1 ? 2 : Math.abs(value) >= 0.01 ? 4 : 6;
    return formatThousands(value, places, true);
};

/**
 * When a bar starts, of seconds since 1970 (UTC): "4 Dec" for a bar of a
 * day or more, "4 Dec 14:00" for a shorter one.
 */
export const barText = (time: number, seconds: number): string => {
    const at = new Date(time * 1000);
    const day = at.toLocaleDateString("en-GB", { day: "numeric", month: "short", timeZone: "UTC" });
    if (seconds >= 86_400) return day;
    return `${day} ${at.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit", timeZone: "UTC" })}`;
};

/** "4 Dec 2026, 12:00", of seconds since 1970; "" where the time is not known. */
export const whenText = (seconds: number | string): string => {
    const at = Number(seconds);
    if (!at) return "";
    return new Date(at * 1000).toLocaleString("en-GB", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
};

/** How a figure moved from the start of what is drawn to its end: "▲ 30% in 90 d". */
export const changeText = (first: number, last: number, days: number, label: string): string => {
    if (days < 2) return "";
    if (first === last) return `no change in ${label}`;
    if (first === 0) return `up from nothing in ${label}`;
    const percent = Math.round((Math.abs(last - first) / first) * 100);
    if (percent === 0) return `no change in ${label}`;
    return `${last > first ? "▲" : "▼"} ${formatThousands(percent, 0)}% in ${label}`;
};

/** Megabytes as typed ("64", "0.5") in bytes; null: not an amount of disk. */
export const bytesOf = (typed: string): number | null => {
    const text = typed.trim().replace(/,/g, "");
    if (!/^\d+(\.\d{0,6})?$|^\.\d{1,6}$/.test(text)) return null;
    const bytes = Math.round(parseFloat(text) * MB);
    return bytes > 0 && Number.isSafeInteger(bytes) ? bytes : null;
};

/** Why a call gave nothing, in the plugin's or the client's own words. */
export const why = (error: unknown): string => {
    const message = error instanceof Error ? error.message : String(error);
    return message || "That did not work, and the client did not say why.";
};

/** A whole number of a token's smallest units ("137500") as the service writes amounts: with `decimals` places ("13.7500"). */
export const written = (units: bigint, decimals: number): string => {
    const digits = units.toString().padStart(decimals + 1, "0");
    return decimals ? `${digits.slice(0, -decimals)}.${digits.slice(-decimals)}` : digits;
};

/** How many decimals an amount was written with ("13.7500": 4). */
export const decimalsOf = (text: string): number => {
    const at = text.indexOf(".");
    return at < 0 ? 0 : text.length - at - 1;
};

/** A count of smallest units as the plugin says it ("137500"); 0 where it is not one. */
export const unitsOf = (digits: string | number): bigint => {
    const text = String(digits);
    return /^\d+$/.test(text) ? BigInt(text) : 0n;
};

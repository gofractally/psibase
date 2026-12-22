// HOW A FIGURE OF THE DOCS IS WRITTEN: an amount of the example's two tokens, a price, a rate. The figures themselves
// are lib/example.ts's: nothing here knows one.
import { btc, usd } from "../lib/example";

/** A number with its thousands apart and a set count of places. */
export const num = (v: number, places = 2): string => v.toLocaleString("en-US", { minimumFractionDigits: places, maximumFractionDigits: places });
/** An amount of USD. The exchange counts it to four places; a page says the cents unless it needs more. */
export const usdText = (atoms: bigint, places = 2): string => num(usd(atoms), places) + " USD";
/** An amount of BTC, with no more places than it has. */
export const btcText = (atoms: bigint): string => btc(atoms).toLocaleString("en-US", { maximumFractionDigits: 8 }) + " BTC";
/** A price of the example's market: USD for 1 BTC. */
export const priceText = (v: number): string => num(v, 2);
/** A price of the book, or the step between two of them, exactly: with the places it has, never fewer than the cents. */
export const stepText = (v: number): string => v.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 4 });
/** A rate a year, from millionths. */
export const rateText = (ppm: number, places = 2): string => (ppm / 1e4).toFixed(places) + "%";
/** A margin level: how many times what is owed the collateral is worth. */
export const timesText = (v: number, places = 2): string => v.toFixed(places) + "x";

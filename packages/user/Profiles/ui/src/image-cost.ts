// WHAT A CHANGE OF ONE'S IMAGE COSTS, from what the person has and the prices of the moment. One reckoning for the
// page (what it shows beside each control, and which control it turns off) and for the dummy hooks (what a change
// takes): the page never shows a figure the hooks would not charge.
//
//   a picture       a first one: `picture`; once one was paid for, another: `pictureChange`. Taking it away: nothing.
//   no rim          `noRim`, once: after that the rim is the person's to put on and take off.
//   a name shown    `displayName` for each name that is not the account's; the account's own name: nothing.
//
// (Only the first two lines are said in the issue. That each new name shown is paid for again, and that the rim's
// removal is paid for once, are this mock's reading.)
import type { Amount, ImageMine, ImagePrices, Wanted } from "./image-hooks";

/** The name others see: the name the person gave, or the account's. */
export const nameShown = (account: string, displayName: string): string => displayName.trim() || account;

/** What each part of `wanted` costs, and all of it, in the token's smallest parts. */
export const costOf = (mine: ImageMine, prices: ImagePrices, wanted: Wanted) => {
    const picture = wanted.picture && wanted.picture !== mine.picture ? (mine.paid.picture ? prices.pictureChange.units : prices.picture.units) : 0;
    const noRim = !wanted.rim && !mine.paid.noRim ? prices.noRim.units : 0;
    const shown = nameShown(mine.account, wanted.displayName);
    const displayName = shown !== mine.account && shown !== nameShown(mine.account, mine.displayName) ? prices.displayName.units : 0;
    return { picture, noRim, displayName, total: picture + noRim + displayName };
};

/** Whether `wanted` is anything other than what the person has. */
export const differs = (mine: ImageMine, wanted: Wanted): boolean =>
    wanted.picture !== mine.picture || wanted.rim !== mine.rim || nameShown(mine.account, wanted.displayName) !== nameShown(mine.account, mine.displayName);

/**
 * What stands beside each control: the price, at this moment, of what the control is for. A picture after a first
 * one is `half` (of `full`); the rim's removal once paid for has no price (`null`).
 */
export const pricesNow = (mine: ImageMine, prices: ImagePrices): { picture: Amount; half: boolean; full: Amount; noRim: Amount | null; displayName: Amount } => ({
    picture: mine.paid.picture ? prices.pictureChange : prices.picture,
    half: mine.paid.picture,
    full: prices.picture,
    noRim: mine.paid.noRim ? null : prices.noRim,
    displayName: prices.displayName,
});

/** An amount as it is written: commas between the thousands, no noughts at the end. */
export const figure = (amount: { units: number; precision: number }): string => {
    const one = 10 ** amount.precision;
    const whole = Math.floor(amount.units / one);
    const rest = String(Math.round(amount.units - whole * one)).padStart(amount.precision, "0").replace(/0+$/, "");
    return `${whole.toLocaleString("en-US")}${rest ? `.${rest}` : ""}`;
};

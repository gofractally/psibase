import { z } from "zod";

// A TOKEN'S COIN (gofractally/psibase#2848), as the wallet's client plugin
// answers it (`coins`): what the token's ISSUER'S client plugin drew, kept
// by the wallet's plugin on this device. The page asks nobody: it shows
// what the plugin answers, and the plugin answers again when a coin comes.
//
// A DRAWING IS AN ISSUER'S, AND IS UNTRUSTED. The page shows it ONLY as an
// image (`coinSrc`: the `src` of an `<img>`), never as markup of its own:
// an SVG shown as an image runs no script and loads nothing from outside
// itself. The box it is drawn in is the page's own (components/coin.tsx),
// and what the token is, is said in the page's own text beside it: a coin
// may look like another token's.

/** The side that is the token's own picture, and the side that is its issuer's mark. */
export const FRONT = 0;
export const BACK = 1;
/** A coin as a list draws it, and as a press on it opens it. */
export const LIST = 0;
export const LARGE = 1;

/**
 * How long a coin that was turned shows its back before it turns to its
 * front by itself, in milliseconds. A matter of what is on screen only:
 * nothing is read, asked or kept because it passed.
 */
export const BACK_MS = 7000;

const zCoinHalf = z.object({
    token: z.number(),
    /** The token as it is called, where it is in the person's list; else empty. */
    label: z.string(),
    /** That token's coin; empty: the page draws its own plain half. */
    svg: z.string(),
});
export type CoinHalf = z.infer<typeof zCoinHalf>;

/** The plugin's `ShownCoin`: a drawing, or the halves of two other tokens' coins, or neither. */
export const zShownCoin = z.object({
    token: z.number(),
    svg: z.string(),
    halves: z.array(zCoinHalf),
});
export type ShownCoin = z.infer<typeof zShownCoin>;

/** Whether the issuer's plugin said anything of the coin: a drawing, or two halves. */
export const hasCoin = (coin: ShownCoin | undefined): coin is ShownCoin =>
    coin !== undefined && (coin.svg !== "" || coin.halves.length === 2);

/**
 * A DRAWING AS THE `src` OF AN IMAGE, and nothing else: the document's
 * bytes in base64 behind the type of an SVG image. It is never parsed,
 * set as markup or read by the page.
 */
export const coinSrc = (svg: string): string => {
    const bytes = new TextEncoder().encode(svg);
    let text = "";
    for (const byte of bytes) text += String.fromCharCode(byte);
    return `data:image/svg+xml;base64,${btoa(text)}`;
};

/** The colour of the page's own disc for a token: its number's, as every disc of the wallet's. */
export const discHue = (tokenId: number) => (tokenId * 137) % 360;

/** What the page's own plain half is lettered with: the first letter of the token's own name, else its number. */
export const halfLetter = (half: CoinHalf): string => {
    const own = half.label.split(".").pop() ?? "";
    return /^[a-z]/i.test(own) ? own.charAt(0) : String(half.token);
};

import { zIcon } from "./schemas";

import { z } from "zod";

// A TOKEN'S COIN (gofractally/psibase#2848), as the wallet's client plugin
// answers it (`coins`), made of WHAT IS REGISTERED WITH THE TOKEN SERVICE
// and of nothing else: the picture the token's issuer registered for it
// (the front), the words it registered for the rim, the issuer's own
// registered mark (the back), and, of a token its issuer says stands for
// two others, those two tokens' own pictures. Each picture is a file of
// the content store, which the plugin read, checked and keeps on this
// device. No issuer's code is run or asked to show a token. The page asks
// nobody: it shows what the plugin answers, and the plugin answers again
// when something of a coin was read.
//
// A PICTURE IS AN ISSUER'S, AND IS UNTRUSTED. The page shows a drawing
// ONLY as an image (`coinSrc`: the `src` of an `<img>`), never as markup
// of its own: an SVG shown as an image runs no script and loads nothing
// from outside itself. `coinSrc` is the ONE maker of that address. The
// box a picture is drawn in is the page's own (components/coin.tsx), and
// what the token is, is said in the page's own text beside it: a picture
// may look like another token's. THE WORDS ON A RIM ARE AN ISSUER'S TOO:
// the plugin holds them to its rule of what is shown (one line, 16 bytes,
// nothing that turns the writing or draws nothing), and the page writes
// them as text, in its own lettering, and reads nothing from them.

/**
 * How long a coin that was turned shows its back before it turns to its
 * front by itself, in milliseconds. A matter of what is on screen only:
 * nothing is read, asked or kept because it passed.
 */
export const BACK_MS = 7000;

/**
 * One of the two tokens a token stands for (the plugin's `CoinHalf`): its
 * unique name, and its own registered picture as a front's is said: a
 * checked drawing (`svg`), or the name of an image of the content store
 * (`image`: the text of its content id), or neither.
 */
export const zCoinHalf = z.object({
    token: z.number(),
    name: z.string(),
    svg: z.string(),
    image: zIcon,
});
export type CoinHalf = z.infer<typeof zCoinHalf>;

/**
 * The plugin's `ShownCoin`. THE FRONT: a checked drawing (`svg`); or the
 * word that the page may show the token's picture from the content
 * store, as an image of another kind (`image`); or two `halves`; or none
 * of them, and the page draws its own plain disc. `rim`: the words on
 * its rim; empty: none. THE BACK: the issuer's mark, a checked drawing
 * (`backSvg`) or the name of an image of the content store (`backImage`:
 * the text of its content id); neither: the page's own disc of the
 * issuer.
 */
export const zShownCoin = z.object({
    token: z.number(),
    svg: z.string(),
    image: z.boolean(),
    rim: z.string(),
    backSvg: z.string(),
    backImage: zIcon,
    halves: z.array(zCoinHalf),
});
export type ShownCoin = z.infer<typeof zShownCoin>;

/**
 * The two tokens a coin's front is made of, where the token has no
 * picture of its own in the store (`image`) and the plugin answered
 * exactly two; undefined: it is not. (A drawing of the token's own is
 * drawn before this is asked: components/coin.tsx, `CoinFace`.)
 */
export const halvesOf = (coin: ShownCoin | undefined): [CoinHalf, CoinHalf] | undefined =>
    coin !== undefined && !coin.image && coin.halves.length === 2
        ? [coin.halves[0], coin.halves[1]]
        : undefined;

/** The colour of the page's own disc for a token: its number's, as every disc of the wallet's. */
export const discHue = (tokenId: number) => (tokenId * 137) % 360;

/**
 * What the page's own plain half is lettered with: the first letter of
 * the token's own name (the last part of its unique name), else its
 * number.
 */
export const halfLetter = (half: CoinHalf): string => {
    const own = half.name.split(".").pop() ?? "";
    return /^[a-z]/i.test(own) ? own.charAt(0) : String(half.token);
};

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

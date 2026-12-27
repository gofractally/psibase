import { z } from "zod";

// A TOKEN'S COIN (gofractally/psibase#2848), as the wallet's client plugin
// answers it (`coins`): the picture the token's issuer REGISTERED for it,
// a file of the content store, which the plugin read, checked and keeps
// on this device. No issuer's code is run or asked to show a token. The
// page asks nobody: it shows what the plugin answers, and the plugin
// answers again when a picture was read.
//
// A PICTURE IS AN ISSUER'S, AND IS UNTRUSTED. The page shows a drawing
// ONLY as an image (`coinSrc`: the `src` of an `<img>`), never as markup
// of its own: an SVG shown as an image runs no script and loads nothing
// from outside itself. `coinSrc` is the ONE maker of that address. The
// box a picture is drawn in is the page's own (components/coin.tsx), and
// what the token is, is said in the page's own text beside it: a picture
// may look like another token's.

/**
 * How long a coin that was turned shows its back before it turns to its
 * front by itself, in milliseconds. A matter of what is on screen only:
 * nothing is read, asked or kept because it passed.
 */
export const BACK_MS = 7000;

/**
 * The plugin's `ShownCoin`: the front of one token's coin. A checked
 * drawing (`svg`); or the word that the page may show the token's picture
 * from the content store, as an image of another kind (`image`); or
 * neither, and the page draws its own plain disc.
 */
export const zShownCoin = z.object({
    token: z.number(),
    svg: z.string(),
    image: z.boolean(),
});
export type ShownCoin = z.infer<typeof zShownCoin>;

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

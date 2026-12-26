// A STAND-IN FOR WHAT A PERSON'S IMAGE COSTS. IT IS NOT THE RULE.
//
// Three things about how an account is shown are to be paid for, each priced AS A NAME of some length is
// (gofractally/psibase#3075):
//
//   a picture of one's own                 as the dearest name of 6 letters; another picture after the first: half
//   the rim taken off                      as a name of 4 letters
//   a name shown that is not the account's as a name of 7 letters
//
// What a name costs is another piece of work (a market that moves, issue 2784) and is not in this tree, and no
// service charges for any of the three. This file stands in for both in THE MOCK of the image page (image-mock.ts)
// and nowhere else: no page imports it. The page takes its prices through its hooks (`watchPrices`,
// image-hooks.ts), so the rule takes this file's place without the page changing.
//
// ITS FIGURES ARE FROM THE PROPOSED OPENING PRICES OF NAMES, AND NOBODY IS CHARGED THEM TODAY.
//
// THE STAND-IN:
//   A NAME BY ITS LENGTH            4 letters: 2,683    6 letters: 51.8    7 letters: 7.2
//   A NAME'S OWN LETTERS ADD        from nothing to as much again: THE DEAREST name of a length is twice the
//                                   figure above
//   "AS A NAME OF 4 (OF 7) LETTERS" is read here as AN AVERAGE NAME of that length, taken as an eighth more than
//                                   the figure above. THAT READING IS AN OPEN CHOICE (the plain figure, an average
//                                   name or the dearest), and the eighth is this file's own figure for "average"
//   Each price is said to one place after the point; half of one to the token's smallest part.
import type { ImagePrices, Token } from "./image-hooks";

/** The proposed opening price of a name, by its length, in the token. */
export const STAND_IN_NAME: Readonly<Record<4 | 6 | 7, number>> = { 4: 2_683, 6: 51.8, 7: 7.2 };

/** The dearest name of a length, against the figure by length: its letters add as much again. */
export const STAND_IN_DEAREST = 2;

/** An average name of a length, against the figure by length: an eighth more. This file's own figure. */
export const STAND_IN_AVERAGE = 1.125;

/** The stand-in's prices, in `paid`: the token they are paid in and how many digits it has after the point. */
export const standInImagePrices = (paid: { token: Token; precision: number }): ImagePrices => {
    const one = 10 ** paid.precision;
    // (To one place after the point, in whole parts of the token's smallest.)
    const tenth = Math.max(1, one / 10);
    const amount = (inToken: number) => ({ units: Math.round((inToken * one) / tenth) * tenth, precision: paid.precision, token: paid.token });
    const picture = amount(STAND_IN_NAME[6] * STAND_IN_DEAREST);
    return {
        picture,
        pictureChange: { ...picture, units: Math.round(picture.units / 2) },
        noRim: amount(STAND_IN_NAME[4] * STAND_IN_AVERAGE),
        displayName: amount(STAND_IN_NAME[7] * STAND_IN_AVERAGE),
    };
};

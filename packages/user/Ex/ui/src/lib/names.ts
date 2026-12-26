// A MARKET'S SHORT NAME FOR A TOKEN: what the person who makes the market calls each of its two tokens there. One to
// eight capital letters and digits. What is typed is shaped as it is typed (a small letter is made a capital; what is
// neither a letter nor a digit is not taken; what is over the limit is not taken): nobody is told to fix a format.

/** The most characters of a short name. */
export const SHORT_MAX = 8;
/** What is typed, as a short name: its letters (as capitals) and digits, as far as the limit. */
export const shortName = (typed: string): string => typed.toUpperCase().replace(/[^A-Z0-9]/g, "").slice(0, SHORT_MAX);
/** A short name that may stand: it is as `shortName` would leave it, and is not empty. */
export const isShortName = (text: string): boolean => text.length > 0 && text === shortName(text);
/** The short name offered for a token of this handle: the handle's own name (what follows its issuer's), shaped. */
export const shortFromHandle = (handle: string): string => shortName(handle.slice(handle.lastIndexOf(".") + 1));

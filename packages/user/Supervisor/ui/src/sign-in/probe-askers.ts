// WHICH OF ITS ASKERS THE PROBE ANSWERS (./probe.ts). The answer ("this browser is signed in", a yes or no) is for
// the page that framed the probe, and only if that page is one of the askers (./probe.ts lists them: the dock). It is
// always posted to ONE exact origin at a time, so the browser hands it to nobody else.
//
// Where the browser says who the parent is (`location.ancestorOrigins`: its first entry is the framing page's
// origin), only the asker that IS the parent is answered: a post to the other one could reach nobody, and the
// browser logs each such post as a fault of the page. A parent that is no asker is answered nothing.
// Where the browser does not say (Firefox has no `ancestorOrigins`), each asker is posted to, as before: the one
// that is not the parent is dropped by the browser.

/** The askers to post the answer to. `ancestors`: `location.ancestorOrigins`, or undefined where the browser has none. */
export const askersToAnswer = (askers: readonly string[], originOf: (asker: string) => string, ancestors: ArrayLike<string> | undefined): string[] =>
    ancestors && ancestors.length > 0 ? askers.filter((asker) => originOf(asker) === ancestors[0]) : [...askers];

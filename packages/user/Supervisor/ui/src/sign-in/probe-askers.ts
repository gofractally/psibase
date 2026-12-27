// WHICH OF ITS ASKERS THE PROBE ANSWERS (./probe.ts). The answer ("this browser is signed in", a yes or no) is for
// the page that framed the probe, and only if that page is one of the askers (`ASKERS`). It is always posted to ONE
// exact origin at a time, so the browser hands it to nobody else.
//
// Where the browser says who the parent is (`location.ancestorOrigins`: its first entry is the framing page's
// origin), only the asker that IS the parent is answered: a post to another one could reach nobody, and the
// browser logs each such post as a fault of the page. A parent that is no asker is answered nothing.
// Where the browser does not say (Firefox has no `ancestorOrigins`), each asker is posted to, as before: one
// that is not the parent is dropped by the browser.
import { DOCK_APP } from "../host/origin";

/**
 * THE PAGES THAT ARE ANSWERED: the dock, and no other. The list is kept here and not in the page's script (which
 * posts as it loads), so that "a window of any other origin is answered nothing" is a test (probe-askers.test.ts,
 * probe.test.ts).
 *
 * THE FRONT PAGE (`www`) WAS LISTED UNTIL gofractally/psibase#3405 AND NEVER ASKED: it was one static page, which
 * framed nothing and started no round of its own (read at the time in the front page's own script, which is no part
 * of this tree). A page that never asks is not in the list of who may ask. (The terminal page does frame the probe,
 * where the node names nobody for it, and is NOT listed: it is answered nothing. A name added here changes who can
 * learn "somebody is signed in on this device".)
 */
export const ASKERS: readonly string[] = [DOCK_APP];

/** The askers to post the answer to. `ancestors`: `location.ancestorOrigins`, or undefined where the browser has none. */
export const askersToAnswer = (askers: readonly string[], originOf: (asker: string) => string, ancestors: ArrayLike<string> | undefined): string[] =>
    ancestors && ancestors.length > 0 ? askers.filter((asker) => originOf(asker) === ancestors[0]) : [...askers];

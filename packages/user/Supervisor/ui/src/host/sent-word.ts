// THE ONE WORD TO THE DOCK THAT A TRANSACTION IS HANDED TO THE NETWORK.
//
// Home (the dock, `home.<network>`) shows on its account button that a
// transaction goes out as the account in use, also when the person pressed
// nothing. It learns that from this word and from nothing else. The word is
// said at the one seam every push of this origin passes (./signed-log.ts
// `noteSending`), so no road by which a frame of this origin sends is left
// out, whichever frame it is: Home's own host frame, the frame of an app's
// page the dock shows, a sign-in page in the dock's frame.
//
// WHAT IT HOLDS: its type, and `background: true` where nobody is at the
// page. No bytes, no app, no account: the dock is handed nothing of the
// transaction, and the account is what its button already shows.
//
// WHO IS HANDED IT, one rule for every frame:
//   - a document that is its own top window says nothing (a tab of its own:
//     no dock is on that screen);
//   - where the browser lists this frame's ancestors, the last of them (the
//     top) must be the dock's origin, or nothing is posted (an app's page at
//     its own address);
//   - the word goes to the top window with the dock's origin as the target,
//     never "*": the browser hands a top window of any other origin nothing,
//     and where ancestors are not listed that alone is the rule.
// `underDock` (./origin.ts) is NOT this rule: it holds two levels under the
// dock only, and Home's own host frame, where most pushes are made, is one
// level under.
//
// IT IS A NOTICE, NOT A RECORD. It is said before the request is made, so a
// request that never reaches the network has said it; and a page's own code
// under the dock that makes such a request itself has said it too. The
// record of what was signed is the log.
//
// This file imports ./origin.ts only, which the host-only frame and the
// sign-in pages may load. The window's facts are an argument, so the rule is
// tested with no browser. `saySent` does not catch: the seam calls it in a
// try of its own.
import { DOCK_APP, originOfApp, serviceFromOrigin } from "./origin";

/** The word's type. Home writes the same text on its side (Home ui, src/sent-heard.ts). */
export const SENT_WORD = "TRANSACTION_SENT";

/** The word: its type, and `background` only where the transaction is a background send. */
export type SentWord = { type: typeof SENT_WORD; background?: true };

/** What the rule reads of a window: its top, the ancestors the browser lists, and its own origin. */
export type SentFrom = {
    top: { postMessage(message: unknown, targetOrigin: string): void } | null;
    location: { ancestorOrigins?: ArrayLike<string> };
    origin: string;
};

/**
 * Says the word to the dock at the top, if this document stands under it. `who`: the sender as the seam has it; only
 * `background` is read. Returns whether it was posted. (`from` is given only by tests.)
 */
export const saySent = (who: { background?: unknown }, from: SentFrom | undefined = typeof window === "undefined" ? undefined : window): boolean => {
    if (!from) return false;
    const top = from.top;
    const self: unknown = from;
    if (!top || top === self) return false;
    const above = from.location.ancestorOrigins;
    if (above && above.length > 0 && serviceFromOrigin(above[above.length - 1], from.origin) !== DOCK_APP) return false;
    const dock = originOfApp(DOCK_APP, from.origin);
    if (!dock) return false;
    const word: SentWord = who.background === true ? { type: SENT_WORD, background: true } : { type: SENT_WORD };
    top.postMessage(word, dock);
    return true;
};

// AN ARRIVAL AT THE SIGN-IN PAGE AND THE EIGHT SECONDS AFTER A SESSION IT POSTED: WHAT THE PAGE DOES WITH IT.
// (gofractally/psibase#3394. once-more.ts has the older half: what the page does with an arrival that says no cause.)
//
// THE MARK. This page posts a session into an app and notes for the tab when (`posted`). A tab that is here again
// for the same app within eight seconds is taken to have been SENT STRAIGHT BACK: the app's host did not take the
// session. The page then tries once more by itself and, here again after that, stops and says so (once-more.ts).
//
// THE FAULT. The mark was written where a round into the app BEGAN, before the page knew whether the tab would go
// into the app or to the vault's own page, which asks; it stood for its eight seconds whoever read it; and every
// arrival inside them was judged "sent straight back", whatever the arrival said of itself. So a tab that left for
// the vault's question, came away from it by a typed address, and made the app's own quiet look inside the eight
// seconds was told that the app refused its sign-in; and where a key was kept, the page ended the app's session by
// itself for a refusal that never happened.
//
// THE RULE (`arrivalDoes`), in four parts.
//
// R1. THE MARK MEANS WHAT IT SAYS. It is written where the session is POSTED into the app and at no other step of a
//     round (`noteRound`), and it is TAKEN by the first arrival that reads it (`takeNotes`). A tab that left for the
//     vault's page and never came back was not sent into the app; a second arrival is not straight back from a post
//     the first already answered for.
//
// R2. AN ARRIVAL THAT SAYS ITS OWN CAUSE IS NOT THE APP SENDING THE TAB BACK (`causeOf`). Two causes, each something
//     the page checks and not only a word in an address:
//       - A KEY ROUND: the key round's own rule found a cause and left it to this round to place the keys
//         (key-again.ts `keyRound`: "placing"). The cause is the dock's word, which only an address for the dock
//         carries, or the note the supervisor's own frame left in the last minute, taken out as it is read.
//       - A QUIET ROUND, as the page has it already (quiet.ts).
//     Inside the eight seconds such an arrival goes on as what it says: nothing is ended, it is not noted as the
//     page's one try, and a note of its own is left (`let`, 32 seconds).
//
// R3. THE BOUND. ONE let-through in 32 seconds, for both causes together. A second arrival with a cause inside the
//     eight seconds of a post, while that note stands, is not let through: a key round ends at the page's own
//     no-key screen, with its one press; a quiet round ends at the stop screen.
//
// R4. NO CAUSE: as it was (once-more.ts `sentBack`).
//
// NO ROW GIVES AN ARRIVAL WITH A CAUSE WHAT ENDS A SESSION: a round nobody pressed for never ends the app's session
// for a login made anew.
//
// WHAT AN APP THAT WRITES ITS OWN ADDRESSES GETS FROM R2.
//   - `quiet=1` added to its own sending: the first arrival is ordinary, the second inside the eight seconds is let
//     through (a login by the kept token: nothing is signed and no passkey asked for), the third is stopped. Three
//     arrivals, as before, and nothing is ended on the way. Mixing in arrivals with no cause costs one arrival more,
//     then the stop: the two notes are read each by its own kind.
//   - A cause written in its address: nothing. The word is read for the dock alone. For any other app a key round
//     needs the supervisor frame's own note; an app can provoke one, and gets one let-through in 32 seconds, then
//     the no-key screen.
//   - The passkey is asked for by none of it. The no-key screen's press is the person's.
//
// WHAT IS LEFT, as before: a loop slower than the two times; a loop that never posts; and `enterAgain=1`, which
// still ends the mark and the try's note for any app that writes it (main.ts).
//
// Nothing here touches the page: the tab's storage and the time are handed in, so that the rule is tested without a
// browser. main.ts and last-step.ts only feed it.
import type { KeyRound } from "./key-again";
import { type SentBack, sentBack } from "./once-more";

/** The tab's own storage. */
type Tab = Pick<Storage, "getItem" | "setItem" | "removeItem">;

/** How long after a session was posted an arrival for the same app is taken to be the app's doing. */
export const POSTED_MS = 8000;
/** How long the page's one try by itself stands, and its one let-through. */
export const LET_MS = 4 * POSTED_MS;

/** Where the tab keeps the three notes of one app: each a time. */
export interface Notes {
    /** THE MARK: when this page last posted a session into the app. */
    posted: string;
    /** When the page last let an arrival with a cause through (R2). */
    let: string;
    /** When the page last tried once more by itself for an arrival with none (once-more.ts). */
    retried: string;
}

/** (The mark's name and the try's are as they were: the tab of a page loaded before this file keeps them so.) */
export const notesFor = (app: string): Notes => ({
    posted: `psibase.sign-in.returned.${app}`,
    let: `psibase.sign-in.let-through.${app}`,
    retried: `psibase.sign-in.retried.${app}`,
});

/**
 * The steps of a round into an app that the page tells the notes of. `enters`: the account is known and the app's
 * login is about to be made (main.ts `enterApp`); the tab may yet go to the vault's own page, which asks, and stand
 * there. `posts`: the session is posted into the app (main.ts `postSession`; last-step.ts, where the return from the
 * vault's page posts by itself).
 */
export type RoundStep = "enters" | "posts";

/** R1. THE MARK IS WRITTEN WHERE THE SESSION IS POSTED, and at no other step. */
export const noteRound = (tab: Pick<Storage, "setItem">, notes: Notes, step: RoundStep, now: number): void => {
    if (step === "posts") tab.setItem(notes.posted, String(now));
};

/** What an arrival says of itself (R2). */
export type Cause = "key-round" | "quiet" | "none";

/**
 * `round`: what the key round's rule made of this arrival (key-again.ts `keyRound`); undefined: it was not asked (no
 * `refresh=1`). `quiet`: the quiet round's rule (quiet.ts). THE KEY ROUND FIRST where an arrival is both: it is the
 * one whose cause was taken out of the frame's notes as it was read. No other end of a key round is a cause: each
 * of them leaves this page at once or shows a screen of its own, and none goes on into the app.
 */
export const causeOf = (round: KeyRound["does"] | undefined, quiet: boolean): Cause => (round === "placing" ? "key-round" : quiet ? "quiet" : "none");

/** What the rule is asked with. */
export interface Facts {
    /** This load follows the person's own press of "Try again" (once-more.ts `takeTryAgain`). */
    pressed: boolean;
    /** A mark under eight seconds old was taken. */
    inside: boolean;
    cause: Cause;
    /** The page let an arrival with a cause through under 32 seconds ago. */
    let: boolean;
    /** The page tried once more by itself under 32 seconds ago. */
    retried: boolean;
    /** Whether the vault's frame in the page keeps a key of the account (undefined: it could not be asked), and whether that key was replaced since (once-more.ts). */
    vault: boolean | undefined;
    replaced: boolean;
}

/**
 * - `pressed`: the road of the person's press, as it was.
 * - `ordinary`: nothing of all this; the visit goes on.
 * - `key-round`, `quiet-round`: let through (R2). The visit goes on as what it says, and nothing is ended.
 * - `says`: a key round that is not let through (R3): the page's no-key screen, with its one press.
 * - `stops`: the stop screen. A quiet round that is not let through (R3), and the arrival after the page's one try.
 * - `anew`, `goes-on`, `replaced`: an arrival with no cause, as once-more.ts has it.
 */
export type ArrivalDoes = "pressed" | "ordinary" | "key-round" | "says" | "quiet-round" | SentBack;

export const arrivalDoes = (facts: Facts): ArrivalDoes => {
    if (facts.pressed) return "pressed";
    if (!facts.inside) return "ordinary";
    if (facts.cause === "key-round") return facts.let ? "says" : "key-round";
    if (facts.cause === "quiet") return facts.let ? "stops" : "quiet-round";
    return sentBack(facts.retried, facts.vault, facts.replaced);
};

/** Whether the time kept under `name` is under `ms` ago. What is kept there that is no time is no note. */
const under = (tab: Pick<Storage, "getItem">, name: string, now: number, ms: number): boolean => now - Number(tab.getItem(name) ?? 0) < ms;

/**
 * THE NOTES, READ FOR ONE ARRIVAL. THE MARK IS TAKEN (R1): it is out of the tab whatever it said, so that only this
 * arrival answers for the post it stands for. The other two are read and stay.
 */
export const takeNotes = (tab: Tab, notes: Notes, now: number): Pick<Facts, "inside" | "let" | "retried"> => {
    const inside = under(tab, notes.posted, now, POSTED_MS);
    tab.removeItem(notes.posted);
    return { inside, let: under(tab, notes.let, now, LET_MS), retried: under(tab, notes.retried, now, LET_MS) };
};

/**
 * WHAT THE ARRIVAL DOES, AND THE NOTE IT LEAVES: the let-through's for an arrival that was let through, the try's
 * for the page's one try by itself. NOTHING ELSE LEAVES A NOTE: a screen that stops noted again would never let the
 * tab through, and the 32 seconds are counted from what the page did, not from how often the tab arrived.
 */
export const settleArrival = (tab: Pick<Storage, "setItem">, notes: Notes, now: number, facts: Facts): ArrivalDoes => {
    const does = arrivalDoes(facts);
    if (does === "key-round" || does === "quiet-round") tab.setItem(notes.let, String(now));
    if (does === "anew" || does === "goes-on") tab.setItem(notes.retried, String(now));
    return does;
};

/** THE PERSON'S OWN PRESS on one of this page's screens for an app that sent them back: the three notes go, and what comes after is judged afresh. */
export const forgetNotes = (tab: Pick<Storage, "removeItem">, notes: Notes): void => {
    tab.removeItem(notes.posted);
    tab.removeItem(notes.let);
    tab.removeItem(notes.retried);
};

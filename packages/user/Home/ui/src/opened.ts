// "<A> OPENED <B>": the dock's own notice when the app in front made the dock show ANOTHER app (`open-app`: a link
// in A's page to B, or to an address of the dock that names B's place). An app can ask for that with nobody pressing
// anything, at a place of its own choosing, so the dock SAYS WHO DID IT, in its own row under the bar (never inside
// B's page, never in the bar), with the way back.
//
// THE RULES, all of them here and none in main.ts:
//   - only when ANOTHER app than the one that asked is brought to the front, and the asker WAS the app in front;
//   - a move inside the same app says nothing, and takes nothing down;
//   - what the PERSON opens from the dock's own (a row, the home screen, the menu, the tab's Back and Forward) says
//     nothing, and takes down what was up;
//   - it stays until "Back", "×", or the person's next move in the dock's own; it is up only while B is in front.
//     (NOT TIMED, and not taken down by what happens inside B: the dock does not see into an app's page, and a
//     notice that left by itself would be one an app could wait out.)
//   - "Back" is A, at the place A was when it asked.

import { plainName } from "./arrive";

/** The notice that is up: `asker` (A) asked, from its place `at`, and `app` (B) was brought to the front. */
export type Opened = { asker: string; at: string; app: string };

/**
 * HOW AN APP CAME TO THE FRONT, as `show` is told it: `asker`, the app whose page asked for it (undefined: nobody's
 * page; the person, or the dock itself), and `at`, the place the asker was at then. `front`: the app in front
 * BEFORE (undefined: the dock's own page).
 * The notice from now on: a new one; the one that was up (a move of the app's own does not take it down); or none.
 */
export const openedAfter = (now: Opened | undefined, front: string | undefined, target: string, asker?: { app: string; at: string }): Opened | undefined => {
    // (Nobody's page asked: the person's own doing, or the dock's. Nothing is said; and what was said is over, unless
    // the app is the one in front already, shown again where it is: nobody went anywhere.)
    if (!asker) return target === front ? openedStill(now, front) : undefined;
    // (A MOVE OF ITS OWN: nothing new; and an app does not take the dock's notice about it down by moving.)
    if (asker.app === target) return now?.app === target ? now : undefined;
    // (Only the app in front brings another forward: anything else is not "A opened B" as the person saw it.)
    if (asker.app !== front) return undefined;
    return { asker: asker.app, at: asker.at, app: target };
};

/** The notice is up ONLY WHILE THE APP IT IS ABOUT IS IN FRONT: any other way of leaving it ends it. */
export const openedStill = (now: Opened | undefined, front: string | undefined): Opened | undefined => (now && now.app === front ? now : undefined);

/**
 * "BACK": the app that asked, at the place it was when it asked. `routeNow`: where the dock has that app now. Where
 * it is still there the app is only brought forward (`path` undefined: it is told nothing, and loses nothing of its
 * page); where it has moved since, it is told the place.
 */
export const backOf = (now: Opened, routeNow: string | undefined): { app: string; path: string | undefined } => ({ app: now.asker, path: routeNow === now.at ? undefined : now.at });

/** The presses of the notice (the `data-do` of each). */
export const OPENED_BACK = "opened-back";
export const OPENED_CLOSE = "opened-close";

/**
 * The words. `name`: the dock's own name for an app, as the bar says it (its list's; "" where it has none). A name
 * is its publisher's text: it is said without the marks that could turn the dock's sentence round (arrive.ts
 * `plainName`), and an app with no name to say is named by its account.
 */
export const openedWords = (now: Opened, name: (app: string) => string): { said: string; back: string; close: string; closeLabel: string } => {
    const said = (app: string) => plainName(name(app)) || app;
    return { said: `${said(now.asker)} opened ${said(now.app)}.`, back: "Back", close: "×", closeLabel: "Close this notice" };
};

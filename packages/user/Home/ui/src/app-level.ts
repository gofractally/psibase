// HOME · HOW THE DOCK'S WINDOW RUNS, SAID TO EVERY APP IT CARRIES; AND THE ONE CALL THAT OPENS "IMPROVE YOUR
// EXPERIENCE" OVER THE APP IN FRONT (no element is touched here: main.ts does what this says).
//
// What an app's page or plugin keeps on the device may be cleared by a browser in a tab; in the installed app and in
// the desktop app it is kept. THE DOCK KNOWS WHICH ITS WINDOW IS (pwa-core.ts `levelOf`) AND TELLS EVERY PAGE IT
// CARRIES: in its hello, and again when that changes (the person installed it while the page was open). And the ways
// out of a tab are the dock's to show, once for every app, on its sheet "Improve your experience" (improve-view.ts):
// an app shows one line of its own and asks the dock for that sheet (common-lib `dock.improve`; DOCK-APPS.md,
// section 15).
//
// THE SHEET IS OPENED FOR AN APP ONLY (`improveStep`):
//   for the app in front: a page the person is not looking at opens nothing over the one they are;
//   for a press of the person's IN THAT APP: the browser says that somebody has just pressed (it says so for a press
//   in the dock's own page as well, and for `PRESS_MS` afterwards), so a call is not taken while the dock's own page
//   was pressed within that time, nor while the sheet was closed within it. THE PRESS THAT CLOSED THE SHEET NEVER
//   OPENS IT AGAIN, and an app cannot hold the sheet up;
//   where the dock itself offers the sheet: in a tab of a browser, with somebody signed in (pwa-core.ts `improveAt`);
//   by the sheet's own rules: not while it is open, and not over an approval page (pwa-core.ts `sheetStays`).
// EVERY CALL IS ANSWERED: refused, at once and with the reason; opened, when the person has closed the sheet.
//
// Nothing here runs on a clock: how long ago the dock's own page was pressed is read when a call comes.
import type { Level } from "./pwa-core";

/**
 * WHO WAS TOLD WHICH LEVEL. A page is told in its hello (`greeted`); when the level is another, the pages that were
 * greeted with another are told, each once (`changes`). A page that is gone is forgotten; one that has not said hello
 * is told nothing here: its hello will say it.
 */
export const makeLevels = <Id>() => {
    const told = new Map<Id, Level>();
    return {
        /** The page said hello and was answered with `level`. */
        greeted: (id: Id, level: Level) => void told.set(id, level),
        /** The level is `level` now, and `pages` are the pages that are there: those to tell, in the order they were greeted. */
        changes: (pages: Iterable<Id>, level: Level): Id[] => {
            const here = new Set(pages);
            const out: Id[] = [];
            for (const [id, had] of [...told]) {
                if (!here.has(id)) told.delete(id);
                else if (had !== level) {
                    told.set(id, level);
                    out.push(id);
                }
            }
            return out;
        },
    };
};

/** How long a browser goes on saying that somebody has just pressed: five seconds in the browsers there are. */
export const PRESS_MS = 5000;
/** Why the sheet was not opened for an app, as the app is told. */
export type ImproveWhy = "not-in-front" | "no-press" | "not-offered" | "busy";
/** What the dock knows when an app's call comes. */
export type ImproveNow = {
    /** The app that asks is the one in front. */
    inFront: boolean;
    /** The browser says somebody has just pressed (hosts-core.ts `pressedNow`). */
    pressed: boolean;
    /** How long ago, in ms, the dock's own page was last pressed or the sheet last closed; never: `Infinity`. */
    sinceOwn: number;
    /** The dock offers the sheet from where it runs. */
    offered: boolean;
};
/** WHAT COMES OF AN APP'S CALL FOR THE SHEET: it is opened, or why it is not (the first that holds, in this order). */
export const improveStep = (now: ImproveNow): "open" | ImproveWhy =>
    !now.inFront ? "not-in-front" : !now.pressed || !(now.sinceOwn >= PRESS_MS) ? "no-press" : !now.offered ? "not-offered" : "open";

/** The dock's answer to an app's call (common-lib dock.ts `improvedHeard`). */
export type Improved = { type: "improved"; id: number; shown: true } | { type: "improved"; id: number; shown: false; why: ImproveWhy };

/**
 * THE CALLS, AND THEIR ANSWERS. `open`: opens the sheet, and says whether it is open now by this call (false: it was
 * open already, or may not be up now: pwa.ts `open`). `tell`: the answer, to the app that asked.
 */
export const makeImproves = <App>(deps: { open(): boolean; tell(app: App, said: Improved): void }) => {
    /** Who asked for the sheet that is open now, where an app did. */
    let waits: { app: App; id: number } | undefined;
    return {
        /** `app`'s page asked for the sheet, with the number `id` of its own for the call. A call with no number is nobody's to answer. */
        asked(app: App, id: unknown, now: ImproveNow): void {
            if (typeof id !== "number" || !Number.isSafeInteger(id)) return;
            const step = improveStep(now);
            if (step !== "open") return deps.tell(app, { type: "improved", id, shown: false, why: step });
            // (Open already, or something of the dock's own is over the page: not now.)
            if (waits || !deps.open()) return deps.tell(app, { type: "improved", id, shown: false, why: "busy" });
            waits = { app, id };
        },
        /** The sheet was closed, however: the app that asked for it is answered now, and is who the keyboard goes back to. Undefined: no app had asked. */
        closed(): App | undefined {
            const asked = waits;
            waits = undefined;
            if (!asked) return undefined;
            deps.tell(asked.app, { type: "improved", id: asked.id, shown: true });
            return asked.app;
        },
    };
};

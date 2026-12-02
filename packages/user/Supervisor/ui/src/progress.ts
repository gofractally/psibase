// Telling a page what it is waiting for (common-lib messaging/progress.ts).
//
// While a page's call, or its turn for the feed, is under way, the
// supervisor says which step it is at: components arriving, the call being
// made, the vault being asked. A page shows it if it likes (common-lib
// draws a strip by default).
//
// Only what a page waits for is reported, to that page. What is fetched
// ahead in the background (warm.ts) loads its plugins in a set of its own,
// which reports nothing: nobody is waiting for it.
//
// It costs a message each; nothing is sent when no call is under way.
import { type SupervisorProgress, buildSupervisorProgress } from "@psibase/common-lib/messaging";

/** A page shows nothing before it has waited this long (common-lib SHOW_AFTER_MS). */
const SHOWN_AFTER_MS = 300;
/** Long enough for the page to draw what it was told. */
const DRAW_MS = 24;

let page: { origin: string; since: number } | undefined;
let components = 0;

const tell = (report: SupervisorProgress) => {
    if (!page) return;
    try {
        window.parent.postMessage(buildSupervisorProgress(report), page.origin);
    } catch {
        // Only a courtesy.
    }
};

/** A call from the page at `origin`, which has waited since `since`, is under way. */
export const progressFor = (origin: string, since = performance.now()) => {
    page = { origin, since };
    components = 0;
};

/** The call is over: nothing more is reported. */
export const progressOver = () => {
    page = undefined;
};

/** A component (plugin) the page's call needs has arrived. */
export const componentArrived = () => {
    if (!page) return;
    components += 1;
    tell({ step: "components", done: components });
};

/**
 * Says what comes next, before something that holds this thread (a plugin
 * runs to its end without a pause, and the page shares the thread, so it
 * can draw nothing meanwhile). If the page has waited long enough to be
 * showing something, it is given a moment to draw this first; a call that
 * is quick is not held up at all.
 */
export const aboutTo = async (report: SupervisorProgress): Promise<void> => {
    if (!page) return;
    tell(report);
    if (performance.now() - page.since >= SHOWN_AFTER_MS) await new Promise((r) => setTimeout(r, DRAW_MS));
};

/** Says what is being waited for now (nothing holds the thread meanwhile). */
export const waitingOn = (report: SupervisorProgress) => tell(report);

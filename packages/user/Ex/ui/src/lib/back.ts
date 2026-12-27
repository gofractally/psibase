// THE PERSON COMES BACK TO THE PAGE. While they were away (another app in front, Home's settings over the page,
// another tab or window) something may have changed that no event tells the page of: the person's switch for what
// the exchange sends by itself is the host's record, changed in the host's settings, and neither the page nor the
// plugin is told. So at the moment they are back the page makes its one call of the plugin (`tick`), in which the
// plugin asks the host, and every row says what is true again.
//
// THREE EVENTS, and no timer:
// - the host says the page is shown again, after it said it was not (hooks.ts, `PageHooks.shown`);
// - the window is focused (the person was at another window while this one stayed drawn);
// - the page is shown from the browser's cache (`pageshow`, `persisted`: Back to a page the browser kept).
// The last two only while the page is shown: a page behind another app does nothing.
import type { Live } from "../hooks";

/** Calls `back` whenever the person comes back to the page. Returns what ends it. */
export function onComeBack(shown: Live<boolean>, win: EventTarget, back: () => void): () => void {
    // (null: the host has not said yet. The page was just drawn, and its first call is made as it opens.)
    let front: boolean | null = null;
    const stop = shown((now) => {
        const was = front;
        front = now;
        if (was === false && now) back();
    });
    const focused = () => {
        if (front !== false) back();
    };
    const cached = (event: Event) => {
        if ((event as PageTransitionEvent).persisted && front !== false) back();
    };
    win.addEventListener("focus", focused);
    win.addEventListener("pageshow", cached);
    return () => {
        stop();
        win.removeEventListener("focus", focused);
        win.removeEventListener("pageshow", cached);
    };
}

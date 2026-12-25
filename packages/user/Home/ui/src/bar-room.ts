/**
 * THE DOCK'S SMALL BAR HAS ROOM OF ITS OWN OVER THE WINDOW OF AN APPROVAL (issue 3212).
 *
 * The small bar (`#bar`: the offer to block an app that asked again at once, the question about a host for an app's
 * files, a page of another network, an approval that was not asked for) comes down from under the dock's top bar,
 * and so does the window another app's approval page stands in (`#ask`). Both began at the stage's top edge, and
 * the bar lay OVER THE WINDOW'S TITLE BAR: the dock's own line of who wants to act through whom, the one line of the
 * window that is not the page's own. (Seen on a phone: an app's second question came at once, and of "... Only you
 * can answer it." the last words alone showed under "Block @ex?".)
 *
 * THE WINDOW STARTS UNDER THE BAR, on any width: it leaves as much room at its top as the bar is high (`--bar-room`,
 * dock.css `#ask`), and none while no bar is drawn. How high the bar is depends on its words and on the width they
 * wrap in, so it is measured where it is drawn, whenever its box changes (`inPage`: a ResizeObserver, heard before
 * the next picture; no timer asks).
 *
 * A WINDOW THAT IS UP AND IS MOVED TAKES NO PRESS FOR A MOMENT (`MOVED`). The bar may come while the window is up
 * (the app asks again while its first question is being answered: the asking page chose when), and it goes at a
 * press of its own. Either way what is in the window is then somewhere else than a press already on its way was
 * aimed at: the page's two answers stand one bar lower, and where the bar's own close was the window's close comes
 * to stand. As after the window comes up (main.ts `ASK_HOLD_MS`: the time is handed in).
 */

/** The room over the window, in the style sheet. */
export const BAR_ROOM = "--bar-room";
/** On the window while it takes no press because it was moved. */
export const MOVED = "data-moved";

/** The window: whether it is up, and where the room and the hold are written. */
type Sheet = { readonly hidden: boolean; style: { setProperty(name: string, value: string): void }; toggleAttribute(name: string, on: boolean): unknown };
/**
 * What is asked of the page: to hear how high the bar is drawn whenever its box changes (nothing: it is not drawn),
 * and to do a thing later.
 */
export type RoomAt<B> = { watch(bar: B, heard: (high: number) => void): void; later(does: () => void, ms: number): void };

/**
 * The page's own. The height is the one the bar is laid out with, to the part of a pixel (the window starts where
 * the bar ends, not a rounding over or under it), whatever the bar's way of coming down does to its picture. (A bar
 * that is drawn when this starts is heard of at once: its box is no longer nothing.)
 */
export const inPage: RoomAt<Element> = {
    watch: (bar, heard) => new ResizeObserver((boxes) => heard(boxes[boxes.length - 1]?.borderBoxSize[0]?.blockSize ?? 0)).observe(bar, { box: "border-box" }),
    later: (does, ms) => void window.setTimeout(does, ms),
};

/** From now on `ask` leaves the room `bar` takes, and is held for `holdMs` whenever that moves it while it is up. */
export const barRoom = <B>(bar: B, ask: Sheet, holdMs: number, at: RoomAt<B>): void => {
    let room = 0;
    let moves = 0;
    at.watch(bar, (high) => {
        // (Wider or narrower and as high as it was: nothing moved.)
        if (high === room) return;
        room = high;
        ask.style.setProperty(BAR_ROOM, `${high}px`);
        if (ask.hidden) return;
        // (Moved again before the hold is over: held until the LAST move's time is up.)
        const mine = ++moves;
        ask.toggleAttribute(MOVED, true);
        at.later(() => {
            if (mine === moves) ask.toggleAttribute(MOVED, false);
        }, holdMs);
    });
};

// A REDRAW NEVER TAKES THE THING UNDER A PRESS AWAY.
//
// A pane of the dock's that is drawn anew by replacing its elements (Settings, the bar's panels, the lists of the
// desktop) is drawn whenever what it says changed: an answer of the network's arrives, a write is confirmed. A press
// is three things one after the other (down, up, and the click the browser makes of the two when both met the SAME
// element): a pane replaced between the down and the up has a new button under the finger, the two do not meet, and
// NO CLICK IS MADE: the person pressed and nothing happened (seen as Home's Appearance staying as it was, 2026-12-18).
//
// THE RULE, kept here for every such pane: WHILE A PRESS IS ON ITS WAY INSIDE THE PANE, ITS DRAW WAITS, and is made
// once the press is over. Nothing is counted in time; only what the page is told moves it:
//   - `pointerdown` inside the pane: a press is on its way;
//   - `pointerup` inside the pane: the click is still to come (the browser makes it after), so the draw waits for
//     that `click`, heard at the window once every handler of the page has had it;
//   - `pointerup` outside the pane (the finger slid off): no button of the pane is clicked; drawn now;
//   - `pointercancel` (the press became a scroll), the menu of a long press (`contextmenu`), the window losing the
//     person (`blur`): no click follows; drawn now;
//   - a new press: the one before is over, whatever became of it (a draw that waits goes on waiting, for this one).
// A PRESS OF THE KEYBOARD (Enter, Space) is a click with no pointer: nothing waits for it.
//
// WHAT IS LEFT: a pointer lifted inside the pane after which the browser makes no click and nothing above is heard
// either. The pane then shows what it showed until the person next presses anywhere; it is never wrong for a press.
//
// This file imports nothing and names no browser object: it is given the pane, the window, and the draw.

/** What is heard of: an element, or the window. */
export type Heard = {
    addEventListener(type: string, listener: (event: PressEvent) => void, capture?: boolean): void;
    removeEventListener(type: string, listener: (event: PressEvent) => void, capture?: boolean): void;
};
/** What is read of an event. */
export type PressEvent = { pointerId?: number; isPrimary?: boolean; target?: unknown };
/** The pane: heard of, and asked whether something is inside it. */
export type Pane = Heard & { contains(node: never): boolean };

export type PressHold = {
    /** Draws now; or, while a press is on its way inside the pane, once it is over (however often it was asked: once). */
    draw(): void;
    /** Whether a draw waits for a press to be over. */
    readonly waiting: boolean;
    /** Hears nothing any more (the pane is taken down). A draw that waited is not made. */
    stop(): void;
};

export const pressHold = (pane: Pane, win: Heard, draw: () => void): PressHold => {
    /** The pointers that are down, having gone down inside the pane. */
    const down = new Set<number>();
    /** The last of them went up inside the pane: its click is to come. */
    let clickToCome = false;
    let waiting = false;

    const held = () => down.size > 0 || clickToCome;
    const over = () => {
        if (held() || !waiting) return;
        waiting = false;
        draw();
    };
    const onDown = (event: PressEvent) => {
        // (A first pointer is a new press: nothing of the one before is still on its way.)
        if (event.isPrimary !== false) {
            down.clear();
            clickToCome = false;
        }
        down.add(event.pointerId ?? 0);
    };
    const onUp = (event: PressEvent) => {
        if (!down.delete(event.pointerId ?? 0) || down.size > 0) return;
        clickToCome = event.target != null && pane.contains(event.target as never);
        over();
    };
    const onNoClick = (event: PressEvent) => {
        if (event.pointerId === undefined) down.clear();
        else if (!down.delete(event.pointerId)) return;
        if (down.size > 0) return;
        clickToCome = false;
        over();
    };
    const onClick = () => {
        if (!clickToCome) return;
        clickToCome = false;
        over();
    };
    const onGone = () => {
        down.clear();
        clickToCome = false;
        over();
    };

    pane.addEventListener("pointerdown", onDown, true);
    win.addEventListener("pointerup", onUp, true);
    win.addEventListener("pointercancel", onNoClick, true);
    // (Not in the capture: after the page's own handlers have had the click.)
    win.addEventListener("click", onClick, false);
    win.addEventListener("contextmenu", onGone, true);
    win.addEventListener("blur", onGone, false);

    return {
        draw() {
            if (held()) waiting = true;
            else {
                waiting = false;
                draw();
            }
        },
        get waiting() {
            return waiting;
        },
        stop() {
            waiting = false;
            down.clear();
            clickToCome = false;
            pane.removeEventListener("pointerdown", onDown, true);
            win.removeEventListener("pointerup", onUp, true);
            win.removeEventListener("pointercancel", onNoClick, true);
            win.removeEventListener("click", onClick, false);
            win.removeEventListener("contextmenu", onGone, true);
            win.removeEventListener("blur", onGone, false);
        },
    };
};

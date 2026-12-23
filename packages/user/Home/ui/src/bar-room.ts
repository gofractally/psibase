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
 * to stand. As after the window comes up (main.ts `ASK_HOLD_MS`: the time is handed in), and over by the one rule
 * of the dock's holds (hold.ts `holdLeft`).
 *
 * THE WINDOW'S OWN BUTTONS ARE OFF MEANWHILE, AND LOOK IT (issue 3037; hold.ts): its close, and whatever else the
 * dock itself draws in it (the foot of a send in a role, the press under the dock's words where no page came). They
 * were only kept from the pointer, and drawn as ever: the keyboard still pressed them. They are on again by
 * themselves when the hold is over. The page in the window is its app's own, in a frame: the dock cannot turn its
 * answers off, and holds the frame (hold.ts `holdFrame`: no pointer, no Tab and no key reaches the page, and the
 * frame is drawn pale meanwhile).
 */
import { afterHold, holdAnswers, holdFrame, holdLeft, inOwnPage } from "./hold";

/** The room over the window, in the style sheet. */
export const BAR_ROOM = "--bar-room";
/** On the window while it takes no press because it was moved. */
export const MOVED = "data-moved";

/** The window: whether it is up, and where the room and the hold are written. */
type Sheet = { readonly hidden: boolean; style: { setProperty(name: string, value: string): void }; toggleAttribute(name: string, on: boolean): unknown };
/**
 * What is asked of the page: to hear how high the bar is drawn whenever its box changes (nothing: it is not drawn);
 * to do a thing later; the time now, in ms; and, from when it is asked on, to keep the window's own buttons off,
 * and every frame in it held, for as long as the window carries `MOVED` (`answersOff`).
 */
export type RoomAt<B, S> = { watch(bar: B, heard: (high: number) => void): void; later(does: () => void, ms: number): void; now(): number; answersOff(ask: S): void };

/**
 * The page's own. The height is the one the bar is laid out with, to the part of a pixel (the window starts where
 * the bar ends, not a rounding over or under it), whatever the bar's way of coming down does to its picture. (A bar
 * that is drawn when this starts is heard of at once: its box is no longer nothing.)
 */
export const inPage: RoomAt<Element, HTMLElement> = {
    watch: (bar, heard) => new ResizeObserver((boxes) => heard(boxes[boxes.length - 1]?.borderBoxSize[0]?.blockSize ?? 0)).observe(bar, { box: "border-box" }),
    later: (does, ms) => void window.setTimeout(does, ms),
    now: () => performance.now(),
    // EVERY BUTTON IN THE WINDOW IS THE DOCK'S OWN (a page's are in its frame, where the dock does not reach). They
    // are turned off when the window is marked, and on when the mark goes; and one that is DRAWN while the window is
    // marked (the dock draws the foot of a send in a role anew as the send goes on) is off from before it can be
    // pressed: what changed in the window is heard before the page takes another press or key.
    //
    // THE KEYBOARD: a button that is turned off loses it (a browser's own rule). The one that had it has it again
    // when it is on again, unless the person took the keyboard somewhere else meanwhile: a key answers again with no
    // walk back to the button.
    //
    // EVERY FRAME IN THE WINDOW IS A PAGE'S OWN, AND IS HELD (hold.ts `holdFrame`), one that is drawn while the window
    // is marked like one that was there. The keyboard, where it stood in a frame, is kept on the window's title bar
    // (the dock's line of who asks: no button), and is the frame's again when the hold is over.
    answersOff: (ask) => {
        let had: HTMLButtonElement | null = null;
        /** The frames that are held, each with the way to end its hold. */
        const frames = new Map<HTMLIFrameElement, () => void>();
        const set = () => {
            const off = ask.hasAttribute(MOVED);
            const at = document.activeElement;
            if (off && at instanceof HTMLButtonElement && !at.disabled && ask.contains(at)) had = at;
            holdAnswers(ask.querySelectorAll("button"), off);
            const place = ask.querySelector<HTMLElement>("header");
            if (off && place) for (const frame of ask.querySelectorAll("iframe")) if (!frames.has(frame)) frames.set(frame, holdFrame(frame, place, inOwnPage));
            if (off) return;
            for (const over of frames.values()) over();
            frames.clear();
            const back = had;
            had = null;
            if (back?.isConnected && !back.disabled && (!document.activeElement || document.activeElement === document.body)) back.focus({ preventScroll: true });
        };
        new MutationObserver(set).observe(ask, { attributes: true, attributeFilter: [MOVED], childList: true, subtree: true });
        set();
    },
};

/** From now on `ask` leaves the room `bar` takes, and is held for `holdMs` whenever that moves it while it is up. */
export const barRoom = <B, S extends Sheet>(bar: B, ask: S, holdMs: number, at: RoomAt<B, S>): void => {
    let room = 0;
    /** When the window was last moved while it was up (nothing: it is not held). */
    let since: number | undefined;
    at.answersOff(ask);
    at.watch(bar, (high) => {
        // (Wider or narrower and as high as it was: nothing moved.)
        if (high === room) return;
        room = high;
        ask.style.setProperty(BAR_ROOM, `${high}px`);
        if (ask.hidden) return;
        // (Moved again before the hold is over: held until the LAST move's time is up. The wait that runs asks the rule again when it is up.)
        const waited = since !== undefined;
        since = at.now();
        ask.toggleAttribute(MOVED, true);
        if (waited) return;
        afterHold(
            () => holdLeft(since, at.now(), holdMs),
            at.later,
            () => {
                since = undefined;
                ask.toggleAttribute(MOVED, false);
            },
        );
    });
};

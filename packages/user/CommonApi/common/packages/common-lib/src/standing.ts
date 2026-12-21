// WHETHER WHAT A PRESS LANDS ON HAS STOOD STILL.
//
// A page that asks a person to decide shows buttons, and a press takes a
// moment to make: the person aims, and the press lands a little later. If
// the buttons move in between (the window the page is shown in was made
// taller, the page was scrolled, a line above them came or went), the
// press lands on whatever stands there NOW.
//
// What was seen (21 Dec 2026, gofractally/psibase#2945): a question is
// drawn into a frame that the page around it then makes taller in steps,
// a new height at every picture for about a tenth of a second; and once
// a page that stood scrolled in the short frame came back to its top as
// the frame grew, everything in it 52 px lower on the screen. NO PRESS
// WAS SEEN TO LAND ON ANOTHER BUTTON. The rule is here so that none can.
//
// THE RULE: a button takes a press only when every button it could be
// mistaken for has stood where it is, in a window of the same size and
// scroll, for `ms`. Any move starts the time again, for all of them: a
// "no" that lands on a moved "yes" is the fault, and a "no" held for a
// moment costs nothing.
//
// `standing` watches and decides nothing else. It has no words, writes
// nothing to the document and knows nothing of what is asked:
//
//   - it is told the buttons (asked for anew at every look, so a page may
//     show and hide them) and compares WHERE THEY STAND: each one's place
//     and size in the window, the window's width and height, and how far
//     the page is scrolled. A button that is not shown has no place; when
//     it comes on screen it has moved;
//   - it looks at events only, never on a clock: the window's `resize`
//     and `scroll`, a change of size of the document's root or body, and
//     whenever it is asked (`look`, `still`, `left`). A page calls `look`
//     when it has drawn, and `still` AT THE PRESS ITSELF: a press can
//     come in the same instant as a move, before any event of the move
//     was told, and only a look at the press sees that one;
//   - ONE timer, armed by a move and not repeating, tells when the time
//     is over. `tell` is given both edges: "moved" (hold the buttons) and
//     "still" (they have stood for `ms`: live again). From its making
//     nothing has stood still yet: the first word is "still".
//
// THE TIMER IS OF THE ALLOWED KIND, AND THE ONLY ONE: it bounds the wait
// after the person's own view changed. When it runs out the buttons are
// made live and nothing else happens: nothing is read, asked or sent
// because time passed.
//
// The clock, the window and the timer are handed in (`StandingParts`):
// one clock for a page, and a test plays all three.

/**
 * HOW LONG A QUESTION'S BUTTONS MUST HAVE STOOD before one takes a press: the one figure for every page that asks a
 * person to decide, given to `standing` as its `ms`. A frame that shows such a page and holds presses of its own
 * after a move holds for this long or longer.
 */
export const STANDING_MS = 1000;

/** What `standing` reads of the window the buttons are shown in. */
export type StandingWindow = {
    readonly innerWidth: number;
    readonly innerHeight: number;
    readonly scrollX: number;
    readonly scrollY: number;
    addEventListener(type: "resize" | "scroll", run: () => void, options?: { capture?: boolean; passive?: boolean }): void;
    removeEventListener(type: "resize" | "scroll", run: () => void, options?: { capture?: boolean }): void;
};

/** What `standing` reads of a button: where it is drawn in the window. */
export type StandingButton = {
    getBoundingClientRect(): { left: number; top: number; width: number; height: number };
};

export type StandingParts = {
    /** One clock in milliseconds that does not jump (`performance.now`). */
    now: () => number;
    /** The window the buttons are shown in. */
    window: StandingWindow;
    /** A timer that runs `run` once, `ms` from now. */
    setTimer: (run: () => void, ms: number) => unknown;
    clearTimer: (timer: unknown) => void;
    /**
     * Runs `run` when the size of the document's root or body changes,
     * and gives the way to end that. Absent where it cannot be had: the
     * window's events and the looks a page asks for are then all there is.
     */
    sized?: (run: () => void) => () => void;
};

export type Standing = {
    /** Looks, and says whether the buttons have stood still for `ms`. Ask this at the press. */
    still(): boolean;
    /** Looks, and says how many milliseconds are left until they have; 0 when they have. */
    left(): number;
    /** Looks now: a page calls it when it has drawn. */
    look(): void;
    /** Ends the watching: no event is listened for, no timer is left, and nothing is ever still again. */
    stop(): void;
};

/** The browser's own parts, with the page's clock. */
export const standingParts = (now: () => number = () => performance.now()): StandingParts => ({
    now,
    window,
    setTimer: (run, ms) => window.setTimeout(run, ms),
    clearTimer: (timer) => window.clearTimeout(timer as number),
    sized:
        typeof ResizeObserver === "undefined"
            ? undefined
            : (run) => {
                  const sizes = new ResizeObserver(run);
                  sizes.observe(document.documentElement);
                  if (document.body) sizes.observe(document.body);
                  return () => sizes.disconnect();
              },
});

/**
 * Watches where `buttons` stand. `tell("moved")`: they moved after having
 * stood still, hold them. `tell("still")`: they have stood for `ms`.
 */
export function standing(
    buttons: () => readonly (StandingButton | null | undefined)[],
    ms: number,
    tell: (edge: "moved" | "still") => void,
    parts: StandingParts = standingParts(),
): Standing {
    const { window: shown } = parts;
    // (Whole pixels: a place is compared, not measured.)
    const whole = (n: number) => Math.round(n);
    const placeNow = (): string => {
        const places = buttons().map((button) => {
            if (!button) return "-";
            const at = button.getBoundingClientRect();
            return `${whole(at.left)},${whole(at.top)},${whole(at.width)},${whole(at.height)}`;
        });
        return `${places.join(";")}|${whole(shown.innerWidth)},${whole(shown.innerHeight)}|${whole(shown.scrollX)},${whole(shown.scrollY)}`;
    };

    let place = placeNow();
    let movedAt = parts.now();
    /** Held: they have not stood for `ms` since the last move (or since this was made). */
    let holding = true;
    let timer: unknown;
    let stopped = false;

    const over = () => {
        timer = undefined;
        if (stopped) return;
        // A move no event told of counts from now, and arms the timer again.
        look();
        if (timer !== undefined) return;
        // (A timer that came before its time: the rest of it, once.)
        const rest = ms - (parts.now() - movedAt);
        if (rest > 0) {
            timer = parts.setTimer(over, rest);
            return;
        }
        holding = false;
        tell("still");
    };
    const arm = () => {
        if (timer !== undefined) parts.clearTimer(timer);
        timer = parts.setTimer(over, ms);
    };
    function look(): void {
        if (stopped) return;
        const at = placeNow();
        if (at === place) return;
        place = at;
        movedAt = parts.now();
        const stood = !holding;
        holding = true;
        arm();
        if (stood) tell("moved");
    }

    shown.addEventListener("resize", look, { passive: true });
    // (Captured: a scroll of any box in the page is told at the window so.)
    shown.addEventListener("scroll", look, { capture: true, passive: true });
    const unsized = parts.sized?.(look);
    arm();

    return {
        still: () => {
            look();
            return !stopped && parts.now() - movedAt >= ms;
        },
        left: () => {
            look();
            return stopped ? ms : Math.max(0, ms - (parts.now() - movedAt));
        },
        look,
        stop: () => {
            stopped = true;
            if (timer !== undefined) parts.clearTimer(timer);
            timer = undefined;
            shown.removeEventListener("resize", look);
            shown.removeEventListener("scroll", look, { capture: true });
            unsized?.();
        },
    };
}

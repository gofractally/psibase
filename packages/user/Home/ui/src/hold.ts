/**
 * A HOLD: WHAT THE DOCK ASKS TAKES NO ANSWER FOR A MOMENT, AND IS SEEN NOT TO (issue 3037).
 *
 * An answer of the dock's came to stand where a press may already be on its way: a question came up at an app's
 * bidding, or what was under the person's hand was moved. For a moment no answer is taken. ONE RULE SAYS WHETHER A
 * HOLD IS OVER, `holdLeft`, for every hold the dock keeps:
 *
 *   the question about the record of what was sent    signed-core.ts       from when its sheet came into view
 *   the question about background transactions        background-core.ts   the same
 *   the question about a host for an app's files      hosts-core.ts `questionStep`, main.ts `hostHeld`
 *   the window of an approval, just come up           main.ts `ask`        from when its page was loaded
 *   the window of an approval, moved by the small bar bar-room.ts          from the last move
 *   the store's page, brought up at another's bidding main.ts `holdCarried`
 *
 * WHERE THE DOCK DRAWS THE ANSWERS ITSELF, WHAT IS HELD IS OFF, AND LOOKS IT. Each answer is `disabled`: the pointer
 * presses nothing, the keyboard does not come to stand on it, and a screen reader says it is unavailable. It carries
 * `HELD` and is drawn as the dock draws a button that is off (dock.css `button[data-held]`). AND IT IS ON AGAIN BY
 * ITSELF when the hold is over (`afterHold`): the press that follows is the first one taken, and nothing is pressed
 * twice. No words say any of it: a state that lasts a moment is read from its look. (It used to be a paler button
 * that was not off: a press on it was dropped with nothing said, and the keyboard could stand on it.)
 *
 * ANSWERS THAT ARE A PAGE'S OWN, IN A FRAME (an app's approval page in the dock's window, the store's page), are not
 * the dock's to turn off, and nothing in the page is touched. THE FRAME IS HELD (`holdFrame`), and is seen to be:
 *
 *   (a) it is `inert`: the pointer presses nothing in it, and Tab does not walk into it. It carries `HELD` and is
 *       drawn as pale as a held button of the dock's own (dock.css `iframe[data-held]`), whole again by itself.
 *   (b) A page takes a key only while the keyboard stands in its frame, and `inert` does not take the keyboard out
 *       of a frame it stands in (measured in Chromium and in WebKit: Enter and Space went on answering). Where it
 *       stands in the frame when the hold begins, the dock puts it on a place of its own that is no button (`Place`).
 *   (c) The dock cannot forbid a page to take the keyboard. Where the page takes it during the hold, the dock takes
 *       it out again one task later.
 *   (d) When the hold is over the keyboard is given to the frame: where the dock took it out, or where it was meant
 *       for the page from the start; not where the person took it somewhere else meanwhile. It comes to stand on the
 *       page and never on a button of the page's: the page's own next stop is one Tab away.
 *
 * WHAT STAYS OPEN: a key that lands in the same instant in which the framed page took the keyboard can still answer;
 * that instant was a hold of 1.2 seconds before. (Before, the keys of a frame the keyboard stood in answered for as
 * long as the hold lasted.)
 *
 * Nothing here touches the page.
 */

/** On a button of the dock's own while a hold keeps it off, and on a frame while a hold keeps its page from every press and key. */
export const HELD = "data-held";

/**
 * THE ONE RULE. A hold of `ms` began at `since` (undefined: it has not begun, as for a question that is not in
 * view); at `now`, so many ms of it are left. 0: it is over, and an answer is taken. Never more than `ms` (a clock
 * that was set back holds no longer than a hold is), and without end for one that has not begun. A time that is no
 * number holds.
 */
export const holdLeft = (since: number | undefined, now: number, ms: number): number => {
    if (since === undefined) return Infinity;
    const left = since + ms - now;
    return left <= 0 ? 0 : left < ms ? left : ms;
};
/** Whether it is held now: something of it is left (`holdLeft`). */
export const held = (since: number | undefined, now: number, ms: number): boolean => holdLeft(since, now, ms) > 0;

/** A way to do a thing in so many ms; what it answers, if anything, is the way not to do it after all. */
export type Later = (does: () => void, ms: number) => (() => void) | void;
/** The page's own (and a test's, with its timers). */
export const inAWhile: Later = (does, ms) => {
    const wait = setTimeout(does, ms);
    return () => clearTimeout(wait);
};

/**
 * `over` IS CALLED ONCE, WHEN THE HOLD IS OVER BY THE RULE, at once where it is over already. `left`: what is left
 * of it now (`holdLeft`), asked now and again each time a wait is up: a wait that was up early, and a hold that
 * began anew meanwhile, are waited out, and nothing comes on before the rule says so. A hold that has not begun is
 * waited for by nobody. Answers the way to stop waiting: `over` is then not called.
 */
export const afterHold = (left: () => number, later: Later, over: () => void): (() => void) => {
    let waits = true;
    let stop: (() => void) | void;
    const look = () => {
        if (!waits) return;
        const ms = left();
        if (ms > 0) return void (Number.isFinite(ms) && (stop = later(look, Math.ceil(ms))));
        waits = false;
        over();
    };
    look();
    return () => {
        waits = false;
        stop?.();
    };
};

/** What a builder of elements gives an answer of the dock's own: off and marked while it is held, nothing otherwise. */
export const heldAs = (on: boolean): Record<string, string> => (on ? { disabled: "", [HELD]: "" } : {});

/** A button, as much of it as a hold touches. */
export type Answer = { disabled: boolean; hasAttribute(name: string): boolean; toggleAttribute(name: string, on: boolean): unknown };
/**
 * THE DOCK'S OWN ANSWERS THAT ARE DRAWN ALREADY ARE TURNED OFF (`on`), OR ON AGAIN. Off: each that takes a press now
 * is disabled and marked. On again: each that carries the mark, and no other: one that was off for a reason of its
 * own stays off.
 */
export const holdAnswers = (answers: Iterable<Answer>, on: boolean): void => {
    for (const answer of answers) {
        if (on && !answer.disabled) {
            answer.disabled = true;
            answer.toggleAttribute(HELD, true);
        } else if (!on && answer.hasAttribute(HELD)) {
            answer.toggleAttribute(HELD, false);
            answer.disabled = false;
        }
    }
};

/** A frame, as much of it as a hold touches. */
export type Frame = {
    hasAttribute(name: string): boolean;
    toggleAttribute(name: string, on: boolean): unknown;
    focus(options?: { preventScroll?: boolean }): void;
    readonly contentWindow?: { focus(): void } | null;
};
/** Where the dock keeps the keyboard while a frame is held: a thing of its own that is no button. */
export type Place = { focus(options?: { preventScroll?: boolean }): void };
/**
 * What a frame's hold asks of the page: what the keyboard stands on now (nothing: on nothing); to hear whenever the
 * dock's own document loses the keyboard, as it does when a frame's page takes it (what is answered: the way to
 * hear no more); and a way to do a thing later.
 */
export type FrameAt = { on(): unknown; lost(heard: () => void): () => void; later: Later };
/** The page's own. */
export const inOwnPage: FrameAt = {
    on: () => {
        const at = document.activeElement;
        return at && at !== document.body ? at : undefined;
    },
    lost: (heard) => {
        window.addEventListener("blur", heard);
        return () => window.removeEventListener("blur", heard);
    },
    later: inAWhile,
};

/** What is kept of a frame while it is held: how many holds keep it, whether it is inert for a reason that is not a hold's, where the dock keeps the keyboard, and whether the keyboard is its page's when the last hold is over. */
type Kept = { holds: number; stays: boolean; place: Place; its: boolean; free(): void };
const kept = new WeakMap<object, Kept>();

/**
 * `inert` IS PUT ON A FRAME, OR TAKEN OFF IT, FOR A REASON THAT IS NOT A HOLD'S (its page is not shown yet, a window
 * of the dock's is over it). A frame that is held stays inert whatever is said here; what was said last holds from
 * when the hold is over.
 */
export const inertIs = (frame: Pick<Frame, "toggleAttribute">, on: boolean): void => {
    const held = kept.get(frame);
    if (held) held.stays = on;
    else frame.toggleAttribute("inert", on);
};

/**
 * A FRAME IS HELD FROM NOW ON, (a) to (c) of this file's head. `place`: where the dock keeps the keyboard meanwhile.
 * `meant`: the keyboard is the page's when the hold is over, whether or not it stood in the frame (a page that was
 * just brought up for the person to answer). What is answered ends this hold, once: (d), or with `over` false
 * nothing of (d) (the frame goes away). A FRAME THAT IS HELD ALREADY IS HELD BY ONE MORE (the place stays the first
 * one's): it is let go when the last of its holds has ended, and is given the keyboard then if any of them was to
 * give it.
 */
export const holdFrame = (frame: Frame, place: Place, at: FrameAt, meant = false): ((over?: boolean) => void) => {
    let held = kept.get(frame);
    if (!held) {
        const mine: Kept = { holds: 0, stays: frame.hasAttribute("inert"), place, its: false, free: () => undefined };
        held = mine;
        kept.set(frame, mine);
        frame.toggleAttribute("inert", true);
        frame.toggleAttribute(HELD, true);
        const out = () => {
            if (kept.get(frame) !== mine || at.on() !== frame) return;
            place.focus({ preventScroll: true });
            mine.its = true;
        };
        out();
        let wait: (() => void) | void;
        const hearNoMore = at.lost(() => {
            wait?.();
            wait = at.later(out, 0);
        });
        mine.free = () => {
            hearNoMore();
            wait?.();
        };
    }
    const of = held;
    of.holds++;
    if (meant) of.its = true;
    let runs = true;
    return (over = true) => {
        if (!runs) return;
        runs = false;
        if (--of.holds > 0) return;
        kept.delete(frame);
        of.free();
        frame.toggleAttribute(HELD, false);
        frame.toggleAttribute("inert", of.stays);
        const on = at.on();
        if (!over || !of.its || of.stays || (on !== undefined && on !== of.place)) return;
        frame.focus({ preventScroll: true });
        frame.contentWindow?.focus();
    };
};

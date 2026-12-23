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
 * ANSWERS THAT ARE A PAGE'S OWN, IN A FRAME (an app's approval page, the store's page), are not the dock's to turn
 * off: the frame is kept from the pointer for the hold (dock.css), and that is all that is done there.
 *
 * Nothing here touches the page.
 */

/** On a button of the dock's own while a hold keeps it off. */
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

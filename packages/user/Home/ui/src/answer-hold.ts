// HOME · THE DOCK'S OWN QUESTIONS, AND WHEN ONE OF THEIR ANSWERS TAKES A PRESS (issue 2945).
//
// The dock asks a person things in its own page, with buttons of its own: whether an app may keep files at a host,
// whether a page of another network may be opened, whether an app that asks over and over is to be blocked, whether
// what an app sends in a role is to be signed, that a role was left, who to go on as, and a link to a tab of its
// own at an address somebody else chose. A press takes a moment to make: the person
// aims, and it lands a little later, on whatever stands there THEN. A question that comes up under a press on its
// way, or whose buttons move (the bar was drawn again with longer words, the window was turned, a sheet changed
// its size), must not be answered by a press that was meant for something else.
//
// THE RULE IS THE PAGES' OWN, AND THE WATCHING IS THEIRS TOO (common-lib standing.ts): A CONTROL OF THE DOCK'S OWN
// THAT ANSWERS A QUESTION TAKES NO PRESS, AND NO ENTER OR SPACE, UNTIL IT HAS STOOD WHERE IT IS FOR THE MOMENT,
// counted from its drawing and from every move of it. `standing` is asked where the answers stand; this file does
// what it says to the controls, the same way wherever such a question is drawn (the dock's page; the dummy-hooks
// page, where a walk presses them):
//
//   - WHICH CONTROLS: the ones marked `data-answers` under the element given (`within`). A question's close, by
//     which nothing is decided, is not marked and is never held.
//   - A QUESTION THAT WAS NOT UP BEFORE IS HELD FROM ITS DRAWING (`drew`, with the question's own name): `standing`
//     compares places, and another question's answer may be drawn exactly where the last one's stood. So each
//     question has a watch of its own, and a watch holds from its making.
//   - HELD, an answer is marked `aria-disabled="true"` and drawn as the dock draws a press that takes none
//     (dock.css: paler, the plain pointer; no word, nothing moves, nothing changes its size). It is NOT `disabled`:
//     a disabled button that had the keys loses them, and a hold takes the keys from nothing.
//   - A PRESS ON A HELD ANSWER IS STOPPED WHERE IT IS HEARD FIRST (the element's own `click`, captured): however
//     it was made, by the pointer, a finger, Enter or Space; nobody after hears of it. SO IS ONE MADE WITH ANOTHER
//     BUTTON OF THE POINTER (`auxclick`: the middle one follows a link, to a tab of its own, and no `click` is
//     heard of it). The place is looked at AT
//     THE PRESS ITSELF (a move and a press can come in the same instant). And such a press takes the keys from
//     nothing (`mousedown`, which is what moves them to what was pressed): what is typed elsewhere goes on. NOR
//     DOES ONE THAT LANDS BESIDE THE ANSWERS WHILE THEY ARE HELD, on the element's own ground: it was aimed at an
//     answer that stood there a moment ago. A press on another control of the element (its close) is that
//     control's, held answers or not. WITH NO QUESTION UP nothing of the element is held: whatever else the page
//     draws in it (a note, another app's page in a sheet) has every press on its ground as the browser gives it.
//   - A KEY THAT WAS DOWN ALREADY (a repeat of Enter or Space) presses no answer, held or not: it was pressed for
//     something else, before the keys were here.
//   - WHAT COMES IN MOVING (the bar drops from under the dock's top bar, dock.css) HAS MOVED WHEN THAT ENDS: the
//     place is looked at as a motion in the element ends or is taken back, and the moment is counted from there.
//     (`standing` hears the window and is asked; it is told of no motion, and would see this one only when its
//     time is up, and start the time again.)
//   - THE KEYS, AS A QUESTION COMES UP: no answer is given them before its first hold has ended. The dock keeps
//     them on a place of its own meanwhile (`keys.from`: a sheet's title bar), and when that hold ends they go
//     where the design has them (`keys.to`: the one primary answer), but only from there or from nowhere: NOT
//     WHERE THE PERSON PUT THEM ON SOMETHING ELSE MEANWHILE. A LATER HOLD (the answers moved) holds the answers
//     and nothing else: the keys are neither taken nor given.
//
// THE FIGURE: `STANDING_MS`, the pages' own. A question whose hold the dock already counted in its own figure
// (ask-hold.ts `ASK_HOLD_MS`, which is what the supervisor asks of an "Allow") says so (`ms`) and keeps it.
//
// THE TWO SHEETS THAT KEEP THEIR OWN HOLD (background-core.ts, signed-core.ts: counted from when the sheet came
// into view, and told to the supervisor) are only TOLD THAT THEIR ANSWERS MOVED (`answerMoves`): their hold starts
// anew there, on their one figure, and is drawn as they draw it. `standing` is given no time of its own for them.
//
// This file names no browser object and reads no clock: `standing` is handed the page's (or a walk's) parts
// (answer-parts.ts: the browser's own, with the size of the element the question is drawn in).
import { STANDING_MS, type Standing, type StandingButton, type StandingParts, standing } from "../../../CommonApi/common/packages/common-lib/src/standing";

/** What marks a control of the dock's own that answers a question (an attribute without a value). */
export const ANSWERS = "data-answers";
/** How an answer is marked while it takes no press (`aria-disabled="true"`), and what dock.css draws it by. */
export const HELD = "aria-disabled";
const MARKED = `[${ANSWERS}]`;
/**
 * A thing a press is meant for by itself: a press on one that is no answer is that thing's own. NOT what only a script
 * gives the keys to (`tabindex="-1"`: a sheet's title bar, a notice's card, the dock's own places for the keys):
 * that is the element's ground, and a press there while the answers are held takes the keys from nothing.
 */
const CONTROL = 'button, a, input, select, textarea, summary, [tabindex]:not([tabindex="-1"])';

/** An answer: where it stands, and its mark. */
export type AnswerControl = StandingButton & {
    setAttribute(name: string, value: string): void;
    removeAttribute(name: string): void;
};
/** What is read of a press, of a press as it begins and of a key, and how each is stopped. */
export type AnswerEvent = {
    readonly target: unknown;
    readonly key?: string;
    readonly repeat?: boolean;
    preventDefault(): void;
    stopPropagation(): void;
};
type Heard = "click" | "auxclick" | "mousedown" | "keydown" | "animationend" | "animationcancel" | "transitionend" | "transitioncancel";
/** The element a question is drawn in. */
export type AnswerRoot = {
    querySelectorAll(selector: string): Iterable<AnswerControl>;
    addEventListener(type: Heard, run: (event: AnswerEvent) => void, capture: boolean): void;
    removeEventListener(type: Heard, run: (event: AnswerEvent) => void, capture: boolean): void;
};
type Keyed = { focus(options?: { preventScroll?: boolean }): void };

export type AnswerHold = {
    /**
     * THE PAGE DREW what is in the element: `question` names the question that is up in it now (none: no question).
     * One that was not up before is held from here, for `ms` (none: `STANDING_MS`); one that was is looked at,
     * and what was drawn of it anew is marked as the rest is. `keys`: where the keys go when the FIRST hold of a
     * question ends (`to`), from the dock's own place for them meanwhile (`from`).
     */
    drew(question?: string, how?: { ms?: number; keys?: { from: unknown; to(): Keyed | null | undefined } }): void;
    /** Something of the page may have moved the answers (a thing around them was shown or hidden): looked at now. */
    look(): void;
    /** The element is done with: nothing is heard, watched or marked from here on. */
    end(): void;
};

export const answerHold = (at: {
    within: AnswerRoot;
    /** What has the keys now (the document's `activeElement`; null: nothing). */
    keys(): unknown;
    /** Where the keys are when nothing has them: the document's body. */
    nowhere: unknown;
    /** The clock, the window and the timer `standing` is given (none: the browser's own). */
    parts?: StandingParts;
}): AnswerHold => {
    let up: string | undefined;
    let watch: Standing | undefined;
    /** The answers take no press: they have not stood for the moment, or no question is up. */
    let held = true;
    /** The question's first hold is not over: where the keys go when it is. */
    let first: { from: unknown; to(): Keyed | null | undefined } | undefined;
    let over = false;

    const answers = () => [...at.within.querySelectorAll(MARKED)];
    const mark = () => {
        for (const one of answers()) {
            if (held) one.setAttribute(HELD, "true");
            else one.removeAttribute(HELD);
        }
    };
    const told = (edge: "moved" | "still") => {
        held = edge === "moved";
        mark();
        const was = first;
        if (held || !was) return;
        first = undefined;
        const has = at.keys();
        if (has === was.from || has === null || has === undefined || has === at.nowhere) was.to()?.focus({ preventScroll: true });
    };
    /** The answer `target` is, or is in: none where it is no answer of this element. */
    const answer = (target: unknown) => {
        const on = (target as { closest?(selector: string): unknown } | null)?.closest?.(MARKED);
        return on !== null && on !== undefined && answers().includes(on as AnswerControl) ? on : undefined;
    };
    /** Whether an answer takes a press now: the place is looked at now. */
    const takes = () => {
        watch?.look();
        return !held;
    };
    const click = (event: AnswerEvent) => {
        if (!answer(event.target) || takes()) return;
        event.preventDefault();
        event.stopPropagation();
    };
    const down = (event: AnswerEvent) => {
        const own = !answer(event.target) && (event.target as { closest?(selector: string): unknown } | null)?.closest?.(CONTROL);
        if (up !== undefined && !own && !takes()) event.preventDefault();
    };
    const key = (event: AnswerEvent) => {
        if (event.repeat === true && (event.key === "Enter" || event.key === " ") && answer(event.target)) event.preventDefault();
    };
    /** A motion in the element ended, or was taken back: what it moved stands where it stands from now. */
    const ended = () => watch?.look();
    /** What is heard in the element, BEFORE anything in it hears it (captured). */
    const hears: [Heard, (event: AnswerEvent) => void][] = [
        ["click", click],
        ["auxclick", click],
        ["mousedown", down],
        ["keydown", key],
        ["animationend", ended],
        ["animationcancel", ended],
        ["transitionend", ended],
        ["transitioncancel", ended],
    ];
    for (const [type, run] of hears) at.within.addEventListener(type, run, true);

    return {
        drew(question, how = {}) {
            if (over) return;
            if (question === up) watch?.look();
            else {
                watch?.stop();
                up = question;
                held = true;
                first = question === undefined ? undefined : how.keys;
                watch = question === undefined ? undefined : standing(answers, how.ms ?? STANDING_MS, told, at.parts);
            }
            mark();
        },
        look() {
            watch?.look();
        },
        end() {
            over = true;
            watch?.stop();
            for (const [type, run] of hears) at.within.removeEventListener(type, run, true);
        },
    };
};

/** What `answerMoves` hears in: the page's document. */
type MovesHeard = "click" | "animationend" | "animationcancel" | "transitionend" | "transitioncancel";
export type MovesPage = {
    addEventListener(type: MovesHeard, run: () => void, capture: boolean): void;
    removeEventListener(type: MovesHeard, run: () => void, capture: boolean): void;
};
/**
 * THE ANSWERS OF A SHEET THAT KEEPS ITS OWN HOLD, WATCHED: `moved` is said each time they stand elsewhere than
 * before (they came, they went, the sheet changed its size, the window did), and the sheet starts its hold anew
 * there. Looked at when the sheet has drawn (`look`); at every press in the page BEFORE anybody hears of the press
 * (captured: a move and a press can come in the same instant); as a motion in the page ends or is taken back (a
 * sheet comes down moving: its answers have moved when that ends); and at what `standing` hears by itself.
 * `standing` is given no time to hold for: the hold, its figure and its drawing are the sheet's own.
 */
export const answerMoves = (at: { answers(): readonly (StandingButton | null | undefined)[]; moved(): void; page: MovesPage; parts?: StandingParts }): { look(): void; end(): void } => {
    const watch = standing(at.answers, 0, (edge) => void (edge === "moved" && at.moved()), at.parts);
    const looks = () => watch.look();
    const hears: MovesHeard[] = ["click", "animationend", "animationcancel", "transitionend", "transitioncancel"];
    for (const type of hears) at.page.addEventListener(type, looks, true);
    return {
        look: () => watch.look(),
        end() {
            for (const type of hears) at.page.removeEventListener(type, looks, true);
            watch.stop();
        },
    };
};

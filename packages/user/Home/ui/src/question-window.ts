// THE DOCK'S WINDOW FOR ANOTHER APP'S QUESTION, AND THE DOCK'S BAR WHILE THAT WINDOW IS UP (question-ends.ts says
// when either is there; the window's frame is the page's own, index.html `#ask`).
//
// THE BAR NEVER LIES OVER THE WINDOW (the owner, 2026-12-20: the offer to block an app was drawn over the title of
// the question it came with, and over its close). While the window is shown the bar is A ROW OF THE WINDOW'S OWN
// FRAME, under its title bar and over the owning app's page: the page gives way to it, the title and the close stay
// where they were, and nothing is measured. With no window it is where it always was, under the dock's header.
//
// NOTHING HERE TAKES THE KEYS: drawing the bar, and putting it in its place, moves no focus, and neither of the
// offer's two presses is the filled one. A person who walks to a press with Tab presses it as any button is pressed.
//
// What the dock's page and the mock both draw: this file is given the elements and names no document of its own.
import { blockWords, blockedWords } from "./arrive";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** The window's own id on the stage: never under its own cover. */
const WINDOW = "ask";

/**
 * WHAT IS UNDER THE WINDOW TAKES NO PRESS AND NO KEY while it is up (`on`), and takes them again when it is gone:
 * every child of the stage but the window itself and the roots the dock draws its own sheets in (`free`) is `inert`.
 * `stays`: a child that takes none for a reason of its own (a frame the dock covers) stays so when the window goes.
 */
export const coverStage = (stage: Element, on: boolean, free: readonly string[], stays: (child: Element) => boolean = () => false): void => {
    for (const child of stage.children) if (child.id !== WINDOW && !free.includes(child.id)) child.toggleAttribute("inert", on || stays(child));
};

/**
 * WHERE THE BAR IS. `inWindow` (the window is shown, and the bar has something to say): directly under the window's
 * title bar, inside the window. Otherwise: at its own place, directly after `home` (the stage). Moved only when it is
 * not there already, and nothing in it is given the keys.
 */
export const placeBar = (bar: Element, window: Element, home: Element, inWindow: boolean): void => {
    const title = window.firstElementChild;
    const after = inWindow && title ? title : home;
    if (bar.previousElementSibling !== after) after.after(bar);
};

/**
 * THE OFFER TO BLOCK AN APP THAT ASKED AGAIN AT ONCE (arrive.ts `blockWords`), as the bar says it: the dock's own
 * sentence, and its two presses in words. NEITHER IS THE FILLED ONE: the question in the window is what the person
 * was asked, and nothing beside it is offered as the thing to press.
 */
export const offerBar = (el: El, asker: { app: string; name: string }, narrow: boolean): Node[] => {
    const words = blockWords(asker, narrow);
    return [
        el("span", { class: "grow", id: "block-offer" }, el("b", {}, words.said), " ", words.then),
        el("button", { class: "press quiet", type: "button", "data-do": "block-yes" }, words.block),
        el("button", { class: "press quiet", type: "button", "data-do": "block-no" }, words.no),
    ];
};

/**
 * THE DOCK'S ONE LINE OVER A BLOCKED APP THAT ASKED (arrive.ts `blockedWords`), as the bar says it: quiet, the dock's
 * own sentence and the press that lets the app ask again (`asks-allow`, the press of the row in Settings). Nothing the
 * app said is in it.
 */
export const blockedLine = (el: El, asker: { app: string; name: string }, narrow: boolean): Node[] => {
    const words = blockedWords(asker, narrow);
    return [el("span", { class: "grow", id: "blocked-said", role: "status" }, words.said), el("button", { class: "press quiet", type: "button", "data-do": "asks-allow", "data-app": asker.app }, words.allow)];
};
